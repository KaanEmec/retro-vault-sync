//! Copies one file whose hash is known into the vault: under a temporary name, compared with its
//! source, then renamed. Whatever stops it, no half file stands at a place the catalog knows.
//! The games of an import go through `import::stage`.

use crate::bin;
use crate::catalog::files::{FileKind, NewFile, Status, StoredFile};
use crate::durable;
use crate::error::IoPath;
use crate::file_names::{ANY_DRIVE, composed, key};
use crate::hash;
use crate::health::modified;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::Path;
use tempfile::TempPath;

/// Puts a file into the vault at `wanted`, or beside it when another file is there. Bytes
/// that the vault already has are not stored again. `sha256` is what the person was shown.
/// Returns the id of the managed file.
pub fn add(
    vault: &Vault,
    source: &Path,
    sha256: &str,
    kind: FileKind,
    wanted: &str,
    progress: &dyn Progress,
) -> Result<i64> {
    let wanted = &composed(wanted);
    let known = vault.catalog.files_with_sha256(&[sha256.to_string()])?.remove(sha256);
    // A changed file no longer has these bytes, and its new ones are not ours to replace.
    if let Some(file) = known.filter(|file| file.status != Status::Changed) {
        if !has_bytes(&vault.resolve(&file.path)?, sha256, progress)? {
            put_back(vault, &file, source, sha256, progress)?;
        }
        return Ok(file.id);
    }
    // A copy that was finished before the catalog heard of it is not made again.
    let finished = vault.catalog.file_at(wanted)?.is_none()
        && has_bytes(&vault.resolve(wanted)?, sha256, progress)?;
    let path = if finished {
        wanted.to_string()
    } else {
        free_place(vault, wanted, &|_| false, &mut Present::default())?
    };
    let place = vault.resolve(&path)?;
    if !finished {
        copy(vault, source, sha256, &path, progress)?;
    }
    let about = fs::metadata(&place).at(&place)?;
    let sha256 = Some(sha256.to_string());
    let mtime = modified(&about);
    vault.catalog.add_file(&NewFile { path, kind, size: about.len(), mtime, sha256 })
}

/// Whether a file is there and can be read as it should be.
fn has_bytes(place: &Path, sha256: &str, progress: &dyn Progress) -> Result<bool> {
    match hash::sha256(place, progress) {
        Err(Error::Cancelled) => Err(Error::Cancelled),
        found => Ok(found.is_ok_and(|found| found == sha256)),
    }
}

/// Gives a missing or changed file of the catalog its content back, at its own place. A
/// changed one goes to the bin.
pub fn put_back(
    vault: &Vault,
    file: &StoredFile,
    source: &Path,
    sha256: &str,
    progress: &dyn Progress,
) -> Result<()> {
    let place = vault.resolve(&file.path)?;
    copy(vault, source, sha256, &file.path, progress)?;
    let about = fs::metadata(&place).at(&place)?;
    vault.catalog.set_content(file.id, about.len(), modified(&about), sha256)
}

fn copy(
    vault: &Vault,
    source: &Path,
    sha256: &str,
    path: &str,
    progress: &dyn Progress,
) -> Result<()> {
    vault.check_present()?;
    let place = vault.resolve(path)?;
    let cache = vault.resolve("cache")?;
    fs::create_dir_all(&cache).at(&cache)?;
    // Deletes the copy when anything below fails.
    let part = cache.join(format!("{}.part", uuid::Uuid::new_v4()));
    let part = TempPath::try_from_path(part).at(&cache)?;
    let mut file = File::create_new(&part).at(&*part)?;
    let read = hash::copy(&mut File::open(source).at(source)?, source, &mut file, &part, progress)?;
    durable::hand_over(&file).at(&*part)?;
    drop(file);
    if read != sha256 {
        return Err(Error::Refused(format!("{} has changed since it was read", source.display())));
    }
    if hash::sha256(&part, progress)? != sha256 {
        return Err(Error::Refused(format!("the copy of {} came out damaged", source.display())));
    }
    if let Some(folder) = place.parent() {
        fs::create_dir_all(folder).at(folder)?;
    }
    // The bytes come first: this may replace a file that the catalog lists.
    durable::names(vault.root(), [&*part])?;
    bin::make_room(vault, path)?;
    durable::rename(&part, &place)?;
    durable::names(vault.root(), [&*part, &place])
}

/// `path`, or the first of `path (2)`, `path (3)` that neither the catalog nor the disk has
/// and that isn't `reserved`.
pub fn free_place(
    vault: &Vault,
    path: &str,
    reserved: &dyn Fn(&str) -> bool,
    present: &mut Present,
) -> Result<String> {
    let name_at = path.rfind('/').map_or(0, |slash| slash + 1);
    let end = path[name_at..].rfind('.').filter(|dot| *dot > 0).map_or(path.len(), |d| name_at + d);
    let mut place = path.to_string();
    let mut number = 1;
    while reserved(&place)
        || vault.catalog.is_taken(&place)?
        || vault.resolve(&place)?.symlink_metadata().is_ok()
        || present.has(vault, &place)?
    {
        number += 1;
        place = format!("{} ({number}){}", &path[..end], &path[end..]);
    }
    Ok(place)
}

/// Names in the folders of the vault, as any drive compares them. A drive that tells case
/// apart, as Linux's do, holds `Tide.gb` beside `tide.GB`, and such a vault could move to no
/// other drive.
#[derive(Default)]
pub struct Present(HashMap<String, HashSet<String>>);

impl Present {
    /// Whether the folder of `path` holds its name in any spelling that a drive takes for it.
    pub fn has(&mut self, vault: &Vault, path: &str) -> Result<bool> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let names = match self.0.entry(folder.to_string()) {
            Entry::Occupied(names) => names.into_mut(),
            Entry::Vacant(place) => place.insert(names_in(&vault.root().join(folder))?),
        };
        Ok(names.contains(&key(name, ANY_DRIVE)))
    }

    /// A name that was given out after its folder was read.
    pub fn add(&mut self, path: &str) {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        if let Some(names) = self.0.get_mut(folder) {
            names.insert(key(name, ANY_DRIVE));
        }
    }
}

fn names_in(folder: &Path) -> Result<HashSet<String>> {
    match fs::read_dir(folder) {
        Ok(entries) => {
            let name = |entry: fs::DirEntry| key(&entry.file_name().to_string_lossy(), ANY_DRIVE);
            entries.map(|entry| entry.map(name)).collect::<io::Result<_>>().at(folder)
        }
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            Ok(HashSet::new())
        }
        Err(e) => Err(e).at(folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{put, vault};
    use std::path::PathBuf;

    fn source(dir: &Path, name: &str, bytes: &[u8]) -> (PathBuf, String) {
        fixtures::write(dir, name, bytes);
        (dir.join(name), hash::sha256_of(bytes))
    }

    #[test]
    fn the_same_bytes_are_stored_once_and_another_file_gets_another_name() {
        let (dir, vault) = vault();
        let (one, sha) = source(dir.path(), "one.bin", b"one");
        let (two, other_sha) = source(dir.path(), "two.bin", b"two");
        let add = |file: &Path, sha: &str| {
            add(&vault, file, sha, FileKind::Bios, "bios/psx/a.bin", &()).unwrap()
        };
        let first = add(&one, &sha);
        assert_eq!(add(&one, &sha), first);
        let second = vault.catalog.files(&[add(&two, &other_sha)]).unwrap().remove(0);
        assert_eq!(second.path, "bios/psx/a (2).bin");
        assert_eq!(fs::read(vault.resolve(&second.path).unwrap()).unwrap(), b"two");
    }

    #[test]
    fn a_source_that_changed_leaves_nothing_behind() {
        let (dir, vault) = vault();
        let (file, _) = source(dir.path(), "one.bin", b"one");
        let result = add(&vault, &file, "0000", FileKind::Rom, "roms/nes/a.nes", &());
        assert!(matches!(result, Err(Error::Refused(_))));
        assert_eq!(vault.catalog.file_count().unwrap(), 0);
        assert!(!vault.root().join("roms/nes").exists());
        assert_eq!(fs::read_dir(vault.root().join("cache")).unwrap().count(), 0);
    }

    #[test]
    fn a_copy_the_catalog_never_heard_of_is_taken_over() {
        let (dir, vault) = vault();
        let (file, sha) = source(dir.path(), "one.bin", b"one");
        fixtures::write(vault.root(), "roms/nes/a.nes", b"one");
        let id = add(&vault, &file, &sha, FileKind::Rom, "roms/nes/a.nes", &()).unwrap();
        assert_eq!(vault.catalog.files(&[id]).unwrap()[0].path, "roms/nes/a.nes");
    }

    /// A drive that tells case apart, as on Linux, would hold both, and the vault couldn't move.
    #[test]
    fn a_name_in_another_spelling_of_one_in_the_folder_gets_another_name() {
        let (dir, vault) = vault();
        let (file, sha) = source(dir.path(), "one.bin", b"one");
        fixtures::write(vault.root(), "roms/nes/sTRASSE.NES", b"someone's");
        let id = add(&vault, &file, &sha, FileKind::Rom, "roms/nes/Strasse.nes", &()).unwrap();
        assert_eq!(vault.catalog.files(&[id]).unwrap()[0].path, "roms/nes/Strasse (2).nes");
        assert_eq!(fs::read(vault.root().join("roms/nes/sTRASSE.NES")).unwrap(), b"someone's");
    }

    #[test]
    fn a_missing_file_with_the_same_bytes_gets_them_back() {
        let (dir, vault) = vault();
        let (file, sha) = source(dir.path(), "one.bin", b"one");
        let id = put(&vault, FileKind::Rom, "roms/nes/a.nes", b"one");
        fs::remove_file(vault.root().join("roms/nes/a.nes")).unwrap();
        vault.catalog.set_status(&[id], Status::Missing).unwrap();
        assert_eq!(add(&vault, &file, &sha, FileKind::Rom, "roms/nes/b.nes", &()).unwrap(), id);
        let stored = vault.catalog.files(&[id]).unwrap().remove(0);
        assert_eq!((stored.path.as_str(), stored.status), ("roms/nes/a.nes", Status::Available));
    }

    #[test]
    fn a_damaged_copy_that_nobody_noticed_gets_its_bytes_back() {
        let (dir, vault) = vault();
        let (file, sha) = source(dir.path(), "one.bin", b"one");
        let id = put(&vault, FileKind::Bios, "bios/psx/a.bin", b"one");
        let place = vault.root().join("bios/psx/a.bin");
        for damaged in [&b""[..], b"0ne"] {
            fs::write(&place, damaged).unwrap();
            let added = add(&vault, &file, &sha, FileKind::Bios, "bios/psx/a.bin", &()).unwrap();
            assert_eq!((added, fs::read(&place).unwrap()), (id, b"one".to_vec()));
        }
        assert_eq!(fs::read(dir.path().join("bin/a.bin")).unwrap(), b"0ne", "nothing is lost");
    }
}
