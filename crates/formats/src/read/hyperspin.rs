//! HyperSpin 1. A console is a list in `Databases`. The games can lie on any drive: the settings
//! of HyperSpin or RocketLauncher name their folders.

pub(crate) use super::card::below;
use super::card::{Art, can_be_game, child, files_below, kind, stem};
use super::es_de::Places;
use super::{ReadError, files_in, folders_in, key, note, read_file, system_of};
use crate::descriptors::text::Text;
use crate::detect::Found;
use crate::hyperspin::{self, Ini, List};
use crate::model::{
    Field, MediaType, Note, SourceCollection, SourceEntry, SourceLibrary, SourceMedia,
    SourceSystem, UnnamedArtwork,
};
use crate::names;
use crate::paths::is_on_unknown_server;
use crate::systems;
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
    let answers: Vec<&Path> = found.moved.values().map(PathBuf::as_path).collect();
    let settings = Settings::new(root, &answers);
    let places = Places { found, home: root };
    let mut missing = None;
    for wheel in &mut wheels {
        let written = settings.games(&wheel.name);
        wheel.folders = written.iter().filter_map(|place| place.find(&places)).collect();
        if wheel.folders.is_empty() {
            wheel.folders.extend(below(root, &format!("Roms/{}", wheel.name)));
        }
        wheel.folders = distinct(std::mem::take(&mut wheel.folders));
        if wheel.folders.is_empty() && !wheel.list.entries.is_empty() {
            wheel.written = written.into_iter().next().map(|place| place.written);
            missing = missing.or(wheel.written.clone());
        }
    }
    // One answer usually says where all of them are. Consoles without games are common, so a
    // console that is still missing afterwards is only a note.
    if wheels.iter().all(|wheel| wheel.folders.is_empty())
        && let Some(written) = missing
    {
        return Err(places.question("games", &written));
    }
    // Several wheels can show games of one folder. A game belongs to the one with the longest
    // list, and a wheel such as "Shooters" is no console.
    wheels.sort_by_key(|wheel| {
        Reverse((system_of(found, &wheel.name).is_some(), wheel.list.entries.len()))
    });
    let mut taken = Taken::default();
    let consoles: Vec<(PathBuf, String)> = wheels
        .iter()
        .filter_map(|wheel| Some((&wheel.folders, system_of(found, &wheel.name)?)))
        .flat_map(|(folders, id)| folders.iter().map(move |folder| (real(folder), id.clone())))
        .collect();
    for wheel in &wheels {
        read_wheel(found, wheel, &settings, &consoles, &mut taken, &mut library);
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
    /// Where the settings look for them.
    written: Option<String>,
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
        library.notes.extend(list.notes(&path));
        let others = files_in(&folder).into_iter().filter(|(_, other)| kind(other) == "xml");
        if others.count() > 1 {
            let text = "HyperSpin has more lists here, for genres and the like. Only the list of \
                        the whole console was read.";
            library.notes.push(note("other-list", &folder, text));
        }
        wheels.push(Wheel { name, folder, path, list, folders: Vec::new(), written: None });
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
    /// The folder, if the settings alone may lead there. A look at a network path already signs in
    /// to that computer, and a whole drive or a folder around the launcher holds more than games.
    /// Those need the person's answer.
    pub fn find(&self, places: &Places) -> Option<PathBuf> {
        if let Some(answer) = places.answered(&self.written) {
            return Some(answer);
        }
        let chosen = places.found.moved.values().map(PathBuf::as_path).chain([places.home]);
        if is_on_other_server(&self.written, chosen) {
            return None;
        }
        let folder = match self.is_absolute() {
            true => places.known(&self.written)?,
            false => follow(&self.base, &self.written).filter(|path| path.is_dir())?,
        };
        (!holds_more_than_games(&real(&folder), &real(places.home))).then_some(folder)
    }

    pub fn is_absolute(&self) -> bool {
        is_absolute(&self.written)
    }
}

fn is_absolute(written: &str) -> bool {
    written.starts_with(['/', '\\']) || written.contains(':')
}

/// A path on another share than those that the person chose a folder on.
fn is_on_other_server<'a>(written: &str, chosen: impl Iterator<Item = &'a Path>) -> bool {
    let shares = chosen.filter_map(|folder| folder.ancestors().last());
    is_on_unknown_server(Path::new(written), shares)
}

/// Where a relative path leads.
fn follow(base: &Path, written: &str) -> Option<PathBuf> {
    let mut path = base.to_path_buf();
    for part in written.split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".") {
        if part != ".." {
            path.push(part);
        } else if !path.pop() {
            return None;
        }
    }
    Some(path)
}

pub(super) fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The same folder can be in two settings, or twice in one.
pub(super) fn distinct(mut folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    folders.retain(|folder| seen.insert(real(folder)));
    folders
}

/// A whole drive, or a folder around the launcher.
fn holds_more_than_games(folder: &Path, launcher: &Path) -> bool {
    folder.parent().is_none() || launcher.starts_with(folder)
}

/// Where a game would be that a list names and nobody finds. Its name can't lead out of the folder.
pub(super) fn missing_file(folder: &Path, name: &str) -> PathBuf {
    folder.join(name.replace(['/', '\\', ':'], "_"))
}

/// Pictures that the settings keep in a folder that isn't here, or that nobody may look into yet.
pub(super) fn note_other_pictures(written: &str, place: &Path) -> Note {
    let text = format!("The settings look for pictures or videos in {written}, which wasn't read.");
    note("artwork-elsewhere", place, text)
}

/// The folders of games, which several lists can share.
#[derive(Default)]
pub(super) struct Taken {
    /// The consoles of each folder, by its real path.
    consoles: HashMap<PathBuf, Vec<SourceSystem>>,
    /// The key of each game, by its file. It belongs to the first list that has it.
    keys: HashMap<PathBuf, String>,
}

impl Taken {
    /// The consoles for the games of one list, and whether another list has some of them.
    pub fn systems(
        &mut self,
        root: &Path,
        name: &str,
        system: Option<String>,
        folders: &[PathBuf],
        library: &mut SourceLibrary,
    ) -> (Vec<SourceSystem>, bool) {
        let mut systems: Vec<SourceSystem> = Vec::new();
        let mut shares = false;
        for path in folders {
            let there = self.consoles.entry(real(path)).or_default();
            shares |= !there.is_empty();
            let same = match (&system, &there[..]) {
                (None, [only]) => Some(only),
                _ => there.iter().find(|other| other.system == system),
            };
            if let Some(same) = same {
                systems.push(same.clone());
                continue;
            }
            let folder = match systems.len() {
                0 => name.to_string(),
                others => format!("{name} ({})", others + 1),
            };
            let path = there.first().map_or(path, |other| &other.path).clone();
            // Only the lists say what is a game in a folder that isn't part of the launcher, and
            // which console a game is for in a folder of several.
            if !there.is_empty() || !real(&path).starts_with(real(root)) {
                library.listed_only.push(path.clone());
            }
            let new = SourceSystem { folder, path, system: system.clone() };
            there.push(new.clone());
            library.systems.push(new.clone());
            systems.push(new);
        }
        (systems, shares)
    }

    pub fn has(&self, path: &Path) -> bool {
        self.keys.contains_key(path)
    }

    pub fn key(&mut self, system: &SourceSystem, path: &Path) -> Option<String> {
        if let Some(key) = self.keys.get(path) {
            return Some(key.clone());
        }
        let key = key(system, path)?;
        self.keys.insert(path.to_path_buf(), key.clone());
        Some(key)
    }
}

/// It starts the emulators for most people, and then its folders count.
pub(crate) enum RocketLauncher {
    None,
    Here(PathBuf),
    /// The settings name a folder that isn't here, or that nobody may look into.
    Away(PathBuf),
}

/// The folder in HyperSpin's settings, or one in HyperSpin or beside it. `chosen` holds further
/// folders that the person chose.
pub(crate) fn rocket_launcher(root: &Path, chosen: &[&Path]) -> RocketLauncher {
    let settings = below(root, "Settings/Settings.ini").and_then(|path| ini(&path));
    let written = settings.and_then(|ini| ini.value(Some("main"), "hyperlaunch_path"));
    let named = written.as_ref().map(|written| {
        let path = if is_absolute(written) { None } else { follow(root, written) };
        path.unwrap_or_else(|| PathBuf::from(written))
    });
    let is_known = |path: &&PathBuf| {
        let chosen = chosen.iter().copied().chain([root]);
        path.is_absolute() && !is_on_other_server(&path.to_string_lossy(), chosen)
    };
    let here = named.as_ref().filter(is_known).filter(|path| path.is_dir()).cloned();
    let near = [Some(root), root.parent()].into_iter().flatten();
    let near = || near.filter_map(|folder| child(folder, "RocketLauncher")).next();
    match (here.or_else(near), named) {
        (Some(folder), _) => RocketLauncher::Here(folder),
        (None, Some(named)) => RocketLauncher::Away(named),
        (None, None) => RocketLauncher::None,
    }
}

struct Settings {
    root: PathBuf,
    rocket_launcher: Option<PathBuf>,
}

impl Settings {
    fn new(root: &Path, answers: &[&Path]) -> Settings {
        let rocket_launcher = match rocket_launcher(root, answers) {
            RocketLauncher::Here(folder) => Some(folder),
            _ => None,
        };
        Settings { root: root.into(), rocket_launcher }
    }

    fn own(&self, console: &str) -> Option<Ini> {
        ini(&below(&self.root, &format!("Settings/{console}.ini"))?)
    }

    /// The folders with the games of a console.
    fn games(&self, console: &str) -> Vec<Place> {
        let mut found = Vec::new();
        if let Some(base) = &self.rocket_launcher
            && let Some(path) = below(base, &format!("Settings/{console}/Emulators.ini"))
            && let Some(ini) = ini(&path)
        {
            let place = |written| Place { written, base: base.clone() };
            found.extend(ini.rocket_launcher_games().into_iter().map(place));
        }
        let own = self.own(console).and_then(|ini| ini.own_games());
        found.extend(own.map(|written| Place { written, base: self.root.clone() }));
        found
    }

    fn videos(&self, console: &str) -> Option<Place> {
        let written = self.own(console)?.value(Some("video defaults"), "path")?;
        Some(Place { written, base: self.root.clone() })
    }

    /// The file types that start a game, the first one first.
    fn types(&self, console: &str) -> Vec<String> {
        let types = self.own(console).and_then(|ini| ini.value(Some("exe info"), "romextension"));
        let types = types.unwrap_or_default().to_lowercase();
        types.split(',').map(|kind| kind.trim().trim_start_matches('.').to_string()).collect()
    }
}

fn ini(path: &Path) -> Option<Ini> {
    Some(Ini::new(&read_file(path).ok()?))
}

fn read_wheel(
    found: &Found,
    wheel: &Wheel,
    settings: &Settings,
    consoles: &[(PathBuf, String)],
    taken: &mut Taken,
    library: &mut SourceLibrary,
) {
    if wheel.folders.is_empty() {
        let place = match &wheel.written {
            Some(written) => format!("The games of this list are in {written}, which wasn't read"),
            None => "Nothing here says where the games of this list are".into(),
        };
        let text = format!(
            "{place}, so none came in. Titles and pictures can still go to games that the vault has."
        );
        library.notes.push(note("list-without-folder", &wheel.path, text));
    }
    let own = system_of(found, &wheel.name);
    let (mut systems, mut shares) =
        taken.systems(&found.root, &wheel.name, own.clone(), &wheel.folders, library);
    if systems.is_empty() {
        // The details can still go to games that the vault has.
        let (folder, path) = (wheel.name.clone(), found.root.join("Roms").join(&wheel.name));
        let system = SourceSystem { folder, path, system: own.clone() };
        library.systems.push(system.clone());
        systems.push(system);
    }

    let media = Media::new(found, wheel, settings, library);
    // A list such as "Shooters" is for no console and can name games of all of them.
    let others = consoles.iter().filter(|(_, id)| own.as_ref().is_some_and(|own| own != id));
    let others: Vec<&Path> = others.map(|(folder, _)| folder.as_path()).collect();
    let mut files = Files::new(&systems, &others, &settings.types(&wheel.name), &wheel.list);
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
                shares |= taken.has(&path);
                let Some(key) = taken.key(&systems[system], &path) else { continue };
                collection.entries.push(key.clone());
                (entry.key, entry.folder, entry.path) = (key, systems[system].folder.clone(), path);
                entries.push(entry);
            }
            None => {
                let system = &systems[0];
                collection.missing.push(listed.name.clone());
                entry.key = format!("{}/{}", system.folder, listed.name);
                (entry.folder, entry.path) =
                    (system.folder.clone(), missing_file(&system.path, &listed.name));
                if !wheel.folders.is_empty() {
                    let text = "The list names a game that isn't there.";
                    library.notes.push(note("entry-without-file", &entry.path, text));
                }
                library.unfiled.push(entry);
            }
        }
    }
    // HyperSpin shows only what is in the list, but the pictures of the others are worth having.
    // Some people list only the first disc of a game.
    let without_disc = |name: &str| Some(names::disc_name(&format!("{name}.cue"))?.rest);
    let discs: HashSet<String> = seen.iter().filter_map(|name| without_disc(name)).collect();
    for (name, (system, path)) in files.0 {
        let media = media.of(&name);
        let is_disc = || without_disc(&name).is_some_and(|rest| discs.contains(&rest));
        if media.is_empty() && !is_disc() {
            continue;
        }
        seen.insert(name);
        shares |= taken.has(&path);
        if let Some(key) = taken.key(&systems[system], &path) {
            let folder = systems[system].folder.clone();
            entries.push(SourceEntry { key, folder, path, media, ..SourceEntry::default() });
        }
    }
    media.note_unused(&seen, &mut library.notes);
    add_entries(library, entries, shares.then_some(collection), &wheel.path);
}

/// Adds the games of one console. With `shared`, some of them can be there already, because another
/// console shows them as well. What that one says about a game stays. `place` is for the note
/// about it.
pub(super) fn add_entries(
    library: &mut SourceLibrary,
    mut entries: Vec<SourceEntry>,
    shared: Option<SourceCollection>,
    place: &Path,
) {
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    let mut known: HashMap<String, usize> = HashMap::new();
    if let Some(collection) = shared {
        let old = library.entries.iter().enumerate();
        known = old.map(|(index, entry)| (entry.key.clone(), index)).collect();
        library.collections.push(collection);
    }
    let mut differ = 0;
    for entry in entries {
        match known.get(&entry.key) {
            Some(&index) => {
                let old = &mut library.entries[index];
                for (field, value) in entry.fields {
                    differ += usize::from(old.fields.get(&field).is_some_and(|old| *old != value));
                    old.fields.entry(field).or_insert(value);
                }
                old.media.extend(entry.media);
            }
            None => library.entries.push(entry),
        }
    }
    if differ > 0 {
        let text = format!(
            "{differ} titles or details here differ from those of another list with the same games, \
             which were taken."
        );
        library.notes.push(note("other-values", place, text));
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
    /// `others` are the folders of other consoles. One that lies in a folder of this console
    /// isn't part of it.
    fn new(systems: &[SourceSystem], others: &[&Path], types: &[String], list: &List) -> Files {
        let listed: HashSet<String> =
            list.entries.iter().map(|entry| entry.name.to_lowercase()).collect();
        // A game in the folder itself goes before a copy in a folder such as `Backup`.
        let mut found: Vec<(String, usize, usize, usize, PathBuf)> = Vec::new();
        for (index, system) in systems.iter().enumerate() {
            let place = real(&system.path);
            let inside = others.iter().filter_map(|other| other.strip_prefix(&place).ok());
            let inside = inside.filter(|other| other.components().next().is_some());
            let others: Vec<PathBuf> = inside.map(|other| system.path.join(other)).collect();
            for path in files_below(&system.path, |_| false) {
                if can_be_game(&path, system.system.as_deref())
                    && !others.iter().any(|other| path.starts_with(other))
                {
                    let (rank, depth) = (rank(&path, types), path.components().count());
                    let depth = depth - system.path.components().count();
                    found.push((stem(&path).to_lowercase(), depth, rank, index, path));
                }
            }
            // An installed game is a folder.
            for (name, path) in folders_in(&system.path) {
                let name = name.to_lowercase();
                if listed.contains(&name) && is_one_game(&path, &name, &listed, system) {
                    found.push((name, usize::MAX, usize::MAX, index, path));
                }
            }
        }
        found.sort();
        let mut files = HashMap::new();
        for (name, _, _, index, path) in found {
            files.entry(name).or_insert((index, path));
        }
        Files(files)
    }
}

/// Whether a folder with the name of a game is that game alone. It comes in as a whole, so it can't
/// be one with other games of the list, or with several files that each start a game.
fn is_one_game(folder: &Path, name: &str, listed: &HashSet<String>, system: &SourceSystem) -> bool {
    // An installed game often has more than one program.
    const PROGRAMS: [&str; 6] = ["exe", "bat", "cmd", "com", "lnk", "sh"];
    let types = system.system.as_deref().map(systems::game_types).unwrap_or_default();
    let files = files_below(folder, |_| false);
    let is_other = |path: &PathBuf| {
        let stem = stem(path).to_lowercase();
        stem != name && listed.contains(&stem)
    };
    let starts = |path: &&PathBuf| {
        let kind = kind(path);
        types.contains(kind.as_str()) && !PROGRAMS.contains(&kind.as_str())
    };
    let games: HashSet<String> = files.iter().filter(starts).map(|path| stem(path)).collect();
    !files.iter().any(is_other) && games.len() < 2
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
        let written = settings.videos(&wheel.name);
        let videos = written.as_ref().and_then(|place| place.find(&places));
        if let Some(place) = written.filter(|place| videos.is_none() && place.is_absolute()) {
            library.notes.push(note_other_pictures(&place.written, &wheel.path));
        }
        let videos = videos.or_else(|| child(&folder, "Video"));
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
            Some(SourceMedia { kind: *kind, path, guessed: *guessed, region: None })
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
