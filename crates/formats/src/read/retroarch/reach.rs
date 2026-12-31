//! What may be read. A path in a list or in the settings is text from anywhere, and a link in the
//! chosen folder can lead anywhere, so links are followed before two paths are compared.

use super::super::kinds;
use crate::paths::is_on_unknown_server;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs::FileType;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

/// The folders that may be read. Each folder below them is looked up and listed once, because
/// Windows opens a file only to say that it exists.
pub(super) struct Reach {
    /// As named, and as it really is.
    bases: Vec<(PathBuf, PathBuf)>,
    folders: RefCell<HashMap<PathBuf, Folder>>,
    names: RefCell<HashMap<PathBuf, Rc<Names>>>,
    /// Links that lead out, for the notes.
    outside: RefCell<BTreeSet<PathBuf>>,
}

#[derive(Debug, Clone)]
pub(super) enum Folder {
    /// Spelled as on the disk.
    Here(PathBuf),
    Outside,
    Missing,
}

impl Reach {
    pub fn new<'a>(bases: impl IntoIterator<Item = &'a Path>) -> Reach {
        let real = |base: &'a Path| Some((base.to_path_buf(), base.canonicalize().ok()?));
        Reach {
            bases: bases.into_iter().filter_map(real).collect(),
            folders: RefCell::default(),
            names: RefCell::default(),
            outside: RefCell::default(),
        }
    }

    /// Whether only the server could say what is there, and nobody chose a folder on it.
    pub fn is_unknown_server(&self, path: &Path) -> bool {
        is_on_unknown_server(path, self.bases.iter().map(|(base, _)| base.as_path()))
    }

    /// Where a path really is, or `None` outside the folders.
    fn real(&self, path: &Path) -> Option<PathBuf> {
        if self.is_unknown_server(path) {
            return None;
        }
        let real = path.canonicalize().ok()?;
        let below = |(base, real_base): &(PathBuf, PathBuf)| {
            let rest = real.strip_prefix(real_base).ok()?;
            Some(if rest.as_os_str().is_empty() { base.clone() } else { base.join(rest) })
        };
        self.bases.iter().find_map(below)
    }

    pub fn is_inside(&self, path: &Path) -> bool {
        self.real(path).is_some()
    }

    /// Whether a file or folder may be read. One that a link leads out to gets a note.
    pub fn holds(&self, path: &Path) -> bool {
        let is_inside = self.is_inside(path);
        if !is_inside && !self.is_unknown_server(path) && path.exists() {
            self.outside.borrow_mut().insert(path.to_path_buf());
        }
        is_inside
    }

    pub fn folder(&self, path: &Path) -> Folder {
        if let Some(folder) = self.folders.borrow().get(path) {
            return folder.clone();
        }
        let folder = match self.real(path) {
            None if self.is_unknown_server(path) => Folder::Outside,
            Some(real) if real.is_dir() => Folder::Here(real),
            None if path.is_dir() => Folder::Outside,
            _ => Folder::Missing,
        };
        self.folders.borrow_mut().insert(path.to_path_buf(), folder.clone());
        folder
    }

    /// The folder at `rest` below `base`, whose names can differ in case.
    pub fn folder_in_any_case(&self, base: &Path, rest: &[&str]) -> Folder {
        let mut path = base.to_path_buf();
        for part in rest {
            let Folder::Here(folder) = self.folder(&path) else { break };
            path =
                self.names(&folder).find(part, true).map_or(folder.join(part), |n| folder.join(n));
        }
        self.folder(&path)
    }

    /// What is in a folder that may be read.
    pub fn names(&self, folder: &Path) -> Rc<Names> {
        if let Some(names) = self.names.borrow().get(folder) {
            return Rc::clone(names);
        }
        let mut names = Names::default();
        for (name, _, kind) in kinds(folder) {
            names.any_case.entry(name.to_lowercase()).or_insert_with(|| name.clone());
            names.exact.insert(name, kind);
        }
        let names = Rc::new(names);
        self.names.borrow_mut().insert(folder.to_path_buf(), Rc::clone(&names));
        names
    }

    /// Names and paths of the files in a folder of the launcher, sorted.
    pub fn files(&self, folder: &Path) -> Vec<(String, PathBuf)> {
        self.children(folder, |kind| kind.is_file(), Path::is_file)
    }

    pub fn folders(&self, folder: &Path) -> Vec<(String, PathBuf)> {
        self.children(folder, |kind| kind.is_dir(), Path::is_dir)
    }

    fn children(
        &self,
        folder: &Path,
        fits: fn(&FileType) -> bool,
        link_fits: fn(&Path) -> bool,
    ) -> Vec<(String, PathBuf)> {
        if !self.holds(folder) {
            return Vec::new();
        }
        let is_wanted = |path: &Path, kind: &FileType| match kind.is_symlink() {
            true => link_fits(path) && self.holds(path),
            false => fits(kind),
        };
        let all = kinds(folder).filter(|(_, path, kind)| is_wanted(path, kind));
        all.map(|(name, path, _)| (name, path)).collect()
    }

    pub fn into_outside(self) -> BTreeSet<PathBuf> {
        self.outside.into_inner()
    }
}

/// The names in a folder.
#[derive(Default)]
pub(super) struct Names {
    exact: HashMap<String, FileType>,
    any_case: HashMap<String, String>,
}

impl Names {
    /// The name as on the disk. The one that is spelled the same goes first.
    pub fn find<'a>(&'a self, name: &'a str, in_any_case: bool) -> Option<&'a str> {
        match self.exact.contains_key(name) {
            true => Some(name),
            false if in_any_case => self.any_case.get(&name.to_lowercase()).map(String::as_str),
            false => None,
        }
    }

    pub fn is_link(&self, name: &str) -> bool {
        self.exact.get(name).is_some_and(FileType::is_symlink)
    }
}

/// Whether this names something in a folder, and is no way out of it. Windows ignores dots and
/// spaces at the end, so `.. ` is `..`, and a drive letter replaces the whole path.
pub(super) fn is_plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None))
        && !name.trim_end_matches(['.', ' ']).is_empty()
}
