//! What the catalog keeps about an export: its number, how to continue it, and how to give it up.

use super::check::check;
use super::manifest::Manifest;
use super::report::Report;
use super::{KEPT, Plan, Request};
use crate::catalog::destinations::Choice;
use crate::catalog::operations::{OperationKind, OperationState};
use crate::drive::{Identity, check_closed, check_same};
use crate::vault::Vault;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// An export with files that failed can be tried again.
pub(super) const UNFINISHED: [OperationState; 2] =
    [OperationState::Interrupted, OperationState::Partial];

/// What an operation needs to continue.
#[derive(Serialize, Deserialize)]
pub(super) struct Stored {
    pub request: Request,
    pub identity: Identity,
    /// Of the folders that lie apart from the root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apart: Vec<Identity>,
    /// Where this export keeps what it replaces or removes. Not named after the operation alone: a
    /// catalog from a backup gives its number again.
    pub kept_in: String,
    /// New with each export and written into the app's record at the destination, so that a card
    /// copied before a later export is told apart. Exports of earlier versions have none.
    #[serde(default)]
    pub token: Option<String>,
    /// The exports of the apps at the same destination that were begun with this one and are
    /// written before it. It goes on only once they are done, as it may need their files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<i64>,
    /// Of an update: what its destination takes from now on (D-116), once this export came to its
    /// end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<Choice>,
}

impl Stored {
    pub fn new(vault: &Vault, plan: &Plan) -> Stored {
        let vault: String = vault.id().chars().take(8).collect();
        Stored {
            request: plan.request.clone(),
            identity: plan.drives[0].identity.clone(),
            apart: plan.drives[1..].iter().map(|on| on.identity.clone()).collect(),
            kept_in: format!("{KEPT}/{vault}-{}", Uuid::new_v4().simple()),
            token: Some(Uuid::new_v4().simple().to_string()),
            earlier: Vec::new(),
            choice: None,
        }
    }

    fn identities(&self) -> impl Iterator<Item = &Identity> {
        std::iter::once(&self.identity).chain(&self.apart)
    }

    /// Fails when one of the folders is gone, before anything changes in the others.
    pub fn check_same(&self) -> Result<()> {
        self.identities().try_for_each(check_same)
    }
}

/// Notes a new export, so that it has a number at once. [`super::write::run`] does the work.
pub fn begin(vault: &Vault, plan: &Plan) -> Result<i64> {
    begin_after(vault, plan, &[])
}

/// The same for an app whose export goes on only after these.
pub(super) fn begin_after(vault: &Vault, plan: &Plan, earlier: &[i64]) -> Result<i64> {
    ready(vault, plan)?;
    let catalog = &vault.catalog;
    let mut stored = Stored { earlier: earlier.to_vec(), ..Stored::new(vault, plan) };
    if let Some(update) = &plan.request.update {
        stored.choice = Some(catalog.choice_with(update.destination, &plan.request.scope)?);
        catalog.note_begun(update.destination)?;
    }
    let place = plan.request.root.to_string_lossy();
    catalog.start_operation(OperationKind::Export, &place, &plan.target.name, &stored)
}

/// The checks of the plan once more, because time has passed.
pub(super) fn ready(vault: &Vault, plan: &Plan) -> Result<()> {
    if let Some(blocker) = plan.blockers.first() {
        return Err(Error::Refused(blocker.text()));
    }
    check(vault, &plan.places, &plan.target)?;
    plan.check_same()?;
    // Time has passed, and another card may be at the place now.
    super::update::check_card(vault, &plan.request)?;
    check_closed(&plan.target.close)
}

/// Fails while an export of an app that is written before this one, at the same destination,
/// hasn't finished: alone, this one would write its own copies of what that one shares.
pub fn check_earlier(vault: &Vault, operation: i64) -> Result<()> {
    let stored = open(vault, operation, &UNFINISHED)?;
    for earlier in stored.earlier {
        let (found, ..) = vault.catalog.operation(earlier)?;
        if UNFINISHED.contains(&found.state) {
            return Err(Error::Refused(format!(
                "Continue the export of {} first, or discard it.",
                found.product
            )));
        }
    }
    Ok(())
}

/// Fails as going on would when the card at the place of a remembered destination isn't the one
/// that it was written to last, so that the person can be asked before anything starts again.
pub fn check_card(vault: &Vault, operation: i64) -> Result<()> {
    let stored = open(vault, operation, &UNFINISHED)?;
    super::update::check_card(vault, &stored.request)
}

/// The export with this number, if it is in one of these states.
pub(super) fn open(vault: &Vault, operation: i64, states: &[OperationState]) -> Result<Stored> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    if found.kind != OperationKind::Export || !states.contains(&found.state) {
        return Err(Error::Refused("this export has nothing left to do".into()));
    }
    serde_json::from_value(stored)
        .map_err(|e| Error::Invalid(format!("the export can't be continued: {e}")))
}

/// What an interrupted export left at its destination.
#[derive(Debug, Default, PartialEq)]
pub struct Leftover {
    /// Unfinished copies and their sizes, one for each folder at most.
    pub copies: Vec<(PathBuf, u64)>,
    /// Folders that aren't connected, so a copy may still be there.
    pub away: Vec<PathBuf>,
}

/// The first folder of an export that isn't connected.
pub fn away(vault: &Vault, operation: i64) -> Result<Option<PathBuf>> {
    let stored = open(vault, operation, &UNFINISHED)?;
    let away = stored.identities().find(|identity| check_same(identity).is_err());
    Ok(away.map(|identity| identity.path.clone()))
}

pub fn unfinished(vault: &Vault, operation: i64) -> Result<Leftover> {
    let stored = open(vault, operation, &UNFINISHED)?;
    let mut left = Leftover::default();
    for identity in stored.identities() {
        match check_same(identity) {
            Ok(()) => left.copies.extend(Manifest::load(&identity.path, &[])?.unfinished()?),
            Err(_) => left.away.push(identity.path.clone()),
        }
    }
    Ok(left)
}

/// Gives up an interrupted export. Only its unfinished copies go. Files that arrived are whole
/// and stay. A folder that is gone for good can't be cleaned, and the next export to it removes
/// the copy.
pub fn discard(vault: &Vault, operation: i64) -> Result<()> {
    let stored = open(vault, operation, &UNFINISHED)?;
    for identity in stored.identities().filter(|identity| check_same(identity).is_ok()) {
        Manifest::load(&identity.path, &[])?.remove_unfinished()?;
    }
    let report = Report::open(&vault.catalog, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)
}
