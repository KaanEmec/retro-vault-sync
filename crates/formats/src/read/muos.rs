//! muOS cards: games in `ROMS`, and pictures, descriptions, titles and collections in
//! `MUOS/info`.

use super::card::{self, Art, Games};
use super::{ReadError, files_in, folders_in, note, read_file};
use crate::detect::Found;
use crate::model::{Field, MediaType, Note, SourceCollection, SourceLibrary, SourceSystem};
use crate::muos::{parse_names, parse_text};
use crate::systems::{self, FolderSet};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Folder names muOS knows that aren't consoles.
const NOT_CONSOLES: [&str; 6] = ["ports", "apps", "music", "video", "books", "bios"];

/// File types of the catalogue's `box` and `preview` folders that are kept, preferred first.
const PICTURES: [&str; 9] = ["png", "jpg", "jpeg", "apng", "gif", "webp", "qoi", "svg", "bmp"];

/// Title files by folder name, read once. `None` when the folder has no file of its own.
type Names = HashMap<String, Option<BTreeMap<String, String>>>;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    let Some(roms) = card::child(root, "ROMS") else {
        let problem = "there is no ROMS folder".to_string();
        return Err(ReadError::Unreadable { path: root.clone(), problem });
    };
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let set = systems::folders("muos");
    let info = card::below(root, "MUOS/info").unwrap_or_else(|| root.join("MUOS/info"));
    let mut names = Names::new();
    let mut games = Games::default();
    for (folder, path) in folders_in(&roms) {
        if NOT_CONSOLES.iter().any(|name| name.eq_ignore_ascii_case(&folder)) {
            continue;
        }
        let system = card::console(set, &folder, &path, &mut library.notes);
        let system = SourceSystem { folder, path, system };
        let art = catalogue(&info, set, &system);
        let mut found = games_in(&system.path);
        found.retain(|game| card::can_be_game(game, system.system.as_deref()));
        for game in found {
            let title = title(&info, &game, &mut names, &mut library.notes);
            add_game(&system, &game, title, &art, &mut games);
        }
        library.systems.push(system);
    }
    library.collections =
        collections(&info, &roms, &library.systems, &mut games, &mut library.notes);
    let text =
        "muOS keeps emulator assignments off the card. Consoles are taken from folder names.";
    library.notes.push(note("system-guessed", &roms, text));
    library.system_paths.extend(card::below(root, "MUOS/bios"));
    library.entries = games.into_entries();
    Ok(library)
}

/// The launched files of a console folder. A folder with a file of its own name is one game.
fn games_in(folder: &Path) -> Vec<PathBuf> {
    fn walk(folder: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        out.extend(card::without_tracks(files_in(folder).into_iter().map(|(_, p)| p).collect()));
        for (name, path) in folders_in(folder) {
            let starts = ["m3u", "cue", "gdi", "scummvm"]
                .iter()
                .find_map(|kind| card::child(&path, &format!("{name}.{kind}")));
            match starts {
                Some(start) => out.push(start),
                None if depth < 8 && !path.is_symlink() => walk(&path, depth + 1, out),
                None => {}
            }
        }
    }
    let mut games = Vec::new();
    walk(folder, 0, &mut games);
    games
}

/// The catalogue folders of one console. The art is flat, however deep the game lies.
#[derive(Default)]
struct Catalogue {
    pictures: Vec<(MediaType, Art)>,
    text: Art,
}

fn catalogue(info: &Path, set: Option<&FolderSet>, system: &SourceSystem) -> Catalogue {
    let name = set
        .zip(system.system.as_deref())
        .and_then(|(set, id)| set.for_system(id))
        .map(|folder| folder.catalogue);
    let Some(folder) = name.and_then(|name| card::below(info, &format!("catalogue/{name}"))) else {
        return Catalogue::default();
    };
    let mut catalogue = Catalogue::default();
    for (name, kind, types) in [
        ("box", MediaType::Cover, &PICTURES[..]),
        ("box", MediaType::Video, &["mp4"]),
        ("preview", MediaType::Screenshot, &PICTURES),
        ("preview", MediaType::Video, &["mp4"]),
        ("grid", MediaType::Other, &PICTURES),
        ("manual", MediaType::Manual, &["pdf", "txt", "epub", "cbz"]),
    ] {
        if let Some(folder) = card::child(&folder, name) {
            let mut art = Art::default();
            art.add(&folder, types);
            catalogue.pictures.push((kind, art));
        }
    }
    if let Some(folder) = card::child(&folder, "text") {
        catalogue.text.add(&folder, &["txt"]);
    }
    catalogue
}

/// The folder's own names file replaces `global.json` for that folder.
fn title(info: &Path, game: &Path, names: &mut Names, notes: &mut Vec<Note>) -> Option<String> {
    let stem = card::stem(game);
    let mut folder = game.parent()?;
    // A folder that opens as one game is listed in the folder above it.
    if folder.file_name().is_some_and(|name| *name == *stem) {
        folder = folder.parent()?;
    }
    let folder = folder.file_name()?.to_string_lossy();
    for name in [&folder, "global"] {
        let titles = names.entry(name.to_string()).or_insert_with(|| names_file(info, name, notes));
        if let Some(titles) = titles {
            return titles.get(&stem.to_lowercase()).cloned();
        }
    }
    None
}

fn names_file(info: &Path, name: &str, notes: &mut Vec<Note>) -> Option<BTreeMap<String, String>> {
    // The file is named exactly like the folder, capitals included.
    let file = format!("{name}.json");
    let (_, path) = files_in(&info.join("name")).into_iter().find(|(found, _)| *found == file)?;
    let bytes = read_file(&path).ok()?;
    parse_names(&bytes).map_err(|e| notes.push(note("broken-list", &path, e.to_string()))).ok()
}

fn add_game(
    system: &SourceSystem,
    game: &Path,
    title: Option<String>,
    catalogue: &Catalogue,
    games: &mut Games,
) {
    let stem = card::stem(game);
    let pictures: Vec<(MediaType, &Path)> = catalogue
        .pictures
        .iter()
        .filter_map(|(kind, art)| Some((*kind, art.get(&stem)?)))
        .collect();
    let description = catalogue
        .text
        .get(&stem)
        .and_then(|path| read_file(path).ok())
        .map(|bytes| parse_text(&bytes))
        .filter(|text| !text.is_empty());
    if title.is_none() && description.is_none() && pictures.is_empty() {
        return;
    }
    let entry = games.entry(system, game);
    entry.fields.extend(title.map(|title| (Field::Title, title)));
    entry.fields.extend(description.map(|text| (Field::Description, text)));
    for (kind, path) in pictures {
        card::picture(entry, kind, path);
    }
}

/// `collection/[<Name>/]<stem>-<HASH>.cfg`: the first line is the game's path on the device.
fn collections(
    info: &Path,
    roms: &Path,
    systems: &[SourceSystem],
    games: &mut Games,
    notes: &mut Vec<Note>,
) -> Vec<SourceCollection> {
    let Some(top) = card::child(info, "collection") else { return Vec::new() };
    let mut folders = vec![("Collection".to_string(), top.clone())];
    folders.extend(folders_in(&top));
    let mut collections = Vec::new();
    for (name, folder) in folders {
        let mut collection = SourceCollection { name, ..SourceCollection::default() };
        for (_, path) in files_in(&folder) {
            if card::kind(&path) != "cfg" {
                continue;
            }
            let Ok(bytes) = read_file(&path) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let line = text.lines().next().unwrap_or_default().trim();
            // The mount point differs between the card slots, so only the rest counts.
            let game = line
                .to_ascii_lowercase()
                .find("/roms/")
                .and_then(|at| card::on_card(roms, roms, &line[at + "/roms/".len()..]))
                .filter(|game| game.is_file());
            match game.and_then(|game| Some((card::system_of(systems, &game)?, game))) {
                Some((system, game)) => {
                    collection.entries.push(games.entry(system, &game).key.clone());
                }
                None => collection.missing.push(line.to_string()),
            }
        }
        if !collection.missing.is_empty() {
            let text =
                format!("{} games of this collection aren't there.", collection.missing.len());
            notes.push(note("entry-without-file", &folder, text));
        }
        if !collection.entries.is_empty() || !collection.missing.is_empty() {
            collections.push(collection);
        }
    }
    collections
}

#[cfg(test)]
mod minui_muos_read;
