//! ES-DE, alone or as part of EmuDeck and RetroDECK.

mod artwork;
mod roots;
#[cfg(test)]
mod tests;

use super::{
    ReadError, files_in, folders_in, from_list, game_list, holds_games, note, read_file, system_of,
};
use crate::detect::Found;
use crate::gamelist::{Dialect, xml};
use crate::model::{Field, Note, SettingsFile, SourceCollection, SourceLibrary, SourceSystem};
pub(super) use roots::Places;
use roots::Roots;
pub(super) use roots::cannoli_games;
pub use roots::{folder_settings, folders_in_use, taken_by_name};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Folders of EmuDeck that hold scripts to start programs.
const EMUDECK_LAUNCHERS: [&str; 4] = ["cloud", "desktop", "generic-applications", "remoteplay"];

/// Folders of EmuDeck with installed content of an emulator between the games.
const EMUDECK_INSTALLED: [&str; 2] = ["wiiu/mlc01", "xbox360/content"];

struct Console {
    source: SourceSystem,
    /// Names of its folders for lists and artwork. Several when another folder is a link to it.
    names: Vec<String>,
}

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    if !found.root.is_dir() {
        let problem = "the folder isn't there".to_string();
        return Err(ReadError::Unreadable { path: found.root.clone(), problem });
    }
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let roots = roots::find(found, &mut library.notes)?;
    let consoles = consoles(found, &roots);
    for console in &consoles {
        read_console(console, &roots, &mut library);
        library.systems.push(console.source.clone());
    }
    if let Some(data) = &roots.app_data {
        read_collections(&data.join("collections"), &roots, &mut library);
        let custom = ["es_systems.xml", "es_find_rules.xml", "es_systems_sorting.xml"];
        let custom = custom.map(|name| data.join("custom_systems").join(name));
        library.settings = custom.into_iter().filter(|path| path.is_file()).map(settings).collect();
    }
    library.system_paths.extend(roots.bios.clone());
    note_what_was_left(found, &roots, &consoles, &mut library.notes);
    Ok(library)
}

fn settings(path: PathBuf) -> SettingsFile {
    let (emulator, kind) = ("es-de".into(), "settings".into());
    SettingsFile { path, emulator, kind, system: None, entry_key: None }
}

/// The console folders that hold something.
fn consoles(found: &Found, roots: &Roots) -> Vec<Console> {
    let custom = custom_systems(found, roots);
    let mut folders = folders_in(&roots.games);
    // The person's own systems can lie anywhere.
    for (path, _) in &custom {
        if !folders.iter().any(|(_, known)| known == path) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            folders.push((name, path.clone()));
        }
    }
    // The real folder comes before links to it, such as `genesis` for `megadrive`.
    folders.sort_by_key(|(_, path)| path.is_symlink());
    let mut consoles: Vec<Console> = Vec::new();
    let mut seen: HashMap<PathBuf, usize> = HashMap::new();
    for (folder, path) in folders {
        if found.product == "emudeck" && EMUDECK_LAUNCHERS.contains(&folder.as_str()) {
            continue;
        }
        let own = custom.iter().find(|(custom, _)| *custom == path).map(|(_, own)| own);
        let name = own.map_or(&folder, |own| &own.name).clone();
        let Ok(real) = path.canonicalize() else { continue };
        if let Some(&known) = seen.get(&real) {
            consoles[known].names.push(name);
            continue;
        }
        if !holds_games(&path) && list_of(roots, &name).is_none() {
            continue;
        }
        let system = system_of(found, &name)
            .or_else(|| system_of(found, &own?.platform))
            .or_else(|| system_of(found, &folder));
        seen.insert(real, consoles.len());
        consoles.push(Console { source: SourceSystem { folder, path, system }, names: vec![name] });
    }
    consoles.sort_by(|a, b| a.source.folder.cmp(&b.source.folder));
    consoles
}

fn list_of(roots: &Roots, name: &str) -> Option<PathBuf> {
    let list = roots.lists.as_ref()?.join(name).join("gamelist.xml");
    list.is_file().then_some(list)
}

struct CustomSystem {
    name: String,
    platform: String,
}

/// `custom_systems/es_systems.xml`, where the name of a system and its folder can differ.
fn custom_systems(found: &Found, roots: &Roots) -> Vec<(PathBuf, CustomSystem)> {
    let Some(data) = &roots.app_data else { return Vec::new() };
    let Ok(bytes) = read_file(&data.join("custom_systems/es_systems.xml")) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let systems = xml::elements(&text).unwrap_or_default();
    let systems = systems.iter().filter(|e| e.name == "systemList").flat_map(|e| &e.children);
    let system = |element: &xml::Element| {
        let value = |tag: &str| {
            let child = element.children.iter().find(|e| e.name == tag)?;
            Some(xml::decode(&text[child.inner.clone()]).trim().to_string())
        };
        let path = in_games(&value("path")?, roots);
        let platform = value("platform").unwrap_or_default();
        let is_here = !super::is_on_foreign_server(found, &path) && path.is_dir();
        is_here.then_some((path, CustomSystem { name: value("name")?, platform }))
    };
    systems.filter(|e| e.name == "system").filter_map(system).collect()
}

fn in_games(written: &str, roots: &Roots) -> PathBuf {
    match written.strip_prefix("%ROMPATH%") {
        Some(rest) => roots.games.join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(written),
    }
}

fn read_console(console: &Console, roots: &Roots, library: &mut SourceLibrary) {
    let system = &console.source;
    let mut artwork = artwork::Artwork::new();
    if let Some(media) = &roots.media {
        for name in &console.names {
            for (game, media) in artwork::read(&media.join(name)) {
                artwork.entry(game).or_default().extend(media);
            }
        }
    }
    let mut keys = HashSet::new();
    let mut used = HashSet::new();
    for path in lists_in_use(console, roots, &mut library.notes) {
        library.lists.push(path.clone());
        let Some(list) = game_list(&path, Dialect::of("es-de"), &mut library.notes) else {
            continue;
        };
        let console_emulator = list.alternative_emulator.filter(|label| !label.is_empty());
        if let Some(emulator) = &console_emulator {
            let text = format!(
                "{} uses the emulator {emulator:?} unless a game says otherwise.",
                system.folder
            );
            library.notes.push(note("system-emulator", &path, text));
        }
        for entry in &list.entries {
            if entry.folder {
                if entry.fields.keys().any(|field| *field != Field::Title) {
                    let text = "The list has details about this folder, which aren't kept.";
                    library.notes.push(note(
                        "folder-details",
                        &system.path.join(&entry.file),
                        text,
                    ));
                }
                continue;
            }
            let Some(mut game) = from_list(entry, system, &mut library.notes) else { continue };
            if !game.path.exists() {
                let name = artwork::name_of(&game);
                game.media = artwork.get(&name).cloned().unwrap_or_default();
                used.insert(name);
                library.unfiled.push(game);
                continue;
            }
            // Only a folder named like a file, such as `Orbit.m3u`, is a game.
            if game.path.is_dir() && game.path.extension().is_none() {
                let text = "The list names a folder as a game, which ES-DE skips.";
                library.notes.push(note("ignored-entry", &game.path, text));
                continue;
            }
            // It isn't the game's own choice, so it is only kept with what the source said.
            if let Some(emulator) = &console_emulator
                && !game.fields.contains_key(&Field::Emulator)
            {
                game.extra.push(("alternativeEmulator".into(), emulator.clone()));
            }
            if keys.insert(game.key.clone()) {
                let name = artwork::name_of(&game);
                game.media = artwork.get(&name).cloned().unwrap_or_default();
                used.insert(name);
                library.entries.push(game);
            }
        }
    }
    artwork.retain(|name, _| !used.contains(name));
    artwork::attach_unlisted(system, artwork, library);
}

/// The lists ES-DE reads. Any other list may be years old.
fn lists_in_use(console: &Console, roots: &Roots, notes: &mut Vec<Note>) -> Vec<PathBuf> {
    let beside = console.source.path.join("gamelist.xml");
    let mut lists: Vec<PathBuf> =
        console.names.iter().filter_map(|name| list_of(roots, name)).collect();
    if !beside.is_file() {
        return lists;
    }
    let unused = match roots.lists_beside_games {
        true => std::mem::replace(&mut lists, vec![beside]),
        false => vec![beside],
    };
    for list in unused {
        notes.push(note("other-list", &list, "ES-DE doesn't use this list, so it wasn't read."));
    }
    lists
}

/// `custom-Harbour.cfg` with one path in each line.
fn read_collections(folder: &Path, roots: &Roots, library: &mut SourceLibrary) {
    for (file, path) in files_in(folder) {
        let name = file.strip_prefix("custom-").and_then(|name| name.strip_suffix(".cfg"));
        let Some(name) = name else { continue };
        let bytes = match read_file(&path) {
            Ok(bytes) => bytes,
            Err(problem) => {
                library.notes.push(note("broken-list", &path, problem));
                continue;
            }
        };
        let mut collection = SourceCollection { name: name.into(), ..Default::default() };
        let text = String::from_utf8_lossy(&bytes);
        for line in text.trim_start_matches('\u{feff}').lines().filter(|line| !line.is_empty()) {
            match key_of(line, roots, &library.systems) {
                Some(key) if collection.entries.contains(&key) => {}
                Some(key) => collection.entries.push(key),
                None => collection.missing.push(line.into()),
            }
        }
        library.collections.push(collection);
    }
}

/// The key of a game that a collection names, if the game exists.
fn key_of(line: &str, roots: &Roots, systems: &[SourceSystem]) -> Option<String> {
    let path = in_games(line, roots);
    systems.iter().find_map(|system| {
        // The disk isn't asked about a path outside, which can be on a server.
        super::key(system, &path)
            .filter(|_| path.exists())
            .or_else(|| super::key(system, &super::on_this_computer(line, system)?))
    })
}

fn note_what_was_left(found: &Found, roots: &Roots, consoles: &[Console], notes: &mut Vec<Note>) {
    if let Some(lists) = &roots.lists {
        for (name, path) in folders_in(lists) {
            let known = consoles.iter().any(|console| console.names.contains(&name));
            if !known && path.join("gamelist.xml").is_file() {
                let text = "There is a game list for this console, but no folder with its games.";
                notes.push(note("list-without-folder", &path, text));
            }
        }
    }
    if let Some(unused) = &roots.unused_games {
        for (_, path) in folders_in(unused).iter().filter(|(_, path)| holds_games(path)) {
            let text = format!(
                "{} uses {} for its games, so what is in this folder was left out.",
                found.name,
                roots.games.display()
            );
            notes.push(note("outside-games-folder", path, text));
        }
    }
    if found.product != "emudeck" {
        return;
    }
    for folder in EMUDECK_INSTALLED.map(|folder| roots.games.join(folder)) {
        if folder.is_dir() {
            let text = "An emulator keeps installed content here. These files aren't games.";
            notes.push(note("not-games", &folder, text));
        }
    }
    if let Some(saves) = &roots.saves {
        let emulators = folders_in(saves);
        let links = emulators.iter().flat_map(|(_, path)| folders_in(path));
        let real = saves.canonicalize().unwrap_or_else(|_| saves.clone());
        let outside = |path: &PathBuf| path.canonicalize().is_ok_and(|p| !p.starts_with(&real));
        let count = links.filter(|(_, path)| outside(path)).count();
        if count > 0 {
            let text = format!(
                "{count} folders for saved games are links to folders of the emulators. \
                 They weren't followed."
            );
            notes.push(note("linked-saves", saves, text));
        }
    }
}
