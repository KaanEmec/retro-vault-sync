//! The games the lists name, with their artwork and launch choices.

use super::super::note;
use super::super::read_file;
use super::choices::{Settings, emulators_cfg, retropie_key};
use super::files::{self, Files};
use super::layout::Layout;
use super::media::{ByName, find_copies_of_the_cover, kind_of_tag};
use super::recalbox;
use super::systems_found::Found;
use crate::descriptors;
use crate::gamelist::{self, Dialect, Entry};
use crate::model::{Field, Fields, SourceEntry, SourceLibrary, SourceMedia};
use crate::paths::file_stem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Discs that got no entry of their own, and the key of the game they belong to.
pub(super) type Removed = HashMap<PathBuf, String>;

pub(super) fn read(
    layout: &Layout,
    product: &str,
    systems: &[Found],
    files: &mut Files,
    library: &mut SourceLibrary,
) -> Removed {
    let choices = Choices::read(layout, product, files);
    let mut removed = Removed::new();
    for system in systems {
        if layout.saves_beside {
            saves(&system.path, 3, library);
        }
        choices.system_default(system, library);
        let Some(list) = list_entries(layout, product, system, files, library) else { continue };

        let by_name = ByName::index(&system.path, files);
        let mut games: Vec<SourceEntry> = Vec::new();
        let mut keys = HashSet::new();
        for entry in list.into_iter().filter(|e| !e.folder && !e.superseded) {
            let (path, relative, is_there) = match game_file(system, &entry.file, files) {
                Some((path, relative)) => (path, relative, true),
                None => {
                    let text = format!("The list names {:?}, which isn't there.", entry.file);
                    library.notes.push(note("entry-without-file", &system.path, text));
                    let Some(relative) = named_relative(system, &entry.file) else { continue };
                    (system.path.join(&relative), relative, false)
                }
            };
            let key = format!("{}/{relative}", system.folder);
            if !keys.insert(key.clone()) {
                continue;
            }
            if entry.ignored {
                let text = "The launcher skips this entry because of the way its path is written.";
                library.notes.push(note("ignored-entry", &path, text));
            }
            let mut game = SourceEntry {
                discs: Vec::new(),
                key,
                folder: system.folder.clone(),
                path,
                unlisted: false,
                fields: entry.fields,
                raw: entry.raw,
                extra: entry.extra,
                ..SourceEntry::default()
            };
            choices.apply(&system.name, &relative, &mut game);
            if product == "recalbox" {
                recalbox::overrides(layout, system, &relative, files, &mut game, library);
            }
            for (tag, written) in &entry.media {
                let Some(path) = media_file(layout, product, system, written, files) else {
                    let text = format!("The list names {written:?}, which isn't there.");
                    library.notes.push(note("media-without-file", &system.path, text));
                    continue;
                };
                let (kind, guessed) = kind_of_tag(tag);
                game.media.push(SourceMedia {
                    kind,
                    path,
                    guessed,
                    smaller: false,
                    provided: None,
                    region: None,
                });
            }
            let stem = file_stem(&relative);
            let title = game.fields.get(&Field::Title).map_or(stem, String::as_str).to_string();
            // Recalbox shows only what a tag names.
            if product != "recalbox" {
                by_name.add(&[stem, &title], &mut game.media);
            }
            if product == "retropie" {
                find_copies_of_the_cover(&mut game.media);
            }
            if is_there {
                games.push(game);
            } else {
                library.unfiled.push(game);
            }
        }
        join_hidden_discs(&mut games, product == "recalbox", files, library, &mut removed);
        library.entries.append(&mut games);
    }
    removed
}

/// The entries of the list in use, with the edits the program hasn't saved into it yet.
fn list_entries(
    layout: &Layout,
    product: &str,
    system: &Found,
    files: &mut Files,
    library: &mut SourceLibrary,
) -> Option<Vec<Entry>> {
    let Some(path) = system.list.as_deref() else {
        if product == "recalbox" {
            recalbox::without_list(&system.path, files, library);
        }
        return None;
    };
    library.lists.push(path.to_path_buf());
    let dialect = Dialect::of(product);
    let mut bytes = match read_file(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            library.notes.push(note("broken-list", path, e.to_string()));
            return None;
        }
    };
    let mut pending = Vec::new();
    for template in &layout.pending {
        let folder = template.replace("{folder}", &system.name);
        let Some(folder) = files.find(&layout.home, &folder) else { continue };
        for name in files::sorted(&folder) {
            if name.to_ascii_lowercase().ends_with(".xml") {
                pending.extend(files.find(&folder, &name).and_then(|f| read_file(&f).ok()));
            }
        }
    }
    let pending: Vec<&[u8]> = pending.iter().map(Vec::as_slice).collect();
    if let Ok(merged) = gamelist::with_pending_edits(&bytes, &pending, &system.name, dialect) {
        bytes = merged;
    }
    match gamelist::read(&bytes, dialect) {
        Ok(mut list) => {
            if product == "recalbox" {
                recalbox::list(&mut list, &system.path, files, library);
            }
            Some(list.entries)
        }
        Err(e) => {
            library.notes.push(note("broken-list", path, e.to_string()));
            None
        }
    }
}

/// The file of an entry, and its path below the system folder. A bare path is taken too, even
/// where the program itself would skip it. Outside the system folder nothing is a game.
fn game_file(system: &Found, written: &str, files: &mut Files) -> Option<(PathBuf, String)> {
    let path = if written.starts_with('/') || written.get(1..3) == Some(":/") {
        // The device's own path: what follows the console folder.
        let folder = format!("/{}/", system.path.file_name()?.to_str()?);
        files.find(&system.path, &written[written.rfind(&folder)? + folder.len()..])
    } else {
        files.find(&system.path, written)
    }?;
    let relative = path.strip_prefix(&system.path).ok()?;
    let parts: Option<Vec<&str>> = relative.iter().map(|part| part.to_str()).collect();
    let relative = parts?.join("/");
    (!relative.is_empty()).then_some((path, relative))
}

/// The path below the system folder that an entry names, whether its file is there or not.
fn named_relative(system: &Found, written: &str) -> Option<String> {
    let written = written.replace('\\', "/");
    let inside = if written.starts_with('/') || written.get(1..3) == Some(":/") {
        let folder = format!("/{}/", system.path.file_name()?.to_str()?);
        &written[written.rfind(&folder)? + folder.len()..]
    } else {
        &written
    };
    let parts: Vec<&str> = inside.split('/').filter(|part| !matches!(*part, "" | ".")).collect();
    (!parts.is_empty() && !parts.contains(&"..")).then(|| parts.join("/"))
}

fn media_file(
    layout: &Layout,
    product: &str,
    system: &Found,
    written: &str,
    files: &mut Files,
) -> Option<PathBuf> {
    let path = if let Some(relative) = written.strip_prefix("~/") {
        files.find(&layout.tilde(product), relative)
    } else if written.starts_with('/') || written.get(1..3) == Some(":/") {
        files.find_device(&layout.home, written)
    } else {
        files.find(&system.path, written)
    };
    path.filter(|path| path.is_file())
}

/// Launch choices that aren't in the list.
struct Choices {
    settings: Settings,
    /// `batocera.conf` overrides the tags. RetroBat's settings only fill what the tags leave open.
    settings_win: bool,
    /// RetroPie's `/opt/retropie/configs`, and its choices for single games.
    retropie: Option<(PathBuf, HashMap<String, String>)>,
}

impl Choices {
    fn read(layout: &Layout, product: &str, files: &mut Files) -> Choices {
        let mut find = |path: &str| files.find(&layout.home, path);
        let settings = match product {
            "batocera" => find("system/batocera.conf").and_then(|f| Settings::conf(&f)),
            // Older KNULLI versions used Batocera's name.
            "knulli" => find("system/knulli.conf")
                .or_else(|| find("system/batocera.conf"))
                .and_then(|f| Settings::conf(&f)),
            "retrobat" => find("emulationstation/.emulationstation/es_settings.cfg")
                .and_then(|f| Settings::es_settings(&f)),
            // Only its emulator choices for whole systems are kept.
            "recalbox" => find("system/recalbox.conf").and_then(|f| Settings::conf(&f)),
            _ => None,
        };
        let retropie = layout.disk.as_ref().and_then(|disk| {
            let configs = files.find(disk, "opt/retropie/configs")?;
            let games = files.find(&configs, "all/emulators.cfg");
            Some((configs, games.map(|f| emulators_cfg(&f)).unwrap_or_default()))
        });
        Choices {
            settings: settings.unwrap_or_default(),
            settings_win: product != "retrobat",
            retropie,
        }
    }

    fn apply(&self, system: &str, file: &str, game: &mut SourceEntry) {
        // RetroBat's settings use its system names, which differ from three folders.
        let named = match system {
            "pb" => "powerbomberman",
            "windows" => "Windows",
            "loopy" => "casloopy",
            name => name,
        };
        for (option, value) in self.settings.game(named, file) {
            let field = match *option {
                "emulator" => Field::Emulator,
                "core" => Field::Core,
                _ => {
                    game.extra.push((option.to_string(), value.clone()));
                    continue;
                }
            };
            if self.settings_win || !game.fields.contains_key(&field) {
                game.fields.insert(field, value.clone());
            }
        }
        let chosen = self.retropie.as_ref();
        if let Some(emulator) = chosen.and_then(|(_, games)| games.get(&retropie_key(system, file)))
        {
            game.fields.insert(Field::Emulator, emulator.clone());
        }
    }

    /// A choice for the whole system has no field. It is reported.
    fn system_default(&self, found: &Found, library: &mut SourceLibrary) {
        let system = found.name.as_str();
        let mut chosen: Vec<(&str, String)> = Vec::new();
        for (name, option, value) in &self.settings.systems {
            if name == system {
                chosen.push((option, value.clone()));
            }
        }
        if let Some((configs, _)) = &self.retropie {
            let path = configs.join(system).join("emulators.cfg");
            chosen.extend(emulators_cfg(&path).remove("default").map(|value| ("emulator", value)));
        }
        for (option, value) in chosen {
            let text =
                format!("{system} uses the {option} {value:?} unless a game says otherwise.");
            library.notes.push(note("system-emulator", &found.path, text));
        }
    }
}

/// A launcher without a filter for disc files lists them beside their playlist, so people hide
/// them. Those entries are part of the game, not games of their own. Recalbox leaves out every
/// file that a playlist or cue sheet names, hidden or not. So a disc there can have been a game
/// with details of its own, which fill what the game doesn't have.
fn join_hidden_discs(
    games: &mut Vec<SourceEntry>,
    all: bool,
    files: &mut Files,
    library: &mut SourceLibrary,
    removed: &mut Removed,
) {
    let is_part =
        |game: &SourceEntry| all || game.fields.get(&Field::Hidden).is_some_and(|v| v == "true");
    let parts: HashSet<PathBuf> =
        games.iter().filter(|game| is_part(game)).map(|game| game.path.clone()).collect();
    let mut owners: HashMap<PathBuf, PathBuf> = HashMap::new();
    for game in games.iter() {
        for disc in discs(&game.path, files, 2) {
            // A playlist can name itself or one that names it back. The first one is the game then.
            if !owners_of(&game.path, &owners, &parts).any(|path| path == disc) {
                owners.insert(disc, game.path.clone());
            }
        }
    }
    let (discs, rest): (Vec<_>, Vec<_>) = std::mem::take(games)
        .into_iter()
        .partition(|game| parts.contains(&game.path) && owners.contains_key(&game.path));
    *games = rest;
    for disc in discs {
        let owner = owners_of(&disc.path, &owners, &parts).last();
        let Some(game) = games.iter_mut().find(|game| Some(&*game.path) == owner) else { continue };
        removed.insert(disc.path.clone(), game.key.clone());
        let mut left = Vec::new();
        for media in disc.media {
            match game.media.iter().find(|own| own.kind == media.kind) {
                None => game.media.push(media),
                Some(own) if own.path != media.path => {
                    left.push(media.kind.to_string().replace('_', " "));
                }
                Some(_) => {}
            }
        }
        if all {
            left.extend(fill_from_disc(game, disc.fields, disc.raw, disc.extra));
            if !left.is_empty() {
                let text = format!(
                    "This disc has details that differ from those of its game {}. They aren't \
                     taken over: {}.",
                    game.key,
                    left.join(", ")
                );
                library.notes.push(note("disc-details-left-out", &disc.path, text));
            }
        }
    }
}

/// A file, and what it belongs to: a track to its cue sheet, and that one to its playlist. The
/// last one is the game.
fn owners_of<'a>(
    path: &'a Path,
    owners: &'a HashMap<PathBuf, PathBuf>,
    parts: &'a HashSet<PathBuf>,
) -> impl Iterator<Item = &'a Path> {
    std::iter::successors(Some(path), move |path| {
        owners.get(*path).filter(|_| parts.contains(*path)).map(PathBuf::as_path)
    })
}

/// Returns the names of the details where the game has another value.
fn fill_from_disc(
    game: &mut SourceEntry,
    fields: Fields,
    mut raw: Fields,
    extra: Vec<(String, String)>,
) -> Vec<String> {
    let mut left = Vec::new();
    let is_choice = |field: &Field| matches!(field, Field::Emulator | Field::Core);
    // An emulator and its core belong together.
    let has_choice = game.fields.keys().any(is_choice);
    for (field, value) in fields {
        // These say something about the disc alone.
        if matches!(field, Field::Title | Field::Hidden) {
            continue;
        }
        match game.fields.get(&field) {
            None if !(has_choice && is_choice(&field)) => {
                game.fields.insert(field, value);
                game.raw.extend(raw.remove_entry(&field));
            }
            Some(own) if *own == value => {}
            _ => left.push(field.as_str().replace('_', " ")),
        }
    }
    for (name, value) in extra {
        // Checksums and the scraper's marks are about the disc's file. The vault has its own.
        if matches!(name.as_str(), "crc32" | "md5") || name.starts_with('@') {
            continue;
        }
        match game.extra.iter().find(|(own, _)| *own == name) {
            None => game.extra.push((name, value)),
            Some((_, own)) if *own != value => left.push(name),
            Some(_) => {}
        }
    }
    left
}

/// The files a playlist or cue sheet names, and those that these name.
fn discs(path: &Path, files: &mut Files, depth: u8) -> Vec<PathBuf> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else { return Vec::new() };
    let Some(kind) = descriptors::kind_of(name).filter(|_| depth > 0) else { return Vec::new() };
    let Some(folder) = path.parent() else { return Vec::new() };
    let bytes = read_file(path).unwrap_or_default();
    let mut found = Vec::new();
    for reference in descriptors::parse(kind, name, &bytes).unwrap_or_default() {
        if let Some(disc) = files.find(folder, &reference.path()) {
            found.extend(discs(&disc, files, depth - 1));
            found.push(disc);
        }
    }
    found
}

/// Names saved games and save states that lie among the games. Links aren't followed.
fn saves(folder: &Path, depth: u8, library: &mut SourceLibrary) {
    const SAVES: [&str; 10] =
        ["srm", "sav", "dsv", "mcr", "mcd", "eep", "sra", "fla", "rtc", "nvr"];
    for name in files::sorted(folder) {
        let path = folder.join(&name);
        let Ok(kind) = path.symlink_metadata().map(|m| m.file_type()) else { continue };
        if kind.is_dir() && depth > 0 && !matches!(name.as_str(), "images" | "videos" | "manuals") {
            saves(&path, depth - 1, library);
        }
        let lower = name.to_lowercase();
        let extension = lower.rsplit_once('.').map_or("", |(_, extension)| extension);
        // RetroArch's states end in `.state`, `.state1` or `.state.auto`.
        if kind.is_file() && (SAVES.contains(&extension) || lower.contains(".state")) {
            let text = "A saved game. It isn't imported as a game.";
            library.notes.push(note("save-beside-game", &path, text));
        }
    }
}
