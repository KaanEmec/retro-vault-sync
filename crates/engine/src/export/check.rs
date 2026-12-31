//! Whether a folder can take an export.

use super::manifest::Manifest;
use super::places::Places;
use super::records::records_around;
use crate::catalog::sources::SourcePlace;
use crate::drive::{self, Volume, check_apart, drive_of};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::detect;
use formats::model::ExportGame;
use formats::rules::{self, Target};
use formats::write::place;
use std::path::{Path, PathBuf};

/// Why nothing can be written to a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Offline,
    InVault,
    InSource,
    /// Another part of the same export goes there.
    Overlap,
    ReadOnly,
    /// It is the folder of another program, such as Steam's, or lies in one.
    OtherProgram,
    /// It is a ready-made pack such as CoinOPS, or lies in one.
    ReadyMade,
}

impl Problem {
    fn text(self) -> &'static str {
        match self {
            Problem::Offline => "it is not connected",
            Problem::InVault => "it overlaps the vault",
            Problem::InSource => "games were imported from there, and that folder stays as it is",
            Problem::Overlap => "it overlaps the folder of another part of this export",
            Problem::ReadOnly => "it is read-only",
            Problem::OtherProgram => {
                "it lies in the folder of another program, and only that program changes it"
            }
            Problem::ReadyMade => {
                "it is a ready-made pack, and its layouts depend on exactly the files that it has"
            }
        }
    }
}

/// Looks for a reason not to write to `root`, before anything is chosen or planned.
pub fn problem(vault: &Vault, root: &Path) -> Result<Option<Problem>> {
    if is_offline(root)? {
        return Ok(Some(Problem::Offline));
    }
    folder_problem(vault, root, &mut Sources::new(vault))
}

/// The same for every place of an export, in their order. `target` has the folders in use.
pub(super) fn problems(
    vault: &Vault,
    places: &Places,
    target: &Target,
) -> Result<Vec<Option<Problem>>> {
    let offline = places.folders().map(is_offline).collect::<Result<Vec<bool>>>()?;
    if offline.contains(&true) {
        return Ok(offline.into_iter().map(|is| is.then_some(Problem::Offline)).collect());
    }
    let mut sources = Sources::new(vault);
    let found = places.folders().enumerate().map(|(at, folder)| {
        match folder_problem(vault, folder, &mut sources)? {
            None if places.overlaps(at, target)? => Ok(Some(Problem::Overlap)),
            None if is_inside(folder, &target.never_inside) => Ok(Some(Problem::OtherProgram)),
            None if is_ready_made(folder, target) => Ok(Some(Problem::ReadyMade)),
            found => Ok(found),
        }
    });
    found.collect()
}

/// Whether the folder, or one above it, has one of the signs. Also where a link leads.
fn is_inside(folder: &Path, signs: &[String]) -> bool {
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let above = folder.ancestors().chain(real.ancestors());
    above.into_iter().any(|above| signs.iter().any(|sign| above.join(sign).exists()))
}

fn is_ready_made(folder: &Path, target: &Target) -> bool {
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    [folder, &real].iter().any(|folder| detect::lies_in(folder, &target.never_into))
}

fn is_offline(folder: &Path) -> Result<bool> {
    match drive_of(folder) {
        Err(Error::DestinationOffline(_)) => Ok(true),
        found => found.map(|_| false),
    }
}

/// Of a folder that is there.
fn folder_problem(vault: &Vault, folder: &Path, sources: &mut Sources) -> Result<Option<Problem>> {
    let refused = |checked: Result<()>| match checked {
        Err(Error::Refused(_)) => Ok(true),
        other => other.map(|()| false),
    };
    if refused(check_apart(folder, &[vault.root().to_path_buf()]))? {
        return Ok(Some(Problem::InVault));
    }
    if refused(check_apart(folder, sources.folders(folder)?))? {
        return Ok(Some(Problem::InSource));
    }
    Ok((!is_writable(folder)).then_some(Problem::ReadOnly))
}

/// The folders of all import sources, read once for each drive that is asked about.
struct Sources<'a> {
    vault: &'a Vault,
    known: Vec<(Volume, Vec<PathBuf>)>,
}

impl<'a> Sources<'a> {
    fn new(vault: &'a Vault) -> Self {
        Sources { vault, known: Vec::new() }
    }

    fn folders(&mut self, destination: &Path) -> Result<&[PathBuf]> {
        let here = drive::volume(destination)?;
        let at = match self.known.iter().position(|(volume, _)| *volume == here) {
            Some(at) => at,
            None => {
                let folders = source_folders(self.vault, &here)?;
                self.known.push((here, folders));
                self.known.len() - 1
            }
        };
        Ok(&self.known[at].1)
    }
}

/// The folders with the games, pictures and lists of every source that is still there. An
/// export changes lists without a question, so they matter as much as the games.
fn source_folders(vault: &Vault, destination: &Volume) -> Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for source in vault.catalog.source_places(destination)? {
        let beside = [usual_lists(&source), source.lists, source.media].concat();
        let files = || source.files.iter().chain(&beside);
        // Another card can have the path of a source that isn't connected any more. After an
        // export it has the same files as well, and those are the app's own copies.
        if !files().any(|file| file.exists()) {
            continue;
        }
        let around = files().filter_map(|file| file.parent()).collect();
        // Without a record that can be read, the files count as originals.
        let written: Vec<Manifest> = records_around(&around).filter_map(Result::ok).collect();
        let is_written = |file: &Path| written.iter().any(|record| record.has(file));
        if files().any(|file| file.exists() && !is_written(file)) {
            folders.extend(source.games.into_values());
            folders.extend(beside.iter().filter_map(|file| file.parent()).map(Path::to_path_buf));
        }
    }
    folders.retain(|folder| folder.is_dir());
    folders.sort();
    folders.dedup();
    Ok(folders)
}

/// Where a library of this product usually keeps its lists, for sources without a note of them.
fn usual_lists(source: &SourcePlace) -> Vec<PathBuf> {
    let mut lists = Vec::new();
    for target in rules::all().iter().filter(|target| target.product == source.product) {
        for folder in source.games.keys() {
            let game = ExportGame { folder: folder.clone(), ..Default::default() };
            let of_folder = target.lists.iter().map(|list| place(target, list, &game));
            lists.extend(of_folder.map(|list| source.root.join(list)));
        }
    }
    lists
}

/// Fails with the same words for every caller that goes on to write.
pub(super) fn check(vault: &Vault, places: &Places, target: &Target) -> Result<()> {
    let problems = problems(vault, places, target)?;
    for (folder, problem) in places.folders().zip(problems) {
        match problem {
            None => {}
            Some(Problem::Offline) => return Err(Error::DestinationOffline(folder.into())),
            Some(problem) => {
                let (folder, why) = (folder.display(), problem.text());
                return Err(Error::Refused(format!("{folder} can't take an export: {why}")));
            }
        }
    }
    Ok(())
}

/// A card's lock and a read-only mount show up here, without writing anything.
#[cfg(unix)]
fn is_writable(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: `path` is a C string that lives through the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// Windows has no such question. The first write finds out.
#[cfg(not(unix))]
fn is_writable(_folder: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::vault;
    use std::fs;

    #[test]
    fn the_vault_and_a_read_only_folder_cannot_take_an_export() {
        let (dir, vault) = vault();
        let inside = vault.root().join("roms");
        assert_eq!(problem(&vault, &inside).unwrap(), Some(Problem::InVault));
        assert_eq!(problem(&vault, dir.path()).unwrap(), Some(Problem::InVault));

        let free = dir.path().join("card");
        fs::create_dir(&free).unwrap();
        assert_eq!(problem(&vault, &free).unwrap(), None);
        assert_eq!(problem(&vault, &dir.path().join("gone")).unwrap(), Some(Problem::Offline));
    }

    #[test]
    fn an_imported_card_is_recognised_wherever_it_appears() {
        let (dir, vault) = vault();
        let card = dir.path().join("card");
        fixtures::write(&card, "ROMs/gb/Orbit.gb", b"orbit");
        fixtures::write(&card, "ES-DE/gamelists/gb/gamelist.xml", b"<gameList />");
        // The drive of the test appeared at another path when the card was imported.
        let now = drive::volume(&card).unwrap();
        let then = drive::Volume { mount: "/Volumes/OLD NAME".into(), ..now.clone() };
        let place = |path: &Path| {
            // A Mac shows its data drive at `/` as well.
            let below = path.strip_prefix(&now.mount).or_else(|_| path.strip_prefix("/"));
            then.mount.join(below.unwrap())
        };
        // Windows writes a canonical path in a form without the drive's own folder.
        let real = if cfg!(windows) { card.clone() } else { card.canonicalize().unwrap() };
        let entry = formats::model::SourceEntry {
            key: "gb/Orbit.gb".into(),
            folder: "gb".into(),
            path: place(&real.join("ROMs/gb/Orbit.gb")),
            ..Default::default()
        };
        let root = place(&real);
        let root = root.to_string_lossy();
        let source = vault.catalog.add_source_on(&then, "es-de", None, &root).unwrap();
        vault.catalog.keep_record(source, None, &entry).unwrap();
        assert_eq!(problem(&vault, &card).unwrap(), Some(Problem::InSource));
        // Only the list is left of it.
        fs::remove_dir_all(card.join("ROMs")).unwrap();
        assert_eq!(problem(&vault, &card).unwrap(), Some(Problem::InSource));
    }

    #[test]
    fn an_imported_library_is_never_an_export_destination() {
        let (dir, vault) = vault();
        let games = dir.path().join("old/ROMs/psx/Sea");
        fixtures::write(&games, "Voyage.chd", b"voyage");
        fs::create_dir(dir.path().join("old/out")).unwrap();
        let entry = formats::model::SourceEntry {
            key: "psx/Sea/Voyage.chd".into(),
            folder: "psx".into(),
            path: games.join("Voyage.chd"),
            ..Default::default()
        };
        let source = vault.catalog.add_source("es-de", None, "/old").unwrap();
        vault.catalog.keep_record(source, None, &entry).unwrap();
        let old = dir.path().join("old");
        assert_eq!(problem(&vault, &old).unwrap(), Some(Problem::InSource));
        assert_eq!(problem(&vault, &games).unwrap(), Some(Problem::InSource));
        assert_eq!(problem(&vault, &old.join("out")).unwrap(), None);
        // Another card with the same path, after the old one is gone.
        fs::remove_dir_all(old.join("ROMs")).unwrap();
        assert_eq!(problem(&vault, &old).unwrap(), None);
    }
}
