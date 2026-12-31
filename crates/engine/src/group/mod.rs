//! Turns files into games: which files belong together, in which order, and what is missing.
//!
//! References win over names. A playlist claims its discs, a cue sheet its tracks, and only
//! what is left is grouped by name or becomes a game of its own.

mod companions;
pub(crate) mod discs;
mod folders;
mod switch;
#[cfg(test)]
mod tests;

use crate::Result;
pub use crate::catalog::releases::{ReleaseKind, Role};
use crate::identify::types;
use crate::progress::Progress;
use crate::scan::{FoundFile, Scan, note};
use formats::model::Note;
use formats::paths::parent;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Folders that belong to one console, as `path in the source -> console id`, and files that a
/// launcher lists for one.
pub type Consoles = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// In the source, relative to its root.
    pub path: String,
    /// Relative to the game's own folder.
    pub name: String,
    pub role: Role,
    pub disc: Option<u32>,
}

/// A file that a playlist or cue sheet names, but that isn't there.
#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub name: String,
    pub role: Role,
    pub disc: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub kind: ReleaseKind,
    /// What a launcher lists: a file, or a folder that stands for the game. Empty when the
    /// whole source is one game.
    pub entry: String,
    /// The file that starts the game. `None` when only the folder as a whole can be started.
    pub start: Option<String>,
    /// The smallest folder with all parts.
    pub folder: String,
    /// In order: the playlist, then disc after disc with its tracks, then the rest.
    /// Updates follow from the newest to the oldest.
    pub parts: Vec<Part>,
    pub missing: Vec<Missing>,
    /// The console, when the shape of the folder gives it away.
    pub system: Option<String>,
    pub notes: Vec<Note>,
}

impl Game {
    fn new(kind: ReleaseKind, entry: &str) -> Game {
        Game {
            kind,
            entry: entry.to_string(),
            start: Some(entry.to_string()),
            folder: String::new(),
            parts: Vec::new(),
            missing: Vec::new(),
            system: None,
            notes: Vec::new(),
        }
    }

    fn single(kind: ReleaseKind, path: &str) -> Game {
        let mut game = Game::new(kind, path);
        game.add(path, Role::Entry, None);
        game
    }

    /// A file named twice is still one part.
    fn add(&mut self, path: &str, role: Role, disc: Option<u32>) {
        if !self.parts.iter().any(|part| part.path == path) {
            self.parts.push(Part { path: path.to_string(), name: String::new(), role, disc });
        }
    }

    pub fn is_folder(&self) -> bool {
        self.start.as_ref() != Some(&self.entry)
    }

    /// Settles the game's folder and the names inside it.
    fn finish(&mut self) {
        let is_folder =
            self.is_folder() && self.parts.iter().all(|part| is_below(&part.path, &self.entry));
        let mut folder = if is_folder { self.entry.as_str() } else { parent(&self.entry) };
        while !self.parts.iter().all(|part| is_below(&part.path, folder)) {
            folder = parent(folder);
        }
        let inside = |path: &str| match folder.is_empty() {
            false if is_below(path, folder) => path[folder.len() + 1..].to_string(),
            _ => path.to_string(),
        };
        self.parts.iter_mut().for_each(|part| part.name = inside(&part.path));
        self.missing.iter_mut().for_each(|part| part.name = inside(&part.name));
        self.folder = folder.to_string();
    }
}

fn is_below(path: &str, folder: &str) -> bool {
    folder.is_empty() || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

#[derive(Debug, Clone, Default)]
pub struct Grouped {
    /// Sorted by entry.
    pub games: Vec<Game>,
    /// Files that belong to no game: pictures, texts, saved games and unknown types.
    pub unused: Vec<String>,
    /// Problems that belong to no single game.
    pub notes: Vec<Note>,
    by_entry: HashMap<String, usize>,
    by_part: HashMap<String, usize>,
}

impl Grouped {
    /// The whole game behind a file or folder that a launcher starts. Two discs that a
    /// launcher lists one by one give the same game, so compare `entry`.
    ///
    /// A folder around one game stands for that game. `None` when nothing is there, or when the
    /// folder holds several games. For `is_whole` the launcher itself says that a folder is one
    /// game, with everything in it.
    pub fn launched(&self, scan: &Scan, path: &str, is_whole: bool) -> Option<Game> {
        let real = scan.find(path).and_then(|file| file.link_to.as_deref()).unwrap_or(path);
        if let Some(&index) = self.by_entry.get(real).or_else(|| self.by_part.get(real)) {
            return self.games.get(index).cloned();
        }
        if scan.find(real).is_some() {
            // A launcher starts it, so it is a game whatever its type.
            let mut game = Game::single(ReleaseKind::Game, real);
            game.finish();
            return Some(game);
        }
        let files = scan.below(real);
        let of_game = |file: &FoundFile| {
            self.by_part.get(file.link_to.as_deref().unwrap_or(&file.path)).copied()
        };
        let mut inside: Vec<usize> = files.iter().filter_map(of_game).collect();
        inside.sort_unstable();
        inside.dedup();
        match inside[..] {
            _ if files.is_empty() => None,
            [one] if !is_whole => self.games.get(one).cloned(),
            [_, _, ..] if !is_whole => None,
            _ => {
                let mut game = folders::whole(real, files, None, None);
                game.finish();
                Some(game)
            }
        }
    }
}

struct Grouping<'a> {
    scan: &'a Scan,
    consoles: &'a Consoles,
    /// Paths by their lower case form, for references written on Windows.
    lower: HashMap<String, &'a str>,
    /// Files that belong to a game already.
    taken: HashSet<String>,
    games: Vec<Game>,
    notes: Vec<Note>,
}

/// The discs of one game as a launcher lists them: their numbers and files, in order.
pub type DiscSet = Vec<(u32, String)>;

/// Groups the files of a scan. What `listed` says about discs goes before their names. Fails only
/// when it is stopped.
pub fn group(
    scan: &Scan,
    consoles: &Consoles,
    listed: &[DiscSet],
    progress: &dyn Progress,
) -> Result<Grouped> {
    let mut grouping = Grouping {
        scan,
        consoles,
        lower: scan
            .files
            .iter()
            .map(|file| (file.path.to_lowercase(), file.path.as_str()))
            .collect(),
        taken: HashSet::new(),
        games: Vec::new(),
        notes: Vec::new(),
    };
    grouping.game_folders();
    progress.check()?;
    grouping.folders_beside_files();
    grouping.described_discs(progress)?;
    grouping.tracks_without_sheet();
    grouping.switch_titles();
    progress.check()?;
    grouping.single_files();
    let joined = grouping.discs_by_list(listed);
    grouping.discs_by_name(&joined);
    grouping.files_beside_games();
    Ok(grouping.finish())
}

impl<'a> Grouping<'a> {
    /// Files that could still become a game. A file behind a link is found under its real name.
    fn free(&self) -> impl Iterator<Item = &'a FoundFile> {
        self.scan
            .files
            .iter()
            .filter(|file| file.link_to.is_none() && !self.taken.contains(&file.path))
    }

    fn push(&mut self, game: Game) {
        self.taken.extend(game.parts.iter().map(|part| part.path.clone()));
        self.games.push(game);
    }

    fn note(&self, code: &str, path: &str, text: &str) -> Note {
        note(code, self.scan.full_path(path), text)
    }

    fn single_files(&mut self) {
        let files: Vec<&FoundFile> = self.free().collect();
        for file in files {
            let mut game = match types::type_of(&file.path).as_str() {
                // ES-DE reads up to this size and takes the text as the id of a title.
                "ps3" | "ps4" | "psvita" | "steam" if file.size <= 4096 => {
                    let mut game = Game::single(ReleaseKind::Pointer, &file.path);
                    let text = "This file only names a game that is installed elsewhere.";
                    game.notes.push(self.note("content-elsewhere", &file.path, text));
                    game
                }
                "lnk" | "url" | "desktop" | "sh" | "bat" | "cmd" => {
                    Game::single(ReleaseKind::Shortcut, &file.path)
                }
                file_type if types::is_game(file_type) => {
                    Game::single(ReleaseKind::Game, &file.path)
                }
                _ => continue,
            };
            game.system = folders::system_of_suffix(&file.path).map(str::to_string);
            self.push(game);
        }
    }

    fn finish(mut self) -> Grouped {
        self.games.iter_mut().for_each(Game::finish);
        self.games.sort_by(|a, b| a.entry.cmp(&b.entry));
        let unused = self.free().map(|file| file.path.clone()).collect();
        let mut grouped =
            Grouped { games: self.games, unused, notes: self.notes, ..Grouped::default() };
        for (index, game) in grouped.games.iter().enumerate() {
            grouped.by_entry.entry(game.entry.clone()).or_insert(index);
            for part in &game.parts {
                grouped.by_part.entry(part.path.clone()).or_insert(index);
            }
        }
        grouped
    }
}
