//! Backs up the saved games at a remembered destination into the vault, at the start of every
//! update review, where changes come back too (D-96, D-113). It reads the destination and never
//! writes to it.
//!
//! Saves are looked for in the folders that the rule files of its apps name. A save is linked to
//! a game by the name of the game's file there: the one that the card's record says is there now,
//! and the one that the update gives it. Folders where no source settles what they hold are left
//! out and named.

use super::records::Records;
use super::{Plan, apps, place, update};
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
    back_up(vault, &together.plans, progress)
}

/// Backs up the saves at the destination that the plans of its apps update.
pub fn back_up(vault: &Vault, plans: &[Plan], progress: &dyn Progress) -> Result<SavesBack> {
    let update = plans.first().and_then(|plan| plan.request.update.as_ref());
    let Some(destination) = update.map(|update| update.destination) else {
        return Err(Error::Refused("only a remembered destination has its saves backed up".into()));
    };
    let names = names(vault, plans)?;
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
    let backup = saves::back_up(vault, &origin, &name, &candidates, &names, states, progress)?;
    Ok(SavesBack { backup, left_out: left_out.into_iter().collect() })
}

/// The names of this vault's games at the destination: those that the update gives them, and
/// those that the card's record says are there now.
fn names(vault: &Vault, plans: &[Plan]) -> Result<Names> {
    let mut names = Names::default();
    let mut consoles: HashMap<i64, (String, Vec<String>)> = HashMap::new();
    let mut current = HashSet::new();
    for plan in plans {
        for game in plan.games.iter().filter(|game| game.excluded.is_none() && !game.needed) {
            let folder = game.listed.folder.to_lowercase();
            let mut hints = vec![game.system.clone(), folder.clone()];
            // MinUI and its kin name the save folder after the text in the last brackets.
            if let Some((_, tag)) = folder.trim_end_matches(')').rsplit_once('(') {
                hints.push(tag.to_string());
            }
            consoles.insert(game.release, (game.system.clone(), hints.clone()));
            let name = file_name(&game.listed.entry).to_string();
            current.insert((game.release, name.to_lowercase()));
            names.add(GameName {
                release: game.release,
                system: game.system.clone(),
                name,
                hints,
                current: true,
            });
        }
    }
    let ours = format!("{}/", vault.id());
    let mut there: Vec<(i64, String)> = Vec::new();
    for plan in plans {
        let rules: Vec<_> =
            plan.drives.iter().map(|on| place::name_rules(&on.file_system, &plan.target)).collect();
        let records = Records::load(&plan.places, &plan.target, &rules, None)?;
        for (_, entry) in records.entries() {
            let mut games = entry.games.split(' ');
            let (Some(game), None) = (games.next(), games.next()) else { continue };
            let release = game.strip_prefix(&ours).and_then(|rest| rest.split('/').next());
            let Some(release) = release.and_then(|release| release.parse().ok()) else { continue };
            let name = file_name(&entry.path);
            let is_current = current.contains(&(release, name.to_lowercase()));
            if !is_current && !NO_GAMES.contains(&extension(name).as_str()) {
                there.push((release, name.to_string()));
            }
        }
    }
    let unknown: Vec<i64> =
        there.iter().map(|(release, _)| *release).filter(|r| !consoles.contains_key(r)).collect();
    for (release, system) in vault.catalog.systems_of(&unknown)? {
        consoles.insert(release, (system.clone(), vec![system]));
    }
    for (release, name) in there {
        // A game that is no longer in the vault.
        let Some((system, hints)) = consoles.get(&release) else { continue };
        let (system, hints) = (system.clone(), hints.clone());
        names.add(GameName { release, system, name, hints, current: false });
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
