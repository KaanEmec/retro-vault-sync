//! Saved games that came into the vault from devices and sources (D-113): what an update's
//! backup brought, Undo, removing a copy, and whether save states come along.

use crate::error::Result;
use crate::state::App;
use engine::catalog::saves::{SaveCopy, SaveKind};
use engine::export::saves::SavesBack;
use engine::manage;
use engine::vault::Vault;
use serde::Serialize;
use std::collections::HashMap;

/// What the backup at the start of an update review did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesBackup {
    pub destination_id: i64,
    /// What Undo takes back. `None` when nothing new came.
    pub backup_id: Option<i64>,
    /// The copies that came into the vault.
    pub copies: Vec<BackedUp>,
    /// Copies of saves that changed here and at another place since. Both stay, and a question in
    /// Needs attention asks which is newer.
    pub asked: Vec<BackedUp>,
    /// Saves that are there, changed or not.
    pub found: usize,
    /// How many of them the vault has.
    pub in_vault: usize,
    /// Whether save states come along.
    pub states: bool,
    /// Save states left there, as the person asked.
    pub states_left: usize,
    /// Files that couldn't be read or copied. The next update tries again.
    pub unreadable: Vec<String>,
    /// How much more room the vault's drive needs. Then no save was copied.
    pub missing_bytes: u64,
    /// Games whose saves there have an older name, which the update changes.
    pub renamed: Vec<RenamedSave>,
    /// Folders left out, because no source settles which saves they hold.
    pub left_out: Vec<String>,
    /// No rule knows where the apps there keep saves, so none were looked for.
    pub no_place: bool,
    /// Links there, which aren't followed. Saves behind them were not copied.
    pub links: Vec<String>,
    /// Files with console keys there, which are never copied.
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackedUp {
    pub id: i64,
    pub game_id: Option<i64>,
    /// `None` for a memory card or a save of no single game.
    pub title: Option<String>,
    pub name: String,
    pub kind: SaveKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamedSave {
    pub game_id: i64,
    pub title: String,
    /// The save there, as the person is shown it.
    pub save: String,
}

pub fn backup_of(vault: &Vault, destination: i64, back: SavesBack) -> Result<SavesBackup> {
    let recorded = &back.backup.recorded;
    let (copies, asked) = match recorded.backup {
        Some(backup) => (vault.catalog.backup_copies(backup)?, vault.catalog.asked_copies(backup)?),
        None => (Vec::new(), Vec::new()),
    };
    let renamed = &back.backup.renamed;
    let ids = copies.iter().chain(&asked).filter_map(|copy| copy.release);
    let ids: Vec<i64> = ids.chain(renamed.iter().map(|(game, _)| *game)).collect();
    let titles: HashMap<i64, String> = vault
        .catalog
        .releases(&ids)?
        .into_iter()
        .map(|game| (game.id, game.title().to_string()))
        .collect();
    let shown = |copy: SaveCopy| BackedUp {
        id: copy.id,
        game_id: copy.release,
        title: copy.release.and_then(|game| titles.get(&game).cloned()),
        name: copy.name,
        kind: copy.kind,
    };
    Ok(SavesBackup {
        destination_id: destination,
        backup_id: recorded.backup,
        copies: copies.into_iter().map(shown).collect(),
        asked: asked.into_iter().map(shown).collect(),
        found: back.backup.found,
        in_vault: back.backup.in_vault,
        states: vault.catalog.save_states(destination)?,
        states_left: back.backup.states_left,
        unreadable: back.backup.unreadable,
        missing_bytes: back.backup.missing_bytes,
        renamed: renamed
            .iter()
            .map(|(game, save)| RenamedSave {
                game_id: *game,
                title: titles.get(game).cloned().unwrap_or_default(),
                save: save.clone(),
            })
            .collect(),
        left_out: back.left_out,
        no_place: back.no_place,
        links: back.links,
        keys: back.keys,
    })
}

/// Takes back one backup of saves, and nothing else: a later backup refuses it.
pub fn undo_save_backup(app: &App, backup_id: i64) -> Result<()> {
    app.change_saves(|vault| Ok(manage::undo_backup(vault, backup_id)?))
}

/// Removes one copy of a save from the vault. Its file goes to the computer's bin.
pub fn remove_save_copy(app: &App, copy_id: i64) -> Result<()> {
    app.change_saves(|vault| Ok(manage::remove_save_copies(vault, &[copy_id])?))
}

/// Whether the next updates of a destination back up save states too.
pub fn set_save_states(app: &App, destination_id: i64, states: bool) -> Result<()> {
    app.read(|vault| Ok(vault.catalog.set_save_states(destination_id, states)?))
}
