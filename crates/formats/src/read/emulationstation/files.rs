//! Finds files below the chosen folder. A list is text from anywhere, so nothing it names
//! is followed out of the library.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// The names in one folder, by their lower case form.
type Names = HashMap<String, Vec<String>>;

pub(super) struct Files {
    /// Canonical folders that nothing may lead out of.
    bases: Vec<PathBuf>,
    listed: HashMap<PathBuf, Names>,
}

impl Files {
    pub fn new(bases: &[&Path]) -> Files {
        let bases = bases.iter().filter_map(|base| base.canonicalize().ok()).collect();
        Files { bases, listed: HashMap::new() }
    }

    /// `relative` below `from`, spelled as on the disk. The launchers that run on FAT or ignore
    /// case still find a file when only the case differs, so we do too.
    pub fn find(&mut self, from: &Path, relative: &str) -> Option<PathBuf> {
        let mut path = from.to_path_buf();
        for part in Path::new(relative).components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    path.pop();
                }
                Component::Normal(name) => {
                    let name = name.to_str()?;
                    let found = self.names(&path).get(&name.to_lowercase())?;
                    let same = found.iter().find(|n| *n == name).or_else(|| found.first())?;
                    path.push(same);
                }
                Component::RootDir | Component::Prefix(_) => return None,
            }
        }
        let real = path.canonicalize().ok()?;
        self.bases.iter().any(|base| real.starts_with(base)).then_some(path)
    }

    /// A path of the device, such as `/userdata/roms/psx/a.chd`: the longest end of it that
    /// exists below `from`.
    pub fn find_device(&mut self, from: &Path, absolute: &str) -> Option<PathBuf> {
        let parts: Vec<&str> = absolute.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        (0..parts.len()).find_map(|skip| self.find(from, &parts[skip..].join("/")))
    }

    fn names(&mut self, folder: &Path) -> &Names {
        self.listed.entry(folder.to_path_buf()).or_insert_with(|| {
            let mut names = Names::new();
            for name in sorted(folder) {
                names.entry(name.to_lowercase()).or_default().push(name);
            }
            names
        })
    }
}

/// The names in a folder, in a stable order. Empty when it can't be read.
pub(super) fn sorted(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries.filter_map(|e| e.file_name().into_string().ok()).collect();
    names.sort();
    names
}

/// A whole file, unless it is larger than any list or settings file can be.
pub(super) fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    const LIMIT: u64 = 256 * 1024 * 1024;
    let mut bytes = Vec::new();
    // Not a pipe or a device, which would never end.
    if !fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    fs::File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    match bytes.len() as u64 > LIMIT {
        true => Err(std::io::Error::other("too large")),
        false => Ok(bytes),
    }
}
