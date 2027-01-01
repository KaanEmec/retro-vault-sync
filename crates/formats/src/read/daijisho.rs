//! What this app prepared for Daijisho: the games, and beside them a folder for each console
//! with a list and pictures. Daijisho's own library is in a database that no other program can
//! open, so there is nothing else to read.

#[cfg(test)]
mod tests;

use super::card::{self, relative};
use super::{ReadError, folders_in, from_list, game_list, holds_games, note, read_file, system_of};
use crate::descriptors;
use crate::detect::Found;
use crate::gamelist::Dialect;
use crate::model::{Note, SourceEntry, SourceLibrary, SourceMedia, SourceSystem};
use crate::paths::{file_name, parent, resolve};
use crate::rules;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let folder = |name| {
        card::child(&found.root, name).ok_or_else(|| ReadError::Unreadable {
            path: found.root.clone(),
            problem: format!("there is no {name} folder"),
        })
    };
    let (games, prepared) = (folder("ROMs")?, folder("Daijisho-import")?);
    let mut library = SourceLibrary { product: found.product.clone(), ..SourceLibrary::default() };
    for (folder, path) in folders_in(&games) {
        if let Some(list) = card::child(&path, "gamelist.xml") {
            let text = "This list isn't Daijisho's, so it wasn't read. It can hold details that \
                        Daijisho's lacks, such as ratings.";
            library.notes.push(note("other-list", &list, text));
        }
        let prepared = card::child(&prepared, &folder);
        if prepared.is_none() && !holds_games(&path) {
            continue;
        }
        let system = system_of(found, &folder);
        let system = SourceSystem { folder, path, system };
        if let Some(prepared) = prepared {
            read_console(&system, &prepared, &mut library);
        }
        library.systems.push(system);
    }
    for (folder, path) in folders_in(&prepared) {
        if card::child(&games, &folder).is_none() {
            let text = "There is a list or artwork for this console, but no folder with its games.";
            library.notes.push(note("list-without-folder", &path, text));
        }
    }
    Ok(library)
}

fn read_console(system: &SourceSystem, prepared: &Path, library: &mut SourceLibrary) {
    let mut entries: Vec<SourceEntry> = Vec::new();
    if let Some(path) = card::child(prepared, "gamelist.xml") {
        let list = game_list(&path, Dialect::of("daijisho"), &mut library.notes);
        library.lists.push(path);
        let listed = list.into_iter().flat_map(|list| list.entries).filter(|entry| !entry.folder);
        entries.extend(listed.filter_map(|one| from_list(&one, system, &mut library.notes)));
    }
    let pictures = pictures(prepared, &mut library.notes);
    if !pictures.is_empty() {
        add_unlisted(system, &pictures, &mut entries);
    }
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        by_name.entry(name_of(&entry.path)).or_default().push(index);
    }
    let mut lost = 0;
    for (name, media) in pictures {
        match by_name.get(&name).map(Vec::as_slice) {
            Some([game]) => entries[*game].media = media,
            Some(games) => {
                let text = format!(
                    "{} games have this file name. Whose picture it is isn't known, so it was \
                     left out.",
                    games.len()
                );
                let notes = media.iter().map(|one| note("shared-picture", &one.path, &*text));
                library.notes.extend(notes);
            }
            None => lost += media.len(),
        }
    }
    if lost > 0 {
        let pictures = if lost == 1 { "picture fits" } else { "pictures fit" };
        let text = format!("{lost} {pictures} no game in {}.", system.folder);
        library.notes.push(note("artwork-without-game", prepared, text));
    }
    for entry in entries {
        match entry.path.exists() {
            true => library.entries.push(entry),
            false => library.unfiled.push(entry),
        }
    }
}

/// Games that aren't in the list and have the name of a picture. Whether or not the list has a
/// game of that name, the picture can be theirs.
fn add_unlisted(
    system: &SourceSystem,
    pictures: &BTreeMap<String, Vec<SourceMedia>>,
    entries: &mut Vec<SourceEntry>,
) {
    let place = |path: &Path| comparable(&relative(&system.path, path));
    let mut known: HashSet<String> = entries.iter().map(|entry| place(&entry.path)).collect();
    known.extend(entries.iter().flat_map(|entry| named_in(system, &entry.path)));
    let files = card::files_below(&system.path, |_| false).into_iter();
    let files = files.filter(|path| card::can_be_game(path, system.system.as_deref()));
    for path in card::without_tracks(files.collect()) {
        if !pictures.contains_key(&name_of(&path)) {
            continue;
        }
        known.extend(named_in(system, &path));
        // A game can also be a whole folder.
        let mut above = path.ancestors().take_while(|above| *above != system.path);
        if above.any(|at| known.contains(&place(at))) {
            continue;
        }
        entries.push(SourceEntry {
            key: format!("{}/{}", system.folder, relative(&system.path, &path)),
            folder: system.folder.clone(),
            path,
            ..SourceEntry::default()
        });
    }
}

/// The files that a playlist or cue sheet names. They can have its name, and are the same game.
fn named_in(system: &SourceSystem, path: &Path) -> Vec<String> {
    let place = relative(&system.path, path);
    let Some(kind) = descriptors::kind_of(&place) else { return Vec::new() };
    let bytes = read_file(path).unwrap_or_default();
    let named = descriptors::parse(kind, file_name(&place), &bytes).unwrap_or_default();
    let files = named.iter().filter_map(|one| resolve(parent(&place), &one.path()));
    files.map(|file| comparable(&file)).collect()
}

/// What a game and its pictures have in common.
fn name_of(path: &Path) -> String {
    comparable(&card::stem(path))
}

/// Cards ignore case, and macOS writes accents in its own way.
fn comparable(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

/// The pictures of a console by the name of their game, the preferred type first.
fn pictures(prepared: &Path, notes: &mut Vec<Note>) -> BTreeMap<String, Vec<SourceMedia>> {
    let mut found: BTreeMap<String, Vec<SourceMedia>> = BTreeMap::new();
    let slots = rules::get("daijisho").map(|target| target.media.as_slice()).unwrap_or_default();
    for slot in slots {
        let Some(folder) = card::child(prepared, &slot.name) else { continue };
        let rank = |path: &Path| slot.formats.iter().position(|format| *format == card::kind(path));
        let (mut files, others): (Vec<PathBuf>, Vec<PathBuf>) =
            card::files_below(&folder, |_| false)
                .into_iter()
                .partition(|path| rank(path).is_some());
        if !others.is_empty() {
            let text = format!("Files here that Daijisho takes for no picture: {}.", others.len());
            notes.push(note("not-pictures", &folder, text));
        }
        files.sort_by_key(|path| rank(path));
        for path in files {
            let media = SourceMedia {
                kind: slot.from[0],
                path: path.clone(),
                guessed: false,
                smaller: false,
                provided: None,
                region: None,
            };
            found.entry(name_of(&path)).or_default().push(media);
        }
    }
    found
}
