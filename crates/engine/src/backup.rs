//! Snapshots of the catalog in `backups/`. They protect titles, edits and links, not the
//! games and pictures themselves.

use crate::catalog::compare::Later;
use crate::catalog::{Catalog, FILE_NAME};
use crate::drive::within;
use crate::durable;
use crate::error::IoPath;
use crate::vault::{Vault, lock};
use crate::{Error, Result};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const FOLDER: &str = "backups";
const KEEP: usize = 10;

/// Two snapshots at once would write the same unfinished file. The lock of the vault keeps
/// other apps out.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    pub path: PathBuf,
    /// UTC, such as `2026-12-30T01-02-03.456Z`.
    pub taken_at: String,
    /// The catalog that a restore put aside, so that it can be undone. These are never pruned.
    pub is_replaced: bool,
}

/// What restoring a snapshot would bring and cost.
#[derive(Debug, Clone, PartialEq)]
pub struct Contents {
    pub games: u64,
    /// What came since. `None` when the present catalog can't be read.
    pub later: Option<Later>,
}

/// Looks into a snapshot. `vault` is the open vault, if it does open.
pub fn contents(backup: &Backup, vault: Option<&Vault>) -> Result<Contents> {
    Ok(Contents {
        games: Catalog::count_games(&backup.path)?,
        later: vault.map(|v| v.catalog.later_than(&backup.path)).transpose()?,
    })
}

/// All snapshots and replaced catalogs, the newest first. Works for a vault that doesn't open.
pub fn list(root: &Path) -> Result<Vec<Backup>> {
    let folder = root.join(FOLDER);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for entry in fs::read_dir(&folder).at(&folder)? {
        let path = entry.at(&folder)?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(name) = name.strip_suffix(".sqlite") else { continue };
        let (taken_at, is_replaced) = match name.strip_prefix("library-") {
            Some(taken_at) => (taken_at, false),
            None => match name.strip_prefix("replaced-") {
                Some(taken_at) => (taken_at, true),
                None => continue,
            },
        };
        backups.push(Backup { taken_at: taken_at.to_string(), path: path.clone(), is_replaced });
    }
    backups.sort_by(|a, b| b.taken_at.cmp(&a.taken_at));
    Ok(backups)
}

/// Takes a snapshot, also while others write, and removes the oldest beyond the limit.
pub fn take(vault: &Vault) -> Result<Backup> {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = vault.resolve(FOLDER)?;
    fs::create_dir_all(&folder).at(&folder)?;
    let unfinished = folder.join("unfinished");
    if unfinished.exists() {
        fs::remove_file(&unfinished).at(&unfinished)?;
    }
    vault.catalog.copy_to(&unfinished)?;
    // It must be safe on the drive before an older one goes.
    sync(&unfinished)?;
    durable::names(vault.root(), [unfinished.as_path()])?;
    let taken_at = vault.catalog.time_for_name(0)?;
    let path = folder.join(format!("library-{taken_at}.sqlite"));
    durable::rename(&unfinished, &path)?;
    durable::names(vault.root(), [path.as_path()])?;
    for old in list_until(vault.root(), &taken_at)?.into_iter().skip(KEEP) {
        fs::remove_file(&old.path).at(&old.path)?;
    }
    Ok(Backup { path, taken_at, is_replaced: false })
}

/// Snapshots up to this time. A clock that was wrong once may have dated others in the future:
/// they say nothing about when the next one is due, and must not push newer ones out.
fn list_until(root: &Path, now: &str) -> Result<Vec<Backup>> {
    let mut backups = list(root)?;
    backups.retain(|backup| !backup.is_replaced && backup.taken_at.as_str() <= now);
    Ok(backups)
}

/// Gives a finished file to the drive. The next `durable::names` makes it safe.
fn sync(path: &Path) -> Result<()> {
    let file = File::options().write(true).open(path);
    file.and_then(|file| durable::hand_over(&file)).at(path)
}

/// Takes a snapshot when the latest one is older than a day. For opening a vault, and for
/// every hour it stays open.
pub fn take_if_due(vault: &Vault) -> Result<Option<Backup>> {
    let (now, yesterday) = (vault.catalog.time_for_name(0)?, vault.catalog.time_for_name(1)?);
    let latest = list_until(vault.root(), &now)?.into_iter().next();
    let due = latest.is_none_or(|latest| latest.taken_at <= yesterday);
    if due { take(vault).map(Some) } else { Ok(None) }
}

/// Puts a snapshot in the place of the catalog and opens the vault. The vault must be
/// closed. The replaced catalog stays in `backups/`. Follow with `health::check`, because
/// the files may have changed since the snapshot.
pub fn restore(root: &Path, backup: &Backup) -> Result<Vault> {
    let lock = lock(root)?;
    let new = root.join(format!("{FILE_NAME}.new"));
    remove_companions(&new)?;
    fs::copy(&backup.path, &new).at(&backup.path)?;
    // A replaced catalog has its latest changes in a file beside it.
    let changes = beside(&backup.path, "-wal");
    if changes.exists() {
        fs::copy(&changes, beside(&new, "-wal")).at(&changes)?;
    }
    let checked = Catalog::connect(&new).and_then(|catalog| {
        catalog.check()?;
        catalog.fold_log()?;
        catalog.time_for_name(0)
    });
    let now = checked.inspect_err(|_| _ = fs::remove_file(&new))?;

    let folder = within(root, FOLDER)?;
    fs::create_dir_all(&folder).at(&folder)?;
    let catalog = root.join(FILE_NAME);
    let replaced = folder.join(format!("replaced-{now}.sqlite"));
    sync(&new)?;
    // SQLite finds the latest changes beside the file, by its name. So the old catalog leaves
    // first, with a copy of them beside it. If this is cut short, the vault has no catalog and
    // can be restored again. It never opens with only half of what it had.
    if catalog.exists() {
        let changes = beside(&catalog, "-wal");
        if changes.exists() {
            let copy = beside(&replaced, "-wal");
            fs::copy(&changes, &copy).at(&changes)?;
            sync(&copy)?;
        }
        durable::names(root, [replaced.as_path(), new.as_path()])?;
        durable::rename(&catalog, &replaced)?;
    }
    durable::names(root, [replaced.as_path(), new.as_path()])?;
    remove_companions(&catalog)?;
    durable::names(root, [catalog.as_path()])?;
    durable::rename(&new, &catalog)?;
    durable::names(root, [catalog.as_path()])?;
    let vault = Vault::open_locked(root, lock)?;
    vault.catalog.keep_removed_files()?;
    Ok(vault)
}

fn beside(catalog: &Path, suffix: &str) -> PathBuf {
    let mut name = catalog.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

/// Removes what SQLite keeps beside a catalog while it is open.
fn remove_companions(catalog: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm"] {
        let path = beside(catalog, suffix);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e).at(path),
            _ => {}
        }
    }
    Ok(())
}

/// Writes the games with their details, edits and file links as JSON, for other programs.
/// `library.sqlite` stays the only thing the vault reads.
pub fn write_json(vault: &Vault, to: &Path) -> Result<()> {
    let folder = to.parent().unwrap_or(Path::new(""));
    let mut file = tempfile::NamedTempFile::new_in(folder).at(folder)?;
    vault.catalog.read(|| write_details(vault, &mut BufWriter::new(&mut file), to))?;
    file.persist(to).map_err(|e| e.error).at(to)?;
    Ok(())
}

fn write_details(vault: &Vault, out: &mut impl Write, to: &Path) -> Result<()> {
    let catalog = &vault.catalog;
    let system_files = json(&catalog.system_files()?)?;
    let settings_files = json(&catalog.settings_files()?)?;
    writeln!(
        out,
        "{{\"format\": 1, \"vault\": {}, \"system_files\": {system_files},\n\
         \"settings_files\": {settings_files},\n\"releases\": [",
        json(&vault.id())?
    )
    .at(to)?;
    // In steps, because a large vault doesn't fit in memory as text.
    let mut separator = "";
    for ids in catalog.all_releases()?.chunks(500) {
        for release in catalog.releases(ids)? {
            write!(out, "{separator}{}", json(&release)?).at(to)?;
            separator = ",\n";
        }
    }
    writeln!(out, "\n]}}").at(to)?;
    out.flush().at(to)
}

fn json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| Error::Invalid(e.to_string()))
}

#[cfg(test)]
mod tests;
