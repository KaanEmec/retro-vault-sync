//! What this app prepared for Daijisho: the games, and beside them a folder for each console
//! with a list and pictures. Daijisho's own library is in a database that no other program can
//! open, so there is nothing else to read.

#[cfg(test)]
mod tests;

use super::card::{self, relative};
use super::{ReadError, folders_in, from_list, game_list, holds_games, note, read_file, system_of};
use crate::detect::Found;
use crate::gamelist::Dialect;
use crate::model::{Note, SourceEntry, SourceLibrary, SourceMedia, SourceSystem};
use crate::rules;
use std::collections::{BTreeMap, HashMap};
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
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        by_name.entry(name_of(&entry.path)).or_default().push(index);
    }

    let pictures = pictures(prepared, &mut library.notes);
    let listed = entries.len();
    // A picture can also belong to a game that isn't in the list.
    if pictures.keys().any(|name| !by_name.contains_key(name)) {
        let files = card::files_below(&system.path, |_| false).into_iter();
        let files = files.filter(|path| card::can_be_game(path, system.system.as_deref()));
        for path in card::without_tracks(files.collect()) {
            let name = name_of(&path);
            let is_listed = by_name.get(&name).is_some_and(|games| games[0] < listed);
            if is_listed || !pictures.contains_key(&name) {
                continue;
            }
            by_name.entry(name).or_default().push(entries.len());
            entries.push(SourceEntry {
                key: format!("{}/{}", system.folder, relative(&system.path, &path)),
                folder: system.folder.clone(),
                path,
                ..SourceEntry::default()
            });
        }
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
        let text = format!("{lost} pictures fit no game in {}.", system.folder);
        library.notes.push(note("artwork-without-game", prepared, text));
    }
    for mut entry in entries {
        if entry.path.is_file() {
            entry.extra.extend(template(&entry.path));
        }
        match entry.path.exists() {
            true => library.entries.push(entry),
            false => library.unfiled.push(entry),
        }
    }
}

/// What a game and its pictures have in common.
fn name_of(path: &Path) -> String {
    card::stem(path).nfc().collect()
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
            let text = format!("{} files here are no pictures that Daijisho takes.", others.len());
            notes.push(note("not-pictures", &folder, text));
        }
        files.sort_by_key(|path| rank(path));
        for path in files {
            let media = SourceMedia { kind: slot.from[0], path: path.clone(), guessed: false };
            found.entry(name_of(&path)).or_default().push(media);
        }
    }
    found
}

/// The tags of a player template, such as `vita_game_id`. It stands for a game without a file
/// and tells the emulator which one to start.
fn template(path: &Path) -> Vec<(String, String)> {
    if card::kind(path) != "dpt" {
        return Vec::new();
    }
    let text = read_file(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let mut lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    if !lines.next().is_some_and(|first| ["# Daijishou Player Template", "# DST"].contains(&first))
    {
        return Vec::new();
    }
    let tag = |line: &str| {
        let (name, value) = line.strip_prefix('[')?.split_once(']')?;
        Some((name.trim().to_string(), value.trim().to_string()))
    };
    lines.filter_map(tag).collect()
}
