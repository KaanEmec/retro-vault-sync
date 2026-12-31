//! Backs up saved games into the vault (D-113). The saves of a place are linked to games by the
//! names of the games' files there and copied when they are new or changed. Nothing is ever
//! written where they are found.
//!
//! A copy goes to `saves/<ab>/<copy id>`, where the copy id is the start of its fingerprint and
//! `ab` its first two characters. The same bytes are stored once, also for two games, so the
//! file is named after neither: the catalog keeps each copy's game, name and place.

use crate::catalog::files::{FileKind, Status};
use crate::catalog::saves::{Found, Recorded, SEVERAL, SaveKind};
use crate::drive::{Space, size_on_drive};
use crate::import::saves::{FOLDERS, is_private, is_save, is_state};
use crate::progress::Progress;
use crate::scan::{has_keys, is_leftover};
use crate::vault::Vault;
use crate::{Error, Result, copy, hash};
use formats::paths::{extension, file_name, file_stem, parent};
use formats::rules::Target;
use formats::{names, players, systems};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Files in a folder of saves that are no saves: pictures of save states and logs. Any other type
/// may be one, such as `Orbit.p8d.txt` of PICO-8: a file too many costs only space.
const NOT_SAVES: &[&str] = &["png", "jpg", "jpeg", "bmp", "log"];

/// Consoles that keep a save as a folder of files, where a picture belongs to the save.
const SAVE_FOLDER: &str = "savedata";

/// A file at a place that may be a saved game.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub path: PathBuf,
    /// Below the place, with `/`. What the place showed is noted by it.
    pub below: String,
    /// As the person is shown where it is.
    pub shown: String,
}

/// What a folder of saves holds.
#[derive(Debug, Default)]
pub struct Looked {
    pub saves: Vec<Candidate>,
    /// Files and folders that couldn't be read, below the place.
    pub unreadable: BTreeSet<String>,
    /// Links, which aren't followed: one could lead anywhere. EmuDeck on Linux links to the
    /// folders of its emulators.
    pub links: BTreeSet<String>,
    /// Folders that weren't looked into, because they can hold logins.
    pub private: BTreeSet<String>,
    /// Files with console keys, which are never copied.
    pub keys: BTreeSet<String>,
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
    /// The games that the next export gives a name.
    current: HashSet<i64>,
}

/// Whom a save belongs to, by its name and folders.
enum Fit<'a> {
    /// With the part of its name that follows the game's, such as `.srm`.
    Game(&'a GameName, String),
    /// Two games or more have the name, so it belongs to none for sure.
    Several,
    Nobody,
}

impl Names {
    pub fn add(&mut self, game: GameName) {
        let at = self.games.len();
        let name = game.name.to_lowercase();
        let stem = file_stem(&name).to_string();
        let mut keys = vec![name];
        // `Kite Bros. 3` of a game in a folder has no type.
        if is_ending(&keys[0][stem.len()..]) {
            keys.push(stem);
        }
        for key in keys {
            let games = self.by_name.entry(key).or_default();
            if games.last() != Some(&at) {
                games.push(at);
            }
        }
        if game.current {
            self.current.insert(game.release);
        }
        for hint in &game.hints {
            self.systems.entry(hint.clone()).or_insert_with(|| game.system.clone());
        }
        self.games.push(game);
    }

    /// The game that a save is named after.
    fn link(&self, below: &str) -> Fit<'_> {
        let name = file_name(below).to_lowercase();
        let folders: Vec<String> = parent(below).split('/').map(str::to_lowercase).collect();
        let mut end = name.len();
        while let Some(dot) = name[..end].rfind('.') {
            end = dot;
            // `Kite Bros. 3.srm` is no save of `Kite Bros`.
            if !is_ending(&name[end..]) {
                break;
            }
            let Some(found) = self.by_name.get(&name[..end]) else { continue };
            let mut games: Vec<&GameName> = found.iter().map(|&at| &self.games[at]).collect();
            // A save in the folder of another console is another game of that name.
            games.retain(|game| !folders.iter().any(|folder| names_other(folder, game)));
            if games.is_empty() {
                continue;
            }
            if !is_one(&games) {
                let is_hinted = |folder: &String, hint: &String| {
                    folder == hint || tag_of(folder) == Some(hint.as_str())
                };
                games.retain(|game| {
                    game.hints.iter().any(|hint| folders.iter().any(|f| is_hinted(f, hint)))
                });
            }
            let game = games.iter().find(|game| game.current).or(games.first());
            return match game.filter(|_| is_one(&games)) {
                Some(game) => Fit::Game(game, name[end..].to_string()),
                None => Fit::Several,
            };
        }
        Fit::Nobody
    }

    /// The console that the folders of a save name, `unknown` when none does.
    fn system_of(&self, below: &str) -> String {
        let mut folders = parent(below).split('/').rev().map(str::to_lowercase);
        let system = |folder: String| match self.systems.get(&folder) {
            Some(system) => Some(system.clone()),
            None => {
                let system = systems::find(&folder).filter(|system| !is_core(&folder, system.id));
                system.map(|system| system.id.to_string())
            }
        };
        folders.find_map(system).unwrap_or("unknown".into())
    }
}

/// Whether this can follow a game's name in the name of its save, such as `.gba.sav`. One with a
/// space is a part of a title.
fn is_ending(text: &str) -> bool {
    !text.contains(char::is_whitespace)
}

/// MinUI keeps save states in a folder of the console's tag and the core: `GB` of `gb-gambatte`.
fn tag_of(folder: &str) -> Option<&str> {
    folder.split_once('-').map(|(tag, _)| tag)
}

/// Whether a folder has the name of a core that runs games of this console, as RetroArch sorts
/// saves. Some cores have the name of one of their consoles: `mGBA` plays Game Boy too. A folder
/// with a console's id is taken for the console, as in Batocera's `saves/mame`.
fn is_core(folder: &str, system: &str) -> bool {
    systems::get(folder).is_none() && players::emulator_id(system, folder).is_some()
}

/// Whether a folder names a console other than the game's.
fn names_other(folder: &str, game: &GameName) -> bool {
    let is_other = |name: &str| {
        !game.hints.iter().any(|hint| hint == name)
            && systems::find(name).is_some_and(|system| system.id != game.system)
    };
    let is_own = systems::find(folder).is_some_and(|system| system.id == game.system);
    if is_own || game.hints.iter().any(|hint| hint == folder) {
        return false;
    }
    if is_other(folder) || tag_of(folder).is_some_and(is_other) {
        return !is_core(folder, &game.system);
    }
    // `Genesis Plus GX` has no saves of a Super Nintendo game.
    players::is_emulator(folder) && players::emulator_id(&game.system, folder).is_none()
}

/// Which of a game's discs a save is named after. Without a playlist each has a card of its own.
fn disc_of(game: &GameName) -> String {
    let disc = names::disc_name(&game.name);
    disc.map_or(String::new(), |disc| {
        format!("disc{}{}", disc.disc, disc.side.map(String::from).unwrap_or_default())
    })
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
            || (systems::is_known(folder) && !is_core(folder, &game.system))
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
    /// How many of them the vault has. It lacks those that couldn't be copied, and those whose
    /// copy the person removed.
    pub in_vault: usize,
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

/// Every file below a folder that can be a save. `below` is the folder's path below the place.
pub fn files_in(folder: &Path, below: &str, progress: &dyn Progress) -> Result<Looked> {
    let mut looked = Looked::default();
    let mut folders = vec![(folder.to_path_buf(), below.to_string())];
    while let Some((folder, below)) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            // The device made no save yet.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                looked.unreadable.insert(below);
                continue;
            }
        };
        for entry in entries {
            progress.check()?;
            let Ok(entry) = entry else {
                looked.unreadable.insert(below.clone());
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = formats::paths::join(&below, &name);
            if is_leftover(&name) {
                continue;
            }
            // Its size isn't known, and a folder can have saves of its own.
            let may_be_save = || is_save(&path, 0) || is_save(&format!("{path}/any"), 0);
            let (Ok(kind), Some(_)) = (entry.file_type(), entry.file_name().to_str()) else {
                if may_be_save() {
                    looked.unreadable.insert(path);
                }
                continue;
            };
            if kind.is_dir() && is_private(&name) {
                if may_be_save() {
                    looked.private.insert(path);
                }
            } else if kind.is_dir() {
                folders.push((entry.path(), path));
            } else if kind.is_symlink() {
                if may_be_save() {
                    looked.links.insert(path);
                }
            } else if kind.is_file() && has_keys(&name, &entry.path()) {
                looked.keys.insert(path);
            } else if kind.is_file() && !is_no_save(&path) {
                match entry.metadata() {
                    Ok(about) if is_save(&path, about.len()) => {
                        let (shown, path) = (path.clone(), entry.path());
                        looked.saves.push(Candidate { path, below: shown.clone(), shown });
                    }
                    Err(_) if may_be_save() => _ = looked.unreadable.insert(path),
                    _ => {}
                }
            }
        }
    }
    looked.saves.sort_by(|a, b| a.below.cmp(&b.below));
    Ok(looked)
}

/// Whether the type of a file in a folder of saves says that it is none.
fn is_no_save(path: &str) -> bool {
    let is_part = || parent(path).split('/').any(|name| name.eq_ignore_ascii_case(SAVE_FOLDER));
    NOT_SAVES.contains(&extension(path).as_str()) && !is_part()
}

/// The folder of a file that a target's rules leave out, because no source settles that it holds
/// only saves. The rules can name a folder of saves inside it, which is taken.
pub fn unconfirmed_folder(target: &Target, path: &str) -> Option<String> {
    let parts: Vec<&str> = parent(path).split('/').collect();
    // How closely these folders name where the file lies: by how many names, and how many of them
    // are no `*`.
    let closest = |folders: &[String]| {
        let around = folders.iter().filter_map(|folder| {
            let names: Vec<&str> = folder.split('/').collect();
            let is_same =
                |(name, part): (&&str, &&str)| *name == "*" || name.eq_ignore_ascii_case(part);
            let is_around = names.len() <= parts.len() && names.iter().zip(&parts).all(is_same);
            is_around.then(|| (names.len(), names.iter().filter(|name| **name != "*").count()))
        });
        around.max()
    };
    let left_out = closest(&target.saves_unconfirmed)?;
    (Some(left_out) >= closest(&target.saves)).then(|| parts[..left_out.0].join("/"))
}

/// Copies the saves that are new or changed since the place showed them last into the vault,
/// and notes them as one backup. `origin` is `destination:<id>` or `source:<id>`, `came_from`
/// its name. Save states only with `states`. `names` gives the games' names there, every one
/// only when a save changed: else it is only asked which saves the update renames. `room` is the
/// space of the vault's drive, when it is known.
///
/// A save that had no game when it came is linked once its game is there, also when it didn't
/// change: the game was imported later, or again. A copy whose file is gone from the vault gets
/// it back.
#[allow(clippy::too_many_arguments)]
pub fn back_up(
    vault: &Vault,
    origin: &str,
    came_from: &str,
    candidates: &[Candidate],
    names: impl FnOnce(bool) -> Result<Names>,
    states: bool,
    room: Option<Space>,
    progress: &dyn Progress,
) -> Result<Backup> {
    let seen = vault.catalog.seen_saves(origin)?;
    let loose = vault.catalog.loose_saves()?;
    let kept = vault.catalog.save_files()?;
    // Undo took the file away, and then an older catalog that knows the copy was put back.
    let is_gone = |sha256: &String| {
        kept.get(sha256).is_some_and(|files| !files.iter().any(|(path, _)| is_there(vault, path)))
    };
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
                let is_new = seen.get(&candidate.below) != Some(&sha256);
                let changed = is_new || is_gone(&sha256);
                let is_loose = !changed && loose.contains(&(sha256.clone(), name_of(candidate)));
                read.push((candidate, kind, size, sha256, changed, is_loose));
            }
            Ok((_, Err(Error::Cancelled))) => return Err(Error::Cancelled),
            _ => backup.unreadable.push(candidate.shown.clone()),
        }
    }
    let fingerprints: Vec<String> =
        read.iter().map(|(_, _, _, sha256, ..)| sha256.clone()).collect();
    let names = names(read.iter().any(|(.., changed, is_loose)| *changed || *is_loose))?;
    let mut renamed = HashSet::new();
    for (candidate, ..) in &read {
        if let Fit::Game(game, _) = names.link(&candidate.below)
            && !game.current
            && names.current.contains(&game.release)
            && renamed.insert(game.release)
        {
            backup.renamed.push((game.release, candidate.shown.clone()));
        }
    }
    read.retain(|(candidate, .., changed, is_loose)| {
        *changed || (*is_loose && matches!(names.link(&candidate.below), Fit::Game(..)))
    });
    if let Some(room) = room {
        let changed = read.iter().filter(|(.., changed, _)| *changed);
        let needed: u64 = changed.map(|(_, _, size, ..)| size_on_drive(*size, room.block)).sum();
        if needed > room.free {
            backup.missing_bytes = needed - room.free;
            let (left, linked) = read.into_iter().partition(|(.., changed, _)| *changed);
            let left: Vec<_> = left;
            backup.unreadable.extend(left.iter().map(|(candidate, ..)| candidate.shown.clone()));
            read = linked;
        }
    }
    let mut found = Vec::new();
    let mut rest = &read[..];
    while !rest.is_empty() {
        let (some, more) = rest.split_at(in_one_go(rest.iter().map(|(_, _, size, ..)| *size)));
        rest = more;
        vault.catalog.batch(|| {
            for (candidate, kind, size, sha256, ..) in some {
                let (release, system, slot) = match names.link(&candidate.below) {
                    Fit::Game(game, ending) => {
                        let core = core_of(&candidate.below, game);
                        let disc = disc_of(game);
                        let slot = format!("game:{}:{core}:{disc}{ending}", game.release);
                        (Some(game.release), game.system.clone(), slot)
                    }
                    nobody => {
                        let system = names.system_of(&candidate.below);
                        let place = format!("{origin}:{}", candidate.below);
                        let several = matches!(nobody, Fit::Several);
                        (None, system, if several { format!("{SEVERAL}{place}") } else { place })
                    }
                };
                let wanted = format!("saves/{}/{}", &sha256[..2], &sha256[..16]);
                let file = match copy::add(
                    vault,
                    &candidate.path,
                    sha256,
                    FileKind::Save,
                    &wanted,
                    progress,
                ) {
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
                    name: name_of(candidate),
                    found_at: candidate.shown.clone(),
                    seen_as: candidate.below.clone(),
                });
            }
            Ok(())
        })?;
    }
    progress.report("saves", total, total, "");
    backup.recorded = vault.catalog.record_backup(origin, came_from, &found)?;
    let kept = vault.catalog.save_files()?;
    let is_kept = |sha256: &String| {
        kept.get(sha256).is_some_and(|files| {
            files.iter().any(|(path, status)| *status != Status::Changed && is_there(vault, path))
        })
    };
    backup.in_vault = fingerprints.iter().filter(|sha256| is_kept(sha256)).count();
    Ok(backup)
}

fn is_there(vault: &Vault, path: &str) -> bool {
    vault.resolve(path).is_ok_and(|place| place.is_file())
}

/// How many of the next saves are copied before the catalog notes them together. Noting each one
/// by itself takes longer than copying it. Few enough that nobody else waits long for the catalog.
fn in_one_go(sizes: impl Iterator<Item = u64>) -> usize {
    const SAVES: usize = 50;
    const BYTES: u64 = 16 << 20;
    let mut bytes = 0;
    let fit = sizes.take(SAVES).take_while(|size| {
        bytes += size;
        bytes <= BYTES
    });
    fit.count().max(1)
}

fn name_of(candidate: &Candidate) -> String {
    file_name(&candidate.below).to_string()
}

/// Whether a save holds one byte over and over, as a new or deleted one does.
fn is_blank(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else { return false };
    bytes.first().is_some_and(|first| bytes.iter().all(|byte| byte == first))
}

#[cfg(test)]
mod tests;
