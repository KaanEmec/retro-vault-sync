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
use super::{Plan, What, apps, update};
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
    /// No rule knows where the apps there keep saves, so none were looked for.
    pub no_place: bool,
    /// Links there, which aren't followed. Saves behind them were not copied.
    pub links: Vec<String>,
    /// Files with console keys there, which are never copied.
    pub keys: Vec<String>,
}

/// A name that the card's record gives a game of this vault there, and the update doesn't start
/// it by. Its saves may have it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameThere {
    pub release: i64,
    pub name: String,
    /// The file stays under this name, such as the first disc of a playlist.
    pub stays: bool,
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
/// other names that the card's record gives games there, from [`old_names`].
pub fn back_up(
    vault: &Vault,
    plans: &[Plan],
    old_names: &[NameThere],
    progress: &dyn Progress,
) -> Result<SavesBack> {
    let update = plans.first().and_then(|plan| plan.request.update.as_ref());
    let Some(destination) = update.map(|update| update.destination) else {
        return Err(Error::Refused("only a remembered destination has its saves backed up".into()));
    };
    let mut left_out = BTreeSet::new();
    let mut candidates = Vec::new();
    let mut known = HashSet::new();
    let (mut unreadable, mut links) = (BTreeSet::new(), BTreeSet::new());
    let mut keys = BTreeSet::new();
    for plan in plans {
        let target = &*plan.target;
        let mut folders = BTreeSet::new();
        for folder in &target.saves {
            if let Some((above, _)) = folder.split_once("{folder}") {
                let consoles = plan.games.iter().map(|game| game.listed.folder.as_str());
                // The last game of a console may leave the card, and its save is still there.
                let gone = plan.gone.iter().flat_map(|game| game.files.iter().chain(&game.changed));
                let gone =
                    gone.filter_map(|file| Some(file.strip_prefix(above)?.split_once('/')?.0));
                let consoles: BTreeSet<&str> = consoles.chain(gone).collect();
                folders.extend(consoles.iter().map(|name| folder.replace("{folder}", name)));
            } else {
                folders.insert(folder.clone());
            }
        }
        for folder in folders {
            let place = plan.places.join(&folder);
            let looked = saves::files_in(&place, &folder, progress)?;
            unreadable.extend(looked.unreadable.iter().map(|path| plan.places.shown(path)));
            links.extend(looked.links.iter().map(|path| plan.places.shown(path)));
            left_out.extend(looked.private.iter().map(|path| plan.places.shown(path)));
            keys.extend(looked.keys.iter().map(|path| plan.places.shown(path)));
            for mut found in looked.saves {
                if let Some(folder) = saves::unconfirmed_folder(target, &found.below) {
                    left_out.insert(plan.places.shown(&folder));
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
    let no_place = plans.iter().all(|plan| plan.target.saves.is_empty());
    let states = vault.catalog.save_states(destination)?;
    let name = vault.catalog.destination(destination)?.name;
    let origin = format!("destination:{destination}");
    let room = crate::drive::drive_of(vault.root()).ok().and_then(|drive| drive.space);
    let names = |all| names(vault, plans, old_names, all);
    let mut backup =
        saves::back_up(vault, &origin, &name, &candidates, names, states, room, progress)?;
    backup.unreadable.extend(unreadable);
    let (left_out, links) = (left_out.into_iter().collect(), links.into_iter().collect());
    Ok(SavesBack { backup, left_out, no_place, links, keys: keys.into_iter().collect() })
}

/// The names that the card's record gives this vault's games in one app's place, apart from
/// those that the update starts them by. Saves keep the name of the game that they were made
/// with.
pub(super) fn old_names(vault: &Vault, plan: &Plan, records: &Records) -> Vec<NameThere> {
    let current: HashSet<(i64, String)> = included(plan)
        .map(|game| (game.release, file_name(&game.listed.entry).to_lowercase()))
        .collect();
    let files = plan.files.iter().filter(|file| file.what == What::Game);
    let stay: HashSet<(i64, String)> = files
        .filter_map(|file| {
            Some((plan.games[file.game?].release, file_name(&file.path).to_lowercase()))
        })
        .collect();
    let ours = format!("{}/", vault.id());
    let mut there = Vec::new();
    for (_, entry) in records.entries() {
        let mut games = entry.games.split(' ');
        let (Some(game), None) = (games.next(), games.next()) else { continue };
        let release = game.strip_prefix(&ours).and_then(|rest| rest.split('/').next());
        let Some(release) = release.and_then(|release| release.parse().ok()) else { continue };
        let name = file_name(&entry.path);
        let known = (release, name.to_lowercase());
        if !current.contains(&known) && !NO_GAMES.contains(&extension(name).as_str()) {
            let stays = stay.contains(&known);
            there.push(NameThere { release, name: name.to_string(), stays });
        }
    }
    there
}

fn included(plan: &Plan) -> impl Iterator<Item = &super::PlannedGame> {
    plan.games.iter().filter(|game| game.excluded.is_none() && !game.needed)
}

/// The names of this vault's games at the destination: those that the update gives them, and
/// the other ones there. Without `all`, only the games with an old name: enough to tell which
/// saves the update renames.
fn names(vault: &Vault, plans: &[Plan], old: &[NameThere], all: bool) -> Result<Names> {
    let mut names = Names::default();
    let old = || old.iter().filter(|there| all || !there.stays);
    let renamed: HashSet<i64> = old().map(|there| there.release).collect();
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
    for NameThere { release, name, stays } in old() {
        // A game that is no longer in the vault.
        let Some((system, hints)) = consoles.get(release) else { continue };
        let (system, hints) = (system.clone(), hints.clone());
        names.add(GameName {
            release: *release,
            system,
            name: name.clone(),
            hints,
            current: *stays,
        });
    }
    Ok(names)
}

#[cfg(test)]
mod tests;
