//! Copies the files of many games safely: to a temporary place first, compared with their
//! source, and only then under their final names. `crate::copy` does the same for one file
//! whose hash is known already.

use super::known::Held;
use super::source::SourceFile;
use crate::catalog::files::{FileHash, FileKind, NewFile};
use crate::copy::Present;
use crate::drive::size_on_drive;
use crate::durable;
use crate::error::IoPath;
use crate::file_names::{self, ANY_DRIVE, Planned, composed};
use crate::hash;
use crate::health::modified;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const CHUNK: usize = 1 << 20;
/// The files that are about to get their final name.
const MOVES: &str = "moves.json";
/// Holds an empty file for every name that the running batch will use.
const NAMES: &str = "names";
/// Far more games of one name than anyone has.
const TRIES: u32 = 1000;

/// Why a file was not copied.
#[derive(Debug)]
pub(super) enum Failure {
    /// Only this file: it can't be read, or it changed. The rest goes on.
    File(String),
    /// Nothing more can be done now: stopped, no space, or a drive is gone.
    Stop(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure::Stop(error)
    }
}

/// Bytes done so far, for the whole job.
pub(super) struct Meter<'a> {
    pub progress: &'a dyn Progress,
    pub done: u64,
    pub total: u64,
    /// Smallest amount a file takes in the vault. The plan counts in blocks as well.
    pub block: u64,
}

impl Meter<'_> {
    pub fn report(&self, stage: &str, more: u64, name: &str) -> Result<()> {
        let done = self.done + more;
        self.progress.report(stage, done, self.total.max(done), name);
        self.progress.check()
    }
}

/// A copy with the same bytes as its source, still in the temporary folder.
#[derive(Debug)]
pub(super) struct Staged {
    pub temp: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub sha256: String,
}

impl Staged {
    /// A copy that puts a lost file back goes to that file's place. For any other the path is
    /// still to be chosen.
    pub fn ready(self, kind: FileKind, lost: Option<Held>) -> Ready {
        let Staged { temp, size, mtime, sha256 } = self;
        let (lost, path) = lost.map(|held| (held.id, held.path)).unzip();
        let path = path.unwrap_or_default();
        let file = NewFile { path, kind, size, mtime, sha256: Some(sha256) };
        Ready { temp, file, lost, hashes: Vec::new() }
    }
}

/// A copy that has a path to go to.
#[derive(Debug)]
pub(super) struct Ready {
    pub temp: PathBuf,
    pub file: NewFile,
    /// The file of the catalog that gets its bytes back.
    pub lost: Option<i64>,
    pub hashes: Vec<FileHash>,
}

/// The temporary folder of one import. It is on the vault's drive, so that the last step is
/// a rename.
pub(super) struct Stage<'a> {
    vault: &'a Vault,
    operation: i64,
    folder: PathBuf,
    count: u64,
    /// Paths that files of the running batch will get, with one spelling for names that
    /// a drive takes for the same.
    reserved: HashSet<String>,
    /// What the vault's folders held before, and every name given out since.
    present: Present,
}

/// A file on its way to its final name, relative to the vault.
#[derive(Debug, Serialize, Deserialize)]
struct Move {
    path: String,
    size: u64,
    /// Its name in the temporary folder.
    temp: String,
}

/// The names a game or picture would like to have. Paths are relative to the vault.
pub(super) struct Wanted {
    pub files: Vec<String>,
    /// How many parts of the paths are the game's own folder, when it has one. Nothing else
    /// may be in it.
    pub own_folder: Option<usize>,
}

fn folder_of(vault: &Vault, operation: i64) -> Result<PathBuf> {
    vault.resolve(&format!("cache/import-{operation}"))
}

impl<'a> Stage<'a> {
    /// Starts with an empty folder. What a crash left behind is removed.
    pub fn new(vault: &'a Vault, operation: i64) -> Result<Stage<'a>> {
        clean_up(vault, operation)?;
        let folder = folder_of(vault, operation)?;
        fs::create_dir_all(&folder).at(&folder)?;
        let (count, reserved, present) = (0, HashSet::new(), Present::default());
        Ok(Stage { vault, operation, folder, count, reserved, present })
    }

    /// Copies one file and reads the copy again to compare it.
    pub fn copy(
        &mut self,
        source: &SourceFile,
        meter: &mut Meter,
    ) -> std::result::Result<Staged, Failure> {
        self.count += 1;
        let temp = self.folder.join(format!("{}.part", self.count));
        let result = copy(source, &temp, meter);
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        meter.done += size_on_drive(source.size, meter.block);
        result
    }

    /// Final paths for the files of one game or picture. `candidate(1)` is the first choice.
    /// Nothing that exists is ever replaced.
    pub fn choose(
        &mut self,
        candidate: impl Fn(u32) -> Wanted,
    ) -> std::result::Result<Vec<String>, Failure> {
        for number in 1..=TRIES {
            let wanted = candidate(number);
            let files = wanted.files.iter();
            let planned: Vec<Planned> =
                files.map(|path| Planned { path: composed(path), locked: false }).collect();
            let names = file_names::plan(&planned, ANY_DRIVE);
            if !names.clashes.is_empty() {
                let text = "two of its files would have the same name in the vault";
                return Err(Failure::File(text.into()));
            }
            let own_folder = wanted
                .own_folder
                .zip(names.paths.first())
                .map(|(depth, path)| path.split('/').take(depth).collect::<Vec<_>>().join("/"));
            let mut is_free = match &own_folder {
                Some(folder) => self.reserve(folder, true)?,
                None => true,
            };
            for path in &names.paths {
                is_free = is_free && self.reserve(path, false)?;
            }
            if is_free {
                for path in names.paths.iter().chain(&own_folder) {
                    self.reserved.insert(file_names::key(path, ANY_DRIVE));
                    self.present.add(path);
                }
                return Ok(names.paths);
            }
        }
        Err(Failure::File("the vault's drive has no free name for its files".into()))
    }

    /// Whether the path is free and now belongs to the caller. `Straße` and `STRASSE` are one
    /// name on some drives and two on others, so the drive itself is asked, with an empty file.
    fn reserve(&mut self, path: &str, is_folder: bool) -> std::result::Result<bool, Failure> {
        if self.reserved.contains(&file_names::key(path, ANY_DRIVE))
            || self.vault.root().join(path).symlink_metadata().is_ok()
            || self.vault.catalog.is_taken(path)?
            || self.present.has(self.vault, path)?
        {
            return Ok(false);
        }
        let place = self.folder.join(NAMES).join(path);
        let made = fs::create_dir_all(place.parent().unwrap_or(&place)).and_then(|()| {
            if is_folder { fs::create_dir(&place) } else { File::create_new(&place).map(drop) }
        });
        match made {
            Ok(()) => Ok(true),
            // The second one: a game's folder has the name of another game's file.
            Err(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::NotADirectory) => {
                Ok(false)
            }
            Err(e) if is_bad_name(&e) => {
                let text = format!("the vault's drive can't hold the name {path}");
                Err(Failure::File(text))
            }
            Err(source) => Err(Failure::Stop(Error::Io { path: place, source })),
        }
    }

    /// Gives the copies their final names. Until [`Stage::committed`] a crash can still
    /// find them.
    pub fn place<'r>(&self, files: impl Iterator<Item = &'r Ready> + Clone) -> Result<()> {
        let to_move = |ready: &Ready| Move {
            path: ready.file.path.clone(),
            size: ready.file.size,
            temp: ready.temp.file_name().unwrap_or_default().to_string_lossy().into(),
        };
        let moves: Vec<Move> = files.clone().map(to_move).collect();
        let list = self.folder.join(MOVES);
        let text = serde_json::to_vec(&moves).map_err(|e| Error::Invalid(e.to_string()))?;
        let mut file = File::create(&list).at(&list)?;
        file.write_all(&text).and_then(|()| durable::hand_over(&file)).at(&list)?;
        // The copies and the list, before the first of them moves.
        durable::names(self.vault.root(), [list.as_path()])?;
        let mut moved = Vec::new();
        for Ready { temp, file, .. } in files {
            let to = self.vault.resolve(&file.path)?;
            let folder = to.parent().unwrap_or(self.vault.root());
            fs::create_dir_all(folder).at(folder)?;
            durable::rename(temp, &to)?;
            moved.extend([temp.clone(), to]);
        }
        // The new names, before the catalog lists them.
        durable::names(self.vault.root(), moved.iter().map(PathBuf::as_path))
    }

    /// The catalog lists the files now, except those of games it `refused`. These go again.
    pub fn committed(&mut self, refused: bool) -> Result<()> {
        self.reserved.clear();
        // What stays only makes a few names unavailable.
        let _ = fs::remove_dir_all(self.folder.join(NAMES));
        if refused {
            remove_leftovers(self.vault, self.operation)?;
        }
        let list = self.folder.join(MOVES);
        fs::remove_file(&list).at(&list)
    }
}

/// macOS refuses characters that it doesn't know, and a card that came from elsewhere can have them.
fn is_bad_name(error: &std::io::Error) -> bool {
    const ILLEGAL_BYTE_SEQUENCE: i32 = if cfg!(target_os = "macos") { 92 } else { 84 };
    error.kind() == ErrorKind::InvalidFilename
        || cfg!(unix) && error.raw_os_error() == Some(ILLEGAL_BYTE_SEQUENCE)
}

/// Unfinished copies of an import with their sizes. `clean_up` removes exactly these.
pub(super) fn leftovers(vault: &Vault, operation: i64) -> Result<Vec<(PathBuf, u64)>> {
    let folder = folder_of(vault, operation)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // macOS keeps a `._` file beside each one on a card, and removes it with that one.
        if name.ends_with(".part") && !name.starts_with("._") {
            found.push((entry.path(), entry.metadata().map_or(0, |about| about.len())));
        }
    }
    // Files that got their final name, but not their line in the catalog.
    let moves = fs::read(folder.join(MOVES)).unwrap_or_default();
    for planned in serde_json::from_slice::<Vec<Move>>(&moves).unwrap_or_default() {
        let path = vault.resolve(&planned.path)?;
        // While the copy waits in the temporary folder, a file at its place is someone else's.
        let is_ours = !folder.join(&planned.temp).exists()
            && fs::symlink_metadata(&path).is_ok_and(|about| about.len() == planned.size);
        if is_ours && vault.catalog.file_at(&planned.path)?.is_none() {
            found.push((path, planned.size));
        }
    }
    Ok(found)
}

/// Removes the unfinished copies of an import. Finished games stay.
pub(super) fn clean_up(vault: &Vault, operation: i64) -> Result<()> {
    remove_leftovers(vault, operation)?;
    let folder = folder_of(vault, operation)?;
    match fs::remove_dir_all(&folder) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).at(folder),
        _ => Ok(()),
    }
}

fn remove_if_there(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e).at(path),
        _ => Ok(()),
    }
}

fn remove_leftovers(vault: &Vault, operation: i64) -> Result<()> {
    for (path, _) in leftovers(vault, operation)? {
        remove_if_there(&path)?;
        // Folders made for the file go too. `roms` and the like stay.
        let made = path.ancestors().skip(1).take_while(|f| f.parent() != Some(vault.root()));
        for folder in made {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    Ok(())
}

fn copy(source: &SourceFile, temp: &Path, meter: &Meter) -> std::result::Result<Staged, Failure> {
    let name = source.path.file_name().unwrap_or_default().to_string_lossy();
    let unreadable = |e: std::io::Error| Failure::File(format!("it can't be read: {e}"));
    let unwritable = |e: std::io::Error| match e.kind() {
        // The limit of FAT32. The drive still takes smaller files.
        ErrorKind::FileTooLarge => Failure::File("it is too large for the vault's drive".into()),
        _ => Failure::Stop(Error::Io { path: temp.into(), source: e }),
    };
    let mut from = File::open(&source.path).map_err(unreadable)?;
    let check_unchanged = |about: std::io::Result<fs::Metadata>| {
        let about = about.map_err(unreadable)?;
        let same_time = about.modified().map_or(true, |time| time == source.modified);
        match about.len() == source.size && same_time {
            true => Ok(()),
            false => Err(Failure::File("it changed after the scan".into())),
        }
    };
    check_unchanged(from.metadata())?;

    let mut to = File::create(temp).map_err(unwritable)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK.min(source.size as usize + 1)];
    let mut size = 0;
    loop {
        meter.report("copying", size, &name)?;
        let read = match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(unreadable(e)),
        };
        to.write_all(&buffer[..read]).map_err(unwritable)?;
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    // The time travels along. It tells the next import that nothing changed.
    let _ = to.set_modified(source.modified);
    durable::hand_over(&to).map_err(unwritable)?;
    drop(to);
    check_unchanged(fs::metadata(&source.path))?;

    meter.report("checking", size, &name)?;
    let sha256 = hash::hex(&hasher.finalize());
    if hash::sha256(temp, meter.progress)? != sha256 {
        return Err(Failure::File("the copy differs from the original".into()));
    }
    let about = fs::metadata(temp).map_err(unwritable)?;
    Ok(Staged { temp: temp.into(), size, mtime: modified(&about), sha256 })
}
