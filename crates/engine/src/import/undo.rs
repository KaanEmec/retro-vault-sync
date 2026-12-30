//! Taking back the whole last import, until the next one starts.

use super::journal;
use crate::catalog::operations::{OperationKind, OperationState};
use crate::manage;
use crate::vault::Vault;
use crate::{Error, Result};
use serde::Serialize;
use std::collections::BTreeSet;

/// What Undo this import would do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportUndo {
    pub operation: i64,
    /// Games that the import added. Undo removes them.
    pub games_added: usize,
    /// Games of the vault whose details or main pictures it changed. Undo brings back what they
    /// had before.
    pub games_changed: usize,
    /// Titles of games that were edited since. Undo takes those edits back too, so the window
    /// names them and asks first.
    pub edited_since: Vec<String>,
}

/// What undoing the last import would do. `None` when there is nothing to take back, or when
/// the last import still runs or can continue.
pub fn undo_preview(vault: &Vault) -> Result<Option<ImportUndo>> {
    let Some((operation, added)) = last_import(vault)? else { return Ok(None) };
    let catalog = &vault.catalog;
    catalog.read(|| {
        let changes = catalog.import_changes(operation)?;
        let changed: BTreeSet<i64> = (changes.fields.iter().map(|(release, ..)| *release))
            .chain(changes.main_media.iter().map(|(release, ..)| *release))
            .collect();
        let changed = catalog.systems_of(&Vec::from_iter(changed))?;
        if added.is_empty() && changed.is_empty() {
            return Ok(None);
        }
        let mut edited = catalog.changed_since(&changes)?;
        edited.extend(catalog.edited(&added)?);
        let edited_since = catalog.releases(&Vec::from_iter(edited))?;
        Ok(Some(ImportUndo {
            operation,
            games_added: added.len(),
            games_changed: changed.len(),
            edited_since: edited_since.iter().map(|game| game.title().to_string()).collect(),
        }))
    })
}

/// Takes back the last import: the games it added go, with the files that nothing else uses,
/// and every detail and main picture of the other games is as before. Pictures it replaced
/// were never removed. `operation` is that of [`undo_preview`], so that an old button can't
/// take back a newer import.
pub fn undo(vault: &Vault, operation: i64) -> Result<()> {
    match last_import(vault)? {
        Some((last, added)) if last == operation => manage::undo_import(vault, operation, &added),
        _ => Err(Error::Refused("this import can no longer be undone".into())),
    }
}

/// The last import, if it ended, with the games it added that are still in the vault.
fn last_import(vault: &Vault) -> Result<Option<(i64, Vec<i64>)>> {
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
    Ok(Some((last.id, added)))
}
