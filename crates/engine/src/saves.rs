//! Backs up saved games into the vault (D-113). The saves of a place are linked to games by the
//! names of the games' files there and copied when they are new or changed. Nothing is ever
//! written where they are found.
//!
//! A copy goes to `saves/<ab>/<copy id>`, where the copy id is the start of its fingerprint and
//! `ab` its first two characters. The same bytes are stored once, also for two games, so the
//! file is named after neither: the catalog keeps each copy's game, name and place.

use crate::catalog::files::FileKind;
use crate::catalog::saves::{Found, Recorded, SaveKind};
use crate::import::saves::{FOLDERS, is_save, is_state};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, copy, hash};
use formats::paths::{extension, file_name, file_stem, parent};
use formats::systems;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Files in a folder of saves that are no saves: pictures of save states, notes and logs.
const NOT_SAVES: &[&str] = &["png", "jpg", "jpeg", "bmp", "txt", "log", "db", "cfg", "ini", "xml"];

/// A file at a place that may be a saved game.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: PathBuf,
    /// Below the place, with `/`. What the place showed is noted by it.
    pub below: String,
    /// As the person is shown where it is.
    pub shown: String,
}

/// The name of a game's file at a place, which its saves are named after.
#[derive(Debug, Clone)]
pub struct GameName {
    pub release: i64,
    pub system: String,
    /// The file's name, such as `Orbit.gba` or `Voyage.m3u`.
    pub name: String,
    /// Folder names in lower case that tell its console, such as its folder there.
    pub hints: Vec<String>,
    /// The next export gives the game this name. An old name is still on the card.
    pub current: bool,
}

/// The games' names at a place, by full name and by name without its type, in lower case.
#[derive(Debug, Default)]
pub struct Names {
    games: Vec<GameName>,
    by_name: HashMap<String, Vec<usize>>,
    systems: HashMap<String, String>,
}

impl Names {
    pub fn add(&mut self, game: GameName) {
        let at = self.games.len();
        let name = game.name.to_lowercase();
        let stem = file_stem(&name).to_string();
        for key in [name, stem] {
            let games = self.by_name.entry(key).or_default();
            if !games.contains(&at) {
                games.push(at);
            }
        }
        for hint in &game.hints {
            self.systems.entry(hint.clone()).or_insert_with(|| game.system.clone());
        }
        self.games.push(game);
    }

    /// The game that a save is named after, with the part of its name that follows the game's,
    /// such as `.srm`. `None` when no single game fits.
    fn link(&self, below: &str) -> Option<(&GameName, String)> {
        let name = file_name(below).to_lowercase();
        let folders: Vec<String> = parent(below).split('/').map(str::to_lowercase).collect();
        let mut end = name.len();
        while let Some(dot) = name[..end].rfind('.') {
            end = dot;
            let Some(found) = self.by_name.get(&name[..end]) else { continue };
            let mut games: Vec<&GameName> = found.iter().map(|&at| &self.games[at]).collect();
            // A save in the folder of another console is another game of that name.
            games.retain(|game| !folders.iter().any(|folder| names_other(folder, game)));
            if !is_one(&games) {
                let hinted = |game: &&GameName| game.hints.iter().any(|h| folders.contains(h));
                games.retain(hinted);
            }
            // Two games of that name: it belongs to neither for sure.
            let game = games.iter().find(|game| game.current).or(games.first());
            return game.filter(|_| is_one(&games)).map(|game| (*game, name[end..].to_string()));
        }
        None
    }

    /// The console that the folders of a save name, `unknown` when none does.
    fn system_of(&self, below: &str) -> String {
        let mut folders = parent(below).split('/').rev().map(str::to_lowercase);
        let system = |folder: String| match self.systems.get(&folder) {
            Some(system) => Some(system.clone()),
            None => systems::find(&folder).map(|system| system.id.to_string()),
        };
        folders.find_map(system).unwrap_or("unknown".into())
    }

    fn has_current(&self, release: i64) -> bool {
        self.games.iter().any(|game| game.release == release && game.current)
    }
}

/// Whether a folder names a console other than the game's.
fn names_other(folder: &str, game: &GameName) -> bool {
    !game.hints.iter().any(|hint| hint == folder)
        && systems::find(folder).is_some_and(|system| system.id != game.system)
}

/// The folder of the emulator or core that keeps a save of a game, such as `mgba`, in lower
/// case. Two cores keep a save each, and neither replaces the other. Empty when its folder is
/// one of saves, of the console or of the game.
fn core_of(below: &str, game: &GameName) -> String {
    let folder = file_name(parent(below)).to_lowercase();
    let game_name = file_stem(&game.name).to_lowercase();
    let is_other = |folder: &str| {
        FOLDERS.contains(&folder)
            || game.hints.iter().any(|hint| hint == folder)
            || systems::is_known(folder)
            || folder == game_name
    };
    if folder.is_empty() || is_other(&folder) { String::new() } else { folder }
}

fn is_one(games: &[&GameName]) -> bool {
    games.first().is_some_and(|first| games.iter().all(|game| game.release == first.release))
}

/// What a backup did, for the person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Backup {
    pub recorded: Recorded,
    /// Saves that are there, changed or not.
    pub found: usize,
    /// Save states that were left out, because the person said so.
    pub states_left: usize,
    /// Files that couldn't be read or copied, as the person is shown them. Nothing came of
    /// them, and the next backup tries again.
    pub unreadable: Vec<String>,
    /// How much more room the vault's drive needs for the changed saves. Then none was copied.
    pub missing_bytes: u64,
    /// Games whose saves there have the name of an older export, which the update changes. The
    /// launcher won't find them under the new one. With the save as shown.
    pub renamed: Vec<(i64, String)>,
}

/// Every file below a folder that can be a save, without following links: one could lead
/// anywhere. `below` is the folder's path below the place.
pub fn files_in(folder: &Path, below: &str, progress: &dyn Progress) -> Result<Vec<Candidate>> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), below.to_string())];
    while let Some((folder, below)) = folders.pop() {
        // A folder that isn't there or can't be read holds nothing to copy.
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            progress.check()?;
            let name = entry.file_name();
            let (Ok(kind), Some(name)) = (entry.file_type(), name.to_str()) else { continue };
            let path = formats::paths::join(&below, name);
            if kind.is_dir() {
                folders.push((entry.path(), path));
            } else if kind.is_file()
                && !name.starts_with('.')
                && !NOT_SAVES.contains(&extension(name).as_str())
                && entry.metadata().is_ok_and(|about| is_save(&path, about.len()))
            {
                found.push(Candidate { path: entry.path(), shown: path.clone(), below: path });
            }
        }
    }
    found.sort_by(|a, b| a.below.cmp(&b.below));
    Ok(found)
}

/// Whether a file lies in one of these folders, where `*` is any one folder name.
pub fn is_below(folders: &[String], path: &str) -> bool {
    let parts: Vec<&str> = parent(path).split('/').collect();
    folders.iter().any(|folder| {
        let pattern: Vec<&str> = folder.split('/').collect();
        pattern.len() <= parts.len()
            && pattern.iter().zip(&parts).all(|(want, part)| *want == "*" || want == part)
    })
}

/// Copies the saves that are new or changed since the place showed them last into the vault,
/// and notes them as one backup. `origin` is `destination:<id>` or `source:<id>`, `came_from`
/// its name. Save states only with `states`. `names` gives the games' names there, every one
/// only when a save changed: else it is only asked which saves the update renames. `room` is the
/// free space of the vault's drive, when it is known.
#[allow(clippy::too_many_arguments)]
pub fn back_up(
    vault: &Vault,
    origin: &str,
    came_from: &str,
    candidates: &[Candidate],
    names: impl FnOnce(bool) -> Result<Names>,
    states: bool,
    room: Option<u64>,
    progress: &dyn Progress,
) -> Result<Backup> {
    let seen = vault.catalog.seen_saves(origin)?;
    let mut backup = Backup::default();
    let mut read = Vec::new();
    let total = candidates.len() as u64;
    for (done, candidate) in candidates.iter().enumerate() {
        progress.report("saves", done as u64, total, &candidate.shown);
        let kind = if is_state(&candidate.below) { SaveKind::State } else { SaveKind::Save };
        if kind == SaveKind::State && !states {
            backup.states_left += 1;
            continue;
        }
        backup.found += 1;
        let size = fs::metadata(&candidate.path).map(|about| about.len());
        match size.map(|size| (size, hash::sha256(&candidate.path, progress))) {
            Ok((size, Ok(sha256))) => {
                let changed = seen.get(&candidate.below) != Some(&sha256);
                read.push((candidate, kind, size, sha256, changed));
            }
            Ok((_, Err(Error::Cancelled))) => return Err(Error::Cancelled),
            _ => backup.unreadable.push(candidate.shown.clone()),
        }
    }
    let changed: Vec<_> = read.iter().filter(|(.., changed)| *changed).collect();
    let names = names(!changed.is_empty())?;
    let mut renamed = HashSet::new();
    for (candidate, ..) in &read {
        if let Some((game, _)) = names.link(&candidate.below)
            && !game.current
            && names.has_current(game.release)
            && renamed.insert(game.release)
        {
            backup.renamed.push((game.release, candidate.shown.clone()));
        }
    }
    let needed: u64 = changed.iter().map(|(_, _, size, ..)| size).sum();
    if let Some(room) = room
        && needed > room
    {
        backup.missing_bytes = needed - room;
        backup.unreadable.extend(changed.iter().map(|(candidate, ..)| candidate.shown.clone()));
        progress.report("saves", total, total, "");
        return Ok(backup);
    }
    let mut found = Vec::new();
    for (candidate, kind, size, sha256, _) in changed {
        let name = file_name(&candidate.below).to_string();
        let (release, system, slot) = match names.link(&candidate.below) {
            Some((game, ending)) => {
                let core = core_of(&candidate.below, game);
                let slot = format!("game:{}:{core}:{ending}", game.release);
                (Some(game.release), game.system.clone(), slot)
            }
            None => {
                let system = names.system_of(&candidate.below);
                (None, system, format!("{origin}:{}", candidate.below))
            }
        };
        let wanted = format!("saves/{}/{}", &sha256[..2], &sha256[..16]);
        let file =
            match copy::add(vault, &candidate.path, sha256, FileKind::Save, &wanted, progress) {
                Ok(file) => file,
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                // A full drive, a name it refuses, or a save that changed while it was copied.
                Err(_) => {
                    backup.unreadable.push(candidate.shown.clone());
                    continue;
                }
            };
        let blank = *kind == SaveKind::Save && is_blank(&candidate.path);
        found.push(Found {
            file,
            sha256: sha256.clone(),
            size: *size,
            blank,
            release,
            system,
            slot,
            kind: *kind,
            name,
            found_at: candidate.shown.clone(),
            seen_as: candidate.below.clone(),
        });
    }
    progress.report("saves", total, total, "");
    backup.recorded = vault.catalog.record_backup(origin, came_from, &found)?;
    Ok(backup)
}

/// Whether a save holds one byte over and over, as a new or deleted one does.
fn is_blank(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else { return false };
    bytes.first().is_some_and(|first| bytes.iter().all(|byte| byte == first))
}
