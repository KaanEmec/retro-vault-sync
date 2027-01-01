//! Opening, moving, restoring and watching the vault.

use crate::error::{Result, refused};
use crate::names::place_name;
use crate::state::{App, Open, lock};
use crate::{import, log};
use engine::catalog::compare::Later;
use engine::drive;
use engine::vault::{self as engine_vault, Vault};
use engine::{Error, backup, media};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const REMEMBERED: usize = 8;
const PATIENCE: Duration = Duration::from_secs(20);
const BACKUP_CHECK: Duration = Duration::from_secs(60 * 60);

/// A vault as the window names it, and as it is remembered for the next start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VaultInfo {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub volume: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum VaultState {
    None,
    Open { vault: VaultInfo },
    DriveOffline { name: String, path: PathBuf, volume: String },
    FolderMoved { name: String, path: PathBuf },
    CatalogDamaged { name: String, path: PathBuf, backups: Vec<Backup> },
    NewerVault { name: String, path: PathBuf, schema: i64 },
    AlreadyOpen { name: String, path: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    pub made_at: String,
    pub games: u64,
    pub later: Option<Later>,
    /// A restore put this catalog aside.
    pub before_restore: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStorage {
    pub games: u64,
    pub bytes: u64,
    /// The parts of `bytes` that are game files and media.
    pub game_bytes: u64,
    pub media_bytes: u64,
    pub free_bytes: u64,
    pub backups: Vec<Backup>,
}

pub fn open_last_vault(app: &App) -> Result<VaultState> {
    if let Some(vault) = &lock(&app.open).vault {
        return Ok(VaultState::Open { vault: info(vault) });
    }
    match remembered(app).first() {
        Some(last) => open_vault(app, last.path.clone()),
        None => Ok(VaultState::None),
    }
}

pub fn open_vault(app: &App, path: PathBuf) -> Result<VaultState> {
    let open = lock(&app.open);
    if let Some(vault) = &open.vault
        && same_folder(vault.root(), &path)
    {
        return Ok(VaultState::Open { vault: info(vault) });
    }
    drop(open);
    match Vault::open(&path) {
        // A folder that never was a vault didn't move. The window stays where it is.
        Err(error @ Error::VaultMissing(_))
            if !remembered(app).iter().any(|vault| vault.path == path) =>
        {
            Err(error.into())
        }
        result => show(app, &path, result),
    }
}

pub fn create_vault(app: &App, path: PathBuf) -> Result<VaultState> {
    app.refuse_while_copying()?;
    let vault = Vault::create(&path)?;
    show(app, &path, Ok(vault))
}

pub fn locate_moved_vault(app: &App, path: PathBuf) -> Result<VaultState> {
    let vault = Vault::open(&path)?;
    let last = remembered(app).into_iter().next();
    if last.is_some_and(|last| last.id != vault.id()) {
        return Err(refused("This is a different vault. Open it with Open another vault."));
    }
    show(app, &path, Ok(vault))
}

pub fn recent_vaults(app: &App) -> Result<Vec<VaultInfo>> {
    Ok(remembered(app))
}

pub fn restore_backup(app: &App, vault_path: PathBuf, backup_id: String) -> Result<VaultState> {
    let backup = backup::list(&vault_path)?.into_iter().find(|b| b.taken_at == backup_id);
    let backup = backup.ok_or_else(|| refused("This backup is no longer there."))?;
    app.refuse_while_copying()?;
    app.close_vault();
    // The screen with the backups may still be adding up sizes with a handle of its own.
    let start = Instant::now();
    let result = loop {
        match backup::restore(&vault_path, &backup) {
            Err(Error::AlreadyOpen) if start.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => break result,
        }
    };
    if let Err(error) = result {
        // The window still shows the vault as it was before.
        if let Ok(vault) = Vault::open(&vault_path) {
            lock(&app.open).vault = Some(vault);
        }
        return Err(error.into());
    }
    show(app, &vault_path, result)
}

pub fn vault_storage(app: &App) -> Result<VaultStorage> {
    let vault = app.vault()?;
    let games = vault.catalog.totals()?.iter().map(|total| total.games).sum();
    let space = drive::drive_of(vault.root())?.space;
    let size = vault.size()?;
    Ok(VaultStorage {
        games,
        bytes: size.total,
        game_bytes: size.games,
        media_bytes: size.media,
        free_bytes: space.map_or(0, |space| space.free),
        backups: backups(vault.root(), Some(&vault))?,
    })
}

pub fn rebuild_search(app: &App) -> Result<()> {
    let vault = app.vault()?;
    app.run_task("rebuild", |progress| {
        use engine::progress::Progress;
        progress.report("rebuild", 0, 2, "");
        vault.catalog.rebuild_search()?;
        progress.check()?;
        media::clear_cache(&vault)?;
        Ok(())
    })?;
    app.library_changed();
    Ok(())
}

pub fn export_json(app: &App, path: PathBuf) -> Result<()> {
    Ok(backup::write_json(&app.vault()?, &path)?)
}

/// Makes `result` what the window shows, and closes the vault from before.
pub(crate) fn show(app: &App, path: &Path, result: engine::Result<Vault>) -> Result<VaultState> {
    app.refuse_while_copying()?;
    let (state, vault) = match result {
        Ok(vault) => (VaultState::Open { vault: info(&vault) }, Some(vault)),
        Err(error) => match problem(path, &error) {
            Some(state) => (state, None),
            None => return Err(error.into()),
        },
    };
    // First, because it can fail, and then the vault from before stays open.
    if let VaultState::Open { vault } = &state {
        remember(app, vault)?;
    }
    // Undo of its removals ends with it.
    bin_removed_media(app);
    app.close_vault();
    let waiting = matches!(state, VaultState::DriveOffline { .. }).then(|| path.to_path_buf());
    *lock(&app.open) = Open { vault, waiting, last_backup_check: None };
    Ok(state)
}

/// Puts the files of pictures that the person removed into the computer's bin. It is for closing
/// the vault: Undo works until then, also after its drive was away or the app ended without
/// closing. A failure only leaves the files for the next time.
pub fn bin_removed_media(app: &App) {
    // It could bring one of these files to another game meanwhile.
    app.looking.stop();
    let binned = app.read(|vault| Ok(engine::manage::bin_removed_media(vault)?));
    if let Err(error) = binned
        && error.kind != "refused"
    {
        crate::log::failure(app, "bin_removed_media", &error);
    }
}

/// The screen for a vault that doesn't open, or `None` when it is just an error.
fn problem(path: &Path, error: &Error) -> Option<VaultState> {
    let (name, path) = (place_name(path), path.to_path_buf());
    Some(match error {
        Error::DriveOffline(_) => {
            VaultState::DriveOffline { name, volume: volume_name(&path), path }
        }
        Error::VaultMissing(_) => VaultState::FolderMoved { name, path },
        Error::CatalogDamaged(_) => {
            // Without a list of backups the screen says that only a full copy helps.
            let backups = backups(&path, None).unwrap_or_default();
            VaultState::CatalogDamaged { name, path, backups }
        }
        Error::NewerVault(schema) => VaultState::NewerVault { name, path, schema: *schema },
        Error::AlreadyOpen => VaultState::AlreadyOpen { name, path },
        _ => return None,
    })
}

fn backups(root: &Path, vault: Option<&Vault>) -> Result<Vec<Backup>> {
    let mut found = Vec::new();
    for backup in backup::list(root)? {
        // One that can't be read can't be restored either.
        let Ok(contents) = backup::contents(&backup, vault) else { continue };
        found.push(Backup {
            made_at: made_at(&backup.taken_at),
            id: backup.taken_at,
            games: contents.games,
            later: contents.later,
            before_restore: backup.is_replaced,
        });
    }
    Ok(found)
}

/// `2026-12-30T01-02-03.456Z`, the time in a file name, as `2026-12-30T01:02:03Z`.
fn made_at(name: &str) -> String {
    let (date, time) = name.split_once('T').unwrap_or((name, ""));
    let time = time.split('.').next().unwrap_or_default().replace('-', ":");
    format!("{date}T{time}Z")
}

fn info(vault: &Vault) -> VaultInfo {
    let path = vault.root().to_path_buf();
    VaultInfo { id: vault.id().into(), name: place_name(&path), volume: volume_name(&path), path }
}

/// Empty for a vault on the computer's own disk.
fn volume_name(path: &Path) -> String {
    engine_vault::volume_name(path).unwrap_or_default()
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || a.canonicalize().ok().is_some_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

pub(crate) fn remembered(app: &App) -> Vec<VaultInfo> {
    // Without a readable list the app starts with the first opening.
    let text = fs::read(app.folders.config.join("vaults.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// Puts a vault first in the list. One that moved replaces its old place.
fn remember(app: &App, vault: &VaultInfo) -> Result<()> {
    let mut vaults = remembered(app);
    vaults.retain(|other| other.path != vault.path && other.id != vault.id);
    vaults.insert(0, vault.clone());
    vaults.truncate(REMEMBERED);
    let folder = &app.folders.config;
    let path = folder.join("vaults.json");
    let save = || {
        fs::create_dir_all(folder)?;
        let new = folder.join("vaults.json.new");
        fs::write(&new, serde_json::to_vec_pretty(&vaults)?)?;
        fs::rename(new, &path)
    };
    save().map_err(|source| Error::Io { path: path.clone(), source }.into())
}

/// Runs every few seconds: notices a drive that goes away or comes back, takes the daily backup,
/// and reads new files of a vault that was just opened.
pub fn watch(app: &Arc<App>) {
    let open = lock(&app.open);
    let there = open.vault.as_ref().map(|vault| (vault.root().to_path_buf(), vault.presence()));
    let waiting = open.waiting.clone();
    let is_new = open.last_backup_check.is_none();
    let is_backup_due = open.last_backup_check.is_none_or(|last| last.elapsed() > BACKUP_CHECK);
    drop(open);
    // Asked without the lock, because a lost share can take its time to answer.
    if let Some((root, is_present)) = there {
        if let Err(error) = is_present() {
            went_away(app, &root, &error);
        } else if is_backup_due {
            lock(&app.open).last_backup_check = Some(Instant::now());
            let taken = app.vault().and_then(|vault| Ok(backup::take_if_due(&vault)?));
            if let Err(error) = taken {
                log::failure(app, "backup", &error);
            }
            if is_new {
                crate::database::move_old_files(app);
                import::recognise_games(app);
            }
        }
    } else if let Some(path) = waiting
        && let Ok(vault) = Vault::open(&path)
        && let Ok(state) = show(app, &path, Ok(vault))
    {
        app.emit("vault-changed", &state);
    }
}

fn went_away(app: &App, root: &Path, error: &Error) {
    let Some(state) = problem(root, error) else { return };
    // A copy that runs notices it by itself and ends.
    app.task.cancel();
    app.hashing.cancel();
    let mut open = lock(&app.open);
    if open.vault.as_ref().is_some_and(|vault| vault.root() == root) {
        *open = Open { waiting: Some(root.to_path_buf()), ..Open::default() };
        drop(open);
        app.emit("vault-changed", &state);
    }
}
