//! Arcade archives: their title, what kind of set they are, and which other sets they need.

use super::source::Lists;
use crate::catalog::matches::Match;
use crate::catalog::releases::ReleaseKind;
use crate::group::Game;
use crate::scan::Scan;
use formats::arcade::{self, Differences, Entry, Kind, SetList, Style};
use formats::paths::{extension, file_name, stem};
use std::borrow::Borrow;

pub(super) struct Inspected {
    pub kind: ReleaseKind,
    pub title: Option<String>,
    /// Archives and disks without which the game doesn't start, such as `orbbios.zip`.
    pub needed: Vec<String>,
    /// The set that it is by its content or its name, `None` when no list has it.
    pub entry: Option<Match>,
}

/// The set that an archive is: by its content in every list whose version it fits, or else only
/// by its name, which proves nothing. The first list goes first.
pub(super) fn compare<L: Borrow<SetList>>(
    lists: &[L],
    set: &str,
    members: &[Entry],
) -> Option<Match> {
    let matches = arcade::identify(lists, set, members);
    // Without any file of its own in the list there is nothing that fits.
    let fits = matches.iter().filter(|found| found.style.is_some() && found.present > 0);
    let fits: Vec<&SetList> = fits.map(|found| lists[found.list].borrow()).collect();
    let list = fits.first().copied().or_else(|| closest(lists, set, members))?;
    let version = |list: &SetList| format!("{} {}", list.name, list.version).trim().to_string();
    let versions: Vec<String> = match fits.is_empty() {
        true => vec![version(list)],
        false => fits.iter().map(|list| version(list)).collect(),
    };
    Some(Match {
        database: "arcade".into(),
        list: list.name.clone(),
        version: versions.join("; "),
        entry: set.into(),
        algo: if fits.is_empty() { "name" } else { "crc32" }.into(),
        verified: !fits.is_empty(),
    })
}

/// What an archive lacks that is known by its name only, as the closest list has it. `None` when
/// the list or the archive doesn't say which files there are.
pub(super) fn differences<L: Borrow<SetList>>(
    lists: &[L],
    set: &str,
    members: &[Entry],
) -> Option<Differences> {
    let found = closest(lists, set, members)?.differences(set, members);
    (!members.is_empty() && found != Differences::default()).then_some(found)
}

/// The list that has the most files of an archive in common with its set, else the first one
/// that has the set.
fn closest<'a, L: Borrow<SetList>>(
    lists: &'a [L],
    set: &str,
    members: &[Entry],
) -> Option<&'a SetList> {
    let partly = arcade::identify(lists, set, members).into_iter().find(|found| found.present > 0);
    let mut lists = lists.iter().map(Borrow::borrow);
    match partly {
        Some(found) => lists.nth(found.list),
        None => lists.find(|list| list.title(set).is_some()),
    }
}

/// Compares an archive with the lists. `None` for other files, such as `.neo` cartridges.
pub(super) fn inspect(scan: &Scan, game: &Game, lists: Lists) -> Option<Inspected> {
    let file = scan.find(&game.entry)?;
    if !matches!(extension(&file.path).as_str(), "zip" | "7z") {
        return None;
    }
    let set = file_name(stem(&file.path)).to_lowercase();
    let members: Vec<Entry> = file
        .members
        .iter()
        .flatten()
        .filter_map(|member| {
            let name = file_name(&member.name).to_string();
            Some(Entry { name, size: member.size, crc32: member.crc32? })
        })
        .collect();
    let matches = arcade::identify(lists.arcade, &set, &members);
    let entry = compare(lists.arcade, &set, &members);
    let kind = matches.first().map(|m| m.kind).or_else(|| arcade::known_dependency(&set));
    let kind = match kind {
        Some(Kind::Bios | Kind::Device) => ReleaseKind::Needed,
        Some(Kind::Game) | None => ReleaseKind::Game,
    };
    let Some(best) = matches.first() else {
        // The game database knows titles by set name, which proves nothing about the content.
        let known = lists.reference.name("arcade", &set).ok().flatten();
        return Some(Inspected {
            kind,
            title: known.map(|known| known.title),
            needed: Vec::new(),
            entry,
        });
    };
    let list = &lists.arcade[best.list];
    // An archive with gaps is judged as a clone that relies on its parent the most.
    let needed = list.needed_files(&set, best.style.unwrap_or(Style::Split)).unwrap_or_default();
    let sets = needed.archives.iter().map(|archive| &archive.set).chain(&needed.unknown_sets);
    let archives = sets.filter(|other| **other != set).map(|other| format!("{other}.zip"));
    let disks = needed.disks.iter().map(|disk| disk.path.clone());

    Some(Inspected {
        kind,
        title: Some(best.title.clone()),
        needed: archives.chain(disks).collect(),
        entry,
    })
}
