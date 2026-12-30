//! Finds files of the vault that are missing, changed or moved. Only reads files.

use crate::catalog::files::{Status, StoredFile, check_relative};
use crate::error::IoPath;
use crate::hash;
use crate::progress::Progress;
use crate::vault::{FILE_FOLDERS, Vault};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Files per step. The catalog is free for others between two steps.
const STEP: usize = 500;
/// FAT keeps times in steps of two seconds.
pub(crate) const MTIME_TOLERANCE: i64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Size and time, and the bytes only when the time differs.
    Quick,
    /// The bytes of every file.
    Full,
}

/// What a check found. The problems themselves are in `Catalog::problems`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Checked {
    pub files: u64,
    pub missing: u64,
    pub changed: u64,
    /// Files that had another name or folder than the catalog said, as `(before, now)`.
    /// The catalog follows them.
    pub moved: Vec<(String, String)>,
    /// Files that are there and can't be read. Their status stays as it was.
    pub unreadable: Vec<String>,
}

/// The result of the last complete check, kept in the catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastCheck {
    pub finished_at: String,
    pub files: u64,
    pub missing: u64,
    pub changed: u64,
    pub unreadable: u64,
}

const LAST_CHECK: &str = "last_check";

pub fn last_check(vault: &Vault) -> Result<Option<LastCheck>> {
    let text = vault.catalog.meta(LAST_CHECK)?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

fn keep_result(vault: &Vault, checked: &Checked) -> Result<()> {
    let last = LastCheck {
        finished_at: vault.catalog.now()?,
        files: checked.files,
        missing: checked.missing,
        changed: checked.changed,
        unreadable: checked.unreadable.len() as u64,
    };
    let text = serde_json::to_string(&last).map_err(|e| Error::Invalid(e.to_string()))?;
    vault.catalog.set_meta(LAST_CHECK, &text)
}

/// Checks every managed file. What was done before a stop is kept. Fails without marking
/// anything when the vault's drive goes away.
pub fn check(vault: &Vault, depth: Depth, progress: &dyn Progress) -> Result<Checked> {
    let mut checked = Checked::default();
    let mut last = 0;
    let total = vault.catalog.file_count()?;
    loop {
        progress.check()?;
        let files = vault.catalog.files_after(last, STEP)?;
        let Some(file) = files.last() else { break };
        last = file.id;
        progress.report("check", checked.files, total, &file.path);
        check_step(vault, &files, depth, progress, &mut checked)?;
    }
    find_moved(vault, progress, &mut checked)?;
    keep_result(vault, &checked)?;
    Ok(checked)
}

fn check_step(
    vault: &Vault,
    files: &[StoredFile],
    depth: Depth,
    progress: &dyn Progress,
    checked: &mut Checked,
) -> Result<()> {
    let mut found: HashMap<Status, Vec<i64>> = HashMap::new();
    let mut new_times = Vec::new();
    for file in files {
        progress.check()?;
        match look_at(vault, file, depth, progress) {
            Ok((status, mtime)) => {
                found.entry(status).or_default().push(file.id);
                if status == Status::Available && mtime != file.mtime {
                    new_times.push((file.id, mtime));
                }
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => checked.unreadable.push(file.path.clone()),
        }
    }
    // An unplugged drive makes every file look missing. Ask before writing anything down.
    vault.check_present()?;
    let count = |status| found.get(&status).map_or(0, |ids: &Vec<i64>| ids.len() as u64);
    checked.files += files.len() as u64;
    checked.missing += count(Status::Missing);
    checked.changed += count(Status::Changed);
    vault.catalog.batch(|| {
        for (status, ids) in &found {
            vault.catalog.set_status(ids, *status)?;
        }
        for (file, mtime) in new_times {
            vault.catalog.set_mtime(file, mtime)?;
        }
        Ok(())
    })
}

/// The condition of one file, and its modification time.
fn look_at(
    vault: &Vault,
    file: &StoredFile,
    depth: Depth,
    progress: &dyn Progress,
) -> Result<(Status, i64)> {
    let path = vault.resolve(&file.path)?;
    let about = match fs::metadata(&path) {
        Ok(about) if about.is_file() => about,
        Ok(_) => return Ok((Status::Missing, 0)),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok((Status::Missing, 0)),
        Err(e) => return Err(e).at(path),
    };
    let mtime = modified(&about);
    if about.len() != file.size {
        return Ok((Status::Changed, mtime));
    }
    let same_time = (mtime - file.mtime).abs() <= MTIME_TOLERANCE;
    // The bytes decide about a file that was changed the last time, whatever its time says.
    let trusted = depth == Depth::Quick && same_time && file.status != Status::Changed;
    let same = match &file.sha256 {
        Some(sha256) if !trusted => *sha256 == hash::sha256(&path, progress)?,
        _ => true,
    };
    Ok((if same { Status::Available } else { Status::Changed }, mtime))
}

/// Takes a changed file as it is now. Its games are in order again and exports use the new
/// bytes.
pub fn accept_change(vault: &Vault, file: i64, progress: &dyn Progress) -> Result<()> {
    let file = vault.catalog.files(&[file])?.pop();
    let file = file.ok_or_else(|| Error::Refused("this file is no longer in the vault".into()))?;
    let path = vault.resolve(&file.path)?;
    let about = fs::metadata(&path).at(&path)?;
    let sha256 = hash::sha256(&path, progress)?;
    vault.catalog.set_content(file.id, about.len(), modified(&about), &sha256)
}

/// Looks for missing files under other names, by size and then by hash.
fn find_moved(vault: &Vault, progress: &dyn Progress, checked: &mut Checked) -> Result<()> {
    let mut missing: HashMap<u64, Vec<StoredFile>> = HashMap::new();
    for file in vault.catalog.files_with_status(Status::Missing)? {
        if file.sha256.is_some() && file.size > 0 {
            missing.entry(file.size).or_default().push(file);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let mut folders: Vec<PathBuf> =
        FILE_FOLDERS.iter().map(|folder| vault.root().join(folder)).collect();
    while let Some(folder) = folders.pop() {
        progress.check()?;
        // A folder that can't be read hides at most a moved file.
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file()
                && let Ok(about) = entry.metadata()
                && let Some(candidates) = missing.get_mut(&about.len())
                && let Some(path) = relative(vault.root(), &entry.path())
                && let Some(file) = take_match(vault, &entry.path(), &path, candidates, progress)?
            {
                vault.catalog.batch(|| {
                    vault.catalog.move_file(file.id, &path)?;
                    vault.catalog.set_mtime(file.id, modified(&about))?;
                    vault.catalog.set_status(&[file.id], Status::Available)
                })?;
                checked.missing = checked.missing.saturating_sub(1);
                checked.moved.push((file.path, path));
            }
        }
    }
    Ok(())
}

/// Takes the missing file with the bytes of `place` out of `candidates`, unless the
/// catalog knows `place` as another file.
fn take_match(
    vault: &Vault,
    place: &Path,
    path: &str,
    candidates: &mut Vec<StoredFile>,
    progress: &dyn Progress,
) -> Result<Option<StoredFile>> {
    let known = vault.catalog.file_at(path)?;
    if known.as_ref().is_some_and(|k| k.status != Status::Missing) {
        return Ok(None);
    }
    let Ok(sha256) = hash::sha256(place, progress) else { return Ok(None) };
    let found = candidates.iter().position(|file| {
        // Where case counts, a file renamed only in case is missing and known here.
        file.sha256.as_ref() == Some(&sha256) && known.as_ref().is_none_or(|k| k.id == file.id)
    });
    Ok(found.map(|i| candidates.swap_remove(i)))
}

/// Path below the vault with `/`, or `None` for names the catalog can't hold.
fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> =
        path.strip_prefix(root).ok()?.components().map(|part| part.as_os_str().to_str()).collect();
    let path = parts?.join("/");
    check_relative(&path).ok()?;
    Some(path)
}

pub(crate) fn modified(about: &fs::Metadata) -> i64 {
    about.modified().map_or(0, seconds)
}

/// Since 1970, also before it.
pub(crate) fn seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

#[cfg(test)]
mod tests;
