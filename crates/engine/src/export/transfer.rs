//! Puts single files in place, and keeps copies of the lists that change.

use super::lists::is_on_device;
use super::manifest::{Entry, Owner, create, create_folders, remove_companion, temporary};
use super::places::Places;
use super::records::Records;
use super::{KEPT, PlannedFile, Reason, Shown, State, What};
use crate::drive::within;
use crate::durable::hand_over;
use crate::error::IoPath;
use crate::hash::{self, sha256_of};
use crate::progress::Progress;
use crate::{Error, Result};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The first copy of every list, as it was before the app came, and the first picture that had
/// to make room under its name. They stay for good.
const KEPT_FIRST: &str = ".retro-vault-sync/kept/original";
/// Exports before the running one whose files are kept.
const EXPORTS_KEPT: usize = 5;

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
    places: &Places,
    records: &mut Records,
    file: &PlannedFile,
    bytes: &Bytes,
    progress: &dyn Progress,
    checking: &dyn Fn(),
) -> Result<Option<Reason>> {
    if let Some(reason) = places.in_the_way(&file.path) {
        return Ok(Some(reason));
    }
    let place = places.within(&file.path)?;
    // Only conflicts with a yes get here. It is for the file that the person was shown.
    let approved = file.shown.as_ref().filter(|_| file.state == State::Conflicting);
    if let Some(shown) = approved
        && !is_still_there(places, shown, progress)?
    {
        return Ok(Some(Reason::ChangedThere));
    }
    let is_approved = approved.is_some_and(|shown| shown.path == file.path);
    // Lists were merged with what is there. Anywhere else someone may have been since the plan.
    if !(file.what == What::List || is_approved)
        && let Some(reason) = in_use(records, file, &file.path, &place, progress)?
    {
        return Ok(Some(reason));
    }
    place.parent().map_or(Ok(()), create_folders)?;
    let (sha256, size) = match bytes {
        Bytes::Text(bytes) => (sha256_of(bytes), bytes.len() as u64),
        Bytes::File { path, sha256 } => {
            let sha256 =
                if sha256.is_empty() { hash::sha256(path, progress)? } else { sha256.clone() };
            (sha256, fs::metadata(path).at(path)?.len())
        }
    };
    if approved.is_some()
        && let Some(older) = file.older()
    {
        records.adopt(older, &places.within(older)?, &file.games)?;
    }
    let copy = temporary(&place, places.split(&file.path).1);
    records.intend(Entry {
        path: file.path.clone(),
        sha256: sha256.clone(),
        size,
        mtime: 0,
        made_from: file.made_from.clone(),
        games: file.games.clone(),
        apps: String::new(),
    })?;
    let filled = fill(&copy, bytes, &sha256, progress).and_then(|()| {
        checking();
        if hash::sha256(&copy, progress)? != sha256 {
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
    records.finished(&file.path, &fs::metadata(&place).at(&place)?);
    Ok(None)
}

/// Removes the picture that this one took the place of, unless someone changed it since, and
/// returns it. What the device or a person made is moved aside into `folder`.
pub(super) fn remove_older(
    places: &Places,
    records: &mut Records,
    file: &PlannedFile,
    folder: &str,
    progress: &dyn Progress,
) -> Result<Option<String>> {
    // Below the folder that nothing is ever deleted from: a person may have made the picture.
    let run = folder.rsplit('/').next().unwrap_or_default();
    let folder = format!("{KEPT_FIRST}/{run}");
    for copy in &file.old_copies {
        let place = places.within(copy)?;
        let (root, below) = places.of(copy);
        if place.is_file()
            && let Some(to) = place_to_keep(root, &folder, below)?
        {
            create_folders(to.parent().unwrap_or(root))?;
            fs::rename(&place, to).at(place)?;
        }
    }
    let Some(older) = file.older() else { return Ok(None) };
    let place = places.within(older)?;
    if !place.is_file() || in_use(records, file, older, &place, progress)?.is_some() {
        return Ok(None);
    }
    fs::remove_file(&place).at(place)?;
    records.forget(older);
    Ok(Some(older.clone()))
}

/// The file that the person gave up, or nothing.
fn is_still_there(places: &Places, shown: &Shown, progress: &dyn Progress) -> Result<bool> {
    // A picture that a list names outside the destination can't be looked at, and stays.
    if is_on_device(&shown.path) {
        return Ok(true);
    }
    let place = places.within(&shown.path)?;
    match fs::metadata(&place) {
        Ok(found) => {
            // Nothing for one that still can't be read, as in the plan.
            let sha256 = hash::sha256(&place, progress).unwrap_or_default();
            Ok(found.len() == shown.size && sha256 == shown.sha256)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e).at(place),
    }
}

/// Why this file can't take the place of the one that is there. The app may have written that for
/// the same game, or out of the same original.
fn in_use(
    records: &Records,
    file: &PlannedFile,
    path: &str,
    place: &Path,
    progress: &dyn Progress,
) -> Result<Option<Reason>> {
    let found = match fs::metadata(place) {
        Ok(found) => found,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).at(place),
    };
    let is_same = |entry: &Entry| path == file.path && entry.made_from == file.made_from;
    Ok(match records.owner(path, place, &found, progress)? {
        Owner::App(entry)
            if is_same(entry) || entry.is_for(&file.games) && records.serves(entry) =>
        {
            None
        }
        owner => Some(records.reason(&owner)),
    })
}

fn fill(copy: &Path, bytes: &Bytes, sha256: &str, progress: &dyn Progress) -> Result<()> {
    let mut to = create(copy)?;
    match bytes {
        Bytes::Text(bytes) => to.write_all(bytes).at(copy)?,
        Bytes::File { path, .. } => {
            let mut from = File::open(path).at(path)?;
            if hash::copy(&mut from, path, &mut to, copy, progress)? != sha256 {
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
pub(super) fn settle(folders: &BTreeSet<PathBuf>, records: &Records) -> Result<()> {
    folders.iter().for_each(|folder| hand_over_names(folder));
    records.sync()?;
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

/// Where to keep the file with this path: the first one in [`KEPT_FIRST`], later ones in `folder`. `None` when this export has kept one before it was continued.
fn place_to_keep(root: &Path, folder: &str, path: &str) -> Result<Option<PathBuf>> {
    let first = within(root, &format!("{KEPT_FIRST}/{path}"))?;
    let place = if first.exists() { within(root, &format!("{folder}/{path}"))? } else { first };
    Ok((!place.exists()).then_some(place))
}

/// Copies a list aside before it changes.
pub(super) fn keep_old(
    root: &Path,
    folder: &str,
    path: &str,
    progress: &dyn Progress,
) -> Result<()> {
    let from = within(root, path)?;
    let Some(to) = place_to_keep(root, folder, path)? else { return Ok(()) };
    let mut old = File::open(&from).at(&from)?;
    create_folders(to.parent().unwrap_or(root))?;
    let copy = temporary(&to, path);
    let mut file = create(&copy)?;
    io::copy(&mut old, &mut file).at(&copy)?;
    if hash::sha256(&copy, progress)? != hash::sha256(&from, progress)? {
        return Err(Error::Invalid(format!("the old {path} could not be kept")));
    }
    remove_companion(&copy);
    fs::rename(&copy, &to).at(&to)?;
    // The list is replaced next, so its copy has to last from here on.
    let above = to.ancestors().skip(1).take_while(|folder| folder.starts_with(root));
    above.for_each(hand_over_names);
    file.sync_all().at(to)
}

/// Keeps the old files of the last exports, and those in `running` whatever the clock says.
pub(super) fn forget_oldest(root: &Path, running: &str) -> Result<()> {
    let stay = [within(root, KEPT_FIRST)?, within(root, running)?];
    let folder = within(root, KEPT)?;
    let Ok(entries) = fs::read_dir(&folder) else { return Ok(()) };
    let mut exports: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let found = entry.metadata().ok().filter(|found| found.is_dir())?;
            Some((found.modified().ok()?, entry.path()))
        })
        .collect();
    exports.retain(|(_, folder)| !stay.contains(folder));
    exports.sort();
    exports.truncate(exports.len().saturating_sub(EXPORTS_KEPT));
    exports.into_iter().try_for_each(|(_, old)| fs::remove_dir_all(&old).at(old))
}
