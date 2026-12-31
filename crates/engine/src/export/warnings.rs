//! Games that may not start or show as they should at the destination, grouped by one cause each.
//!
//! What no source settles is kept apart in [`Checks::not_known`] and never warned about.

use super::PlannedGame;
use super::layout::split_type;
use super::media::Choice;
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::files::{FileHash, Status, StoredFile};
use crate::system_files::sources::facts;
use formats::arcade::{self, Entry, SetList, Why};
use formats::bios::{self, BiosFile, Found, Level, Need, Query, State};
use formats::model::{ExportGame, Field};
use formats::paths::file_name;
use formats::players::{self, Answer};
use formats::rules::Target;
use formats::systems::{self, Folder};
use formats::write::{self, media_place};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

formats::named_enum! {
    Cause {
        SystemFile = "system_file",
        FileFormat = "file_format",
        Playlist = "playlist",
        ArcadeSet = "arcade_set",
        /// Games with one name for their pictures, where the launcher looks at nothing else.
        SameName = "same_name",
        /// The destination has no folder for the console.
        Console = "console",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub cause: Cause,
    pub system: String,
    pub text: String,
    /// Release ids.
    pub games: Vec<i64>,
    /// The system file that would solve it.
    pub file: Option<String>,
}

impl Warning {
    /// The same for the same cause in a later plan, so that an accepted risk stays accepted.
    pub fn id(&self) -> String {
        format!("{}/{}/{}", self.cause, self.system, self.file.as_deref().unwrap_or(&self.text))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Checks {
    pub warnings: Vec<Warning>,
    pub not_known: Vec<Warning>,
}

/// A system file that goes along, and its path below the export root.
pub(super) struct SystemCopy {
    pub path: String,
    pub file: StoredFile,
}

pub(super) struct Checker<'a> {
    target: &'a Target,
    /// The collector's system files, with what the catalog has when it is a file for the
    /// BIOS folder and not an arcade set among the games.
    have: Vec<(Found, Option<StoredFile>)>,
    /// Console, emulator and region decide about system files, so each is worked out once.
    known: HashMap<(String, Option<&'static str>, String), Vec<Outcome>>,
    /// Emulators chosen for whole consoles that the target takes, by console id.
    consoles: BTreeMap<String, String>,
    copies: BTreeMap<String, StoredFile>,
    arcade: Option<Arc<SetList>>,
    /// Arcade sets that go along, by console.
    sets: HashSet<(String, String)>,
    warnings: BTreeMap<(Cause, String, String), Warning>,
    not_known: BTreeMap<(Cause, String, String), Warning>,
}

#[derive(Clone)]
struct Outcome {
    text: String,
    file: String,
    known: bool,
}

/// What the checks look at in one game that goes along.
pub(super) struct Subject<'a> {
    pub game: &'a PlannedGame,
    pub folder: &'a Folder,
    pub region: &'a str,
    /// False for a game that is a folder.
    pub starts_a_file: bool,
    /// Names in a playlist or cue sheet that lead to no file of the game.
    pub lost_names: &'a [String],
}

impl<'a> Checker<'a> {
    pub fn new(
        catalog: &Catalog,
        target: &'a Target,
        arcade: Option<Arc<SetList>>,
        consoles: BTreeMap<String, String>,
    ) -> Result<Self> {
        let mut have = Vec::new();
        let files = catalog.system_files()?;
        let ids: Vec<i64> = files.iter().map(|(file, _)| file.id).collect();
        let hashes = catalog.hashes(&ids)?;
        for (file, use_) in files.into_iter().filter(|(file, _)| file.status != Status::Missing) {
            let hashes = hashes.get(&file.id).map_or(&[][..], Vec::as_slice);
            let facts = Found { size: Some(file.size), ..facts(&use_.name, hashes) };
            have.push((facts, Some(file)));
        }
        // The lists leave out a choice that the target would ignore, so the device uses its own.
        let mut consoles = consoles;
        consoles.retain(|system, name| write::console_refuses(target, system, name).is_none());
        Ok(Checker {
            target,
            have,
            known: HashMap::new(),
            consoles,
            copies: BTreeMap::new(),
            arcade,
            sets: HashSet::new(),
            warnings: BTreeMap::new(),
            not_known: BTreeMap::new(),
        })
    }

    /// An arcade set that is among the exported files. Call it for all of them first.
    pub fn add_set(&mut self, game: &PlannedGame) {
        let name = file_name(&game.listed.entry);
        self.sets.insert((game.system.clone(), split_type(name).0.to_string()));
        if game.needed {
            self.have.push((Found { name: name.into(), ..Found::default() }, None));
        }
    }

    pub fn has_arcade_list(&self) -> bool {
        self.arcade.is_some()
    }

    pub fn check(&mut self, subject: &Subject, hashes: &[FileHash]) {
        let game = subject.game;
        let console = self.consoles.get(&game.system).map(String::as_str);
        let emulator = emulator(self.target, subject.folder, &game.listed, console);
        self.system_files(game, emulator, subject.region);
        self.format(subject, emulator);
        if let Some(name) = subject.lost_names.first() {
            let text = "A playlist or cue sheet names a file that the game doesn't have.";
            self.warn(Cause::Playlist, game, text.into(), Some(name.clone()));
        }
        let depth = game.listed.entry.matches('/').count();
        if self.target.roms.max_depth.is_some_and(|most| depth > most as usize) {
            let text = format!("{} doesn't look so deep into folders.", self.target.name);
            self.warn(Cause::Console, game, text, None);
        }
        if arcade::has_sets(&game.system) {
            self.arcade_set(game, hashes);
        }
    }

    /// Games for which the target looks for a picture in the same place, when one goes there.
    pub fn same_names<'g>(&mut self, games: impl Iterator<Item = (&'g PlannedGame, &'g [Choice])>) {
        let mut places: BTreeMap<String, (bool, BTreeMap<i64, &PlannedGame>)> = BTreeMap::new();
        for (game, choices) in games {
            for (index, slot) in self.target.media.iter().enumerate() {
                // Pictures by title are named when the titles are final.
                if !slot.path.contains("{stem}") {
                    continue;
                }
                // Launchers that find pictures by a tag get different names for these games.
                let path = media_place(self.target, slot, &game.listed, "", true);
                let (has_picture, games) = places.entry(path.to_lowercase()).or_default();
                *has_picture |= choices.iter().any(|choice| choice.slot == index);
                games.insert(game.release, game);
            }
        }
        let shared = places.into_values().filter(|(has, games)| *has && games.len() > 1);
        let games: BTreeMap<i64, &PlannedGame> = shared.flat_map(|(_, games)| games).collect();
        for game in games.into_values() {
            let text = format!(
                "{} finds pictures by file name. Another game has the same name for its picture, \
                 so both can show the same one.",
                self.target.name
            );
            self.warn(Cause::SameName, game, text, None);
        }
    }

    /// The whole console stays behind.
    pub fn no_console(&mut self, game: &PlannedGame) {
        let name = systems::get(&game.system).map_or(game.system.as_str(), |system| system.name);
        let text = format!("{} has no folder for {name}.", self.target.name);
        self.warn(Cause::Console, game, text, None);
    }

    /// The launcher on this card has no entry for the console.
    pub fn not_set_up(&mut self, game: &PlannedGame) {
        let name = systems::get(&game.system).map_or(game.system.as_str(), |system| system.name);
        let text = format!("The device isn't set up for {name} and wouldn't show its games.");
        self.warn(Cause::Console, game, text, None);
    }

    pub fn hidden(&mut self, game: &PlannedGame, why: &str) {
        self.warn(Cause::Console, game, why.to_string(), None);
    }

    fn system_files(&mut self, game: &PlannedGame, emulator: Option<&'static str>, region: &str) {
        let key = (game.system.clone(), emulator, region.to_string());
        let outcomes = match self.known.get(&key) {
            Some(outcomes) => outcomes.clone(),
            None => {
                let outcomes = self.look_up(&key);
                self.known.insert(key, outcomes.clone());
                outcomes
            }
        };
        for Outcome { text, file, known } in outcomes {
            if known {
                self.warn(Cause::SystemFile, game, text, Some(file));
            } else {
                self.note(Cause::SystemFile, game, text, Some(file));
            }
        }
    }

    fn look_up(&mut self, key: &(String, Option<&'static str>, String)) -> Vec<Outcome> {
        let (system, emulator, region) = key;
        let query =
            Query { system, target: &self.target.product, emulator: *emulator, region, mode: "" };
        let console = systems::get(system).map_or(system.as_str(), |system| system.name);
        let have: Vec<Found> = self.have.iter().map(|(found, _)| found.clone()).collect();
        let mut outcomes = Vec::new();
        let mut needs = bios::needs(&query);
        if let Some(list) = &self.arcade {
            bios::add_members(&mut needs, list);
        }
        for need in needs {
            let file = names(&need);
            let mut add = |text: String, known| {
                outcomes.push(Outcome { text, file: file.clone(), known });
            };
            match bios::check(&need, &have) {
                State::Satisfied { file, found } | State::Unverified { file, found } => {
                    self.copy(&need.files[file].path, found);
                }
                State::DifferentBytes { file: at, found } => {
                    self.copy(&need.files[at].path, found);
                    let text = format!("{file} for {console} isn't one of the known versions.");
                    add(text, false);
                }
                State::Missing => add(format!("{console} games need {file}."), true),
                State::NotKnown => {
                    add(format!("{console} games may need {file}."), false);
                }
                State::AskRegion => {
                    let one = |file: &BiosFile| Need {
                        level: need.level,
                        files: vec![file.clone()],
                        ask_region: false,
                    };
                    let states = need.files.iter().map(|file| bios::check(&one(file), &have));
                    let there: Vec<(usize, usize)> = states
                        .enumerate()
                        .filter_map(|(at, state)| match state {
                            State::Satisfied { found, .. }
                            | State::Unverified { found, .. }
                            | State::DifferentBytes { found, .. } => Some((at, found)),
                            _ => None,
                        })
                        .collect();
                    for (at, found) in &there {
                        self.copy(&need.files[*at].path, *found);
                    }
                    let required = need.level == Level::Required && there.is_empty();
                    if required {
                        add(format!("{console} games need {file}."), true);
                    } else if there.len() < need.files.len() && need.level != Level::Optional {
                        let text = format!("{console} games may need {file}, by their region.");
                        add(text, false);
                    }
                }
                State::OptionalAbsent => {}
            }
        }
        outcomes
    }

    /// Not every target has a folder for system files that all emulators share.
    fn copy(&mut self, path: &str, found: usize) {
        let place = match (path.strip_prefix('/'), &self.target.bios) {
            (Some(path), _) => path.to_string(),
            (None, Some(folder)) => format!("{folder}/{path}"),
            (None, None) => return,
        };
        if let Some(file) = &self.have[found].1 {
            self.copies.entry(place).or_insert_with(|| file.clone());
        }
    }

    fn format(&mut self, subject: &Subject, emulator: Option<&str>) {
        let game = subject.game;
        let kind = split_type(file_name(&game.listed.entry)).1.trim_start_matches('.');
        // The dot in the name of a folder means nothing.
        if kind.is_empty() || !subject.starts_a_file {
            return;
        }
        let cause = match kind.eq_ignore_ascii_case("m3u") {
            true => Cause::Playlist,
            false => Cause::FileFormat,
        };
        if !subject.folder.accepts(kind) {
            let text = format!("{} doesn't list .{kind} files for this console.", self.target.name);
            return self.warn(cause, game, text, None);
        }
        let answer = emulator.map_or(Answer::Unknown, |emulator| {
            players::opens(&self.target.product, &game.system, emulator, kind)
        });
        match (answer, emulator) {
            (Answer::No, Some(emulator)) => {
                let name = emulator.strip_prefix("libretro/").unwrap_or(emulator);
                self.warn(cause, game, format!("{name} doesn't open .{kind} files."), None);
            }
            (Answer::Unknown, _) => {
                let text = format!("Whether the emulator opens .{kind} files isn't known.");
                self.note(cause, game, text, None);
            }
            _ => {}
        }
    }

    /// Only a list of the sets that the emulator takes can tell. Nothing is said without one.
    fn arcade_set(&mut self, game: &PlannedGame, hashes: &[FileHash]) {
        let Some(list) = self.arcade.take() else { return };
        let set = split_type(file_name(&game.listed.entry)).0;
        let entries = members(hashes);
        let version = format!("{} {}", list.name, list.version);
        let version = version.trim();
        let found = arcade::identify(std::slice::from_ref(&list), set, &entries).into_iter().next();
        if list.kind(set).is_none() {
            self.warn(Cause::ArcadeSet, game, format!("The set isn't in {version}."), None);
        } else if entries.is_empty() {
            let text = "The content of the set hasn't been read yet.".to_string();
            self.note(Cause::ArcadeSet, game, text, None);
        } else if let Some(style) = found.and_then(|found| found.style) {
            let needed = list.needed_files(set, style);
            let archives = needed.iter().flat_map(|needed| &needed.archives);
            let absent = |set: &str| !self.sets.contains(&(game.system.clone(), set.to_string()));
            let missing: Vec<(Why, String)> = archives
                .filter(|archive| absent(&archive.set))
                .map(|archive| (archive.why, format!("{}.zip", archive.set)))
                .collect();
            for (why, file) in missing {
                let what = match why {
                    Why::Parent => "The parent set",
                    Why::Bios => "The BIOS set",
                    Why::Device => "The device set",
                    Why::Game => "The set",
                };
                let text = format!("{what} {file} is missing.");
                self.warn(Cause::ArcadeSet, game, text, Some(file));
            }
        } else {
            let text =
                format!("Files of the set differ from {version}. It is for another version.");
            self.warn(Cause::ArcadeSet, game, text, None);
        }
        self.arcade = Some(list);
    }

    fn warn(&mut self, cause: Cause, game: &PlannedGame, text: String, file: Option<String>) {
        add(&mut self.warnings, cause, game, text, file);
    }

    fn note(&mut self, cause: Cause, game: &PlannedGame, text: String, file: Option<String>) {
        add(&mut self.not_known, cause, game, text, file);
    }

    pub fn finish(self) -> (Checks, Vec<SystemCopy>) {
        let sorted = |found: BTreeMap<_, Warning>| {
            let mut found: Vec<Warning> = found.into_values().collect();
            found.sort_by_key(|warning| std::cmp::Reverse(warning.games.len()));
            found
        };
        let copies = self.copies.into_iter().map(|(path, file)| SystemCopy { path, file });
        let checks = Checks { warnings: sorted(self.warnings), not_known: sorted(self.not_known) };
        (checks, copies.collect())
    }
}

fn add(
    to: &mut BTreeMap<(Cause, String, String), Warning>,
    cause: Cause,
    game: &PlannedGame,
    text: String,
    file: Option<String>,
) {
    let system = &game.system;
    let warning = to.entry((cause, system.clone(), text.clone())).or_insert_with(|| Warning {
        cause,
        system: system.clone(),
        text,
        games: Vec::new(),
        file,
    });
    warning.games.push(game.release);
}

/// The program that will start a game: the one chosen for it when the target knows such a
/// choice, else the one chosen for its console, else the console's usual one.
fn emulator(
    target: &Target,
    folder: &Folder,
    game: &ExportGame,
    console_choice: Option<&str>,
) -> Option<&'static str> {
    let chosen = |field: Field| {
        target.field(field)?;
        game.fields.get(&field).filter(|name| !name.is_empty())
    };
    // Boards such as CPS-1 are played by the arcade emulators.
    let console = if arcade::has_sets(&game.system) { "arcade" } else { &game.system };
    let known = |name: &str| players::emulator_id(console, name);
    // A core belongs to its emulator: `mednafen` with `psx` is no RetroArch core.
    let own = match (chosen(Field::Emulator), chosen(Field::Core)) {
        (Some(emulator), Some(core)) => Some(format!("{emulator}/{core}")),
        (Some(emulator), None) => Some(emulator.clone()),
        (None, Some(core)) => Some(format!("libretro/{core}")),
        (None, None) => None,
    };
    let own = own.and_then(|name| known(&name));
    own.or_else(|| known(console_choice?)).or_else(|| known(folder.default_emulator))
}

/// `scph5500.bin or scph5501.bin`.
fn names(need: &Need) -> String {
    let names: BTreeSet<&str> = need.files.iter().map(|file| file_name(&file.path)).collect();
    names.into_iter().collect::<Vec<_>>().join(" or ")
}

fn members(hashes: &[FileHash]) -> Vec<Entry> {
    let member = |hash: &FileHash| {
        Some(Entry {
            name: hash.scope.strip_prefix("member:").filter(|_| hash.algo == "crc32")?.into(),
            size: hash.size.unwrap_or_default(),
            crc32: u32::from_str_radix(&hash.value, 16).ok()?,
        })
    };
    hashes.iter().filter_map(member).collect()
}

#[cfg(test)]
mod tests;
