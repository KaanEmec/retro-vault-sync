//! Where a path that LaunchBox wrote is on this computer. LaunchBox writes Windows paths:
//! relative to its own folder, on a drive such as `E:\`, or on a share such as `\\nas\games`.
//! A drive that isn't here is asked for once, and the answer holds for all its games.

use super::super::ReadError;
use crate::detect::Found;
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub(super) enum Place {
    Here(PathBuf),
    /// On a drive or share that isn't here, or that the person left out.
    Away(String),
    /// A web address or a store's link, such as `steam://rungameid/1`.
    NotAFile,
}

impl Place {
    pub fn file(&self) -> Option<&Path> {
        match self {
            Place::Here(path) => Some(path),
            _ => None,
        }
    }
}

/// A path as LaunchBox wrote it, split into its parts.
enum Written<'a> {
    /// On a drive or share: `E:\` or `\\nas\games`, then the names below it.
    Volume(String, Vec<&'a str>),
    Relative(Vec<&'a str>),
    /// A path of this kind of computer, such as `/home/pi/roms`.
    Native(PathBuf),
    NotAFile,
}

pub(super) struct Places<'a> {
    pub root: &'a Path,
    moved: &'a BTreeMap<String, PathBuf>,
}

impl<'a> Places<'a> {
    pub fn new(found: &'a Found) -> Places<'a> {
        Places { root: &found.root, moved: &found.moved }
    }

    pub fn locate(&self, written: &str) -> Place {
        match split(written) {
            Written::NotAFile => Place::NotAFile,
            Written::Native(path) => Place::Here(path),
            Written::Relative(parts) => Place::Here(below(self.root, &parts)),
            Written::Volume(volume, parts) => match self.volume(&volume) {
                Some(base) if !base.as_os_str().is_empty() => Place::Here(below(&base, &parts)),
                _ => Place::Away(volume),
            },
        }
    }

    /// The first drive or share among the paths that isn't here and that nobody answered for,
    /// as a question. `holds` is `games` or `artwork`.
    pub fn check<'b>(
        &self,
        written: impl Iterator<Item = &'b str>,
        holds: &'static str,
    ) -> Result<(), ReadError> {
        let mut away: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for written in written {
            if let Written::Volume(volume, parts) = split(written)
                && self.volume(&volume).is_none()
            {
                away.entry(volume).or_insert(parts);
            }
        }
        let Some((volume, parts)) = away.into_iter().next() else { return Ok(()) };
        // The drive may be copied or mounted beside the LaunchBox folder.
        let suggestion = self.root.ancestors().find(|base| below(base, &parts).exists());
        Err(ReadError::FolderMissing {
            holds,
            configured: volume,
            suggestion: suggestion.map(Path::to_path_buf),
            games: None,
        })
    }

    /// Where a drive or share is here: the person's answer, or the drive itself. An empty path
    /// means that the person left it out.
    fn volume(&self, volume: &str) -> Option<PathBuf> {
        let answer = self.moved.iter().find(|(asked, _)| asked.eq_ignore_ascii_case(volume));
        let native = PathBuf::from(volume);
        let here = || (native.is_absolute() && native.is_dir()).then(|| native.clone());
        answer.map(|(_, path)| path.clone()).or_else(here)
    }
}

fn split(written: &str) -> Written<'_> {
    let written = written.trim();
    if written.is_empty() || written.contains("://") {
        return Written::NotAFile;
    }
    if let Some(rest) = written.strip_prefix("\\\\").or_else(|| written.strip_prefix("//")) {
        let mut all = parts(rest).into_iter();
        let (server, share) = (all.next().unwrap_or_default(), all.next().unwrap_or_default());
        return Written::Volume(format!("\\\\{server}\\{share}"), all.collect());
    }
    let bytes = written.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let volume = format!("{}:\\", (bytes[0] as char).to_ascii_uppercase());
        return Written::Volume(volume, parts(&written[2..]));
    }
    if written.starts_with('/') {
        return Written::Native(PathBuf::from(written));
    }
    Written::Relative(parts(written))
}

fn parts(text: &str) -> Vec<&str> {
    text.split(['\\', '/']).filter(|part| !part.is_empty() && *part != ".").collect()
}

fn below(base: &Path, parts: &[&str]) -> PathBuf {
    let mut path = base.to_path_buf();
    for part in parts {
        if *part == ".." {
            path.pop();
        } else {
            path.push(part);
        }
    }
    path
}

/// The folders that hold the games of one platform: the deepest one that holds them all,
/// unless that is the root of a drive or holds the LaunchBox folder. Then each folder below it
/// that has games counts. A file directly in such a folder can't be read.
pub(super) fn folders(files: &[&Path], root: &Path) -> Vec<PathBuf> {
    let parents: Vec<&Path> = files.iter().filter_map(|file| file.parent()).collect();
    let mut found = Vec::new();
    gather(&parents, root, &mut found);
    found.sort();
    found.dedup();
    found
}

fn gather(folders: &[&Path], root: &Path, found: &mut Vec<PathBuf>) {
    let Some(common) = common(folders) else { return };
    if common.parent().is_some() && !root.starts_with(&common) {
        found.push(common);
        return;
    }
    let mut below: HashMap<OsString, Vec<&Path>> = HashMap::new();
    for folder in folders {
        let next = folder.strip_prefix(&common).ok().and_then(|rest| rest.components().next());
        if let Some(next) = next {
            below.entry(next.as_os_str().to_owned()).or_default().push(folder);
        }
    }
    for group in below.values() {
        gather(group, root, found);
    }
}

fn common(folders: &[&Path]) -> Option<PathBuf> {
    let (first, rest) = folders.split_first()?;
    let mut common: Vec<_> = first.components().collect();
    for folder in rest {
        let same = common.iter().zip(folder.components()).take_while(|(a, b)| **a == *b).count();
        common.truncate(same);
    }
    Some(common.iter().collect())
}
