//! What an import or export did, on the screen and as a text file.

use crate::error::Result;
use crate::export::{ExportRequest, Loss, choices, losses};
use crate::operations::{self, Operation};
use crate::state::App;
use engine::catalog::operations::OperationKind;
use engine::error::IoPath;
use engine::export::Request;
use engine::export::place::Part;
use engine::export::report::{Item, Report as ExportReport};
use engine::import::plan::Saves;
use engine::import::{self, Report as ImportReport};
use engine::vault::Vault;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// What the person has to know about an export before anything else.
    pub first_line: Option<String>,
    pub operation: Operation,
    pub root: PathBuf,
    /// Parts of an export that have a folder of their own.
    pub folders: BTreeMap<Part, PathBuf>,
    pub games_added: usize,
    pub files_written: usize,
    pub files_identical: usize,
    pub files_updated: usize,
    pub skipped: Vec<ReportItem>,
    pub renamed: Vec<ReportItem>,
    pub failed: Vec<ReportItem>,
    pub losses: Vec<Loss>,
    pub saves: Option<Saves>,
    pub steps: Vec<String>,
    pub help: Vec<String>,
    /// What an export was about, to do the same again.
    pub request: Option<ExportRequest>,
    /// The remembered destination that an export updated.
    pub updated: Option<i64>,
    /// Of an import: games of the vault that got media or details, details filled in, details
    /// and pictures replaced, and questions that wait in Needs attention.
    pub games_updated: usize,
    pub filled_details: usize,
    pub replaced: usize,
    pub later: usize,
    /// Artwork that found its game in the vault, and artwork whose game isn't there and that
    /// stayed at the source.
    pub artwork_linked: usize,
    pub artwork_left_out: usize,
    /// `possible` until the next import starts, or `undone`.
    pub undo: Option<&'static str>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ReportItem {
    pub name: String,
    pub detail: String,
}

fn item(name: impl Into<String>, detail: impl Into<String>) -> ReportItem {
    ReportItem { name: name.into(), detail: detail.into() }
}

pub fn report(app: &App, operation_id: i64) -> Result<Report> {
    let vault = app.vault()?;
    let operation = operations::find(app, &vault, operation_id)?;
    match operation.kind {
        OperationKind::Import => of_import(&vault, operation),
        OperationKind::Export => of_export(&vault, operation),
    }
}

/// Of a copy that did nothing yet.
fn empty(operation: Operation, root: PathBuf) -> Report {
    Report {
        first_line: None,
        operation,
        root,
        folders: BTreeMap::new(),
        games_added: 0,
        files_written: 0,
        files_identical: 0,
        files_updated: 0,
        skipped: Vec::new(),
        renamed: Vec::new(),
        failed: Vec::new(),
        losses: Vec::new(),
        saves: None,
        steps: Vec::new(),
        help: Vec::new(),
        request: None,
        updated: None,
        games_updated: 0,
        filled_details: 0,
        replaced: 0,
        later: 0,
        artwork_linked: 0,
        artwork_left_out: 0,
        undo: None,
    }
}

fn of_import(vault: &Vault, operation: Operation) -> Result<Report> {
    let (stored, _, report) = vault.catalog.operation(operation.id)?;
    // There is none before the first game came in.
    let done: ImportReport =
        report.and_then(|report| serde_json::from_value(report).ok()).unwrap_or_default();
    let items = |items: Vec<import::journal::ReportItem>| {
        items.into_iter().map(|one| item(one.name, one.detail)).collect()
    };
    let notes = done.notes.into_iter().map(|note| {
        let name = note.path.as_deref().unwrap_or(stored.place.as_ref()).to_string_lossy();
        item(name, note.text)
    });
    let restored = done.restored.into_iter().map(|one| {
        let place = one.detail;
        let bin = "If it was changed, that version is in the bin.";
        item(one.name, format!("This file was missing or changed. It is back at {place}. {bin}"))
    });
    let root =
        import::journal(vault, stored.id).map_or(PathBuf::from(&stored.place), |(r, _)| r.chosen);
    let undo = match import::was_undone(vault, stored.id)? {
        true => Some("undone"),
        false => import::can_undo(vault, stored.id)?.then_some("possible"),
    };
    Ok(Report {
        games_updated: done.games_updated,
        filled_details: done.filled_details,
        replaced: done.replaced,
        later: done.questions,
        artwork_linked: done.artwork_linked,
        artwork_left_out: done.artwork_left_out,
        undo,
        games_added: done.games_added,
        files_written: done.files_written,
        files_identical: done.files_identical,
        skipped: restored.chain(notes).collect(),
        renamed: items(done.renamed),
        failed: items(done.failed),
        saves: done.saves,
        ..empty(operation, root)
    })
}

fn of_export(vault: &Vault, operation: Operation) -> Result<Report> {
    let (stored, plan, _) = vault.catalog.operation(operation.id)?;
    let request: Option<Request> =
        plan.get("request").and_then(|r| serde_json::from_value(r.clone()).ok());
    let updated = request.as_ref().and_then(|one| one.update.as_ref()).map(|one| one.destination);
    let request = request.map(choices);
    let root = request.as_ref().map_or(PathBuf::from(&stored.place), |one| one.path.clone());
    let Some(done) = ExportReport::open(&vault.catalog, operation.id)? else {
        return Ok(Report { request, updated, ..empty(operation, root) });
    };
    let items = |items: Vec<Item>| {
        let one = |one: Item| item(one.title.or(one.path).unwrap_or_default(), one.reason.text());
        items.into_iter().map(one)
    };
    let report = empty(operation, root);
    Ok(Report {
        first_line: done.first_line(),
        folders: done.folders,
        games_added: done.games_added,
        files_written: done.files_written,
        files_identical: done.files_identical,
        files_updated: done.files_updated,
        losses: losses(&done.losses, 0),
        skipped: items(done.skipped)
            .chain(done.notes.into_iter().map(|(path, text)| item(path, text)))
            .collect(),
        renamed: done.renamed.into_iter().map(|one| item(one.from, one.to)).collect(),
        failed: items(done.failed).collect(),
        saves: None,
        steps: done.steps,
        help: done.help,
        request,
        updated,
        ..report
    })
}

/// The path comes from the system's own dialog.
pub fn save_report(app: &App, operation_id: i64, path: PathBuf, anonymous: bool) -> Result<()> {
    let report = report(app, operation_id)?;
    let mut text = match anonymous {
        true => without_names(&app.vault()?, &report)?,
        false => with_names(&report),
    };
    text.push('\n');
    Ok(fs::write(&path, text).at(&path)?)
}

fn header(report: &Report) -> Vec<String> {
    let operation = &report.operation;
    let mut lines: Vec<String> = report.first_line.iter().cloned().collect();
    lines.extend([
        format!("Retro Vault Sync {}, {}", engine::VERSION, std::env::consts::OS),
        format!("{} ({}): {}", operation.kind, operation.product_name, operation.state),
        format!("Started: {}", operation.started_at),
    ]);
    lines.extend(operation.ended_at.as_ref().map(|time| format!("Ended: {time}")));
    lines
}

fn counts(report: &Report) -> Vec<String> {
    let mut lines = vec![
        format!("New games: {}", report.games_added),
        format!("Files written: {}", report.files_written),
        format!("Files updated: {}", report.files_updated),
        format!("Files already there: {}", report.files_identical),
        format!("Skipped or noted: {}", report.skipped.len()),
        format!("Renamed: {}", report.renamed.len()),
        format!("Failed: {}", report.failed.len()),
    ];
    for (files, what) in [
        (report.artwork_linked, "Artwork that found its game"),
        (report.artwork_left_out, "Artwork without a game left there"),
    ] {
        lines.extend((files > 0).then(|| format!("{what}: {files}")));
    }
    let saves = report.saves.as_ref();
    lines.extend(saves.map(|saves| format!("Saved games found: {}", saves.files)));
    lines.extend(saves.map(|saves| format!("Saved games in the vault: {}", saves.in_vault)));
    lines.extend(saves.map(|saves| format!("Save states left there: {}", saves.states_left)));
    let left_out = saves.map(|saves| saves.left_out.len()).filter(|places| *places > 0);
    lines.extend(left_out.map(|places| format!("Places with other saves left there: {places}")));
    lines
}

/// Counts only. A reason can hold a name as well, so an import has none here.
fn without_names(vault: &Vault, report: &Report) -> Result<String> {
    let mut lines = header(report);
    match ExportReport::open(&vault.catalog, report.operation.id) {
        Ok(Some(done)) if report.operation.kind == OperationKind::Export => {
            lines.push(done.without_names());
        }
        _ => lines.extend(counts(report)),
    }
    Ok(lines.join("\n"))
}

fn with_names(report: &Report) -> String {
    let mut lines = header(report);
    lines.push(format!("Folder: {}", report.root.display()));
    let apart = report.folders.iter();
    lines.extend(
        apart.map(|(part, folder)| format!("Folder of the {}: {}", part.noun(), folder.display())),
    );
    lines.extend(counts(report));
    if let Some(saves) = &report.saves {
        lines.push(format!("Saved games: {}", saves.place.display()));
        lines.extend(saves.left_out.iter().map(|place| format!("Not copied from: {place}")));
    }
    for (title, items) in [
        ("Failed", &report.failed),
        ("Skipped or noted", &report.skipped),
        ("Renamed", &report.renamed),
    ] {
        if !items.is_empty() {
            lines.push(format!("\n{title}"));
            lines.extend(items.iter().map(|item| format!("- {}: {}", item.name, item.detail)));
        }
    }
    for (title, texts) in
        [("What to do now", &report.steps), ("Games not showing up?", &report.help)]
    {
        if !texts.is_empty() {
            lines.push(format!("\n{title}"));
            lines.extend(texts.iter().map(|text| format!("- {text}")));
        }
    }
    lines.join("\n")
}
