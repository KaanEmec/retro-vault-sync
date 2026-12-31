//! What only Recalbox keeps beside its lists: `gamelist-userdata.ini`, `.recalbox.conf` files for
//! folders and single games, and the version that last started from the share.

use super::super::{note, read_file};
use super::choices::KEPT;
use super::files::Files;
use crate::gamelist::{self, Dialect, List};
use crate::model::{Field, SourceEntry, SourceLibrary};
use std::collections::HashMap;
use std::path::Path;

/// Tags that Recalbox writes from 10.1 on. `map` comes from `maps`.
const SINCE_10_1: [&str; 5] = ["box", "logo", "manual", "map", "tips"];

/// Adds the user data beside the list, which wins over it, and gives checksums one form. What the
/// list shows about the version goes into `library.version` when the share names none.
pub(super) fn list(list: &mut List, system: &Path, files: &mut Files, library: &mut SourceLibrary) {
    let ini = files.find(system, "gamelist-userdata.ini").filter(|path| path.is_file());
    if let Some(path) = &ini {
        match read_file(path) {
            Ok(bytes) => {
                let data = gamelist::read_user_data(&bytes);
                gamelist::with_user_data(list, &data, Dialect::of("recalbox"));
            }
            Err(problem) => library.notes.push(note("broken-list", path, problem)),
        }
    }
    for entry in &mut list.entries {
        checksums(&mut entry.extra);
    }
    let tags = list.entries.iter().flat_map(|entry| &entry.media);
    let newer = tags.clone().any(|(tag, _)| SINCE_10_1.contains(&tag.as_str()));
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
/// win over the lists, as in `EmulatorManager.cpp`.
pub(super) fn overrides(
    system: &Path,
    name: &str,
    file: &str,
    files: &mut Files,
    game: &mut SourceEntry,
) {
    let mut chain = vec![files.find(system, ".recalbox.conf")];
    let mut folder = system.to_path_buf();
    let parts: Vec<&str> = file.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        folder.push(part);
        chain.push(files.find(&folder, ".recalbox.conf"));
    }
    chain.push(files.find(system, &format!("{file}.recalbox.conf")));
    let (mut own, mut global) = (HashMap::new(), HashMap::new());
    for path in chain.into_iter().flatten().filter(|path| path.is_file()) {
        let bytes = read_file(&path).unwrap_or_default();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once('=').filter(|_| !line.starts_with(['#', ';']))
            else {
                continue;
            };
            let Some((scope, option)) = key.trim().split_once('.') else { continue };
            let (Some(option), value) = (KEPT.iter().find(|kept| **kept == option), value.trim())
            else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            match scope {
                "global" => global.insert(*option, value.to_string()),
                _ if scope == name => own.insert(*option, value.to_string()),
                _ => None,
            };
        }
    }
    for option in KEPT {
        let Some(value) = own.get(option).or(global.get(option)) else { continue };
        match option {
            "emulator" => game.fields.insert(Field::Emulator, value.clone()),
            "core" => game.fields.insert(Field::Core, value.clone()),
            _ => {
                game.extra.retain(|(other, _)| other != option);
                game.extra.push((option.to_string(), value.clone()));
                None
            }
        };
    }
}
