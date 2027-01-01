//! The arcade list that the person chose: a DAT file, which may not be shipped with the app.

use crate::catalog::Catalog;
use crate::error::IoPath;
use crate::{Error, Result, hash};
use formats::arcade::SetList;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

struct Last {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
    list: Arc<SetList>,
}

/// Such a list can have more than 100 MB, and every plan and every list of system files asks
/// for it. So the last one stays until its file changes.
static LAST: Mutex<Option<Last>> = Mutex::new(None);

pub fn read(path: &Path) -> Result<Arc<SetList>> {
    let file = File::open(path).at(path)?;
    let found = file.metadata().at(path)?;
    let (size, modified) = (found.len(), found.modified().at(path)?);
    // Whoever asks at the same time waits for the one reading.
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(last) = &*last
        && (last.path.as_path(), last.size, last.modified) == (path, size, modified)
    {
        return Ok(last.list.clone());
    }
    let list = SetList::read(BufReader::new(file));
    let list = list.map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))?;
    let list = Arc::new(list);
    *last = Some(Last { path: path.into(), size, modified, list: list.clone() });
    Ok(list)
}

/// Names the file of this vault's list and changes with it, without reading the list. `None`
/// while there is none.
pub(crate) fn id(catalog: &Catalog) -> Result<Option<String>> {
    let Some(path) = catalog.arcade_list()? else { return Ok(None) };
    let Ok(about) = std::fs::metadata(&path) else { return Ok(None) };
    Ok(Some(hash::sha256_of(format!("{path:?} {} {:?}", about.len(), about.modified().ok()))))
}

/// The list of this vault. One that can't be read now counts as none.
pub(crate) fn of(catalog: &Catalog) -> Result<Option<Arc<SetList>>> {
    Ok(catalog.arcade_list()?.and_then(|path| read(&path).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_read_again_when_its_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sets.dat");
        let write = |sets: &str| std::fs::write(&path, format!("<datafile>{sets}</datafile>"));
        write("").unwrap();
        assert_eq!(read(&path).unwrap().title("orbitk"), None);
        write(r#"<game name="orbitk"><description>Orbit Kite</description></game>"#).unwrap();
        assert_eq!(read(&path).unwrap().title("orbitk"), Some("Orbit Kite"));
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(read(&path), Err(Error::Io { .. })));
    }
}
