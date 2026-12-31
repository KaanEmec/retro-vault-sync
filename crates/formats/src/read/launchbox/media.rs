//! LaunchBox's pictures, videos and manuals of one platform. No list names them: LaunchBox
//! finds them by the game's ID, its title or its file name, in any case, with an optional
//! number such as `-01`.

use super::super::{files_in, folders_in};
use super::PlatformRow;
use super::places::Places;
use crate::launchbox as rules;
use crate::model::{MediaType, SourceMedia};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct Picture {
    path: PathBuf,
    kind: MediaType,
    region: Option<&'static str>,
    number: u32,
}

/// The media of a platform by the lower-case names that find them.
pub(super) struct Shelf {
    pictures: Vec<Picture>,
    by_name: HashMap<String, Vec<usize>>,
}

impl Shelf {
    pub fn new(places: &Places, platform: &str, row: &PlatformRow) -> Shelf {
        let mut shelf = Shelf { pictures: Vec::new(), by_name: HashMap::new() };
        let name = rules::file_name(platform);
        let folder = |key: &str, usual: &str| {
            let moved = row
                .values
                .get(key)
                .and_then(|written| places.locate(written).file().map(Path::to_path_buf));
            moved.unwrap_or_else(|| places.root.join(usual).join(&name))
        };
        let mut types = folders_in(&places.root.join("Images").join(&name));
        for (kind, written) in &row.image_folders {
            let Some(path) = places.locate(written).file().map(Path::to_path_buf) else { continue };
            types.retain(|(known, _)| !known.eq_ignore_ascii_case(kind));
            types.push((kind.clone(), path));
        }
        for (image_type, path) in types {
            let kind = rules::image_kind(&image_type);
            shelf.add_files(&path, kind, None);
            for (region, path) in folders_in(&path) {
                shelf.add_files(&path, kind, rules::region(&region));
            }
        }
        let videos = folder("VideosFolder", "Videos");
        shelf.add_files(&videos, rules::video_kind(""), None);
        for (sub, path) in folders_in(&videos) {
            shelf.add_files(&path, rules::video_kind(&sub), None);
        }
        shelf.add_tree(&folder("ManualsFolder", "Manuals"));
        shelf
    }

    fn add_files(&mut self, folder: &Path, kind: MediaType, region: Option<&'static str>) {
        for (name, path) in files_in(folder) {
            let stem = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_lowercase();
            let (base, number) = rules::split_number(&stem);
            let at = self.pictures.len();
            let mut names = vec![stem.clone()];
            names.extend((base != stem).then(|| base.to_string()));
            names.extend(guid(&stem).map(|guid| format!("guid {guid}")));
            for name in names {
                self.by_name.entry(name).or_default().push(at);
            }
            self.pictures.push(Picture { path, kind, region, number: number.unwrap_or(0) });
        }
    }

    /// Manuals lie at any depth. LaunchBox looks into sub-folders first, in the order of their
    /// names.
    fn add_tree(&mut self, folder: &Path) {
        for (_, path) in folders_in(folder) {
            self.add_tree(&path);
        }
        self.add_files(folder, MediaType::Manual, None);
    }

    /// The media of a game, by its ID, then its title, then its file name.
    pub fn find(&self, id: &str, title: &str, file: Option<&str>) -> Vec<SourceMedia> {
        let stem = file.map(|file| file.rsplit_once('.').map_or(file, |(stem, _)| stem));
        let mut names = vec![format!("guid {}", id.to_lowercase()), rules::file_name(title)];
        names.extend(stem.into_iter().flat_map(|stem| [stem.to_string(), rules::file_name(stem)]));
        let mut found: Vec<usize> = Vec::new();
        for name in names.iter().filter(|name| !name.is_empty() && *name != "guid ") {
            let Some(pictures) = self.by_name.get(&name.to_lowercase()) else { continue };
            let mut new: Vec<usize> =
                pictures.iter().copied().filter(|at| !found.contains(at)).collect();
            new.sort_by_key(|&at| (self.pictures[at].region.is_none(), self.pictures[at].number));
            found.extend(new);
        }
        let picture = |at: usize| {
            let picture = &self.pictures[at];
            let mut media = listed(&picture.path, picture.kind);
            media.region = picture.region.map(str::to_string);
            media
        };
        found.into_iter().map(picture).collect()
    }
}

pub(super) fn listed(path: &Path, kind: MediaType) -> SourceMedia {
    SourceMedia { kind, path: path.to_path_buf(), guessed: false, region: None }
}

/// A game's ID in a file name, such as `Voyage.22222222-2222-4222-8222-222222222222-01`.
fn guid(stem: &str) -> Option<&str> {
    let bytes = stem.as_bytes();
    (0..bytes.len().checked_sub(35)?).find_map(|start| {
        let candidate = &bytes[start..start + 36];
        let fits = candidate.iter().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
        fits.then(|| &stem[start..start + 36])
    })
}
