//! Cards of MinUI, NextUI, MyMinUI and PakUI. The tag in a folder name picks the console,
//! `map.txt` holds titles, and `Collections` holds lists of games.

use super::card::{self, Games};
use super::{ReadError, files_in, folders_in, note, read_file};
use crate::detect::Found;
use crate::minui::{MapLine, is_hidden_name, parse_collection, parse_map};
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
    let Some(roms) = card::child(&base, "Roms") else {
        let problem = "there is no Roms folder".to_string();
        return Err(ReadError::Unreadable { path: base, problem });
    };
    let set = rules::get(&found.product).and_then(|rules| systems::folders(&rules.folders));
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let mut games = Games::default();
    for (folder, path) in folders_in(&roms) {
        if is_hidden_name(&folder) || folder == "Imgs" {
            continue;
        }
        let system = card::console(set, &folder, &path, &mut library.notes);
        let system = SourceSystem { folder, path, system };
        read_folder(&system, &system.path, 0, &mut games, &mut library.notes);
        library.systems.push(system);
    }
    add_favourites(&base, &library.systems, &mut games, &mut library.notes);
    library.collections = collections(&base, &library.systems, &mut games, &mut library.notes);
    library.system_paths.extend(card::child(&base, "Bios"));
    library.entries = games.into_entries();
    Ok(library)
}

/// One folder as the launcher lists it.
fn read_folder(
    system: &SourceSystem,
    folder: &Path,
    depth: usize,
    games: &mut Games,
    notes: &mut Vec<Note>,
) {
    let map_file = folder.join("map.txt");
    let map = read_file(&map_file).map(|bytes| parse_map(&bytes)).unwrap_or_default();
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
            None if depth < MAX_DEPTH => read_folder(system, &path, depth + 1, games, notes),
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
        let picture = art.iter().find_map(|(pictures, whole)| {
            let names = if *whole { [&file, &name] } else { [&stem.to_string(), &name] };
            names.iter().find_map(|n| pictures.get(&format!("{n}.png").to_lowercase()))
        });
        if line.is_none() && picture.is_none() {
            continue;
        }
        let entry = games.entry(system, &start);
        if let Some(line) = line {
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
    if missing > 0 {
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
    let names = read_file(&folder.join("map.txt")).map(|bytes| parse_map(&bytes));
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
