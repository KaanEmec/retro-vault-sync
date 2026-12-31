//! Remembering a destination when the person asks, and knowing it again by the record that the
//! app left there. Nothing here writes to a destination: only an export does.
//!
//! Each export writes a new token into the record, and a remembered destination keeps the latest
//! one. Only that token proves a card: a clone or a card flashed from the same image has the same
//! drive id, and one card has other ids on other computers. The drive and the place only say
//! which destination to offer when the person is asked.

use super::journal::{self, Stored};
use super::manifest::{Header, header};
use super::update::{Update, check_card};
use super::{Request, Scope};
use crate::catalog::destinations::{Choice, Destination, Rule};
use crate::catalog::operations::{OperationKind, OperationState};
use crate::drive::{self, Volume};
use crate::vault::Vault;
use crate::{Error, Result};
use formats::rules::{self, Target};
use formats::write;
use std::path::{Path, PathBuf};

/// What a folder is to the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// No remembered destination.
    New,
    /// This remembered destination, by the token of its last export. Its place may have changed,
    /// such as for a renamed card: [`move_here`] notes it without a question.
    Remembered(i64),
    /// The mark of this destination on another drive, or elsewhere while its own card is still at
    /// its place: a clone, or the same card at a computer that gives it another id. Ask before it
    /// moves.
    Twin { of: i64 },
    /// A record that can't prove which card this is, at what looks like this destination: a copy
    /// made before its last export, a card from an earlier version, or another vault's record.
    /// Ask whether it is this destination or a copy.
    Copy { of: i64 },
    /// The drive and place of this destination without the app's record: the card was set up
    /// again.
    SetUpAgain { of: i64 },
}

/// What is at the place of a remembered destination now, by the app's record there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// The card of its last export, which an update can write to.
    Ready,
    /// Its mark on another drive: a clone, or the same card at a computer that gives it another
    /// id.
    OtherDrive,
    /// Not connected.
    Away,
    /// Connected, without a record of this vault: another card, or one that was set up again.
    NoRecord,
    /// This vault's record with another mark: a copy, or the card was updated from elsewhere.
    OtherMark,
    /// This vault's record from before marks (D-90).
    NoMark,
}

/// Looks at the place of a remembered destination. Changes nothing.
pub fn card(vault: &Vault, destination: &Destination) -> Card {
    if !destination.root.is_dir() {
        return Card::Away;
    }
    match header(&destination.root) {
        Header::Written { vault: by, token } if by == vault.id() => match token {
            Some(token) if destination.token.as_ref() == Some(&token) => {
                match drive::volume(&destination.root) {
                    Ok(here) if destination.is_at(&destination.root, &here.id) => Card::Ready,
                    Ok(_) => Card::OtherDrive,
                    Err(_) => Card::Away,
                }
            }
            Some(_) => Card::OtherMark,
            None => Card::NoMark,
        },
        _ => Card::NoRecord,
    }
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
        free(&catalog.destinations()?, None, &request.root, &volume, token.as_deref())?;
        let app = Request { scope: Scope::default(), answers: Default::default(), ..request };
        let apps = std::slice::from_ref(&app);
        let id =
            catalog.add_destination(name, &volume, &app.root, token.as_deref(), apps, &choice)?;
        if found.state == OperationState::Done {
            // The report can be opened long after the export.
            catalog.note_added_since(id, &found.started_at)?;
        } else {
            catalog.forget_games(id)?;
        }
        Ok(id)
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
        free(&catalog.destinations()?, None, folder, &here, None)?;
        let Destination { volume, root, apps, choice, .. } = catalog.destination(of)?;
        // Moved here, so that the folders of its apps come along.
        let id = catalog.add_destination(name, &volume, &root, None, &apps, &choice)?;
        Ok((id, catalog.move_destination(id, &here, folder, None)?))
    })
}

/// The person says that a remembered destination is at `folder`: a renamed card, one set up again
/// or moved to a new one. It takes the token of the record there. With another one than that of its
/// last export, nothing says which games are there, so every game waits for the update, which
/// looks. Returns the folders of its apps that stayed where they were, for the person to check.
pub fn move_here(vault: &Vault, destination: i64, folder: &Path) -> Result<Vec<PathBuf>> {
    let here = drive::volume(folder)?;
    let token = match header(folder) {
        Header::Written { vault: by, token } if by == vault.id() => token,
        _ => None,
    };
    let catalog = &vault.catalog;
    catalog.batch(|| {
        let destinations = catalog.destinations()?;
        free(&destinations, Some(destination), folder, &here, token.as_deref())?;
        if token.is_none() || token != catalog.destination(destination)?.token {
            catalog.forget_games(destination)?;
        }
        catalog.move_destination(destination, &here, folder, token.as_deref())
    })
}

/// The person says, in the report of an export to the place of a remembered destination, that its
/// card is the destination. The destination takes the mark that this export wrote and its drive,
/// not whatever card is at the place now, so that an older copy plugged in later can't take it.
pub fn move_to_export(vault: &Vault, destination: i64, operation: i64) -> Result<()> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    if found.kind != OperationKind::Export {
        return Err(Error::Refused("only an export has a card".into()));
    }
    if !matches!(found.state, OperationState::Done | OperationState::Partial) {
        return Err(Error::Refused("only an export that finished wrote its mark".into()));
    }
    let Stored { request, identity, token, .. } = serde_json::from_value(stored)
        .map_err(|e| Error::Invalid(format!("the export can't be read: {e}")))?;
    let catalog = &vault.catalog;
    catalog.batch(|| {
        let old = catalog.destination(destination)?;
        if old.root != request.root {
            return Err(Error::Refused(format!("this export went elsewhere than {}", old.name)));
        }
        let now = drive::volume(&request.root).ok().filter(|now| now.id == identity.volume);
        let mount = now.map_or(old.volume.mount, |now| now.mount);
        let volume = Volume { id: identity.volume, mount };
        catalog.move_destination(destination, &volume, &request.root, token.as_deref())?;
        // What is on this card is what this export put there. A file that failed isn't told apart,
        // so then every game waits for the update, which looks.
        catalog.forget_games(destination)?;
        if found.state == OperationState::Done {
            catalog.note_exported(destination, &request.scope)?;
            catalog.note_added_since(destination, &found.started_at)?;
        }
        Ok(())
    })
}

/// Adds the app of an export in Activity to the remembered destination at the same place, such
/// as RetroArch beside ES-DE, so that the destination's updates take it too. Only while the card
/// there carries the destination's latest mark, so that an app never joins a copy.
pub fn add_app(vault: &Vault, destination: i64, operation: i64) -> Result<()> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    if found.kind != OperationKind::Export {
        return Err(Error::Refused("only an export has an app".into()));
    }
    if !matches!(found.state, OperationState::Done | OperationState::Partial) {
        return Err(Error::Refused("only an export that finished can add its app".into()));
    }
    let Stored { request, identity, .. } = serde_json::from_value(stored)
        .map_err(|e| Error::Invalid(format!("the export can't be read: {e}")))?;
    let app = Request { scope: Scope::default(), answers: Default::default(), ..request };
    let catalog = &vault.catalog;
    catalog.batch(|| {
        let Destination { name, root, volume, mut apps, .. } = catalog.destination(destination)?;
        if app.root != root || identity.volume != volume.id {
            return Err(Error::Refused(format!("this export went to another place than {name}")));
        }
        let update = Some(Update { destination, ..Update::default() });
        check_card(vault, &Request { update, ..app.clone() })?;
        if apps.iter().any(|one| one.target == app.target) {
            return Err(Error::Refused(format!("{name} has this app already")));
        }
        apps.push(app);
        // The new app can lack some of the chosen games, so every game waits for the next update.
        catalog.forget_games(destination)?;
        catalog.set_apps(destination, &apps)
    })
}

/// Forgets a remembered destination. Nothing at its place changes. Refused while an update of it
/// stopped and has to go on or be given up first. One that only had files that failed is over.
pub fn forget(vault: &Vault, destination: i64) -> Result<()> {
    let catalog = &vault.catalog;
    catalog.batch(|| {
        let name = catalog.destination(destination)?.name;
        let operations = catalog.operations()?.into_iter().filter(|operation| {
            operation.kind == OperationKind::Export
                && operation.state == OperationState::Interrupted
        });
        for operation in operations {
            let stopped = journal::open(vault, operation.id, &[operation.state]).ok();
            let update = stopped.and_then(|stopped| stopped.request.update);
            if update.is_some_and(|update| update.destination == destination) {
                return Err(Error::Refused(format!(
                    "An update of {name} stopped. Continue or discard it in Activity first."
                )));
            }
        }
        catalog.forget_destination(destination)
    })
}

/// What an emulator is chosen for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmulatorFor {
    /// Every game of a console, by its id.
    Console(String),
    /// One game, by its release id. It comes before its console.
    Game(i64),
}

/// Chooses the emulator of a console or a game for one app of a remembered destination, by the
/// id of its target. `None` takes the choice back. Only a name that the target lists for the
/// console is taken.
pub fn choose_emulator(
    vault: &Vault,
    destination: i64,
    app: &str,
    of: EmulatorFor,
    chosen: Option<String>,
) -> Result<()> {
    let catalog = &vault.catalog;
    let target = rules::get(app).ok_or_else(|| Error::Invalid(format!("no rules for {app:?}")))?;
    catalog.batch(|| {
        let Destination { mut apps, .. } = catalog.destination(destination)?;
        let Some(request) = apps.iter_mut().find(|request| request.target == app) else {
            return Err(Error::Refused(format!("{} doesn't read this destination", target.name)));
        };
        let system = match &of {
            EmulatorFor::Console(system) => system.clone(),
            EmulatorFor::Game(release) => match catalog.releases(&[*release])?.pop() {
                Some(release) => release.system,
                None => return Err(Error::Refused("this game is no longer in the vault".into())),
            },
        };
        if let Some(chosen) = &chosen {
            check_choice(target, &system, &of, chosen)?;
        }
        let emulators = &mut request.emulators;
        match (of, chosen) {
            (EmulatorFor::Console(system), Some(chosen)) => {
                emulators.consoles.insert(system, chosen);
            }
            (EmulatorFor::Console(system), None) => _ = emulators.consoles.remove(&system),
            (EmulatorFor::Game(release), Some(chosen)) => {
                emulators.games.insert(release, chosen);
            }
            (EmulatorFor::Game(release), None) => _ = emulators.games.remove(&release),
        }
        catalog.set_apps(destination, &apps)
    })
}

fn check_choice(target: &Target, system: &str, of: &EmulatorFor, name: &str) -> Result<()> {
    let offer = write::offer(target, system).map_err(Error::Refused)?;
    if let (EmulatorFor::Console(_), Some(why)) = (of, offer.not_for_console) {
        return Err(Error::Refused(why));
    }
    if !offer.emulators.contains(&name) {
        return Err(Error::Refused(format!(
            "{} doesn't list {name} for this console",
            target.name
        )));
    }
    let only_for_games = offer.only_for_games.into_iter().find(|(one, _)| *one == name);
    if let (EmulatorFor::Console(_), Some((_, why))) = (of, only_for_games) {
        return Err(Error::Refused(why));
    }
    Ok(())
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
        // Nothing moves at its own place. A renamed card isn't at the old one any more.
        let is_card = match found.root == folder {
            true => found.is_at(folder, &here.id),
            false => {
                found.volume.is_drive(&here.id) == Some(true) && card(vault, found) != Card::Ready
            }
        };
        return Ok(match is_card {
            true => Found::Remembered(found.id),
            false => Found::Twin { of: found.id },
        });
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
    destinations.iter().find(|found| is_same_place(found, folder, here))
}

fn is_same_place(found: &Destination, folder: &Path, here: &Volume) -> bool {
    let place = below(folder, &here.mount);
    found.volume.id == here.id
        && (found.root == folder
            || found.volume.is_drive(&here.id) == Some(true)
                && place.is_some()
                && below(&found.root, &found.volume.mount) == place)
}

/// Fails when a remembered destination other than `own` is at this folder already. At another
/// drive letter or mount, a card with a mark of its own is another card, although one made from the
/// same image has the same drive id.
fn free(
    destinations: &[Destination],
    own: Option<i64>,
    folder: &Path,
    here: &Volume,
    token: Option<&str>,
) -> Result<()> {
    let is_other_card = |found: &Destination| {
        found.root != folder
            && token.is_some()
            && found.token.is_some()
            && found.token.as_deref() != token
    };
    let taken = destinations.iter().find(|found| {
        Some(found.id) != own && is_same_place(found, folder, here) && !is_other_card(found)
    });
    match taken {
        Some(other) => {
            Err(Error::Refused(format!("this place is remembered already, as {}", other.name)))
        }
        None => Ok(()),
    }
}

/// The path below the mount of its drive. `None` when the mount isn't known.
fn below<'a>(path: &'a Path, mount: &Path) -> Option<&'a Path> {
    (!mount.as_os_str().is_empty()).then(|| path.strip_prefix(mount).ok()).flatten()
}

#[cfg(test)]
mod tests;
