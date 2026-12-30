//! What the catalog keeps about an export: its number, how to continue it, and how to give it up.

use super::destination::{Identity, check_closed, check_same};
use super::manifest::Manifest;
use super::report::Report;
use super::transfer::OLD_LISTS;
use super::{Plan, Request, place};
use crate::catalog::operations::{OperationKind, OperationState};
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
    /// Where this export keeps the lists it replaces. Not named after the operation alone: a
    /// catalog from a backup gives its number again.
    pub old_lists: String,
}

impl Stored {
    pub fn new(vault: &Vault, plan: &Plan) -> Stored {
        let vault: String = vault.id().chars().take(8).collect();
        Stored {
            request: plan.request.clone(),
            identity: plan.identity.clone(),
            old_lists: format!("{OLD_LISTS}/{vault}-{}", Uuid::new_v4().simple()),
        }
    }
}

/// Notes a new export, so that it has a number at once. [`super::write::run`] does the work.
pub fn begin(vault: &Vault, plan: &Plan) -> Result<i64> {
    ready(vault, plan)?;
    let stored = Stored::new(vault, plan);
    let place = plan.request.root.to_string_lossy();
    vault.catalog.start_operation(OperationKind::Export, &place, &plan.target.name, &stored)
}

/// The checks of the plan once more, because time has passed.
pub(super) fn ready(vault: &Vault, plan: &Plan) -> Result<()> {
    if let Some(blocker) = plan.blockers.first() {
        return Err(Error::Refused(blocker.text()));
    }
    place::check(vault, &plan.request.root)?;
    check_same(&plan.identity)?;
    check_closed(&plan.target.close)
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
#[derive(Debug, PartialEq)]
pub enum Leftover {
    Nothing,
    Copy {
        path: PathBuf,
        size: u64,
    },
    /// This destination isn't connected, so a copy may still be there.
    Away(PathBuf),
}

pub fn unfinished(vault: &Vault, operation: i64) -> Result<Leftover> {
    let stored = open(vault, operation, &UNFINISHED)?;
    if check_same(&stored.identity).is_err() {
        return Ok(Leftover::Away(stored.request.root));
    }
    let copy = Manifest::load(&stored.request.root, &[])?.unfinished()?;
    Ok(copy.map_or(Leftover::Nothing, |(path, size)| Leftover::Copy { path, size }))
}

/// Gives up an interrupted export. Only its unfinished copy goes. Files that arrived are whole
/// and stay. A destination that is gone for good can't be cleaned, and the next export to it
/// removes the copy.
pub fn discard(vault: &Vault, operation: i64) -> Result<()> {
    let stored = open(vault, operation, &UNFINISHED)?;
    if check_same(&stored.identity).is_ok() {
        Manifest::load(&stored.request.root, &[])?.remove_unfinished()?;
    }
    let report = Report::open(&vault.catalog, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)
}
