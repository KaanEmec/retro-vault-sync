mod grouping;
mod modern;

use super::*;
use crate::scan::scan;
use std::path::Path;
use tempfile::TempDir;

/// A source with the given files. Folders in `consoles` belong to the console of their name.
struct Source {
    dir: TempDir,
    scan: Scan,
    grouped: Grouped,
}

impl Source {
    fn new(files: &[(&str, &[u8])], consoles: &[&str]) -> Source {
        Source::made_by(|root| fixtures::tree(root, files), consoles)
    }

    fn made_by(make: impl FnOnce(&Path), consoles: &[&str]) -> Source {
        let dir = tempfile::tempdir().unwrap();
        make(dir.path());
        let scan = scan(dir.path(), &()).unwrap();
        let consoles = consoles.iter().map(|name| (name.to_string(), name.to_string())).collect();
        let grouped = group(&scan, &consoles, &[], &()).unwrap();
        Source { dir, scan, grouped }
    }

    /// Entries of all games.
    fn entries(&self) -> Vec<&str> {
        self.grouped.games.iter().map(|game| game.entry.as_str()).collect()
    }

    fn game(&self, entry: &str) -> &Game {
        let found = self.grouped.games.iter().find(|game| game.entry == entry);
        found.unwrap_or_else(|| panic!("no game {entry} in {:?}", self.entries()))
    }

    fn launched(&self, path: &str) -> Game {
        self.grouped.launched(&self.scan, path, false).unwrap()
    }
}

/// `name role disc` of every part, in order.
fn parts(game: &Game) -> Vec<String> {
    let line = |part: &Part| {
        let disc = part.disc.map_or(String::new(), |disc| format!(" {disc}"));
        format!("{} {}{disc}", part.name, part.role.as_str())
    };
    game.parts.iter().map(line).collect()
}

fn codes(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.code.as_str()).collect()
}
