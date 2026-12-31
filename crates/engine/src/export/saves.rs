//! Backs up the saved games at a remembered destination into the vault, at the start of every
//! update review, where changes come back too (D-96, D-113). It reads the destination and never
//! writes to it.
//!
//! Saves are looked for in the folders that the rule files of its apps name. A save is linked to
//! a game by the name of the game's file there: the one that the card's record says is there now,
//! and the one that the update gives it. Folders where no source settles what they hold are left
//! out and named.

use super::changes_back::Lists;
use super::records::Records;
use super::{Plan, apps, update};
use crate::progress::Progress;
use crate::saves::{self, Backup, GameName, Names};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::paths::{extension, file_name};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Files of the card's record that no save is named after.
const NO_GAMES: &[&str] =
    &["png", "jpg", "jpeg", "gif", "webp", "bmp", "mp4", "mkv", "xml", "txt", "lpl", "cfg", "pdf"];

/// What a backup at a destination did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SavesBack {
    pub backup: Backup,
    /// Folders there that were left out, because no source settles which saves they hold.
    pub left_out: Vec<String>,
}

/// Backs up the saves of a remembered destination on their own, from every app there. Refused
/// when the card isn't the one that was written to last.
pub fn bring(vault: &Vault, destination: i64, progress: &dyn Progress) -> Result<SavesBack> {
    let requests = update::requests(vault, destination)?;
    let requests =
        requests.into_iter().map(|request| super::Request { arcade_list: None, ..request });
    // The plans check the card's mark first.
    let together = apps::plan(vault, requests.collect(), progress)?;
    let lists = Lists::read(vault, &together.plans, progress)?;
    back_up(vault, &together.plans, &lists.old_names, progress)
}

/// Backs up the saves at the destination that the plans of its apps update. `old_names` are the
/// names that the card's record gives games there and the update changes, from [`old_names`].
pub fn back_up(
    vault: &Vault,
    plans: &[Plan],
    old_names: &[(i64, String)],
    progress: &dyn Progress,
) -> Result<SavesBack> {
    let update = plans.first().and_then(|plan| plan.request.update.as_ref());
    let Some(destination) = update.map(|update| update.destination) else {
        return Err(Error::Refused("only a remembered destination has its saves backed up".into()));
    };
    let mut left_out = BTreeSet::new();
    let mut candidates = Vec::new();
    let mut known = HashSet::new();
    for plan in plans {
        let target = &*plan.target;
        let mut folders = BTreeSet::new();
        for folder in &target.saves {
            if folder.contains("{folder}") {
                let consoles = plan.games.iter().map(|game| game.listed.folder.as_str());
                folders.extend(consoles.map(|console| folder.replace("{folder}", console)));
            } else {
                folders.insert(folder.clone());
            }
        }
        for folder in folders {
            let place = plan.places.join(&folder);
            for mut found in saves::files_in(&place, &folder, progress)? {
                if saves::is_below(&target.saves_unconfirmed, &found.below) {
                    left_out.insert(plan.places.shown(formats::paths::parent(&found.below)));
                    continue;
                }
                // Two apps can keep their saves in one folder.
                if known.insert(found.path.clone()) {
                    found.shown = plan.places.shown(&found.below);
                    candidates.push(found);
                }
            }
        }
    }
    let states = vault.catalog.save_states(destination)?;
    let name = vault.catalog.destination(destination)?.name;
    let origin = format!("destination:{destination}");
    let room = crate::drive::drive_of(vault.root()).ok().and_then(|drive| drive.space);
    let names = |all| names(vault, plans, old_names, all);
    let room = room.map(|space| space.free);
    let backup = saves::back_up(vault, &origin, &name, &candidates, names, states, room, progress)?;
    Ok(SavesBack { backup, left_out: left_out.into_iter().collect() })
}

/// The names that the card's record gives this vault's games in one app's place, where the
/// update gives them others. Saves keep the name of the game that they were made with.
pub(super) fn old_names(vault: &Vault, plan: &Plan, records: &Records) -> Vec<(i64, String)> {
    let current: HashSet<(i64, String)> = included(plan)
        .map(|game| (game.release, file_name(&game.listed.entry).to_lowercase()))
        .collect();
    let ours = format!("{}/", vault.id());
    let mut there = Vec::new();
    for (_, entry) in records.entries() {
        let mut games = entry.games.split(' ');
        let (Some(game), None) = (games.next(), games.next()) else { continue };
        let release = game.strip_prefix(&ours).and_then(|rest| rest.split('/').next());
        let Some(release) = release.and_then(|release| release.parse().ok()) else { continue };
        let name = file_name(&entry.path);
        if !current.contains(&(release, name.to_lowercase()))
            && !NO_GAMES.contains(&extension(name).as_str())
        {
            there.push((release, name.to_string()));
        }
    }
    there
}

fn included(plan: &Plan) -> impl Iterator<Item = &super::PlannedGame> {
    plan.games.iter().filter(|game| game.excluded.is_none() && !game.needed)
}

/// The names of this vault's games at the destination: those that the update gives them, and
/// the old ones. Without `all`, only the games with an old name: enough to tell which saves
/// the update renames.
fn names(vault: &Vault, plans: &[Plan], old: &[(i64, String)], all: bool) -> Result<Names> {
    let mut names = Names::default();
    let renamed: HashSet<i64> = old.iter().map(|(release, _)| *release).collect();
    let mut consoles: HashMap<i64, (String, Vec<String>)> = HashMap::new();
    for plan in plans {
        for game in included(plan).filter(|game| all || renamed.contains(&game.release)) {
            let folder = game.listed.folder.to_lowercase();
            let mut hints = vec![game.system.clone(), folder.clone()];
            // MinUI and its kin name the save folder after the text in the last brackets.
            if let Some((_, tag)) = folder.trim_end_matches(')').rsplit_once('(') {
                hints.push(tag.to_string());
            }
            consoles.insert(game.release, (game.system.clone(), hints.clone()));
            names.add(GameName {
                release: game.release,
                system: game.system.clone(),
                name: file_name(&game.listed.entry).to_string(),
                hints,
                current: true,
            });
        }
    }
    let unknown: Vec<i64> = renamed.into_iter().filter(|r| !consoles.contains_key(r)).collect();
    for (release, system) in vault.catalog.systems_of(&unknown)? {
        consoles.insert(release, (system.clone(), vec![system]));
    }
    for (release, name) in old {
        // A game that is no longer in the vault.
        let Some((system, hints)) = consoles.get(release) else { continue };
        let (system, hints) = (system.clone(), hints.clone());
        names.add(GameName {
            release: *release,
            system,
            name: name.clone(),
            hints,
            current: false,
        });
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
