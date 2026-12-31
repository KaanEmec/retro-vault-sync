//! `emulators/<name>.cfg`: where the games and the artwork of an emulator are.

use super::super::card::child;
use super::super::{ReadError, files_in, folders_in, note, read_file};
use crate::attract;
use crate::detect::Found;
use crate::model::Note;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// In the list of file types, it stands for games that are folders.
const FOLDERS: &str = "<DIR>";

#[derive(Default)]
pub(super) struct Emulator {
    pub name: String,
    pub systems: Vec<String>,
    /// The folders with games that are here.
    pub games: Vec<PathBuf>,
    /// File types with their dot, and `<DIR>`.
    types: Vec<String>,
    /// Label and folders, in the order in which the program looks.
    pub artwork: Vec<(String, Vec<PathBuf>)>,
    /// A folder with games that isn't here, as the file names it.
    missing: Option<String>,
    /// The names in each folder with games, in lower case.
    names: Vec<HashMap<String, Vec<String>>>,
}

pub(super) struct Emulators(Vec<Emulator>);

impl Emulators {
    pub fn read(found: &Found, notes: &mut Vec<Note>) -> Emulators {
        let folder = child(&found.root, "emulators");
        let files = folder.map(|folder| files_in(&folder)).unwrap_or_default();
        let mut all = Vec::new();
        for (file, path) in files {
            let Some(name) = file.strip_suffix(".cfg") else { continue };
            match read_file(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    all.extend(Emulator::parse(found, name, &path, &text, notes));
                }
                Err(problem) => notes.push(note("broken-config", &path, problem)),
            }
        }
        Emulators(all)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Emulator> {
        self.0.iter()
    }

    /// The program opens the file by this name, and Windows ignores case there.
    pub fn get(&self, name: &str) -> Option<&Emulator> {
        let exact = self.0.iter().find(|emulator| emulator.name == name);
        exact.or_else(|| self.0.iter().find(|e| e.name.eq_ignore_ascii_case(name)))
    }

    /// When no list leads to a folder with games here, the library comes from another computer,
    /// and the person has to say where the games are.
    pub fn need_one_folder<'a>(
        &self,
        lines: impl Iterator<Item = &'a str>,
    ) -> Result<(), ReadError> {
        let mut missing = None;
        for line in lines {
            let values = attract::values(line);
            let emulator = values.get(attract::EMULATOR).and_then(|name| self.get(name));
            match emulator {
                Some(emulator) if !emulator.games.is_empty() => return Ok(()),
                Some(emulator) => missing = missing.or(emulator.missing.clone()),
                None => {}
            }
        }
        match missing {
            Some(configured) => {
                Err(ReadError::FolderMissing { holds: "games", configured, suggestion: None })
            }
            None => Ok(()),
        }
    }
}

impl Emulator {
    fn parse(
        found: &Found,
        name: &str,
        file: &Path,
        text: &str,
        notes: &mut Vec<Note>,
    ) -> Option<Emulator> {
        let mut settings: HashMap<&str, &str> = HashMap::new();
        let mut labels: Vec<(String, Vec<String>)> = Vec::new();
        for (key, value) in text.lines().filter_map(attract::setting) {
            if key != "artwork" {
                settings.insert(key, value);
                continue;
            }
            let (label, folders) = attract::artwork(value);
            match labels.iter_mut().find(|(known, _)| known == label) {
                Some((_, known)) => known.extend(folders),
                None => labels.push((label.to_string(), folders)),
            }
        }
        let value = |key: &str| settings.get(key).copied().unwrap_or_default();
        if value("info_source") == "steam" {
            let text = "These are games of Steam, which have no files to copy.";
            notes.push(note("not-games", file, text));
            return None;
        }
        // Without a folder to work in, a relative path starts where the program does.
        let start = match value("workdir").replace("[emulator]", name) {
            workdir if workdir.is_empty() => found.root.clone(),
            // `../roms` below a folder that is missing here still leads somewhere.
            workdir => locate(found, &found.root, &workdir)
                .unwrap_or_else(|| join(&found.root, &workdir.replace('\\', "/"))),
        };
        let place = |written: &String| locate(found, &start, &written.replace("[emulator]", name));
        let mut emulator = Emulator {
            name: name.to_string(),
            systems: attract::list(value("system")),
            types: attract::list(value("romext")),
            ..Emulator::default()
        };
        for written in attract::list(value("rompath")) {
            match place(&written) {
                Some(folder) if !emulator.games.contains(&folder) => {
                    emulator.names.push(names(&folder, &emulator.types));
                    emulator.games.push(folder);
                }
                Some(_) => {}
                None => emulator.missing = emulator.missing.or(Some(written)),
            }
        }
        for (label, folders) in labels {
            let folders = folders.iter().filter_map(place).collect();
            emulator.artwork.push((label, folders));
        }
        Some(emulator)
    }

    /// The folder and the file of a game. When the game is nowhere, the file that would be it.
    /// `None` without any folder.
    pub fn find(&self, name: &str) -> Option<(&PathBuf, PathBuf)> {
        for (folder, names) in self.games.iter().zip(&self.names) {
            let fits = |file: &&String| self.fits(folder, file, name);
            let found = names.get(&name.to_lowercase()).into_iter().flatten().filter(fits);
            // The program starts the file with the shortest name.
            let other_case = |file: &String| !file.starts_with(name);
            if let Some(file) = found.min_by_key(|file| (other_case(file), file.len())) {
                return Some((folder, folder.join(file)));
            }
        }
        let kind = self.types.iter().find(|kind| *kind != FOLDERS).map_or("", String::as_str);
        let folder = self.games.first()?;
        Some((folder, folder.join(format!("{name}{kind}"))))
    }

    fn fits(&self, folder: &Path, file: &str, name: &str) -> bool {
        let kind = file.get(name.len()..).unwrap_or_default();
        self.types.iter().any(|known| match known.as_str() {
            FOLDERS => kind.is_empty() && folder.join(file).is_dir(),
            known => known.eq_ignore_ascii_case(kind),
        })
    }
}

/// Files by their name without each of the types, and folders by their name.
fn names(folder: &Path, types: &[String]) -> HashMap<String, Vec<String>> {
    let mut names: HashMap<String, Vec<String>> = HashMap::new();
    for (file, _) in files_in(folder) {
        let lower = file.to_lowercase();
        for kind in types {
            if let Some(name) = lower.strip_suffix(&kind.to_lowercase()) {
                names.entry(name.to_string()).or_default().push(file.clone());
            }
        }
    }
    if types.iter().any(|kind| kind == FOLDERS) {
        for (name, _) in folders_in(folder) {
            names.entry(name.to_lowercase()).or_default().push(name);
        }
    }
    names
}

/// A folder that a file of the program names, if it is here. The library may come from another
/// computer, where it was in another place.
fn locate(found: &Found, start: &Path, written: &str) -> Option<PathBuf> {
    let written = written.trim();
    let root = found.root.as_path();
    let real = |path: PathBuf| path.is_dir().then_some(path);
    let answers =
        found.moved.iter().filter_map(|(old, new)| super::super::carry(old, new, written));
    if let Some(folder) =
        found.moved.get(written).cloned().into_iter().chain(answers).find_map(real)
    {
        return Some(folder);
    }
    let slashed = written.replace('\\', "/");
    let slashed = slashed.trim_end_matches('/');
    if let Some(rest) = ["$HOME", "~"].iter().find_map(|home| slashed.strip_prefix(home)) {
        // The library is `~/.attract`, whatever a copy of it is called.
        let rest = rest.trim_start_matches('/');
        let inside = rest.strip_prefix(".attract").map(|rest| rest.trim_start_matches('/'));
        return match inside {
            Some(rest) => real(join(root, rest)),
            None => real(join(root.parent()?, rest)),
        };
    }
    if let Some(rest) = slashed.strip_prefix("$PROGDIR") {
        return real(join(root, rest.trim_start_matches('/')));
    }
    let is_absolute = slashed.starts_with('/') || slashed.as_bytes().get(1) == Some(&b':');
    if !is_absolute {
        return (!slashed.is_empty()).then(|| join(start, slashed)).and_then(real);
    }
    // Only a path that means the same on this computer, which `/roms` on Windows doesn't.
    let here = Some(PathBuf::from(written)).filter(|path| path.is_absolute()).and_then(real);
    here.or_else(|| {
        let parts: Vec<&str> = slashed.split('/').filter(|part| !part.is_empty()).collect();
        // The longest end of the path that is a folder of the library, or of the one above.
        let end = |base: &Path, least: usize| {
            let starts = 0..(parts.len() + 1).saturating_sub(least);
            starts.into_iter().find_map(|start| real(join(base, &parts[start..].join("/"))))
        };
        end(root, 1).or_else(|| end(root.parent()?, 2))
    })
}

/// `../roms/snes` below a folder, without the dots.
fn join(folder: &Path, path: &str) -> PathBuf {
    let mut joined = folder.to_path_buf();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                joined.pop();
            }
            name => joined.push(name),
        }
    }
    joined
}
