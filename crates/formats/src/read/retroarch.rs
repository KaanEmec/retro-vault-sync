//! RetroArch and Lakka: one playlist per system, favourites and history in playlists of their
//! own, play time in small log files, and thumbnails found by name (retroarch.md). Ludo has the
//! same parts, with simpler lists.
//!
//! Playlists hold absolute paths, often of another device or another drive. One answer says
//! where a folder of games is now, and it moves every path below it. Nothing outside the chosen
//! library and those answers is read.

use super::{ReadError, files_in, folders_in, key, note, read_file};
use crate::detect::Found;
use crate::model::{
    Field, MediaType, Note, SettingsFile, SourceCollection, SourceEntry, SourceLibrary,
    SourceMedia, SourceSystem,
};
use crate::playlist::{self, is_windows, thumbnail_name};
use crate::systems;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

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

/// Ludo's folder below the home folder.
const LUDO: &str = ".local/share/ludo";

/// In RetroArch's order. It shows the others only with `playlist_allow_non_png`, but they are
/// the person's pictures either way.
const PICTURE_TYPES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tga"];

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    let mut library = SourceLibrary {
        product: found.product.clone(),
        version: found.version.clone(),
        ..SourceLibrary::default()
    };
    let is_ludo = found.product == "ludo";
    let (folders, ending) = match is_ludo {
        true => (Folders::of_ludo(found, &mut library.notes), ".csv"),
        false => (Folders::of(found, &mut library.notes), ".lpl"),
    };
    let mut items = Vec::new();
    for (name, path) in files_in(&folders.playlists) {
        if name.to_lowercase().ends_with(ending) && !name.starts_with("content_") {
            let list = Kind::Playlist(name[..name.len() - ending.len()].to_string());
            items.extend(items_of(&path, list, &mut library));
        }
    }
    for (path, kind) in [(&folders.favourites, Kind::Favourite), (&folders.history, Kind::History)]
    {
        if let Some(path) = path {
            items.extend(items_of(path, kind, &mut library));
        }
    }

    let places = Places::new(found, &folders.base);
    let placed: Vec<Place> = items.iter().map(|item| places.place(&item.file)).collect();
    if let Some(question) = places.question(&items, &placed) {
        return Err(question);
    }
    let games = merge(&items, placed, &mut library.notes);
    let mut pictures = Pictures { folder: folders.thumbnails, is_ludo, listed: HashMap::new() };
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
        entry.fields.extend(logs.play(&stem, &cores, shared, &mut library.notes));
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
    /// The launcher's own folder.
    base: PathBuf,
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
    fn of(found: &Found, notes: &mut Vec<Note>) -> Folders {
        let root = &found.root;
        let base = BASES
            .iter()
            .map(|below| root.join(below))
            .find(|base| base.join("playlists").is_dir() || base.join("retroarch.cfg").is_file())
            .unwrap_or_else(|| root.to_path_buf());
        let support = root.join(MAC_SUPPORT);
        // Lakka and macOS keep the settings apart from the playlists.
        let config = [&base, &root.join(".config/retroarch"), &support.join("config")]
            .map(|folder| folder.join("retroarch.cfg"));
        let config = config.iter().find(|path| path.is_file()).unwrap_or(&config[0]);
        let settings = Settings::read(config, &base, found, notes);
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
            base,
        }
    }

    /// Ludo has no favourites and counts no play time.
    fn of_ludo(found: &Found, notes: &mut Vec<Note>) -> Folders {
        let base = found.root.join(LUDO);
        let config = found.root.join(".config/ludo/settings.toml");
        let settings = Settings::read(&config, &base, found, notes);
        let folder = |key: &str, usual: &str| settings.folder(key).unwrap_or(base.join(usual));
        Folders {
            playlists: folder("playlists_dir", "playlists"),
            thumbnails: folder("thumbnail_dir", "thumbnails"),
            favourites: None,
            history: Some(base.join("history.csv")).filter(|path| path.is_file()),
            logs: base.join("logs"),
            settings: None,
            system: Some(folder("system_dir", "system")).filter(|folder| folder.is_dir()),
            base,
        }
    }
}

/// The folders that `retroarch.cfg` or Ludo's `settings.toml` names. The first also holds
/// logins, so nothing else ever leaves this type.
struct Settings {
    values: HashMap<String, PathBuf>,
}

impl Settings {
    const KEYS: [&str; 9] = [
        "playlist_directory",
        "thumbnails_directory",
        "content_favorites_path",
        "content_history_path",
        "runtime_log_directory",
        "system_directory",
        "playlists_dir",
        "thumbnail_dir",
        "system_dir",
    ];

    fn read(path: &Path, base: &Path, found: &Found, notes: &mut Vec<Note>) -> Settings {
        let root = &found.root;
        let text = read_file(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let mut values = HashMap::new();
        let usual = base.strip_prefix(root).unwrap_or(Path::new("")).to_string_lossy();
        let usual = parts(&usual);
        for line in text.unwrap_or_default().lines() {
            let Some((name, value)) = line.split_once('=') else { continue };
            let (name, value) = (name.trim(), value.trim().trim_matches('"'));
            if !Self::KEYS.contains(&name) || value.is_empty() || value == "default" {
                continue;
            }
            let written = parts(value);
            let below =
                |folder: &Path, rest: &[&str]| folder.join(rest.iter().collect::<PathBuf>());
            // In a copy of a library, the settings still name the original's own folders.
            let own = written.windows(usual.len().max(1)).position(|part| part == usual);
            // `:\` is the folder of retroarch.exe, and `~` the home folder.
            let local = match (written.split_first(), own) {
                (Some((&":", rest)), _) => below(base, rest),
                (Some((&"~", rest)), _) => below(root, rest),
                (Some((&"storage", rest)), _) if found.product == "lakka" => below(root, rest),
                (_, Some(at)) => below(base, &written[at + usual.len()..]),
                _ => PathBuf::from(value),
            };
            if may_read(found, base, &local) && (own.is_some() || local.exists()) {
                values.extend(local.exists().then(|| (name.to_string(), local)));
                continue;
            }
            let place = match local.is_absolute() && local.exists() {
                true => "It is outside the folder that you chose",
                false => "It isn't on this computer",
            };
            let text = format!(
                "The settings name {value} for {name}. {place}, so the usual place was read."
            );
            notes.push(note("folder-elsewhere", path, text));
        }
        Settings { values }
    }

    fn folder(&self, name: &str) -> Option<PathBuf> {
        self.values.get(name).cloned()
    }
}

/// Whether a path that the library names is in what the person chose, or in the launcher's own
/// folder. The root of the library is no answer: for `C:\RetroArch` it can be `C:\`.
fn may_read(found: &Found, base: &Path, path: &Path) -> bool {
    is_inside(&found.chosen, path) || is_inside(base, path)
}

/// Whether a path is below the folder, as written. Windows and macOS usually ignore case.
fn is_inside(folder: &Path, path: &Path) -> bool {
    let same = |a: Component, b: Component| match cfg!(any(windows, target_os = "macos")) {
        true => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        false => a == b,
    };
    let mut parts = path.components();
    folder.components().all(|part| parts.next().is_some_and(|other| same(part, other)))
        && parts.all(|part| matches!(part, Component::Normal(_)))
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
    /// From the playlist of a system, which RetroArch made by scanning a folder of games. The
    /// others gather games from anywhere.
    is_scanned: bool,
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
        let list =
            match (path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("csv")), &kind) {
                (true, Kind::Playlist(name)) => playlist::read_ludo(&bytes, name),
                (true, _) => playlist::read_ludo_history(&bytes),
                _ => playlist::unpack(&bytes).and_then(|bytes| playlist::read(&bytes)),
            };
        list.map_err(|e| e.to_string())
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
    let name = if let Kind::Playlist(name) = &kind { Some(name.as_str()) } else { None };
    let is_console = name.is_some_and(|name| systems::find(name).is_some());
    let mut items = Vec::new();
    for entry in entries {
        let written = text(entry, "path");
        // A core started without a game has no path.
        if parts(&written).is_empty() {
            continue;
        }
        let (file, member) = split_archive(&written);
        let db_name = text(entry, "db_name");
        items.push(Item {
            kind: kind.clone(),
            // A scan names each game's database after the playlist, also with a name of the
            // person's own (`manual_content_scan.c`).
            is_scanned: is_console || name.is_some_and(|name| database(&db_name) == name),
            file: file.to_string(),
            member: member.map(str::to_string),
            label: text(entry, "label"),
            core_name: text(entry, "core_name"),
            core_path: text(entry, "core_path"),
            crc32: text(entry, "crc32"),
            db_name,
            base: base.clone(),
        });
    }
    items
}

/// `A|B` is `A`, without the file type.
fn database(db_name: &str) -> &str {
    let name = db_name.split('|').next().unwrap_or_default();
    name.strip_suffix(".lpl").unwrap_or(name)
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
    /// On another device or outside the library, and nobody said where its folder is.
    Elsewhere,
    /// The person goes on without the games of this folder.
    LeftOut,
}

/// Answers to [`ReadError::FolderMissing`], as path parts, the longest first.
struct Places<'a> {
    found: &'a Found,
    base: &'a Path,
    answers: Vec<(Vec<&'a str>, &'a Path)>,
}

impl<'a> Places<'a> {
    fn new(found: &'a Found, base: &'a Path) -> Places<'a> {
        let answers = found.moved.iter().map(|(old, new)| (parts(old), new.as_path()));
        let mut answers: Vec<_> = answers.collect();
        answers.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
        Places { found, base, answers }
    }

    fn place(&self, written: &str) -> Place {
        let path = Path::new(written);
        let is_ours = path.is_absolute() && may_read(self.found, self.base, path);
        if is_ours && path.exists() {
            return Place::Here(path.to_path_buf());
        }
        let parts = parts(written);
        if parts.contains(&"..") {
            return Place::Elsewhere;
        }
        // Windows ignores case, and so does a playlist written there.
        let find = |folder: &Path, rest: &[&str]| {
            let here = folder.join(rest.iter().collect::<PathBuf>());
            match here.exists() {
                true => Place::Here(here),
                false => is_windows(written)
                    .then(|| any_case(folder, rest))
                    .flatten()
                    .map_or(Place::Gone(here), Place::Here),
            }
        };
        let has_folder = |path: &Path| path.parent().is_some_and(Path::is_dir);
        for (old, new) in &self.answers {
            if parts.len() > old.len() && starts_with(&parts, old) {
                return match new.as_os_str().is_empty() {
                    true => Place::LeftOut,
                    false => find(new, &parts[old.len()..]),
                };
            }
        }
        // The home folder, and all of Lakka's data, are the root of the library.
        if parts[0] == "~" || parts[0] == "storage" && self.found.product == "lakka" {
            match find(&self.found.root, &parts[1..]) {
                Place::Here(path) if may_read(self.found, self.base, &path) => {
                    return Place::Here(path);
                }
                Place::Gone(path)
                    if may_read(self.found, self.base, &path) && has_folder(&path) =>
                {
                    return Place::Gone(path);
                }
                _ => {}
            }
        }
        match is_ours && has_folder(path) {
            true => Place::Gone(path.to_path_buf()),
            false => Place::Elsewhere,
        }
    }

    /// Where the folder of the first game from another device or drive is now. Its playlist's
    /// base, or else the folder that all games of that device share, so that one answer is
    /// enough. Only playlists of systems ask: see `merge`.
    fn question(&self, items: &[Item], placed: &[Place]) -> Option<ReadError> {
        let away: Vec<(&Item, Vec<&str>)> = items
            .iter()
            .zip(placed)
            .filter(|(item, place)| **place == Place::Elsewhere && item.is_scanned)
            .map(|(item, _)| (item, parts(&item.file)))
            // A bare file name has no folder to ask about.
            .filter(|(_, parts)| parts.len() > 1 && !parts.contains(&".."))
            .collect();
        let (first, written) = away.first()?;
        let base = first.base.as_deref().filter(|base| {
            let base = parts(base);
            !base.is_empty() && base.len() < written.len() && starts_with(written, &base)
        });
        let count = match base {
            Some(base) => parts(base).len(),
            None => {
                // `/storage` and the like hold several drives, and a server several shares.
                let holds_drives = first.file.starts_with(r"\\")
                    || ["storage", "mnt", "Volumes"].contains(&written[0]);
                let least = if holds_drives && written.len() > 2 { 2 } else { 1 };
                let beside = away.iter().filter(|(_, other)| starts_with(other, &written[..least]));
                let shared = beside.map(|(_, other)| {
                    let same = written.iter().zip(&other[..other.len() - 1]);
                    same.take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count()
                });
                shared.min().unwrap_or_default().clamp(least, written.len() - 1)
            }
        };
        let configured = prefix(&first.file, count);
        let old = &written[..count];
        let below = || away.iter().filter(|(_, parts)| starts_with(parts, old));
        let games: HashSet<String> = below().map(|(item, _)| item.file.to_lowercase()).collect();
        // The first games may be gone, so some more are looked for.
        let suggestion = below()
            .take(20)
            .find_map(|(_, written)| self.near(written, count))
            .or_else(|| self.beside(old))
            .or_else(|| Some(PathBuf::from(&configured)).filter(|f| f.is_absolute() && f.is_dir()));
        let games = Some(games.len());
        Some(ReadError::FolderMissing { holds: "games", configured, suggestion, games })
    }

    /// The longest end of a game's path that is a file in the library or beside it tells where
    /// the first `count` parts of the path are.
    fn near(&self, written: &[&str], count: usize) -> Option<PathBuf> {
        let root = self.found.root.as_path();
        // A drive letter is no folder name.
        let first = usize::from(written[0].ends_with(':'));
        let below = |base: &Path, parts: &[&str]| base.join(parts.iter().collect::<PathBuf>());
        (first..=count).find_map(|start| {
            let mut bases = [Some(root), root.parent()].into_iter().flatten();
            let base = bases.find(|base| below(base, &written[start..]).is_file())?;
            Some(below(base, &written[start..count]))
        })
    }

    /// If `C:\Games\snes` is now `/Volumes/Games/snes`, then `C:\Games` is probably
    /// `/Volumes/Games`. That is only a suggestion, because nobody chose that folder.
    fn beside(&self, folder: &[&str]) -> Option<PathBuf> {
        self.answers.iter().find_map(|(old, new)| {
            let (mut old, mut new) = (&old[..], *new);
            while let (Some((last, above)), Some(name)) = (old.split_last(), new.file_name())
                && last.eq_ignore_ascii_case(&name.to_string_lossy())
            {
                (old, new) = (above, new.parent()?);
            }
            let is_below = !old.is_empty() && starts_with(folder, old);
            let here = new.join(folder.get(old.len()..)?.iter().collect::<PathBuf>());
            Some(here).filter(|here| is_below && here.is_dir())
        })
    }
}

/// Whether a path starts with these parts, whatever their case.
fn starts_with(path: &[&str], start: &[&str]) -> bool {
    path.len() >= start.len() && path.iter().zip(start).all(|(a, b)| a.eq_ignore_ascii_case(b))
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

/// The first `count` parts of a path as written, such as `C:\Games` or `C:\`.
fn prefix(path: &str, count: usize) -> String {
    let mut seen = 0;
    let mut in_part = false;
    for (at, char) in path.char_indices() {
        if char == '/' || char == '\\' {
            if in_part && seen == count {
                // `C:` alone would be the folder that Windows last used on that drive.
                let end = if path[..at].ends_with(':') { at + 1 } else { at };
                return path[..end].to_string();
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
    let mut left_out: BTreeSet<&str> = BTreeSet::new();
    let mut outside: BTreeSet<PathBuf> = BTreeSet::new();
    for (index, place) in placed.into_iter().enumerate() {
        let written = Path::new(&items[index].file);
        let (path, is_here) = match place {
            Place::Here(path) => (path, true),
            Place::Gone(path) if path.parent().is_some_and(Path::is_dir) => (path, false),
            Place::LeftOut => {
                left_out.insert(&items[index].file);
                continue;
            }
            Place::Elsewhere if written.is_absolute() && written.exists() => {
                outside.insert(written.to_path_buf());
                continue;
            }
            _ => {
                let text = "The playlist names a game in a folder that isn't there.";
                notes.push(note("entry-without-file", written, text));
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
    // Favourites, history and collections also name games from anywhere, such as a download
    // folder. Only those in a folder of the systems' playlists come in, so that no other folder
    // is read whole.
    let listed: HashSet<PathBuf> = games
        .iter()
        .filter(|game| game.items.iter().any(|&i| items[i].is_scanned))
        .filter_map(|game| Some(game.path.parent()?.to_path_buf()))
        .collect();
    games.retain(|game| {
        let is_listed = game.path.ancestors().skip(1).any(|folder| listed.contains(folder));
        if !is_listed {
            outside.insert(game.path.clone());
        }
        is_listed
    });
    notes.extend(outside.iter().map(|path| {
        let text = "RetroArch's favourites, history or a playlist of your own name this game. It is \
                    outside the folders of the playlists of systems. Import its folder by itself to \
                    bring it in.";
        note("game-elsewhere", path, text)
    }));
    notes.extend(left_out.into_iter().map(|file| {
        let text = "The game is in a folder that isn't here, and you went on without it.";
        note("game-left-out", Path::new(file), text)
    }));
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
        let name = database(&item.db_name);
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
    // A game without a known database says nothing about its folder.
    let mut folders: Vec<(PathBuf, BTreeSet<String>)> = Vec::new();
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
            folders.push((folder.to_path_buf(), BTreeSet::new()));
            folders.len() - 1
        });
        folders[at].1.extend(console);
        folder_of.push(at);
    }
    let mut order: Vec<usize> = (0..folders.len()).collect();
    order.sort_by(|a, b| folders[*a].0.cmp(&folders[*b].0));
    let mut kept: Vec<SourceSystem> = Vec::new();
    let mut system_of = vec![0; folders.len()];
    for at in order {
        let (folder, consoles) = &folders[at];
        let console = consoles.first().filter(|_| consoles.len() == 1).cloned();
        let outer = kept.iter().position(|system| {
            console.is_some() && system.system == console && folder.starts_with(&system.path)
        });
        system_of[at] = outer.unwrap_or_else(|| {
            let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
            kept.push(SourceSystem { folder: name, path: folder.clone(), system: console });
            kept.len() - 1
        });
    }
    // Two folders called `snes` would give two games the same key.
    let mut named: HashMap<String, usize> = HashMap::new();
    kept.iter().for_each(|system| *named.entry(system.folder.clone()).or_default() += 1);
    for system in kept.iter_mut().filter(|system| named[&system.folder] > 1) {
        let above = system.path.parent().and_then(Path::file_name).unwrap_or_default();
        system.folder = format!("{} ({})", system.folder, above.to_string_lossy());
    }
    (kept, folder_of.into_iter().map(|at| system_of[at]).collect())
}

/// Thumbnails by RetroArch 1.22.2's rule: the file name, then the label, then the label
/// before ` (`, each with `&*/:`"<>?\|` as `_` (`gfx_thumbnail_update_path`). Ludo looks for its
/// one name only. Each folder is listed once.
struct Pictures {
    folder: PathBuf,
    is_ludo: bool,
    /// By system: each kind's folder and its pictures.
    listed: HashMap<String, Vec<(MediaType, PathBuf, Named)>>,
}

/// The files of a folder. The name as written goes first. Another case also counts, because
/// Windows and macOS ignore it.
#[derive(Default)]
struct Named {
    exact: HashSet<String>,
    any_case: HashMap<String, String>,
    has_other_types: bool,
}

impl Named {
    fn of(folder: &Path) -> Named {
        let mut named = Named::default();
        for (name, _) in files_in(folder) {
            let lower = name.to_lowercase();
            named.has_other_types |= !lower.ends_with(".png");
            named.any_case.entry(lower).or_insert_with(|| name.clone());
            named.exact.insert(name);
        }
        named
    }

    /// A PNG of any name goes before every other type, which RetroArch doesn't show by default.
    fn find(&self, names: &[String]) -> Option<String> {
        let (png, others) = PICTURE_TYPES.split_at(1);
        let others = if self.has_other_types { others } else { &[] };
        [png, others].into_iter().find_map(|types| {
            let files = names
                .iter()
                .flat_map(|name| types.iter().map(move |kind| format!("{name}.{kind}")));
            files.into_iter().find_map(|file| match self.exact.contains(&file) {
                true => Some(file),
                false => self.any_case.get(&file.to_lowercase()).cloned(),
            })
        })
    }
}

impl Pictures {
    fn of(&mut self, system: &str, item: &Item) -> Vec<SourceMedia> {
        let stem = item.stem();
        let label = if item.label.is_empty() { stem.as_str() } else { item.label.as_str() };
        let short = label.find(" (").filter(|at| *at > 0).map(|at| &label[..at]);
        let names: Vec<String> = match self.is_ludo {
            true => vec![playlist::ludo_thumbnail_name(label)],
            false => [Some(stem.as_str()), Some(label), short]
                .into_iter()
                .flatten()
                .map(thumbnail_name)
                .collect(),
        };
        let base = &self.folder;
        let kinds = self.listed.entry(system.to_string()).or_insert_with(|| {
            let list = |(folder, kind): (&str, MediaType)| {
                let folder = base.join(system).join(folder);
                let pictures = Named::of(&folder);
                (kind, folder, pictures)
            };
            THUMBNAILS.into_iter().map(list).collect()
        });
        let mut media = Vec::new();
        for (kind, folder, pictures) in kinds.iter() {
            let found = pictures.find(&names);
            media.extend(found.map(|file| SourceMedia {
                kind: *kind,
                path: folder.join(file),
                // Ludo has one folder for its one picture, which this app fills with a cover.
                guessed: self.is_ludo,
            }));
        }
        media
    }
}

/// Play time from `<logs>/<core>/<file name>.lrtl` and `<logs>/<file name>.lrtl`, the sum of all
/// cores (`runtime_file.c`). With both settings on, RetroArch writes each session to both.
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

    /// The time, count and last day of the game: of the log for all cores, or else of the logs
    /// of every core together. When another game has a file of the same name, only logs of its
    /// own cores count.
    fn play(
        &self,
        stem: &str,
        cores: &[&str],
        shared: bool,
        notes: &mut Vec<Note>,
    ) -> Vec<(Field, String)> {
        let logs = self.by_name.get(stem).map_or(&[][..], Vec::as_slice);
        let read = |path: &PathBuf| serde_json::from_slice::<Value>(&read_file(path).ok()?).ok();
        let all = logs.iter().find(|(core, _)| core.is_none()).filter(|_| !shared);
        let logs: Vec<Value> = match all.and_then(|(_, path)| read(path)) {
            Some(log) => vec![log],
            None => {
                let is_own = |core: &Option<String>| {
                    let Some(core) = core.as_ref().map(|core| core.to_lowercase()) else {
                        return false;
                    };
                    !shared || cores.iter().any(|name| name.to_lowercase().contains(&core))
                };
                let own = logs.iter().filter(|(core, _)| is_own(core));
                let own: Vec<Value> = own.filter_map(|(_, path)| read(path)).collect();
                if let Some((_, path)) = logs.first().filter(|_| shared && own.is_empty()) {
                    let text = "Several games have this file name, and the log doesn't say which \
                                one was played. Its play time was left out.";
                    notes.push(note("play-time-shared", path, text));
                }
                own
            }
        };
        let (mut seconds, mut count, mut last) = (0u64, 0u64, String::new());
        for log in logs {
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
