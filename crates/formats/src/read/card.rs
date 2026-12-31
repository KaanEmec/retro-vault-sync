//! What the readers of handheld cards share: paths as a device writes them, art folders,
//! and folder names that stand for one console or two.

use super::{files_in, folders_in, note};
use crate::minui::folder_tag;
use crate::model::{MediaType, Note, SourceEntry, SourceMedia, SourceSystem};
use crate::systems::{self, FolderSet};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

/// Cards come from anyone, so a folder tree is only followed this far.
const MAX_DEPTH: usize = 8;

/// Folder names that hold two consoles on some firmware.
const SHARED: [&str; 6] = ["MD", "FC", "SFC", "WS", "NGP", "PCE"];

/// File types that say which of two consoles a game belongs to. Zipped games say nothing.
const TYPES: &[(&str, &[&str])] = &[
    ("nes", &["nes", "unf", "unif"]),
    ("fds", &["fds"]),
    ("megadrive", &["md", "gen", "smd"]),
    ("segacd", &["cue", "chd", "iso", "ccd"]),
    ("pcengine", &["pce"]),
    ("pcenginecd", &["cue", "chd", "iso", "ccd"]),
    ("ngp", &["ngp"]),
    ("ngpc", &["ngc"]),
    ("wonderswan", &["ws"]),
    ("wonderswancolor", &["wsc"]),
];

/// Where a card is mounted on the device.
const MOUNTS: [&str; 5] =
    ["/mnt/SDCARD", "/mnt/sdcard", "/mnt/mmc", "/mnt/union", "/media/sdcard1"];

/// The games found so far, each once.
#[derive(Default)]
pub(super) struct Games(BTreeMap<String, SourceEntry>);

impl Games {
    /// The entry of a file or folder inside a console folder.
    pub fn entry(&mut self, system: &SourceSystem, path: &Path) -> &mut SourceEntry {
        let key = format!("{}/{}", system.folder, relative(&system.path, path));
        self.0.entry(key.clone()).or_insert_with(|| SourceEntry {
            key,
            folder: system.folder.clone(),
            path: path.to_path_buf(),
            ..SourceEntry::default()
        })
    }

    /// Adds what a list says. What an earlier list said stays.
    pub fn add(&mut self, new: SourceEntry) {
        match self.0.get_mut(&new.key) {
            Some(old) => {
                for (field, value) in new.fields {
                    if !old.fields.contains_key(&field) {
                        old.raw.extend(new.raw.get(&field).map(|raw| (field, raw.clone())));
                        old.fields.insert(field, value);
                    }
                }
            }
            None => {
                self.0.insert(new.key.clone(), new);
            }
        }
    }

    pub fn get_mut(&mut self, system: &SourceSystem, path: &Path) -> Option<&mut SourceEntry> {
        self.0.get_mut(&format!("{}/{}", system.folder, relative(&system.path, path)))
    }

    pub fn into_entries(self) -> Vec<SourceEntry> {
        self.0.into_values().collect()
    }
}

/// `path` below `base`, with `/`.
pub(super) fn relative(base: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(base).unwrap_or(path);
    inside.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// The console folder that holds a path.
pub(super) fn system_of<'a>(
    systems: impl IntoIterator<Item = &'a SourceSystem>,
    path: &Path,
) -> Option<&'a SourceSystem> {
    systems
        .into_iter()
        .filter(|system| path.starts_with(&system.path) && path != system.path)
        .max_by_key(|system| system.path.as_os_str().len())
}

/// A folder or file by name, whatever its case. Cards are FAT, but copies of them may not be.
pub(super) fn child(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(name);
    let entries = std::fs::read_dir(folder).ok()?;
    let mut near = None;
    for entry in entries.flatten() {
        let found = entry.file_name();
        if found == name {
            return Some(exact);
        }
        if found.to_string_lossy().eq_ignore_ascii_case(name) {
            near = Some(entry.path());
        }
    }
    near
}

pub(crate) fn below(root: &Path, path: &str) -> Option<PathBuf> {
    path.split('/').try_fold(root.to_path_buf(), |folder, name| child(&folder, name))
}

/// A path as a file on the card writes it: relative to `base`, or absolute on the device.
/// `None` when it leads off the card.
pub(super) fn on_card(root: &Path, base: &Path, written: &str) -> Option<PathBuf> {
    let mounted = MOUNTS
        .iter()
        .find_map(|mount| written.strip_prefix(mount).filter(|rest| rest.starts_with('/')));
    let (from, rest) = match mounted.or_else(|| written.starts_with('/').then_some(written)) {
        Some(rest) => (root, rest.trim_start_matches('/')),
        None => (base, written),
    };
    let mut path = from.to_path_buf();
    for part in Path::new(rest).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir if path != root && path.pop() => {}
            _ => return None,
        }
    }
    path.starts_with(root).then_some(path)
}

/// All files below a folder, without hidden ones and without the folders `skip` names.
/// Links aren't followed.
pub(super) fn files_below(folder: &Path, skip: fn(&str) -> bool) -> Vec<PathBuf> {
    fn walk(folder: &Path, skip: fn(&str) -> bool, depth: usize, out: &mut Vec<PathBuf>) {
        out.extend(files_in(folder).into_iter().map(|(_, path)| path));
        for (name, path) in folders_in(folder) {
            if depth < MAX_DEPTH && !skip(&name) && !path.is_symlink() {
                walk(&path, skip, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, skip, 0, &mut out);
    out
}

/// The type of a file in lower case.
pub(super) fn kind(path: &Path) -> String {
    path.extension().map_or_else(String::new, |e| e.to_string_lossy().to_lowercase())
}

pub(super) fn stem(path: &Path) -> String {
    path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// Lists, caches, saves and pictures aren't games, except that a PICO-8 cart is a PNG.
pub(super) fn can_be_game(path: &Path, system: Option<&str>) -> bool {
    let kind = kind(path);
    match kind.as_str() {
        "png" => system == Some("pico8"),
        "xml" | "db" | "json" | "txt" | "ini" | "bak" | "csv" | "jpg" | "jpeg" | "qoi" | "webp"
        | "bmp" | "gif" | "srm" | "sav" | "rtc" | "auto" => false,
        _ => !kind.starts_with("state"),
    }
}

/// Leaves out the discs and tracks that carry the name of their playlist or cue sheet.
pub(super) fn without_tracks(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let rank = |path: &Path| match kind(path).as_str() {
        "m3u" => 0,
        "cue" | "gdi" | "ccd" => 1,
        _ => 2,
    };
    let name = |path: &Path| path.with_extension("").to_string_lossy().to_lowercase();
    let mut best: HashMap<String, u8> = HashMap::new();
    for file in &files {
        let seen = best.entry(name(file)).or_insert(2);
        *seen = (*seen).min(rank(file));
    }
    files.into_iter().filter(|file| best[&name(file)] == rank(file)).collect()
}

/// The console of a folder. `None` when it must be asked: an unknown name, or a shared
/// folder whose files don't decide.
pub(super) fn console(
    set: Option<&FolderSet>,
    name: &str,
    folder: &Path,
    notes: &mut Vec<Note>,
) -> Option<String> {
    let found = set.map(|set| set.for_folder(name)).unwrap_or_default();
    if found.len() < 2 || !SHARED.contains(&folder_tag(name).1.to_ascii_uppercase().as_str()) {
        let first = found.first().copied().or_else(|| systems::find(name));
        return first.map(|system| system.id.to_string());
    }
    let ids: Vec<&str> = found.iter().map(|system| system.id).collect();
    let decided = by_type(&ids, folder);
    if decided.is_none() {
        let text = format!("Holds games of one of these consoles: {}.", ids.join(", "));
        notes.push(note("shared-folder", folder, text));
    }
    decided.map(str::to_string)
}

/// The one candidate that every telling file type points to.
fn by_type<'a>(candidates: &[&'a str], folder: &Path) -> Option<&'a str> {
    let mut decided = None;
    for file in files_below(folder, |name| name.eq_ignore_ascii_case("imgs")) {
        let kind = kind(&file);
        if kind == "zip" || kind == "7z" {
            return None;
        }
        let fits = |id: &&&str| {
            TYPES.iter().any(|(system, types)| system == *id && types.contains(&kind.as_str()))
        };
        let Some(&id) = candidates.iter().find(fits) else { continue };
        if decided.replace(id).is_some_and(|other| other != id) {
            return None;
        }
    }
    decided
}

/// Picture types, the preferred first. spruceOS writes `.qoi` when it replaces a PNG.
const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "qoi"];

/// The files of an art folder by their path without type, in lower case.
#[derive(Default)]
pub(super) struct Art(HashMap<String, PathBuf>);

impl Art {
    /// Adds a folder of pictures. An earlier folder wins.
    pub fn pictures(&mut self, folder: &Path) {
        self.add(folder, &PICTURES);
    }

    /// Adds the files of the given types, the preferred type first.
    pub fn add(&mut self, folder: &Path, types: &[&str]) {
        let mut found: Vec<(usize, String, PathBuf)> = files_below(folder, |_| false)
            .into_iter()
            .filter_map(|path| {
                let rank = types.iter().position(|t| *t == kind(&path))?;
                let mut key = relative(folder, &path.with_extension("")).to_lowercase();
                // Scrapers on Linux nested a second `Imgs` inside the first.
                while let Some(rest) = key.strip_prefix("imgs/") {
                    key = rest.to_string();
                }
                Some((rank, key, path))
            })
            .collect();
        found.sort();
        for (_, key, path) in found {
            self.0.entry(key).or_insert(path);
        }
    }

    /// The paths without type, in lower case.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }

    pub fn get(&self, key: &str) -> Option<&Path> {
        self.0.get(&key.to_lowercase()).map(PathBuf::as_path)
    }
}

/// A picture the source says nothing about, so its kind is a guess.
pub(super) fn picture(entry: &mut SourceEntry, kind: MediaType, path: &Path) {
    entry.media.push(SourceMedia {
        kind,
        path: path.to_path_buf(),
        guessed: true,
        smaller: false,
        provided: None,
        region: None,
    });
}
