//! Playlists, cue sheets and their relatives, and discs that only their names join.

use super::{DiscSet, Game, Grouping, Missing, ReleaseKind, Role};
use crate::Result;
use crate::identify::types;
use crate::progress::Progress;
use formats::descriptors::{self, Reference};
use formats::names;
use formats::paths::{extension, file_name, join, parent, resolve, stem};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_DEPTH: usize = 8;
/// Far above any real playlist or sheet.
pub(crate) const MAX_SHEET: u64 = 4 << 20;

pub(crate) fn is_descriptor(path: &str) -> bool {
    descriptors::kind_of(file_name(path)).is_some()
}

fn is_playlist(path: &str) -> bool {
    descriptors::kind_of(file_name(path)) == Some(descriptors::Kind::M3u)
}

enum Target {
    Found(String),
    /// Its name, and why it can't come in.
    Missing(String, &'static str),
}

const NOT_THERE: &str = "isn't there";
/// Such as on another drive.
const OUTSIDE: &str = "is outside the folder of these games, so it isn't brought in";

impl Grouping<'_> {
    /// Playlists come first, because they claim cue sheets.
    pub(super) fn described_discs(&mut self, progress: &dyn Progress) -> Result<()> {
        for playlists in [true, false] {
            let starts: Vec<String> = self
                .free()
                .filter(|file| is_descriptor(&file.path) && is_playlist(&file.path) == playlists)
                .map(|file| file.path.clone())
                .collect();
            for (done, start) in starts.iter().enumerate() {
                progress.check()?;
                progress.report("group", done as u64, starts.len() as u64, start);
                // Two playlists may share discs, but one that another lists is no game.
                if self.taken.contains(start) {
                    continue;
                }
                let game = self.described(start);
                let only_playlists = game.parts.iter().all(|part| part.role == Role::Playlist);
                if playlists && only_playlists && game.missing.is_empty() {
                    self.taken.insert(start.clone());
                    let text = "This playlist leads to no game.";
                    self.notes.push(self.note("empty-playlist", start, text));
                    self.notes.extend(game.notes);
                } else {
                    self.push(game);
                }
            }
        }
        Ok(())
    }

    /// The game behind one playlist or sheet, with everything it leads to.
    pub(super) fn described(&self, start: &str) -> Game {
        let mut game = Game::new(ReleaseKind::Game, start);
        self.follow(start, None, &mut Vec::new(), &mut game);
        game
    }

    fn follow(&self, path: &str, disc: Option<u32>, chain: &mut Vec<String>, game: &mut Game) {
        if chain.iter().any(|open| open == path) || chain.len() == MAX_DEPTH {
            let from = chain.last().map_or(path, String::as_str);
            let text = format!("This playlist leads back to {}.", file_name(path));
            game.notes.push(self.note("playlist-loop", from, &text));
            return;
        }
        let playlist = is_playlist(path);
        game.add(path, if playlist { Role::Playlist } else { Role::Descriptor }, disc);
        let references = match self.references(path) {
            Ok(references) => references,
            Err(why) => {
                let text = format!("This file can't be read: {why}.");
                game.notes.push(self.note("broken-descriptor", path, &text));
                return;
            }
        };
        let numbers =
            if playlist { disc_numbers(&references) } else { vec![disc; references.len()] };
        chain.push(path.to_string());
        for (reference, disc) in references.iter().zip(numbers) {
            let role = match reference.role {
                descriptors::Role::Entry => Role::Disc,
                descriptors::Role::Track | descriptors::Role::Image => Role::Track,
                descriptors::Role::Subchannel | descriptors::Role::CdText => Role::Sidecar,
            };
            match self.locate(path, reference, game) {
                Target::Found(target) if is_descriptor(&target) => {
                    self.follow(&target, disc, chain, game)
                }
                Target::Found(target) => game.add(&target, role, disc),
                // Most images have no subchannel file.
                Target::Missing(..) if reference.role == descriptors::Role::Subchannel => {}
                Target::Missing(name, why) => {
                    let text = format!("{} names {name}, which {why}.", file_name(path));
                    game.notes.push(self.note("missing-part", path, &text));
                    game.missing.push(Missing { name, role, disc });
                }
            }
        }
        chain.pop();
    }

    fn references(&self, path: &str) -> std::result::Result<Vec<Reference>, String> {
        let kind = descriptors::kind_of(file_name(path)).ok_or("unknown type")?;
        let size = self.scan.find(path).map_or(0, |file| file.size);
        if size > MAX_SHEET {
            return Err("it is too large".into());
        }
        let bytes = std::fs::read(self.scan.full_path(path)).map_err(|e| e.to_string())?;
        descriptors::parse(kind, file_name(path), &bytes).map_err(|e| e.to_string())
    }

    /// Finds a reference as an emulator would, and tells where that is luck.
    fn locate(&self, from: &str, reference: &Reference, game: &mut Game) -> Target {
        let written = reference.path();
        let mut inside = written.as_str();
        if reference.is_absolute() {
            let root = self.scan.root.to_string_lossy().replace('\\', "/");
            let Some(rest) = written.strip_prefix(&root).filter(|rest| rest.starts_with('/'))
            else {
                return Target::Missing(written, OUTSIDE);
            };
            inside = rest;
        }
        let folder = if reference.is_absolute() { "" } else { parent(from) };
        // `disks.zip#one.adf` names a file in an archive.
        let archive = inside.split_once('#').map(|(archive, _)| archive);
        for path in
            [Some(inside), archive].into_iter().flatten().filter_map(|path| resolve(folder, path))
        {
            if self.scan.find(&path).is_some() {
                return Target::Found(path);
            }
            if let Some(found) = self.lower.get(&path.to_lowercase()) {
                let text = format!("{} names {written}, but the file is {found}.", file_name(from));
                game.notes.push(self.note("other-case", from, &text));
                return Target::Found(found.to_string());
            }
        }
        match resolve(folder, inside) {
            Some(path) => Target::Missing(path, NOT_THERE),
            None => Target::Missing(written, OUTSIDE),
        }
    }

    /// `Orbit (Track 1).bin` without its cue sheet is still one game, and incomplete.
    pub(super) fn tracks_without_sheet(&mut self) {
        let mut games: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for file in self
            .free()
            .filter(|file| matches!(extension(&file.path).as_str(), "bin" | "img" | "iso"))
        {
            if let Some(name) = without_track(file_name(&file.path)) {
                games.entry(join(parent(&file.path), &name)).or_default().push(file.path.clone());
            }
        }
        for (name, mut tracks) in games {
            tracks.sort_by_key(|track| names::parse(file_name(track), false).track);
            let mut game = Game::new(ReleaseKind::Game, &tracks[0]);
            tracks.iter().for_each(|track| game.add(track, Role::Track, None));
            let sheet = format!("{}.cue", stem(&name));
            let text = format!("The tracks have no cue sheet. {} is missing.", file_name(&sheet));
            game.notes.push(self.note("missing-part", &tracks[0], &text));
            game.missing.push(Missing { name: sheet, role: Role::Descriptor, disc: None });
            self.push(game);
        }
    }

    /// Joins the discs that a launcher lists as one game, whatever their names are. Discs that a
    /// playlist joined already stay as they are. Returns the entries of the joined games.
    pub(super) fn discs_by_list(&mut self, sets: &[DiscSet]) -> HashSet<String> {
        let mut joined = HashSet::new();
        if sets.is_empty() {
            return joined;
        }
        for path in sets.iter().flatten().map(|(_, path)| path) {
            // A launcher starts it, so it is a game whatever its type.
            if self.scan.find(path).is_some() && !self.taken.contains(path) {
                self.push(Game::single(ReleaseKind::Game, path));
            }
        }
        let mut by_entry: HashMap<String, usize> =
            self.games.iter().enumerate().map(|(at, game)| (game.entry.clone(), at)).collect();
        // The list can have a track of a disc, whose game starts with the sheet.
        let sheets = self
            .games
            .iter()
            .enumerate()
            .filter(|(_, game)| is_descriptor(&game.entry) && !is_playlist(&game.entry));
        let by_part: HashMap<String, usize> = sheets
            .flat_map(|(at, game)| game.parts.iter().map(move |part| (part.path.clone(), at)))
            .collect();
        let mut games: Vec<Option<Game>> =
            std::mem::take(&mut self.games).into_iter().map(Some).collect();
        for set in sets {
            let mut found = Vec::new();
            let mut missing = Vec::new();
            let mut is_apart = false;
            for (disc, path) in set {
                let game = Some(path).filter(|path| !is_playlist(path));
                let at = game.and_then(|path| by_entry.remove(path).or(by_part.get(path).copied()));
                match at.and_then(|at| games[at].take()) {
                    Some(game) => found.push((*disc, game)),
                    None if self.scan.find(path).is_none() => missing.push(Missing {
                        name: path.clone(),
                        role: Role::Disc,
                        disc: Some(*disc),
                    }),
                    None => is_apart |= !is_playlist(path),
                }
            }
            if is_apart {
                // The playlist or sheet of the other discs is a game already.
                let text = "The launcher lists this as a disc of a game whose playlist doesn't \
                            name it. It is a game of its own.";
                for (_, game) in &mut found {
                    let note = self.note("playlist-differs", &game.entry, text);
                    game.notes.push(note);
                }
            }
            if found.is_empty() || found.len() + missing.len() == 1 {
                self.games.extend(found.into_iter().map(|(_, game)| game));
                continue;
            }
            let mut game = join_discs(found);
            game.missing.extend(missing);
            joined.insert(game.entry.clone());
            self.games.push(game);
        }
        self.games.extend(games.into_iter().flatten());
        joined
    }

    /// Joins games that differ only in their disc number. The discs of `joined` games are known.
    pub(super) fn discs_by_name(&mut self, joined: &HashSet<String>) {
        let mut sets: BTreeMap<NamedSet, Vec<(u32, Option<char>, usize)>> = BTreeMap::new();
        let mut listed: HashMap<NamedSet, usize> = HashMap::new();
        for (index, game) in self.games.iter().enumerate() {
            if is_playlist(&game.entry) || joined.contains(&game.entry) {
                let discs = game.parts.iter().filter_map(|part| disc_of(&part.path));
                listed.extend(discs.map(|(set, ..)| (set, index)));
            } else if game.kind == ReleaseKind::Game && !game.is_folder() {
                let Some((set, disc, side)) = disc_of(&game.entry) else { continue };
                // `(Part 1)` on a cartridge is an episode, not a disk.
                if !types::is_cartridge(&set.2) {
                    sets.entry(set).or_default().push((disc, side, index));
                }
            }
        }
        let mut games: Vec<Option<Game>> =
            std::mem::take(&mut self.games).into_iter().map(Some).collect();
        for (set, mut discs) in sets {
            if let Some(playlist) = listed.get(&set).and_then(|&index| games[index].as_mut()) {
                let text =
                    "A disc of this game exists that its playlist or the launcher doesn't list.";
                playlist.notes.push(self.note("playlist-differs", &playlist.entry, text));
                continue;
            }
            discs.sort();
            let distinct = discs.windows(2).all(|two| (two[0].0, two[0].1) != (two[1].0, two[1].1));
            let entries = discs.iter().filter_map(|disc| Some(&games[disc.2].as_ref()?.entry));
            let consoles: BTreeSet<&String> =
                entries.filter_map(|entry| self.consoles.get(entry)).collect();
            if discs.len() < 2 || !distinct || consoles.len() > 1 {
                continue;
            }
            let numbers: Vec<u32> = discs.iter().map(|disc| disc.0).collect();
            let members =
                discs.iter().filter_map(|&(disc, _, index)| Some((disc, games[index].take()?)));
            let mut game = join_discs(members.collect());
            let last = numbers.last().map_or(0, |last| *last).min(99);
            let gaps: Vec<String> =
                (1..=last).filter(|n| !numbers.contains(n)).map(|n| n.to_string()).collect();
            if !gaps.is_empty() {
                let text = format!("Disc {} wasn't found.", gaps.join(", "));
                game.notes.push(self.note("missing-disc", &game.entry, &text));
            }
            self.games.push(game);
        }
        self.games.extend(games.into_iter().flatten());
    }
}

/// One game from several, in the given order. The first disc starts it.
fn join_discs(discs: Vec<(u32, Game)>) -> Game {
    let mut joined = Game::new(ReleaseKind::Game, &discs[0].1.entry);
    for (disc, game) in discs {
        for part in game.parts {
            let role = if part.role == Role::Entry { Role::Disc } else { part.role };
            joined.add(&part.path, role, Some(disc));
        }
        joined
            .missing
            .extend(game.missing.into_iter().map(|part| Missing { disc: Some(disc), ..part }));
        joined.notes.extend(game.notes);
        joined.system = joined.system.or(game.system);
    }
    joined
}

/// Playlist order rules. The names give the numbers only when every line has one, because
/// a playlist can also list the sides of a disk.
fn disc_numbers(references: &[Reference]) -> Vec<Option<u32>> {
    if references.len() < 2 {
        return vec![None; references.len()];
    }
    let named = |reference: &Reference| disc_of(&reference.path()).map(|(_, disc, _)| disc);
    let names: Option<Vec<u32>> = references.iter().map(named).collect();
    let numbers = names.unwrap_or_else(|| (1..=references.len() as u32).collect());
    numbers.into_iter().map(Some).collect()
}

/// Folder, name without disc number, and file type.
type NamedSet = (String, String, String);

/// `Voyage (Disc 2).chd`, also when the number is on the folder: `Voyage (Disc 2)/Voyage.cue`.
fn disc_of(path: &str) -> Option<(NamedSet, u32, Option<char>)> {
    let folder = parent(path);
    let name = names::disc_name(file_name(path));
    let folder_name = file_name(folder);
    // A bare `Disc 2` or `CD2` counts for folders only.
    let bare =
        ["disc", "disk", "cd"].iter().any(|word| folder_name.to_lowercase().starts_with(word));
    let bare = if bare { names::disc_name(&format!("({folder_name})")) } else { None };
    let numbered = names::disc_name(folder_name).or(bare);
    let (place, rest, disc, side) = match (name, numbered) {
        (Some(name), Some(folder_disc)) if name.disc == folder_disc.disc => {
            (join(parent(folder), &folder_disc.rest), name.rest, name.disc, name.side)
        }
        (Some(name), _) => (folder.to_string(), name.rest, name.disc, name.side),
        (None, Some(disc)) => {
            let rest = file_name(stem(path)).to_string();
            (join(parent(folder), &disc.rest), rest, disc.disc, disc.side)
        }
        (None, None) => return None,
    };
    Some(((place, rest.to_lowercase(), extension(path)), disc, side))
}

/// `Orbit (Disc 1) (Track 02).bin` as `Orbit (Disc 1).bin`.
fn without_track(name: &str) -> Option<String> {
    let start = name.to_ascii_lowercase().find("(track ")?;
    let end = start + name[start..].find(')')?;
    Some(format!("{}{}", name[..start].trim_end(), &name[end + 1..]))
}
