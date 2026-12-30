//! BIOS, firmware, settings, and files that the person points to.

use crate::error::Result;
use crate::state::{App, lock};
use engine::catalog::files::Affected;
use engine::catalog::operations::OperationKind;
use engine::import::Report;
use engine::locate::{self, Certainty, Match, Wanted};
use engine::system_files::{self as engine_files, Condition, Group, Row};
use engine::vault::Vault;
use formats::rules::{self, Target};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemFileRow {
    pub id: String,
    pub group: Group,
    pub name: String,
    pub system: Option<String>,
    pub used_by: String,
    pub condition: Condition,
    pub games: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemFileDetails {
    #[serde(flatten)]
    pub row: SystemFileRow,
    pub path: Option<String>,
    pub bytes: Option<u64>,
    pub uses: Vec<Requirement>,
    pub examples: Vec<GameRef>,
    /// For settings: names of the files that no import took, because they can hold a login.
    pub left_out: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Requirement {
    pub system: String,
    pub role: String,
    pub emulator: Option<String>,
    pub region: Option<String>,
    pub required: Option<bool>,
    pub consequence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameRef {
    pub id: i64,
    pub title: String,
    pub system: String,
}

/// `LocateMatch` of `types.ts`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocateMatch {
    pub target: Wanted,
    pub expected: String,
    pub path: PathBuf,
    pub bytes: u64,
    #[serde(rename = "match")]
    pub certainty: Certainty,
    pub reason: String,
    pub games: u64,
}

impl From<Row> for SystemFileRow {
    fn from(row: Row) -> SystemFileRow {
        SystemFileRow {
            id: row.id,
            group: row.group,
            name: row.name,
            system: row.system,
            used_by: row.used_by,
            condition: row.condition,
            games: row.games,
        }
    }
}

impl From<&Affected> for GameRef {
    fn from(game: &Affected) -> GameRef {
        GameRef { id: game.release, title: game.title.clone(), system: game.system.clone() }
    }
}

impl From<Match> for LocateMatch {
    fn from(found: Match) -> LocateMatch {
        LocateMatch {
            target: found.wanted,
            expected: found.expected,
            path: found.path,
            bytes: found.size,
            certainty: found.certainty,
            reason: found.reason,
            games: found.games,
        }
    }
}

/// Where the last export went. Its emulators decide which system files are missing. Before the
/// first export nobody can say that.
pub fn target(vault: &Vault) -> Result<Option<&'static Target>> {
    let operations = vault.catalog.operations()?;
    let Some(last) = operations.iter().find(|o| o.kind == OperationKind::Export) else {
        return Ok(None);
    };
    let (_, plan, _) = vault.catalog.operation(last.id)?;
    Ok(plan.pointer("/request/target").and_then(|id| rules::get(id.as_str()?)))
}

/// The same for locating a file: an export that is being reviewed comes first, because its
/// warnings ask for files too.
fn near_target(app: &App, vault: &Vault) -> Result<Option<&'static Target>> {
    let planned = lock(&app.planned).as_ref().and_then(|p| rules::get(&p.plan.target.id));
    planned.map_or_else(|| target(vault), |target| Ok(Some(target)))
}

pub fn of_system(vault: &Vault, system: &str) -> Result<Vec<SystemFileRow>> {
    let rows = engine_files::rows(vault, target(vault)?)?.into_iter();
    Ok(rows.filter(|row| row.system.as_deref() == Some(system)).map(SystemFileRow::from).collect())
}

pub fn system_files(app: &App) -> Result<Vec<SystemFileRow>> {
    app.read(|vault| {
        let rows = engine_files::rows(vault, target(vault)?)?;
        Ok(rows.into_iter().map(SystemFileRow::from).collect())
    })
}

pub fn system_file_details(app: &App, id: String) -> Result<SystemFileDetails> {
    app.read(|vault| {
        let details = engine_files::details(vault, target(vault)?, &id)?;
        let requirement = |need: engine_files::Requirement| Requirement {
            system: need.system,
            role: role(need.role).into(),
            emulator: need.emulator,
            region: need.region,
            required: need.required,
            consequence: need.consequence,
        };
        let left_out = match details.row.group {
            Group::Settings => logins(vault)?,
            _ => Vec::new(),
        };
        Ok(SystemFileDetails {
            row: details.row.into(),
            path: details.path,
            bytes: details.size,
            uses: details.uses.into_iter().map(requirement).collect(),
            examples: details.examples.iter().map(GameRef::from).collect(),
            left_out,
        })
    })
}

/// Settings that stayed at their sources, from the reports of all imports.
fn logins(vault: &Vault) -> Result<Vec<String>> {
    let mut names = BTreeSet::new();
    for operation in vault.catalog.operations()? {
        if operation.kind != OperationKind::Import {
            continue;
        }
        let (.., report) = vault.catalog.operation(operation.id)?;
        let report: Report =
            report.and_then(|r| serde_json::from_value(r).ok()).unwrap_or_default();
        let paths = report.notes.into_iter().filter(|note| note.code == "login");
        names.extend(
            paths.filter_map(|note| Some(note.path?.file_name()?.to_string_lossy().into_owned())),
        );
    }
    Ok(names.into_iter().collect())
}

fn role(group: Group) -> &'static str {
    match group {
        Group::Bios => "BIOS",
        Group::Firmware => "Firmware",
        Group::Support => "Support file",
        Group::Settings => "Settings",
    }
}

pub fn check_file(app: &App, target: Wanted, path: PathBuf) -> Result<LocateMatch> {
    let vault = app.vault()?;
    Ok(locate::check(&vault, near_target(app, &vault)?, &target, &path, &())?.into())
}

pub fn find_missing_files(app: &App, folder: PathBuf) -> Result<Vec<LocateMatch>> {
    let vault = app.vault()?;
    app.run_task("scan", |progress| {
        let found = locate::look_through(&vault, near_target(app, &vault)?, &folder, progress)?;
        Ok(found.into_iter().map(LocateMatch::from).collect())
    })
}

pub fn accept_files(app: &App, matches: Vec<LocateMatch>) -> Result<()> {
    let matches: Vec<Match> = matches
        .into_iter()
        .map(|found| Match {
            wanted: found.target,
            expected: found.expected,
            path: found.path,
            size: found.bytes,
            certainty: found.certainty,
            reason: found.reason,
            games: found.games,
        })
        .collect();
    app.change_files(|vault| Ok(locate::accept(vault, near_target(app, vault)?, &matches, &())?))
}
