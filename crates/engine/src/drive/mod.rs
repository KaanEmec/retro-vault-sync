//! Drives, and what must be known about a folder on one before writing, and again right before.

use crate::error::IoPath;
use crate::file_names::FileSystem;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

mod parse;
mod system;
#[cfg(test)]
mod tests;

/// A share that is gone can block every call for minutes.
const PATIENCE: Duration = Duration::from_secs(10);

/// A mounted drive or network share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    pub name: String,
    pub mount: PathBuf,
    /// As the operating system names it, such as `msdos`, `vfat`, `exfat` or `smbfs`.
    pub file_system: String,
    /// Device or share, without any login.
    pub source: String,
    pub removable: bool,
    pub network: bool,
    /// `None` when the drive doesn't answer. That is offline, not empty or full.
    pub space: Option<Space>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
    /// Smallest amount a file takes.
    pub block: u64,
}

pub fn drives() -> Result<Vec<Drive>> {
    system::drives()
}

/// The drive that holds the folder `path`, with its free space.
pub fn drive_of(path: &Path) -> Result<Drive> {
    let path = path.to_path_buf();
    reachable(&path.clone(), PATIENCE, move || {
        if !std::fs::metadata(&path)?.is_dir() {
            return Err(ErrorKind::NotADirectory.into());
        }
        // A dead share can still have cached metadata.
        std::fs::read_dir(&path)?.next().transpose()?;
        system::drive_of(&path)
    })
}

/// Runs `look` with a time limit. Whatever stops it, short of a refusal by the system,
/// means the destination isn't there.
fn reachable<T: Send + 'static>(
    path: &Path,
    patience: Duration,
    look: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(look()));
    match receiver.recv_timeout(patience) {
        Ok(Ok(found)) => Ok(found),
        Ok(Err(e))
            if matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::NotADirectory) =>
        {
            Err(e).at(path)
        }
        _ => Err(Error::DestinationOffline(path.to_path_buf())),
    }
}

/// Tells one folder on one volume from the same path on another card or an unmounted share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub path: PathBuf,
    /// Volume UUID or serial number; the share's address where there is none.
    pub volume: String,
    pub total: u64,
    pub network: bool,
}

/// A drive, and where it appears now. Two cards can take turns at one path, and one card can
/// appear at two.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Volume {
    /// As in [`Identity`].
    pub id: String,
    pub mount: PathBuf,
}

impl Volume {
    /// Whether the drive with this id is this one. `None` when one of the two has no id of its
    /// own, as a zero serial number and the name of a device say nothing about which drive it is.
    pub fn is_drive(&self, id: &str) -> Option<bool> {
        let is_known = |id: &str| {
            id.contains(|c| !matches!(c, '0' | '-'))
                && !id.starts_with("/dev/")
                && !id.ends_with(r":\")
        };
        (is_known(&self.id) && is_known(id)).then(|| self.id == id)
    }
}

pub fn volume(path: &Path) -> Result<Volume> {
    let drive = drive_of(path)?;
    Ok(Volume { id: id(&drive), mount: drive.mount })
}

fn id(drive: &Drive) -> String {
    system::volume_id(drive).unwrap_or_else(|| drive.source.clone())
}

pub fn identity(path: &Path) -> Result<Identity> {
    let drive = drive_of(path)?;
    Ok(Identity {
        volume: id(&drive),
        total: drive.space.map_or(0, |s| s.total),
        network: drive.network,
        path: path.to_path_buf(),
    })
}

/// Right before writing: the folder is still the one that was previewed.
pub fn check_same(previewed: &Identity) -> Result<()> {
    compare(previewed, identity(&previewed.path)?)
}

/// Whether an error is about one file, because the destination itself still answers.
pub(crate) fn is_one_file(error: &Error, root: &Path) -> bool {
    matches!(error, Error::Io { .. }) && std::fs::read_dir(root).is_ok()
}

fn compare(previewed: &Identity, now: Identity) -> Result<()> {
    if *previewed == now {
        Ok(())
    } else if previewed.network && !now.network {
        // The empty folder a share leaves behind when it is unmounted.
        Err(Error::DestinationOffline(now.path))
    } else {
        Err(Error::Refused(format!(
            "the drive at {} was changed after the preview",
            now.path.display()
        )))
    }
}

/// Space `size` bytes take in files of their own on a drive with this block size.
pub fn size_on_drive(size: u64, block: u64) -> u64 {
    size.div_ceil(block.max(1)).saturating_mul(block)
}

/// Used when a drive or share doesn't say, or says nonsense: the usual default of the
/// format for that size, and 128 KiB when the format is unknown, so as not to promise room.
pub fn usual_block(file_system: &str, total: u64) -> u64 {
    const GIB: u64 = 1 << 30;
    let kib = match FileSystem::parse(file_system) {
        Some(FileSystem::Fat32) if total <= 8 * GIB => 4,
        Some(FileSystem::Fat32) if total <= 16 * GIB => 8,
        Some(FileSystem::Fat32) if total <= 32 * GIB => 16,
        Some(FileSystem::Fat32) => 32,
        Some(FileSystem::ExFat) if total <= 32 * GIB => 32,
        Some(FileSystem::Ntfs | FileSystem::Apfs | FileSystem::Ext4) => 4,
        _ => 128,
    };
    kib * 1024
}

fn space(file_system: &str, total: u64, free: u64, reported_block: u64) -> Space {
    let sane = reported_block.is_power_of_two() && (512..=32 << 20).contains(&reported_block);
    let block = if sane { reported_block } else { usual_block(file_system, total) };
    Space { total, free, block }
}

/// Whether one file of this size can exist there. FAT32 stops one byte short of 4 GiB.
pub fn file_fits(file_system: &str, size: u64) -> bool {
    FileSystem::parse(file_system) != Some(FileSystem::Fat32) || size <= u64::from(u32::MAX)
}

/// Refuses a destination that is, holds or lies in the vault or an import source,
/// however the folders are linked.
pub fn check_apart(destination: &Path, protected: &[PathBuf]) -> Result<()> {
    let destination = resolved(destination)?;
    for folder in protected {
        let folder = resolved(folder)?;
        if inside(&destination, &folder) || inside(&folder, &destination) {
            return Err(Error::Refused(format!(
                "{} overlaps {}, which must not be written to",
                destination.display(),
                folder.display()
            )));
        }
    }
    Ok(())
}

/// The real path, also when its end doesn't exist yet.
pub(super) fn resolved(path: &Path) -> Result<PathBuf> {
    for existing in path.ancestors() {
        match existing.canonicalize() {
            Ok(real) => {
                let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
                return Ok(real.components().chain(rest.components()).collect());
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).at(existing),
        }
    }
    Ok(path.to_path_buf())
}

fn inside(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder) || path.ancestors().any(|a| same_folder(a, folder))
}

/// Catches spellings that differ in case on drives that ignore it.
#[cfg(unix)]
fn same_folder(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |p: &Path| std::fs::metadata(p).map(|m| (m.dev(), m.ino())).ok();
    id(a).is_some_and(|a| Some(a) == id(b))
}

/// Windows already returns the stored spelling from `canonicalize`.
#[cfg(not(unix))]
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
}

/// Where to write `relative` (with `/`) below `root`. Fails when the path, or a link on the
/// way, leads outside. Call it again right before writing, as links can change.
pub fn within(root: &Path, relative: &str) -> Result<PathBuf> {
    follow(root, relative)?.map_err(|_| outside(root, relative))
}

/// Where a link on the way to `relative` leads, when that isn't below `root`.
pub fn link_out(root: &Path, relative: &str) -> Option<PathBuf> {
    follow(root, relative).ok()?.err()
}

fn outside(root: &Path, relative: &str) -> Error {
    Error::Refused(format!("{relative:?} would be written outside {}", root.display()))
}

/// The path, or the target of the first link that leaves `root`.
fn follow(root: &Path, relative: &str) -> Result<std::result::Result<PathBuf, PathBuf>> {
    let real_root = root.canonicalize().at(root)?;
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        let mut components = Path::new(part).components();
        match (components.next(), components.next()) {
            (Some(Component::Normal(name)), None) if name == part => path.push(part),
            _ => return Err(outside(root, relative)),
        }
        match std::fs::symlink_metadata(&path) {
            Ok(found) if found.is_symlink() => {
                // A link that leads nowhere can't be judged. A card of another computer has them.
                let Ok(target) = path.canonicalize() else {
                    let target = std::fs::read_link(&path).at(&path)?;
                    return Ok(Err(path.with_file_name("").join(target)));
                };
                if !inside(&target, &real_root) {
                    return Ok(Err(target));
                }
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).at(&path),
        }
    }
    Ok(Ok(path))
}

/// Asks to close any of these programs that is running, such as a launcher that would
/// overwrite its lists on exit.
pub fn check_closed(programs: &[String]) -> Result<()> {
    if programs.is_empty() {
        return Ok(());
    }
    let running = system::processes().at("the list of running programs")?;
    match programs.iter().find(|name| running.iter().any(|p| parse::is_program(p, name))) {
        Some(name) => Err(Error::Refused(format!("close {name} first"))),
        None => Ok(()),
    }
}
