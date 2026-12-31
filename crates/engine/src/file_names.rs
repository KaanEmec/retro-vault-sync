//! Names that a drive accepts.
//!
//! An export or import asks with the relative path of every file it wants to write. The answer is
//! the path to write instead, and which files would land on each other.
//! The same mapping must be applied to playlists, cue sheets and artwork.
//! Names come from the files, never from an edited title.

use std::collections::{BTreeMap, HashMap};
use unicode_normalization::UnicodeNormalization;

#[cfg(test)]
mod tests;

/// A file system, or the rules of the system that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileSystem {
    Fat32,
    ExFat,
    Ntfs,
    Apfs,
    Ext4,
    Android,
}

impl FileSystem {
    /// From the name an operating system reports for a drive.
    pub fn parse(name: &str) -> Option<FileSystem> {
        Some(match name.to_ascii_lowercase().as_str() {
            "fat32" | "vfat" | "msdos" | "fat" => FileSystem::Fat32,
            "exfat" => FileSystem::ExFat,
            "ntfs" | "ntfs3" => FileSystem::Ntfs,
            "apfs" | "hfs" => FileSystem::Apfs,
            "ext2" | "ext3" | "ext4" | "btrfs" | "xfs" | "f2fs" => FileSystem::Ext4,
            _ => return None,
        })
    }

    fn windows_names(self) -> bool {
        matches!(self, FileSystem::Fat32 | FileSystem::ExFat | FileSystem::Ntfs)
    }

    fn forbids(self, c: char) -> bool {
        let fat_like = self.windows_names() || self == FileSystem::Android;
        c.is_ascii_control() || (fat_like && "\"*:<>?\\|".contains(c))
    }

    fn ignores_case(self) -> bool {
        self != FileSystem::Ext4
    }

    /// NTFS counts UTF-16 units. Cards are read by Linux and Android devices, which count
    /// UTF-8 bytes, so every other choice is held to bytes.
    fn length(self, text: &str) -> usize {
        match self {
            FileSystem::Ntfs => text.encode_utf16().count(),
            _ => text.len(),
        }
    }
}

/// For the vault: it moves between computers, so its names must fit on all of them.
pub const ANY_DRIVE: &[FileSystem] = &[FileSystem::ExFat, FileSystem::Ntfs, FileSystem::Apfs];

const NAME_LIMIT: usize = 255;
/// Room kept for the file type, so that `Game.gb` and `Game.webp` are cut alike.
const TYPE_ROOM: usize = 5;

#[derive(Debug, Clone)]
pub struct Planned {
    /// Relative to the vault or the export root, with `/`.
    pub path: String,
    /// The name is part of how the game works (arcade sets, ScummVM, MSU-1).
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// Final path of each input, in input order.
    pub paths: Vec<String>,
    /// Groups of inputs that would be one file, or a file and a folder.
    pub clashes: Vec<Vec<usize>>,
    /// Locked files that the drive can't hold under their name.
    pub refused: Vec<usize>,
}

/// Plans names that satisfy every one of `rules`, such as `[ExFat, Android]`.
pub fn plan(files: &[Planned], rules: &[FileSystem]) -> Names {
    let mut paths = vec![String::new(); files.len()];
    let mut refused = Vec::new();
    let mut folders = HashMap::new();
    // Locked files first: their folder spelling is the one that must stay.
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&i| !files[i].locked);
    for index in order {
        let file = &files[index];
        let parts: Vec<&str> = file.path.split('/').collect();
        if file.locked && parts.iter().any(|part| safe_name(part, rules) != *part) {
            refused.push(index);
        }
        let mut path = String::new();
        for (depth, part) in parts.iter().enumerate() {
            if !path.is_empty() {
                path.push('/');
            }
            path += &if file.locked { part.to_string() } else { safe_name(part, rules) };
            if depth + 1 < parts.len() {
                let spelled: &mut String =
                    folders.entry(key(&path, rules)).or_insert_with(|| path.clone());
                if !file.locked {
                    path.clone_from(spelled);
                }
            }
        }
        paths[index] = path;
    }
    refused.sort_unstable();
    Names { clashes: clashes(&paths, rules), paths, refused }
}

/// Two paths with the same key are one file at the destination. The writer uses it to
/// compare with what is already there.
pub fn key(path: &str, rules: &[FileSystem]) -> String {
    if !rules.iter().any(|r| r.ignores_case()) {
        return path.to_string();
    }
    // Most names. Composing the letters of a million paths takes seconds.
    if path.is_ascii() {
        return path.to_ascii_lowercase();
    }
    composed(path).to_lowercase()
}

/// `é` as one letter, not as `e` and an accent. A Mac's drive takes both for the same name and
/// others don't, so the vault uses only this one.
pub fn composed(path: &str) -> String {
    if path.is_ascii() { path.into() } else { path.nfc().collect() }
}

fn clashes(paths: &[String], rules: &[FileSystem]) -> Vec<Vec<usize>> {
    let mut files: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, path) in paths.iter().enumerate() {
        files.entry(key(path, rules)).or_default().push(index);
    }
    // A file that another path needs as a folder.
    let mut as_folder: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (path, indexes) in &files {
        for (end, _) in path.match_indices('/') {
            if let Some((folder, _)) = files.get_key_value(&path[..end]) {
                as_folder.entry(folder).or_default().extend(indexes);
            }
        }
    }
    files
        .iter()
        .filter_map(|(path, indexes)| {
            let inside = as_folder.get(path.as_str());
            let mut group = indexes.clone();
            group.extend(inside.into_iter().flatten());
            (group.len() > 1).then_some(group)
        })
        .collect()
}

/// Whether a drive with these rules holds a file of this name as it is.
pub fn holds(name: &str, rules: &[FileSystem]) -> bool {
    !name.contains('/') && safe_name(name, rules) == name
}

/// One name as `rules` allow it.
pub(crate) fn safe_name(name: &str, rules: &[FileSystem]) -> String {
    if matches!(name, "" | "." | "..") {
        return "_".into();
    }
    let mut safe: String =
        name.chars().map(|c| if rules.iter().any(|r| r.forbids(c)) { '_' } else { c }).collect();
    if rules.iter().any(|r| r.windows_names()) {
        // Windows drops these silently, so the file would not be found again.
        let kept = safe.trim_end_matches(['.', ' ']).len();
        if kept < safe.len() {
            safe.truncate(kept);
            if safe.is_empty() {
                safe.push('_');
            }
        }
        if let Some(end) = reserved_end(&safe) {
            safe.insert(end, '_');
        }
    }
    shortened(safe, rules)
}

/// Where the device name ends, if the name is one. Windows reserves it with any type.
fn reserved_end(name: &str) -> Option<usize> {
    let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let upper = base.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|p| {
        upper.strip_prefix(p).is_some_and(|n| {
            n.chars().count() == 1 && n.chars().all(|c| c.is_ascii_digit() || "¹²³".contains(c))
        })
    });
    (numbered || ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())).then_some(base.len())
}

/// Cuts from the middle, as Android does, so that `(Disc 2)` survives at the end.
fn shortened(name: String, rules: &[FileSystem]) -> String {
    let length = |text: &str| rules.iter().map(|r| r.length(text)).max().unwrap_or(0);
    let dot =
        name.rfind('.').filter(|&dot| dot > 0 && name.len() - dot <= 16).unwrap_or(name.len());
    let (stem, kind) = name.split_at(dot);
    let room = NAME_LIMIT - length(kind).max(TYPE_ROOM);
    if length(stem) <= room {
        return name;
    }
    let chars: Vec<char> = stem.chars().collect();
    let mut size = 3; // the "..."
    let mut fits = |c: &char| {
        size += length(c.encode_utf8(&mut [0; 4]));
        size <= room
    };
    let tail: Vec<char> = chars.iter().rev().take(40).copied().take_while(&mut fits).collect();
    let head: String = chars[..chars.len() - tail.len()].iter().copied().take_while(fits).collect();
    let tail: String = tail.into_iter().rev().collect();
    format!("{head}...{tail}{kind}")
}
