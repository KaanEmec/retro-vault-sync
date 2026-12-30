//! Remembering a destination when the person asks, and knowing it again by the record that the
//! app left there. Nothing here writes to a destination: only an export does.

use super::journal::Stored;
use super::manifest::Manifest;
use super::records::has_record;
use super::{Request, Scope};
use crate::catalog::Catalog;
use crate::catalog::destinations::{Choice, Destination, Rule};
use crate::catalog::operations::OperationKind;
use crate::drive::{self, Volume};
use crate::vault::Vault;
use crate::{Error, Result};
use std::path::Path;

/// What a folder is to the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No remembered destination.
    New,
    /// This remembered destination, also when the card was renamed. Its place is noted anew.
    Remembered(i64),
    /// The app's record here was written on another drive, at the place of this remembered
    /// destination. A copy of that card, or the card itself set up again on a new one: ask which.
    Copy { of: i64 },
    /// The place of this remembered destination, but the app's record is gone or came from
    /// another drive: the card was set up again.
    SetUpAgain { of: i64 },
}

/// Remembers the destination of an export in Activity, with its games as rules: whole consoles
/// and single games.
pub fn remember_export(vault: &Vault, operation: i64, name: &str) -> Result<i64> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    if found.kind != OperationKind::Export {
        return Err(Error::Refused("only an export has a destination".into()));
    }
    let Stored { request, identity, .. } = serde_json::from_value(stored)
        .map_err(|e| Error::Invalid(format!("the export can't be read: {e}")))?;
    // Where its drive is now, if it is there.
    let now = drive::volume(&request.root).ok().filter(|now| now.id == identity.volume);
    let volume =
        Volume { id: identity.volume, mount: now.map(|now| now.mount).unwrap_or_default() };
    let Scope { systems, added, removed } = request.scope.clone();
    let rules = systems.into_iter().map(|system| Rule::System { system }).collect();
    let choice = Choice { rules, added, removed };
    let catalog = &vault.catalog;
    catalog.batch(|| {
        if let Some(other) = at_place(&catalog.destinations()?, &request.root, &volume) {
            return Err(taken(other));
        }
        let app = Request { scope: Scope::default(), answers: Default::default(), ..request };
        catalog.add_destination(name, &volume, &app.root, std::slice::from_ref(&app), &choice)
    })
}

/// Remembers a copy of a remembered destination as one of its own, with the same apps and games.
pub fn remember_copy(vault: &Vault, of: i64, folder: &Path, name: &str) -> Result<i64> {
    let here = drive::volume(folder)?;
    let catalog = &vault.catalog;
    catalog.batch(|| {
        if let Some(other) = at_place(&catalog.destinations()?, folder, &here) {
            return Err(taken(other));
        }
        let Destination { volume, root, apps, choice, .. } = catalog.destination(of)?;
        // Moved here, so that the folders of its apps come along.
        let id = catalog.add_destination(name, &volume, &root, &apps, &choice)?;
        catalog.move_destination(id, &here, folder)?;
        Ok(id)
    })
}

/// The person says that a remembered destination is now at `folder`: its card was set up again,
/// or it moved to a new one.
pub fn move_here(vault: &Vault, destination: i64, folder: &Path) -> Result<()> {
    let here = drive::volume(folder)?;
    if let Some(other) = at_place(&vault.catalog.destinations()?, folder, &here)
        && other.id != destination
    {
        return Err(taken(other));
    }
    vault.catalog.move_destination(destination, &here, folder)
}

/// Which remembered destination a folder is, by its drive, its place on it and the app's record.
pub fn recognise(vault: &Vault, folder: &Path) -> Result<Found> {
    recognise_on(&vault.catalog, folder, &drive::volume(folder)?)
}

fn recognise_on(catalog: &Catalog, folder: &Path, here: &Volume) -> Result<Found> {
    let destinations = catalog.destinations()?;
    let record = has_record(folder).then(|| Manifest::load(folder, &[])).transpose()?;
    let elsewhere = record.as_ref().and_then(Manifest::written_on).filter(|id| *id != here.id);
    if let Some(found) = at_place(&destinations, folder, here) {
        if record.is_none() || elsewhere.is_some() {
            return Ok(Found::SetUpAgain { of: found.id });
        }
        if found.root != folder || found.volume.mount != here.mount {
            catalog.move_destination(found.id, here, folder)?;
        }
        return Ok(Found::Remembered(found.id));
    }
    let Some(written_on) = elsewhere else { return Ok(Found::New) };
    // The same place on the drive that the record names.
    let place = below(folder, &here.mount);
    let original = destinations.iter().find(|found| {
        found.volume.id == written_on
            && place.is_some()
            && below(&found.root, &found.volume.mount) == place
    });
    Ok(original.map_or(Found::New, |original| Found::Copy { of: original.id }))
}

/// The remembered destination at this folder: the same drive, and the same folder on it.
fn at_place<'a>(
    destinations: &'a [Destination],
    folder: &Path,
    here: &Volume,
) -> Option<&'a Destination> {
    let place = below(folder, &here.mount);
    destinations.iter().find(|found| {
        found.volume.id == here.id
            && (found.root == folder
                || place.is_some() && below(&found.root, &found.volume.mount) == place)
    })
}

/// The path below the mount of its drive. `None` when the mount isn't known.
fn below<'a>(path: &'a Path, mount: &Path) -> Option<&'a Path> {
    (!mount.as_os_str().is_empty()).then(|| path.strip_prefix(mount).ok()).flatten()
}

fn taken(other: &Destination) -> Error {
    Error::Refused(format!("this place is remembered already, as {}", other.name))
}

#[cfg(test)]
mod tests;
