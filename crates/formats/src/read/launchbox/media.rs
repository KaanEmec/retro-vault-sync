//! LaunchBox's pictures, videos and manuals of one platform. No list names them: LaunchBox
//! finds them by the game's ID, its title or its file name, in any case, with an optional
//! number such as `-01`.

use super::super::{files_in, folders_in, note};
use super::PlatformRow;
use super::places::Places;
use crate::launchbox as rules;
use crate::model::{MediaType, Note, SourceMedia};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

struct Picture {
    path: PathBuf,
    /// The file name without its type, in lower case.
    stem: String,
    kind: MediaType,
    region: Option<&'static str>,
    number: u32,
}

/// What finds the media of a game.
pub(super) struct Names<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// Name of the file that starts it.
    pub file: Option<String>,
}

/// The media of a platform.
pub(super) struct Shelf {
    /// `Images/<platform>`, for a note.
    folder: PathBuf,
    pictures: Vec<Picture>,
}

impl Shelf {
    pub fn new(places: &Places, platform: &str, row: &PlatformRow) -> Shelf {
        let name = rules::file_name(platform);
        let images = places.below(places.root, &["Images", &name]);
        let mut types = folders_in(&images);
        let mut shelf = Shelf { folder: images, pictures: Vec::new() };
        let folder = |key: &str, usual: &str| {
            let moved = row.values.get(key).and_then(|written| places.artwork(written));
            moved.unwrap_or_else(|| places.below(places.root, &[usual, &name]))
        };
        for (kind, written) in &row.image_folders {
            let Some(path) = places.artwork(written) else { continue };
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
            let number = rules::split_number(&stem).1.unwrap_or(0);
            self.pictures.push(Picture { path, stem, kind, region, number });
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

    /// The media of each game, by its ID, then its title, then its file name. LaunchBox shows a
    /// picture for every game that a name fits. Here a title goes before the file name of
    /// another game. Games of one title share its pictures as in LaunchBox, except those that
    /// have pictures with their own ID. Both get a note.
    pub fn hand_out(
        self,
        platform: &str,
        games: &[Names],
        notes: &mut Vec<Note>,
    ) -> Vec<Vec<SourceMedia>> {
        let mut by_id: HashMap<String, usize> = HashMap::new();
        let mut titles: HashMap<String, Vec<usize>> = HashMap::new();
        let mut files: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, game) in games.iter().enumerate() {
            by_id.insert(game.id.to_lowercase(), at);
            titles.entry(rules::file_name(game.title).to_lowercase()).or_default().push(at);
            let file = game.file.as_deref().unwrap_or_default();
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_lowercase();
            for name in HashSet::from([rules::file_name(&stem), stem]) {
                files.entry(name).or_default().push(at);
            }
        }
        titles.remove("");
        files.remove("");
        let owner = |picture: &Picture| guid(&picture.stem).and_then(|id| by_id.get(id).copied());
        let with_own: HashSet<usize> = self.pictures.iter().filter_map(owner).collect();

        // For each game: how a picture was found, then those of a region first, by number.
        let mut found: Vec<Vec<(u8, bool, u32, usize)>> = vec![Vec::new(); games.len()];
        let mut give = |game: usize, way: u8, at: usize| {
            let picture = &self.pictures[at];
            found[game].push((way, picture.region.is_none(), picture.number, at));
        };
        let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut unknown = 0;
        for (at, picture) in self.pictures.iter().enumerate() {
            // A title can end in a dash and digits itself, so the whole name goes first.
            let mut names = [&*picture.stem, rules::split_number(&picture.stem).0].into_iter();
            if let Some(game) = owner(picture) {
                give(game, 0, at);
            } else if let Some(name) =
                names.find(|name| titles.contains_key(*name) || files.contains_key(*name))
            {
                by_name.entry(name).or_default().push(at);
            } else {
                unknown += 1;
            }
        }
        for (name, pictures) in by_name {
            let titled = titles.get(name).cloned().unwrap_or_default();
            let mut filed = files.get(name).cloned().unwrap_or_default();
            filed.retain(|game| !titled.contains(game));
            let (way, mut owners) = if titled.is_empty() { (2, &filed) } else { (1, &titled) };
            let without_own: Vec<usize> =
                owners.iter().copied().filter(|game| !with_own.contains(game)).collect();
            if owners.len() > 1 && !without_own.is_empty() {
                owners = &without_own;
            }
            let first = &self.pictures[pictures[0]].path;
            if owners.len() > 1 {
                let text = format!(
                    "{} games are called {}, and LaunchBox shows the same artwork for all of                      them, so each one gets it. Check that it fits them.",
                    owners.len(),
                    if way == 1 { games[owners[0]].title } else { name },
                );
                notes.push(note("shared-artwork", first, text));
            }
            if way == 1 && !filed.is_empty() {
                let others: Vec<&str> = filed.iter().map(|&game| games[game].title).collect();
                let text = format!(
                    "This is artwork of the game {}. The file of {} has the same name, but                      doesn't get it.",
                    games[titled[0]].title,
                    others.join(", "),
                );
                notes.push(note("artwork-of-another", first, text));
            }
            for &game in owners {
                pictures.iter().for_each(|&at| give(game, way, at));
            }
        }
        if unknown > 0 {
            let text = format!(
                "{unknown} pictures, videos or manuals of {platform} have the name of no game in                  it, so they are left out."
            );
            notes.push(note("unmatched-artwork", &self.folder, text));
        }
        let media = |(_, _, _, at): (u8, bool, u32, usize)| {
            let picture = &self.pictures[at];
            let region = picture.region.map(str::to_string);
            SourceMedia { region, ..listed(&picture.path, picture.kind) }
        };
        let sorted = |mut pictures: Vec<(u8, bool, u32, usize)>| {
            pictures.sort_unstable();
            pictures.into_iter().map(media).collect()
        };
        found.into_iter().map(sorted).collect()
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
