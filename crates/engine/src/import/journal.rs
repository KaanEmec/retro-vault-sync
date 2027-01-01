//! What the catalog keeps about an import: its number, how to continue it, and what it did.

use super::plan::{Choices, Saves, check_source};
use super::source::{Request, Source};
use super::stage;
use crate::catalog::operations::{OperationKind, OperationState};
use crate::drive::{Identity, identity};
use crate::system_files::Kept;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::model::Note;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// What an import did. It is stored with every step, so it is right after a crash too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    pub games_added: usize,
    /// Games that the vault had before.
    pub games_existing: usize,
    /// Those of them that got media or details.
    pub games_updated: usize,
    pub files_written: usize,
    pub bytes_written: u64,
    /// Files whose bytes were in the vault already.
    pub files_identical: usize,
    /// New questions for Needs attention.
    pub questions: usize,
    /// Personal edits that a rule would have replaced. They stay.
    pub edits_kept: usize,
    /// Details of games of the vault that filled a gap.
    pub filled_details: usize,
    /// Details and main pictures of games of the vault that a rule or an answer replaced.
    pub replaced: usize,
    /// Pictures, videos and manuals without a game in the source that found theirs in the vault,
    /// or had waited there for a game that came.
    pub artwork_linked: usize,
    /// Those whose game isn't there and that stayed at the source, because the person didn't
    /// ask for them.
    pub artwork_left_out: usize,
    /// Files that were missing or changed in the vault and have their bytes back, with the
    /// game and their place.
    pub restored: Vec<ReportItem>,
    /// Files with another name in the vault.
    pub renamed: Vec<ReportItem>,
    /// Games and artwork that didn't come in.
    pub failed: Vec<ReportItem>,
    /// BIOS files and settings that are in the vault now, with their console or emulator.
    pub system_files: Vec<Kept>,
    /// They are still only in the source.
    pub saves: Option<Saves>,
    pub notes: Vec<Note>,
    /// First and last id of the added games, for showing what this import brought.
    pub releases: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportItem {
    pub name: String,
    pub detail: String,
}

impl Report {
    pub(super) fn added(&mut self, release: i64) {
        match self.releases.last_mut() {
            Some((_, last)) if *last + 1 == release => *last = release,
            _ => self.releases.push((release, release)),
        }
    }
}

/// What continuing an import takes.
#[derive(Serialize, Deserialize)]
pub(super) struct Plan {
    pub request: Request,
    pub choices: Choices,
    pub drive: Identity,
}

/// Notes a new import, so that it has a number at once. [`super::run`] does the work.
pub fn begin(vault: &Vault, source: &Source, choices: &Choices) -> Result<i64> {
    let drive = ready(vault, source, None)?;
    choices.overwrite.check()?;
    let place = source.request.chosen.to_string_lossy();
    let plan = Plan { request: source.request.clone(), choices: choices.clone(), drive };
    let product = &source.library.product;
    // The import before can be undone until this one starts.
    vault.catalog.batch(|| {
        let operation =
            vault.catalog.start_operation(OperationKind::Import, &place, product, &plan)?;
        vault.catalog.start_import_changes(operation)?;
        Ok(operation)
    })
}

/// Whether the import can start or go on, and the drive that it reads. `operation` is its number,
/// if it has one.
pub(super) fn ready(vault: &Vault, source: &Source, operation: Option<i64>) -> Result<Identity> {
    vault.check_present()?;
    check_source(&source.request, vault.root())?;
    let operations = vault.catalog.operations()?;
    let mut others = operations.iter().filter(|other| Some(other.id) != operation);
    if others.any(|other| other.state == OperationState::Running) {
        return Err(Error::Refused("another import or export is still running".into()));
    }
    // Tells the drive or card of a source from another one at the same path.
    identity(source.request.folder())
}

/// Another card can have a library at the same path. Its games would come in as the rest of
/// the first.
pub(super) fn check_drive(vault: &Vault, operation: i64, now: &Identity) -> Result<()> {
    let plan: Plan = from_json(vault.catalog.operation(operation)?.1)?;
    if plan.drive == *now {
        return Ok(());
    }
    let place = now.path.display();
    Err(Error::Refused(format!("{place} is not the drive that this import started with")))
}

/// What a stopped import was about: the plan that [`begin`] stored. Read the source with
/// it again, then call `run` with the same operation.
pub fn journal(vault: &Vault, operation: i64) -> Result<(Request, Choices)> {
    let plan: Plan = from_json(vault.catalog.operation(operation)?.1)?;
    Ok((plan.request, plan.choices))
}

fn from_json<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    let broken = |e| Error::Invalid(format!("the record of this import can't be read: {e}"));
    serde_json::from_value(value).map_err(broken)
}

/// Unfinished copies that [`discard`] removes.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscardPreview {
    pub files: usize,
    pub bytes: u64,
    pub places: Vec<PathBuf>,
}

pub fn discard_preview(vault: &Vault, operation: i64) -> Result<DiscardPreview> {
    let files = stage::leftovers(vault, operation)?;
    let places: BTreeSet<_> = files.iter().filter_map(|(path, _)| path.parent()).collect();
    Ok(DiscardPreview {
        files: files.len(),
        bytes: files.iter().map(|(_, size)| size).sum(),
        places: places.into_iter().map(PathBuf::from).collect(),
    })
}

/// Gives up the rest of a stopped import. Games that are in the vault stay.
pub fn discard(vault: &Vault, operation: i64) -> Result<Report> {
    let report = report(vault, operation, &[OperationState::Interrupted])?;
    stage::clean_up(vault, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)?;
    Ok(report)
}

/// The report of an import that is in one of these states.
pub(super) fn report(vault: &Vault, operation: i64, states: &[OperationState]) -> Result<Report> {
    let (about, _, report) = vault.catalog.operation(operation)?;
    if about.kind != OperationKind::Import || !states.contains(&about.state) {
        return Err(Error::Refused("this is not an import that can continue".into()));
    }
    report.map_or(Ok(Report::default()), from_json)
}
