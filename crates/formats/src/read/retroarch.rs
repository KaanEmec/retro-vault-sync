//! RetroArch and Lakka: one playlist per system, favourites and history in playlists of their
//! own, play time in small log files, and thumbnails found by name (retroarch.md).
//!
//! Playlists hold absolute paths, often of another device. One answer says where a folder of
//! that device is now, and it moves every path below it.

use super::{ReadError, files_in, folders_in, key, note, read_file};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, Note, SettingsFile, SourceCollection, SourceEntry, SourceLibrary,
    SourceMedia, SourceSystem,
};
use crate::playlist::{self, is_windows, thumbnail_name};
use crate::systems;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod retroarch_read;

/// Folders that hold `playlists` and `retroarch.cfg`, below the root of each kind of install:
/// Windows and Lakka, Linux, Flatpak, macOS and Android.
const BASES: [&str; 5] = [
    "",
    ".config/retroarch",
    ".var/app/org.libretro.RetroArch/config/retroarch",
    "Documents/RetroArch",
    "RetroArch",
];

/// macOS keeps the thumbnails and the settings apart from the playlists.
const MAC_SUPPORT: &str = "Library/Application Support/RetroArch";

const THUMBNAILS: [(&str, MediaType); 4] = [
    ("Named_Boxarts", MediaType::Cover),
    ("Named_Snaps", MediaType::Screenshot),
    ("Named_Titles", MediaType::TitleScreen),
    ("Named_Logos", MediaType::Logo),
];

/// In RetroArch's order. It shows the others only with `playlist_allow_non_png`, but they are
/// the person's pictures either way.
const PICTURE_TYPES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tga"];

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let folders = Folders::of(&found.root, &mut library.notes);
    let mut items = Vec::new();
    for (name, path) in files_in(&folders.playlists) {
        if name.to_lowercase().ends_with(".lpl") && !name.starts_with("content_") {
            let list = Kind::Playlist(name[..name.len() - 4].to_string());
            items.extend(items_of(&path, list, &mut library));
        }
    }
    for (path, kind) in [(&folders.favourites, Kind::Favourite), (&folders.history, Kind::History)]
    {
        if let Some(path) = path {
            items.extend(items_of(path, kind, &mut library));
        }
    }

    let places = Places::new(found);
    let placed: Vec<Place> = items.iter().map(|item| places.place(&item.file)).collect();
    if let Some(question) = places.question(&items, &placed) {
        return Err(question);
    }
    let games = merge(&items, placed, &mut library.notes);
    let mut pictures = Pictures::new(folders.thumbnails);
    let logs = Logs::new(&folders.logs);
    let by_stem = count_stems(&games, &items);
    let (systems, system_of) = systems_of(&games, &items);
    let mut keys: HashMap<usize, String> = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        let system = &systems[system_of[index]];
        let Some(key) = key(system, &game.path) else { continue };
        let lead = &items[game.items[0]];
        let mut entry = SourceEntry {
            key: key.clone(),
            folder: system.folder.clone(),
            path: game.path.clone(),
            ..SourceEntry::default()
        };
        if !lead.label.is_empty() {
            entry.fields.insert(Field::Title, lead.label.clone());
        }
        if game.items.iter().any(|&i| items[i].kind == Kind::Favourite) {
            entry.fields.insert(Field::Favorite, "true".into());
        }
        let cores: Vec<&str> = game.items.iter().map(|&i| items[i].core_name.as_str()).collect();
        let stem = lead.stem();
        let shared = by_stem.get(&stem).is_some_and(|count| *count > 1);
        entry.fields.extend(logs.play(&stem, &cores, shared));
        for name in ["crc32", "core_name", "core_path"] {
            let value = game.items.iter().find_map(|&i| items[i].raw(name));
            entry.extra.extend(value.map(|value| (name.to_string(), value)));
        }
        let folder = thumbnail_folder(game, &items);
        entry.media = pictures.of(&folder, lead);
        keys.insert(index, key);
        if game.is_here {
            library.entries.push(entry);
        } else {
            let text = "The playlist names a game that isn't there.";
            library.notes.push(note("entry-without-file", &game.path, text));
            library.unfiled.push(entry);
        }
    }
    library.systems = systems;
    library.collections = collections(&items, &games, &keys);
    library.settings.extend(folders.settings.map(|path| SettingsFile {
        path,
        emulator: "retroarch".into(),
        kind: "settings".into(),
        system: None,
        entry_key: None,
    }));
    library.system_paths.extend(folders.system);
    Ok(library)
}

/// Where this install keeps each part. The settings can move every folder.
struct Folders {
    playlists: PathBuf,
    thumbnails: PathBuf,
    favourites: Option<PathBuf>,
    history: Option<PathBuf>,
    logs: PathBuf,
    /// The folder with `config`, for overrides, core options and remaps.
    settings: Option<PathBuf>,
    /// BIOS files.
    system: Option<PathBuf>,
}

impl Folders {
    fn of(root: &Path, notes: &mut Vec<Note>) -> Folders {
        let base = BASES
            .iter()
            .map(|below| root.join(below))
            .find(|base| base.join("playlists").is_dir() || base.join("retroarch.cfg").is_file())
            .unwrap_or_else(|| root.to_path_buf());
        let settings = Settings::read(&base, root, notes);
        let support = root.join(MAC_SUPPORT);
        let playlists = settings.folder("playlist_directory").unwrap_or(base.join("playlists"));
        let thumbnails = settings.folder("thumbnails_directory").unwrap_or_else(|| {
            let usual = [base.join("thumbnails"), support.join("thumbnails")];
            usual.iter().find(|folder| folder.is_dir()).unwrap_or(&usual[0]).clone()
        });
        // History and favourites moved into `builtin`. Older installs and Lakka keep them
        // beside the settings.
        let builtin = |name: &str| {
            let places =
                [&playlists.join("builtin"), &playlists, &base, &root.join(".config/retroarch")];
            places.into_iter().map(|folder| folder.join(name)).find(|path| path.is_file())
        };
        let config = [&root.join(".config/retroarch"), &support, &base, &root.to_path_buf()]
            .into_iter()
            .find(|folder| folder.join("config").is_dir())
            .cloned();
        Folders {
            favourites: settings
                .folder("content_favorites_path")
                .or_else(|| builtin("content_favorites.lpl")),
            history: settings
                .folder("content_history_path")
                .or_else(|| builtin("content_history.lpl")),
            logs: settings.folder("runtime_log_directory").unwrap_or(playlists.join("logs")),
            system: settings
                .folder("system_directory")
                .or(Some(base.join("system")))
                .filter(|f| f.is_dir()),
            playlists,
            thumbnails,
            settings: config,
        }
    }
}

/// The folders that `retroarch.cfg` names. The file also holds logins, so nothing else ever
/// leaves this type.
struct Settings {
    values: HashMap<String, PathBuf>,
}

impl Settings {
    const KEYS: [&str; 6] = [
        "playlist_directory",
        "thumbnails_directory",
        "content_favorites_path",
        "content_history_path",
        "runtime_log_directory",
        "system_directory",
    ];

    fn read(base: &Path, root: &Path, notes: &mut Vec<Note>) -> Settings {
        let path = base.join("retroarch.cfg");
        let text = read_file(&path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let mut values = HashMap::new();
        for line in text.unwrap_or_default().lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            let (name, value) = (name.trim(), value.trim().trim_matches('"'));
            if !Self::KEYS.contains(&name) || value.is_empty() || value == "default" {
                continue;
            }
            // `:\` is the folder of retroarch.exe, and `~` the home folder.
            let local = match (value.strip_prefix(':'), value.strip_prefix('~')) {
                (Some(rest), _) => base.join(rest.trim_start_matches(['/', '\\'])),
                (_, Some(rest)) => root.join(rest.trim_start_matches(['/', '\\'])),
                _ => PathBuf::from(value),
            };
            if local.exists() {
                values.insert(name.to_string(), local);
            } else {
                let text = format!(
                    "RetroArch's settings name {value} for {name}. It isn't on this computer, so \
                     the usual place was read."
                );
                notes.push(note("folder-elsewhere", &path, text));
            }
        }
        Settings { values }
    }

    fn folder(&self, name: &str) -> Option<PathBuf> {
        self.values.get(name).cloned()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// With the name of the playlist, such as `Sony - PlayStation`.
    Playlist(String),
    Favourite,
    History,
}

/// One line of a playlist.
#[derive(Debug)]
struct Item {
    kind: Kind,
    /// The path as written, without the part inside an archive.
    file: String,
    /// The file inside the archive, after `#`.
    member: Option<String>,
    label: String,
    core_name: String,
    core_path: String,
    crc32: String,
    db_name: String,
    /// The playlist's `base_content_directory`.
    base: Option<String>,
}

impl Item {
    /// The name RetroArch uses for logs and thumbnails: of the file in the archive, if any.
    fn stem(&self) -> String {
        let name = self.member.as_deref().unwrap_or(&self.file);
        let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
        name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_string()
    }

    /// A value worth keeping. `DETECT` and `00000000` say that RetroArch doesn't know.
    fn raw(&self, name: &str) -> Option<String> {
        let value = match name {
            "crc32" => self.crc32.split('|').next().unwrap_or_default(),
            "core_name" => &self.core_name,
            _ => &self.core_path,
        };
        let unknown = value.is_empty()
            || value == "DETECT"
            || name == "crc32" && (value.len() != 8 || value.bytes().all(|b| b == b'0'));
        (!unknown).then(|| value.to_string())
    }
}

/// The entries of one playlist. A broken one becomes a note.
fn items_of(path: &Path, kind: Kind, library: &mut SourceLibrary) -> Vec<Item> {
    let list = read_file(path).and_then(|bytes| {
        let bytes = playlist::unpack(&bytes).map_err(|e| e.to_string())?;
        playlist::read(&bytes).map_err(|e| e.to_string())
    });
    let list = match list {
        Ok(list) => list,
        Err(problem) => {
            library.notes.push(note("broken-list", path, problem));
            return Vec::new();
        }
    };
    library.lists.push(path.to_path_buf());
    let text =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let base = list.get("base_content_directory").and_then(Value::as_str);
    let base = base.filter(|base| !base.is_empty()).map(str::to_string);
    let entries = list.get("items").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut items = Vec::new();
    for entry in entries {
        let written = text(entry, "path");
        // A core started without a game has no path.
        if parts(&written).is_empty() {
            continue;
        }
        let (file, member) = split_archive(&written);
        items.push(Item {
            kind: kind.clone(),
            file: file.to_string(),
            member: member.map(str::to_string),
            label: text(entry, "label"),
            core_name: text(entry, "core_name"),
            core_path: text(entry, "core_path"),
            crc32: text(entry, "crc32"),
            db_name: text(entry, "db_name"),
            base: base.clone(),
        });
    }
    items
}

/// `C:\roms\pack.zip#Lamp Quest.sfc` is a file in an archive. A `#` elsewhere, such as in a
/// folder name, is part of the name.
fn split_archive(path: &str) -> (&str, Option<&str>) {
    for (at, _) in path.match_indices('#') {
        let before = path[..at].to_ascii_lowercase();
        if before.ends_with(".zip") || before.ends_with(".7z") {
            return (&path[..at], Some(&path[at + 1..]));
        }
    }
    (path, None)
}

#[derive(Debug, Clone, PartialEq)]
enum Place {
    Here(PathBuf),
    /// The folder is known, and the file isn't in it.
    Gone(PathBuf),
    /// On another device, and nobody said where its folder is now.
    Elsewhere,
}

/// Answers to [`ReadError::FolderMissing`], as path parts, the longest first.
struct Places<'a> {
    found: &'a Found,
    answers: Vec<(Vec<String>, PathBuf)>,
}

impl<'a> Places<'a> {
    fn new(found: &'a Found) -> Places<'a> {
        let mut answers = Vec::new();
        for (old, new) in &found.moved {
            let old: Vec<String> = parts(old).into_iter().map(str::to_string).collect();
            answers.push((old.clone(), new.clone()));
            // If `C:\Games\snes` is now `/Volumes/Games/snes`, then `C:\Games` is `/Volumes/Games`.
            let (mut old, mut new) = (old, new.clone());
            while let (Some(last), Some(name)) = (old.last(), new.file_name())
                && old.len() > 1
                && last.eq_ignore_ascii_case(&name.to_string_lossy())
            {
                old.pop();
                new.pop();
            }
            answers.push((old, new));
        }
        answers.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
        Places { found, answers }
    }

    fn place(&self, written: &str) -> Place {
        let path = Path::new(written);
        if path.is_absolute() && path.exists() {
            return Place::Here(path.to_path_buf());
        }
        let parts = parts(written);
        for (old, new) in &self.answers {
            let is_below = parts.len() > old.len()
                && old.iter().zip(&parts).all(|(a, b)| a.eq_ignore_ascii_case(b));
            if is_below {
                let rest = &parts[old.len()..];
                let here = new.join(rest.iter().collect::<PathBuf>());
                // Windows ignores case, and so does a playlist written there.
                let found = here
                    .exists()
                    .then_some(here.clone())
                    .or_else(|| is_windows(written).then(|| any_case(new, rest)).flatten());
                return found.map_or(Place::Gone(here), Place::Here);
            }
        }
        match path.is_absolute() && path.parent().is_some_and(Path::is_dir) {
            true => Place::Gone(path.to_path_buf()),
            false => Place::Elsewhere,
        }
    }

    /// Where the folder of the first game from another device is now. Its playlist's base, or
    /// else the folder that all games of that device share, so that one answer is enough.
    /// History alone asks nothing: see `merge`.
    fn question(&self, items: &[Item], placed: &[Place]) -> Option<ReadError> {
        let away: Vec<&Item> = items
            .iter()
            .zip(placed)
            .filter(|(item, p)| **p == Place::Elsewhere && item.kind != Kind::History)
            // A bare file name has no folder to ask about.
            .filter(|(item, _)| parts(&item.file).len() > 1)
            .map(|(i, _)| i)
            .collect();
        let first = away.first()?;
        let written = parts(&first.file);
        let base = first.base.as_deref().filter(|base| {
            let base = parts(base);
            base.len() < written.len()
                && base.iter().zip(&written).all(|(a, b)| a.eq_ignore_ascii_case(b))
        });
        let configured = match base {
            Some(base) => base.trim_end_matches(['/', '\\']).to_string(),
            None => {
                let mut shared = written.len() - 1;
                for item in away.iter().filter(|item| parts(&item.file).first() == written.first())
                {
                    let other = parts(&item.file);
                    let same = written.iter().zip(&other[..other.len() - 1]);
                    shared =
                        shared.min(same.take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count());
                }
                prefix(&first.file, shared.max(1))
            }
        };
        let suggestion = self.suggestion(&written, parts(&configured).len());
        Some(ReadError::FolderMissing { holds: "games", configured, suggestion })
    }

    /// The longest end of a game's path that is a file near the library tells where the
    /// first `configured` parts of it are.
    fn suggestion(&self, written: &[&str], configured: usize) -> Option<PathBuf> {
        let bases: Vec<&Path> = self.found.root.ancestors().collect();
        for start in 0..written.len().saturating_sub(1) {
            let end: PathBuf = written[start..].iter().collect();
            let Some(base) = bases.iter().find(|base| base.join(&end).is_file()) else { continue };
            let folder = match start <= configured {
                true => base.join(written[start..configured].iter().collect::<PathBuf>()),
                false => base.ancestors().nth(start - configured)?.to_path_buf(),
            };
            return Some(folder).filter(|folder| folder.is_dir());
        }
        None
    }
}

/// The file below `folder` whose names differ from these at most in case.
fn any_case(folder: &Path, parts: &[&str]) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    for part in parts {
        let exact = path.join(part);
        path = match exact.exists() {
            true => exact,
            false => {
                let children = std::fs::read_dir(&path).ok()?.flatten();
                let same = children.map(|child| child.path()).find(|child| {
                    child
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(part))
                });
                same?
            }
        };
    }
    Some(path)
}

fn parts(path: &str) -> Vec<&str> {
    path.split(['/', '\\']).filter(|part| !part.is_empty()).collect()
}

/// The first `count` parts of a path as written, such as `C:\Games`.
fn prefix(path: &str, count: usize) -> String {
    let mut seen = 0;
    let mut in_part = false;
    for (at, char) in path.char_indices() {
        if char == '/' || char == '\\' {
            if in_part && seen == count {
                return path[..at].to_string();
            }
            in_part = false;
        } else if !in_part {
            in_part = true;
            seen += 1;
        }
    }
    path.to_string()
}

/// One game, however many playlists name it.
struct Game {
    path: PathBuf,
    is_here: bool,
    /// Positions in the items, playlists first.
    items: Vec<usize>,
}

fn merge(items: &[Item], placed: Vec<Place>, notes: &mut Vec<Note>) -> Vec<Game> {
    let mut games: Vec<Game> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    for (index, place) in placed.into_iter().enumerate() {
        let (path, is_here) = match place {
            Place::Here(path) => (path, true),
            Place::Gone(path) if path.parent().is_some_and(Path::is_dir) => (path, false),
            _ => {
                let text = "The playlist names a game in a folder that isn't there.";
                notes.push(note("entry-without-file", Path::new(&items[index].file), text));
                continue;
            }
        };
        let text = path.to_string_lossy();
        let same =
            if is_windows(&items[index].file) { text.to_lowercase() } else { text.into_owned() };
        match known.get(&same) {
            Some(&at) => games[at].items.push(index),
            None => {
                known.insert(same, games.len());
                games.push(Game { path, is_here, items: vec![index] });
            }
        }
    }
    // History also names games started once from anywhere, such as a download folder. Only
    // those in a folder of the playlists come in, so that no such folder is read whole.
    let listed: Vec<PathBuf> = games
        .iter()
        .filter(|game| game.items.iter().any(|&i| items[i].kind != Kind::History))
        .filter_map(|game| Some(game.path.parent()?.to_path_buf()))
        .collect();
    games.retain(|game| {
        let is_listed = game.items.iter().any(|&i| items[i].kind != Kind::History)
            || listed.iter().any(|folder| game.path.starts_with(folder));
        if !is_listed {
            let text = "RetroArch's history names a game outside the folders of its playlists. \
                        Import its folder by itself to bring it in.";
            notes.push(note("history-elsewhere", &game.path, text));
        }
        is_listed
    });
    for game in &games {
        let mut members: Vec<&str> =
            game.items.iter().filter_map(|&i| items[i].member.as_deref()).collect();
        members.sort_unstable();
        members.dedup();
        if members.len() > 1 {
            let text = format!(
                "The playlists name {} games inside this archive. It comes in as one game.",
                members.len()
            );
            notes.push(note("archive-with-several-games", &game.path, text));
        }
    }
    games
}

/// How many games have a file of this name, which is all that a log file is named after.
fn count_stems(games: &[Game], items: &[Item]) -> HashMap<String, usize> {
    let mut count = HashMap::new();
    for game in games {
        *count.entry(items[game.items[0]].stem()).or_default() += 1;
    }
    count
}

/// The thumbnail folder: the database of the game, else the name of its playlist, else the
/// folder of the file (`gfx_thumbnail_path.c`). `A|B` is `A`, and every MAME is `MAME`.
fn thumbnail_folder(game: &Game, items: &[Item]) -> String {
    let named = game.items.iter().map(|&i| &items[i]).find(|item| !item.db_name.is_empty());
    if let Some(item) = named {
        let name = item.db_name.split('|').next().unwrap_or_default();
        let name = name.strip_suffix(".lpl").unwrap_or(name);
        return if name.starts_with("MAME") { "MAME".into() } else { name.to_string() };
    }
    let list = game.items.iter().find_map(|&i| match &items[i].kind {
        Kind::Playlist(name) => Some(name.clone()),
        _ => None,
    });
    let folder = || game.path.parent()?.file_name().map(|name| name.to_string_lossy().into_owned());
    list.or_else(folder).unwrap_or_default()
}

/// The folder of each game as a system, and which system each game is in. A folder inside
/// another of the same console is part of it. A folder with games of several consoles has none,
/// so that the person is asked.
fn systems_of(games: &[Game], items: &[Item]) -> (Vec<SourceSystem>, Vec<usize>) {
    let mut folders: Vec<(PathBuf, Option<String>)> = Vec::new();
    let mut known: HashMap<&std::ffi::OsStr, usize> = HashMap::new();
    let mut consoles: HashMap<String, Option<String>> = HashMap::new();
    let mut folder_of = Vec::with_capacity(games.len());
    for game in games {
        let folder = game.path.parent().unwrap_or(Path::new(""));
        let console = consoles
            .entry(thumbnail_folder(game, items))
            .or_insert_with_key(|name| systems::find(name).map(|system| system.id.to_string()))
            .clone();
        let at = *known.entry(folder.as_os_str()).or_insert_with(|| {
            folders.push((folder.to_path_buf(), console.clone()));
            folders.len() - 1
        });
        if folders[at].1 != console {
            folders[at].1 = None;
        }
        folder_of.push(at);
    }
    let mut order: Vec<usize> = (0..folders.len()).collect();
    order.sort_by(|a, b| folders[*a].0.cmp(&folders[*b].0));
    let mut kept: Vec<SourceSystem> = Vec::new();
    let mut system_of = vec![0; folders.len()];
    for at in order {
        let (folder, console) = &folders[at];
        let outer = kept.iter().position(|system| {
            console.is_some() && system.system == *console && folder.starts_with(&system.path)
        });
        system_of[at] = outer.unwrap_or_else(|| {
            let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            kept.push(SourceSystem { folder: name, path: folder.clone(), system: console.clone() });
            kept.len() - 1
        });
    }
    (kept, folder_of.into_iter().map(|at| system_of[at]).collect())
}

/// Thumbnails by RetroArch 1.22.2's rule: the file name, then the label, then the label
/// before ` (`, each with `&*/:`"<>?\|` as `_` (`gfx_thumbnail_update_path`). Each folder is
/// listed once.
/// File names of pictures by their name without type, PNG first.
type Named = HashMap<String, String>;

struct Pictures {
    folder: PathBuf,
    /// By system: each kind's folder and its pictures.
    listed: HashMap<String, Vec<(MediaType, PathBuf, Named)>>,
}

impl Pictures {
    fn new(folder: PathBuf) -> Pictures {
        Pictures { folder, listed: HashMap::new() }
    }

    fn of(&mut self, system: &str, item: &Item) -> Vec<SourceMedia> {
        let stem = item.stem();
        let label = if item.label.is_empty() { stem.as_str() } else { item.label.as_str() };
        let short = label.find(" (").filter(|at| *at > 0).map(|at| &label[..at]);
        let names: Vec<String> = [Some(stem.as_str()), Some(label), short]
            .into_iter()
            .flatten()
            .map(thumbnail_name)
            .collect();
        let base = &self.folder;
        let kinds = self.listed.entry(system.to_string()).or_insert_with(|| {
            let list = |(folder, kind): (&str, MediaType)| {
                let folder = base.join(system).join(folder);
                let mut pictures = HashMap::new();
                for (name, _) in files_in(&folder) {
                    let Some((stem, kind)) = name.rsplit_once('.') else { continue };
                    let Some(rank) = PICTURE_TYPES.iter().position(|known| *known == kind) else {
                        continue;
                    };
                    let better = |old: &String| {
                        let old = old.rsplit_once('.').map_or("", |(_, kind)| kind);
                        PICTURE_TYPES.iter().position(|known| *known == old) > Some(rank)
                    };
                    if pictures.get(stem).is_none_or(better) {
                        pictures.insert(stem.to_string(), name.clone());
                    }
                }
                (kind, folder, pictures)
            };
            THUMBNAILS.into_iter().map(list).collect()
        });
        let mut media = Vec::new();
        for (kind, folder, pictures) in kinds.iter() {
            let found = names.iter().find_map(|name| pictures.get(name));
            media.extend(found.map(|file| SourceMedia {
                kind: *kind,
                path: folder.join(file),
                guessed: false,
            }));
        }
        media
    }
}

/// Play time from `<logs>/<core>/<file name>.lrtl`, or `<logs>/<file name>.lrtl` when the logs
/// aren't kept per core (`runtime_file.c`).
struct Logs {
    /// By file name: the core's folder, if any, and the log.
    by_name: HashMap<String, Vec<(Option<String>, PathBuf)>>,
}

impl Logs {
    fn new(folder: &Path) -> Logs {
        let mut by_name: HashMap<String, Vec<(Option<String>, PathBuf)>> = HashMap::new();
        let mut add = |core: Option<&str>, folder: &Path| {
            for (name, path) in files_in(folder) {
                if let Some(stem) = name.strip_suffix(".lrtl") {
                    by_name
                        .entry(stem.to_string())
                        .or_default()
                        .push((core.map(str::to_string), path));
                }
            }
        };
        add(None, folder);
        for (core, path) in folders_in(folder) {
            add(Some(&core), &path);
        }
        Logs { by_name }
    }

    /// The time, count and last day of every log of the game. When another game has a file
    /// of the same name, only logs of its own cores count.
    fn play(&self, stem: &str, cores: &[&str], shared: bool) -> Vec<(Field, String)> {
        let logs = self.by_name.get(stem).map_or(&[][..], Vec::as_slice);
        let (mut seconds, mut count, mut last) = (0u64, 0u64, String::new());
        for (core, path) in logs {
            let is_own = core.as_ref().is_some_and(|core| {
                let core = core.to_lowercase();
                cores.iter().any(|name| name.to_lowercase().contains(&core))
            });
            if shared && !is_own {
                continue;
            }
            let Ok(bytes) = read_file(path) else { continue };
            let Ok(log) = serde_json::from_slice::<Value>(&bytes) else { continue };
            let text =
                |key: &str| log.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
            let time: Vec<u64> =
                text("runtime").split(':').filter_map(|n| n.parse().ok()).collect();
            if let [hours, minutes, secs] = time[..] {
                seconds += hours * 3600 + minutes * 60 + secs;
            }
            count += text("play_count").parse::<u64>().unwrap_or(0);
            let played = text("last_played").replacen(' ', "T", 1);
            if played.len() == 19 && !played.starts_with("0000") && played > last {
                last = played;
            }
        }
        let mut fields = Vec::new();
        if seconds > 0 {
            fields.push((Field::PlayTime, seconds.to_string()));
        }
        if count > 0 {
            fields.push((Field::PlayCount, count.to_string()));
        }
        if !last.is_empty() {
            fields.push((Field::LastPlayed, last));
        }
        fields
    }
}

/// Playlists that aren't named after a console are the person's own collections.
fn collections(
    items: &[Item],
    games: &[Game],
    keys: &HashMap<usize, String>,
) -> Vec<SourceCollection> {
    let mut game_of = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        game_of.extend(game.items.iter().map(|&item| (item, index)));
    }
    let mut lists: BTreeMap<&str, SourceCollection> = BTreeMap::new();
    let mut is_console: HashMap<&str, bool> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let Kind::Playlist(name) = &item.kind else { continue };
        if *is_console.entry(name).or_insert_with(|| systems::find(name).is_some()) {
            continue;
        }
        let list = lists.entry(name).or_insert_with(|| SourceCollection {
            name: name.clone(),
            ..SourceCollection::default()
        });
        match game_of.get(&index).and_then(|game| keys.get(game)) {
            Some(key) if !list.entries.contains(key) => list.entries.push(key.clone()),
            Some(_) => {}
            None => list.missing.push(item.file.clone()),
        }
    }
    lists.into_values().collect()
}
