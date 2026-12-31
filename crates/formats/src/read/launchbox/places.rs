//! Where a path that LaunchBox wrote is on this computer. LaunchBox writes Windows paths:
//! relative to its own folder, on a drive such as `E:\`, or on a share such as `\\nas\games`.
//! A drive that isn't here, or that has none of its games here, is asked for once, and the answer
//! holds for all its games.

use super::super::{ReadError, is_personal, is_personal_by_name};
use crate::detect::Found;
use crate::paths::is_on_unknown_server;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

pub(crate) enum Place {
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
pub(super) enum Written<'a> {
    /// On a drive or share: `E:\` or `\\nas\games`, then the names below it. `\` is the drive that
    /// LaunchBox itself is on.
    Volume(String, Vec<&'a str>),
    Relative(Vec<&'a str>),
    /// A path of this kind of computer, such as `/home/pi/roms`.
    Native(PathBuf),
    NotAFile,
}

/// The names in a folder by their lower-case form.
type Names = HashMap<String, Vec<OsString>>;

pub(crate) struct Places<'a> {
    pub root: &'a Path,
    moved: &'a BTreeMap<String, PathBuf>,
    /// The drives and shares looked for so far. An unreachable share answers slowly.
    volumes: RefCell<HashMap<String, Option<PathBuf>>>,
    folders: RefCell<HashMap<PathBuf, Rc<Names>>>,
}

impl<'a> Places<'a> {
    pub fn new(found: &'a Found) -> Places<'a> {
        let (volumes, folders) = Default::default();
        Places { root: &found.root, moved: &found.moved, volumes, folders }
    }

    /// For an export, which has no answers of a person about drives.
    pub fn at(root: &'a Path) -> Places<'a> {
        static NONE: BTreeMap<String, PathBuf> = BTreeMap::new();
        let (volumes, folders) = Default::default();
        Places { root, moved: &NONE, volumes, folders }
    }

    pub fn locate(&self, written: &str) -> Place {
        match split(written) {
            Written::NotAFile => Place::NotAFile,
            Written::Native(path) => Place::Here(path),
            Written::Relative(parts) => Place::Here(self.below(self.root, &parts)),
            Written::Volume(volume, parts) => match self.volume(&volume) {
                Some(base) if !base.as_os_str().is_empty() => {
                    Place::Here(self.below(&base, &parts))
                }
                _ => Place::Away(volume),
            },
        }
    }

    /// A folder of artwork, when it is here. It can be on a drive that is here although the games
    /// on it were left out or are elsewhere now.
    pub fn artwork(&self, written: &str) -> Option<PathBuf> {
        let on_drive = || match split(written) {
            Written::Volume(volume, parts) => {
                self.native(&volume).map(|base| self.below(&base, &parts))
            }
            _ => None,
        };
        let known = self.locate(written).file().map(Path::to_path_buf);
        known.filter(|path| path.is_dir()).or_else(|| on_drive().filter(|path| path.is_dir()))
    }

    /// Where the names lead to from a folder. Windows doesn't care about upper and lower case,
    /// so a file is found by any spelling and gets the one it really has.
    pub fn below(&self, base: &Path, parts: &[&str]) -> PathBuf {
        let mut path = base.to_path_buf();
        for part in parts {
            if *part == ".." {
                path.pop();
                continue;
            }
            let names = self.names(&path);
            let same = names.get(&part.to_lowercase());
            let exact = same.and_then(|same| same.iter().find(|name| *name == part));
            match exact.or(same.and_then(|same| same.first())) {
                Some(name) => path.push(name),
                None => path.push(part),
            }
        }
        path
    }

    /// Whether a folder is or holds the LaunchBox folder, a drive or a person's own files, so it
    /// is no game.
    pub fn is_shared(&self, folder: &Path) -> bool {
        self.is_shared_by_name(folder) || is_personal(folder)
    }

    /// The same for a folder that has the name of a game, which can have a `Desktop` in it.
    pub fn is_shared_by_name(&self, folder: &Path) -> bool {
        let holds = |base: &Path| base.starts_with(folder);
        folder.parent().is_none()
            || holds(self.root)
            || self.moved.values().any(|base| holds(base))
            || is_personal_by_name(folder)
    }

    /// Whether a path leads to a file or folder. Asking Windows for each one is slow.
    pub fn is_there(&self, path: &Path) -> bool {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return path.exists();
        };
        let names = self.names(folder);
        let same = names.get(&name.to_string_lossy().to_lowercase());
        same.is_some_and(|same| same.iter().any(|known| known == name))
    }

    fn names(&self, folder: &Path) -> Rc<Names> {
        if let Some(names) = self.folders.borrow().get(folder) {
            return names.clone();
        }
        let mut names = Names::new();
        for child in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = child.file_name();
            names.entry(name.to_string_lossy().to_lowercase()).or_default().push(name);
        }
        names.values_mut().for_each(|same| same.sort());
        let names = Rc::new(names);
        self.folders.borrow_mut().insert(folder.to_path_buf(), names.clone());
        names
    }

    /// Asks for the first drive or share that has none of its games here, although it may be a
    /// drive of this computer. Each item is one game with the paths of its files. Nobody is asked
    /// again about a drive that they left out.
    pub fn check_games<'b>(
        &self,
        games: impl Iterator<Item = Vec<&'b str>>,
    ) -> Result<(), ReadError> {
        struct Drive<'b> {
            games: usize,
            paths: Vec<Vec<&'b str>>,
            has_games: bool,
        }
        let mut drives: BTreeMap<String, Drive> = BTreeMap::new();
        for written in games {
            let mut counted: Vec<String> = Vec::new();
            for written in written {
                let Written::Volume(volume, parts) = split(written) else { continue };
                let drive = drives.entry(volume.clone()).or_insert_with(|| {
                    let left_out = self.answer(&volume).is_some_and(|p| p.as_os_str().is_empty());
                    Drive { games: 0, paths: Vec::new(), has_games: left_out }
                });
                if !counted.contains(&volume) {
                    drive.games += 1;
                    counted.push(volume);
                }
                if !drive.has_games {
                    drive.has_games =
                        self.locate(written).file().is_some_and(|path| self.is_there(path));
                    drive.paths.push(parts);
                }
            }
        }
        let Some((volume, drive)) = drives.into_iter().find(|(_, drive)| !drive.has_games) else {
            return Ok(());
        };
        Err(self.question("games", volume, &drive.paths, Some(drive.games)))
    }

    /// Asks for the first drive or share of artwork that isn't here.
    pub fn check_artwork<'b>(
        &self,
        written: impl Iterator<Item = &'b str>,
    ) -> Result<(), ReadError> {
        let mut away: BTreeMap<String, Vec<Vec<&str>>> = BTreeMap::new();
        for written in written {
            if let Written::Volume(volume, parts) = split(written)
                && self.volume(&volume).is_none()
            {
                away.entry(volume).or_default().push(parts);
            }
        }
        let Some((volume, mut paths)) = away.into_iter().next() else { return Ok(()) };
        // A lone `Videos` is in many places that have nothing to do with it.
        paths.retain(|parts| parts.len() > 1);
        Err(self.question("artwork", volume, &paths, None))
    }

    /// The drives and shares that have none of the artwork folders written for them.
    pub fn without_artwork<'b>(&self, written: impl Iterator<Item = &'b str>) -> Vec<String> {
        let mut drives: BTreeMap<String, bool> = BTreeMap::new();
        for written in written {
            if let Written::Volume(volume, _) = split(written) {
                let has_artwork = drives.entry(volume).or_default();
                *has_artwork = *has_artwork || self.artwork(written).is_some();
            }
        }
        drives.into_iter().filter(|(_, has_artwork)| !has_artwork).map(|(drive, _)| drive).collect()
    }

    fn question(
        &self,
        holds: &'static str,
        configured: String,
        paths: &[Vec<&str>],
        games: Option<usize>,
    ) -> ReadError {
        // The drive may be copied or mounted beside the LaunchBox folder. A person may also have
        // chosen the folder of the games on it instead of what stands for the drive.
        let answer = self.answer(&configured).into_iter().flat_map(Path::ancestors);
        let mut bases = answer.chain(self.root.ancestors()).filter(|p| !p.as_os_str().is_empty());
        let some = &paths[..paths.len().min(20)];
        let suggestion = bases
            .find(|base| some.iter().any(|parts| self.below(base, parts).exists()))
            .map(Path::to_path_buf);
        ReadError::FolderMissing { holds, configured, suggestion, link_to: None, games }
    }

    /// Where a drive or share is here: the person's answer, or the drive itself. An empty path
    /// means that the person left it out.
    fn volume(&self, volume: &str) -> Option<PathBuf> {
        self.answer(volume).map(Path::to_path_buf).or_else(|| self.native(volume))
    }

    fn answer(&self, volume: &str) -> Option<&Path> {
        let mut answers = self.moved.iter();
        answers.find(|(asked, _)| asked.eq_ignore_ascii_case(volume)).map(|(_, path)| &**path)
    }

    fn native(&self, volume: &str) -> Option<PathBuf> {
        if let Some(known) = self.volumes.borrow().get(volume) {
            return known.clone();
        }
        let path = match volume {
            "\\" if cfg!(windows) => self.root.ancestors().last().unwrap_or(self.root).into(),
            _ => PathBuf::from(volume),
        };
        let is_here = path.is_absolute() && !self.is_unknown_server(&path) && path.is_dir();
        let here = is_here.then_some(path);
        self.volumes.borrow_mut().insert(volume.to_string(), here.clone());
        here
    }

    /// A server that only LaunchBox names isn't contacted before the person chose a folder on it.
    pub fn is_unknown_server(&self, share: &Path) -> bool {
        let chosen = self.moved.values().map(PathBuf::as_path).chain([self.root]);
        is_on_unknown_server(share, chosen.filter_map(|folder| folder.ancestors().last()))
    }
}

pub(super) fn split(written: &str) -> Written<'_> {
    let written = written.trim();
    if written.is_empty() || written.contains("://") {
        return Written::NotAFile;
    }
    if let Some(rest) = written.strip_prefix("\\\\").or_else(|| written.strip_prefix("//")) {
        let mut all = parts(rest).into_iter();
        let (server, share) = (all.next().unwrap_or_default(), all.next().unwrap_or_default());
        return Written::Volume(format!("\\\\{server}\\{share}").to_lowercase(), all.collect());
    }
    let bytes = written.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let volume = format!("{}:\\", (bytes[0] as char).to_ascii_uppercase());
        return Written::Volume(volume, parts(&written[2..]));
    }
    if written.starts_with('/') && !cfg!(windows) {
        return Written::Native(PathBuf::from(written));
    }
    if written.starts_with(['\\', '/']) {
        return Written::Volume("\\".into(), parts(written));
    }
    Written::Relative(parts(written))
}

pub(super) fn parts(text: &str) -> Vec<&str> {
    text.split(['\\', '/']).filter(|part| !part.is_empty() && *part != ".").collect()
}

/// The folders that hold the games of one platform: the deepest one for all its games on a
/// drive. Other things can lie there too.
pub(super) fn folders(files: &[PathBuf]) -> Vec<PathBuf> {
    let mut drives: BTreeMap<Option<Component>, Vec<&Path>> = BTreeMap::new();
    for folder in files.iter().filter_map(|file| file.parent()) {
        drives.entry(folder.components().next()).or_default().push(folder);
    }
    drives.values().filter_map(|folders| common(folders)).collect()
}

/// The drive or share of a folder, such as `F:`.
pub(super) fn drive(folder: &Path) -> String {
    folder.components().next().map_or_else(String::new, |drive| {
        let drive = drive.as_os_str().to_string_lossy();
        drive.trim_start_matches(r"\\?\").to_string()
    })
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
