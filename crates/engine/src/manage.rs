//! Removes games and moves them to another system. Each is done completely or not at all.
//!
//! Files move first and the catalog changes last. Until then the catalog holds a journal of
//! the moves, so that an error, or the next start after a crash, can put the files back.

use crate::catalog::files::FileKind;
use crate::catalog::manage::UsedFile;
use crate::catalog::operations::OperationState;
use crate::copy::free_place;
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

#[derive(Debug, Serialize, Deserialize)]
struct Removing {
    games: Vec<i64>,
    /// Folder in the vault that goes to the bin as a whole.
    folder: String,
}

/// What removing games means for the files.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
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
    remove_with(vault, games, &to_bin)
}

fn remove_with(vault: &Vault, games: &[i64], bin: &dyn Fn(&Path) -> Result<()>) -> Result<()> {
    let _one = start(vault)?;
    let folder = format!("Removed games {}", vault.catalog.time_for_name(0)?);
    let mut moves = Vec::new();
    for used in vault.catalog.files_of(games)?.into_iter().filter(|used| !used.elsewhere) {
        if vault.resolve(&used.file.path)?.exists() {
            let to = format!("{folder}/{}", used.file.path);
            moves.push((used.file.path, to));
        }
    }
    let staged = vault.root().join(&folder);
    let has_files = !moves.is_empty();
    let removal = Some(Removing { games: games.to_vec(), folder });
    carry_out(vault, &Journal { moves, removal }, || {
        forget(vault, games)?;
        // Last, because it is the one step that can't be taken back here.
        if has_files { bin(&staged) } else { Ok(()) }
    })
}

/// Takes the games and their own files out of the catalog.
fn forget(vault: &Vault, games: &[i64]) -> Result<()> {
    let files = vault.catalog.files_of(games)?;
    let own: Vec<i64> = files.iter().filter(|f| !f.elsewhere).map(|f| f.file.id).collect();
    vault.catalog.remove(games, &own)
}

fn to_bin(path: &Path) -> Result<()> {
    #[allow(unused_mut)]
    let mut bin = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // The other way asks for permission to control the Finder.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        bin.set_delete_method(DeleteMethod::NsFileManager);
    }
    bin.delete(path).map_err(|e| {
        Error::Refused(format!("nothing was removed, because the files can't go to the bin: {e}"))
    })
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

    fn free(&self, vault: &Vault, folder: &str, name: &str) -> Result<String> {
        free_place(vault, &format!("{folder}/{name}"), &|place| {
            self.taken.contains(&place.to_lowercase())
        })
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
        if to.exists() {
            return Err(Error::Refused(format!("{} already exists", to.display())));
        }
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder).at(folder)?;
        }
        fs::rename(&from, &to).at(&from)?;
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
            forget(vault, &removal.games)?;
            vault.catalog.delete_meta(JOURNAL)
        });
    }
    for (from, to) in journal.moves.iter().rev() {
        if there(to) && !there(from) {
            let (from, to) = (vault.resolve(from)?, vault.resolve(to)?);
            if let Some(folder) = from.parent() {
                fs::create_dir_all(folder).at(folder)?;
            }
            fs::rename(&to, &from).at(&to)?;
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
