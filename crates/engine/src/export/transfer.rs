//! Puts single files in place, and keeps copies of the lists that change.

use super::destination::within;
use super::manifest::{
    Entry, Manifest, Owner, create, create_folders, digest, digest_of, hex, remove_companion,
    temporary,
};
use super::states::in_the_way;
use super::{PlannedFile, Reason, State, What};
use crate::error::IoPath;
use crate::import::hand_over;
use crate::progress::Progress;
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Below the app's own folder.
pub(super) const OLD_LISTS: &str = ".retro-vault-sync/old-lists";
const OLD_LISTS_KEPT: usize = 5;

/// Bytes that are ready to be copied.
#[derive(Clone)]
pub(super) enum Bytes {
    /// `sha256` is empty when the catalog doesn't have it yet.
    File {
        path: PathBuf,
        sha256: String,
    },
    Text(Vec<u8>),
}

/// Copies one file under a temporary name, compares it, and gives it its real name.
///
/// `Some` is the reason to leave what is there. An older picture that it replaces stays as
/// well, because a list still names it. [`remove_older`] comes after the lists.
/// `checking` is called when the copy is complete and has no name yet.
pub(super) fn put(
    root: &Path,
    manifest: &mut Manifest,
    file: &PlannedFile,
    bytes: &Bytes,
    progress: &dyn Progress,
    checking: &dyn Fn(),
) -> Result<Option<Reason>> {
    if let Some(reason) = in_the_way(root, &file.path) {
        return Ok(Some(reason));
    }
    let place = within(root, &file.path)?;
    // Only conflicts with a yes get here. It is for the file that the person was shown.
    let approved = file.state == State::Conflicting;
    let is_shown = file.replaces.as_ref().is_none_or(|shown| *shown == file.path);
    // Lists were merged with what is there. Anywhere else someone may have been since the plan.
    if !(file.what == What::List || approved && is_shown) && !is_ours(manifest, &file.path, &place)?
    {
        return Ok(Some(Reason::ChangedThere));
    }
    let folder = place.parent().unwrap_or(root);
    create_folders(folder)?;
    let (sha256, size) = match bytes {
        Bytes::Text(bytes) => (digest_of(bytes), bytes.len() as u64),
        Bytes::File { path, sha256 } => {
            let sha256 = if sha256.is_empty() { digest(path)? } else { sha256.clone() };
            (sha256, fs::metadata(path).at(path)?.len())
        }
    };
    if approved && let Some(older) = file.older() {
        manifest.adopt(older, &within(root, older)?)?;
    }
    let copy = temporary(&place, &file.path);
    manifest.intend(Entry {
        path: file.path.clone(),
        sha256: sha256.clone(),
        size,
        mtime: 0,
        made_from: file.made_from.clone(),
    })?;
    let filled = fill(&copy, bytes, &sha256, progress).and_then(|()| {
        checking();
        if digest(&copy)? != sha256 {
            return Err(Error::Invalid(format!("the copy of {} has other bytes", file.path)));
        }
        remove_companion(&copy);
        fs::rename(&copy, &place).at(&place)
    });
    if let Err(error) = filled {
        // The first error is the one to tell. A copy that stays is found by its name later.
        let _ = fs::remove_file(&copy);
        return Err(error);
    }
    manifest.finished(&file.path, &fs::metadata(&place).at(&place)?);
    Ok(None)
}

/// Removes the pictures that this one took the place of, except what someone changed since.
/// Returns the picture that the app or a person had put there.
pub(super) fn remove_older(
    root: &Path,
    manifest: &mut Manifest,
    file: &PlannedFile,
) -> Result<Option<String>> {
    for copy in &file.old_copies {
        let place = within(root, copy)?;
        if place.is_file() {
            fs::remove_file(&place).at(place)?;
        }
    }
    let Some(older) = file.older() else { return Ok(None) };
    let place = within(root, older)?;
    if !place.is_file() || !is_ours(manifest, older, &place)? {
        return Ok(None);
    }
    fs::remove_file(&place).at(place)?;
    manifest.forget(older);
    Ok(Some(older.clone()))
}

/// Nothing is there, or bytes that the app wrote.
fn is_ours(manifest: &Manifest, path: &str, place: &Path) -> Result<bool> {
    match fs::metadata(place) {
        Ok(found) => Ok(matches!(manifest.owner(path, place, &found)?, Owner::App(_))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e).at(place),
    }
}

fn fill(copy: &Path, bytes: &Bytes, sha256: &str, progress: &dyn Progress) -> Result<()> {
    let mut to = create(copy)?;
    match bytes {
        Bytes::Text(bytes) => to.write_all(bytes).at(copy)?,
        Bytes::File { path, .. } => {
            let mut from = File::open(path).at(path)?;
            let mut hasher = Sha256::new();
            let mut buffer = vec![0; 1 << 20];
            loop {
                progress.check()?;
                let read = from.read(&mut buffer).at(path)?;
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
                to.write_all(&buffer[..read]).at(copy)?;
            }
            if hex(&hasher.finalize()) != sha256 {
                return Err(Error::Invalid(format!(
                    "{} changed in the vault since it was imported",
                    path.display()
                )));
            }
        }
    }
    // FAT keeps every second second. With such a time the file looks unchanged next time.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    // Some shares refuse it. Then the file is read again to compare it.
    let _ = to.set_modified(UNIX_EPOCH + Duration::from_secs(now / 2 * 2));
    hand_over(&to).at(copy)
}

/// Makes the drive keep every file that was written, so that a card can be pulled out.
/// `folders` hold the new names.
pub(super) fn settle(folders: &BTreeSet<PathBuf>, manifest: &Manifest) -> Result<()> {
    folders.iter().for_each(|folder| hand_over_names(folder));
    manifest.sync()?;
    #[cfg(test)]
    SETTLED.set(SETTLED.get() + 1);
    Ok(())
}

/// Not every system and share can do this for a folder. A drive that is gone shows with the
/// next file.
fn hand_over_names(folder: &Path) {
    let _ = File::open(folder).and_then(|folder| hand_over(&folder));
}

#[cfg(test)]
thread_local! {
    /// How often this thread made the drive keep what was written.
    pub(super) static SETTLED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Copies a list aside before it changes. When an export continues, the first copy stays.
pub(super) fn keep_old(root: &Path, folder: &str, path: &str) -> Result<()> {
    let from = within(root, path)?;
    let to = within(root, &format!("{folder}/{path}"))?;
    if to.exists() {
        return Ok(());
    }
    let parent = to.parent().unwrap_or(root);
    create_folders(parent)?;
    let copy = temporary(&to, path);
    let mut file = create(&copy)?;
    io::copy(&mut File::open(&from).at(&from)?, &mut file).at(&copy)?;
    if digest(&copy)? != digest(&from)? {
        return Err(Error::Invalid(format!("the old {path} could not be kept")));
    }
    remove_companion(&copy);
    fs::rename(&copy, &to).at(&to)?;
    // The list is replaced next, so its copy has to last from here on.
    let above = to.ancestors().skip(1).take_while(|folder| folder.starts_with(root));
    above.for_each(hand_over_names);
    file.sync_all().at(to)
}

/// Keeps the old lists of the last exports only.
pub(super) fn forget_oldest(root: &Path) -> Result<()> {
    let folder = within(root, OLD_LISTS)?;
    let Ok(entries) = fs::read_dir(&folder) else { return Ok(()) };
    let mut exports: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let found = entry.metadata().ok().filter(|found| found.is_dir())?;
            Some((found.modified().ok()?, entry.path()))
        })
        .collect();
    exports.sort();
    exports.truncate(exports.len().saturating_sub(OLD_LISTS_KEPT));
    exports.into_iter().try_for_each(|(_, old)| fs::remove_dir_all(&old).at(old))
}
