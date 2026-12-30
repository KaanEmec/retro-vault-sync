//! BIOS, firmware, settings, and files that the person points to.

use crate::error::Result;
use crate::state::App;
use engine::catalog::files::Affected;
use engine::catalog::operations::OperationKind;
use engine::import::Report;
use engine::locate::{self, Match, Wanted};
use engine::system_files::{self as engine_files, Condition, Group, Row};
use engine::vault::Vault;
use formats::rules::{self, Target};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemFileRow {
    pub id: String,
    pub group: Group,
    pub name: String,
    pub systems: Vec<String>,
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
    pub emulator: Option<String>,
    pub region: Option<String>,
    pub names: Vec<String>,
    pub required: Option<bool>,
    pub consequence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameRef {
    pub id: i64,
    pub title: String,
    pub system: String,
}

impl From<Row> for SystemFileRow {
    fn from(row: Row) -> SystemFileRow {
        SystemFileRow {
            id: row.id,
            group: row.group,
            name: row.name,
            systems: row.systems,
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

/// Where the last export went. Its emulators decide which system files are missing. Before the
/// first export nobody can say that.
pub fn target(vault: &Vault) -> Result<Option<&'static Target>> {
    Ok(vault.catalog.last_export_target()?.and_then(|id| rules::get(&id)))
}

/// The target of an export that is under review and asks for the file, or else the last one.
fn near_target(vault: &Vault, under_review: Option<String>) -> Result<Option<&'static Target>> {
    under_review.map_or_else(|| target(vault), |id| Ok(rules::get(&id)))
}

pub fn of_system(vault: &Vault, system: &str) -> Result<Vec<SystemFileRow>> {
    let rows = engine_files::rows(vault, target(vault)?)?.into_iter();
    let serves = |row: &Row| row.systems.iter().any(|id| id == system);
    Ok(rows.filter(serves).map(SystemFileRow::from).collect())
}

pub fn system_files(app: &App, export_target: Option<String>) -> Result<Vec<SystemFileRow>> {
    app.read(|vault| {
        let rows = engine_files::rows(vault, near_target(vault, export_target)?)?;
        Ok(rows.into_iter().map(SystemFileRow::from).collect())
    })
}

pub fn system_file_details(
    app: &App,
    id: String,
    export_target: Option<String>,
) -> Result<SystemFileDetails> {
    app.read(|vault| {
        let details = engine_files::details(vault, near_target(vault, export_target)?, &id)?;
        let requirement = |need: engine_files::Requirement| Requirement {
            system: need.system,
            emulator: need.emulator,
            region: need.region,
            names: need.names,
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

pub fn system_file_games(
    app: &App,
    id: String,
    export_target: Option<String>,
) -> Result<Vec<GameRef>> {
    app.read(|vault| {
        let games = engine_files::games(vault, near_target(vault, export_target)?, &id)?;
        Ok(games.iter().map(GameRef::from).collect())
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

pub fn check_file(
    app: &App,
    target: Wanted,
    path: PathBuf,
    export_target: Option<String>,
) -> Result<Match> {
    let vault = app.vault()?;
    Ok(locate::check(&vault, near_target(&vault, export_target)?, &target, &path, &())?)
}

pub fn find_missing_files(
    app: &App,
    folder: PathBuf,
    export_target: Option<String>,
) -> Result<Vec<Match>> {
    let vault = app.vault()?;
    let target = near_target(&vault, export_target)?;
    app.run_task("scan", |progress| Ok(locate::look_through(&vault, target, &folder, progress)?))
}

pub fn accept_files(app: &App, matches: Vec<Match>, export_target: Option<String>) -> Result<()> {
    app.change_files(|vault| {
        Ok(locate::accept(vault, near_target(vault, export_target)?, &matches, &())?)
    })
}
