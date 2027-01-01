//! The vault folder: create, open, lock, and paths inside it.
//!
//! ```text
//! library.sqlite   the catalog
//! roms/<system>/   bios/<system>/   configs/<emulator>/<preset>/   media/<system>/<kind>/
//! backups/         snapshots of the catalog
//! databases/       game databases that the person added
//! cache/           can be deleted at any time
//! ```

use crate::catalog::files::{FileKind, check_relative};
use crate::catalog::{Catalog, FILE_NAME};
use crate::drive::within;
use crate::error::IoPath;
use crate::reference::database_files;
use crate::{Error, Result, backup, bin, manage};
use formats::model::MediaType;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;

/// Folders with managed files. `backups`, `databases` and `cache` hold nothing the catalog
/// lists.
pub const FILE_FOLDERS: [&str; 5] = ["roms", "bios", "configs", "media", "saves"];
const LOCK_NAME: &str = ".vault.lock";

/// An open vault. Work in the background takes its own [`Vault::handle`].
pub struct Vault {
    root: PathBuf,
    id: String,
    pub catalog: Catalog,
    /// Takes files into the computer's bin. Tests have their own.
    pub bin: fn(&Path) -> io::Result<()>,
    lock: Arc<Lock>,
    /// The catalog that was opened, to notice another one at its path.
    file: FileId,
}

/// How much of the drive a vault takes, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub games: u64,
    pub media: u64,
    /// With everything else, such as BIOS files, backups and the catalog.
    pub total: u64,
}

impl Vault {
    /// Creates a vault in a new or empty folder.
    pub fn create(root: &Path) -> Result<Vault> {
        fs::create_dir_all(root).at(root)?;
        for entry in fs::read_dir(root).at(root)? {
            // Hidden files, such as `.DS_Store`, are no reason to refuse.
            if !entry.at(root)?.file_name().to_string_lossy().starts_with('.') {
                return Err(Error::Refused(format!("the folder is not empty: {}", root.display())));
            }
        }
        let lock = lock(root)?;
        let catalog = Catalog::create(&root.join(FILE_NAME))?;
        let id = uuid::Uuid::new_v4().to_string();
        catalog.set_meta("vault_id", &id)?;
        catalog.search_versions()?;
        for folder in FILE_FOLDERS {
            fs::create_dir(root.join(folder)).at(root.join(folder))?;
        }
        let file = file_id(&root.join(FILE_NAME))?;
        let lock = Arc::new(lock);
        Ok(Vault { root: root.to_path_buf(), id, catalog, bin: bin::put, lock, file })
    }

    /// Opens a vault wherever it is now. Takes a backup before it updates an older catalog.
    pub fn open(root: &Path) -> Result<Vault> {
        check_present(root)?;
        Self::open_locked(root, lock(root)?)
    }

    pub(crate) fn open_locked(root: &Path, lock: Lock) -> Result<Vault> {
        let vault = Self::connect(root, Arc::new(lock))?;
        if vault.catalog.is_older()? {
            backup::take(&vault)?;
            vault.catalog.migrate()?;
        }
        vault.catalog.search_versions()?;
        vault.catalog.interrupt_operations()?;
        manage::recover(&vault)?;
        Ok(vault)
    }

    /// The same open vault again, with a connection of its own for another thread. Another vault
    /// can be at its path by now, and that one isn't locked.
    pub fn handle(&self) -> Result<Vault> {
        self.check_present()?;
        let mut handle = Self::connect(&self.root, self.lock.clone())?;
        (handle.bin, handle.file) = (self.bin, self.file);
        Ok(handle)
    }

    fn connect(root: &Path, lock: Arc<Lock>) -> Result<Vault> {
        let catalog = Catalog::connect(&root.join(FILE_NAME))?;
        let id = catalog
            .meta("vault_id")?
            .ok_or_else(|| Error::CatalogDamaged("it has no vault id".into()))?;
        let file = file_id(&root.join(FILE_NAME))?;
        Ok(Vault { root: root.to_path_buf(), id, catalog, bin: bin::put, lock, file })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Stays the same when the vault moves.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Where a file of the catalog, or one of the vault's own folders, is now. Refuses a path
    /// that a link takes out of the vault.
    pub fn resolve(&self, path: &str) -> Result<PathBuf> {
        check_relative(path)?;
        let mut place = self.root.clone();
        for part in path.split('/') {
            place.push(part);
            // Only a link needs the closer look, which would take most of a health check.
            if place.is_symlink() {
                return within(&self.root, path).map_err(|error| match error {
                    Error::Refused(_) => {
                        let text = format!("a link leads out of the vault at {}", place.display());
                        Error::Refused(text)
                    }
                    error => error,
                });
            }
        }
        Ok(place)
    }

    /// Bytes of all managed files, the catalog, its backups, the added databases and the cache.
    pub fn size(&self) -> Result<Size> {
        let managed = self.catalog.file_bytes()?;
        let of = |kind| managed.iter().find(|(one, _)| *one == kind).map_or(0, |(_, size)| *size);
        let mut bytes = managed.iter().map(|(_, size)| size).sum::<u64>();
        let mut folders =
            ["backups", database_files::FOLDER, "cache"].map(|f| self.root.join(f)).to_vec();
        for entry in fs::read_dir(&self.root).at(&self.root)?.flatten() {
            bytes +=
                entry.metadata().map_or(0, |about| if about.is_file() { about.len() } else { 0 });
        }
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                match entry.metadata() {
                    Ok(about) if about.is_dir() => folders.push(entry.path()),
                    Ok(about) => bytes += about.len(),
                    Err(_) => {}
                }
            }
        }
        Ok(Size { games: of(FileKind::Rom), media: of(FileKind::Media), total: bytes })
    }

    /// Fails when the vault's drive or folder is gone, or was swapped. Ask before taking a file
    /// for missing.
    pub fn check_present(&self) -> Result<()> {
        self.presence()()
    }

    /// The same check without the vault, for a caller that can't hold on to it meanwhile.
    pub fn presence(&self) -> impl Fn() -> Result<()> + use<> {
        let (root, file) = (self.root.clone(), self.file);
        // Holding the lock itself would keep a vault busy that is closed meanwhile.
        let lock = Arc::downgrade(&self.lock);
        move || {
            check_present(&root)?;
            let is_alive = lock.upgrade().is_none_or(|lock| lock.is_alive());
            if is_alive && file_id(&root.join(FILE_NAME))? == file {
                return Ok(());
            }
            Err(match volume(&root) {
                Some(_) => Error::DriveOffline(root.clone()),
                None => Error::VaultMissing(root.clone()),
            })
        }
    }
}

impl Drop for Vault {
    /// SQLite tidies up its log when it closes. On a drive that is gone, that reads memory which
    /// belongs to no file anymore, and the system ends the app.
    fn drop(&mut self) {
        if !self.lock.is_alive() {
            self.catalog.leave_log();
        }
    }
}

/// Folder for media of one kind, relative to the vault.
pub fn media_folder(system: &str, kind: MediaType) -> String {
    format!("media/{system}/{}", kind.folder())
}

/// Tells why there is no vault to open at `root`.
pub fn check_present(root: &Path) -> Result<()> {
    if root.join(FILE_NAME).is_file() {
        return Ok(());
    }
    if volume(root).is_some_and(|volume| is_unmounted(&volume)) {
        return Err(Error::DriveOffline(root.to_path_buf()));
    }
    // Without its catalog but with backups, the vault can still be saved.
    if !backup::list(root)?.is_empty() {
        return Err(Error::CatalogDamaged(format!("{FILE_NAME} is missing")));
    }
    Err(Error::VaultMissing(root.to_path_buf()))
}

/// The folder where the drive of `path` appears, for drives that can be unplugged. On Windows
/// that is each one but the drive with the system.
fn volume(path: &Path) -> Option<PathBuf> {
    let mut parts = path.components();
    let first = parts.next()?;
    if let Component::Prefix(prefix) = first {
        let own = std::env::var("SystemDrive").unwrap_or_default();
        let is_own = match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                own.bytes().next().is_some_and(|own| own.eq_ignore_ascii_case(&letter))
            }
            _ => false,
        };
        return (!is_own).then(|| Path::new(&first).join(Component::RootDir));
    }
    let names: Vec<&str> = parts.filter_map(|p| p.as_os_str().to_str()).collect();
    let depth = match names[..] {
        ["Volumes" | "mnt", _, ..] => 2,
        ["run", "media", _, _, ..] => 4,
        ["media", _, _, ..] => 3,
        _ => return None,
    };
    Some(Path::new("/").join(names[..depth].iter().collect::<PathBuf>()))
}

/// The name of the drive that `path` is on, for drives that can be unplugged.
pub fn volume_name(path: &Path) -> Option<String> {
    let volume = volume(path)?;
    let name = volume.file_name().unwrap_or(volume.as_os_str());
    Some(name.to_string_lossy().into_owned())
}

/// Linux may leave the empty folder of a drive behind.
fn is_unmounted(volume: &Path) -> bool {
    fs::read_dir(volume).map_or(true, |mut entries| entries.next().is_none())
}

/// Tells a file from another one at the same path, as long as it is open.
type FileId = (u64, u64);

fn file_id(path: &Path) -> Result<FileId> {
    let about = fs::metadata(path).at(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((about.dev(), about.ino()))
    }
    // The number of a file isn't in the standard library yet. Two catalogs were not made in the
    // same moment.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Ok((about.creation_time(), 0))
    }
}

/// Keeps a vault to one app. The system releases it when the app crashes.
pub(crate) struct Lock(File);

impl Lock {
    /// A drive that was away for a moment has the same files again, but what was open on it
    /// stays dead.
    fn is_alive(&self) -> bool {
        self.0.metadata().is_ok()
    }
}

impl Drop for Lock {
    /// Closing the file isn't enough: a program that the app starts at this moment shares the
    /// open file until it runs, and would keep the vault locked.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) fn lock(root: &Path) -> Result<Lock> {
    let path = root.join(LOCK_NAME);
    let file = File::options().create(true).write(true).truncate(false).open(&path).at(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(Lock(file)),
        Err(TryLockError::WouldBlock) => Err(Error::AlreadyOpen),
        Err(TryLockError::Error(source)) => Err(Error::Io { path, source }),
    }
}

#[cfg(test)]
mod tests;
