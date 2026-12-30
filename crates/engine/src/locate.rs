//! Finds files that are missing in the vault among the person's own files. Nothing is copied
//! before a yes, and what goes in is compared once more.

use crate::catalog::files::{FileHash, FileKind, Status, StoredFile, check_relative};
use crate::catalog::releases::Release;
use crate::error::IoPath;
use crate::identify::content::sniff;
use crate::progress::Progress;
use crate::scan::{self, FoundFile, extension, file_name};
use crate::system_files::sources::{add_system_file, facts, raw, safe_name, uses_with};
use crate::system_files::{self, Entry, FoundSystemFile, Games};
use crate::vault::Vault;
use crate::{Error, Result, copy, hash};
use formats::bios::{self, Need, State};
use formats::rules::Target;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};

/// What is missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Wanted {
    /// A part of a game by its name, or a file of it, such as a cover, by its path in the vault.
    GameFile { game_id: i64, name: String },
    /// `system_files::Row::id`, or the id of a problem with a file.
    SystemFile { id: String },
}

formats::named_enum! {
    Certainty {
        /// The content is the expected one.
        Exact = "exact",
        /// Everything that can be compared fits, and the content is not known.
        Likely = "likely",
        /// It can't be used.
        Different = "different",
    }
}

/// The answer about a file. Nothing has been copied yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    #[serde(rename = "target")]
    pub wanted: Wanted,
    /// Name of what is missing.
    pub expected: String,
    pub path: PathBuf,
    #[serde(rename = "bytes")]
    pub size: u64,
    #[serde(rename = "match")]
    pub certainty: Certainty,
    pub reason: String,
    /// Games that the file is missing for.
    pub games: u64,
}

/// What a file is compared with.
enum Expected {
    /// It was in the vault, so its content is known.
    Stored(StoredFile),
    /// Something refers to it and nobody ever found it.
    Part {
        game: Box<Release>,
        name: String,
    },
    System {
        system: String,
        need: Need,
    },
}

struct Missing {
    wanted: Wanted,
    expected: Expected,
    name: String,
    games: u64,
}

/// A file outside the vault with its digests.
struct Candidate {
    path: PathBuf,
    file: FoundFile,
    hashes: Vec<FileHash>,
}

/// Compares one file with what is missing. `target` decides which system files are needed.
pub fn check(
    vault: &Vault,
    target: Option<&Target>,
    wanted: &Wanted,
    path: &Path,
    progress: &dyn Progress,
) -> Result<Match> {
    let missing = missing(vault, target, wanted)?;
    missing.compare(&Candidate::read(path, scan::single(path)?, progress)?)
}

/// Looks through a folder for everything that is missing. Finds each thing once, the surest
/// match first, and leaves out files that can't be used.
pub fn look_through(
    vault: &Vault,
    target: Option<&Target>,
    folder: &Path,
    progress: &dyn Progress,
) -> Result<Vec<Match>> {
    let scan = scan::scan(folder, progress)?;
    progress.check()?;
    let wanted = AllMissing::list(vault, target)?;
    let mut best: HashMap<usize, Match> = HashMap::new();
    for (i, file) in scan.files.iter().enumerate() {
        progress.report("locate", i as u64, scan.files.len() as u64, &file.path);
        let could_be = wanted.for_file(file);
        if could_be.is_empty() {
            continue;
        }
        let candidate = match Candidate::read(&scan.full_path(&file.path), file.clone(), progress) {
            Ok(candidate) => candidate,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            // A file that can't be read can't help either.
            Err(_) => continue,
        };
        for index in could_be {
            let found = wanted.missing[index].compare(&candidate)?;
            let is_better = best.get(&index).is_none_or(|old| found.certainty < old.certainty);
            if found.certainty != Certainty::Different && is_better {
                best.insert(index, found);
            }
        }
    }
    let mut found: Vec<_> = best.into_iter().collect();
    found.sort_by_key(|(index, _)| *index);
    Ok(found.into_iter().map(|(_, found)| found).collect())
}

/// Copies files into the vault for what was missing. All of them are compared again first,
/// and one that can't be used stops everything.
pub fn accept(
    vault: &Vault,
    target: Option<&Target>,
    matches: &[Match],
    progress: &dyn Progress,
) -> Result<()> {
    let mut accepted = Vec::new();
    for found in matches {
        let missing = missing(vault, target, &found.wanted)?;
        let candidate = Candidate::read(&found.path, scan::single(&found.path)?, progress)?;
        let now = missing.compare(&candidate)?;
        if now.certainty == Certainty::Different {
            return Err(Error::Refused(now.reason));
        }
        accepted.push((missing, candidate));
    }
    for (missing, candidate) in accepted {
        missing.fill(vault, candidate, progress)?;
    }
    Ok(())
}

fn missing(vault: &Vault, target: Option<&Target>, wanted: &Wanted) -> Result<Missing> {
    let gone = || Error::Refused("this file is no longer missing".into());
    match wanted {
        Wanted::SystemFile { id } => {
            if let Some(file) = id.strip_prefix("file:").and_then(|id| id.parse().ok()) {
                let file = vault.catalog.files(&[file])?.pop().ok_or_else(gone)?;
                return Missing::stored(vault, wanted.clone(), file);
            }
            let entry = system_files::entry(vault, target, id)?;
            Missing::needed(&entry, &vault.catalog.games_by_region()?).ok_or_else(gone)
        }
        Wanted::GameFile { game_id, name } => {
            let game = vault.catalog.releases(&[*game_id])?.pop().ok_or_else(gone)?;
            if game.parts.iter().any(|part| part.name == *name && part.file.is_none()) {
                return Ok(Missing::part(wanted.clone(), game, name.clone()));
            }
            let parts = game.parts.into_iter().filter_map(|part| Some((part.name, part.file?)));
            let media = game.media.into_iter().map(|media| (String::new(), media.file));
            let file = parts.chain(media).find(|(part, file)| part == name || file.path == *name);
            Missing::stored(vault, wanted.clone(), file.ok_or_else(gone)?.1)
        }
    }
}

/// Everything that is missing, with ways to find it without reading every file.
struct AllMissing {
    missing: Vec<Missing>,
    by_size: HashMap<u64, Vec<usize>>,
    by_name: HashMap<String, Vec<usize>>,
    system_files: Vec<usize>,
}

impl AllMissing {
    fn list(vault: &Vault, target: Option<&Target>) -> Result<AllMissing> {
        let mut missing = Vec::new();
        let problems = vault.catalog.problems()?;
        let incomplete = problems.iter().filter(|problem| problem.file.is_none());
        let incomplete = incomplete.filter_map(|problem| Some(problem.releases.first()?.release));
        let games = vault
            .catalog
            .releases(&BTreeSet::from_iter(incomplete).into_iter().collect::<Vec<_>>())?;
        let games: HashMap<i64, Release> = games.into_iter().map(|game| (game.id, game)).collect();
        for problem in problems {
            let game = problem.releases.first().map(|game| game.release);
            match (problem.file, game) {
                (Some(file), game) if file.status == Status::Missing => {
                    let wanted = match game.filter(|_| file.kind != FileKind::Bios) {
                        Some(game_id) => Wanted::GameFile { game_id, name: file.path.clone() },
                        None => Wanted::SystemFile { id: problem.id },
                    };
                    let (name, games) = (file.path.clone(), problem.releases.len() as u64);
                    missing.push(Missing { wanted, name, games, expected: Expected::Stored(file) });
                }
                (None, Some(game_id)) => {
                    let Some(game) = games.get(&game_id).cloned() else { continue };
                    let wanted = Wanted::GameFile { game_id, name: problem.name.clone() };
                    missing.push(Missing::part(wanted, game, problem.name));
                }
                _ => {}
            }
        }
        let counts = vault.catalog.games_by_region()?;
        let entries = system_files::entries(vault, target)?;
        missing.extend(entries.iter().filter_map(|entry| Missing::needed(entry, &counts)));
        let mut all = AllMissing {
            missing,
            by_size: HashMap::new(),
            by_name: HashMap::new(),
            system_files: Vec::new(),
        };
        for (i, missing) in all.missing.iter().enumerate() {
            match &missing.expected {
                Expected::Stored(file) if file.sha256.is_some() => {
                    all.by_size.entry(file.size).or_default().push(i);
                }
                Expected::Stored(_) | Expected::Part { .. } => {
                    let name = file_name(&missing.name).to_lowercase();
                    all.by_name.entry(name).or_default().push(i);
                }
                Expected::System { .. } => all.system_files.push(i),
            }
        }
        Ok(all)
    }

    fn for_file(&self, file: &FoundFile) -> Vec<usize> {
        let name = file_name(&file.path);
        let by_size = self.by_size.get(&file.size).into_iter().flatten();
        let by_name = self.by_name.get(&name.to_lowercase()).into_iter().flatten();
        let mut found: Vec<usize> = by_size.chain(by_name).copied().collect();
        if bios::could_be(name, file.size) {
            found.extend(&self.system_files);
        }
        found
    }
}

impl Candidate {
    fn read(path: &Path, file: FoundFile, progress: &dyn Progress) -> Result<Candidate> {
        let hashes = hash::full(path, &file, progress)?;
        Ok(Candidate { path: path.to_path_buf(), file, hashes })
    }

    fn sha256(&self) -> &str {
        raw(&self.hashes, "sha256")
    }
}

impl Missing {
    fn stored(vault: &Vault, wanted: Wanted, file: StoredFile) -> Result<Missing> {
        if !matches!(file.status, Status::Missing | Status::Changed) {
            return Err(Error::Refused("this file is no longer missing".into()));
        }
        let games = vault.catalog.affected(&[file.id])?.len() as u64;
        Ok(Missing { wanted, name: file.path.clone(), games, expected: Expected::Stored(file) })
    }

    fn part(wanted: Wanted, game: Release, name: String) -> Missing {
        let expected = Expected::Part { game: Box::new(game), name: name.clone() };
        Missing { wanted, name, games: 1, expected }
    }

    /// `None` when the entry is a file that is there.
    fn needed(entry: &Entry, counts: &[(Games, u64)]) -> Option<Missing> {
        let (system, need) = entry.need()?;
        // The person answers for the region by choosing the file.
        let need = Need { ask_region: false, ..need.clone() };
        Some(Missing {
            wanted: Wanted::SystemFile { id: entry.id.clone() },
            name: entry.name.clone(),
            games: entry.count(counts),
            expected: Expected::System { system: system.into(), need },
        })
    }

    fn compare(&self, candidate: &Candidate) -> Result<Match> {
        let (certainty, reason) = match &self.expected {
            Expected::Stored(file) => compare_stored(file, candidate),
            Expected::Part { game, name } => compare_part(game, name, candidate)?,
            Expected::System { need, .. } => compare_system(need, &self.name, candidate),
        };
        Ok(Match {
            wanted: self.wanted.clone(),
            expected: self.name.clone(),
            path: candidate.path.clone(),
            size: candidate.file.size,
            certainty,
            reason,
            games: self.games,
        })
    }

    fn fill(self, vault: &Vault, candidate: Candidate, progress: &dyn Progress) -> Result<()> {
        let Candidate { path, file, hashes } = candidate;
        let sha256 = raw(&hashes, "sha256").to_string();
        match self.expected {
            Expected::Stored(stored) => {
                let place = vault.resolve(&stored.path)?;
                if stored.status == Status::Missing && place.exists() {
                    let text = format!("a file is at {} again, check the files first", stored.path);
                    return Err(Error::Refused(text));
                }
                copy::put_back(vault, &stored, &path, &sha256, progress)?;
                let catalog = &vault.catalog;
                catalog.batch(|| {
                    catalog.set_hashes(stored.id, &hashes)?;
                    for (_, game) in catalog.releases_with_files(&[stored.id])? {
                        catalog.look_up_again(game)?;
                    }
                    Ok(())
                })
            }
            Expected::Part { game, name } => {
                let wanted = safe_name(&format!("{}/{name}", folder_of(&game)));
                let id = copy::add(vault, &path, &sha256, FileKind::Rom, &wanted, progress)?;
                vault.catalog.batch(|| {
                    vault.catalog.set_hashes(id, &hashes)?;
                    vault.catalog.set_part_file(game.id, &name, id)
                })
            }
            Expected::System { system, need } => {
                let facts = facts(&file.path, &hashes);
                let which = match bios::check(&need, &[facts]) {
                    State::Satisfied { file, .. } | State::Unverified { file, .. } => file,
                    _ => return Err(Error::Refused("this file doesn't fit".into())),
                };
                let uses = uses_with(&system, &need.files[which].path, &hashes);
                let found = FoundSystemFile { path, size: file.size, sha256, hashes, uses };
                add_system_file(vault, &found, progress).map(drop)
            }
        }
    }
}

/// The game's own folder in the vault, seen from a part that is there.
fn folder_of(game: &Release) -> String {
    let folder = game.parts.iter().find_map(|part| {
        part.file.as_ref()?.path.strip_suffix(&part.name)?.strip_suffix('/').map(String::from)
    });
    folder.unwrap_or_else(|| format!("roms/{}", game.system))
}

fn compare_stored(stored: &StoredFile, candidate: &Candidate) -> (Certainty, String) {
    let same_type = extension(&stored.path) == extension(&candidate.file.path);
    match &stored.sha256 {
        Some(sha256) if sha256 == candidate.sha256() => {
            (Certainty::Exact, "The content is the same.".into())
        }
        Some(_) => (Certainty::Different, "The content is not that of the missing file.".into()),
        None if stored.size != candidate.file.size => {
            let (size, wanted) = (candidate.file.size, stored.size);
            (Certainty::Different, format!("It has {size} bytes, and the missing file {wanted}."))
        }
        None if !same_type => (Certainty::Different, "It is another type of file.".into()),
        None => (
            Certainty::Likely,
            "Size and type are the same. The content of the missing file isn't known.".into(),
        ),
    }
}

fn compare_part(game: &Release, name: &str, candidate: &Candidate) -> Result<(Certainty, String)> {
    let different = |reason: String| Ok((Certainty::Different, reason));
    if check_relative(name).is_err() {
        return different(format!("The game asks for a file outside its folder: {name}"));
    }
    if candidate.file.size == 0 {
        return different("The file is empty.".into());
    }
    let (wanted, given) = (extension(name), extension(&candidate.file.path));
    if wanted != given {
        return different(format!("The game needs a file of type {wanted}, and this is {given}."));
    }
    let same = game.parts.iter().find(|part| {
        let sha256 = part.file.as_ref().and_then(|file| file.sha256.as_deref());
        sha256 == Some(candidate.sha256())
    });
    if let Some(part) = same {
        return different(format!("The game has this file already, as {}.", part.name));
    }
    let mut file = File::open(&candidate.path).at(&candidate.path)?;
    let content = sniff(&mut file, candidate.file.size, &candidate.file.path);
    if let Some(content) = content.filter(|c| c.sure && !c.systems.contains(&game.system.as_str()))
    {
        let console = systems::get(&game.system).map_or(game.system.as_str(), |s| s.name);
        return different(format!("This is a {}, and the game is for {console}.", content.format));
    }
    let same_name = file_name(name).eq_ignore_ascii_case(file_name(&candidate.file.path));
    let what = if same_name { "The name and type fit." } else { "The type fits." };
    Ok((Certainty::Likely, format!("{what} Nothing is known about the content of this file.")))
}

fn compare_system(need: &Need, name: &str, candidate: &Candidate) -> (Certainty, String) {
    match bios::check(need, &[facts(&candidate.file.path, &candidate.hashes)]) {
        State::Satisfied { file, .. } => {
            (Certainty::Exact, format!("The content is that of {}.", need.files[file].path))
        }
        State::Unverified { .. } => {
            let text = "The name is right. Nothing is known about the content of this file.";
            (Certainty::Likely, text.into())
        }
        State::DifferentBytes { .. } => {
            (Certainty::Different, "The name is right, but the content is another one.".into())
        }
        _ => (Certainty::Different, format!("The content is not a known version of {name}.")),
    }
}

#[cfg(test)]
mod tests;
