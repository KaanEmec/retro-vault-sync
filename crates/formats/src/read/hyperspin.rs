//! HyperSpin 1. A console is a list in `Databases`. The games can lie on any drive: the settings
//! of HyperSpin or RocketLauncher name their folders.

use super::card::{Art, below, can_be_game, child, files_below, kind, stem};
use super::es_de::Places;
use super::{ReadError, files_in, folders_in, key, note, read_file, system_of};
use crate::descriptors::text::Text;
use crate::detect::Found;
use crate::hyperspin::{self, List};
use crate::model::{
    Field, MediaType, Note, SourceCollection, SourceEntry, SourceLibrary, SourceMedia,
    SourceSystem, UnnamedArtwork,
};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// The list of consoles, which isn't one itself.
const MAIN_MENU: &str = "Main Menu";

/// Each theme decides what these show.
const UNNAMED: [&str; 4] = ["Artwork1", "Artwork2", "Artwork3", "Artwork4"];

const VIDEOS: [&str; 2] = ["mp4", "flv"];

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    let Some(databases) = child(root, "Databases") else {
        let problem = "there is no Databases folder".to_string();
        return Err(ReadError::Unreadable { path: root.clone(), problem });
    };
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let mut wheels = wheels(&databases, &mut library);
    let settings = Settings::new(root);
    let places = Places { found, home: root };
    let mut missing = None;
    for wheel in &mut wheels {
        let written = settings.games(&wheel.name);
        wheel.folders = written.iter().filter_map(|place| place.find(&places)).collect();
        if wheel.folders.is_empty() {
            wheel.folders.extend(below(root, &format!("Roms/{}", wheel.name)));
        }
        if wheel.folders.is_empty() && !wheel.list.entries.is_empty() {
            missing = missing.or(written.into_iter().next());
        }
    }
    // One answer usually says where all of them are. Consoles without games are common, so a
    // console that is still missing afterwards is only a note.
    if wheels.iter().all(|wheel| wheel.folders.is_empty())
        && let Some(place) = missing
    {
        places.locate("games", &place.written)?;
    }
    // Several wheels can show games of one folder. It belongs to the one with the longest list.
    wheels.sort_by_key(|wheel| Reverse(wheel.list.entries.len()));
    let mut taken: HashMap<PathBuf, SourceSystem> = HashMap::new();
    for wheel in &wheels {
        read_wheel(found, wheel, &settings, &mut taken, &mut library);
    }
    library.systems.sort_by(|a, b| a.folder.cmp(&b.folder));
    note_themes(root, &mut library.notes);
    Ok(library)
}

struct Wheel {
    /// Name of the console and of its folders.
    name: String,
    folder: PathBuf,
    path: PathBuf,
    list: List,
    /// Where its games are.
    folders: Vec<PathBuf>,
}

fn wheels(databases: &Path, library: &mut SourceLibrary) -> Vec<Wheel> {
    let mut wheels = Vec::new();
    for (name, folder) in folders_in(databases) {
        if name.eq_ignore_ascii_case(MAIN_MENU) {
            continue;
        }
        let Some(path) = child(&folder, &format!("{name}.xml")) else { continue };
        library.lists.push(path.clone());
        let list = read_file(&path)
            .and_then(|bytes| hyperspin::read(&bytes).map_err(|problem| problem.to_string()));
        let list = match list {
            Ok(list) => list,
            Err(problem) => {
                library.notes.push(note("broken-list", &path, problem));
                List::default()
            }
        };
        library.notes.extend(list.repaired_note(&path));
        let others = files_in(&folder).into_iter().filter(|(_, other)| kind(other) == "xml");
        if others.count() > 1 {
            let text = "HyperSpin has more lists here, for genres and the like. Only the list of \
                        the whole console was read.";
            library.notes.push(note("other-list", &folder, text));
        }
        wheels.push(Wheel { name, folder, path, list, folders: Vec::new() });
    }
    wheels
}

/// A folder as the settings name it.
pub(super) struct Place {
    pub written: String,
    /// What a relative path starts from.
    pub base: PathBuf,
}

impl Place {
    pub fn find(&self, places: &Places) -> Option<PathBuf> {
        let parts = self.written.split(['/', '\\']).filter(|part| !part.is_empty());
        let is_absolute = self.written.starts_with(['/', '\\']) || self.written.contains(':');
        if is_absolute {
            return places.known(&self.written);
        }
        let mut path = self.base.clone();
        for part in parts.filter(|part| *part != ".") {
            if part != ".." {
                path.push(part);
            } else if !path.pop() {
                return None;
            }
        }
        path.is_dir().then_some(path)
    }
}

struct Settings {
    root: PathBuf,
    /// It starts the emulators for most people, and then its folders count.
    rocket_launcher: Option<PathBuf>,
}

impl Settings {
    fn new(root: &Path) -> Settings {
        let near = [Some(root), root.parent()].into_iter().flatten();
        let rocket_launcher = near.filter_map(|folder| child(folder, "RocketLauncher")).next();
        Settings { root: root.into(), rocket_launcher }
    }

    fn own(&self, console: &str) -> Option<Ini> {
        Ini::read(&below(&self.root, &format!("Settings/{console}.ini"))?)
    }

    /// The folders with the games of a console.
    fn games(&self, console: &str) -> Vec<Place> {
        let mut found = Vec::new();
        if let Some(base) = &self.rocket_launcher
            && let Some(ini) = below(base, &format!("Settings/{console}/Emulators.ini"))
            && let Some(folders) = Ini::read(&ini).and_then(|ini| ini.value(None, "rom_path"))
        {
            let folders = folders.split('|').map(str::trim).filter(|folder| !folder.is_empty());
            let place = |written: &str| Place { written: written.into(), base: base.clone() };
            found.extend(folders.map(place));
        }
        let own = self.own(console).and_then(|ini| ini.value(Some("exe info"), "rompath"));
        found.extend(own.map(|written| Place { written, base: self.root.clone() }));
        found
    }

    fn videos(&self, console: &str, places: &Places) -> Option<PathBuf> {
        let written = self.own(console)?.value(Some("video defaults"), "path")?;
        Place { written, base: self.root.clone() }.find(places)
    }

    /// The file types that start a game, the first one first.
    fn types(&self, console: &str) -> Vec<String> {
        let types = self.own(console).and_then(|ini| ini.value(Some("exe info"), "romextension"));
        let types = types.unwrap_or_default().to_lowercase();
        types.split(',').map(|kind| kind.trim().trim_start_matches('.').to_string()).collect()
    }
}

struct Ini(String);

impl Ini {
    fn read(path: &Path) -> Option<Ini> {
        Some(Ini(Text::decode(&read_file(path).ok()?).text))
    }

    /// Without a section, the key counts wherever it is.
    fn value(&self, section: Option<&str>, key: &str) -> Option<String> {
        let mut here = section.is_none();
        for line in self.0.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
                here = section.is_none_or(|section| name.trim().eq_ignore_ascii_case(section));
            } else if here
                && let Some((name, value)) = line.split_once('=')
                && name.trim().eq_ignore_ascii_case(key)
            {
                return Some(value.trim().to_string()).filter(|value| !value.is_empty());
            }
        }
        None
    }
}

fn read_wheel(
    found: &Found,
    wheel: &Wheel,
    settings: &Settings,
    taken: &mut HashMap<PathBuf, SourceSystem>,
    library: &mut SourceLibrary,
) {
    if wheel.folders.is_empty() {
        let text = "Nothing here says where the games of this list are, so none came in.";
        library.notes.push(note("list-without-folder", &wheel.path, text));
    }
    let mut systems: Vec<SourceSystem> = Vec::new();
    let mut shares = false;
    for path in &wheel.folders {
        let real = path.canonicalize().unwrap_or_else(|_| path.clone());
        if let Some(system) = taken.get(&real) {
            shares = true;
            systems.push(system.clone());
            continue;
        }
        let folder = match systems.len() {
            0 => wheel.name.clone(),
            others => format!("{} ({})", wheel.name, others + 1),
        };
        let system = system_of(found, &wheel.name);
        let system = SourceSystem { folder, path: path.clone(), system };
        taken.insert(real, system.clone());
        library.systems.push(system.clone());
        systems.push(system);
    }
    if systems.is_empty() {
        // The details can still go to games that the vault has.
        let (folder, path) = (wheel.name.clone(), found.root.join("Roms").join(&wheel.name));
        let system = SourceSystem { folder, path, system: system_of(found, &wheel.name) };
        library.systems.push(system.clone());
        systems.push(system);
    }

    let media = Media::new(found, wheel, settings, library);
    let mut files = Files::new(&systems, &settings.types(&wheel.name));
    let favorites = favorites(wheel);
    let mut collection = SourceCollection { name: wheel.name.clone(), ..Default::default() };
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for listed in &wheel.list.entries {
        if !seen.insert(listed.name.to_lowercase()) {
            continue;
        }
        let mut entry = SourceEntry {
            fields: listed.fields.clone(),
            raw: listed.raw.clone(),
            extra: listed.extra.clone(),
            media: media.of(&listed.name),
            ..SourceEntry::default()
        };
        if favorites.contains(&listed.name.to_lowercase()) {
            entry.fields.insert(Field::Favorite, "true".into());
        }
        match files.0.remove(&listed.name.to_lowercase()) {
            Some((system, path)) => {
                let Some(key) = key(&systems[system], &path) else { continue };
                collection.entries.push(key.clone());
                (entry.key, entry.folder, entry.path) = (key, systems[system].folder.clone(), path);
                entries.push(entry);
            }
            None => {
                let system = &systems[0];
                collection.missing.push(listed.name.clone());
                entry.key = format!("{}/{}", system.folder, listed.name);
                (entry.folder, entry.path) =
                    (system.folder.clone(), system.path.join(&listed.name));
                if !wheel.folders.is_empty() {
                    let text = "The list names a game that isn't there.";
                    library.notes.push(note("entry-without-file", &entry.path, text));
                }
                library.unfiled.push(entry);
            }
        }
    }
    // HyperSpin shows only what is in the list, but the pictures of the others are worth having.
    for (name, (system, path)) in files.0 {
        let media = media.of(&name);
        if media.is_empty() {
            continue;
        }
        seen.insert(name);
        if let Some(key) = key(&systems[system], &path) {
            let folder = systems[system].folder.clone();
            entries.push(SourceEntry { key, folder, path, media, ..SourceEntry::default() });
        }
    }
    media.note_unused(&seen, &mut library.notes);
    add_entries(library, entries, shares.then_some(collection));
}

/// Adds the games of one console. With `shared`, some of them can be there already, because another
/// console shows them as well. What that one says about a game stays.
pub(super) fn add_entries(
    library: &mut SourceLibrary,
    mut entries: Vec<SourceEntry>,
    shared: Option<SourceCollection>,
) {
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    let mut known: HashMap<String, usize> = HashMap::new();
    if let Some(collection) = shared {
        let old = library.entries.iter().enumerate();
        known = old.map(|(index, entry)| (entry.key.clone(), index)).collect();
        library.collections.push(collection);
    }
    for entry in entries {
        match known.get(&entry.key) {
            Some(&index) => {
                let old = &mut library.entries[index];
                for (field, value) in entry.fields {
                    old.fields.entry(field).or_insert(value);
                }
                old.media.extend(entry.media);
            }
            None => library.entries.push(entry),
        }
    }
}

fn favorites(wheel: &Wheel) -> HashSet<String> {
    let bytes = child(&wheel.folder, "favorites.txt").and_then(|path| read_file(&path).ok());
    let text = Text::decode(&bytes.unwrap_or_default()).text;
    text.lines().map(|line| line.trim().to_lowercase()).filter(|line| !line.is_empty()).collect()
}

/// The file that starts each game, by its name without type in lower case, with the position of
/// its console folder.
struct Files(HashMap<String, (usize, PathBuf)>);

impl Files {
    fn new(systems: &[SourceSystem], types: &[String]) -> Files {
        let mut found: Vec<(String, usize, usize, PathBuf)> = Vec::new();
        for (index, system) in systems.iter().enumerate() {
            for path in files_below(&system.path, |_| false) {
                if can_be_game(&path, system.system.as_deref()) {
                    let rank = rank(&path, types);
                    found.push((stem(&path).to_lowercase(), rank, index, path));
                }
            }
            // An installed game is a folder.
            for (name, path) in folders_in(&system.path) {
                found.push((name.to_lowercase(), usize::MAX, index, path));
            }
        }
        found.sort();
        let mut files = HashMap::new();
        for (name, _, index, path) in found {
            files.entry(name).or_insert((index, path));
        }
        Files(files)
    }
}

/// The settings name the types in order. Otherwise a playlist and a cue sheet come before the
/// files that they lead to.
fn rank(path: &Path, types: &[String]) -> usize {
    let starts = ["m3u", "cue", "gdi", "ccd", "mds"];
    let mut order = types.iter().map(String::as_str).chain(starts);
    let kind = kind(path);
    order.position(|other| other == kind).unwrap_or(types.len() + starts.len())
}

/// The pictures and videos of a console.
struct Media {
    folder: PathBuf,
    found: Vec<(MediaType, bool, Art)>,
}

impl Media {
    fn new(
        found: &Found,
        wheel: &Wheel,
        settings: &Settings,
        library: &mut SourceLibrary,
    ) -> Media {
        let places = Places { found, home: &found.root };
        let folder = below(&found.root, &format!("Media/{}", wheel.name));
        let folder = folder.unwrap_or_else(|| found.root.join("Media").join(&wheel.name));
        let mut media = Media { folder: folder.clone(), found: Vec::new() };
        if let Some(wheels) = below(&folder, "Images/Wheel") {
            let mut art = Art::default();
            art.pictures(&wheels);
            media.found.push((MediaType::Logo, false, art));
        }
        for name in UNNAMED {
            let Some(path) = below(&folder, &format!("Images/{name}")) else { continue };
            let mut art = Art::default();
            art.pictures(&path);
            if art.keys().next().is_some() {
                let (folder, name) = (wheel.name.clone(), name.to_string());
                library.unnamed.push(UnnamedArtwork { folder, name, path });
                media.found.push((MediaType::Other, true, art));
            }
        }
        let videos = settings.videos(&wheel.name, &places).or_else(|| child(&folder, "Video"));
        if let Some(videos) = videos {
            let mut art = Art::default();
            art.add(&videos, &VIDEOS);
            media.found.push((MediaType::Video, false, art));
        }
        media
    }

    fn of(&self, name: &str) -> Vec<SourceMedia> {
        let media = self.found.iter().filter_map(|(kind, guessed, art)| {
            let path = art.get(name)?.to_path_buf();
            Some(SourceMedia { kind: *kind, path, guessed: *guessed })
        });
        media.collect()
    }

    fn note_unused(&self, used: &HashSet<String>, notes: &mut Vec<Note>) {
        let all = self.found.iter().flat_map(|(_, _, art)| art.keys());
        let count = all.filter(|name| !used.contains(*name)).count();
        if count > 0 {
            let text = format!("{count} pictures or videos fit no game of this console.");
            notes.push(note("artwork-without-game", &self.folder, text));
        }
    }
}

fn note_themes(root: &Path, notes: &mut Vec<Note>) {
    let Some(media) = child(root, "Media") else { return };
    let has_themes = |console: &PathBuf| {
        child(console, "Themes").is_some_and(|themes| !files_in(&themes).is_empty())
    };
    if folders_in(&media).iter().any(|(_, console)| has_themes(console)) {
        let text = "Themes, sounds and letters work only in HyperSpin, so they weren't read.";
        notes.push(note("themes-left-out", &media, text));
    }
}
