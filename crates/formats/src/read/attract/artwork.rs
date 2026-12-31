//! Attract-Mode finds artwork by name in the folders of a label: `snap/orbit.png` or a file in
//! `snap/orbit/`, and last where its own scraper puts them. Without one for the game it takes that of the other name, then the parent's.

use super::super::card::{kind, stem};
use super::super::{files_in, folders_in, note};
use super::emulators::Emulator;
use crate::model::{MediaType, Note, SourceMedia};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The types that the vault takes, the preferred first.
const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const VIDEOS: [&str; 6] = ["mp4", "mkv", "avi", "webm", "mov", "m4v"];
/// More that the program shows.
const OTHERS: [&str; 6] = ["tga", "flv", "wmv", "mpg", "mpeg", "ogv"];

/// The labels of the program and usual names for more. Letters and digits only.
#[rustfmt::skip]
const LABELS: &[(MediaType, &[&str])] = &[
    (MediaType::Screenshot, &["snap", "snaps", "screenshot", "screenshots", "video", "videos"]),
    (MediaType::Logo, &["wheel", "wheels", "logo", "logos"]),
    (MediaType::Marquee, &["marquee", "marquees", "banner"]),
    (MediaType::Cover, &["flyer", "flyers", "box", "boxart", "boxfront", "box2d", "cover", "covers", "poster"]),
    (MediaType::BackCover, &["boxback", "backcover"]),
    (MediaType::Box3d, &["box3d", "3dbox"]),
    (MediaType::PhysicalMedia, &["cart", "cartart", "cartridge", "disc", "disk"]),
    (MediaType::TitleScreen, &["title", "titles", "titlescreen"]),
    (MediaType::Fanart, &["fanart", "background", "backgrounds"]),
    (MediaType::Bezel, &["bezel", "bezels"]),
];

pub(super) fn kind_of(label: &str) -> (MediaType, bool) {
    let plain: String = label.chars().filter(char::is_ascii_alphanumeric).collect();
    let plain = plain.to_lowercase();
    let known = LABELS.iter().find(|(_, labels)| labels.contains(&plain.as_str()));
    known.map_or((MediaType::Other, true), |(kind, _)| (*kind, false))
}

/// The artwork folders that were read, each once.
#[derive(Default)]
pub(super) struct Artwork {
    folders: HashMap<PathBuf, Folder>,
    used: HashSet<PathBuf>,
}

/// Files by the name of their game in lower case.
#[derive(Default)]
struct Folder {
    files: BTreeMap<String, Vec<PathBuf>>,
    /// `orbit/` with several files, of which the program picks one by chance.
    folders: BTreeMap<String, Vec<PathBuf>>,
}

impl Folder {
    fn read(path: &Path) -> Folder {
        let mut folder = Folder::default();
        for (_, file) in files_in(path) {
            folder.files.entry(stem(&file).to_lowercase()).or_default().push(file);
        }
        for (name, path) in folders_in(path) {
            let files = files_in(&path).into_iter().map(|(_, file)| file).collect();
            folder.folders.insert(name.to_lowercase(), files);
        }
        folder
    }

    /// The files for a name, of the given types. The best one, or all of a folder of its own.
    fn of(&self, name: &str, types: &[&str]) -> Vec<PathBuf> {
        let name = name.to_lowercase();
        let rank = |file: &&PathBuf| types.iter().position(|known| *known == kind(file));
        let beside = self.files.get(&name).into_iter().flatten().filter(|f| rank(f).is_some());
        if let Some(best) = beside.min_by_key(|file| rank(file)) {
            return vec![best.clone()];
        }
        let inside = self.folders.get(&name).into_iter().flatten();
        inside.filter(|file| rank(file).is_some()).cloned().collect()
    }
}

impl Artwork {
    /// The artwork of a game, by its name, its other name and its parent's.
    pub fn of(&mut self, emulator: &Emulator, names: [&str; 3]) -> Vec<SourceMedia> {
        let mut media: Vec<SourceMedia> = Vec::new();
        for (label, places) in &emulator.artwork {
            let (picture, guessed) = kind_of(label);
            for place in places {
                if !self.folders.contains_key(place) {
                    self.folders.insert(place.clone(), Folder::read(place));
                }
            }
            for (types, kind, guessed) in
                [(PICTURES, picture, guessed), (VIDEOS, MediaType::Video, false)]
            {
                let first = names.iter().filter(|name| !name.is_empty()).find_map(|name| {
                    let found = places.iter().map(|place| self.folders[place].of(name, &types));
                    found.into_iter().find(|files| !files.is_empty())
                });
                for path in first.unwrap_or_default() {
                    self.used.insert(path.clone());
                    if !media.iter().any(|known| known.path == path) {
                        media.push(SourceMedia {
                            kind,
                            path,
                            guessed,
                            smaller: false,
                            provided: None,
                            region: None,
                        });
                    }
                }
            }
        }
        media
    }

    /// Artwork for no listed game, and files of a type that the vault doesn't take.
    pub fn note_what_was_left(&self, notes: &mut Vec<Note>) {
        let mut folders: Vec<_> = self.folders.iter().collect();
        folders.sort_by_key(|(path, _)| *path);
        for (path, folder) in folders {
            let files = || folder.files.values().chain(folder.folders.values()).flatten();
            let known = |file: &&PathBuf| {
                let kind = kind(file);
                PICTURES.iter().chain(&VIDEOS).any(|known| *known == kind)
            };
            let lost = files().filter(known).filter(|file| !self.used.contains(*file)).count();
            if lost > 0 {
                let text = format!("{lost} pictures or videos weren't taken for a listed game.");
                notes.push(note("artwork-without-game", path, text));
            }
            let other = files().filter(|file| OTHERS.contains(&kind(file).as_str())).count();
            if other > 0 {
                let text = format!("{other} files have a type that the vault doesn't take.");
                notes.push(note("artwork-type", path, text));
            }
        }
    }
}
