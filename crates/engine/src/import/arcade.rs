//! Arcade archives: their title, what kind of set they are, and which other sets they need.

use super::source::Lists;
use crate::catalog::matches::Match;
use crate::catalog::releases::ReleaseKind;
use crate::group::Game;
use crate::scan::Scan;
use formats::arcade::{self, Entry, Kind, Style};
use formats::paths::{extension, file_name, stem};

pub(super) struct Inspected {
    pub kind: ReleaseKind,
    pub title: Option<String>,
    /// Archives and disks without which the game doesn't start, such as `orbbios.zip`.
    pub needed: Vec<String>,
    /// Every set version that the archive fits. `None` when it is unverified.
    pub entry: Option<Match>,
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
            entry: None,
        });
    };
    let list = &lists.arcade[best.list];
    // An archive with gaps is judged as a clone that relies on its parent the most.
    let needed = list.needed_files(&set, best.style.unwrap_or(Style::Split)).unwrap_or_default();
    let sets = needed.archives.iter().map(|archive| &archive.set).chain(&needed.unknown_sets);
    let archives = sets.filter(|other| **other != set).map(|other| format!("{other}.zip"));
    let disks = needed.disks.iter().map(|disk| disk.path.clone());
    let versions: Vec<String> = matches
        .iter()
        .filter(|m| m.style.is_some() == best.style.is_some())
        .map(|m| format!("{} {}", lists.arcade[m.list].name, lists.arcade[m.list].version))
        .collect();
    Some(Inspected {
        kind,
        title: Some(best.title.clone()),
        needed: archives.chain(disks).collect(),
        entry: Some(Match {
            database: "arcade".into(),
            list: list.name.clone(),
            version: versions.join("; "),
            entry: set,
            algo: "crc32".into(),
            verified: best.style.is_some(),
        }),
    })
}
