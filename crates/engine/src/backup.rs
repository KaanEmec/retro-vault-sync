//! Snapshots of the catalog in `backups/`. They protect titles, edits and links, not the
//! games and pictures themselves.

use crate::catalog::{Catalog, FILE_NAME};
use crate::error::IoPath;
use crate::vault::{Vault, lock};
use crate::{Error, Result};
use serde::Serialize;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

const FOLDER: &str = "backups";
const KEEP: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Backup {
    pub path: PathBuf,
    /// UTC, such as `2026-12-30T01-02-03.456Z`.
    pub taken_at: String,
}

/// What restoring a snapshot would bring and cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Contents {
    pub games: u64,
    /// Edits, tags and answers made since. `None` when the present catalog can't be read.
    pub later_changes: Option<u64>,
}

/// Looks into a snapshot. `vault` is the open vault, if it does open.
pub fn contents(backup: &Backup, vault: Option<&Vault>) -> Result<Contents> {
    Ok(Contents {
        games: Catalog::count_games(&backup.path)?,
        later_changes: vault.map(|v| v.catalog.changes_since(&backup.path)).transpose()?,
    })
}

/// All snapshots, the newest first. Works for a vault that doesn't open.
pub fn list(root: &Path) -> Result<Vec<Backup>> {
    let folder = root.join(FOLDER);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    for entry in fs::read_dir(&folder).at(&folder)? {
        let path = entry.at(&folder)?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if let Some(taken_at) =
            name.strip_prefix("library-").and_then(|name| name.strip_suffix(".sqlite"))
        {
            backups.push(Backup { taken_at: taken_at.to_string(), path: path.clone() });
        }
    }
    backups.sort_by(|a, b| b.taken_at.cmp(&a.taken_at));
    Ok(backups)
}

/// Takes a snapshot, also while others write, and removes the oldest beyond the limit.
pub fn take(vault: &Vault) -> Result<Backup> {
    let folder = vault.root().join(FOLDER);
    fs::create_dir_all(&folder).at(&folder)?;
    let unfinished = folder.join("unfinished");
    if unfinished.exists() {
        fs::remove_file(&unfinished).at(&unfinished)?;
    }
    vault.catalog.copy_to(&unfinished)?;
    let taken_at = vault.catalog.time_for_name(0)?;
    let path = folder.join(format!("library-{taken_at}.sqlite"));
    fs::rename(&unfinished, &path).at(&path)?;
    for old in list(vault.root())?.into_iter().skip(KEEP) {
        fs::remove_file(&old.path).at(&old.path)?;
    }
    Ok(Backup { path, taken_at })
}

/// Takes a snapshot when the latest one is older than a day. For opening a vault, and for
/// every hour it stays open.
pub fn take_if_due(vault: &Vault) -> Result<Option<Backup>> {
    let yesterday = vault.catalog.time_for_name(1)?;
    let due = list(vault.root())?.first().is_none_or(|latest| latest.taken_at <= yesterday);
    if due { take(vault).map(Some) } else { Ok(None) }
}

/// Puts a snapshot in the place of the catalog and opens the vault. The vault must be
/// closed. The replaced catalog stays in `backups/`. Follow with `health::check`, because
/// the files may have changed since the snapshot.
pub fn restore(root: &Path, backup: &Backup) -> Result<Vault> {
    let lock = lock(root)?;
    let new = root.join(format!("{FILE_NAME}.new"));
    fs::copy(&backup.path, &new).at(&backup.path)?;
    let checked = Catalog::connect(&new).and_then(|catalog| {
        catalog.check()?;
        catalog.time_for_name(0)
    });
    let now = checked.inspect_err(|_| _ = fs::remove_file(&new))?;

    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder).at(&folder)?;
    // SQLite finds unsaved changes by the name of the file, so its two companions move along.
    for suffix in ["-wal", "-shm", ""] {
        let from = root.join(format!("{FILE_NAME}{suffix}"));
        if from.exists() {
            fs::rename(&from, folder.join(format!("replaced-{now}.sqlite{suffix}"))).at(from)?;
        }
    }
    fs::rename(&new, root.join(FILE_NAME)).at(new)?;
    Vault::open_locked(root, lock)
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
