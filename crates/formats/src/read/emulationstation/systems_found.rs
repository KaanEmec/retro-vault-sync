//! The system folders of a library, and the list each of them uses.

use super::super::note;
use super::super::read_file;
use super::files::{self, Files};
use super::layout::Layout;
use super::recalbox;
use crate::model::{SourceLibrary, SourceSystem};
use crate::systems;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) struct Found {
    /// The console's name in the launcher's settings files, mostly that of its folder.
    pub name: String,
    /// Name in the library, with the game folder in front when it isn't the usual one.
    pub folder: String,
    pub path: PathBuf,
    /// The list the program uses.
    pub list: Option<PathBuf>,
}

pub(super) fn find(
    layout: &Layout,
    product: &str,
    files: &mut Files,
    library: &mut SourceLibrary,
) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut used_roms = Vec::new();
    let configured = match product {
        "emulationstation" => configured(layout, files),
        _ => Vec::new(),
    };
    for (index, roms) in layout.roms.iter().enumerate() {
        if !configured.is_empty() {
            break;
        }
        let Some(base) = files.find(&layout.home, roms) else { continue };
        // Links come last, so that `genesis -> megadrive` counts as `megadrive`.
        let mut names = files::sorted(&base);
        names.retain(|name| layout.only.as_ref().is_none_or(|only| only == name));
        names.sort_by_key(|name| base.join(name).is_symlink());
        for name in names {
            // RetroPie's own menu.
            if name.starts_with('.') || product == "retropie" && name == "retropie" {
                continue;
            }
            let Some(path) = files.find(&base, &name) else { continue };
            let folder = if index == 0 { name.clone() } else { format!("{roms}/{name}") };
            let system = system_of(layout, &name);
            let list = list(layout, &name, &path, files, library);
            // Batocera fills every folder with `_info.txt`. Those folders hold no games.
            let holds_games =
                files::sorted(&path).iter().any(|n| n != "_info.txt" && !n.starts_with('.'));
            // Without a `roms` folder, anything unknown is more likely themes or tools.
            if list.is_none() && !(holds_games && (system.is_some() || !roms.is_empty())) {
                continue;
            }
            if !path.is_dir() || !path.canonicalize().is_ok_and(|real| seen.insert(real)) {
                continue;
            }
            if !used_roms.contains(roms) {
                used_roms.push(roms.clone());
            }
            library.systems.push(SourceSystem {
                folder: folder.clone(),
                path: path.clone(),
                system,
            });
            // Each port of Recalbox is a system with a list of its own.
            if product == "recalbox" && name == "ports" {
                for port in files::sorted(&path) {
                    let Some(path) = files.find(&path, &port).filter(|path| path.is_dir()) else {
                        continue;
                    };
                    let list = self::list(layout, &port, &path, files, library);
                    let folder = format!("{folder}/{port}");
                    found.push(Found { name: recalbox::name_of(&port, true), folder, path, list });
                }
            }
            let name = if product == "recalbox" { recalbox::name_of(&name, false) } else { name };
            found.push(Found { name, folder, path, list });
        }
    }
    for (name, path) in configured {
        if !path.canonicalize().is_ok_and(|real| seen.insert(real)) {
            continue;
        }
        let list = list(layout, &name, &path, files, library);
        let system = system_of(layout, &name);
        library.systems.push(SourceSystem { folder: name.clone(), path: path.clone(), system });
        found.push(Found { folder: name.clone(), name, path, list });
    }
    if used_roms.len() > 1 {
        let text = "Two folders here hold games, such as those of a second card. Both are read. \
                    Check which one the device uses.";
        library.notes.push(note("two-game-folders", &layout.home, text));
    }
    found
}

/// The console's own folder comes first in the table.
fn system_of(layout: &Layout, name: &str) -> Option<String> {
    let listed = layout.folders.and_then(|set| set.for_folder(name).first().copied());
    listed.or_else(|| systems::find(name)).map(|system| system.id.to_string())
}

/// The first list that exists. Another one is never read, only named.
fn list(
    layout: &Layout,
    name: &str,
    path: &Path,
    files: &mut Files,
    library: &mut SourceLibrary,
) -> Option<PathBuf> {
    let mut places = vec![files.find(path, layout.list)];
    for (base, template) in &layout.other_lists {
        places.push(files.find(base, &template.replace("{folder}", name)));
    }
    let mut places = places.into_iter().flatten().filter(|p| p.is_file());
    let active = places.next()?;
    // `~/.emulationstation` is a link into `/opt`, so one file can be seen twice.
    let mut seen: HashSet<PathBuf> = active.canonicalize().ok().into_iter().collect();
    for other in places {
        if other.canonicalize().is_ok_and(|real| seen.insert(real)) {
            let text = "The program doesn't use this list, as it has one with priority.";
            library.notes.push(note("other-list", &other, text));
        }
    }
    Some(active)
}

/// Classic EmulationStation keeps games wherever its `es_systems.cfg` says.
fn configured(layout: &Layout, files: &mut Files) -> Vec<(String, PathBuf)> {
    let Some(config) = files.find(&layout.home, ".emulationstation/es_systems.cfg") else {
        return Vec::new();
    };
    let bytes = read_file(&config).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let mut reader = quick_xml::Reader::from_str(&text);
    let mut systems = Vec::new();
    let (mut name, mut path) = (String::new(), String::new());
    while let Ok(event) = reader.read_event() {
        use quick_xml::events::Event;
        match event {
            Event::Eof => break,
            Event::Start(tag) if matches!(tag.name().as_ref(), b"name" | b"path") => {
                let Ok(raw) = reader.read_text(tag.name()) else { break };
                let value =
                    quick_xml::escape::unescape(&raw).unwrap_or_default().trim().to_string();
                match tag.name().as_ref() {
                    b"name" => name = value,
                    _ => path = value,
                }
            }
            Event::End(tag) if tag.name().as_ref() == b"system" => {
                let found = match path.strip_prefix("~/") {
                    Some(relative) => files.find(&layout.home, relative),
                    None => files.find_device(&layout.home, &path),
                };
                if let Some(found) = found.filter(|f| f.is_dir() && !name.is_empty()) {
                    systems.push((std::mem::take(&mut name), found));
                }
                path.clear();
            }
            _ => {}
        }
    }
    systems
}
