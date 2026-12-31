//! One folder of a source: its files, the games in them and the consoles of its folders.

use super::saves;
use crate::Result;
use crate::group::{self, Consoles, DiscSet, Game, Grouped};
use crate::identify;
use crate::progress::Progress;
use crate::scan::{Scan, note, scan};
use formats::model::{Note, SourceEntry, SourceLibrary, SourceSystem};
use formats::paths::{join, slashed};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) struct Tree {
    pub scan: Scan,
    pub grouped: Grouped,
    pub consoles: Consoles,
    /// Systems in this folder with their path relative to it, the deepest first.
    pub systems: Vec<(String, SourceSystem)>,
    /// Saved games that the reader named.
    pub saves: HashSet<PathBuf>,
}

impl Tree {
    pub fn read(root: &Path, library: &SourceLibrary, progress: &dyn Progress) -> Result<Tree> {
        let scan = scan(root, progress)?;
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
        for (path, system) in &systems {
            // What the reader says goes before what a name suggests.
            if let Some(system) = &system.system {
                consoles.insert(path.clone(), system.clone());
            }
        }
        let mut apart = Vec::new();
        let mut discs: Vec<DiscSet> = Vec::new();
        for entry in library.entries.iter().filter(|entry| entry.path.starts_with(root)) {
            let mut set = DiscSet::new();
            for (disc, path) in &entry.discs {
                match path.strip_prefix(root).ok().and_then(slashed) {
                    Some(path) => set.push((*disc, path)),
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
        Ok(Tree { scan, grouped, consoles, systems, saves })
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

    pub fn is_save(&self, path: &str) -> bool {
        self.scan.find(path).is_some_and(|file| saves::is_save(path, file.size))
            || self.saves.contains(&self.scan.full_path(path))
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
