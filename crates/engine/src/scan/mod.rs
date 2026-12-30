//! Lists the files of a source. It only reads, and it never follows a link out of the source.

pub(crate) mod archive;
#[cfg(test)]
mod tests;

pub use archive::Member;

use crate::error::IoPath;
use crate::progress::Progress;
use crate::{Error, Result};
use formats::model::Note;
use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Links inside links that are followed. Loops end earlier, this ends a web of links.
const MAX_LINKS_DEEP: usize = 8;

#[derive(Debug, Clone)]
pub struct Scan {
    pub root: PathBuf,
    /// Sorted by path.
    pub files: Vec<FoundFile>,
    /// What was left out or can't be used, and why.
    pub notes: Vec<Note>,
    /// False when the scan was stopped. `files` then holds what was found until then.
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundFile {
    /// Relative to the root, with `/`.
    pub path: String,
    pub size: u64,
    pub modified: SystemTime,
    /// The real file, when this one was reached through a link.
    pub link_to: Option<String>,
    /// Contents of a zip or 7z file that could be listed and is safe.
    pub members: Option<Vec<Member>>,
}

impl Scan {
    pub fn full_path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    pub fn find(&self, path: &str) -> Option<&FoundFile> {
        let at = self.files.binary_search_by(|file| file.path.as_str().cmp(path)).ok()?;
        self.files.get(at)
    }

    /// All files below a folder. `""` is the root.
    pub fn below(&self, folder: &str) -> &[FoundFile] {
        if folder.is_empty() {
            return &self.files;
        }
        let prefix = format!("{folder}/");
        let start = self.files.partition_point(|file| file.path < prefix);
        let len = self.files[start..].partition_point(|file| file.path.starts_with(&prefix));
        &self.files[start..start + len]
    }
}

/// Lists everything below `root`. Problems with single files become notes.
pub fn scan(root: &Path, progress: &dyn Progress) -> Result<Scan> {
    // `./a//b` and `a/./b` are the same source.
    let root: PathBuf = root.components().collect();
    let real_root = fs::canonicalize(&root).at(&root)?;
    fs::read_dir(&root).at(&root)?;
    let started = SystemTime::now();
    let mut walk = Walk {
        real_root: real_root.clone(),
        scan: Scan { root, files: Vec::new(), notes: Vec::new(), complete: true },
        trail: BTreeSet::new(),
        links: 0,
        progress,
    };
    match walk.folder("", &real_root) {
        Ok(()) => {}
        Err(Error::Cancelled) => walk.scan.complete = false,
        Err(other) => return Err(other),
    }
    let mut scan = walk.scan;
    scan.files.sort_by(|a, b| a.path.cmp(&b.path));
    note_changes(&mut scan, started);
    Ok(scan)
}

/// One file outside a scan, such as one the person points to. Its path is only its name.
pub(crate) fn single(path: &Path) -> Result<FoundFile> {
    let meta = fs::metadata(path).at(path)?;
    let name = path.file_name().and_then(|name| name.to_str());
    let Some(name) = name.filter(|_| meta.is_file()) else {
        return Err(Error::Refused(format!("{} is not an ordinary file", path.display())));
    };
    Ok(FoundFile {
        path: name.to_string(),
        size: meta.len(),
        modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        link_to: None,
        members: archive::is_archive(name).then(|| archive::list(path).ok()).flatten(),
    })
}

struct Walk<'a> {
    real_root: PathBuf,
    scan: Scan,
    /// Real folders from the root to the current one.
    trail: BTreeSet<PathBuf>,
    links: usize,
    progress: &'a dyn Progress,
}

impl Walk<'_> {
    /// Fails only when the scan is stopped.
    fn folder(&mut self, path: &str, real: &Path) -> Result<()> {
        if !self.trail.insert(real.to_path_buf()) {
            self.note("link-loop", path, "This link leads back to a folder that contains it.");
            return Ok(());
        }
        match fs::read_dir(real) {
            Ok(children) => {
                for child in children {
                    self.progress.check()?;
                    match child {
                        Ok(child) => self.child(path, real, &child)?,
                        Err(e) => self.note("unreadable", path, &e.to_string()),
                    }
                }
            }
            Err(e) => self.note("unreadable", path, &e.to_string()),
        }
        self.trail.remove(real);
        Ok(())
    }

    fn child(&mut self, folder: &str, real_folder: &Path, child: &fs::DirEntry) -> Result<()> {
        let os_name = child.file_name();
        let Some(name) = os_name.to_str() else {
            let path = join(folder, &os_name.to_string_lossy());
            self.note("unreadable", &path, "The name isn't valid text.");
            return Ok(());
        };
        if is_leftover(name) {
            return Ok(());
        }
        let path = join(folder, name);
        if is_key_file(name) {
            self.note_keys(&path);
            return Ok(());
        }
        self.progress.report("scan", self.scan.files.len() as u64, 0, &path);

        let mut real = real_folder.join(name);
        let is_link = child.file_type().is_ok_and(|kind| kind.is_symlink());
        if is_link {
            match fs::canonicalize(&real) {
                Ok(target) if target.starts_with(&self.real_root) => real = target,
                Ok(_) => {
                    self.note("link-outside", &path, "This link leads out of the chosen folder.");
                    return Ok(());
                }
                Err(e) => {
                    self.note("unreadable", &path, &format!("This link leads nowhere: {e}"));
                    return Ok(());
                }
            }
            if self.links == MAX_LINKS_DEEP {
                self.note("link-loop", &path, "Too many links lead to further links.");
                return Ok(());
            }
        }
        self.links += usize::from(is_link);
        let result = match fs::metadata(&real) {
            Ok(meta) if meta.is_dir() => self.folder(&path, &real),
            Ok(meta) => {
                self.file(path, &real, &meta);
                Ok(())
            }
            Err(e) => {
                self.note("unreadable", &path, &e.to_string());
                Ok(())
            }
        };
        self.links -= usize::from(is_link);
        result
    }

    fn file(&mut self, path: String, real: &Path, meta: &Metadata) {
        // Pipes and devices would block when opened.
        if !meta.is_file() {
            return self.note("unreadable", &path, "This is not an ordinary file.");
        }
        let content = match File::open(real) {
            Ok(content) => content,
            Err(e) => return self.note("unreadable", &path, &e.to_string()),
        };
        if file_name(&path).eq_ignore_ascii_case("keys.txt") && holds_keys(content) {
            return self.note_keys(&path);
        }
        let members = archive::is_archive(&path).then(|| archive::list(real));
        if let Some(Err(e)) = &members {
            self.note("unsafe-archive", &path, &format!("This archive is kept closed: {e}."));
        }
        let relative = real.strip_prefix(&self.real_root).ok().and_then(slashed);
        self.scan.files.push(FoundFile {
            size: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            link_to: relative.filter(|real| self.links > 0 && *real != path),
            members: members.and_then(std::io::Result::ok),
            path,
        });
    }

    fn note_keys(&mut self, path: &str) {
        self.note("key-file", path, "Key files are never copied.");
    }

    fn note(&mut self, code: &str, path: &str, text: &str) {
        self.scan.notes.push(note(code, self.scan.full_path(path), text));
    }
}

/// Only a file that is being written can change under the scan, and it has a fresh time.
/// So the others needn't be looked at twice.
fn note_changes(scan: &mut Scan, started: SystemTime) {
    let fresh = started.checked_sub(Duration::from_secs(60)).unwrap_or(started);
    let changed: Vec<PathBuf> = scan
        .files
        .iter()
        .map(|file| (file, scan.full_path(&file.path)))
        .filter(|(file, path)| {
            let now = fs::metadata(path);
            let same = |now: &Metadata| {
                now.len() == file.size && now.modified().is_ok_and(|m| m == file.modified)
            };
            file.modified >= fresh && !now.is_ok_and(|now| same(&now))
        })
        .map(|(_, path)| path)
        .collect();
    let text = "This file changed while it was read. Scan again when it is finished.";
    scan.notes.extend(changed.into_iter().map(|path| note("changed", path, text)));
}

pub(crate) fn note(code: &str, path: PathBuf, text: &str) -> Note {
    Note { code: code.into(), path: Some(path), text: text.into() }
}

/// Files that systems and launchers leave behind and make again.
fn is_leftover(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "$recycle.bin",
        "#recycle",
        "@eadir",
        "__macosx",
        ".apdisk",
        ".directory",
        ".documentrevisions-v100",
        ".ds_store",
        ".fseventsd",
        ".localized",
        ".nomedia",
        ".spotlight-v100",
        ".stfolder",
        ".temporaryitems",
        ".thumbnails",
        ".trashes",
        "desktop.ini",
        "ehthumbs.db",
        "lost.dir",
        "lost+found",
        "recycler",
        "system volume information",
        "thumbs.db",
    ];
    let name = name.to_lowercase();
    // `GBA_cache6.db` is the game list cache of Onion, Miyoo and TrimUI.
    let list_cache = name
        .strip_suffix(".db")
        .and_then(|stem| stem.rsplit_once("_cache"))
        .is_some_and(|(_, version)| version.parse::<u8>().is_ok());
    name.starts_with("._")
        || name.starts_with(".trash-")
        || list_cache
        || NAMES.contains(&name.as_str())
}

/// Console keys. Other `.keys` files are kept: Batocera uses the ending for button layouts.
fn is_key_file(name: &str) -> bool {
    let name = name.to_lowercase();
    let starts = ["prod.keys", "title.keys", "dev.keys", "console.keys", "aes_keys.txt"];
    starts.iter().any(|start| name.starts_with(start)) || name.ends_with(".dkey")
}

/// Cemu keeps its keys in `keys.txt`: 32 hex digits at the start of a line, then a comment.
/// Other games come with a text of this name, so the content decides. One that can't be read
/// is taken for keys.
fn holds_keys(file: File) -> bool {
    let mut text = Vec::new();
    let read = file.take(1 << 20).read_to_end(&mut text);
    let is_key = |line: &[u8]| {
        let digits = line.trim_ascii_start().iter().take_while(|byte| byte.is_ascii_hexdigit());
        digits.count() == 32
    };
    read.is_err() || text.split(|byte| *byte == b'\n').any(is_key)
}

pub(crate) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

/// The folder of a path, `""` for the root.
pub(crate) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

/// Lower case, without the dot. Empty when there is none.
pub(crate) fn extension(path: &str) -> String {
    let name = file_name(path);
    name.rsplit_once('.').map_or(String::new(), |(_, extension)| extension.to_lowercase())
}

/// Path without its file type.
pub(crate) fn stem(path: &str) -> &str {
    let name_at = path.len() - file_name(path).len();
    path[name_at..].rfind('.').map_or(path, |dot| &path[..name_at + dot])
}

pub(crate) fn slashed(path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path.iter().map(|part| part.to_str()).collect();
    parts.map(|parts| parts.join("/"))
}

/// Reads `reference` as seen from `folder`. Both are relative to the source.
/// `None` when it leads out of the source.
pub fn resolve(folder: &str, reference: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(reference.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}
