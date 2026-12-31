//! The app's records at the places of one export.
//!
//! Every folder has its own record with paths relative to it, so it stays true whichever export
//! wrote there. Two exports can reach one file through different folders, such as the pictures of
//! two memory cards, or a home folder and the lists inside it. So the records of the folders
//! above and below are read as well, and never changed.

use super::Reason;
use super::manifest::{Entry, FOLDER, Manifest, Owner, with_app};
use super::places::{Places, above};
use super::{PlannedFile, State, What};
use crate::Result;
use crate::file_names::FileSystem;
use crate::progress::Progress;
use formats::rules::{self, Target};
use std::collections::{BTreeSet, HashMap};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) struct Records {
    places: Places,
    /// The id of the app that the export is for.
    app: String,
    /// In the order of the places. The apps of one destination share them while they plan.
    own: Vec<Arc<Manifest>>,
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

/// The records of the places that the apps of one destination read already, each with the rules
/// of names that it was read with. A record of a million lines is read once.
#[derive(Default)]
pub(super) struct Read(Vec<(PathBuf, Vec<FileSystem>, Arc<Manifest>)>);

impl Read {
    fn load(&mut self, folder: &Path, rules: &[FileSystem]) -> Result<Arc<Manifest>> {
        let found = self.0.iter().find(|(known, by, _)| known == folder && by == rules);
        if let Some((_, _, manifest)) = found {
            return Ok(manifest.clone());
        }
        let manifest = Arc::new(Manifest::load(folder, rules)?);
        self.0.push((folder.to_path_buf(), rules.to_vec(), manifest.clone()));
        Ok(manifest)
    }
}

impl Records {
    /// `target` has the folders that are in use, and `rules` are those of each place. `read` has
    /// the records that another app of the destination read already. A writer has none, as it
    /// changes its records.
    pub fn load(
        places: &Places,
        target: &Target,
        rules: &[Vec<FileSystem>],
        mut read: Option<&mut Read>,
    ) -> Result<Records> {
        let mut own = Vec::new();
        let mut others = Vec::new();
        for (at, folder) in places.folders().enumerate() {
            let rules = rules.get(at).map_or(&[][..], Vec::as_slice);
            own.push(match read.as_deref_mut() {
                Some(read) => read.load(folder, rules)?,
                None => Arc::new(Manifest::load(folder, rules)?),
            });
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
        Ok(Records { places: places.clone(), app: target.id.clone(), own, others })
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

    /// The places' own records, by position. Not those above or below them.
    pub fn own(&self) -> &[Arc<Manifest>] {
        &self.own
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

    /// The newest file that the app put at each path of the places, with the position of its
    /// place. Its path is below that place.
    pub fn entries(&self) -> impl Iterator<Item = (usize, &Entry)> {
        let own = self.own.iter().enumerate();
        own.flat_map(|(at, manifest)| manifest.newest_of_all().map(move |entry| (at, entry)))
    }

    pub fn open(&mut self, vault: &str, token: Option<&str>) -> Result<()> {
        (0..self.own.len()).try_for_each(|at| self.own_mut(at).open(vault, token))
    }

    /// The token that the root's record had from the export before.
    pub fn token(&self) -> Option<&str> {
        self.own.first().and_then(|manifest| manifest.token())
    }

    /// Only a writer changes a record, and it reads its own alone.
    fn own_mut(&mut self, at: usize) -> &mut Manifest {
        Arc::get_mut(&mut self.own[at]).expect("a writer's own record")
    }

    /// Whether the app of this export may take a file of the app as its own.
    pub fn serves(&self, entry: &Entry) -> bool {
        entry.serves(&self.app)
    }

    /// Why a file that is there stays until the person says otherwise.
    pub fn reason(&self, owner: &Owner) -> Reason {
        match owner {
            Owner::App(entry) if !self.serves(entry) => {
                let app = entry.apps().and_then(|mut apps| apps.next()).unwrap_or_default();
                let by = rules::get(app).map_or(app, |target| &target.name);
                Reason::NameTaken { by: by.to_string() }
            }
            owner => owner.reason(),
        }
    }

    /// `entry` has the path of the plan. The apps that needed the file before still do.
    pub fn intend(&mut self, entry: Entry) -> Result<()> {
        let (at, below) = self.places.split(&entry.path);
        let apps = match self.own[at].newest(below) {
            Some(before) => with_app(&before.apps, &self.app),
            None => self.app.clone(),
        };
        let path = below.to_string();
        self.own_mut(at).intend(Entry { path, apps, ..entry })
    }

    /// Notes that the app of this export needs the file that the app put at this path.
    pub fn note_app(&mut self, path: &str) {
        let (at, below) = self.places.split(path);
        let Records { own, app, .. } = self;
        Arc::get_mut(&mut own[at]).expect("a writer's own record").note_app(below, app);
    }

    pub fn adopt(&mut self, path: &str, place: &Path, games: &str) -> Result<()> {
        let (at, below) = self.places.split(path);
        let Records { own, app, .. } = self;
        Arc::get_mut(&mut own[at]).expect("a writer's own record").adopt(below, place, games, app)
    }

    pub fn finished(&mut self, path: &str, found: &Metadata) {
        let (at, below) = self.places.split(path);
        self.own_mut(at).finished(below, found);
    }

    pub fn forget(&mut self, path: &str) {
        let (at, below) = self.places.split(path);
        self.own_mut(at).forget(below);
    }

    pub fn sync(&self) -> Result<()> {
        self.own.iter().try_for_each(|manifest| manifest.sync())
    }

    pub fn save(&mut self, vault: &str) -> Result<()> {
        (0..self.own.len()).try_for_each(|at| self.own_mut(at).save(vault))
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
