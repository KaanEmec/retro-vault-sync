//! Updating a remembered destination: an export of the games that its rules choose now, compared
//! with what the card's own record says that the app left there.
//!
//! A game that is no longer chosen stays until the person says yes, and so do the files of a
//! chosen game at a place that it no longer has, such as after a rename. Then only the files go
//! that the card's record lists for those games of this vault alone, as the app left them. What
//! the vault's Activity says it wrote counts for nothing: a clone or a card set up again holds
//! other files. Saves never are in the record, so they stay. The game's entry stays in a list that
//! only describes the files, because launchers hide an entry without its file and it keeps what
//! was played. Where the list is the launcher's menu, as RetroArch's playlists, nothing is
//! removed (D-90).
//!
//! The drive alone doesn't prove the card, because a clone has the same id (D-83). So the card at
//! the root has to carry the token of the destination's last export before anything is planned
//! or written.

use super::manifest::{Entry, Header, Owner, header};
use super::records::Records;
use super::{Plan, Source, What, place};
use crate::catalog::releases::ReleaseKind;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::rules::Writer;
use formats::write;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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

/// A game of this vault with files at the destination that nothing planned needs: it is no longer
/// chosen, or they are at a place that it no longer has.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub release: i64,
    pub title: String,
    pub system: String,
    /// Still chosen, and these files are at an old place.
    pub chosen: bool,
    /// How the card's record names the game.
    pub key: String,
    /// Its files as the app left them, which nothing else needs. Planned paths.
    pub files: Vec<String>,
    /// Its files that someone changed since. They stay.
    pub changed: Vec<String>,
    /// The person said yes, and the launcher shows nothing that has no file.
    pub remove: bool,
}

/// An update of a remembered destination: its app with the games that its rules choose now.
pub fn request(vault: &Vault, destination: i64) -> Result<super::Request> {
    let found = vault.catalog.destination(destination)?;
    // Several apps at one place come with J23.4. Until then none may be left behind unnoticed.
    let [app] = <[super::Request; 1]>::try_from(found.apps).map_err(|_| {
        Error::Refused("an update can't take a destination with several apps yet".into())
    })?;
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
    let name = &destination.name;
    if token.is_some() && token == destination.token && request.root == destination.root {
        return Ok(());
    }
    // D-90: a card from before v1.5, or one that was exported to and not confirmed since.
    let is_ours =
        matches!(header(&request.root), Header::Written { vault: by, .. } if by == vault.id());
    if is_ours
        && request.root == destination.root
        && (token.is_none() || destination.token.is_none())
    {
        return Err(Error::Refused(format!(
            "This card carries no mark that proves it is {name}. Export to it once, then confirm \
             that it is {name}."
        )));
    }
    Err(Error::Refused(format!(
        "This folder doesn't hold the card that {name} was written to last. It may be a copy. \
         Choose it again, so that the app can ask which card it is."
    )))
}

impl Plan {
    /// Files that go because the person said yes. One that another game has as well goes only
    /// with that one.
    pub fn removed(&self) -> BTreeSet<&str> {
        let paths = |remove| {
            let games = self.gone.iter().filter(move |game| game.remove == remove);
            games.flat_map(|game| game.files.iter().map(String::as_str))
        };
        let staying: HashSet<&str> = paths(false).collect();
        paths(true).filter(|path| !staying.contains(path)).collect()
    }

    /// Whether a line of the record is only for games whose files the person agreed to remove.
    pub(super) fn may_remove(&self, entry: &Entry) -> bool {
        let removed = || self.gone.iter().filter(|game| game.remove).map(|game| &game.key);
        let mut games = entry.games.split(' ').filter(|game| !game.is_empty()).peekable();
        games.peek().is_some() && games.all(|game| removed().any(|key| key == game))
    }
}

/// Compares the plan with what the card's own records say the app left there: which games are
/// new and which change, and the files that nothing planned needs. Reads every record line once,
/// and looks only at the files of those games.
pub(super) fn compare(
    vault: &Vault,
    plan: &mut Plan,
    records: &Records,
    progress: &dyn Progress,
) -> Result<()> {
    let Some(remove) = plan.request.update.as_ref().map(|update| update.remove.clone()) else {
        return Ok(());
    };
    let ours = format!("{}/", vault.id());
    let key_of = |game: &super::PlannedGame| format!("{ours}{}/{}", game.release, game.added_at);
    let chosen: HashSet<String> = plan.games.iter().map(key_of).collect();
    // A game that stays behind, such as one with a file missing in the vault, may have its last
    // copy at the destination.
    let included: HashSet<String> =
        plan.games.iter().filter(|game| game.excluded.is_none()).map(key_of).collect();
    // As the drive tells names apart: where case doesn't count, `KITE.gba` is `Kite.gba`.
    let planned: HashSet<(usize, String)> = plan
        .files
        .iter()
        .flat_map(|file| {
            let paths = [Some(&file.path), file.planned_as.as_ref(), file.replaces.as_ref()];
            paths.into_iter().flatten().chain(&file.old_copies)
        })
        .map(|path| {
            let (at, below) = plan.places.split(path);
            (at, records.own()[at].key(below))
        })
        .collect();
    let mut on_card: HashSet<&str> = HashSet::new();
    // The files that only games no longer chosen need, or only one chosen game, by game.
    let mut by_game: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
    for (at, manifest) in records.own().iter().enumerate() {
        for entry in manifest.newest_all() {
            let mut games = entry.games.split(' ').filter(|game| !game.is_empty()).peekable();
            let Some(first) = games.peek().copied() else { continue };
            if !games.clone().all(|game| game.starts_with(&ours)) {
                continue;
            }
            on_card.extend(games.clone().filter(|game| chosen.contains(*game)));
            let is_gone = games.clone().all(|game| !chosen.contains(game));
            let is_left = games.clone().all(|game| game == first) && included.contains(first);
            // A line of a folder that lies apart now would lead to another place's file.
            let path = plan.places.path_of(at, &entry.path);
            if !(is_gone || is_left)
                || plan.places.split(&path).0 != at
                || planned.contains(&(at, manifest.key(&entry.path)))
            {
                continue;
            }
            games.for_each(|game| by_game.entry(game).or_default().push((at, &entry.path)));
        }
    }
    let news = news(plan, &on_card, &key_of)?;
    (plan.added, plan.changed) = news;

    // Only games that are still in the vault. After a restore from a backup another game can
    // have the same id, so the time it came in has to match as well.
    let ids = by_game.keys().filter_map(|game| game[ours.len()..].split('/').next()?.parse().ok());
    let ids: Vec<i64> = ids.collect::<BTreeSet<i64>>().into_iter().collect();
    let mut found = Vec::new();
    for batch in ids.chunks(BATCH) {
        progress.check()?;
        found.extend(vault.catalog.releases(batch)?);
    }
    let can_remove = !matches!(plan.target.writer, Writer::Playlist | Writer::SteamRomManager);
    let mut gone = Vec::new();
    for release in found.into_iter().filter(|release| release.kind != ReleaseKind::Orphan) {
        let key = format!("{ours}{}/{}", release.id, release.added_at);
        let Some(files) = by_game.get(key.as_str()) else { continue };
        let mut one = Gone {
            release: release.id,
            title: release.title().into(),
            system: release.system.clone(),
            chosen: chosen.contains(&key),
            key,
            files: Vec::new(),
            changed: Vec::new(),
            remove: false,
        };
        for &(at, below) in files {
            progress.check()?;
            let path = plan.places.path_of(at, below);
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
        one.remove = can_remove && !one.files.is_empty() && remove.contains(&one.release);
        gone.push(one);
    }
    gone.sort_by(|a, b| (&a.title, a.release).cmp(&(&b.title, b.release)));
    plan.gone = gone;
    Ok(())
}

/// The games that are new at the destination and those that change, by position. A game that
/// gets a new place there, after a rename, changes. So does one whose entry in a list changes.
fn news(
    plan: &Plan,
    on_card: &HashSet<&str>,
    key_of: &dyn Fn(&super::PlannedGame) -> String,
) -> Result<(Vec<usize>, Vec<usize>)> {
    let mut changed: BTreeSet<usize> = BTreeSet::new();
    let written = plan.files.iter().filter(|file| plan.is_written(file));
    changed.extend(written.clone().filter_map(|file| file.game));
    for list in written.filter(|file| file.what == What::List) {
        changed.extend(in_changed_list(plan, &list.path, &list.source)?);
    }
    let (mut added, mut news) = (Vec::new(), Vec::new());
    for (at, game) in plan.games.iter().enumerate() {
        if game.excluded.is_some() || game.needed {
            continue;
        }
        if game.is_new && !on_card.contains(key_of(game).as_str()) {
            added.push(at);
        } else if game.is_new || changed.contains(&at) {
            news.push(at);
        }
    }
    Ok((added, news))
}

/// The games whose entry is different in the new list. Every game in it, when the list can't be
/// compared entry by entry.
fn in_changed_list(plan: &Plan, path: &str, new: &Source) -> Result<Vec<usize>> {
    let target = &plan.target;
    let in_list = |game: &super::PlannedGame| {
        target.lists.iter().any(|list| write::place(target, list, &game.listed) == path)
    };
    let games = plan.games.iter().enumerate().filter(|(_, game)| in_list(game));
    let entries = |bytes: &[u8]| {
        let list = gamelist::read(bytes, Dialect::of(&target.product)).ok()?;
        let entries = list.entries.into_iter().filter(|entry| !entry.superseded && !entry.folder);
        Some(entries.map(|entry| (entry.file.clone(), entry)).collect::<HashMap<_, _>>())
    };
    let old = fs::read(plan.places.within(path)?).ok();
    let compared = match (target.writer, old, new) {
        (Writer::Gamelist, Some(old), Source::Bytes(new)) => entries(&old).zip(entries(new)),
        _ => None,
    };
    let Some((old, new)) = compared else { return Ok(games.map(|(at, _)| at).collect()) };
    let is_changed =
        |game: &super::PlannedGame| old.get(&game.listed.entry) != new.get(&game.listed.entry);
    Ok(games.filter(|(_, game)| is_changed(game)).map(|(at, _)| at).collect())
}

/// Why files that nothing chosen needs can't go: the launcher's lists are its menu and would
/// still show their games.
pub(super) fn notice(plan: &Plan) -> Option<place::Notice> {
    let stay = matches!(plan.target.writer, Writer::Playlist | Writer::SteamRomManager);
    let games = plan.gone.iter().filter(|game| !game.files.is_empty()).count();
    (stay && games > 0).then_some(place::Notice::StayListed { games })
}

#[cfg(test)]
mod tests;
