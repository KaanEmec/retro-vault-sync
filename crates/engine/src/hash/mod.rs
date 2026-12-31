//! Fingerprints of files, for recognising a game by its content.
//!
//! `listed` costs almost nothing and is meant for the scan. `full` reads the whole file and
//! is meant for the background.

#[cfg(test)]
mod tests;

use crate::catalog::files::FileHash;
use crate::error::IoPath;
use crate::identify::chd;
use crate::progress::Progress;
use crate::scan::{FoundFile, Member};
use crate::{Error, Result};
use formats::paths::extension;
use md5::Md5;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

// Scopes of a hash. A file in an archive has `member:<name>` and `member-headerless:<name>`.

/// The stored bytes.
pub const RAW: &str = "raw";
/// The content as game databases list it: without the header a dumping tool added, and N64
/// in big-endian order. Left out when it equals `raw`.
pub const HEADERLESS: &str = "headerless";
/// Combined SHA-1 in a CHD header, the one arcade lists use.
pub const CHD: &str = "chd";
/// SHA-1 of the data in a CHD, without its metadata. Equal for two CHDs of one disc.
pub const CHD_DATA: &str = "chd-data";

/// Hashes that others already computed: checksums in an archive's table and in a CHD header.
pub fn listed(path: &Path, file: &FoundFile) -> Vec<FileHash> {
    if let Some(members) = &file.members {
        return members.iter().filter_map(member_crc32).collect();
    }
    if extension(&file.path) != "chd" {
        return Vec::new();
    }
    let header = File::open(path).and_then(|mut file| chd::read(&mut file));
    let Ok(header) = header else { return Vec::new() };
    let hash = |scope: &str, value| done(scope.into(), "sha1", value, None);
    vec![hash(CHD, header.sha1), hash(CHD_DATA, header.data_sha1)]
}

fn member_crc32(member: &Member) -> Option<FileHash> {
    let value = format!("{:08x}", member.crc32?);
    Some(done(format!("member:{}", member.name), "crc32", value, Some(member.size)))
}

/// CRC32, MD5, SHA-1 and SHA-256 of a file in one read, then those of the files in a zip. Members that are
/// encrypted or packed in a rare way are left out, their CRC32 is in `listed`.
pub fn full(path: &Path, file: &FoundFile, progress: &dyn Progress) -> Result<Vec<FileHash>> {
    let mut reader = File::open(path).at(path)?;
    let before = reader.metadata().at(path)?;
    let mut hashes =
        digests(&mut reader, before.len(), &file.path, progress).map_err(|e| e.at(path))?;
    let after = std::fs::metadata(path).at(path)?;
    if (before.len(), before.modified().ok()) != (after.len(), after.modified().ok()) {
        return Err(Error::Invalid(format!("{} changed while it was read", path.display())));
    }

    let Some(members) = &file.members else { return Ok(hashes) };
    let Ok(mut zip) = zip::ZipArchive::new(File::open(path).at(path)?) else { return Ok(hashes) };
    for member in members {
        let Ok(packed) = zip.by_index(member.index) else { continue };
        // Never unpack more than the table of contents promised.
        match digests(&mut packed.take(member.size), member.size, &member.name, progress) {
            Ok(found) => hashes.extend(found.into_iter().map(|hash| of_member(hash, &member.name))),
            Err(Failure::Cancelled) => return Err(Error::Cancelled),
            Err(Failure::Io(_)) => {}
        }
    }
    Ok(hashes)
}

/// SHA-256 of a file, the digest the vault compares its own files with.
pub fn sha256(path: &Path, progress: &dyn Progress) -> Result<String> {
    let mut file = File::open(path).at(path)?;
    copy(&mut file, path, &mut std::io::sink(), path, progress)
}

/// Writes everything from `from` to `to` and returns its SHA-256. The paths are for errors.
pub(crate) fn copy(
    from: &mut dyn Read,
    from_path: &Path,
    to: &mut dyn Write,
    to_path: &Path,
    progress: &dyn Progress,
) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; CHUNK];
    loop {
        progress.check()?;
        match from.read(&mut chunk).at(from_path)? {
            0 => return Ok(hex(&hasher.finalize())),
            n => {
                hasher.update(&chunk[..n]);
                to.write_all(&chunk[..n]).at(to_path)?;
            }
        }
    }
}

fn of_member(hash: FileHash, name: &str) -> FileHash {
    let scope = if hash.scope == RAW { "member" } else { "member-headerless" };
    FileHash { scope: format!("{scope}:{name}"), ..hash }
}

fn done(scope: String, algo: &str, value: String, size: Option<u64>) -> FileHash {
    FileHash { scope, algo: algo.into(), value, size }
}

enum Failure {
    Cancelled,
    Io(std::io::Error),
}

impl Failure {
    fn at(self, path: &Path) -> Error {
        match self {
            Failure::Cancelled => Error::Cancelled,
            Failure::Io(source) => Error::Io { path: path.into(), source },
        }
    }
}

const CHUNK: usize = 1 << 20;
/// Block of the interleaved Mega Drive format. Other formats don't mind being cut here.
const BLOCK: usize = 0x4000;

fn digests(
    reader: &mut dyn Read,
    size: u64,
    name: &str,
    progress: &dyn Progress,
) -> std::result::Result<Vec<FileHash>, Failure> {
    let mut chunk = Vec::with_capacity(CHUNK);
    let fill = |chunk: &mut Vec<u8>, reader: &mut dyn Read| {
        chunk.clear();
        reader.take(CHUNK as u64).read_to_end(chunk).map_err(Failure::Io)
    };
    fill(&mut chunk, reader)?;
    let content = Content::of(&chunk, size, &extension(name));

    let mut raw = Digests::default();
    let mut clean = Digests::default();
    let mut pending: Vec<u8> = Vec::new();
    let mut skip = content.header();
    while !chunk.is_empty() {
        progress.check().map_err(|_| Failure::Cancelled)?;
        raw.update(&chunk);
        progress.report("hash", raw.size, size, name);
        if content != Content::Same {
            pending.extend_from_slice(&chunk[skip.min(chunk.len())..]);
            skip = 0;
            let whole = pending.len() / BLOCK * BLOCK;
            content.restore(&mut pending[..whole]);
            clean.update(&pending[..whole]);
            pending.drain(..whole);
        }
        fill(&mut chunk, reader)?;
    }
    let mut hashes = raw.finish(RAW);
    if content != Content::Same {
        content.restore(&mut pending);
        clean.update(&pending);
        hashes.extend(clean.finish(HEADERLESS));
    }
    Ok(hashes)
}

#[derive(Default)]
struct Digests {
    size: u64,
    crc32: crc32fast::Hasher,
    md5: Md5,
    sha1: Sha1,
    sha256: Sha256,
}

impl Digests {
    fn update(&mut self, data: &[u8]) {
        self.size += data.len() as u64;
        self.crc32.update(data);
        self.md5.update(data);
        self.sha1.update(data);
        self.sha256.update(data);
    }

    fn finish(self, scope: &str) -> Vec<FileHash> {
        let hash = |algo, value| done(scope.into(), algo, value, Some(self.size));
        vec![
            hash("crc32", format!("{:08x}", self.crc32.finalize())),
            hash("md5", hex(&self.md5.finalize())),
            hash("sha1", hex(&self.sha1.finalize())),
            hash("sha256", hex(&self.sha256.finalize())),
        ]
    }
}

/// SHA-256 of bytes in memory.
pub(crate) fn sha256_of(bytes: impl AsRef<[u8]>) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// How the stored bytes differ from the content that databases list.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Content {
    Same,
    Header(usize),
    /// N64 with the bytes of every 2 or 4 reversed.
    Reversed(usize),
    /// Mega Drive copier format: a header, then blocks with odd and even bytes apart.
    Interleaved,
}

impl Content {
    fn of(head: &[u8], size: u64, extension: &str) -> Content {
        let copier = size % 0x2000 == 512;
        match head {
            [0x37, 0x80, 0x40, 0x12, ..] => Content::Reversed(2),
            [0x40, 0x12, 0x37, 0x80, ..] => Content::Reversed(4),
            _ if head.starts_with(b"NES\x1A") || head.starts_with(b"FDS\x1A") => {
                Content::Header(16)
            }
            _ if head.get(1..10) == Some(b"ATARI7800") && size > 128 => Content::Header(128),
            _ if head.starts_with(b"LYNX") => Content::Header(64),
            _ if head.starts_with(b"EmuSCV") => Content::Header(32),
            _ if head.starts_with(b"NEO\x01") => Content::Header(4096),
            _ if is_interleaved(head, size) => Content::Interleaved,
            // The size alone fits many files, so the file type has to agree.
            _ if copier && matches!(extension, "sfc" | "smc" | "fig" | "swc" | "pce" | "sgx") => {
                Content::Header(512)
            }
            _ => Content::Same,
        }
    }

    fn header(self) -> usize {
        match self {
            Content::Header(size) => size,
            Content::Interleaved => 512,
            Content::Same | Content::Reversed(_) => 0,
        }
    }

    fn restore(self, data: &mut [u8]) {
        match self {
            Content::Reversed(width) => data.chunks_exact_mut(width).for_each(<[u8]>::reverse),
            Content::Interleaved => {
                data.as_chunks_mut::<BLOCK>().0.iter_mut().for_each(|block| join_halves(block));
            }
            Content::Same | Content::Header(_) => {}
        }
    }
}

/// The first half of a block holds the odd bytes, the second half the even ones.
fn join_halves(block: &mut [u8]) {
    let (odd, even) = block.split_at(block.len() / 2);
    let joined: Vec<u8> = even.iter().zip(odd).flat_map(|(&even, &odd)| [even, odd]).collect();
    block.copy_from_slice(&joined);
}

pub(crate) fn is_interleaved(head: &[u8], size: u64) -> bool {
    if size % BLOCK as u64 != 512 {
        return false;
    }
    let Some(first) = head.get(512..512 + BLOCK) else { return false };
    let mut first = first.to_vec();
    join_halves(&mut first);
    first[0x100..].starts_with(b"SEGA")
}
