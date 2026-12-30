//! Saved games. They are counted and named, and never copied.

use crate::progress::Progress;
use crate::scan::{extension, file_name, scan};
use crate::{Error, Result};
use formats::detect::Found;
use formats::rules;
use std::path::PathBuf;

const PS1_CARD: u64 = 131_072;

/// Folders that emulators and launchers use for nothing else, in lower case.
const FOLDERS: &[&str] = &[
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

/// Whether a file of a games folder is a saved game, by its type, its place or its size.
/// `path` is relative to the source, with `/`.
pub(super) fn is_save(path: &str, size: u64) -> bool {
    let path = path.to_lowercase();
    let folders = path.rsplit_once('/').map_or("", |(folders, _)| folders);
    if folders.split('/').any(|folder| FOLDERS.contains(&folder)) {
        return true;
    }
    let name = file_name(&path);
    // `Voyage.state3`, `Voyage.state.auto`, `Voyage.ss0`: numbered slots.
    let is_state = name.split('.').skip(1).any(|part| {
        matches!(part.trim_end_matches(|c: char| c.is_ascii_digit()), "state" | "ss" | "st")
            && (part.starts_with("state") || part.ends_with(|c: char| c.is_ascii_digit()))
    });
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

fn has_vmu_slot(name: &str) -> bool {
    let slot = name.trim_end_matches(".bin").rsplit_once('.').map(|(_, slot)| slot.as_bytes());
    matches!(slot, Some([b'a'..=b'd', b'1' | b'2']))
}

/// Saves outside the games' folders, in the places the rules name for the launcher.
pub(super) fn in_own_folders(found: &Found, progress: &dyn Progress) -> Result<Vec<PathBuf>> {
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
    let mut saves = Vec::new();
    for folder in folders {
        let scan = scan(&folder, progress)?;
        if !scan.complete {
            return Err(Error::Cancelled);
        }
        // The MinUI family keeps its states among its own lists and logs.
        let is_mixed = folder.ends_with(".userdata");
        let files = scan.files.iter().filter(|file| !is_mixed || is_save(&file.path, file.size));
        saves.extend(files.map(|file| scan.full_path(&file.path)));
    }
    Ok(saves)
}
