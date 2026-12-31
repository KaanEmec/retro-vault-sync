//! Attract-Mode and Attract-Mode Plus: lists of games by name, whose files and artwork are where
//! the emulator files say.

mod artwork;
mod emulators;
#[cfg(test)]
mod tests;

use super::card::{child, relative};
use super::{ReadError, files_in, is_personal, note, read_file, system_of};
use crate::attract::{self, COLUMNS};
use crate::detect::Found;
use crate::model::{Field, SourceCollection, SourceEntry, SourceLibrary, SourceSystem};
use artwork::Artwork;
use emulators::{Emulator, Emulators};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The columns with a field of their own. The others stay with the game as the source wrote them.
const FIELDS: [(&str, Field); 9] = [
    ("Title", Field::Title),
    ("Year", Field::ReleaseDate),
    ("Manufacturer", Field::Publisher),
    ("Category", Field::Genre),
    ("Players", Field::Players),
    ("AltTitle", Field::AltTitles),
    ("Series", Field::Series),
    ("Language", Field::Language),
    ("Region", Field::Region),
];

/// The games found so far, each file once, in the order of the lists.
#[derive(Default)]
struct Games {
    entries: Vec<SourceEntry>,
    by_path: HashMap<PathBuf, usize>,
}

/// The games of one list by name, each with its emulator, for the tag files.
type Listed = HashMap<String, Vec<(String, usize)>>;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = found.root.as_path();
    if let Err(e) = std::fs::read_dir(root) {
        return Err(ReadError::Unreadable { path: root.into(), problem: e.to_string() });
    }
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let lists: Vec<(String, PathBuf)> = child(root, "romlists")
        .map(|folder| files_in(&folder))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(name, path)| Some((name.strip_suffix(".txt")?.to_string(), path)))
        .collect();
    let emulators = Emulators::read(found, &mut library.notes);
    let texts: Vec<(String, PathBuf, String)> = lists
        .into_iter()
        .filter_map(|(name, path)| match read_file(&path) {
            Ok(bytes) => Some((name, path, String::from_utf8_lossy(&bytes).into_owned())),
            Err(problem) => {
                library.notes.push(note("broken-list", &path, problem));
                None
            }
        })
        .collect();
    let lines = texts.iter().flat_map(|(_, _, text)| text.lines());
    emulators.need_folders(found, lines, &mut library.notes)?;
    add_systems(found, &emulators, &mut library);

    let mut artwork = Artwork::default();
    let mut games = Games::default();
    let mut collections: BTreeMap<String, SourceCollection> = BTreeMap::new();
    for (name, path, text) in &texts {
        let listed =
            read_list(root, path, text, &emulators, &mut artwork, &mut games, &mut library);
        read_tags(path, name, &listed, &mut games, &mut collections, &mut library);
        library.lists.push(path.clone());
    }
    artwork.note_what_was_left(&mut library.notes);
    add_unlisted(&emulators, &mut games, &mut library);
    library.collections = collections.into_values().collect();
    (library.entries, library.unfiled) =
        games.entries.into_iter().partition(|game| game.path.exists());
    Ok(library)
}

/// One system for each folder with games of each emulator, because two emulators can share a
/// folder. A folder with games can hold anything else as well, so only the games are read there.
fn add_systems(found: &Found, emulators: &Emulators, library: &mut SourceLibrary) {
    for emulator in emulators.iter() {
        for path in &emulator.games {
            let last = path.file_name().unwrap_or_default().to_string_lossy();
            // The `system` of an emulator is its full name, such as `Sega Genesis`.
            let mut names = emulator.systems.iter().map(String::as_str);
            let system = names
                .find_map(|name| system_of(found, name))
                .or_else(|| system_of(found, &emulator.name))
                .or_else(|| system_of(found, &last));
            let folder = system_folder(emulator, path);
            library.systems.push(SourceSystem { folder, path: path.clone(), system });
            library.listed_only.push(path.clone());
        }
    }
}

/// The name of a folder with games of an emulator among the systems of the library.
fn system_folder(emulator: &Emulator, path: &Path) -> String {
    match emulator.games.first().is_some_and(|first| first == path) {
        true => emulator.name.clone(),
        false => {
            let last = path.file_name().unwrap_or_default().to_string_lossy();
            format!("{}/{last}", emulator.name)
        }
    }
}

/// The files that no list names but that have a type of an emulator. Where a person keeps
/// everything, such as in `Downloads`, the type alone doesn't make a file a game.
fn add_unlisted(emulators: &Emulators, games: &mut Games, library: &mut SourceLibrary) {
    let mut seen = HashSet::new();
    let folders = emulators.iter().flat_map(|emulator| &emulator.games);
    for folder in folders.filter(|folder| seen.insert(*folder) && !is_personal(folder)) {
        for (file, path) in files_in(folder) {
            if games.by_path.contains_key(&path) {
                continue;
            }
            let takes = |e: &&Emulator| e.games.contains(folder) && e.takes(&file);
            let names: Vec<String> =
                emulators.iter().filter(takes).map(|e| system_folder(e, folder)).collect();
            let Some(first) = names.first() else { continue };
            let system = |name: &String| {
                let same = library.systems.iter().find(|s| s.folder == *name && s.path == *folder);
                same.and_then(|system| system.system.clone())
            };
            // Only the person knows which of two consoles it is for, unless the file says it.
            let name = match names.iter().all(|name| system(name) == system(first)) {
                true => first.clone(),
                false => names.join(" or "),
            };
            if !library.systems.iter().any(|system| system.folder == name) {
                let (folder, path) = (name.clone(), folder.clone());
                library.systems.push(SourceSystem { folder, path, system: None });
            }
            games.entries.push(SourceEntry {
                key: format!("{name}/{file}"),
                folder: name,
                path,
                unlisted: true,
                ..SourceEntry::default()
            });
        }
    }
}

fn read_list(
    root: &Path,
    path: &Path,
    text: &str,
    emulators: &Emulators,
    artwork: &mut Artwork,
    games: &mut Games,
    library: &mut SourceLibrary,
) -> Listed {
    let mut listed = Listed::new();
    let mut led_away = 0;
    let mut without_emulator: BTreeMap<String, usize> = BTreeMap::new();
    let mut without_folder: BTreeMap<String, usize> = BTreeMap::new();
    for line in text.lines() {
        let values = attract::values(line);
        let Some(name) = values.first() else { continue };
        if !attract::is_plain(name) {
            led_away += 1;
            continue;
        }
        let value = |column: usize| values.get(column).map_or("", String::as_str);
        let written = value(attract::EMULATOR);
        // Plus lists its own menu entries, such as other displays, like this.
        if written.starts_with('@') {
            library.notes.push(note("ignored-entry", path, format!("{name} is no game.")));
            continue;
        }
        let Some(emulator) = emulators.get(written) else {
            *without_emulator.entry(written.to_string()).or_default() += 1;
            continue;
        };
        let Some((folder, file)) = emulator.find(name) else {
            *without_folder.entry(written.to_string()).or_default() += 1;
            continue;
        };
        let system = system_folder(emulator, folder);
        let index = match games.by_path.get(&file) {
            Some(&index) => {
                note_other_console(&games.entries[index], &system, library);
                index
            }
            None => {
                if !file.exists() {
                    let text = "The list names a game that isn't there.";
                    library.notes.push(note("entry-without-file", &file, text));
                }
                let mut game = SourceEntry {
                    key: format!("{system}/{}", relative(folder, &file)),
                    folder: system,
                    path: file.clone(),
                    ..SourceEntry::default()
                };
                let names = [name, value(ALT_ROMNAME), value(CLONE_OF)];
                game.media = artwork.of(emulator, names);
                add_texts(root, emulator, name, &mut game);
                games.by_path.insert(file, games.entries.len());
                games.entries.push(game);
                games.entries.len() - 1
            }
        };
        add_details(&mut games.entries[index], name, &values);
        listed.entry(name.clone()).or_default().push((written.to_string(), index));
    }
    if led_away > 0 {
        let text = format!(
            "{led_away} lines were left out, because they name a path and not a file in the \
             folder of the games."
        );
        library.notes.push(note("ignored-entry", path, text));
    }
    for (emulator, count) in without_emulator {
        let text = format!(
            "{count} games of the emulator {emulator:?} were left out, because it has no \
             emulator file."
        );
        library.notes.push(note("list-without-emulator", path, text));
    }
    for (emulator, count) in without_folder {
        let text = format!(
            "{count} games of the emulator {emulator:?} were left out, because the folder with \
             its games isn't here."
        );
        library.notes.push(note("list-without-folder", path, text));
    }
    listed
}

/// The lists can name one file for two emulators that share its folder.
fn note_other_console(game: &SourceEntry, other: &str, library: &mut SourceLibrary) {
    let system = |name: &str| {
        let same = library.systems.iter().find(|system| system.folder == name);
        same.and_then(|system| system.system.clone())
    };
    if system(&game.folder) != system(other) {
        let text = format!(
            "The lists name this file for {} and for {other}. It comes in as a game of {}.",
            game.folder, game.folder
        );
        library.notes.push(note("same-file", &game.path, text));
    }
}

const CLONE_OF: usize = 3;
const ALT_ROMNAME: usize = 13;

/// The details of one line. What an earlier list said about the game stays.
fn add_details(game: &mut SourceEntry, name: &str, values: &[String]) {
    for (&column, value) in COLUMNS.iter().zip(values).filter(|(_, value)| !value.is_empty()) {
        if ["Name", "Emulator"].contains(&column) {
            continue;
        }
        let field = FIELDS.iter().find(|(known, _)| *known == column).map(|(_, field)| *field);
        // A list made from files has the names of the files as titles.
        if field == Some(Field::Title) && value == name {
            continue;
        }
        let known = field.and_then(|field| Some((field, attract::read_value(field, value)?)));
        match known {
            Some((field, text)) if !game.fields.contains_key(&field) => {
                if text != *value {
                    game.raw.insert(field, value.clone());
                }
                game.fields.insert(field, text);
            }
            Some(_) => {}
            None if game.extra.iter().any(|(known, _)| known == column) => {}
            None => game.extra.push((column.into(), value.clone())),
        }
    }
}

/// The description and the play counts, which are in files of their own.
fn add_texts(root: &Path, emulator: &Emulator, name: &str, game: &mut SourceEntry) {
    let text = |folder: String, kind: &str| {
        let bytes = read_file(&root.join(folder).join(format!("{name}.{kind}"))).ok()?;
        Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
    };
    let overview = text(format!("scraper/{}/overview", emulator.name), "txt");
    if let Some(overview) = overview.map(|text| text.trim_end().to_string())
        && !overview.is_empty()
    {
        game.fields.insert(Field::Description, overview);
    }
    // A number in each line: how often, how many seconds, and in Plus more that has no field.
    let stats = text(format!("stats/{}", emulator.name), "stat").unwrap_or_default();
    let known = [Some(Field::PlayCount), Some(Field::PlayTime)].into_iter().chain([None; 5]);
    let names =
        ["", "", "PlayedLast", "Score", "Votes", "PlayedSession", "PlayedLongest"].into_iter();
    for ((field, name), value) in known.zip(names).zip(stats.lines().map(str::trim)) {
        match field {
            _ if value.is_empty() || value == "0" => {}
            Some(field) if value.parse::<u64>().is_ok() => {
                game.fields.insert(field, value.into());
            }
            Some(_) => {}
            None => game.extra.push((name.into(), value.into())),
        }
    }
}

/// `<list>.tag` holds the favourites, and each `<list>/<tag>.tag` is a collection. Lists can have
/// tags of the same name, which are one collection.
fn read_tags(
    list: &Path,
    name: &str,
    listed: &Listed,
    games: &mut Games,
    collections: &mut BTreeMap<String, SourceCollection>,
    library: &mut SourceLibrary,
) {
    let mut lines = |path: &Path| match read_file(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).lines().map(attract::values).collect(),
        Err(problem) => {
            library.notes.push(note("broken-list", path, problem));
            Vec::new()
        }
    };
    // The original writes only the name, and Plus the emulator behind it.
    let tagged = |line: &[String]| -> Vec<usize> {
        let emulator = line.get(1).filter(|emulator| !emulator.is_empty());
        let same = listed.get(line.first().map_or("", String::as_str)).into_iter().flatten();
        same.filter(|(known, _)| emulator.is_none_or(|emulator| emulator == known))
            .map(|(_, index)| *index)
            .collect()
    };
    let favourites = list.with_file_name(format!("{name}.tag"));
    let mut lost = 0;
    if favourites.is_file() {
        for line in lines(&favourites).iter().filter(|line| !line.is_empty()) {
            let found = tagged(line);
            lost += usize::from(found.is_empty());
            for index in found {
                games.entries[index].fields.insert(Field::Favorite, "true".into());
            }
        }
    }
    let tags = files_in(&list.with_file_name(name));
    for (file, path) in tags {
        let Some(tag) = file.strip_suffix(".tag") else { continue };
        let collection = collections.entry(tag.to_string()).or_insert_with(|| SourceCollection {
            name: tag.into(),
            ..SourceCollection::default()
        });
        for line in lines(&path).iter().filter(|line| !line.is_empty()) {
            let found = tagged(line);
            if found.is_empty() {
                collection.missing.push(line.join(";"));
            }
            for key in found.into_iter().map(|index| &games.entries[index].key) {
                if !collection.entries.contains(key) {
                    collection.entries.push(key.clone());
                }
            }
        }
    }
    if lost > 0 {
        let text = format!("{lost} favourites name a game that isn't in the list.");
        library.notes.push(note("entry-without-file", &favourites, text));
    }
}
