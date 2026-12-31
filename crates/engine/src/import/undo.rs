//! Taking back the whole last import, until the next one starts.

use super::journal;
use crate::catalog::operations::{OperationKind, OperationState};
use crate::catalog::releases::Release;
use crate::manage;
use crate::vault::Vault;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// What Undo this import would do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportUndo {
    pub operation: i64,
    /// Games that the import added. Undo removes them.
    pub games_added: usize,
    /// Games of the vault whose details, pictures or questions it changed. Undo brings back
    /// what they had before.
    pub games_changed: usize,
    /// Titles of games that were edited since. Undo takes those edits back too, so the window
    /// names them and asks first.
    pub edited_since: Vec<String>,
    /// Those games, in the same order. Two games can share a title.
    pub edited_games: Vec<i64>,
    /// Titles of games that end without a cover or another kind of picture, because the person
    /// removed the others that they had.
    pub left_without: Vec<String>,
    /// BIOS files and settings that the import put or found in the vault. Undo leaves them,
    /// because an emulator may use them by now.
    pub system_files_stay: usize,
}

/// What undoing the last import would do. `None` when there is nothing to take back, when the
/// last import still runs or can continue, or when an earlier version made it and kept
/// nothing to undo it with.
pub fn undo_preview(vault: &Vault) -> Result<Option<ImportUndo>> {
    let Some(last) = last_import(vault)? else { return Ok(None) };
    let catalog = &vault.catalog;
    catalog.read(|| {
        let Some(changes) = catalog.import_changes(last.operation)? else { return Ok(None) };
        let mut changed = catalog.changed_by_import(&changes)?;
        changed.retain(|release| !last.added.contains(release));
        if last.added.is_empty() && changed.is_empty() {
            return Ok(None);
        }
        let mut edited = catalog.changed_since(&changes)?;
        edited.extend(catalog.edited(&last.added)?);
        let titles = |games: &[Release]| games.iter().map(|g| g.title().to_string()).collect();
        let edited_since = catalog.releases(&Vec::from_iter(edited))?;
        let mut left_without = catalog.left_without(&changes)?;
        left_without.retain(|release| !last.added.contains(release));
        Ok(Some(ImportUndo {
            operation: last.operation,
            games_added: last.added.len(),
            games_changed: changed.len(),
            edited_since: titles(&edited_since),
            edited_games: edited_since.iter().map(|game| game.id).collect(),
            left_without: titles(&catalog.releases(&left_without)?),
            system_files_stay: last.system_files,
        }))
    })
}

/// Whether Undo this import is possible for `operation`: [`undo_preview`] without the edits
/// it names, for a report.
pub fn can_undo(vault: &Vault, operation: i64) -> Result<bool> {
    let Some(last) = last_import(vault)?.filter(|last| last.operation == operation) else {
        return Ok(false);
    };
    let catalog = &vault.catalog;
    catalog.read(|| {
        let Some(changes) = catalog.import_changes(operation)? else { return Ok(false) };
        if !last.added.is_empty() {
            return Ok(true);
        }
        Ok(!catalog.changed_by_import(&changes)?.is_empty())
    })
}

/// Takes back the last import: the games it added go, with the files that nothing else uses,
/// and every detail and main picture of the other games is as before. Pictures it replaced
/// were never removed. `seen` is the [`undo_preview`] that the person confirmed: an old button
/// can't take back a newer import, nor edits that the person wasn't shown.
pub fn undo(vault: &Vault, seen: &ImportUndo) -> Result<()> {
    let Some(now) = undo_preview(vault)?.filter(|now| now.operation == seen.operation) else {
        return Err(Error::Refused("this import can no longer be undone".into()));
    };
    if now.edited_games.iter().any(|game| !seen.edited_games.contains(game))
        || now.left_without.iter().any(|title| !seen.left_without.contains(title))
    {
        let text = "games were edited since Undo was shown. Look at it again";
        return Err(Error::Refused(text.into()));
    }
    let added = last_import(vault)?.map(|last| last.added).unwrap_or_default();
    manage::undo_import(vault, seen.operation, &added)
}

/// Whether the person took this import back.
pub fn was_undone(vault: &Vault, operation: i64) -> Result<bool> {
    Ok(vault.catalog.meta(&undone(operation))?.is_some())
}

/// The mark of an import that was taken back, set together with the catalog's changes.
pub(crate) fn undone(operation: i64) -> String {
    format!("undone import {operation}")
}

/// The last import, if it ended.
struct LastImport {
    operation: i64,
    /// The games it added that are still in the vault.
    added: Vec<i64>,
    system_files: usize,
}

fn last_import(vault: &Vault) -> Result<Option<LastImport>> {
    let operations = vault.catalog.operations()?;
    let Some(last) = operations.iter().find(|o| o.kind == OperationKind::Import) else {
        return Ok(None);
    };
    let ended = [OperationState::Done, OperationState::Partial, OperationState::Discarded];
    if !ended.contains(&last.state) {
        return Ok(None);
    }
    let report = journal::report(vault, last.id, &ended)?;
    let added: Vec<i64> = report.releases.iter().flat_map(|&(first, last)| first..=last).collect();
    let added = vault.catalog.systems_of(&added)?.into_keys().collect();
    Ok(Some(LastImport { operation: last.id, added, system_files: report.system_files.len() }))
}
