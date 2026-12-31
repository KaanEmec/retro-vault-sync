//! The app's records at the places of one export.
//!
//! Every folder has its own record with paths relative to it, so it stays true whichever export
//! wrote there. Two exports can reach one file through different folders, such as the pictures of
//! two memory cards, or a home folder and the lists inside it. So the records of the folders
//! above and below are read as well, and never changed.

use super::manifest::{Entry, FOLDER, Manifest, Owner};
use super::places::{Places, above};
use super::{PlannedFile, State, What};
use crate::Result;
use crate::file_names::FileSystem;
use crate::progress::Progress;
use formats::rules::Target;
use std::collections::{BTreeSet, HashMap};
use std::fs::Metadata;
use std::path::{Path, PathBuf};

pub(super) struct Records {
    places: Places,
    /// In the order of the places.
    own: Vec<Manifest>,
    others: Vec<Other>,
}

/// The record of a folder above or below one of the places.
struct Other {
    /// Position of that place.
    at: usize,
    /// What a path at the place starts with to be in this record.
    below: String,
    /// What comes before it there.
    above: String,
    manifest: Manifest,
}

impl Records {
    /// `target` has the folders that are in use, and `rules` are those of each place.
    pub fn load(places: &Places, target: &Target, rules: &[Vec<FileSystem>]) -> Result<Records> {
        let mut own = Vec::new();
        let mut others = Vec::new();
        for (at, folder) in places.folders().enumerate() {
            let rules = rules.get(at).map_or(&[][..], Vec::as_slice);
            own.push(Manifest::load(folder, rules)?);
            // One that can't be read says nothing, and then the person is asked about the files.
            let read = |folder: &Path| Manifest::load(folder, rules).ok();
            if at > 0 {
                others.extend(records_above(folder).into_iter().filter_map(|(found, above)| {
                    Some(Other { at, below: String::new(), above, manifest: read(&found)? })
                }));
            }
        }
        let lists = target.lists.iter().map(|list| above(list));
        let media = target.media.iter().map(|slot| above(&slot.path));
        let mut parts: Vec<&str> = lists.chain(media).chain([above(&target.roms.path)]).collect();
        parts.sort_unstable();
        parts.dedup();
        for part in parts {
            let folder = places.join(part);
            if !part.is_empty() && places.split(part).0 == 0 && has_record(&folder) {
                let rules = rules.first().map_or(&[][..], Vec::as_slice);
                let (below, above) = (format!("{part}/"), String::new());
                let manifest = Manifest::load(&folder, rules).ok();
                others.extend(manifest.map(|manifest| Other { at: 0, below, above, manifest }));
            }
        }
        Ok(Records { places: places.clone(), own, others })
    }

    /// Whether the file that is there now has bytes from the app, whichever export wrote them.
    pub fn owner(
        &self,
        path: &str,
        place: &Path,
        found: &Metadata,
        progress: &dyn Progress,
    ) -> Result<Owner<'_>> {
        let (at, below) = self.places.split(path);
        let ours = self.own[at].owner(below, place, found, progress)?;
        if ours != Owner::Someone {
            return Ok(ours);
        }
        for other in self.others.iter().filter(|other| other.at == at) {
            let Some(rest) = below.strip_prefix(&other.below) else { continue };
            let path = format!("{}{rest}", other.above);
            let owner = other.manifest.owner(&path, place, found, progress)?;
            if owner != Owner::Someone {
                return Ok(owner);
            }
        }
        Ok(Owner::Someone)
    }

    /// Every file that an export put into the export root for a game.
    pub fn of_exports(&self) -> impl Iterator<Item = &Entry> {
        self.own[0].newest_of_all().filter(|entry| !entry.games.is_empty())
    }

    pub fn newest(&self, path: &str) -> Option<&Entry> {
        let (at, below) = self.places.split(path);
        self.own[at].newest(below)
    }

    /// How many of the planned games of one file are there under another name as well.
    pub fn games_under_other_names(&self, files: &[PlannedFile]) -> usize {
        let mut games: HashMap<&str, Vec<&str>> = HashMap::new();
        let is_left_out = |state| matches!(state, State::Excluded | State::Conflicting);
        for file in files.iter().filter(|f| f.what == What::Game && !is_left_out(f.state)) {
            for game in file.games.split(' ') {
                games.entry(game).or_default().push(&file.path);
            }
        }
        let mut paths = vec![Vec::new(); self.own.len()];
        for (game, files) in games {
            if let [path] = files[..] {
                let (at, below) = self.places.split(path);
                paths[at].push((game, below));
            }
        }
        let found = self.own.iter().zip(paths);
        found.map(|(manifest, games)| manifest.games_under_other_names(&games)).sum()
    }

    pub fn open(&mut self, vault: &str) -> Result<()> {
        self.own.iter_mut().try_for_each(|manifest| manifest.open(vault))
    }

    /// `entry` has the path of the plan.
    pub fn intend(&mut self, entry: Entry) -> Result<()> {
        let (at, below) = self.places.split(&entry.path);
        let path = below.to_string();
        self.own[at].intend(Entry { path, ..entry })
    }

    pub fn adopt(&mut self, path: &str, place: &Path, games: &str) -> Result<()> {
        let (at, below) = self.places.split(path);
        self.own[at].adopt(below, place, games)
    }

    pub fn finished(&mut self, path: &str, found: &Metadata) {
        let (at, below) = self.places.split(path);
        self.own[at].finished(below, found);
    }

    pub fn forget(&mut self, path: &str) {
        let (at, below) = self.places.split(path);
        self.own[at].forget(below);
    }

    pub fn sync(&self) -> Result<()> {
        self.own.iter().try_for_each(Manifest::sync)
    }

    pub fn save(&mut self, vault: &str) -> Result<()> {
        self.own.iter_mut().try_for_each(|manifest| manifest.save(vault))
    }
}

/// The records in these folders and in all those above them, wherever they lie. They know the
/// app's own files among those of a library.
pub(super) fn records_around(folders: &BTreeSet<&Path>) -> impl Iterator<Item = Result<Manifest>> {
    let all: BTreeSet<&Path> = folders.iter().flat_map(|folder| folder.ancestors()).collect();
    all.into_iter().filter(|folder| has_record(folder)).map(|folder| Manifest::load(folder, &[]))
}

fn has_record(folder: &Path) -> bool {
    folder.join(FOLDER).is_dir()
}

/// The folders above this one that have a record, each with the path from it to this one.
pub(super) fn records_above(folder: &Path) -> Vec<(PathBuf, String)> {
    let Ok(folder) = folder.canonicalize() else { return Vec::new() };
    let above = folder.ancestors().skip(1).filter(|above| has_record(above));
    let found = above.filter_map(|above| {
        let between = folder.strip_prefix(above).ok()?.to_str()?.replace('\\', "/");
        Some((above.to_path_buf(), format!("{between}/")))
    });
    found.collect()
}
