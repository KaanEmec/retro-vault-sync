//! Turns files into games: which files belong together, in which order, and what is missing.
//!
//! References win over names. A playlist claims its discs, a cue sheet its tracks, and only
//! what is left is grouped by name or becomes a game of its own.

mod companions;
mod discs;
mod folders;
mod switch;
#[cfg(test)]
mod tests;

use crate::Result;
use crate::identify::types;
use crate::progress::Progress;
use crate::scan::{FoundFile, Scan, extension, note, parent};
use formats::model::Note;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Folders that belong to one console, as `path in the source -> console id`.
pub type Consoles = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Game,
    /// A small file that names something installed elsewhere, such as `Flight.ps3`.
    Pointer,
    /// Starts a program. It is kept and never run.
    Shortcut,
    /// An update or add-on whose game wasn't found.
    Orphan,
}

/// The names are those of `release_files.role` in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The only file, or the program that starts a folder.
    Entry,
    Playlist,
    Descriptor,
    Track,
    Disc,
    /// A file of a game folder.
    Member,
    Patch,
    Sidecar,
    Update,
    Addon,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Entry => "entry",
            Role::Playlist => "playlist",
            Role::Descriptor => "descriptor",
            Role::Track => "track",
            Role::Disc => "disc",
            Role::Member => "member",
            Role::Patch => "patch",
            Role::Sidecar => "sidecar",
            Role::Update => "update",
            Role::Addon => "addon",
        }
    }
}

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
    pub kind: Kind,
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
    pub system: Option<&'static str>,
    pub notes: Vec<Note>,
}

impl Game {
    fn new(kind: Kind, entry: &str) -> Game {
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

    fn single(kind: Kind, path: &str) -> Game {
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
    /// `None` when nothing is there.
    pub fn launched(&self, scan: &Scan, path: &str) -> Option<Game> {
        let real = scan.find(path).and_then(|file| file.link_to.as_deref()).unwrap_or(path);
        if let Some(&index) = self.by_entry.get(real).or_else(|| self.by_part.get(real)) {
            return self.games.get(index).cloned();
        }
        if scan.find(real).is_some() {
            // A launcher starts it, so it is a game whatever its type.
            let mut game = Game::single(Kind::Game, real);
            game.finish();
            return Some(game);
        }
        let files = scan.below(real);
        (!files.is_empty()).then(|| folders::whole(real, files, None, None))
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

/// Groups the files of a scan. Fails only when it is stopped.
pub fn group(scan: &Scan, consoles: &Consoles, progress: &dyn Progress) -> Result<Grouped> {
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
    grouping.discs_by_name();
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
            let mut game = match extension(&file.path).as_str() {
                // ES-DE reads up to this size and takes the text as the id of a title.
                "ps3" | "ps4" | "psvita" | "steam" if file.size <= 4096 => {
                    let mut game = Game::single(Kind::Pointer, &file.path);
                    let text = "This file only names a game that is installed elsewhere.";
                    game.notes.push(self.note("content-elsewhere", &file.path, text));
                    game
                }
                "lnk" | "url" | "desktop" | "sh" | "bat" | "cmd" => {
                    Game::single(Kind::Shortcut, &file.path)
                }
                extension if types::is_game(extension) => Game::single(Kind::Game, &file.path),
                _ => continue,
            };
            game.system = folders::system_of_suffix(&file.path);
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
