//! Remembering a destination when the person asks, and knowing it again by the record that the
//! app left there. Nothing here writes to a destination: only an export does.
//!
//! Each export writes a new token into the record, and a remembered destination keeps the latest
//! one. Only that token proves a card: a clone or a card flashed from the same image has the same
//! drive id, and one card has other ids on other computers. The drive and the place only say
//! which destination to offer when the person is asked.

use super::journal::Stored;
use super::manifest::{Header, header};
use super::{Request, Scope};
use crate::catalog::destinations::{Choice, Destination, Rule};
use crate::catalog::operations::OperationKind;
use crate::drive::{self, Volume};
use crate::vault::Vault;
use crate::{Error, Result};
use std::path::{Path, PathBuf};

/// What a folder is to the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No remembered destination.
    New,
    /// This remembered destination, by the token of its last export. Its place may have changed,
    /// such as for a renamed card: [`move_here`] notes it once the person goes on.
    Remembered(i64),
    /// A record that can't prove which card this is, at what looks like this destination: a copy
    /// made before its last export, a card from an earlier version, or another vault's record.
    /// Ask whether it is this destination or a copy.
    Copy { of: i64 },
    /// The drive and place of this destination without the app's record: the card was set up
    /// again.
    SetUpAgain { of: i64 },
}

/// Remembers the destination of an export in Activity, with its games as rules: whole consoles
/// and single games.
pub fn remember_export(vault: &Vault, operation: i64, name: &str) -> Result<i64> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    if found.kind != OperationKind::Export {
        return Err(Error::Refused("only an export has a destination".into()));
    }
    let Stored { request, identity, token, .. } = serde_json::from_value(stored)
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
        let apps = std::slice::from_ref(&app);
        catalog.add_destination(name, &volume, &app.root, token.as_deref(), apps, &choice)
    })
}

/// Remembers a copy of a remembered destination as one of its own, with the same apps and games.
/// Returns its id and the folders of its apps that stayed where they were, for the person to
/// check. It has no token until the person says again that the card is this one.
pub fn remember_copy(
    vault: &Vault,
    of: i64,
    folder: &Path,
    name: &str,
) -> Result<(i64, Vec<PathBuf>)> {
    let here = drive::volume(folder)?;
    let catalog = &vault.catalog;
    catalog.batch(|| {
        if let Some(other) = at_place(&catalog.destinations()?, folder, &here) {
            return Err(taken(other));
        }
        let Destination { volume, root, apps, choice, .. } = catalog.destination(of)?;
        // Moved here, so that the folders of its apps come along.
        let id = catalog.add_destination(name, &volume, &root, None, &apps, &choice)?;
        Ok((id, catalog.move_destination(id, &here, folder, None)?))
    })
}

/// The person says that a remembered destination is at `folder`: a renamed card, one set up again
/// or moved to a new one. It takes the token of the record there. Returns the folders of its apps
/// that stayed where they were, for the person to check.
pub fn move_here(vault: &Vault, destination: i64, folder: &Path) -> Result<Vec<PathBuf>> {
    let here = drive::volume(folder)?;
    if let Some(other) = at_place(&vault.catalog.destinations()?, folder, &here)
        && other.id != destination
    {
        return Err(taken(other));
    }
    let token = match header(folder) {
        Header::Written { vault: by, token } if by == vault.id() => token,
        _ => None,
    };
    vault.catalog.move_destination(destination, &here, folder, token.as_deref())
}

/// Which remembered destination a folder is. Changes nothing.
pub fn recognise(vault: &Vault, folder: &Path) -> Result<Found> {
    recognise_on(vault, folder, &drive::volume(folder)?)
}

fn recognise_on(vault: &Vault, folder: &Path, here: &Volume) -> Result<Found> {
    let destinations = vault.catalog.destinations()?;
    let header = header(folder);
    let ours = matches!(&header, Header::Written { vault: by, .. } if by == vault.id());
    if let Header::Written { token: Some(token), .. } = &header
        && ours
        && let Some(found) = destinations.iter().find(|d| d.token.as_ref() == Some(token))
    {
        return Ok(Found::Remembered(found.id));
    }
    let same_drive = at_place(&destinations, folder, here);
    if header == Header::Missing {
        return Ok(same_drive.map_or(Found::New, |found| Found::SetUpAgain { of: found.id }));
    }
    // The same place below the mount of another drive, when the record is this vault's.
    let place = below(folder, &here.mount).filter(|_| ours);
    let same_place = |d: &&Destination| place.is_some() && below(&d.root, &d.volume.mount) == place;
    let hinted = same_drive
        .or_else(|| destinations.iter().find(|d| d.root == folder))
        .or_else(|| destinations.iter().find(same_place));
    Ok(hinted.map_or(Found::New, |found| Found::Copy { of: found.id }))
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
