//! Updating a remembered destination: an export of the games that its rules choose now, compared
//! with what the card's own record says that the app left there.
//!
//! A game that is no longer chosen stays until the person says yes. Then only the files go that
//! the card's record lists for that game of this vault alone, as the app left them. What the
//! vault's Activity says it wrote counts for nothing: a clone or a card set up again holds other
//! files. Saves never are in the record, so they stay. The game's entry stays in a list that only
//! describes the files, because launchers hide an entry without its file and it keeps what was
//! played. Where the list is the launcher's menu, as RetroArch's playlists, nothing is removed.
//!
//! The drive alone doesn't prove the card, because a clone has the same id (D-83). So the card at
//! the root has to carry the token of the destination's last export before anything is planned
//! or written.

use super::manifest::{Header, Owner, header};
use super::records::Records;
use super::{Plan, PlannedGame, place};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::rules::Writer;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::ErrorKind;

const BATCH: usize = 1000;

/// What makes an export the update of a remembered destination.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub destination: i64,
    /// Games that are no longer chosen and whose files the person agreed to remove.
    #[serde(default)]
    pub remove: Vec<i64>,
}

/// A game of this vault that the card's record lists and that is no longer chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub release: i64,
    pub title: String,
    pub system: String,
    /// Its files as the app left them, which nothing chosen needs. Planned paths.
    pub files: Vec<String>,
    /// Its files that someone changed since. They stay.
    pub changed: Vec<String>,
    /// The person said yes, and the launcher shows nothing that has no file.
    pub remove: bool,
}

/// An update of a remembered destination: its app with the games that its rules choose now.
pub fn request(vault: &Vault, destination: i64) -> Result<super::Request> {
    let found = vault.catalog.destination(destination)?;
    let app = found.apps.into_iter().next();
    let app = app.ok_or_else(|| Error::Refused("this destination has no app".into()))?;
    let scope = vault.catalog.scope_of(&found.choice)?;
    let update = Some(Update { destination, remove: Vec::new() });
    Ok(super::Request { scope, update, answers: Default::default(), ..app })
}

/// Fails unless the card at the root carries the token of the destination's last export. Nothing
/// else tells a clone from the card it was copied from.
pub(super) fn check_card(vault: &Vault, request: &super::Request) -> Result<()> {
    let Some(update) = &request.update else { return Ok(()) };
    let destination = vault.catalog.destination(update.destination)?;
    let token = match header(&request.root) {
        Header::Written { vault: by, token } if by == vault.id() => token,
        _ => None,
    };
    if token.is_none() || token != destination.token || request.root != destination.root {
        return Err(Error::Refused(format!(
            "This folder doesn't hold the card that {} was written to last. It may be a copy. \
             Choose it again, so that the app can ask which card it is.",
            destination.name
        )));
    }
    Ok(())
}

impl Plan {
    /// Chosen games that are at the destination already and get a new or changed file.
    pub fn changed(&self) -> Vec<&PlannedGame> {
        let written = self.files.iter().filter(|file| self.is_written(file));
        let games: BTreeSet<usize> = written.filter_map(|file| file.game).collect();
        let games = games.into_iter().map(|game| &self.games[game]);
        games.filter(|game| !game.is_new && !game.needed && game.excluded.is_none()).collect()
    }

    /// Files that go because the person said yes. One that another game no longer chosen has as
    /// well goes only with that one.
    pub fn removed(&self) -> BTreeSet<&str> {
        let paths = |remove| {
            let games = self.gone.iter().filter(move |game| game.remove == remove);
            games.flat_map(|game| game.files.iter().map(String::as_str))
        };
        let staying: HashSet<&str> = paths(false).collect();
        paths(true).filter(|path| !staying.contains(path)).collect()
    }
}

/// The games of this vault that the card's own records list and that the plan doesn't have. Reads
/// every record line once, and looks only at the files of those games.
pub(super) fn gone(
    vault: &Vault,
    plan: &Plan,
    records: &Records,
    progress: &dyn Progress,
) -> Result<Vec<Gone>> {
    let Some(update) = &plan.request.update else { return Ok(Vec::new()) };
    let ours = format!("{}/", vault.id());
    let chosen: HashSet<String> =
        plan.games.iter().map(|game| format!("{ours}{}/{}", game.release, game.added_at)).collect();
    let planned: HashSet<&str> = plan.files.iter().map(|file| file.path.as_str()).collect();
    // The files that only games no longer chosen need, by game.
    let mut by_game: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
    for (at, manifest) in records.own().iter().enumerate() {
        for entry in manifest.entries() {
            let mut games = entry.games.split(' ').filter(|game| !game.is_empty()).peekable();
            let is_gone = |game: &str| game.starts_with(&ours) && !chosen.contains(game);
            if games.peek().is_none() || !games.clone().all(is_gone) {
                continue;
            }
            if planned.contains(plan.places.path(at, &entry.path).as_str()) {
                continue;
            }
            games.for_each(|game| by_game.entry(game).or_default().push((at, &entry.path)));
        }
    }
    // Only games that are still in the vault. After a restore from a backup another game can
    // have the same id, so the time it came in has to match as well.
    let wanted: Vec<(i64, &str)> = by_game
        .keys()
        .filter_map(|game| {
            let (release, added_at) = game[ours.len()..].split_once('/')?;
            Some((release.parse().ok()?, added_at))
        })
        .collect();
    let ids: Vec<i64> = wanted.iter().map(|(id, _)| *id).collect();
    let mut found = Vec::new();
    for batch in ids.chunks(BATCH) {
        progress.check()?;
        found.extend(vault.catalog.releases(batch)?);
    }
    let can_remove = !matches!(plan.target.writer, Writer::Playlist | Writer::SteamRomManager);
    let mut gone = Vec::new();
    for release in found {
        let game = format!("{ours}{}/{}", release.id, release.added_at);
        let Some(files) = by_game.get(game.as_str()) else { continue };
        let mut one = Gone {
            release: release.id,
            title: release.title().into(),
            system: release.system.clone(),
            files: Vec::new(),
            changed: Vec::new(),
            remove: false,
        };
        for &(at, below) in files {
            progress.check()?;
            let path = plan.places.path(at, below);
            let place = plan.places.join(&path);
            let found = match fs::metadata(&place) {
                Ok(found) if found.is_file() => found,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                // A folder, or something that can't be read, is the person's to look at.
                _ => {
                    one.changed.push(path);
                    continue;
                }
            };
            match records.own()[at].owner(below, &place, &found, progress)? {
                Owner::App(_) => one.files.push(path),
                Owner::Someone => one.changed.push(path),
            }
        }
        if one.files.is_empty() && one.changed.is_empty() {
            continue;
        }
        one.files.sort();
        one.changed.sort();
        one.remove = can_remove && !one.files.is_empty() && update.remove.contains(&one.release);
        gone.push(one);
    }
    gone.sort_by(|a, b| (&a.title, a.release).cmp(&(&b.title, b.release)));
    Ok(gone)
}

/// Why games that are no longer chosen can't go: the launcher's lists are its menu and would
/// still show them.
pub(super) fn notice(plan: &Plan) -> Option<place::Notice> {
    let stay = matches!(plan.target.writer, Writer::Playlist | Writer::SteamRomManager);
    let games = plan.gone.iter().filter(|game| !game.files.is_empty()).count();
    (stay && games > 0).then_some(place::Notice::StayListed { games })
}

#[cfg(test)]
mod tests;
