//! Cards of the Miyoo, TrimUI and Anbernic firmwares: one folder of games per console,
//! pictures in an `Imgs` folder, and a few small files with titles and favourites.
//!
//! TrimUI and Onion also keep titles in SQLite caches. This crate reads no databases:
//! [`title_caches`] names the files and [`add_cache_titles`] takes their rows.

use super::card::{self, Art, Games};
use super::{ReadError, files_in, folders_in, from_list, game_list, launchbox, note, read_file};
use crate::detect::Found;
use crate::gamelist::Dialect;
use crate::imgs::{parse_alias, parse_favourites, parse_mame_csv};
use crate::model::{Field, MediaType, Note, SourceEntry, SourceLibrary, SourceSystem};
use crate::rules::{self, Target, Writer};
use crate::systems;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Folders below `Roms` that hold programs or videos.
const NOT_CONSOLES: [&str; 3] = ["APPS", "FFMPEG", "Imgs"];

/// Consoles whose games are arcade sets with short names.
const ARCADE: [&str; 8] = ["arcade", "fbneo", "mame", "neogeo", "cps1", "cps2", "cps3", "pgm"];

/// One console folder of the card.
struct Console {
    source: SourceSystem,
    /// Folders with its pictures, the preferred first.
    art: Vec<PathBuf>,
    games: Vec<PathBuf>,
}

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let root = &found.root;
    if let Err(problem) = std::fs::read_dir(root) {
        return Err(ReadError::Unreadable { path: root.clone(), problem: problem.to_string() });
    }
    let rules = rules::get(&found.product);
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let consoles = consoles(root, &found.product, rules, &mut library.notes);

    let mut games = Games::default();
    for console in &consoles {
        read_lists(root, &found.product, console, &mut games, &mut library.notes);
        add_pictures(console, &mut games);
    }
    add_favourites(root, &consoles, &mut games, &mut library.notes);
    let option = |key| rules.and_then(|rules| rules.options.get(key));
    if let Some(file) = option("title-file") {
        add_arcade_titles(root, file, &consoles, &mut games);
    }
    if let Some(pattern) = option("section-groups") {
        add_alias_titles(root, pattern, &consoles, &mut games);
    }

    let bios = rules.and_then(|rules| rules.bios.as_deref());
    library.system_paths.extend(bios.and_then(|bios| card::below(root, bios)));
    library.systems = consoles.into_iter().map(|console| console.source).collect();
    library.entries = games.into_entries();
    Ok(library)
}

/// Console folders that the firmware's own settings name, then every other folder of games.
fn consoles(
    root: &Path,
    product: &str,
    rules: Option<&Target>,
    notes: &mut Vec<Note>,
) -> Vec<Console> {
    let set = systems::folders(rules.map_or("vault", |rules| &rules.folders));
    let roms = card::child(root, "Roms");
    let pattern = rules.and_then(|rules| rules.options.get("console-config"));
    let mut folders = pattern.map_or_else(Vec::new, |pattern| configured(root, pattern, notes));
    folders.retain(|console| console.games.is_dir());
    let mut folders: Vec<(String, PathBuf, Vec<PathBuf>)> =
        folders.into_iter().map(|console| (console.label, console.games, console.art)).collect();

    let mut add = |name: String, path: PathBuf| {
        // A configured folder can lie inside, such as `DAPHNE/roms`.
        if !folders.iter().any(|(_, known, _)| known.starts_with(&path)) {
            folders.push((name, path, Vec::new()));
        }
    };
    if let Some(roms) = &roms {
        for (name, path) in folders_in(roms) {
            if !name.starts_with('_') && !NOT_CONSOLES.iter().any(|n| n.eq_ignore_ascii_case(&name))
            {
                add(name, path);
            }
        }
    }
    // A second GarlicOS card may hold the console folders in its root.
    if product == "garlicos" || roms.is_none() {
        for (name, path) in folders_in(root) {
            if set.is_some_and(|set| !set.for_folder(&name).is_empty()) {
                add(name, path);
            }
        }
    }

    folders.sort();
    let mut consoles: Vec<Console> = Vec::new();
    for (name, path, mut art) in folders {
        if let Some(known) = consoles.iter_mut().find(|c| c.source.path == path) {
            known.art.append(&mut art);
            continue;
        }
        art.extend(card::child(&path, "Imgs"));
        art.extend(card::below(root, &format!("Imgs/{name}")));
        let system = card::console(set, &name, &path, notes);
        let games = games_in(&path, system.as_deref());
        if !games.is_empty() {
            consoles.push(Console {
                source: SourceSystem { folder: name, path, system },
                art,
                games,
            });
        }
    }
    consoles
}

/// What `Emu/<X>/config.json` says.
struct Configured {
    /// `<X>`
    name: String,
    /// The folder with the games, below `Roms` where it is there.
    label: String,
    games: PathBuf,
    art: Vec<PathBuf>,
}

/// Onion and TrimUI: each console's settings can move the games and the pictures.
fn configured(root: &Path, pattern: &str, notes: &mut Vec<Note>) -> Vec<Configured> {
    let Some((parent, file)) = pattern.split_once("/{folder}/") else { return Vec::new() };
    let Some(parent) = card::child(root, parent) else { return Vec::new() };
    let roms = card::child(root, "Roms").unwrap_or_else(|| root.join("Roms"));
    let mut found = Vec::new();
    for (name, folder) in folders_in(&parent) {
        let path = folder.join(file);
        if name.starts_with('_') || !path.is_file() {
            continue;
        }
        let config = read_file(&path).and_then(|bytes| lenient_json(&bytes));
        let config = match config {
            Ok(config) => config,
            Err(problem) => {
                notes.push(note("broken-config", &path, problem));
                continue;
            }
        };
        let at = |key: &str| named(root, &folder, &config, key);
        let Some(games) = at("rompath").filter(|games| games != root) else { continue };
        // PICO-8 carts are their own pictures, so those aren't covers.
        let art = at("imgpath").filter(|art| *art != games).into_iter().collect();
        let label = match games.strip_prefix(&roms) {
            Ok(inside) if inside.components().next().is_some() => card::relative(&roms, &games),
            _ => card::relative(root, &games),
        };
        found.push(Configured { name, label, games, art });
    }
    found
}

/// The path that a console's settings give, spelled as it is on the card. They may write its
/// case differently.
fn named(root: &Path, base: &Path, settings: &Value, key: &str) -> Option<PathBuf> {
    let path = card::on_card(root, base, settings.get(key)?.as_str()?)?;
    Some(card::below(root, &card::relative(root, &path)).unwrap_or(path))
}

/// Where the card's own settings look for a console, relative to the card and with `/`.
#[derive(Debug, PartialEq)]
pub struct ConsoleFolders {
    pub games: String,
    pub pictures: Option<String>,
    /// The folder of a media slot by its name, or the place outside when it isn't in there.
    pub slots: Vec<(String, Result<String, String>)>,
    /// PICO-8 carts are their own pictures, so the device looks for no other.
    pub own_pictures: bool,
    /// The file with the titles.
    pub list: Option<String>,
}

/// `None` when the card has no settings for this folder, and an error when they lead nowhere.
pub fn console_folders(
    root: &Path,
    target: &Target,
    folder: &str,
) -> Option<Result<ConsoleFolders, String>> {
    if target.writer == Writer::Launchbox {
        return launchbox::console_folders(root, target, folder).map(Ok);
    }
    let pattern = target.options.get("console-config")?;
    let of = |name: &str| card::below(root, &pattern.replace("{folder}", name));
    // AnotherStockMix has `Emus/Nintendo_NES` for `Roms/FC`.
    let config = of(folder).or_else(|| {
        let mut others = configured(root, pattern, &mut Vec::new()).into_iter();
        of(&others.find(|other| other.label.eq_ignore_ascii_case(folder))?.name)
    })?;
    let base = config.parent()?;
    let settings = read_file(&config).and_then(|bytes| lenient_json(&bytes));
    Some(settings.and_then(|settings| {
        let at = |key: &str| Some(card::relative(root, &named(root, base, &settings, key)?));
        let games = at("rompath").filter(|games| !games.is_empty());
        let games = games.ok_or("no folder on the card for the games")?;
        let pictures = at("imgpath").filter(|path| !path.is_empty());
        let own_pictures = pictures.as_ref() == Some(&games);
        let pictures = pictures.filter(|_| !own_pictures);
        let (slots, list) = (Vec::new(), at("gamelist"));
        Ok(ConsoleFolders { games, pictures, slots, own_pictures, list })
    }))
}

/// Whether the device shows no games in this folder, because the card has settings for other
/// consoles and none for this one.
pub fn lacks_console(root: &Path, target: &Target, folder: &str) -> bool {
    let Some(pattern) = target.options.get("console-config") else { return false };
    target.options.contains_key("console-config-needed")
        && console_folders(root, target, folder).is_none()
        && !configured(root, pattern, &mut Vec::new()).is_empty()
}

/// JSON as TrimUI ships it: there may be a byte order mark and commas before a closing
/// bracket.
fn lenient_json(bytes: &[u8]) -> Result<Value, String> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut clean = String::with_capacity(text.len());
    let (mut quoted, mut escaped) = (false, false);
    for character in text.chars() {
        if quoted {
            quoted = escaped || character != '"';
            escaped = !escaped && character == '\\';
        } else if character == '"' {
            quoted = true;
        } else if matches!(character, '}' | ']') {
            let kept = clean.trim_end().len();
            if clean[..kept].ends_with(',') {
                clean.remove(kept - 1);
            }
        }
        clean.push(character);
    }
    serde_json::from_str(&clean).map_err(|e| e.to_string())
}

/// The files of a console folder that can be games. Hidden disc folders belong to their
/// playlist.
fn games_in(folder: &Path, system: Option<&str>) -> Vec<PathBuf> {
    let art = |name: &str| name.to_ascii_lowercase().starts_with("imgs");
    let files = card::files_below(folder, art).into_iter();
    card::without_tracks(files.filter(|path| card::can_be_game(path, system)).collect())
}

/// `miyoogamelist.xml` and `gamelist.xml`, in every folder that has one.
fn read_lists(
    root: &Path,
    product: &str,
    console: &Console,
    games: &mut Games,
    notes: &mut Vec<Note>,
) {
    let names = match product {
        "allium" => ["gamelist.xml", "miyoogamelist.xml"],
        _ => ["miyoogamelist.xml", "gamelist.xml"],
    };
    let system = &console.source;
    let mut folders: Vec<&Path> = console.games.iter().filter_map(|game| game.parent()).collect();
    folders.push(&system.path);
    folders.sort();
    folders.dedup();
    let dialect = Dialect::of(product);
    for folder in folders {
        let Some(path) = names.iter().find_map(|name| card::child(folder, name)) else { continue };
        let Some(list) = game_list(&path, dialect, notes) else { continue };
        for mut listed in list.entries.into_iter().filter(|entry| !entry.folder) {
            if let Some(mut target) = card::on_card(root, folder, &listed.file) {
                // spruceOS matches ever shorter ends of the written path.
                if product == "spruceos" && !target.exists() {
                    target = by_tail(&system.path, &listed.file).unwrap_or(target);
                }
                listed.file = card::relative(&system.path, &target);
            }
            let entry = from_list(&listed, system, notes);
            if let Some(mut entry) = entry.filter(|entry| entry.path.exists()) {
                add_listed_media(root, folder, &listed.media, &mut entry);
                games.add(entry);
            }
        }
    }
}

fn by_tail(folder: &Path, written: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = written.split('/').filter(|p| !matches!(*p, "" | "." | "..")).collect();
    (1..parts.len()).map(|from| folder.join(parts[from..].join("/"))).find(|path| path.is_file())
}

/// The pictures a list names. `image` wins over `thumbnail`.
fn add_listed_media(
    root: &Path,
    base: &Path,
    listed: &[(String, String)],
    entry: &mut SourceEntry,
) {
    let file = |tags: &[&str]| {
        tags.iter()
            .flat_map(|tag| listed.iter().filter(move |(name, _)| name == tag))
            .filter_map(|(_, written)| card::on_card(root, base, written))
            .find(|path| path.is_file())
    };
    for (tags, kind) in [
        (&["image", "thumbnail"][..], MediaType::Cover),
        (&["video"][..], MediaType::Video),
        (&["marquee"][..], MediaType::Marquee),
    ] {
        if let Some(path) = file(tags) {
            card::picture(entry, kind, &path);
        }
    }
}

/// Pictures by file stem, for every game a list gave none.
fn add_pictures(console: &Console, games: &mut Games) {
    let mut art = Art::default();
    for folder in &console.art {
        art.pictures(folder);
    }
    for game in &console.games {
        let has_cover = games
            .get_mut(&console.source, game)
            .is_some_and(|entry| entry.media.iter().any(|m| m.kind == MediaType::Cover));
        if has_cover {
            continue;
        }
        let inside = card::relative(&console.source.path, &game.with_extension(""));
        let stem = card::stem(game);
        // `Orbit.p8.png` looks for `Orbit.p8`, and spruceOS also for `Orbit`.
        let bare = stem.strip_suffix(".p8").unwrap_or(&stem);
        let picture = [inside.as_str(), &stem, bare].into_iter().find_map(|key| art.get(key));
        if let Some(picture) = picture {
            card::picture(games.entry(&console.source, game), MediaType::Cover, picture);
        }
    }
}

/// Onion and TrimUI write one JSON object per line, spruceOS an array.
fn add_favourites(root: &Path, consoles: &[Console], games: &mut Games, notes: &mut Vec<Note>) {
    let text = |path: &str| {
        let path = card::below(root, path)?;
        read_file(&path).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    let mut paths = Vec::new();
    for file in ["Roms/favourite.json", "Roms/favourite2.json"] {
        let lines = text(file).map(|text| parse_favourites(&text)).unwrap_or_default();
        paths.extend(lines.into_iter().map(|favourite| favourite.rompath));
    }
    let spruce = text("Saves/pyui-favorites.json")
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok());
    let spruce = spruce.iter().flatten().filter_map(|item| item.get("rom_file_path")?.as_str());
    paths.extend(spruce.map(str::to_string));

    for written in paths {
        let Some(path) = card::on_card(root, root, &written) else { continue };
        match card::system_of(consoles.iter().map(|c| &c.source), &path) {
            Some(system) if path.is_file() => {
                games.entry(system, &path).fields.insert(Field::Favorite, "true".into());
            }
            _ => notes.push(note(
                "entry-without-file",
                &path,
                "A favourite names a game that isn't there.",
            )),
        }
    }
}

fn set_title(games: &mut Games, system: &SourceSystem, game: &Path, title: &str) {
    games.entry(system, game).fields.entry(Field::Title).or_insert_with(|| title.to_string());
}

/// GarlicOS `mame.csv`: titles of arcade sets by their short name.
fn add_arcade_titles(root: &Path, file: &str, consoles: &[Console], games: &mut Games) {
    let Some(bytes) = card::below(root, file).and_then(|path| read_file(&path).ok()) else {
        return;
    };
    let titles: HashMap<String, String> = parse_mame_csv(&bytes)
        .into_iter()
        .map(|(set, title)| (set.to_lowercase(), title))
        .collect();
    for console in consoles {
        if !console.source.system.as_deref().is_some_and(|id| ARCADE.contains(&id)) {
            continue;
        }
        for game in console.games.iter().filter(|game| card::kind(game) == "zip") {
            if let Some(title) = titles.get(&card::stem(game).to_lowercase()) {
                set_title(games, &console.source, game, title);
            }
        }
    }
}

/// Koriki: `stem=Title` files, named by a section group or lying beside the games.
fn add_alias_titles(root: &Path, pattern: &str, consoles: &[Console], games: &mut Games) {
    // Each alias file with the folders it is for.
    let mut files: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    let groups = pattern.rsplit_once('/').and_then(|(folder, _)| card::below(root, folder));
    for (name, path) in groups.map(|folder| files_in(&folder)).unwrap_or_default() {
        if name.ends_with(".ini")
            && let Ok(bytes) = read_file(&path)
        {
            files.extend(sections(root, &String::from_utf8_lossy(&bytes)));
        }
    }
    for console in consoles {
        if let Some(own) = card::child(&console.source.path, "alias.txt") {
            files.push((own, vec![console.source.path.clone()]));
        }
    }
    for (file, folders) in files {
        let Ok(bytes) = read_file(&file) else { continue };
        let titles: HashMap<String, String> = parse_alias(&String::from_utf8_lossy(&bytes))
            .into_iter()
            .map(|(stem, title)| (stem.to_lowercase(), title))
            .collect();
        for console in consoles.iter().filter(|c| folders.contains(&c.source.path)) {
            for game in &console.games {
                if let Some(title) = titles.get(&card::stem(game).to_lowercase()) {
                    set_title(games, &console.source, game, title);
                }
            }
        }
    }
}

/// The `aliasFile` and `romDirs` of every section of a SimpleMenu section group.
fn sections(root: &Path, ini: &str) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let mut found = Vec::new();
    let (mut alias, mut folders) = (None, Vec::new());
    for line in ini.lines().chain(["["]).map(str::trim) {
        if line.starts_with('[') {
            found.extend(alias.take().map(|file| (file, std::mem::take(&mut folders))));
            folders.clear();
        } else if let Some((key, value)) = line.split_once('=') {
            let at = |written: &str| card::on_card(root, root, written.trim());
            match key.trim() {
                "aliasFile" => alias = at(value),
                "romDirs" => {
                    folders = value
                        .split(',')
                        .filter_map(|v| at(v.trim().trim_end_matches('/')))
                        .collect();
                }
                _ => {}
            }
        }
    }
    found
}

/// One row of a `<SYS>_roms` table in a MainUI cache.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheRow {
    /// Column `disp`.
    pub title: String,
    /// Column `path`, absolute on the device.
    pub path: String,
    /// Column `type` is 1.
    pub folder: bool,
}

/// The cache databases of a card's console folders, such as `Roms/GBA/GBA_cache7.db`.
pub fn title_caches(library: &SourceLibrary) -> Vec<PathBuf> {
    let mut caches: Vec<PathBuf> = library
        .systems
        .iter()
        .flat_map(|system| files_in(&system.path))
        .filter(|(name, path)| name.contains("_cache") && card::kind(path) == "db")
        .map(|(_, path)| path)
        .collect();
    caches.dedup();
    caches
}

/// Adds the titles that a person changed in a cache. A row that only repeats the file name
/// says nothing, and a title from a list file stays.
pub fn add_cache_titles(library: &mut SourceLibrary, root: &Path, rows: &[CacheRow]) {
    let mut known: HashMap<PathBuf, usize> =
        library.entries.iter().enumerate().map(|(i, e)| (e.path.clone(), i)).collect();
    for row in rows.iter().filter(|row| !row.folder && !row.title.trim().is_empty()) {
        let Some(path) = card::on_card(root, root, &row.path) else { continue };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if row.title == card::stem(&path) || row.title == name {
            continue;
        }
        let Some(system) = card::system_of(&library.systems, &path) else { continue };
        if !path.is_file() {
            continue;
        }
        let at = *known.entry(path.clone()).or_insert_with(|| {
            let inside = card::relative(&system.path, &path);
            library.entries.push(SourceEntry {
                key: format!("{}/{inside}", system.folder),
                folder: system.folder.clone(),
                path: path.clone(),
                ..SourceEntry::default()
            });
            library.entries.len() - 1
        });
        library.entries[at].fields.entry(Field::Title).or_insert_with(|| row.title.clone());
    }
    library.entries.sort_by(|a, b| a.key.cmp(&b.key));
}

#[cfg(test)]
mod handheld_read;
