//! Backs up saved games into the vault (D-113). The saves of a place are linked to games by the
//! names of the games' files there and copied when they are new or changed. Nothing is ever
//! written where they are found.
//!
//! A copy goes to `saves/<system>/<game id>/<copy id>/<name>`, or for a memory card or another
//! save of no single game to `saves/<system>/cards/<card id>/<copy id>/<name>`. The copy id is the
//! start of its fingerprint, and the same bytes are stored once.

use crate::catalog::files::FileKind;
use crate::catalog::saves::{Found, Recorded, SaveKind};
use crate::import::saves::{is_save, is_state};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, copy, hash};
use formats::paths::{extension, file_name, file_stem, parent};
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
        folders.find_map(|folder| self.systems.get(&folder).cloned()).unwrap_or("unknown".into())
    }

    fn has_current(&self, release: i64) -> bool {
        self.games.iter().any(|game| game.release == release && game.current)
    }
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
    /// Files that couldn't be read, as the person is shown them. Nothing came of them.
    pub unreadable: Vec<String>,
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
/// its name. Save states only with `states`.
pub fn back_up(
    vault: &Vault,
    origin: &str,
    came_from: &str,
    candidates: &[Candidate],
    names: &Names,
    states: bool,
    progress: &dyn Progress,
) -> Result<Backup> {
    let seen = vault.catalog.seen_saves(origin)?;
    let mut backup = Backup::default();
    let mut found = Vec::new();
    let mut renamed = HashSet::new();
    let total = candidates.len() as u64;
    for (done, candidate) in candidates.iter().enumerate() {
        progress.report("saves", done as u64, total, &candidate.shown);
        let kind = if is_state(&candidate.below) { SaveKind::State } else { SaveKind::Save };
        if kind == SaveKind::State && !states {
            backup.states_left += 1;
            continue;
        }
        backup.found += 1;
        let sha256 = match hash::sha256(&candidate.path, progress) {
            Ok(sha256) => sha256,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(_) => {
                backup.unreadable.push(candidate.shown.clone());
                continue;
            }
        };
        let linked = names.link(&candidate.below);
        if let Some((game, _)) = linked
            && !game.current
            && names.has_current(game.release)
            && renamed.insert(game.release)
        {
            backup.renamed.push((game.release, candidate.shown.clone()));
        }
        if seen.get(&candidate.below) == Some(&sha256) {
            continue;
        }
        let name = file_name(&candidate.below).to_string();
        let copy_id = &sha256[..16];
        let (release, system, slot, wanted) = match linked {
            Some((game, ending)) => {
                let system = game.system.clone();
                let wanted = format!("saves/{system}/{}/{copy_id}/{name}", game.release);
                (Some(game.release), system, format!("game:{}:{ending}", game.release), wanted)
            }
            None => {
                let system = names.system_of(&candidate.below);
                let card = file_stem(&name);
                let wanted = format!("saves/{system}/cards/{card}/{copy_id}/{name}");
                (None, system, format!("{origin}:{}", candidate.below), wanted)
            }
        };
        let file = copy::add(vault, &candidate.path, &sha256, FileKind::Save, &wanted, progress)?;
        found.push(Found {
            file,
            sha256,
            release,
            system,
            slot,
            kind,
            name,
            found_at: candidate.shown.clone(),
            seen_as: candidate.below.clone(),
        });
    }
    progress.report("saves", total, total, "");
    backup.recorded = vault.catalog.record_backup(origin, came_from, &found)?;
    Ok(backup)
}

#[cfg(test)]
mod tests;
