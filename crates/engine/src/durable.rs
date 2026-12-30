//! What must be on the drive before the next step, so that a power cut or a pulled cable
//! never leaves the catalog with a file that isn't there.
//!
//! The order is the same everywhere: the bytes of new files, the list of what is about to
//! move, the new names, the catalog, and only then the list goes away. Whatever is cut short
//! in between, that list says how to finish it or take it back.
//!
//! On macOS `fsync` only hands data to the drive, which may keep it in its cache for a while.
//! `sync_all` also empties that cache, and takes longer than copying a small file. So every
//! file and folder is handed over by itself, and one `sync_all` is enough for all of them.

use crate::error::IoPath;
use crate::{Error, Result};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::Path;

/// Gives a file's bytes to the drive. They are safe after the next [`names`].
pub(crate) fn hand_over(file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor belongs to a file that is open during the call.
        match unsafe { libc::fsync(file.as_raw_fd()) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    file.sync_all()
}

/// Renames a file or folder, and refuses when something has the new name. A plain rename would
/// replace it without a word, also when only the drive takes the two names for one.
pub(crate) fn rename(from: &Path, to: &Path) -> Result<()> {
    if to.symlink_metadata().is_ok() {
        return Err(Error::Refused(format!("{} already exists", to.display())));
    }
    fs::rename(from, to).at(from)
}

/// Makes the names of files that were created, renamed or removed safe, together with
/// everything that was handed over before. Every file is below `root`.
pub(crate) fn names<'a>(root: &Path, files: impl IntoIterator<Item = &'a Path>) -> Result<()> {
    let folders: BTreeSet<&Path> = files
        .into_iter()
        .flat_map(|file| file.ancestors().skip(1).take_while(|folder| folder.starts_with(root)))
        .collect();
    let mut last = None;
    for folder in folders {
        if let Some(open) = open_folder(folder).at(folder)? {
            unless_unsupported(hand_over(&open)).at(folder)?;
            last = Some((folder, open));
        }
    }
    match last {
        // Network drives often know only the first of the two.
        #[cfg(target_os = "macos")]
        Some((folder, open)) => unless_unsupported(open.sync_all()).at(folder),
        _ => Ok(()),
    }
}

/// `None` for a folder that is gone, and on Windows, which has no way to sync a folder. NTFS
/// keeps the order of its own changes.
fn open_folder(path: &Path) -> io::Result<Option<File>> {
    if cfg!(windows) {
        return Ok(None);
    }
    match File::open(path) {
        Ok(folder) => Ok(Some(folder)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Some drives, such as network shares, can't sync a folder. Nothing better can be done there.
fn unless_unsupported(result: io::Result<()>) -> io::Result<()> {
    #[cfg(unix)]
    if let Err(e) = &result
        && matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP | libc::ENOTTY))
    {
        return Ok(());
    }
    result
}
