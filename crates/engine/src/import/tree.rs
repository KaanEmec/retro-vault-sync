//! One folder of a source: its files, the games in them and the consoles of its folders.

use super::arcade;
use super::saves;
use super::source::Lists;
use crate::Result;
use crate::group::discs::MAX_SHEET;
use crate::group::{self, Consoles, DiscSet, Game, Grouped, Role};
use crate::identify;
use crate::progress::Progress;
use crate::scan::{Listed, Scan, note, scan_only};
use formats::arcade::{has_sets, known_dependency};
use formats::descriptors;
use formats::model::{Note, SourceEntry, SourceLibrary, SourceSystem};
use formats::paths::{extension, file_name, join, parent, resolve, slashed, stem};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub(super) struct Tree {
    pub scan: Scan,
    pub grouped: Grouped,
    pub consoles: Consoles,
    /// Systems in this folder with their path relative to it, the deepest first.
    pub systems: Vec<(String, SourceSystem)>,
    /// Saved games that the reader named.
    pub saves: HashSet<PathBuf>,
    /// Folders that hold other things as well. A file there is no game unless a list names it.
    listed_only: HashSet<PathBuf>,
    /// Arcade sets there that no list names, but that a listed one doesn't start without.
    needed: HashSet<String>,
}

impl Tree {
    pub fn read(
        root: &Path,
        library: &SourceLibrary,
        lists: Lists,
        progress: &dyn Progress,
    ) -> Result<Tree> {
        if !library.listed_only.iter().any(|folder| folder == root) {
            return Tree::of(scan_only(root, None, progress)?, library, progress);
        }
        let mut listed = Listed::default();
        let games = library.entries.iter().map(|entry| &entry.path);
        // Folders of games inside this one are read as a whole.
        let folders = library.systems.iter().map(|system| &system.path);
        let folders = folders.filter(|folder| !library.listed_only.contains(folder));
        for path in games.chain(folders).filter_map(|path| path.strip_prefix(root).ok()) {
            listed.add(&slashed(path).unwrap_or_default());
        }
        let mut needed = HashSet::new();
        loop {
            let scan = scan_only(root, Some(&listed), progress)?;
            let mut tree = Tree::of(scan, library, progress)?;
            // A playlist names its discs, and each disc its tracks.
            let mut found_more = false;
            for game in &tree.grouped.games {
                for part in &game.missing {
                    found_more |=
                        listed.add(&part.name) | listed.add(&join(&game.folder, &part.name));
                }
            }
            for sheet in tree.sheets_of_tracks(library) {
                found_more |= listed.add(&sheet);
            }
            for set in tree.needed_sets(library, &needed, lists) {
                found_more |= listed.add(&set);
                needed.insert(set);
            }
            if !found_more {
                tree.needed = needed;
                return Ok(tree);
            }
        }
    }

    fn of(scan: Scan, library: &SourceLibrary, progress: &dyn Progress) -> Result<Tree> {
        let root = &scan.root;
        let mut systems: Vec<(String, SourceSystem)> = library
            .systems
            .iter()
            .filter_map(|s| Some((slashed(s.path.strip_prefix(root).ok()?)?, s.clone())))
            .collect();
        systems.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        let mut consoles = identify::console_folders(&scan);
        // Some launchers keep two consoles in one folder. There the name decides nothing.
        let shared = library.notes.iter().filter(|note| note.code == "shared-folder");
        for folder in shared.filter_map(|note| note.path.as_ref()?.strip_prefix(root).ok()) {
            consoles.remove(&slashed(folder).unwrap_or_default());
        }
        // `DOS/Quake` is a game, not a folder for the console Quake.
        consoles.retain(|folder, _| {
            let holds = |path: &str| {
                path.is_empty()
                    || folder.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))
            };
            !systems.iter().any(|(path, system)| system.system.is_some() && holds(path))
        });
        for (path, system) in &systems {
            // What the reader says goes before what a name suggests.
            let is_shared = |(other, s): &(String, SourceSystem)| {
                other == path && s.system.is_some() && s.system != system.system
            };
            match &system.system {
                Some(_) if systems.iter().any(is_shared) => {
                    consoles.remove(path);
                }
                Some(system) => {
                    consoles.insert(path.clone(), system.clone());
                }
                None => {}
            }
        }
        // Discs of two consoles that lie in one folder with the same name are two games.
        for entry in &library.entries {
            let path = entry.path.strip_prefix(root).ok().and_then(slashed);
            if let (Some(path), Some(system)) = (path, &entry.system)
                && scan.find(&path).is_some()
            {
                consoles.insert(path, system.clone());
            }
        }
        let mut apart = Vec::new();
        let mut discs: Vec<DiscSet> = Vec::new();
        for entry in library.entries.iter().filter(|entry| entry.path.starts_with(root)) {
            let mut set = DiscSet::new();
            for (disc, path) in &entry.discs {
                match path.strip_prefix(root).ok().and_then(slashed) {
                    Some(path) => set.push((*disc, path)),
                    // The reader has a note about a disc that isn't there.
                    None if !path.exists() => {}
                    None => {
                        let text = format!(
                            "Disc {disc} of this game is in {}, too far from the others to be \
                             joined. It is a game of its own.",
                            path.display()
                        );
                        apart.push(note("disc-apart", entry.path.clone(), &text));
                    }
                }
            }
            discs.extend((!set.is_empty()).then_some(set));
        }
        let mut grouped = group::group(&scan, &consoles, &discs, progress)?;
        grouped.notes.extend(apart);
        let is_save = |note: &&Note| note.code == "save-beside-game";
        let saves = library.notes.iter().filter(is_save).filter_map(|n| n.path.clone()).collect();
        let listed_only = library.listed_only.iter().cloned().collect();
        let needed = HashSet::new();
        Ok(Tree { scan, grouped, consoles, systems, saves, listed_only, needed })
    }

    /// Arcade sets that a list leaves out, although its games need them: every BIOS and device
    /// beside them, and the sets that the arcade lists name for them, such as a parent.
    fn needed_sets(
        &self,
        library: &SourceLibrary,
        known: &HashSet<String>,
        lists: Lists,
    ) -> Vec<String> {
        let listed = library.entries.iter().filter_map(|entry| {
            let path = self.relative(&entry.path)?;
            let system = entry.system.clone().or(self.system_for(entry, library)?.system)?;
            has_sets(&system).then_some(path)
        });
        let listed: Vec<String> = listed.chain(known.iter().cloned()).collect();
        let folders: HashSet<&str> = listed.iter().map(|path| parent(path)).collect();
        let mut wanted = HashSet::new();
        for path in &listed {
            let game = self.launched(path);
            let found = game.and_then(|game| arcade::inspect(&self.scan, &game, lists));
            let names = found.into_iter().flat_map(|found| found.needed);
            wanted.extend(names.map(|name| join(parent(path), &name).to_lowercase()));
        }
        let is_needed = |path: &&String| {
            let set = file_name(stem(path)).to_lowercase();
            wanted.contains(&path.to_lowercase())
                || folders.contains(parent(path)) && known_dependency(&set).is_some()
        };
        self.scan.unlisted.iter().flatten().filter(is_needed).cloned().collect()
    }

    /// Sheets that no list names, but that name a listed track: a list can start `track01.bin`
    /// of a disc with a `disc.gdi`.
    fn sheets_of_tracks(&self, library: &SourceLibrary) -> Vec<String> {
        let is_sheet = |path: &&String| matches!(extension(path).as_str(), "cue" | "gdi");
        let mut sheets: Vec<&String> =
            self.scan.unlisted.iter().flatten().filter(is_sheet).collect();
        // A disc can have both. Only a GDI knows where the tracks of a Dreamcast disc lie.
        sheets.sort_by_key(|path| extension(path) != "gdi");
        let mut sheet_of: HashMap<String, &String> = HashMap::new();
        for sheet in sheets {
            for track in self.tracks_of(sheet) {
                sheet_of.entry(track).or_insert(sheet);
            }
        }
        let has_sheet = |game: &Game| game.parts.iter().any(|part| part.role == Role::Descriptor);
        let find = |entry: &SourceEntry| {
            let path = self.relative(&entry.path)?;
            let sheet = sheet_of.get(&path.to_lowercase())?;
            let game = self.launched(&path)?;
            (!has_sheet(&game)).then(|| sheet.to_string())
        };
        library.entries.iter().filter_map(find).collect()
    }

    /// The files that a sheet names, in lower case.
    fn tracks_of(&self, sheet: &str) -> Vec<String> {
        let full = self.scan.full_path(sheet);
        let is_sheet = std::fs::metadata(&full).is_ok_and(|file| file.len() <= MAX_SHEET);
        let bytes = is_sheet.then(|| std::fs::read(&full).ok()).flatten().unwrap_or_default();
        let kind = descriptors::kind_of(sheet);
        let tracks = kind.and_then(|kind| descriptors::parse(kind, file_name(sheet), &bytes).ok());
        let tracks = tracks.unwrap_or_default();
        let tracks = tracks.iter().filter_map(|track| resolve(parent(sheet), &track.path()));
        tracks.map(|track| track.to_lowercase()).collect()
    }

    /// The game that an entry of a list starts. A list that names every game means a folder as one.
    pub fn launched(&self, path: &str) -> Option<Game> {
        let is_whole = self.listed_only.contains(&self.system_of(path).path);
        self.grouped.launched(&self.scan, path, is_whole)
    }

    /// The system that an entry names. Its folder can lie in the folder of another system.
    pub fn system_for(&self, entry: &SourceEntry, library: &SourceLibrary) -> Option<SourceSystem> {
        let mut systems = library.systems.iter();
        let is_it = |s: &&SourceSystem| s.folder == entry.folder && entry.path.starts_with(&s.path);
        systems.find(is_it).cloned()
    }

    pub fn relative(&self, path: &Path) -> Option<String> {
        slashed(path.strip_prefix(&self.scan.root).ok()?)
    }

    pub fn system_of(&self, path: &str) -> SourceSystem {
        let holds = |folder: &str| {
            folder.is_empty()
                || path == folder
                || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
        };
        // The tree starts at a system folder, so the last one always holds the path.
        let found = self.systems.iter().find(|(folder, _)| holds(folder));
        found.or(self.systems.last()).map(|(_, system)| system.clone()).unwrap_or_default()
    }

    /// Whether a game that no list mentions belongs to the source.
    pub fn takes_unlisted(&self, game: &Game) -> bool {
        self.needed.contains(&game.entry)
            || !self.listed_only.contains(&self.system_of(&game.entry).path)
    }

    pub fn is_save(&self, path: &str) -> bool {
        self.scan.find(path).is_some_and(|file| {
            saves::is_save(path, file.size) && !parent(path).split('/').any(saves::is_private)
        }) || self.saves.contains(&self.scan.full_path(path))
    }

    /// The record of a game that no list mentions.
    pub fn unlisted_entry(&self, game: &Game) -> SourceEntry {
        let system = self.system_of(&game.entry);
        let path = self.scan.full_path(&game.entry);
        let inside = path.strip_prefix(&system.path).ok().and_then(slashed).unwrap_or_default();
        SourceEntry {
            key: join(&system.folder, &inside),
            folder: system.folder.clone(),
            path,
            ..SourceEntry::default()
        }
    }
}
