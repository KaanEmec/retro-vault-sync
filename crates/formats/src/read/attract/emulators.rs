//! `emulators/<name>.cfg`: where the games and the artwork of an emulator are.

use super::super::card::child;
use super::super::{ReadError, carry, files_in, folders_in, is_personal, note, parts, read_file};
use super::artwork::kind_of;
use crate::attract;
use crate::detect::Found;
use crate::model::Note;
use crate::paths::is_on_unknown_server;
use std::collections::{HashMap, HashSet};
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
    /// The first folder with games that isn't here.
    missing: Option<Elsewhere>,
    /// Artwork folders of another computer.
    artwork_elsewhere: Vec<Elsewhere>,
    /// Artwork folders that would be on this one, but aren't.
    artwork_missing: Vec<String>,
    /// The emulator file.
    file: PathBuf,
    /// The names in each folder with games, in lower case.
    names: Vec<HashMap<String, Vec<String>>>,
}

/// A folder as the emulator file names it, and one that is probably meant.
type Elsewhere = (String, Option<PathBuf>);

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

    /// Asks for the folders that this computer doesn't have, of the emulators in these lines.
    /// With games the first one that is here is enough, because a list says what it left out.
    pub fn need_folders<'a>(
        &self,
        found: &Found,
        lines: impl Iterator<Item = &'a str>,
        notes: &mut Vec<Note>,
    ) -> Result<(), ReadError> {
        let mut seen = HashSet::new();
        let mut used: Vec<&Emulator> = Vec::new();
        for line in lines {
            let values = attract::values(line);
            let Some(name) = values.get(attract::EMULATOR) else { continue };
            if !seen.contains(name) {
                seen.insert(name.clone());
                used.extend(self.get(name));
            }
        }
        let missing = |holds, (configured, suggestion): &Elsewhere| ReadError::FolderMissing {
            holds,
            configured: configured.clone(),
            suggestion: suggestion.clone(),
            link_to: None,
            games: None,
        };
        if used.iter().all(|emulator| emulator.games.is_empty())
            && let Some(folder) = used.iter().find_map(|emulator| emulator.missing.as_ref())
        {
            return Err(missing("games", folder));
        }
        // An empty path is the answer for leaving artwork out. There can be a folder for each
        // label of each emulator, so it is asked only once.
        let is_left_out = found.moved.values().any(|path| path.as_os_str().is_empty());
        for emulator in used.iter().filter(|emulator| !emulator.games.is_empty()) {
            let elsewhere = &emulator.artwork_elsewhere;
            if let Some(folder) = elsewhere.first().filter(|_| !is_left_out) {
                return Err(missing("artwork", folder));
            }
            let names = elsewhere.iter().map(|(name, _)| name).chain(&emulator.artwork_missing);
            let names: Vec<&str> = names.map(String::as_str).collect();
            if !names.is_empty() {
                let text = format!("These artwork folders aren't here: {}.", names.join(", "));
                notes.push(note("artwork-folder-missing", &emulator.file, text));
            }
        }
        Ok(())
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
        let root = found.root.as_path();
        let mut is_start_here = true;
        let start = match value("workdir").replace("[emulator]", name) {
            workdir if workdir.is_empty() => root.to_path_buf(),
            workdir => match locate(found, (root, true), &workdir) {
                Place::Here(folder) => folder,
                // `../roms` below a folder that is missing here can still lead somewhere.
                _ => {
                    is_start_here = false;
                    join(root, &workdir.replace('\\', "/"))
                }
            },
        };
        let place = |written: &str| locate(found, (&start, is_start_here), written);
        let named = |written: String| written.replace("[emulator]", name);
        let mut emulator = Emulator {
            name: name.to_string(),
            systems: attract::list(value("system")),
            types: attract::list(value("romext")),
            file: file.to_path_buf(),
            ..Emulator::default()
        };
        // How another computer names the folder of the library.
        let mut library: Vec<String> = Vec::new();
        for written in attract::list(value("rompath")).into_iter().map(named) {
            match place(&written) {
                Place::Here(folder) => {
                    if let Ok(inside) = folder.strip_prefix(root) {
                        let parts = parts(&written);
                        let above = parts.len().saturating_sub(inside.components().count());
                        library = parts[..above].iter().map(|part| part.to_string()).collect();
                    }
                    if !emulator.games.contains(&folder) {
                        emulator.names.push(names(&folder, &emulator.types));
                        emulator.games.push(folder);
                    }
                }
                Place::Missing(_) => emulator.missing = emulator.missing.or(Some((written, None))),
                Place::Elsewhere(near) => {
                    emulator.missing = emulator.missing.or(Some((written, near)));
                }
            }
        }
        for (label, folders) in labels {
            let mut here = Vec::new();
            for written in folders.into_iter().map(named) {
                let start = parts(&written).into_iter().take(library.len());
                let is_inside = !library.is_empty() && start.eq(&library);
                match place(&written) {
                    Place::Here(folder) => here.push(folder),
                    // A folder of the library for which nobody has artwork yet.
                    Place::Elsewhere(_) if is_inside => {}
                    Place::Missing(path) if path.starts_with(root) => {}
                    Place::Elsewhere(near) => emulator.artwork_elsewhere.push((written, near)),
                    Place::Missing(_) => emulator.artwork_missing.push(written),
                }
            }
            emulator.artwork.push((label, here));
        }
        emulator.add_scraped(root);
        Some(emulator)
    }

    /// The program puts the artwork that it downloads into `scraper/<emulator>/<label>`, and
    /// looks there after the folders of the emulator file, also for a label that isn't in it.
    fn add_scraped(&mut self, root: &Path) {
        let scraper = child(root, "scraper").and_then(|folder| child(&folder, &self.name));
        let Some(scraper) = scraper else { return };
        for (folder, path) in folders_in(&scraper) {
            if folder.eq_ignore_ascii_case("overview") {
                continue;
            }
            // The program shows the front there even for a label such as `boxback`.
            let looks_here = |label: &str| {
                let scraped = match label {
                    label if label.contains("box") => "flyer",
                    "banner" => "marquee",
                    label => label,
                };
                folder.eq_ignore_ascii_case(scraped) && kind_of(label) == kind_of(&folder)
                    || folder.eq_ignore_ascii_case("video") && label == "snap"
            };
            let mut is_known = false;
            for (_, places) in self.artwork.iter_mut().filter(|(label, _)| looks_here(label)) {
                is_known = true;
                places.push(path.clone());
            }
            if !is_known {
                self.artwork.push((folder, vec![path]));
            }
        }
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

    /// Whether a file has one of the types that the program looks for.
    pub fn takes(&self, file: &str) -> bool {
        let file = file.to_lowercase();
        self.types.iter().any(|kind| kind != FOLDERS && file.ends_with(&kind.to_lowercase()))
    }

    /// The program makes a list of every folder in the folder with games. Where that is a home
    /// folder, its `Documents` is no game, and neither is the library itself.
    fn is_game(&self, folder: &Path) -> bool {
        folder.is_dir() && !self.file.starts_with(folder) && !is_personal(folder)
    }

    fn fits(&self, folder: &Path, file: &str, name: &str) -> bool {
        let kind = file.get(name.len()..).unwrap_or_default();
        self.types.iter().any(|known| match known.as_str() {
            FOLDERS => kind.is_empty() && self.is_game(&folder.join(file)),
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

enum Place {
    Here(PathBuf),
    /// It would be here on this computer, but it isn't.
    Missing(PathBuf),
    /// The path is one of another computer. Holds a folder that is probably meant.
    Elsewhere(Option<PathBuf>),
}

/// A folder that an emulator file names. The library may come from another computer, where it
/// was in another place. `start` is where a relative path begins, and whether that is known.
fn locate(found: &Found, start: (&Path, bool), written: &str) -> Place {
    let written = written.trim();
    let root = found.root.as_path();
    let real = |path: PathBuf| (path.is_absolute() && path.is_dir()).then_some(path);
    let known = |path: PathBuf| match real(path.clone()) {
        Some(folder) => Place::Here(folder),
        None => Place::Missing(path),
    };
    let answers = found.moved.iter().filter_map(|(old, new)| carry(old, new, written));
    let answers = found.moved.get(written).cloned().into_iter().chain(answers);
    if let Some(folder) = answers.into_iter().find_map(real) {
        return Place::Here(folder);
    }
    let slashed = written.replace('\\', "/");
    let slashed = slashed.trim_end_matches('/');
    // The library is `~/.attract`, or on Windows the folder of the program, and then nobody
    // knows where the home folder was.
    let is_in_home = root.file_name().is_some_and(|name| name == ".attract");
    let above = root.parent().unwrap_or(root);
    // The longest end of the path that is a folder there.
    let end = |base: &Path, parts: &[&str], least: usize| {
        let mut starts = 0..(parts.len() + 1).saturating_sub(least);
        starts.find_map(|start| real(join(base, &parts[start..].join("/"))))
    };
    let elsewhere = |path: &str| {
        let parts = parts(path);
        Place::Elsewhere(end(root, &parts, 1).or_else(|| end(above, &parts, 1)))
    };
    if let Some(rest) = ["$HOME", "~"].iter().find_map(|home| slashed.strip_prefix(home)) {
        let rest = rest.trim_start_matches('/');
        return match rest.strip_prefix(".attract") {
            Some(inside) if inside.is_empty() || inside.starts_with('/') => {
                known(join(root, inside))
            }
            _ if is_in_home => known(join(above, rest)),
            _ => elsewhere(rest),
        };
    }
    if let Some(rest) = slashed.strip_prefix("$PROGDIR") {
        return known(join(root, rest));
    }
    // `%APPDATA%/roms`
    if let Some((_, rest)) = slashed.strip_prefix('%').and_then(|rest| rest.split_once('%')) {
        return elsewhere(rest);
    }
    let is_absolute = slashed.starts_with('/') || slashed.as_bytes().get(1) == Some(&b':');
    if !is_absolute {
        return match known(join(start.0, slashed)) {
            Place::Missing(_) if !start.1 => elsewhere(slashed),
            place => place,
        };
    }
    // Only a path that means the same on this computer, which `/roms` on Windows doesn't.
    let here = PathBuf::from(written);
    // Another folder on the server of the library contacts no new one.
    let share = root.ancestors().last();
    let chosen = share.into_iter().chain(found.moved.values().map(PathBuf::as_path));
    let is_unknown = is_on_unknown_server(&here, chosen);
    if !is_unknown && let Some(folder) = real(here.clone()) {
        return Place::Here(folder);
    }
    let parts = parts(slashed);
    let beside = || end(above, &parts, 2).filter(|_| is_in_home);
    if let Some(folder) = end(root, &parts, 1).or_else(beside) {
        return Place::Here(folder);
    }
    let is_near = |parent: &Path| parent.is_absolute() && parent.is_dir();
    match !is_unknown && here.parent().is_some_and(is_near) {
        true => Place::Missing(here),
        false => elsewhere(slashed),
    }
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
