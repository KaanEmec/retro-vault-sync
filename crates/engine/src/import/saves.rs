//! Saved games: which files they are, and where a source keeps them. `crate::saves` copies them
//! into the vault.

use super::plan::Choices;
use super::source::Source;
use crate::Result;
use crate::progress::Progress;
use crate::saves::{Backup, Candidate, GameName, Names};
use crate::scan::scan;
use crate::vault::Vault;
use formats::detect::Found;
use formats::model::Note;
use formats::paths::{extension, file_name, parent, slashed};
use formats::rules;
use std::collections::HashMap;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

const PS1_CARD: u64 = 131_072;

/// Folders that emulators and launchers use for nothing else, in lower case.
pub(crate) const FOLDERS: &[&str] = &[
    "saves",
    "save",
    "savefiles",
    "savestates",
    "states",
    "savedata",
    "memcards",
    "memorycards",
    "memory cards",
    "saves_ra",
    "states_ra",
    "save_nds",
    ".savestates",
];

/// Folders of save states alone, in lower case.
const STATE_FOLDERS: &[&str] = &["savestates", "states", "states_ra", ".savestates"];

/// File types of save states that have no slot number.
const STATE_TYPES: &[&str] = &["savestate", "p2s", "ppst"];

/// Whether a file of a games folder is a saved game, by its type, its place or its size.
/// `path` is relative to the source, with `/`.
pub(crate) fn is_save(path: &str, size: u64) -> bool {
    let path = path.to_lowercase();
    if parent(&path).split('/').any(|folder| FOLDERS.contains(&folder)) {
        return true;
    }
    let name = file_name(&path);
    let is_state = has_slot(name);
    match extension(&path).as_str() {
        "srm" | "sav" | "dsv" | "eep" | "sra" | "fla" | "mpk" | "rtc" | "brm" | "bkr" | "bcr"
        | "smpc" | "gci" | "gcs" | "nvmem" | "eeprom" | "dci" | "vmi" | "vms" | "savestate"
        | "p2s" | "ppst" | "mcs" | "psv" => true,
        // Raw PlayStation cards, and the ones with the header of a cheat tool.
        "mcr" | "mcd" | "mc" | "ps" | "psm" | "ddf" => size == PS1_CARD,
        "gme" => size == PS1_CARD + 0xF40,
        "mem" | "vgs" => size == PS1_CARD + 64,
        // A PlayStation 2 card is a file or a folder with this ending.
        "ps2" => true,
        "raw" => name.starts_with("memorycard"),
        // `ABCD-12345_vmu_save_A1.bin` and `ABCD-12345.A1.bin` of Flycast.
        "bin" if size == PS1_CARD => name.contains("vmu_save") || has_vmu_slot(name),
        _ => is_state,
    }
}

/// `Voyage.state3`, `Voyage.state.auto`, `Voyage.ss0`: numbered slots.
fn has_slot(name: &str) -> bool {
    name.split('.').skip(1).any(|part| {
        matches!(part.trim_end_matches(|c: char| c.is_ascii_digit()), "state" | "ss" | "st")
            && (part.starts_with("state") || part.ends_with(|c: char| c.is_ascii_digit()))
    })
}

/// Whether a saved game is a save state rather than battery memory or a memory card, by its
/// place or its name. `path` is relative, with `/`.
pub(crate) fn is_state(path: &str) -> bool {
    let path = path.to_lowercase();
    parent(&path).split('/').any(|folder| STATE_FOLDERS.contains(&folder))
        || has_slot(file_name(&path))
        || STATE_TYPES.contains(&extension(&path).as_str())
}

fn has_vmu_slot(name: &str) -> bool {
    let slot = name.trim_end_matches(".bin").rsplit_once('.').map(|(_, slot)| slot.as_bytes());
    matches!(slot, Some([b'a'..=b'd', b'1' | b'2']))
}

/// Saves outside the games' folders, in the places the rules name for the launcher, with what
/// couldn't be read there and links that lead out of them.
pub(super) fn in_own_folders(
    found: &Found,
    progress: &dyn Progress,
) -> Result<(Vec<PathBuf>, Vec<Note>)> {
    let mut folders: Vec<PathBuf> = rules::all()
        .iter()
        .filter(|target| target.product == found.product)
        .flat_map(|target| &target.saves)
        // In a games folder saves lie beside the games, and the scan has seen them.
        .filter(|folder| !folder.contains('{'))
        .map(|folder| found.root.join(folder))
        .filter(|folder| folder.is_dir())
        .collect();
    folders.sort();
    folders.dedup();
    let (mut saves, mut notes) = (Vec::new(), Vec::new());
    for folder in folders {
        let scan = scan(&folder, progress)?;
        // The MinUI family keeps its states among its own lists and logs.
        let is_mixed = folder.ends_with(".userdata");
        let files = scan.files.iter().filter(|file| !is_mixed || is_save(&file.path, file.size));
        saves.extend(files.map(|file| scan.full_path(&file.path)));
        let is_loss = |note: &Note| matches!(note.code.as_str(), "unreadable" | "link-outside");
        notes.extend(scan.notes.into_iter().filter(is_loss));
    }
    Ok((saves, notes))
}

/// Where a save lies below the source, with `/`. The whole path of one outside it, such as in a
/// folder of games that the launcher's settings name.
pub(super) fn below(root: &Path, save: &Path) -> String {
    let below = save.strip_prefix(root).ok().and_then(slashed);
    below.unwrap_or_else(|| save.to_string_lossy().replace(MAIN_SEPARATOR, "/"))
}

/// The names of the games that the import brought, or that the vault had from it, which the
/// saves of the source are named after.
pub(super) fn names(source: &Source, entries: &HashMap<String, i64>, choices: &Choices) -> Names {
    let mut names = Names::default();
    for game in &source.games {
        let group = &source.groups[game.group];
        let (Some(&release), (_, Some(system))) = (entries.get(game.key()), choices.of(group))
        else {
            continue;
        };
        let folder = file_name(&group.folder).to_lowercase();
        let mut hints = vec![system.to_string(), folder.clone()];
        if let Some((_, tag)) = folder.trim_end_matches(')').rsplit_once('(') {
            hints.push(tag.to_string());
        }
        let name = file_name(&game.name).to_string();
        names.add(GameName { release, system: system.to_string(), name, hints, current: true });
    }
    names
}

/// Copies the saves of the source into the vault, as one backup. Nothing at the source changes.
pub(super) fn back_up(
    vault: &Vault,
    source: &Source,
    source_id: i64,
    names: Names,
    states: bool,
    progress: &dyn Progress,
) -> Result<Backup> {
    let root = PathBuf::from(source.root());
    let candidates: Vec<Candidate> = source
        .saves
        .iter()
        .map(|path| {
            let below = below(&root, path);
            Candidate { path: path.clone(), shown: below.clone(), below }
        })
        .collect();
    let place = root.file_name().map(|name| name.to_string_lossy().into_owned());
    let product = &source.library.product;
    let product = formats::detect::product_name(product).unwrap_or(product);
    let came_from = match place {
        Some(place) if !place.is_empty() => format!("{place} · {product}"),
        _ => product.to_string(),
    };
    let origin = format!("source:{source_id}");
    let room = crate::drive::drive_of(vault.root()).ok().and_then(|drive| drive.space);
    let names = |_| Ok(names);
    crate::saves::back_up(vault, &origin, &came_from, &candidates, names, states, room, progress)
}
