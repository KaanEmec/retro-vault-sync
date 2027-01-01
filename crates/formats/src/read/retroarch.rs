//! RetroArch and Lakka: one playlist per system, favourites and history in playlists of their
//! own, play time in small log files, and thumbnails found by name (retroarch.md). Ludo has the
//! same parts, with simpler lists.
//!
//! Playlists hold absolute paths, often of another device or another drive. One answer says
//! where a folder of games is now, and it moves every path below it. Nothing outside the chosen
//! library and those answers is read.

mod reach;

use super::{ReadError, folders, key, note, read_file};
use crate::descriptors;
use crate::detect::Found;
use crate::model::{
    Field, MediaType, Note, SettingsFile, SourceCollection, SourceEntry, SourceLibrary,
    SourceMedia, SourceSystem,
};
use crate::playlist::{self, is_windows, thumbnail_name};
use crate::systems;
use reach::{Folder, Reach, is_plain_name};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod retroarch_read;

/// Folders that hold `playlists` and `retroarch.cfg`, below the root of each kind of install:
/// Windows and Lakka, Linux, Flatpak, macOS and Android.
const BASES: [&str; 5] = [
    "",
    LINUX,
    ".var/app/org.libretro.RetroArch/config/retroarch",
    "Documents/RetroArch",
    "RetroArch",
];

/// Lakka has its settings there too, and its playlists in the root.
const LINUX: &str = ".config/retroarch";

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
    let mut own = own_folders(found).into_iter();
    let Some(base) = own.next() else { return without_lists(found) };
    library.notes.extend(own.filter(|other| !base.starts_with(other)).map(|other| {
        let text = "There is another RetroArch in this folder. Import the folder by itself to \
                    bring it in.";
        note("other-install", &other, text)
    }));
    let is_ludo = found.product == "ludo";
    let (folders, ending) = match is_ludo {
        true => (Folders::of_ludo(found, base, &mut library.notes), ".csv"),
        false => (Folders::of(found, base, &mut library.notes), ".lpl"),
    };
    let mut items = Vec::new();
    for (name, path) in folders.own.files(&folders.playlists) {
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

    let places = Places::new(found);
    let placed: Vec<Place> = items.iter().map(|item| places.place(&item.file)).collect();
    if let Some(question) = places.question(&items, &placed) {
        return Err(question);
    }
    let games = merge(&items, placed, &places.reach, &mut library.notes);
    let mut pictures =
        Pictures { own: &folders.own, folder: folders.thumbnails, is_ludo, listed: HashMap::new() };
    let logs = Logs::new(&folders.own, &folders.logs);
    let mut played = logs.of_games(&games, &items, &mut library.notes);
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
        entry.fields.extend(played.remove(&index).unwrap_or_default());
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
    let mut links = places.reach.into_outside();
    links.append(&mut folders.own.into_outside());
    library.notes.extend(
        links
            .iter()
            .map(|path| note("link-outside", path, "This link leads out of the chosen folder.")),
    );
    Ok(library)
}

/// Where this install keeps each part. The settings can move every folder.
struct Folders {
    /// The launcher's own folder, for its lists, pictures and settings. Games are something else:
    /// see [`Places`].
    own: Reach,
    playlists: PathBuf,
    thumbnails: Option<PathBuf>,
    favourites: Option<PathBuf>,
    history: Option<PathBuf>,
    logs: PathBuf,
    /// The folder with `config`, for overrides, core options and remaps.
    settings: Option<PathBuf>,
    /// BIOS files.
    system: Option<PathBuf>,
}

impl Folders {
    fn of(found: &Found, base: PathBuf, notes: &mut Vec<Note>) -> Folders {
        let root = &found.root;
        // Lakka and macOS keep the settings apart from the playlists.
        let is_mac = base == root.join("Documents/RetroArch");
        let apart = [(found.product == "lakka", LINUX), (is_mac, MAC_SUPPORT)]
            .into_iter()
            .find_map(|(is_it, below)| is_it.then(|| root.join(below)));
        let own = [Some(&*found.chosen), Some(&*base), apart.as_deref()];
        let own = Reach::new(own.into_iter().flatten());
        let bases: Vec<&PathBuf> = [Some(&base), apart.as_ref()].into_iter().flatten().collect();
        let configs = [Some(base.clone()), apart.clone(), apart.as_ref().map(|a| a.join("config"))];
        let configs: Vec<PathBuf> =
            configs.into_iter().flatten().map(|folder| folder.join("retroarch.cfg")).collect();
        let config = configs.iter().find(|path| path.is_file()).unwrap_or(&configs[0]);
        let settings = Settings::read(config, &base, &own, found, notes);
        let playlists = settings.folder("playlist_directory").unwrap_or(base.join("playlists"));
        let thumbnails = settings.folder("thumbnails_directory").unwrap_or_else(|| {
            let usual: Vec<PathBuf> = bases.iter().map(|base| base.join("thumbnails")).collect();
            usual.iter().find(|folder| folder.is_dir()).unwrap_or(&usual[0]).clone()
        });
        // History and favourites moved into `builtin`. Older installs and Lakka keep them
        // beside the settings.
        let builtin = |name: &str| {
            let mut places = vec![playlists.join("builtin"), playlists.clone()];
            places.extend(bases.iter().map(|base| base.to_path_buf()));
            let mut files = places.iter().map(|folder| folder.join(name));
            files.find(|path| path.is_file())
        };
        let config = apart.iter().chain([&base]).find(|folder| folder.join("config").is_dir());
        let config = config.cloned();
        Folders {
            favourites: settings
                .folder("content_favorites_path")
                .or_else(|| builtin("content_favorites.lpl"))
                .filter(|path| own.holds(path)),
            history: settings
                .folder("content_history_path")
                .or_else(|| builtin("content_history.lpl"))
                .filter(|path| own.holds(path)),
            logs: settings.folder("runtime_log_directory").unwrap_or(playlists.join("logs")),
            system: settings
                .folder("system_directory")
                .or(Some(base.join("system")))
                .filter(|folder| folder.is_dir() && own.holds(folder)),
            playlists,
            thumbnails: Some(thumbnails).filter(|folder| own.holds(folder)),
            settings: config.filter(|folder| own.holds(&folder.join("config"))),
            own,
        }
    }

    /// Ludo has no favourites and counts no play time.
    fn of_ludo(found: &Found, base: PathBuf, notes: &mut Vec<Note>) -> Folders {
        let config = found.root.join(".config/ludo/settings.toml");
        let own = Reach::new([&*found.chosen, &*base, &*found.root.join(".config/ludo")]);
        let settings = Settings::read(&config, &base, &own, found, notes);
        let folder = |key: &str, usual: &str| settings.folder(key).unwrap_or(base.join(usual));
        Folders {
            playlists: folder("playlists_dir", "playlists"),
            thumbnails: Some(folder("thumbnail_dir", "thumbnails"))
                .filter(|folder| own.holds(folder)),
            favourites: None,
            history: Some(base.join("history.csv")).filter(|path| own.holds(path)),
            logs: base.join("logs"),
            settings: None,
            system: Some(folder("system_dir", "system"))
                .filter(|folder| folder.is_dir() && own.holds(folder)),
            own,
        }
    }
}

/// The launcher's own folders in or around the one that the person chose, the nearest first. The
/// root can be above all of them, such as `D:\` with a `playlists` of its own, or a home folder
/// with another install.
fn own_folders(found: &Found) -> Vec<PathBuf> {
    let root = &found.root;
    // Lakka has its playlists in the root, and its settings apart. Elsewhere a `playlists` in the
    // root can be anything.
    let bases: &[&str] = match found.product.as_str() {
        "ludo" => &[LUDO],
        "lakka" => &[""],
        _ => &BASES,
    };
    let is_own = |below: &str, base: &Path| {
        base.join("retroarch.cfg").is_file()
            || base.join("playlists").is_dir() && (!below.is_empty() || found.product == "lakka")
    };
    let chosen = Reach::new([&*found.chosen]);
    let mut own: Vec<PathBuf> = bases
        .iter()
        .map(|below| (below, if below.is_empty() { root.clone() } else { root.join(below) }))
        .filter(|(below, base)| is_own(below, base))
        .map(|(_, base)| base)
        .filter(|base| chosen.is_inside(base) || Reach::new([&**base]).is_inside(&found.chosen))
        .collect();
    let depth = |path: &Path| path.components().count();
    own.sort_by_key(|base| depth(base).abs_diff(depth(&found.chosen)));
    own
}

/// The person chose a folder of games, and the launcher's lists are somewhere else.
fn without_lists(found: &Found) -> Result<SourceLibrary, ReadError> {
    let mut library = folders::read(&Found { root: found.chosen.clone(), ..found.clone() })?;
    library.product = found.product.clone();
    let text = format!(
        "The lists of {} are outside the folder that you chose, so the games came in without them.",
        found.name
    );
    library.notes.push(note("folder-elsewhere", &found.root, text));
    Ok(library)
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

    fn read(
        path: &Path,
        base: &Path,
        own: &Reach,
        found: &Found,
        notes: &mut Vec<Note>,
    ) -> Settings {
        let root = &found.root;
        let chosen = Reach::new([&*found.chosen]);
        let bytes = own.holds(path).then(|| read_file(path).unwrap_or_default());
        let text = bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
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
            let own_at = written.windows(usual.len().max(1)).position(|part| part == usual);
            // `:\` is the folder of retroarch.exe, and `~` the home folder.
            let local = match (written.split_first(), own_at) {
                (Some((&":", rest)), _) => below(base, rest),
                (Some((&"~", rest)), _) => below(root, rest),
                (Some((&"storage", rest)), _) if found.product == "lakka" => below(root, rest),
                (_, Some(at)) => below(base, &written[at + usual.len()..]),
                _ => PathBuf::from(value),
            };
            let is_here = local.is_absolute() && !own.is_unknown_server(&local) && local.exists();
            if is_here && chosen.is_inside(&local) {
                values.insert(name.to_string(), local);
                continue;
            }
            // An own folder that isn't there was never used.
            if !is_here && own_at.is_some() {
                continue;
            }
            let place = match is_here {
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
    let is_ludo = path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("csv"));
    let list = read_file(path).and_then(|bytes| {
        let list = match (is_ludo, &kind) {
            (true, Kind::Playlist(name)) => playlist::read_ludo(&bytes, name),
            (true, _) => playlist::read_ludo_history(&bytes),
            _ => playlist::unpack(&bytes)
                .and_then(|bytes| playlist::read(&bytes))
                .map(|list| (list, Vec::new())),
        };
        list.map_err(|e| e.to_string())
    });
    let (list, skipped) = match list {
        Ok(list) => list,
        Err(problem) => {
            library.notes.push(note("broken-list", path, problem));
            return Vec::new();
        }
    };
    library.notes.extend(skipped.iter().map(|line| {
        note("broken-line", path, format!("This line can't be read, so it was left out: {line}"))
    }));
    library.lists.push(path.to_path_buf());
    let text =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let base = list.get("base_content_directory").and_then(Value::as_str);
    let base = base.filter(|base| !base.is_empty()).map(str::to_string);
    let entries = list.get("items").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    // Games without a core of their own start with the one of the list.
    let core = |entry: &Value, key: &str, usual: &str| match text(entry, key) {
        own if own.is_empty() || own == "DETECT" => list
            .get(usual)
            .and_then(Value::as_str)
            .filter(|core| !core.is_empty())
            .map_or(own, str::to_string),
        own => own,
    };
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
            core_name: core(entry, "core_name", "default_core_name"),
            core_path: core(entry, "core_path", "default_core_path"),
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
    /// The folder isn't where the answer says.
    Nowhere,
    /// A link that leads out. It has a note already.
    Linked,
    /// On another device or outside the library, and nobody said where its folder is.
    Elsewhere,
    /// The person goes on without the games of this folder.
    LeftOut,
}

/// Answers to [`ReadError::FolderMissing`], as path parts, the longest first.
struct Places<'a> {
    found: &'a Found,
    /// What the person chose, and the folders of the answers. The launcher's own folder and the
    /// root of the library can be above that.
    reach: Reach,
    answers: Vec<(Vec<&'a str>, &'a Path)>,
}

impl<'a> Places<'a> {
    fn new(found: &'a Found) -> Places<'a> {
        let answers = found.moved.iter().map(|(old, new)| (parts(old), new.as_path()));
        let mut answers: Vec<_> = answers.collect();
        answers.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
        let given = answers.iter().map(|(_, new)| *new).filter(|new| !new.as_os_str().is_empty());
        let reach = Reach::new([&*found.chosen].into_iter().chain(given));
        Places { found, reach, answers }
    }

    fn place(&self, written: &str) -> Place {
        let parts = parts(written);
        if parts.contains(&"..") {
            return Place::Elsewhere;
        }
        let any_case = ignores_case(written);
        // The home folder, and all of Lakka's data, are the root of the library.
        let is_in_root = parts[0] == "~" || parts[0] == "storage" && self.found.product == "lakka";
        let path = Path::new(written);
        let as_written = if path.is_absolute() && !is_in_root {
            let folder = path.parent().unwrap_or(path);
            self.file(self.reach.folder(folder), parts[parts.len() - 1], any_case)
        } else if is_in_root {
            self.below(&self.found.root, &parts[1..], any_case)
        } else {
            Place::Nowhere
        };
        // An answer for a whole drive says nothing about a game that is in the library itself.
        if matches!(as_written, Place::Here(_) | Place::Linked) {
            return as_written;
        }
        for (old, new) in &self.answers {
            if parts.len() > old.len() && starts_with(&parts, old) {
                if new.as_os_str().is_empty() {
                    return Place::LeftOut;
                }
                let rest = &parts[old.len()..];
                return match self.below(new, rest, any_case) {
                    // Nobody is asked twice, so the link gets its note now.
                    Place::Elsewhere => {
                        self.reach.holds(&new.join(rest.iter().collect::<PathBuf>()));
                        Place::Linked
                    }
                    place => place,
                };
            }
        }
        match as_written {
            Place::Gone(path) => Place::Gone(path),
            _ => Place::Elsewhere,
        }
    }

    fn below(&self, base: &Path, rest: &[&str], any_case: bool) -> Place {
        let Some((name, above)) = rest.split_last() else { return Place::Nowhere };
        if !rest.iter().all(|part| *part == "." || is_plain_name(part)) {
            return Place::Nowhere;
        }
        let folder = match self.reach.folder(&base.join(above.iter().collect::<PathBuf>())) {
            Folder::Missing if any_case => self.reach.folder_in_any_case(base, above),
            folder => folder,
        };
        self.file(folder, name, any_case)
    }

    fn file(&self, folder: Folder, name: &str, any_case: bool) -> Place {
        let folder = match folder {
            Folder::Here(folder) => folder,
            Folder::Outside => return Place::Elsewhere,
            Folder::Missing => return Place::Nowhere,
        };
        let names = self.reach.names(&folder);
        let (path, is_sure) = match names.find(name, any_case) {
            Some(name) => (folder.join(name), !names.is_link(name)),
            // The disk can know a name that is spelled in another way, such as with a separate
            // accent on macOS.
            None => (folder.join(name), false),
        };
        match is_sure || path.exists() {
            true if is_sure || self.reach.holds(&path) => Place::Here(path),
            true => Place::Linked,
            false => Place::Gone(path),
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
                let least = drive_parts(&first.file, written).min(written.len() - 1);
                let beside = away.iter().filter(|(_, other)| starts_with(other, &written[..least]));
                let shared = beside.map(|(_, other)| {
                    let same = written.iter().zip(&other[..other.len() - 1]);
                    same.take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count()
                });
                shared.min().unwrap_or_default().max(least)
            }
        };
        let configured = prefix(&first.file, count);
        let old = &written[..count];
        let below = || away.iter().filter(|(_, parts)| starts_with(parts, old));
        let games: HashSet<String> = below().map(|(item, _)| item.file.to_lowercase()).collect();
        let named = Some(PathBuf::from(&configured))
            .filter(|named| named.is_absolute() && !self.reach.is_unknown_server(named));
        // The first games may be gone, so some more are looked for.
        let suggestion = below()
            .take(20)
            .find_map(|(_, written)| self.near(written, count))
            .or_else(|| self.beside(old))
            .or_else(|| named.clone().filter(|named| named.is_dir()))
            // The screen says something else when the folder is here, so it gets the same text.
            .map(|folder| match &named {
                Some(named) if is_same(&folder, named) => named.clone(),
                _ => folder,
            });
        let is_link = |folder: &&Path| folder.ancestors().any(Path::is_symlink);
        let link_to = named
            .as_deref()
            .filter(|named| suggestion.as_deref() == Some(*named))
            .filter(is_link)
            .and_then(|named| named.canonicalize().ok())
            .map(plain);
        let games = Some(games.len());
        Some(ReadError::FolderMissing { holds: "games", configured, suggestion, link_to, games })
    }

    /// The longest end of a game's path that is a file in the library or beside it tells where
    /// the first `count` parts of the path are.
    fn near(&self, written: &[&str], count: usize) -> Option<PathBuf> {
        let root = self.found.root.as_path();
        // A drive letter is no folder name, also in `\\?\C:\Games`.
        let letter = written[..count].iter().rposition(|part| part.ends_with(':'));
        let first = letter.map_or(0, |at| at + 1);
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

/// Windows and macOS usually ignore case, and so does a playlist written on Windows.
fn ignores_case(written: &str) -> bool {
    cfg!(any(windows, target_os = "macos")) || is_windows(written)
}

fn is_same(a: &Path, b: &Path) -> bool {
    a == b || a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// Windows names a real path as `\\?\D:\Games`, which no person writes.
fn plain(real: PathBuf) -> PathBuf {
    let text = real.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => PathBuf::from(format!(r"\\{share}")),
        (_, Some(path)) => PathBuf::from(path),
        _ => real,
    }
}

/// How many parts of a path name the drive. `/storage` and the like hold several drives, Linux
/// has them below the name of the person, and a server has several shares.
fn drive_parts(written: &str, parts: &[&str]) -> usize {
    match parts {
        _ if written.starts_with(r"\\") => 2,
        ["storage" | "mnt" | "Volumes", ..] => 2,
        ["media", ..] => 3,
        ["run", "media", ..] => 4,
        _ => 1,
    }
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

fn merge(items: &[Item], placed: Vec<Place>, reach: &Reach, notes: &mut Vec<Note>) -> Vec<Game> {
    let mut games: Vec<Game> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut left_out: BTreeSet<&str> = BTreeSet::new();
    let mut outside: BTreeSet<PathBuf> = BTreeSet::new();
    for (index, place) in placed.into_iter().enumerate() {
        let written = Path::new(&items[index].file);
        let (path, is_here) = match place {
            Place::Here(path) => (path, true),
            Place::Gone(path) => (path, false),
            Place::Linked => continue,
            Place::LeftOut => {
                left_out.insert(&items[index].file);
                continue;
            }
            Place::Elsewhere
                if written.is_absolute()
                    && (reach.is_unknown_server(written) || written.exists()) =>
            {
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
        // A file that is here has the name on the disk.
        let same = match is_here || !ignores_case(&items[index].file) {
            true => text.into_owned(),
            false => text.to_lowercase(),
        };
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
        let text = "The favourites, the history or a playlist of your own names this game. It is \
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

/// The thumbnail folder: the database of the game, else the name of its playlist, else the
/// folder of the file (`gfx_thumbnail_path.c`). `A|B` is `A`, and every MAME is `MAME`.
fn thumbnail_folder(game: &Game, items: &[Item]) -> String {
    let mut named = game.items.iter().map(|&i| database(&items[i].db_name));
    // The list can come from anywhere, and a path would lead out of the thumbnails.
    if let Some(name) = named.find(|name| is_plain_name(name)) {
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
struct Pictures<'a> {
    own: &'a Reach,
    folder: Option<PathBuf>,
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
    fn of(own: &Reach, folder: &Path) -> Named {
        let mut named = Named::default();
        for (name, _) in own.files(folder) {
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

impl Pictures<'_> {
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
        let (own, Some(base)) = (self.own, &self.folder) else { return Vec::new() };
        let kinds = self.listed.entry(system.to_string()).or_insert_with(|| {
            let list = |(folder, kind): (&str, MediaType)| {
                let folder = base.join(system).join(folder);
                let pictures = Named::of(own, &folder);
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
                smaller: false,
                provided: None,
                region: None,
            }));
        }
        media
    }
}

/// Play time from `<logs>/<core>/<file name>.lrtl` and `<logs>/<file name>.lrtl`, the sum of all
/// cores (`runtime_file.c`). Two settings switch them on, each for itself.
struct Logs {
    /// By file name in lower case, because Windows keeps the first spelling.
    by_name: HashMap<String, Vec<Log>>,
}

struct Log {
    /// The core's folder. `None` for the log of all cores.
    core: Option<String>,
    path: PathBuf,
}

/// The logged time in seconds, how often, and the last day.
type Play = (u64, u64, String);

impl Logs {
    fn new(own: &Reach, folder: &Path) -> Logs {
        let mut by_name: HashMap<String, Vec<Log>> = HashMap::new();
        let mut add = |core: Option<&str>, folder: &Path| {
            for (name, path) in own.files(folder) {
                if let Some(stem) = name.strip_suffix(".lrtl") {
                    let log = Log { core: core.map(str::to_string), path };
                    by_name.entry(stem.to_lowercase()).or_default().push(log);
                }
            }
        };
        if folder.is_dir() {
            add(None, folder);
            for (core, path) in own.folders(folder) {
                add(Some(&core), &path);
            }
        }
        Logs { by_name }
    }

    /// The play time of each game, by its position. A log is named after the file alone, so the
    /// files of one game, such as `Moon.cue` and `Moon.bin`, have one log. It counts for the
    /// first of them.
    fn of_games(
        &self,
        games: &[Game],
        items: &[Item],
        notes: &mut Vec<Note>,
    ) -> HashMap<usize, Vec<(Field, String)>> {
        let mut by_stem: BTreeMap<String, BTreeMap<&Path, Vec<usize>>> = BTreeMap::new();
        for (index, game) in games.iter().enumerate() {
            let stem = items[game.items[0]].stem().to_lowercase();
            if self.by_name.contains_key(&stem) {
                let folder = game.path.parent().unwrap_or(&game.path);
                by_stem.entry(stem).or_default().entry(folder).or_default().push(index);
            }
        }
        let mut played = HashMap::new();
        for (stem, folders) in &by_stem {
            let is_list = |&game: &usize| {
                let name = games[game].path.file_name().unwrap_or_default().to_string_lossy();
                descriptors::kind_of(&name).is_some()
            };
            let mut sharing: Vec<Vec<usize>> = Vec::new();
            for files in folders.values() {
                match files.iter().any(is_list) {
                    true => sharing.push(files.clone()),
                    false => sharing.extend(files.iter().map(|&file| vec![file])),
                }
            }
            // Whether a core of the game is the one that wrote the log.
            let plays = |files: &[usize], core: &str| {
                let items_of = files.iter().flat_map(|&file| &games[file].items);
                items_of.into_iter().any(|&item| is_core(&items[item].core_name, core))
            };
            for files in &sharing {
                let is_own = |core: &str| {
                    sharing.len() == 1
                        || plays(files, core)
                            && sharing.iter().filter(|files| plays(files, core)).count() == 1
                };
                let first = files.iter().find(|&&file| games[file].is_here).unwrap_or(&files[0]);
                played.insert(*first, self.play(stem, sharing.len() > 1, is_own, notes));
            }
        }
        played
    }

    /// The log for all cores or the logs of every core together, whichever has more: the person
    /// can switch either on later than the other. When another game has a file of the same name,
    /// only logs of cores that play this one alone count.
    fn play(
        &self,
        stem: &str,
        shared: bool,
        is_own: impl Fn(&str) -> bool,
        notes: &mut Vec<Note>,
    ) -> Vec<(Field, String)> {
        let logs = &self.by_name[stem];
        let all = logs.iter().filter(|log| log.core.is_none() && !shared);
        let own: Vec<&Log> =
            logs.iter().filter(|log| log.core.as_deref().is_some_and(&is_own)).collect();
        if shared && own.is_empty() {
            let text = "Several games have this file name, and the log doesn't say which one was \
                        played. Its play time was left out.";
            notes.push(note("play-time-shared", &logs[0].path, text));
        }
        let sum = |a: Play, b: Play| (a.0 + b.0, a.1 + b.1, a.2.max(b.2));
        let all = all.map(read_log).fold(Play::default(), sum);
        let own = own.into_iter().map(read_log).fold(Play::default(), sum);
        let (seconds, count, last) = (all.0.max(own.0), all.1.max(own.1), all.2.max(own.2));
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

/// Zeros for a broken log.
fn read_log(log: &Log) -> Play {
    let log = read_file(&log.path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let log: Value = log.unwrap_or_default();
    let text = |key: &str| log.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let time: Vec<u64> = text("runtime")
        .split(':')
        .filter_map(|n| Some(u64::from(n.parse::<u32>().ok()?)))
        .collect();
    let seconds = match time[..] {
        [hours, minutes, seconds] => hours * 3600 + minutes * 60 + seconds,
        _ => 0,
    };
    let last = text("last_played").replacen(' ', "T", 1);
    let is_day = last.len() == 19 && !last.starts_with("0000");
    let last = if is_day { last } else { String::new() };
    (seconds, text("play_count").parse::<u32>().unwrap_or(0).into(), last)
}

/// Whether `Nintendo - SNES / SFC (Snes9x - Current)` of a playlist is the core whose logs are in
/// `Snes9x`. `Snes9x 2005` is another one.
fn is_core(display_name: &str, core: &str) -> bool {
    let (name, core) = (display_name.to_lowercase(), core.to_lowercase());
    let inner = name.strip_suffix(')').and_then(|name| Some(name.rsplit_once('(')?.1));
    let rest = inner.unwrap_or(&name).strip_prefix(&*core);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" - "))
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
