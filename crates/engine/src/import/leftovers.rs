//! Pictures without a game, looked at again. What the vault can tell for certain needs no answer
//! from the person.

use super::pictures::without_ending;
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::questions::{Proposal, QuestionState, UNMATCHED};
use crate::catalog::releases::NewMedia;
use crate::catalog::undo::ImportChanges;
use crate::vault::Vault;
use formats::arcade::has_sets;
use formats::model::MediaType;
use formats::paths::{file_name, stem};
use std::collections::HashMap;

/// Folder in `media/` for artwork whose game and console nobody knows.
pub(super) const UNKNOWN_CONSOLE: &str = "unmatched";

/// A question that needs no person: the games its file belongs to, or none when a game shows
/// the file already.
type Settled = (i64, Vec<(i64, NewMedia)>);

/// What the name of a picture without a game says: the game's file name without its type, and
/// what the picture shows.
pub fn said_by_name(path: &str, kind: MediaType) -> (String, MediaType) {
    let name = without_number(stem(file_name(path)));
    let (name, kind) = without_ending(name, kind).unwrap_or((name, kind));
    (name.to_string(), kind)
}

/// Without the number that the vault adds to a second file of the same name, as in `Sea (2)`.
fn without_number(name: &str) -> &str {
    let number = name.strip_suffix(')').and_then(|name| name.rsplit_once(" ("));
    match number {
        Some((name, number)) if number.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => name,
    }
}

/// The games of the vault by what a picture's name can say for certain. An arcade set has the
/// same name everywhere, so a picture with that name belongs to each game that starts it. The
/// name of another game says too little alone, because one on another console can have it too:
/// there the console counts as well, and only one game may have the name.
pub(super) struct Owners(HashMap<(String, String), Vec<i64>>);

/// Stands for every console with arcade sets.
const ARCADE: &str = "arcade";

impl Owners {
    pub fn of_vault(catalog: &Catalog) -> Result<Owners> {
        let mut games: HashMap<_, Vec<i64>> = HashMap::new();
        for (release, system, name) in catalog.entry_names()? {
            let place = if has_sets(&system) { ARCADE.to_string() } else { system };
            games.entry((place, stem(&name).to_lowercase())).or_default().push(release);
        }
        Ok(Owners(games))
    }

    /// The games that a picture belongs to for certain, and what it shows. `console` is `None`
    /// when nothing tells it.
    pub fn of(
        &self,
        console: Option<&str>,
        path: &str,
        kind: MediaType,
    ) -> Option<(&[i64], MediaType)> {
        let place = console.filter(|console| !has_sets(console)).unwrap_or(ARCADE);
        let named = |name: &str| self.0.get(&(place.to_string(), name.to_lowercase()));
        let (name, kind) = said_by_name(path, kind);
        let whole = without_number(stem(file_name(path)));
        // `Star-map.png` can be the picture of a game `Star-map`.
        if name != whole && named(whole).is_some() {
            return None;
        }
        let games = named(&name)?;
        (place == ARCADE || games.len() == 1).then_some((games.as_slice(), kind))
    }
}

/// The console of a picture that waits in the vault: an import puts it into the folder of its
/// console if it knew that.
fn console_of(path: &str) -> Option<&str> {
    path.split('/').nth(1).filter(|folder| *folder != UNKNOWN_CONSOLE)
}

/// How many open questions [`settle`] would answer.
pub fn certain(vault: &Vault) -> Result<usize> {
    Ok(find(vault, QuestionState::Open)?.len())
}

/// Answers them, as one change that Undo takes back. Returns how many there were.
pub fn settle(vault: &Vault) -> Result<usize> {
    let found = find(vault, QuestionState::Open)?;
    if !found.is_empty() {
        vault.catalog.settle(&found)?;
    }
    Ok(found.len())
}

/// Links what waited to the games that an import added, also what the person ignored: it was
/// kept for them. Returns how many pictures found their game.
pub(super) fn link_arrived(
    vault: &Vault,
    is_added: impl Fn(i64) -> bool,
    changes: &mut ImportChanges,
) -> Result<usize> {
    let mut linked = 0;
    for state in [QuestionState::Open, QuestionState::Ignored] {
        let mut found = find(vault, state)?;
        found.retain_mut(|(_, links)| {
            let is_shown = links.is_empty();
            links.retain(|(release, _)| is_added(*release));
            !links.is_empty() || is_shown && state == QuestionState::Open
        });
        linked += found.iter().filter(|(_, links)| !links.is_empty()).count();
        vault.catalog.settle_for_import(&found, state, changes)?;
    }
    Ok(linked)
}

fn find(vault: &Vault, state: QuestionState) -> Result<Vec<Settled>> {
    let catalog = &vault.catalog;
    let mut waiting = Vec::new();
    for question in catalog.questions(state)? {
        if let Proposal::Media(media) = question.proposal
            && question.group == UNMATCHED
        {
            waiting.push((question.id, media));
        }
    }
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let files: Vec<i64> = waiting.iter().map(|(_, media)| media.file).collect();
    let paths: HashMap<i64, String> =
        catalog.files(&files)?.into_iter().map(|file| (file.id, file.path)).collect();
    let owners = Owners::of_vault(catalog)?;
    let mut settled = Vec::new();
    for (question, media) in waiting {
        if catalog.is_shown(media.file)? {
            settled.push((question, Vec::new()));
            continue;
        }
        let Some(path) = paths.get(&media.file) else { continue };
        let Some((games, kind)) = owners.of(console_of(path), path, media.kind) else { continue };
        let mut links = Vec::new();
        for &release in games {
            if !catalog.is_removed_media(release, media.file, kind)? {
                links.push((release, NewMedia { kind, ..media.clone() }));
            }
        }
        if !links.is_empty() {
            settled.push((question, links));
        }
    }
    Ok(settled)
}
