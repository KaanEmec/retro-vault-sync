//! `custom-<name>.cfg`: one game per line.

use super::super::note;
use super::super::read_file;
use super::files::{self, Files};
use super::games::Removed;
use super::layout::Layout;
use crate::model::{SourceCollection, SourceLibrary};
use std::collections::HashMap;
use std::path::PathBuf;

/// Where the products keep them, below the export root or the card.
const FOLDERS: [&str; 4] = [
    "system/configs/emulationstation/collections",
    "emulationstation/.emulationstation/collections",
    ".emulationstation/collections",
    "opt/retropie/configs/all/emulationstation/collections",
];

pub(super) fn read(
    layout: &Layout,
    removed: &Removed,
    files: &mut Files,
    library: &mut SourceLibrary,
) {
    let mut keys: HashMap<PathBuf, String> = removed.clone();
    keys.extend(library.entries.iter().map(|e| (e.path.clone(), e.key.clone())));
    let folder = FOLDERS.iter().find_map(|folder| {
        let base = match folder.starts_with("opt/") {
            true => layout.disk.as_ref()?,
            false => &layout.home,
        };
        files.find(base, folder)
    });
    let Some(folder) = folder else { return };
    for file in files::sorted(&folder) {
        let Some(path) = files.find(&folder, &file) else { continue };
        // Rules that pick games by themselves, not a list.
        if file.ends_with(".xcc") {
            let text = "A collection made of rules. Its games aren't listed in it.";
            library.notes.push(note("dynamic-collection", &path, text));
            continue;
        }
        let name = file.strip_prefix("custom-").and_then(|n| n.strip_suffix(".cfg"));
        let Some(name) = name else { continue };
        let bytes = read_file(&path).unwrap_or_default();
        let mut collection = SourceCollection { name: name.into(), ..Default::default() };
        for line in String::from_utf8_lossy(&bytes).lines() {
            let line = line.trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with(['0', '#']) {
                continue;
            }
            let found = files.find_device(&layout.home, line);
            match found.and_then(|path| keys.get(&path)) {
                Some(key) if !collection.entries.contains(key) => {
                    collection.entries.push(key.clone())
                }
                Some(_) => {}
                None => collection.missing.push(line.into()),
            }
        }
        library.collections.push(collection);
    }
}
