//! What the catalog keeps about an import: how to continue it, and what it did.

use super::plan::{Choices, Saves};
use super::source::Request;
use super::stage;
use crate::catalog::operations::{OperationKind, OperationState};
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
    pub files_written: usize,
    pub bytes_written: u64,
    /// Files whose bytes were in the vault already.
    pub files_identical: usize,
    /// New questions for Needs attention.
    pub questions: usize,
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
    /// The last finished step. Continuing starts after it.
    pub(super) last: Option<String>,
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

/// What a stopped import was about: the plan that [`super::run`] stored. Read the source with
/// it again, then call `run` with the same operation.
pub fn journal(vault: &Vault, operation: i64) -> Result<(Request, Choices)> {
    from_json(vault.catalog.operation(operation)?.1)
}

fn from_json<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    let broken = |e| Error::Invalid(format!("the record of this import can't be read: {e}"));
    serde_json::from_value(value).map_err(broken)
}

/// Unfinished copies that [`discard`] removes.
#[derive(Debug, Clone, PartialEq, Serialize)]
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
    let report = stopped(vault, operation)?;
    stage::clean_up(vault, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)?;
    Ok(report)
}

/// The report of an import that can continue.
pub(super) fn stopped(vault: &Vault, operation: i64) -> Result<Report> {
    let (about, _, report) = vault.catalog.operation(operation)?;
    if about.kind != OperationKind::Import || about.state != OperationState::Interrupted {
        return Err(Error::Refused("this is not an import that was stopped".into()));
    }
    report.map_or(Ok(Report::default()), from_json)
}
