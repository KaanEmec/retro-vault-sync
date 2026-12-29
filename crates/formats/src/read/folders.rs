//! Any folder with games in it. Names of consoles are recognised, whoever chose them. The rest
//! is returned without a console, so that its content or the person can decide.

#[cfg(test)]
mod tests;

use super::{ReadError, files_in, folders_in, holds_games, system_of};
use crate::detect::Found;
use crate::model::{SourceLibrary, SourceSystem};
use crate::systems;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `Games/Sony/PS1` is the deepest usual place of a console folder.
const MAX_DEPTH: usize = 3;

pub fn read(found: &Found) -> Result<SourceLibrary, ReadError> {
    if let Err(e) = found.root.read_dir() {
        return Err(ReadError::Unreadable { path: found.root.clone(), problem: e.to_string() });
    }
    // ES-DE's own folder names, even without its settings.
    let es_de = Found { product: "es-de".into(), ..found.clone() };
    let found = if found.product == "es-de-roms" { &es_de } else { found };
    let mut walk = Walk { found, seen: HashSet::new(), library: SourceLibrary::default() };
    walk.library.product = "folders".into();
    walk.root();
    walk.library.systems.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(walk.library)
}

struct Walk<'a> {
    found: &'a Found,
    /// Real paths, so that links neither repeat a folder nor lead in circles.
    seen: HashSet<PathBuf>,
    library: SourceLibrary,
}

impl Walk<'_> {
    fn root(&mut self) {
        let root = &self.found.root;
        let name = root.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let folders = folders_in(root);
        if !folders.iter().any(|(name, _)| systems::is_known(name)) && systems::is_known(&name) {
            return self.add(name, root, true);
        }
        // Loose files make the folder one place with everything in it that is no console.
        let is_one_place = files_in(root).iter().any(|(name, _)| name != "systems.txt");
        if is_one_place {
            self.add(name, root, false);
        }
        for (name, path) in folders {
            if !self.look(&name, &path, 1) && !is_one_place {
                self.add(name, &path, false);
            }
        }
    }

    /// Adds the console folders at and below a folder. False when there are none.
    fn look(&mut self, name: &str, path: &Path, depth: usize) -> bool {
        if name.eq_ignore_ascii_case("bios") {
            self.library.system_paths.push(path.to_path_buf());
            return true;
        }
        if !path.canonicalize().is_ok_and(|real| self.seen.insert(real)) {
            return true;
        }
        if systems::is_known(last(name)) {
            self.add(name.into(), path, true);
            return true;
        }
        if depth == MAX_DEPTH {
            return false;
        }
        let mut others = Vec::new();
        let mut has_consoles = false;
        for (child, path) in folders_in(path) {
            let name = format!("{name}/{child}");
            match self.look(&name, &path, depth + 1) {
                true => has_consoles = true,
                false => others.push((name, path)),
            }
        }
        if has_consoles {
            others.into_iter().for_each(|(name, path)| self.add(name, &path, false));
        }
        has_consoles
    }

    fn add(&mut self, folder: String, path: &Path, is_known: bool) {
        if !holds_games(path) {
            return;
        }
        let name = last(&folder);
        // A name that means one console everywhere needs no table of a launcher.
        let system = match systems::find(name) {
            _ if !is_known => None,
            Some(system) => Some(system.id.to_string()),
            None => system_of(self.found, name),
        };
        self.library.systems.push(SourceSystem { folder, path: path.to_path_buf(), system });
    }
}

fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}
