use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

#[derive(Clone, PartialEq)]
struct Entry {
    size: u64,
    /// Not kept for folders: their time moves with every added or removed child,
    /// which is reported anyway.
    modified: Option<SystemTime>,
    sha256: [u8; 32],
}

/// What a folder held at one moment.
pub struct Snapshot(BTreeMap<String, Entry>);

/// Paths relative to the folder, with `/`. Folders end in `/`.
#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// The content differs.
    pub changed: Vec<String>,
    /// The modification time differs.
    pub touched: Vec<String>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        *self == Diff::default()
    }
}

impl Snapshot {
    /// Records everything below `root`. Links are recorded, not followed.
    pub fn take(root: &Path) -> Snapshot {
        let mut entries = BTreeMap::new();
        walk(root, "", &mut entries).expect("read the folder for a snapshot");
        Snapshot(entries)
    }

    /// What happened between `self` and `after`.
    pub fn diff(&self, after: &Snapshot) -> Diff {
        let mut diff = Diff::default();
        for (path, old) in &self.0 {
            let Some(new) = after.0.get(path) else {
                diff.removed.push(path.clone());
                continue;
            };
            if (old.size, old.sha256) != (new.size, new.sha256) {
                diff.changed.push(path.clone());
            }
            if old.modified != new.modified {
                diff.touched.push(path.clone());
            }
        }
        let new = after.0.keys().filter(|path| !self.0.contains_key(*path));
        diff.added.extend(new.cloned());
        diff
    }
}

fn walk(folder: &Path, prefix: &str, entries: &mut BTreeMap<String, Entry>) -> io::Result<()> {
    for child in fs::read_dir(folder)? {
        let child = child?;
        let path = child.path();
        let mut name = format!("{prefix}{}", child.file_name().to_string_lossy());
        let meta = fs::symlink_metadata(&path)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        if meta.is_dir() {
            name.push('/');
            walk(&path, &name, entries)?;
        } else if meta.is_symlink() {
            hash.update(fs::read_link(&path)?.to_string_lossy().as_bytes());
        } else {
            size = io::copy(&mut File::open(&path)?, &mut hash)?;
        }
        let modified = if meta.is_dir() { None } else { Some(meta.modified()?) };
        let entry = Entry { size, modified, sha256: hash.finalize().into() };
        entries.insert(name, entry);
    }
    Ok(())
}
