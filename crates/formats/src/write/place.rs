//! Fills the placeholders of a rule file for one game.

use crate::launchbox;
use crate::minui::{Launcher, folder_tag};
use crate::model::{ExportGame, Field, Moved};
use crate::paths::{file_name, file_stem};
use crate::playlist::thumbnail_name;
use crate::rules::{DiscLayout, MediaSlot, Target, Writer};
use crate::systems;

/// What the launcher lists for a game: the launched file, or the folder that stands for it.
pub(crate) struct Shown<'a> {
    /// Relative to the console folder.
    pub path: &'a str,
    /// Folders above it, with a trailing `/`.
    pub dir: &'a str,
    pub name: &'a str,
    /// File name for pictures, without its type.
    pub stem: &'a str,
    /// A folder with the discs of the game stands for it.
    pub is_folder: bool,
}

pub(crate) fn shown<'a>(target: &Target, entry: &'a str) -> Shown<'a> {
    let split = |path: &'a str| path.split_at(path.rfind('/').map_or(0, |at| at + 1));
    let (dir, name) = split(entry);
    let (above, folder) = split(dir.trim_end_matches('/'));
    if target.roms.discs == DiscLayout::OneFolder
        && let Some((game, _)) = entry.split_once('/')
    {
        // Pictures have the whole name, even of the folder `Voyage v1.1`.
        return Shown { path: game, dir: "", name: game, stem: game, is_folder: true };
    }
    let stands_for_game = match target.roms.discs {
        // `Voyage.m3u/Voyage.m3u`
        DiscLayout::FolderAsFile => folder == name,
        // `Voyage/Voyage.m3u`
        DiscLayout::OwnFolder => {
            [".m3u", ".cue"].iter().any(|kind| name.strip_suffix(kind) == Some(folder))
        }
        DiscLayout::Beside | DiscLayout::Hidden | DiscLayout::OneFolder => false,
    };
    let launcher = Launcher::of(&target.product);
    if !stands_for_game {
        return Shown { path: entry, dir, name, stem: launcher.stem(name), is_folder: false };
    }
    // The MinUI family takes the text before the last dot, even of the folder `Dr. Orbit`.
    // Cannoli goes by the playlist in it.
    let cuts = target.writer == Writer::Minui && launcher == Launcher::Minui;
    let stem = if cuts { file_stem(folder) } else { folder };
    Shown { path: dir.trim_end_matches('/'), dir: above, name: folder, stem, is_folder: true }
}

/// The file that starts a game which is a whole folder. An installed game of a console has a file
/// with a known name. Of programs, it is the one with the name of the folder, or the only one that
/// lies directly in it.
pub fn start_of<'a>(folder: &str, files: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let below = |path: &'a str| path.strip_prefix(folder)?.strip_prefix('/');
    let files: Vec<(&str, String)> =
        files.filter_map(|path| Some((path, below(path)?.to_lowercase()))).collect();
    let known = |name: &str| match name {
        "eboot.bin" | "usrdir/eboot.bin" | "ps3_game/usrdir/eboot.bin" => true,
        "default.xex" | "default.xbe" => true,
        name => name.starts_with("code/") && name.ends_with(".rpx"),
    };
    if let Some((path, _)) = files.iter().find(|(_, name)| known(name)) {
        return Some(path);
    }
    let is_program = |name: &str| {
        !name.contains('/')
            && ["exe", "com", "bat", "scummvm"].contains(&name.rsplit('.').next().unwrap_or(""))
    };
    let programs: Vec<_> = files.iter().filter(|(_, name)| is_program(name)).collect();
    let own = file_name(folder).to_lowercase();
    let named = programs.iter().find(|(_, name)| file_stem(name) == own);
    named.or(programs.first().filter(|_| programs.len() == 1)).map(|(path, _)| *path)
}

/// How a list names a game: its launched file, or the folder that stands for it, relative to the
/// console folder.
pub fn listed_as<'a>(target: &Target, entry: &'a str) -> &'a str {
    shown(target, entry).path
}

/// Where a list or another file for a game's console belongs, relative to the export root.
pub fn place(target: &Target, path: &str, game: &ExportGame) -> String {
    let stem = shown(target, &game.entry).stem;
    match path.strip_prefix(&target.roms.path) {
        Some(rest) => match &game.moved.games {
            // The files of a firmware in there are named after the folder itself.
            Some(moved) => {
                let name = file_name(moved);
                moved.clone() + &fill(target, rest, game, name, stem, "")
            }
            None => fill(target, path, game, &game.folder, stem, ""),
        },
        None => fill(target, path, game, outside_folder(target, game), stem, ""),
    }
}

/// Where a picture, video or document of a game belongs, relative to the export root.
///
/// `shared` means that another game in the same folder differs only in its file type. Where the
/// list names the pictures, both games then get a name that includes the type.
pub fn media_place(
    target: &Target,
    slot: &MediaSlot,
    game: &ExportGame,
    ext: &str,
    shared: bool,
) -> String {
    let shown = shown(target, &game.entry);
    let below_games = slot.path.strip_prefix(&target.roms.path);
    let by_tag =
        matches!(target.writer, Writer::Gamelist | Writer::Pegasus) && below_games.is_some();
    let stem = if shared && by_tag { shown.name } else { shown.stem };
    let Moved { games, pictures, slots } = &game.moved;
    let own = slots.iter().find(|(name, _)| *name == slot.name).map(|(_, folder)| folder);
    let (moved, path) = match (own.or(pictures.as_ref()), games, below_games) {
        (Some(moved), ..) => (moved.as_str(), &slot.path[slot.path.rfind('/').unwrap_or(0)..]),
        (None, Some(moved), Some(rest)) => (moved.as_str(), rest),
        _ => ("", slot.path.as_str()),
    };
    moved.to_string() + &fill(target, path, game, outside_folder(target, game), stem, ext)
}

/// A few launchers name the folders for lists and pictures differently from the games' folder.
fn outside_folder<'a>(target: &Target, game: &'a ExportGame) -> &'a str {
    systems::folders(&target.folders)
        .and_then(|set| set.for_system(&game.system))
        .filter(|row| row.name == game.folder)
        .map_or(&game.folder, |row| row.artwork)
}

fn fill(
    target: &Target,
    path: &str,
    game: &ExportGame,
    folder: &str,
    stem: &str,
    ext: &str,
) -> String {
    let mut parts = path.split('{');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, rest) = part.split_once('}').unwrap_or((part, ""));
        match name {
            "folder" => out += folder,
            "dir" => out += shown(target, &game.entry).dir,
            "stem" => out += stem,
            "file" => out += shown(target, &game.entry).name,
            "ext" => out += ext,
            "title" => out += &picture_title(target, game),
            "libretro" => out += &database(game),
            "catalogue" => out += catalogue(target, game),
            "tag" => out += folder_tag(&game.folder).1,
            // The rule files are checked for other names when they are read.
            _ => {}
        }
        out += rest;
    }
    out
}

fn picture_title(target: &Target, game: &ExportGame) -> String {
    if let Some(name) = &game.picture_name {
        return name.clone();
    }
    let title = game.fields.get(&Field::Title).filter(|title| !title.is_empty());
    let title = title.map_or(shown(target, &game.entry).stem, String::as_str);
    match target.product.as_str() {
        // Ludo keeps `"` in the name.
        "ludo" => title.split('"').map(thumbnail_name).collect::<Vec<_>>().join("\""),
        "launchbox" => launchbox::file_name(title),
        "steam-rom-manager" => crate::steam_srm::title_of(game),
        _ => thumbnail_name(title),
    }
}

/// The console's name in RetroArch. One without a database gets a playlist under its full name.
pub(crate) fn database(game: &ExportGame) -> String {
    match systems::get(&game.system) {
        Some(system) => match system.libretro_db.first() {
            Some(name) => name.to_string(),
            None => thumbnail_name(system.name),
        },
        None => game.folder.clone(),
    }
}

/// muOS has a catalogue folder for every console it knows.
fn catalogue<'a>(target: &Target, game: &'a ExportGame) -> &'a str {
    systems::folders(&target.folders)
        .and_then(|set| set.for_system(&game.system))
        .map(|row| row.catalogue)
        .filter(|name| !name.is_empty())
        .unwrap_or(&game.folder)
}
