//! Pictures that an import could not place, looked at again. What the vault can tell for certain
//! needs no answer from the person.

use super::pictures::without_ending;
use crate::Result;
use crate::catalog::questions::{Proposal, QuestionState, UNMATCHED};
use crate::catalog::releases::NewMedia;
use crate::vault::Vault;
use formats::arcade::has_sets;
use formats::model::MediaType;
use formats::paths::{file_name, stem};
use std::collections::HashMap;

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

/// How many open questions [`settle`] would answer.
pub fn certain(vault: &Vault) -> Result<usize> {
    Ok(find(vault)?.len())
}

/// Answers them, as one change that Undo takes back. Returns how many there were.
pub fn settle(vault: &Vault) -> Result<usize> {
    let found = find(vault)?;
    if !found.is_empty() {
        vault.catalog.settle(&found)?;
    }
    Ok(found.len())
}

/// An arcade set has the same name everywhere, so a picture with that name belongs to each game
/// that starts it. Other names say too little here, because the vault doesn't know the console
/// of such a picture. Importing its source again does.
fn find(vault: &Vault) -> Result<Vec<Settled>> {
    let catalog = &vault.catalog;
    let mut waiting = Vec::new();
    for question in catalog.questions(QuestionState::Open)? {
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
    let mut sets: HashMap<String, Vec<i64>> = HashMap::new();
    for (release, system, name) in catalog.entry_names()? {
        if has_sets(&system) {
            sets.entry(stem(&name).to_lowercase()).or_default().push(release);
        }
    }
    let mut settled = Vec::new();
    for (question, media) in waiting {
        if catalog.is_shown(media.file)? {
            settled.push((question, Vec::new()));
            continue;
        }
        let Some(path) = paths.get(&media.file) else { continue };
        let (name, kind) = said_by_name(path, media.kind);
        let mut links = Vec::new();
        for &release in sets.get(&name.to_lowercase()).into_iter().flatten() {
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
