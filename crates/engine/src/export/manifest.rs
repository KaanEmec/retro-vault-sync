//! The app's own record at a destination: which files it wrote, and what was in them.
//!
//! A text file with one line per file. A line is added just before a file gets its name, so a
//! stop at any moment leaves at most one unfinished copy, and the last line names it. Later
//! lines for the same path count as well, because the stop may have come before the rename.

use super::destination::within;
use super::file_names::{FileSystem, key};
use crate::Result;
use crate::error::IoPath;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Everything the app keeps for itself at a destination.
pub(super) const FOLDER: &str = ".retro-vault-sync";
const NAME: &str = "manifest.tsv";
const HEADER: &str = "retro-vault-sync manifest 1";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    /// Nanoseconds since 1970, or 0 when the file was not finished.
    pub mtime: u128,
    /// Fingerprint of what the bytes were made from.
    pub made_from: String,
}

pub(super) struct Manifest {
    path: PathBuf,
    root: PathBuf,
    rules: Vec<FileSystem>,
    entries: HashMap<String, Vec<Entry>>,
    last: Option<String>,
    log: Option<File>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Owner<'a> {
    /// The app wrote these bytes.
    App(&'a Entry),
    /// Not ours, or changed since.
    Someone,
}

impl Manifest {
    pub fn load(root: &Path, rules: &[FileSystem]) -> Result<Manifest> {
        let path = within(root, FOLDER)?.join(NAME);
        let text = match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).at(path),
        };
        let mut manifest = Manifest {
            path,
            root: root.to_path_buf(),
            rules: rules.to_vec(),
            entries: HashMap::new(),
            last: None,
            log: None,
        };
        // A line without its end was cut by a stop, and its file was never started.
        let complete = text.rfind('\n').map_or("", |end| &text[..end]);
        for entry in complete.lines().skip(1).filter_map(parse) {
            manifest.add(entry);
        }
        Ok(manifest)
    }

    fn add(&mut self, entry: Entry) {
        self.last = Some(entry.path.clone());
        self.entries.entry(key(&entry.path, &self.rules)).or_default().push(entry);
    }

    /// Whether the file that is there now has bytes from the app. The time and size are
    /// enough when both are as they were left. Otherwise the file is read.
    pub fn owner(&self, path: &str, place: &Path, found: &Metadata) -> Result<Owner<'_>> {
        let Some(entries) = self.entries.get(&key(path, &self.rules)) else {
            return Ok(Owner::Someone);
        };
        let time = mtime(found);
        let same_size = || entries.iter().rev().filter(|entry| entry.size == found.len());
        if let Some(entry) = same_size().find(|entry| entry.mtime != 0 && entry.mtime == time) {
            return Ok(Owner::App(entry));
        }
        if same_size().next().is_none() {
            return Ok(Owner::Someone);
        }
        let sha256 = digest(place)?;
        Ok(same_size().find(|entry| entry.sha256 == sha256).map_or(Owner::Someone, Owner::App))
    }

    /// Whether the newest file that the app put at this path was made from the same.
    pub fn last_wrote(&self, path: &str, made_from: &str) -> bool {
        let entries = self.entries.get(&key(path, &self.rules));
        entries.and_then(|entries| entries.last()).is_some_and(|last| last.made_from == made_from)
    }

    /// Starts adding lines. Another vault may have written here before, and its lines stay.
    pub fn open(&mut self, vault: &str) -> Result<()> {
        self.remove_unfinished()?;
        let folder = within(&self.root, FOLDER)?;
        create_folders(&folder)?;
        // Without half a line at the end, and with this vault's name.
        self.save(vault)?;
        self.log = Some(File::options().append(true).open(&self.path).at(&self.path)?);
        Ok(())
    }

    /// Notes what a file is about to become.
    pub fn intend(&mut self, entry: Entry) -> Result<()> {
        if let Some(log) = &mut self.log {
            log.write_all(line(&entry).as_bytes()).at(&self.path)?;
        }
        self.add(entry);
        Ok(())
    }

    /// Notes that the person gave up someone's file. It goes like one of the app's own, also
    /// when the export stops before that, and stays if anyone changes it until then.
    pub fn adopt(&mut self, path: &str, place: &Path) -> Result<()> {
        let Ok(found) = fs::metadata(place) else { return Ok(()) };
        let (size, mtime) = (found.len(), mtime(&found));
        let (sha256, made_from) = (String::new(), String::new());
        self.intend(Entry { path: path.into(), sha256, size, mtime, made_from })
    }

    /// The file is in place. Only the newest line still counts.
    pub fn finished(&mut self, path: &str, found: &Metadata) {
        if let Some(entries) = self.entries.get_mut(&key(path, &self.rules)) {
            entries.drain(..entries.len().saturating_sub(1));
            entries.iter_mut().for_each(|entry| entry.mtime = mtime(found));
        }
    }

    /// Makes the drive keep everything it was given, this record with the rest.
    pub fn sync(&self) -> Result<()> {
        self.log.as_ref().map_or(Ok(()), |log| log.sync_all().at(&self.path))
    }

    /// Whether the app itself put a file at this place, whatever became of it.
    pub fn has(&self, place: &Path) -> bool {
        self.relative(place).is_some_and(|path| self.entries.contains_key(&key(&path, &self.rules)))
    }

    /// The path of a file below the destination, as the record has it.
    pub fn relative(&self, place: &Path) -> Option<String> {
        Some(place.strip_prefix(&self.root).ok()?.to_str()?.replace('\\', "/"))
    }

    pub fn forget(&mut self, path: &str) {
        self.entries.remove(&key(path, &self.rules));
    }

    /// Writes the whole record again, without lines that no longer count.
    pub fn save(&self, vault: &str) -> Result<()> {
        let mut entries: Vec<&Entry> = self.entries.values().flatten().collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let lines: String = entries.into_iter().map(line).collect();
        let new = self.path.with_extension("new");
        let mut file = create(&new)?;
        file.write_all(format!("{HEADER}\t{vault}\n{lines}").as_bytes()).at(&new)?;
        file.sync_all().at(&new)?;
        remove_companion(&new);
        fs::rename(&new, &self.path).at(&self.path)
    }

    /// The copy that a stop left behind, if there is one.
    pub fn unfinished(&self) -> Result<Option<(PathBuf, u64)>> {
        let Some(path) = &self.last else { return Ok(None) };
        let copy = temporary(&within(&self.root, path)?, path);
        Ok(fs::symlink_metadata(&copy).ok().map(|found| (copy, found.len())))
    }

    pub fn remove_unfinished(&self) -> Result<()> {
        match self.unfinished()? {
            Some((copy, _)) => fs::remove_file(&copy).at(copy),
            None => Ok(()),
        }
    }
}

/// The name of a file while it is copied. It lies in the same folder, so that giving it its
/// real name is one step on every drive.
pub(super) fn temporary(place: &Path, path: &str) -> PathBuf {
    let name = hex(&Sha256::digest(path)[..8]);
    place.with_file_name(format!(".rvs-{name}.part"))
}

/// Opens an empty file under a name that only the app uses. What a stop left there goes first.
/// A link that someone put there would lead the bytes to another file.
pub(super) fn create(path: &Path) -> Result<File> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).at(path),
        _ => File::create_new(path).at(path),
    }
}

/// On FAT32 and exFAT, macOS keeps what it notes about a file or folder in a second file, and
/// handhelds list that as a game.
fn companion(place: &Path) -> PathBuf {
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    place.with_file_name(format!("._{name}"))
}

/// Call this while our file still has its temporary name. So the companion of someone's file is
/// never touched.
pub(super) fn remove_companion(copy: &Path) {
    if cfg!(target_os = "macos") {
        let _ = fs::remove_file(companion(copy));
    }
}

pub(super) fn create_folders(folder: &Path) -> Result<()> {
    let is_new = |folder: &&Path| !folder.exists();
    let mut new: Vec<&Path> = folder.ancestors().take_while(is_new).collect();
    new.retain(|folder| !companion(folder).exists());
    fs::create_dir_all(folder).at(folder)?;
    new.into_iter().for_each(remove_companion);
    Ok(())
}

pub(super) fn mtime(found: &Metadata) -> u128 {
    let time = found.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    time.map_or(0, |time| time.as_nanos())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn digest_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(super) fn digest(path: &Path) -> Result<String> {
    let mut file = File::open(path).at(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer).at(path)? {
            0 => return Ok(hex(&hasher.finalize())),
            read => hasher.update(&buffer[..read]),
        }
    }
}

fn line(entry: &Entry) -> String {
    let Entry { path, sha256, size, mtime, made_from } = entry;
    format!("{sha256}\t{size}\t{mtime}\t{made_from}\t{path}\n")
}

fn parse(line: &str) -> Option<Entry> {
    let mut cells = line.splitn(5, '\t');
    Some(Entry {
        sha256: cells.next()?.into(),
        size: cells.next()?.parse().ok()?,
        mtime: cells.next()?.parse().ok()?,
        made_from: cells.next()?.into(),
        path: cells.next().filter(|path| !path.is_empty())?.into(),
    })
}
