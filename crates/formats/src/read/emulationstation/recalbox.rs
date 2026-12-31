//! What only Recalbox keeps beside its lists: `gamelist-userdata.ini`, `.recalbox.conf` files for
//! folders and single games, and the version that last started from the share.

use super::super::{note, read_file};
use super::files::Files;
use super::layout::Layout;
use super::systems_found::Found;
use crate::gamelist::{self, Dialect, List};
use crate::model::{Field, Note, SourceEntry, SourceLibrary};
use crate::systems::FolderSet;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Tags that Recalbox writes from 10.1 on and no other program or scraper does. `logo`, `manual`
/// and a plain `map` are in lists of others too.
const SINCE_10_1: [&str; 3] = ["box", "maps", "tips"];

/// What `Emulator.py` reads of a game's settings, without paths, commands, names and passwords.
const OPTIONS: [&str; 23] = [
    "emulator",
    "core",
    "ratio",
    "videomode",
    "shaders",
    "shaderset",
    "smooth",
    "rewind",
    "autosave",
    "integerscale",
    "hdmode",
    "widescreenmode",
    "showfps",
    "vulkandriver",
    "quitpresstwice",
    "recalboxoverlays",
    "runahead",
    "reducelatency",
    "rumble",
    "forcefeedback",
    "autoblitter",
    "crthandheldformat",
    "translate",
];

const LEFT_OUT: &str = "settings-left-out";
const USER_DATA: &str = "gamelist-userdata.ini";

/// The `name` in the console's `system.ini`, which its settings use. The folder of a port has the
/// title of the game.
pub(super) fn name_of(folder: &str, is_port: bool) -> String {
    let name = folder.to_ascii_lowercase();
    if !is_port {
        return if name == "pc66" { "pc6001".into() } else { name };
    }
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    if name == "jazzjackrabbit2" { "jazz2".into() } else { name }
}

/// Without a list Recalbox drops the user data beside it, so nobody sees it there either.
pub(super) fn without_list(system: &Path, files: &mut Files, library: &mut SourceLibrary) {
    let Some(path) = files.find(system, USER_DATA).filter(|path| path.is_file()) else { return };
    if !gamelist::read_user_data(&read_file(&path).unwrap_or_default()).games.is_empty() {
        let text = "This folder has no gamelist.xml, so its favorites and play counts have no \
                    effect in Recalbox. They aren't read.";
        library.notes.push(note("user-data-left-out", &path, text));
    }
}

/// Whether the share last started a version that has no file for user data.
fn is_before_10(version: Option<&str>) -> bool {
    let major = version.and_then(|version| version.split('.').next()?.parse::<u32>().ok());
    major.is_some_and(|major| major < 10)
}

/// Adds the user data beside the list, which wins over it, and gives checksums one form. What the
/// list shows about the version goes into `library.version` when the share names none.
pub(super) fn list(list: &mut List, system: &Path, files: &mut Files, library: &mut SourceLibrary) {
    let folder = system.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    for entry in &mut list.entries {
        entry.file = gamelist::below_folder(&entry.file, folder).to_string();
    }
    let ini = files.find(system, USER_DATA).filter(|path| path.is_file());
    if let Some(path) = &ini {
        let mut left_out = |text: String| {
            library.notes.push(note("user-data-left-out", path, text));
        };
        match read_file(path) {
            Ok(bytes) if is_before_10(library.version.as_deref()) => {
                if !bytes.trim_ascii().is_empty() {
                    left_out("The version of Recalbox on this drive doesn't use this file.".into());
                }
            }
            Ok(bytes) => {
                let data = gamelist::read_user_data(&bytes);
                if data.unreadable > 0 {
                    left_out(format!("Lines that can't be read as UTF-8: {}.", data.unreadable));
                }
                let listed: HashSet<&str> = list.entries.iter().map(|e| &*e.file).collect();
                let games = data.games.keys().map(String::as_str);
                let mut others: Vec<&str> = games.filter(|g| !listed.contains(g)).collect();
                if !others.is_empty() {
                    others.sort_unstable();
                    let text = "The list doesn't name these games, so Recalbox ignores what this \
                                file says about them:";
                    left_out(format!("{text} {}.", others.join(", ")));
                }
                gamelist::with_user_data(list, &data, Dialect::of("recalbox"));
            }
            Err(problem) => library.notes.push(note("broken-list", path, problem)),
        }
    }
    for entry in &mut list.entries {
        checksums(&mut entry.extra);
    }
    // `maps` holds elements, so it is among the extras.
    let mut tags = list.entries.iter().flat_map(|entry| entry.media.iter().chain(&entry.extra));
    let newer = tags.any(|(tag, _)| SINCE_10_1.contains(&tag.as_str()));
    let version = &mut library.version;
    if newer && !version.as_deref().is_some_and(named) {
        *version = Some("10.1 or later".into());
    } else if ini.is_some() && version.is_none() {
        *version = Some("10 or later".into());
    }
}

/// A version that settles which rules fit: one from the share, or one the lists show.
fn named(version: &str) -> bool {
    version.starts_with(|c: char| c.is_ascii_digit()) && !version.contains(' ')
}

/// The person chooses the version when neither the share nor the lists tell it.
pub(super) fn ask_for_version(root: &Path, library: &mut SourceLibrary) {
    if library.version.as_deref().is_some_and(|v| named(v) || v == "10.1 or later") {
        return;
    }
    let text = "The drive doesn't say which version of Recalbox it comes from. Its games, details \
                and artwork are read the same way for each version. Choose the version when you \
                export to it.";
    library.notes.push(note("version-unknown", root, text));
}

/// `hash` is a CRC32 in capitals, `0` when none is known. It becomes `crc32` as in Batocera's lists.
fn checksums(extra: &mut Vec<(String, String)>) {
    extra.retain_mut(|(name, value)| match name.as_str() {
        "hash" => match u32::from_str_radix(value.trim(), 16) {
            Ok(0) => false,
            Ok(crc) => {
                (*name, *value) = ("crc32".into(), format!("{crc:08x}"));
                true
            }
            Err(_) => true,
        },
        "md5" => {
            *value = value.trim().to_ascii_lowercase();
            !value.is_empty()
        }
        _ => true,
    });
}

/// `.recalbox.conf` in each folder from the system folder to the game's, then
/// `<file>.recalbox.conf`. A deeper file wins, and `psx.ratio` wins over `global.ratio`. They also
/// win over the lists, as in `EmulatorManager.cpp`, except for the ratio, which `GameRunner.cpp`
/// takes from the game first. Files above the system folder count too, but not for the emulator:
/// only `configOverriding.py` starts at the root.
pub(super) fn overrides(
    layout: &Layout,
    found: &Found,
    file: &str,
    files: &mut Files,
    game: &mut SourceEntry,
    library: &mut SourceLibrary,
) {
    let (system, name) = (found.path.as_path(), found.name.as_str());
    let above = system.ancestors().skip(1).take_while(|folder| folder.starts_with(&layout.home));
    let mut chain: Vec<_> = above.map(|folder| files.find(folder, ".recalbox.conf")).collect();
    chain.reverse();
    let only_options = chain.len();
    chain.push(files.find(system, ".recalbox.conf"));
    let mut folder = system.to_path_buf();
    let parts: Vec<&str> = file.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        folder.push(part);
        chain.push(files.find(&folder, ".recalbox.conf"));
    }
    chain.push(files.find(system, &format!("{file}.recalbox.conf")));
    let (mut own, mut global) = (HashMap::new(), HashMap::new());
    for (level, path) in chain.into_iter().enumerate() {
        let Some(path) = path.filter(|path| path.is_file()) else { continue };
        let mut left_out = Vec::new();
        let bytes = read_file(&path).unwrap_or_default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with(['#', ';']))
            else {
                continue;
            };
            let Some((scope, option)) = key.trim().split_once('.') else { continue };
            let value = value.trim();
            if value.is_empty() || scope != "global" && scope != name {
                continue;
            }
            let Some(option) = OPTIONS.iter().find(|kept| **kept == option) else {
                left_out.push(option.to_string());
                continue;
            };
            if level < only_options && matches!(*option, "emulator" | "core") {
                continue;
            }
            match scope {
                "global" => global.insert(*option, value.to_string()),
                _ => own.insert(*option, value.to_string()),
            };
        }
        // A folder's file is read for each of its games.
        let is_noted = |note: &Note| note.code == LEFT_OUT && note.path.as_ref() == Some(&path);
        if !left_out.is_empty() && !library.notes.iter().any(is_noted) {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into());
            let text = format!("{name} has settings that aren't kept: {}.", left_out.join(", "));
            library.notes.push(note(LEFT_OUT, &path, text));
        }
    }
    let chosen = |option| own.get(option).or(global.get(option)).cloned();
    let pair = match (chosen("emulator"), chosen("core")) {
        (Some(emulator), Some(core)) => Some((emulator, core)),
        (None, None) => None,
        (emulator, core) => {
            let folder = system.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            let wanted = emulator.as_deref().or(core.as_deref()).unwrap_or_default();
            let whole = guess(layout.folders, folder, emulator.as_deref(), core.as_deref());
            if whole.is_none() {
                let text = format!(
                    "The settings files name only {wanted:?}. The emulator and core that belong \
                     to it aren't known, so it isn't taken over."
                );
                library.notes.push(note(LEFT_OUT, &game.path, text));
            }
            whole
        }
    };
    if let Some((emulator, core)) = pair {
        game.fields.extend([(Field::Emulator, emulator), (Field::Core, core)]);
    }
    let has_ratio =
        |(name, value): &(String, String)| name == "ratio" && !matches!(value.trim(), "" | "auto");
    let has_ratio = game.extra.iter().any(has_ratio);
    for option in OPTIONS {
        if matches!(option, "emulator" | "core") || option == "ratio" && has_ratio {
            continue;
        }
        if let Some(value) = chosen(option) {
            game.extra.retain(|(other, _)| other != option);
            game.extra.push((option.to_string(), value));
        }
    }
}

/// The files choose an emulator and core of their own, never one half with the other of the list.
/// `GuessEmulatorAndCore` takes the only core of an emulator, or the last emulator with a core.
fn guess(
    folders: Option<&FolderSet>,
    folder: &str,
    emulator: Option<&str>,
    core: Option<&str>,
) -> Option<(String, String)> {
    let row = folders?.iter().find(|row| row.name.eq_ignore_ascii_case(folder))?;
    // An emulator with a single core of the same name is listed without it.
    let pairs = row.emulators.iter().map(|pair| pair.split_once('/').unwrap_or((pair, pair)));
    let mut fitting = pairs.filter(|(name, own)| {
        emulator.is_none_or(|emulator| emulator == *name) && core.is_none_or(|core| core == *own)
    });
    let last = fitting.next_back()?;
    if core.is_none() && fitting.next().is_some() {
        return None;
    }
    Some((last.0.into(), last.1.into()))
}
