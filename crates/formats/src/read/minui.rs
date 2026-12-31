//! Cards of MinUI, NextUI, MyMinUI and PakUI. The tag in a folder name picks the console,
//! `map.txt` holds titles, and `Collections` holds lists of games. Cannoli's folder is alike, but
//! has its pictures in `Art/<TAG>` and its collections in a database.

use super::card::{self, Art, Games};
use super::{ReadError, es_de, files_in, folders_in, note, read_file};
use crate::arcade;
use crate::detect::Found;
use crate::minui::{Launcher, MapLine, is_hidden_name, parse_collection, parse_map};
use crate::model::{Field, MediaType, Note, SourceCollection, SourceLibrary, SourceSystem};
use crate::rules;
use crate::systems;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where the forks keep their pictures: NextUI, MyMinUI and PakUI. PakUI names a picture
/// after the whole file name.
const ART: [(&str, bool); 3] = [(".media", false), ("Imgs", false), (".res", true)];

/// Folders nest this far at most.
const MAX_DEPTH: usize = 8;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    // MyMinUI on ArkOS devices keeps its tree in a folder of its own.
    let own = card::child(&found.root, "MyMinUI");
    let base = match card::child(&found.root, "Roms") {
        Some(_) => found.root.clone(),
        None => own.unwrap_or_else(|| found.root.clone()),
    };
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let cannoli = Launcher::of(&found.product) == Launcher::Cannoli;
    let moved = if cannoli { es_de::cannoli_games(found, &mut library.notes)? } else { None };
    let Some(roms) = moved.or_else(|| card::child(&base, "Roms")) else {
        let problem = "there is no Roms folder".to_string();
        return Err(ReadError::Unreadable { path: base, problem });
    };
    let set = rules::get(&found.product).and_then(|rules| systems::folders(&rules.folders));
    let mut games = Games::default();
    for (folder, path) in folders_in(&roms) {
        if is_hidden_name(&folder) || folder == "Imgs" {
            continue;
        }
        let system = card::console(set, &folder, &path, &mut library.notes);
        let system = SourceSystem { folder, path, system };
        let cannoli = cannoli.then(|| Cannoli::of(&base, &system));
        read_folder(&system, &system.path, 0, cannoli.as_ref(), &mut games, &mut library.notes);
        library.systems.push(system);
    }
    library.system_paths.extend(card::child(&base, "Bios"));
    if cannoli {
        let own = card::below(&base, "Config/cannoli.db");
        library.notes.extend(own.map(|database| {
            let text = "Collections, favourites and play times are in Cannoli's own database, \
                        which isn't read.";
            note("not-read", &database, text)
        }));
        library.entries = games.into_entries();
        return Ok(library);
    }
    add_favourites(&base, &library.systems, &mut games, &mut library.notes);
    library.collections = collections(&base, &library.systems, &mut games, &mut library.notes);
    library.entries = games.into_entries();
    Ok(library)
}

/// What Cannoli keeps outside a console's folder.
struct Cannoli {
    art: Art,
    /// Names of arcade sets, for a folder without a `map.txt`.
    titles: Vec<MapLine>,
}

impl Cannoli {
    fn of(base: &Path, system: &SourceSystem) -> Cannoli {
        let mut art = Art::default();
        if let Some(folder) = card::below(base, &format!("Art/{}", system.folder)) {
            art.pictures(&folder);
        }
        let is_arcade = system.system.as_deref().is_some_and(arcade::has_sets);
        let titles = card::below(base, "Config/arcade_map.txt").filter(|_| is_arcade);
        let titles = titles.and_then(|path| read_file(&path).ok());
        Cannoli { art, titles: parse_map(Launcher::Cannoli, &titles.unwrap_or_default()) }
    }
}

/// One folder as the launcher lists it.
fn read_folder(
    system: &SourceSystem,
    folder: &Path,
    depth: usize,
    cannoli: Option<&Cannoli>,
    games: &mut Games,
    notes: &mut Vec<Note>,
) {
    let map_file = folder.join("map.txt");
    let launcher = if cannoli.is_some() { Launcher::Cannoli } else { Launcher::Minui };
    let own_map = read_file(&map_file).map(|bytes| parse_map(launcher, &bytes)).ok();
    let titles = cannoli.map_or(&[][..], |cannoli| &cannoli.titles);
    let map = own_map.as_deref().unwrap_or(titles);
    let mut unused: HashMap<&str, &MapLine> = map.iter().map(|l| (l.file.as_str(), l)).collect();
    let art = ART.map(|(name, whole)| {
        let pictures = card::child(folder, name).map(|art| files_in(&art)).unwrap_or_default();
        let pictures: HashMap<String, PathBuf> =
            pictures.into_iter().map(|(name, path)| (name.to_lowercase(), path)).collect();
        (pictures, whole)
    });

    // The entries of this folder: name in the list, and the file that starts.
    let mut listed: Vec<(String, PathBuf)> = Vec::new();
    for (name, path) in folders_in(folder) {
        if is_hidden_name(&name) || name == "Imgs" || path.is_symlink() {
            continue;
        }
        // A folder with a cue sheet or playlist of its own name is one game.
        match ["cue", "m3u"].iter().find_map(|kind| card::child(&path, &format!("{name}.{kind}"))) {
            Some(start) => listed.push((name, start)),
            None if depth < MAX_DEPTH => {
                read_folder(system, &path, depth + 1, cannoli, games, notes);
            }
            None => {}
        }
    }
    let files = files_in(folder).into_iter().map(|(_, path)| path);
    let files = files.filter(|path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        !is_hidden_name(&name) && card::can_be_game(path, system.system.as_deref())
    });
    for path in card::without_tracks(files.collect()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        listed.push((name, path));
    }

    for (name, start) in listed {
        let file = start.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let line = unused.remove(name.as_str()).or_else(|| unused.remove(file.as_str()));
        // NextUI cuts the last dot even from a folder's name.
        let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem);
        let beside = || {
            art.iter().find_map(|(pictures, whole)| {
                let names = if *whole { [&file, &name] } else { [&stem.to_string(), &name] };
                names.iter().find_map(|n| pictures.get(&format!("{n}.png").to_lowercase()))
            })
        };
        let picture = match cannoli {
            Some(cannoli) => cannoli.art.get(Launcher::Cannoli.stem(&file)),
            None => beside().map(PathBuf::as_path),
        };
        if line.is_none() && picture.is_none() {
            continue;
        }
        let entry = games.entry(system, &start);
        if let (Some(line), Some(_)) = (line, cannoli) {
            // A dot at the start has no meaning there.
            let title = (!line.title.is_empty()).then(|| (Field::Title, line.title.clone()));
            entry.fields.extend(title);
        } else if let Some(line) = line {
            if line.hidden() {
                entry.fields.insert(Field::Hidden, "true".into());
            }
            // `.hidden` is only a mark, but `.Orbit` still has the title.
            let title = line.title.trim_start_matches('.');
            if !title.is_empty() && !(line.hidden() && title == "hidden") {
                entry.fields.insert(Field::Title, title.into());
            }
        }
        if let Some(picture) = picture {
            card::picture(entry, MediaType::Cover, picture);
        }
    }
    // Arcade maps name whole sets, so missing files are counted and not listed.
    let missing = unused.keys().filter(|file| !folder.join(file).exists()).count();
    if missing > 0 && own_map.is_some() {
        let text = format!("{missing} names in this file belong to games that aren't there.");
        notes.push(note("entry-without-file", &map_file, text));
    }
}

/// A path line of a collection or favourites file, as a game on the card.
fn listed_game<'a>(
    base: &Path,
    systems: &'a [SourceSystem],
    line: &str,
) -> Option<(&'a SourceSystem, PathBuf)> {
    let path = card::on_card(base, base, line).filter(|path| path.is_file())?;
    Some((card::system_of(systems, &path)?, path))
}

/// MyMinUI's favourites. A line may carry a second name after a tab.
fn add_favourites(base: &Path, systems: &[SourceSystem], games: &mut Games, notes: &mut Vec<Note>) {
    let file = base.join(".userdata/shared/.minui/favorite.txt");
    let Ok(bytes) = read_file(&file) else { return };
    let mut missing = 0;
    for line in parse_collection(&bytes) {
        match listed_game(base, systems, line.split('\t').next().unwrap_or(&line)) {
            Some((system, path)) => {
                games.entry(system, &path).fields.insert(Field::Favorite, "true".into());
            }
            None => missing += 1,
        }
    }
    if missing > 0 {
        let text = format!("{missing} favourites name games that aren't there.");
        notes.push(note("entry-without-file", &file, text));
    }
}

/// `Collections/<Name>.txt`, in the order of the lines.
fn collections(
    base: &Path,
    systems: &[SourceSystem],
    games: &mut Games,
    notes: &mut Vec<Note>,
) -> Vec<SourceCollection> {
    let Some(folder) = card::child(base, "Collections") else { return Vec::new() };
    let names = read_file(&folder.join("map.txt")).map(|bytes| parse_map(Launcher::Minui, &bytes));
    let names = names.unwrap_or_default();
    let mut collections = Vec::new();
    for (file, path) in files_in(&folder) {
        if is_hidden_name(&file) || card::kind(&path) != "txt" {
            continue;
        }
        let renamed = names.iter().find(|line| line.file == file && !line.hidden());
        let mut collection = SourceCollection {
            name: renamed.map_or_else(|| card::stem(&path), |line| line.title.clone()),
            ..SourceCollection::default()
        };
        let lines = match read_file(&path) {
            Ok(bytes) => parse_collection(&bytes),
            Err(problem) => {
                notes.push(note("broken-list", &path, problem));
                continue;
            }
        };
        for line in lines {
            match listed_game(base, systems, &line) {
                Some((system, game)) => {
                    collection.entries.push(games.entry(system, &game).key.clone());
                }
                None => collection.missing.push(line),
            }
        }
        if !collection.missing.is_empty() {
            let text =
                format!("{} games of this collection aren't there.", collection.missing.len());
            notes.push(note("entry-without-file", &path, text));
        }
        collections.push(collection);
    }
    collections
}

#[cfg(test)]
mod minui_muos_read;
