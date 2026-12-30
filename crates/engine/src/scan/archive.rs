//! What a zip or 7z file holds, read from its table of contents. Nothing is unpacked.

use formats::paths::extension;
use sevenz_rust2::Archive;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Seek, SeekFrom};
use std::path::Path;

const MAX_MEMBERS: u64 = 100_000;
const MAX_FOLDERS_DEEP: usize = 64;
/// Total of the unpacked sizes. A larger claim is a trick or not a game.
const MAX_UNPACKED: u64 = 512 << 30;
/// Largest table of contents that is read into memory.
const MAX_TABLE: u64 = 64 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Path in the archive, with `/`.
    pub name: String,
    pub size: u64,
    pub crc32: Option<u32>,
    /// Position in the archive's own table, folders included.
    pub(crate) index: usize,
}

pub fn is_archive(name: &str) -> bool {
    matches!(extension(name).as_str(), "zip" | "7z" | "dosz")
}

/// The files in an archive, or an error that says why it isn't safe or can't be read.
pub fn list(path: &Path) -> Result<Vec<Member>> {
    let mut file = File::open(path)?;
    let mut magic = [0; 6];
    file.read_exact(&mut magic)?;
    let members =
        if magic == *b"7z\xBC\xAF\x27\x1C" { list_7z(file, path)? } else { list_zip(file)? };
    check(&members)?;
    Ok(members)
}

fn check(members: &[Member]) -> Result<()> {
    let mut names = HashSet::new();
    let mut total = 0u64;
    for member in members {
        let name = &member.name;
        let drive = name.as_bytes().get(1) == Some(&b':');
        if name.starts_with('/')
            || drive
            || name.contains('\0')
            || name.split('/').any(|part| part == "..")
        {
            return Err(broken("it holds a file that would land outside its folder"));
        }
        if name.split('/').count() > MAX_FOLDERS_DEEP {
            return Err(broken("its folders are nested too deeply"));
        }
        if !names.insert(name) {
            return Err(broken("it holds the same file name twice"));
        }
        total = total.saturating_add(member.size);
    }
    if total > MAX_UNPACKED {
        return Err(broken("its unpacked size is not believable"));
    }
    Ok(())
}

fn broken(why: &str) -> Error {
    Error::new(ErrorKind::InvalidData, why)
}

fn list_7z(mut file: File, path: &Path) -> Result<Vec<Member>> {
    let mut start = [0; 26];
    file.read_exact(&mut start)?;
    let table = u64_at(&start, 14)?;
    if table > MAX_TABLE.min(file.metadata()?.len()) {
        return Err(broken("its table of contents is too large"));
    }
    let archive = Archive::open(path).map_err(|e| broken(&e.to_string()))?;
    if archive.files.len() as u64 > MAX_MEMBERS {
        return Err(broken("it holds too many files"));
    }
    let files = archive.files.iter().enumerate().filter(|(_, f)| !f.is_directory());
    let member = |(index, f): (usize, &sevenz_rust2::ArchiveEntry)| Member {
        name: f.name().replace('\\', "/"),
        size: f.size(),
        crc32: f.has_crc.then_some(f.crc as u32),
        index,
    };
    Ok(files.map(member).collect())
}

/// Reads the central directory only. The `zip` crate also visits every member, which takes
/// minutes for an arcade collection on a card, and hides members with the same name.
fn list_zip(mut file: File) -> Result<Vec<Member>> {
    let len = file.metadata()?.len();
    let tail_start = len.saturating_sub(22 + 65_535 + 20);
    let tail = read_at(&mut file, tail_start, len - tail_start)?;
    let end = (0..=tail.len().saturating_sub(22))
        .rev()
        .find(|&at| tail[at..].starts_with(b"PK\x05\x06"))
        .ok_or_else(|| broken("it is not a complete archive"))?;

    let mut count = u64::from(u16_at(&tail, end + 10)?);
    let mut size = u64::from(u32_at(&tail, end + 12)?);
    let mut directory_end = tail_start + end as u64;
    if end >= 20 && tail[end - 20..].starts_with(b"PK\x06\x07") {
        // Zip64 keeps the real numbers in a second record.
        directory_end = u64_at(&tail, end - 20 + 8)?;
        let record = read_at(&mut file, directory_end, 56)?;
        count = u64_at(&record, 32)?;
        size = u64_at(&record, 40)?;
    }
    if count > MAX_MEMBERS || size > MAX_TABLE {
        return Err(broken("it holds too many files"));
    }
    // Counted back from the end, because self-extracting archives have a program in front.
    let start = directory_end.checked_sub(size).ok_or_else(|| broken("its table is damaged"))?;
    let table = read_at(&mut file, start, size)?;

    let mut members = Vec::new();
    let mut at = 0;
    for index in 0..count as usize {
        if !table.get(at..).is_some_and(|rest| rest.starts_with(b"PK\x01\x02")) {
            return Err(broken("its table of contents is damaged"));
        }
        let name_len = usize::from(u16_at(&table, at + 28)?);
        let extra_len = usize::from(u16_at(&table, at + 30)?);
        let comment_len = usize::from(u16_at(&table, at + 32)?);
        let name_at = at + 46;
        let extra_at = name_at + name_len;
        let name = slice(&table, name_at, name_len)?;
        let mut size = u64::from(u32_at(&table, at + 24)?);
        if size == u64::from(u32::MAX) {
            size = zip64_size(slice(&table, extra_at, extra_len)?).unwrap_or(size);
        }
        let name = String::from_utf8_lossy(name).replace('\\', "/");
        if !name.ends_with('/') {
            members.push(Member { name, size, crc32: Some(u32_at(&table, at + 16)?), index });
        }
        at = extra_at + extra_len + comment_len;
    }
    Ok(members)
}

fn zip64_size(mut extra: &[u8]) -> Option<u64> {
    while extra.len() >= 4 {
        let len = usize::from(u16_at(extra, 2).ok()?);
        if extra.starts_with(&[1, 0]) {
            return u64_at(extra, 4).ok();
        }
        extra = extra.get(4 + len..)?;
    }
    None
}

fn read_at(file: &mut File, at: u64, len: u64) -> Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut data = Vec::new();
    file.take(len).read_to_end(&mut data)?;
    Ok(data)
}

fn slice(data: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    data.get(at..at + len).ok_or_else(|| broken("its table of contents is cut off"))
}

fn u16_at(data: &[u8], at: usize) -> Result<u16> {
    let bytes = slice(data, at, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from(u16_at(data, at)?) | u32::from(u16_at(data, at + 2)?) << 16)
}

fn u64_at(data: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from(u32_at(data, at)?) | u64::from(u32_at(data, at + 4)?) << 32)
}
