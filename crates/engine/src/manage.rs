//! Removes games and moves them to another system. Each is done completely or not at all.
//!
//! Files move first and the catalog changes last. Until then the catalog holds a journal of
//! the moves, so that an error, or the next start after a crash, can put the files back.

use crate::catalog::files::{FileKind, StoredFile};
use crate::catalog::manage::UsedFile;
use crate::catalog::operations::OperationState;
use crate::catalog::undo::ImportChanges;
use crate::copy::{Present, free_place};
use crate::durable;
use crate::error::IoPath;
use crate::vault::{FILE_FOLDERS, Vault};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Key of the journal in the catalog's `meta` table.
const JOURNAL: &str = "file_moves";

/// Two of these at once would read each other's journal.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, Serialize, Deserialize)]
struct Journal {
    /// Place in the vault before and after.
    moves: Vec<(String, String)>,
    /// Set when games are being removed.
    removal: Option<Removing>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Removing {
    games: Vec<i64>,
    /// Folder in the vault that goes to the bin as a whole.
    folder: String,
    /// The files that leave the catalog. `None` for those that only these games use.
    #[serde(default)]
    files: Option<Vec<i64>>,
    /// The import that is taken back together with the games it added.
    #[serde(default)]
    import: Option<i64>,
    /// Copies of saves that leave the vault, by a backup that is taken back or by their ids.
    #[serde(default)]
    saves: Option<SavesGone>,
    /// Questions about artwork without a game, whose files the person deletes.
    #[serde(default)]
    artwork: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
enum SavesGone {
    Backup(i64),
    Copies(Vec<i64>),
}

/// What removing games means for the files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Removal {
    pub games: u64,
    /// Files that only these games use. They go to the computer's bin.
    pub files: u64,
    pub bytes: u64,
    /// Files that something else uses too. They stay.
    pub shared_files: u64,
}

pub fn preview_removal(vault: &Vault, games: &[i64]) -> Result<Removal> {
    vault.catalog.read(|| {
        let (shared, own): (Vec<_>, Vec<_>) =
            vault.catalog.files_of(games)?.into_iter().partition(|used| used.elsewhere);
        Ok(Removal {
            games: vault.catalog.systems_of(games)?.len() as u64,
            files: own.len() as u64,
            bytes: own.iter().map(|used| used.file.size).sum(),
            shared_files: shared.len() as u64,
        })
    })
}

/// Removes games. Their files go to the computer's bin in one folder, unless something else
/// uses them. If there is no bin, as on some network drives, nothing is removed.
pub fn remove(vault: &Vault, games: &[i64]) -> Result<()> {
    let _one = start(vault)?;
    let folder = format!("Removed games {}", vault.catalog.time_for_name(0)?);
    let mut moves = Vec::new();
    for used in vault.catalog.files_of(games)?.into_iter().filter(|used| !used.elsewhere) {
        if vault.resolve(&used.file.path)?.exists() {
            let to = format!("{folder}/{}", used.file.path);
            moves.push((used.file.path, to));
        }
    }
    let removal = Removing { games: games.to_vec(), folder, ..Removing::default() };
    remove_with(vault, moves, removal)
}

/// What deleting the files of these questions means. Only open questions about artwork without a
/// game count.
pub fn preview_artwork(vault: &Vault, questions: &[i64]) -> Result<Removal> {
    vault.catalog.read(|| {
        let (asked, files) = vault.catalog.artwork_of(questions)?;
        Ok(Removal {
            games: 0,
            files: files.len() as u64,
            bytes: files.iter().map(|file| file.size).sum(),
            shared_files: (asked.len() - files.len()) as u64,
        })
    })
}

/// Deletes artwork without a game. The files go to the computer's bin unless something else uses
/// them, and no import asks about the same bytes again.
pub fn remove_artwork(vault: &Vault, questions: &[i64]) -> Result<()> {
    let _one = start(vault)?;
    let (artwork, files) = vault.catalog.artwork_of(questions)?;
    if artwork.is_empty() {
        return Ok(());
    }
    remove_files(vault, &files, "Deleted artwork", Removing { artwork, ..Removing::default() })
}

/// Takes back the last import: removes the games it added, brings back every detail and main
/// picture from before, and puts the files that nothing uses then into the computer's bin.
/// Without a bin nothing changes.
pub(crate) fn undo_import(vault: &Vault, operation: i64, games: &[i64]) -> Result<()> {
    let _one = start(vault)?;
    let changes = vault.catalog.import_changes(operation)?.unwrap_or_default();
    let files = vault.catalog.unused_after_undo(&changes, games)?;
    let removal =
        Removing { games: games.to_vec(), import: Some(operation), ..Removing::default() };
    remove_files(vault, &files, "Undone import", removal)
}

/// Puts the files that a lookup brought, of `files`, and that nothing uses after its Undo, into
/// the computer's bin. Without a bin they stay in the vault, unused.
pub(crate) fn remove_unused(vault: &Vault, files: &[i64]) -> Result<()> {
    let _one = start(vault)?;
    let brought = ImportChanges { added_files: files.to_vec(), ..ImportChanges::default() };
    let unused = vault.catalog.unused_after_undo(&brought, &[])?;
    if unused.is_empty() {
        return Ok(());
    }
    remove_files(vault, &unused, "Undone lookup", Removing::default())
}

/// Puts the files of pictures that the person removed, and that nothing else uses, into the
/// computer's bin, as the vault closes (D-119). Undo of a removal ends here. Without a bin the
/// files stay until the next time.
pub fn bin_removed_media(vault: &Vault) -> Result<()> {
    if !vault.catalog.removed_files()?.is_empty() {
        let _one = start(vault)?;
        let files = vault.catalog.removed_files()?;
        remove_files(vault, &files, "Removed pictures", Removing::default())?;
    }
    vault.catalog.forget_removals()
}

/// Carries out `removal` with these files, which go to the computer's bin in a folder of this
/// name and the time.
fn remove_files(vault: &Vault, files: &[StoredFile], name: &str, removal: Removing) -> Result<()> {
    let folder = format!("{name} {}", vault.catalog.time_for_name(0)?);
    let mut moves = Vec::new();
    for file in files {
        if vault.resolve(&file.path)?.exists() {
            moves.push((file.path.clone(), format!("{folder}/{}", file.path)));
        }
    }
    let files = Some(files.iter().map(|file| file.id).collect());
    remove_with(vault, moves, Removing { folder, files, ..removal })
}

fn remove_with(vault: &Vault, moves: Vec<(String, String)>, removal: Removing) -> Result<()> {
    let staged = vault.resolve(&removal.folder)?;
    let has_files = !moves.is_empty();
    let journal = Journal { moves, removal: Some(removal) };
    carry_out(vault, &journal, || {
        journal.removal.as_ref().map_or(Ok(()), |removal| forget(vault, removal))?;
        // Last, because it is the one step that can't be taken back here.
        let binned = if has_files { (vault.bin)(&staged) } else { Ok(()) };
        binned.map_err(|e| {
            let text = "nothing was removed, because the files can't go to the bin";
            Error::Refused(format!("{text}: {e}"))
        })
    })
}

/// Takes back a backup of saves: the copies that it added leave the vault, their files to the
/// computer's bin unless something else uses them. Only the latest backup can be taken back.
pub fn undo_backup(vault: &Vault, backup: i64) -> Result<()> {
    let _one = start(vault)?;
    if vault.catalog.last_backup()? != Some(backup) {
        return Err(Error::Refused("a later backup of saves came after this one".into()));
    }
    vault.catalog.check_undo_backup(backup)?;
    let (_, files) = vault.catalog.backup_files(backup)?;
    let folder = format!("Undone backup {}", vault.catalog.time_for_name(0)?);
    remove_saves(vault, files, folder, SavesGone::Backup(backup))
}

/// Removes copies of saves that the person no longer wants. Their files go to the computer's
/// bin unless something else uses them.
pub fn remove_save_copies(vault: &Vault, copies: &[i64]) -> Result<()> {
    let _one = start(vault)?;
    let files = vault.catalog.files_only_of(copies)?;
    let folder = format!("Removed saves {}", vault.catalog.time_for_name(0)?);
    remove_saves(vault, files, folder, SavesGone::Copies(copies.to_vec()))
}

fn remove_saves(
    vault: &Vault,
    files: Vec<StoredFile>,
    folder: String,
    gone: SavesGone,
) -> Result<()> {
    let mut moves = Vec::new();
    for file in &files {
        if vault.resolve(&file.path)?.exists() {
            moves.push((file.path.clone(), format!("{folder}/{}", file.path)));
        }
    }
    let files = Some(files.iter().map(|file| file.id).collect());
    let removal = Removing { folder, files, saves: Some(gone), ..Removing::default() };
    remove_with(vault, moves, removal)
}

/// Takes the games and their files out of the catalog, and an import's changes back.
fn forget(vault: &Vault, removal: &Removing) -> Result<()> {
    if let Some(gone) = &removal.saves {
        let files = removal.files.as_deref().unwrap_or_default();
        return match gone {
            SavesGone::Backup(backup) => vault.catalog.undo_backup(*backup, files),
            SavesGone::Copies(copies) => vault.catalog.remove_copies(copies, files),
        };
    }
    if !removal.artwork.is_empty() {
        let files = removal.files.as_deref().unwrap_or_default();
        return vault.catalog.remove_artwork(&removal.artwork, files);
    }
    if let Some(operation) = removal.import {
        vault.catalog.undo_import_changes(operation)?;
        // In the same transaction, so that the report never says otherwise.
        vault.catalog.set_meta(&crate::import::undo::undone(operation), "true")?;
    }
    let files = match &removal.files {
        Some(files) => files.clone(),
        None => {
            let files = vault.catalog.files_of(&removal.games)?;
            files.iter().filter(|f| !f.elsewhere).map(|f| f.file.id).collect()
        }
    };
    vault.catalog.remove(&removal.games, &files)
}

/// Moves games to another system, with the files that nothing else uses. Ids, edits, covers
/// and links stay.
pub fn change_system(vault: &Vault, games: &[i64], system: &str) -> Result<()> {
    if formats::systems::get(system).is_none() {
        return Err(Error::Invalid(format!("unknown system {system:?}")));
    }
    let _one = start(vault)?;
    let mut changed = vault.catalog.systems_of(games)?;
    changed.retain(|_, now| now != system);
    changed.values_mut().for_each(|now| *now = system.to_string());
    let games: Vec<i64> = changed.keys().copied().collect();
    let moves = plan_moves(vault, &changed)?;
    carry_out(vault, &Journal { moves, removal: None }, || vault.catalog.set_system(&games, system))
}

/// Takes back the person's last change, whatever it was. `change` is `Change::id`.
pub fn undo(vault: &Vault, change: i64) -> Result<()> {
    let _one = start(vault)?;
    let moves = plan_moves(vault, &vault.catalog.systems_before(change)?)?;
    carry_out(vault, &Journal { moves, removal: None }, || vault.catalog.undo(change))
}

fn start(vault: &Vault) -> Result<impl Drop> {
    let one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    vault.check_present()?;
    // A copy that runs may rely on any file of the vault.
    if vault.catalog.operations()?.iter().any(|o| o.state == OperationState::Running) {
        return Err(Error::Refused("wait until the running import or export has ended".into()));
    }
    recover(vault)?;
    Ok(one)
}

/// Where the files go when each game gets the system named for it. Files without a system in
/// their path, missing files and files of others stay where they are.
fn plan_moves(vault: &Vault, systems: &BTreeMap<i64, String>) -> Result<Vec<(String, String)>> {
    let games: Vec<i64> = systems.keys().copied().collect();
    let mut places = Places::default();
    let mut moves = Vec::new();
    for UsedFile { file, releases, elsewhere } in vault.catalog.files_of(&games)? {
        let system = &systems[&releases[0]];
        let agreed = releases.iter().all(|release| &systems[release] == system);
        let movable = matches!(file.kind, FileKind::Rom | FileKind::Media);
        if elsewhere || !agreed || !movable || !vault.resolve(&file.path)?.exists() {
            continue;
        }
        if let Some(to) = places.for_system(vault, &file.path, system)? {
            moves.push((file.path, to));
        }
    }
    Ok(moves)
}

/// New places that were given out. The folder of a game keeps its files together, also when
/// it needs another name.
#[derive(Default)]
struct Places {
    /// Old to new path of a game's folder or single file.
    by_old: HashMap<String, String>,
    taken: HashSet<String>,
    present: Present,
}

impl Places {
    /// `None` when the file already lies with the system, or in no system's folder.
    fn for_system(&mut self, vault: &Vault, path: &str, system: &str) -> Result<Option<String>> {
        let parts: Vec<&str> = path.split('/').collect();
        // `roms/<system>/<game>` and `media/<system>/<kind>/<game>`
        let game_at = if parts[0] == "media" { 3 } else { 2 };
        if parts.len() <= game_at || parts[1] == system {
            return Ok(None);
        }
        let old = parts[..=game_at].join("/");
        if !self.by_old.contains_key(&old) {
            let mut folders = parts[..game_at].to_vec();
            folders[1] = system;
            let place = self.free(vault, &folders.join("/"), parts[game_at])?;
            self.taken.insert(place.to_lowercase());
            self.by_old.insert(old.clone(), place);
        }
        Ok(Some(format!("{}{}", self.by_old[&old], &path[old.len()..])))
    }

    fn free(&mut self, vault: &Vault, folder: &str, name: &str) -> Result<String> {
        let taken = &self.taken;
        let is_taken = |place: &str| taken.contains(&place.to_lowercase());
        free_place(vault, &format!("{folder}/{name}"), &is_taken, &mut self.present)
    }
}

/// Moves the files and then changes the catalog. When either fails, everything is as before.
fn carry_out(
    vault: &Vault,
    journal: &Journal,
    change_catalog: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let text = serde_json::to_string(journal).map_err(|e| Error::Invalid(e.to_string()))?;
    vault.catalog.set_meta(JOURNAL, &text)?;
    let result = move_files(vault, &journal.moves).and_then(|()| {
        vault.catalog.batch(|| {
            if journal.removal.is_none() {
                for (from, to) in &journal.moves {
                    let file = vault.catalog.file_at(from)?;
                    let gone = || Error::Refused(format!("{from} is no longer in the catalog"));
                    vault.catalog.move_file(file.ok_or_else(gone)?.id, to)?;
                }
            }
            vault.catalog.delete_meta(JOURNAL)?;
            change_catalog()
        })
    });
    match result {
        Ok(()) => journal.moves.iter().for_each(|(from, _)| remove_empty_folders(vault, from)),
        // If even this fails, the journal stays for the next try.
        Err(_) => drop(recover(vault)),
    }
    result
}

fn move_files(vault: &Vault, moves: &[(String, String)]) -> Result<()> {
    for (from, to) in moves {
        let (from, to) = (vault.resolve(from)?, vault.resolve(to)?);
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder).at(folder)?;
        }
        durable::rename(&from, &to)?;
    }
    sync_places(vault, moves)
}

/// The catalog may only change once the files are at their places for good.
fn sync_places(vault: &Vault, moves: &[(String, String)]) -> Result<()> {
    let root = vault.root();
    let places: Vec<_> =
        moves.iter().flat_map(|(from, to)| [root.join(from), root.join(to)]).collect();
    durable::names(root, places.iter().map(|place| place.as_path()))
}

/// Finishes or takes back what an interruption left half done. `Vault::open` calls it.
pub(crate) fn recover(vault: &Vault) -> Result<()> {
    let Some(text) = vault.catalog.meta(JOURNAL)? else { return Ok(()) };
    let journal: Journal =
        serde_json::from_str(&text).map_err(|e| Error::CatalogDamaged(e.to_string()))?;
    let there = |path: &str| vault.resolve(path).is_ok_and(|place| place.exists());
    if let Some(removal) = &journal.removal
        && !journal.moves.is_empty()
        && !there(&removal.folder)
        && !journal.moves.iter().any(|(from, _)| there(from))
    {
        // The files reached the bin, only the catalog didn't hear of it.
        return vault.catalog.batch(|| {
            forget(vault, removal)?;
            vault.catalog.delete_meta(JOURNAL)
        });
    }
    for (from, to) in journal.moves.iter().rev() {
        if there(to) && !there(from) {
            let (from, to) = (vault.resolve(from)?, vault.resolve(to)?);
            if let Some(folder) = from.parent() {
                fs::create_dir_all(folder).at(folder)?;
            }
            durable::rename(&to, &from)?;
        }
        remove_empty_folders(vault, to);
    }
    sync_places(vault, &journal.moves)?;
    vault.catalog.delete_meta(JOURNAL)
}

/// Removes the folders that a moved file left empty.
fn remove_empty_folders(vault: &Vault, file: &str) {
    let folders = Path::new(file).ancestors().skip(1);
    for folder in folders.take_while(|folder| !folder.as_os_str().is_empty()) {
        let is_fixed = FILE_FOLDERS.iter().any(|fixed| folder == Path::new(fixed));
        // This fails for a folder that isn't empty.
        if is_fixed || fs::remove_dir(vault.root().join(folder)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests;
