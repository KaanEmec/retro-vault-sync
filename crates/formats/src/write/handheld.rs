//! Lists of the small handheld firmwares. Most of them exist only to change a title.

use super::{Output, place, shown};
use crate::arcade;
use crate::gamelist::{self, Dialect};
use crate::imgs::{append_mame_csv, parse_alias, render_alias};
use crate::minui::{self, Launcher, MapEntry};
use crate::model::{ExportGame, Field, MediaType, Note};
use crate::muos;
use crate::paths::{extension, file_stem, parent};
use crate::rules::Target;
use crate::systems;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The title to show, or `None` when the vault doesn't say. A cleared one is the file name.
fn title<'a>(target: &Target, game: &'a ExportGame) -> Option<&'a str> {
    let title = game.fields.get(&Field::Title)?;
    Some(if title.is_empty() { shown(target, &game.entry).stem } else { title })
}

pub(super) fn imgs_folder(out: &mut Output, games: &[&ExportGame]) {
    if !out.target.lists.is_empty() {
        xml_list(out, games);
    } else if let Some(sections) = out.target.options.get("section-groups") {
        alias_file(out, sections, games);
    } else if let Some(path) = out.target.options.get("title-file") {
        arcade_titles(out, path, games);
    }
}

/// `miyoogamelist.xml` or `gamelist.xml`.
fn xml_list(out: &mut Output, games: &[&ExportGame]) {
    let target = out.target;
    let only_for_titles = target.options.contains_key("list-when");
    let Some(path) = out.active_list(games[0]) else { return };
    let old = out.read(&path);
    // MainUI can't find a game in a subfolder through the list.
    let mut games: Vec<ExportGame> = games
        .iter()
        .filter(|game| target.roms.subfolders || !game.entry.contains('/'))
        .map(|game| (*game).clone())
        .collect();
    if games.is_empty() {
        return;
    }
    let differs =
        |game: &ExportGame| title(target, game).is_some_and(|t| t != file_stem(&game.entry));
    if only_for_titles && old.is_none() && !games.iter().any(differs) {
        return;
    }
    let listed = match gamelist::read(old.as_deref().unwrap_or(b"<gameList/>"), dialect(target)) {
        Ok(list) => list.entries,
        Err(_) => return out.leave_alone(path),
    };
    // Allium drops a whole list when one game has no name.
    let nameless = |entry: &&gamelist::Entry| !entry.fields.contains_key(&Field::Title);
    let mut missing: Vec<String> =
        listed.iter().filter(nameless).map(|entry| entry.file.clone()).collect();
    if only_for_titles {
        // The list replaces the scan of the folder, so it also has to name the other games.
        let listed: HashSet<&str> = listed.iter().map(|entry| entry.file.as_str()).collect();
        let on_card = games_on_card(out, &games, &path);
        missing.extend(on_card.into_iter().filter(|name| !listed.contains(name.as_str())));
    }
    let ours: HashSet<String> = games.iter().map(|game| game.entry.clone()).collect();
    for entry in missing.into_iter().filter(|entry| !ours.contains(entry)) {
        let fields = [(Field::Title, file_stem(&entry).to_string())].into();
        let model = &games[0];
        let (system, folder) = (model.system.clone(), model.folder.clone());
        let moved = model.moved.clone();
        let mut game = ExportGame { system, folder, entry, fields, moved, ..ExportGame::default() };
        game.media = picture_on_card(out, &game).into_iter().collect();
        games.push(game);
    }
    let games: Vec<&ExportGame> = games.iter().collect();
    match gamelist::render(target, &games[0].folder, &games, old.as_deref()) {
        Ok(list) => out.put(path, list),
        Err(_) => out.leave_alone(path),
    }
}

fn dialect(target: &Target) -> &'static Dialect {
    Dialect::of(&target.product)
}

/// Files in the console folder that the firmware shows.
fn games_on_card(out: &Output, games: &[ExportGame], list: &str) -> Vec<String> {
    let types = shown_types(out, &games[0]);
    let mut names = (out.destination.files)(parent(list));
    names.sort();
    names.retain(|name| {
        let kind = extension(name);
        let accepted = match types.is_empty() {
            true => !["xml", "db", "bak", "txt", "png"].contains(&kind.as_str()),
            false => types.contains(&kind),
        };
        accepted && !name.starts_with('.')
    });
    names
}

/// File types from the console's `config.json` on the card, which a person can change, or from
/// our table.
fn shown_types(out: &Output, game: &ExportGame) -> Vec<String> {
    let config = out.target.options.get("console-config");
    let config = config.and_then(|path| out.read(&place(out.target, path, game)));
    let config: Option<serde_json::Value> =
        config.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if let Some(types) = config.as_ref().and_then(|config| config.get("extlist")?.as_str()) {
        return types.split('|').map(str::to_ascii_lowercase).collect();
    }
    let set = systems::folders(&out.target.folders);
    let row = set.and_then(|set| set.for_system(&game.system));
    let types = row.map_or(&[][..], |row| &row.extensions);
    types.iter().map(|kind| kind.trim_start_matches('.').to_ascii_lowercase()).collect()
}

fn picture_on_card(out: &Output, game: &ExportGame) -> Option<(MediaType, String)> {
    let slot = out.target.media.first()?;
    let path = super::media_place(out.target, slot, game, slot.formats.first()?, false);
    let (folder, name) = path.rsplit_once('/')?;
    let there = (out.destination.files)(folder).iter().any(|file| file == name);
    there.then(|| (slot.from[0], path.clone()))
}

/// Koriki: `stem=Title` in the file that the section of the console names, if it names one.
fn alias_file(out: &mut Output, sections: &str, games: &[&ExportGame]) {
    let Some((folder, kind)) = sections.split_once("/*") else { return };
    let mut names = (out.destination.files)(folder);
    names.retain(|name| name.ends_with(kind));
    names.sort();
    let console = format!("/{}", place(out.target, &out.target.roms.path, games[0]));
    let path = names.iter().find_map(|name| {
        let bytes = out.read(&format!("{folder}/{name}"))?;
        alias_path(&String::from_utf8_lossy(&bytes), &console)
    });
    let Some(path) = path else { return };
    let old = out.read(&path).unwrap_or_default();
    let Ok(old) = String::from_utf8(old) else {
        return out.leave_alone(path);
    };
    let known: HashSet<String> = parse_alias(&old).into_iter().map(|(stem, _)| stem).collect();
    let titles: BTreeMap<String, String> = games
        .iter()
        .filter_map(|game| Some((file_stem(&game.entry), title(out.target, game)?)))
        .filter(|(stem, title)| stem != title || known.contains(*stem))
        .map(|(stem, title)| (stem.to_string(), title.to_string()))
        .collect();
    if !titles.is_empty() {
        out.put(path, render_alias(&old, &titles).into_bytes());
    }
}

/// The `aliasFile` of the section with this console folder, relative to the card.
fn alias_path(ini: &str, console: &str) -> Option<String> {
    ini.split("\n[").find_map(|section| {
        let value = |name: &str| {
            let mut lines = section.lines().filter_map(|line| line.split_once('='));
            lines.find(|(key, _)| key.trim() == name).map(|(_, value)| value.trim())
        };
        let mut folders = value("romDirs")?.split(',');
        let card =
            folders.find_map(|dir| dir.trim().trim_end_matches('/').strip_suffix(console))?;
        let file = value("aliasFile")?.strip_prefix(card)?.trim_start_matches('/');
        // The file on the card decides where we write, so it must not lead out of the card.
        (!file.is_empty() && file.split(['/', '\\']).all(|part| part != ".."))
            .then(|| file.to_string())
    })
}

pub(super) fn has_arcade_names(game: &ExportGame) -> bool {
    let lists = systems::get(&game.system).map_or(&[][..], |system| &system.libretro_db);
    lists.iter().any(|name| *name == "MAME" || name.starts_with("FBNeo"))
}

/// GarlicOS: titles of arcade sets. The person may have changed the lines that are there.
fn arcade_titles(out: &mut Output, path: &str, games: &[&ExportGame]) {
    let titles: BTreeMap<String, String> = games
        .iter()
        .filter(|game| has_arcade_names(game))
        .filter_map(|game| Some((file_stem(&game.entry), title(out.target, game)?)))
        .filter(|(stem, title)| stem != title)
        .map(|(stem, title)| (stem.to_string(), title.to_string()))
        .collect();
    // It belongs to the system card. A card with only games has none.
    if let (Some(old), false) = (out.read(path), titles.is_empty()) {
        out.put(path.to_string(), append_mame_csv(&old, &titles));
    }
}

/// `map.txt` in every folder with a title that the launcher wouldn't show by itself.
pub(super) fn minui(out: &mut Output, games: &[&ExportGame]) {
    let target = out.target;
    let launcher = Launcher::of(&target.product);
    let Some(list) = target.lists.first() else { return };
    let mut maps: BTreeMap<String, Vec<&ExportGame>> = BTreeMap::new();
    for game in games {
        // Cannoli names a game with discs after its folder, whatever `map.txt` says.
        if launcher == Launcher::Minui || !shown(target, &game.entry).is_folder {
            maps.entry(place(target, list, game)).or_default().push(game);
        }
    }
    for (path, games) in maps {
        let mut titles: HashMap<String, &ExportGame> = HashMap::new();
        let mut entries = Vec::new();
        let folder = place(target, &target.roms.path, games[0]);
        let label = |game: &ExportGame| {
            let title = game.fields.get(&Field::Title).filter(|title| !title.is_empty());
            let name = shown(target, &game.entry).name;
            title.cloned().unwrap_or_else(|| launcher.display_name(name))
        };
        let mut same: HashMap<String, usize> = HashMap::new();
        games.iter().for_each(|game| *same.entry(label(game)).or_default() += 1);
        let is_arcade = launcher == Launcher::Cannoli && arcade::has_sets(&games[0].system);
        let names = target.options.get("title-file").filter(|_| is_arcade);
        let names = names.and_then(|list| out.read(list)).unwrap_or_default();
        let names = titles_by_file(&names);
        for &game in &games {
            let (file, label) = (shown(target, &game.entry).name.to_string(), label(game));
            let title = game.fields.get(&Field::Title);
            let is_cleared = title.is_some_and(String::is_empty);
            let mut title = title.map(|_| label.clone());
            if title.is_some()
                && (is_cleared || same[&label] > 1)
                && launcher.tells_apart(&file)
                && label == launcher.display_name(&file)
            {
                // Without a line the list also shows what the file name has in brackets.
                title = Some(String::new());
            } else if let Some(other) = titles.insert(label, game) {
                let both = match launcher {
                    Launcher::Minui => "Both show their file names.",
                    Launcher::Cannoli => "Both look the same in the list.",
                };
                let text = format!("{} has the same title. {both}", other.entry);
                out.note("shared-title", &folder, game, text);
            }
            let hidden = game.fields.get(&Field::Hidden).is_some_and(|hidden| hidden == "true");
            let hidden = hidden && target.field(Field::Hidden).is_some();
            let name = names.get(&file);
            // The person wants what the launcher shows by itself.
            if is_cleared || title.as_ref().is_some_and(String::is_empty) {
                title = name.cloned().or(title);
            }
            let has_name = name.is_some();
            entries.push((game, MapEntry { file, title, hidden, has_name }));
        }
        let old = out.read(&path);
        let wanted: Vec<MapEntry> = entries.iter().map(|(_, entry)| entry.clone()).collect();
        let mut map = minui::render_map(launcher, old.as_deref().unwrap_or_default(), &wanted);
        if is_arcade {
            add_arcade_names(out, &folder, &names, old.is_some(), &wanted, &mut map.bytes);
        }
        for (game, _) in entries.iter().filter(|(_, entry)| map.shortened.contains(&entry.file)) {
            let text = "The title and the file name are too long for one line.".to_string();
            out.note("title-shortened", &folder, game, text);
        }
        if old.is_some() || !map.bytes.is_empty() {
            out.put(path, map.bytes);
        }
    }
}

/// Of two lines for one file, Cannoli takes the last one.
fn titles_by_file(map: &[u8]) -> BTreeMap<String, String> {
    let lines = minui::parse_map(Launcher::Cannoli, map).into_iter();
    lines.map(|line| (line.file, line.title)).filter(|(_, title)| !title.is_empty()).collect()
}

/// Cannoli takes the names of arcade sets from the `title-file` only while their folder has no
/// `map.txt`. So a map gets a line for every set in `names`, unless it would say nothing
/// else and none `is_there` yet.
fn add_arcade_names(
    out: &mut Output,
    folder: &str,
    names: &BTreeMap<String, String>,
    is_there: bool,
    wanted: &[MapEntry],
    map: &mut Vec<u8>,
) {
    let titles = titles_by_file(map);
    if !is_there && titles.iter().all(|(file, title)| names.get(file) == Some(title)) {
        map.clear();
        return;
    }
    let mut without: BTreeSet<String> = (out.destination.files)(folder).into_iter().collect();
    without.extend(wanted.iter().map(|entry| entry.file.clone()));
    without.retain(|file| !titles.contains_key(file));
    for (file, name) in without.iter().filter_map(|file| Some((file, names.get(file)?))) {
        map.extend_from_slice(format!("{file}\t{name}\n").as_bytes());
    }
    let is_untitled = |entry: &MapEntry| entry.title.as_ref().is_none_or(String::is_empty);
    let is_nameless = |entry: &MapEntry| is_untitled(entry) && without.contains(&entry.file);
    let list = out.target.options.get("title-file").filter(|list| out.read(list).is_none());
    const CODE: &str = "settings-file-missing";
    // Once is enough for all arcade folders.
    if let Some(list) = list
        && wanted.iter().any(is_nameless)
        && out.notes.iter().all(|note| note.code != CODE)
    {
        let text = format!(
            "Start {} once and export again. Until then, arcade games without a title show their \
             file names.",
            out.target.name
        );
        out.notes.push(Note { code: CODE.into(), path: Some(list.into()), text });
    }
}

/// Names by file stem and descriptions. Both are flat, however deep a game lies.
pub(super) fn muos(out: &mut Output, games: &[&ExportGame]) {
    let target = out.target;
    let path = |option: &str, game| {
        target.options.get(option).map(|path| place(target, path, game)).unwrap_or_default()
    };
    // Names count without their case.
    let mut titles: BTreeMap<String, (&str, &str)> = BTreeMap::new();
    for game in games {
        let stem = shown(target, &game.entry).stem;
        if let Some(description) = game.fields.get(&Field::Description) {
            let path = path("descriptions", game);
            // The first of two games with the same file name keeps the file.
            if !out.files.contains_key(&path) {
                let old = out.read(&path);
                let text = match description.is_empty() {
                    true => old.map(|_| Vec::new()),
                    false => muos::render_text(old.as_deref(), description).or(old),
                };
                if let Some(text) = text {
                    out.put(path, text);
                }
            }
        }
        let Some(title) = title(target, game) else { continue };
        let (_, first) = *titles.entry(stem.to_lowercase()).or_insert((stem, title));
        if first != title {
            let text = format!("Another game has the same file name, so both are called {first}.");
            let folder = place(target, &target.roms.path, game);
            out.note("shared-title", &folder, game, text);
        }
    }
    let titles = titles.into_values().map(|(stem, title)| (stem.into(), title.into())).collect();
    let (names, global) = (path("names", games[0]), path("global-names", games[0]));
    let old = out.read(&names);
    match muos::render_names(old.as_deref(), out.read(&global).as_deref(), &titles) {
        Ok(new) => {
            if let Some(bytes) = new.or(old) {
                out.put(names, bytes);
            }
        }
        Err(error) => out.leave_alone(if error.file == "global" { global } else { names }),
    }
}
