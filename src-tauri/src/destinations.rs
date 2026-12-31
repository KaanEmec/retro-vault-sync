//! Where an export can go: drives, folders and the systems that the app has rules for.

use crate::error::Result;
use crate::names::place_name;
use crate::state::App;
use engine::catalog::destinations::Rule;
use engine::drive::{self, drive_of};
use engine::export::check::{self, Problem};
use engine::export::destinations::{self, Card, Found};
use formats::detect;
use formats::rules::{self, Target};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub path: PathBuf,
    pub name: String,
    pub kind: &'static str,
    pub file_system: Option<String>,
    pub online: bool,
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub path: PathBuf,
    pub name: String,
    pub file_system: Option<String>,
    pub online: bool,
    pub free_bytes: Option<u64>,
    pub detected: Option<Detected>,
    pub problem: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub target_id: String,
    pub name: String,
    pub version: Option<String>,
    pub evidence: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTarget {
    pub id: String,
    pub name: String,
    pub product: String,
    pub product_name: String,
    pub runs_on: Vec<String>,
    pub tried: Option<Tried>,
}

#[derive(Debug, Serialize)]
pub struct Tried {
    pub version: String,
    pub device: String,
    pub date: String,
}

pub fn drives(_: &App) -> Result<Vec<Drive>> {
    let drives = drive::drives()?.into_iter();
    Ok(drives
        .map(|drive| Drive {
            kind: match (drive.network, drive.removable) {
                (true, _) => "network",
                (_, true) => "card",
                _ => "drive",
            },
            file_system: Some(drive.file_system).filter(|name| !name.is_empty()),
            online: drive.space.is_some(),
            free_bytes: drive.space.map(|space| space.free),
            name: drive.name,
            path: drive.mount,
        })
        .collect())
}

pub fn inspect_destination(app: &App, path: PathBuf) -> Result<Destination> {
    let vault = app.vault()?;
    let problem = check::problem(&vault, &path)?;
    let drive = match problem {
        Some(Problem::Offline) => None,
        _ => Some(drive_of(&path)?),
    };
    let found = match drive {
        Some(_) => detect::detect(&path).into_iter().find(|found| found.product != "folders"),
        None => None,
    };
    let is_unsupported = found.as_ref().is_some_and(|found| found.targets.is_empty());
    let detected = found.and_then(|found| {
        // The same signs can stand for several systems. This computer's own comes first.
        let runs_here = |id: &&String| {
            rules::get(id).is_some_and(|t| t.runs_on.iter().any(|os| os == std::env::consts::OS))
        };
        let target = found.targets.iter().find(runs_here).or(found.targets.first())?.clone();
        Some(Detected {
            target_id: target,
            name: found.name,
            version: found.version,
            evidence: found.evidence,
        })
    });
    Ok(Destination {
        name: place_name(&path),
        file_system: drive.as_ref().map(|drive| drive.file_system.clone()),
        online: drive.is_some(),
        free_bytes: drive.and_then(|drive| drive.space).map(|space| space.free),
        detected,
        problem: problem.map(problem_name).or(is_unsupported.then_some("unsupported")),
        path,
    })
}

pub fn problem_name(problem: Problem) -> &'static str {
    match problem {
        Problem::Offline => "offline",
        Problem::ReadOnly => "read_only",
        Problem::InVault => "in_vault",
        Problem::InSource => "in_source",
        Problem::Overlap => "overlap",
        Problem::OtherProgram => "other_program",
    }
}

/// What a folder is to the remembered destinations.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPlace {
    pub found: &'static str,
    /// The destination that it is, or looks like.
    pub destination_id: Option<i64>,
    pub name: Option<String>,
}

/// A remembered destination as Export shows it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remembered {
    pub id: i64,
    pub name: String,
    pub path: PathBuf,
    /// Target ids, in the order they are written.
    pub apps: Vec<String>,
    /// Consoles whose every game goes there.
    pub systems: Vec<String>,
    /// Games chosen one by one.
    pub single_games: usize,
    pub exported_at: String,
    /// `ready`, `away`, `no_record`, `other_mark`, `other_drive` or `no_mark`.
    pub card: &'static str,
    pub waiting: Waiting,
}

/// Counted from the vault alone.
#[derive(Debug, Serialize)]
pub struct Waiting {
    pub added: usize,
    pub gone: usize,
    pub changed: usize,
}

/// Every remembered destination, with what waits for it and whether its card is there. With a
/// handle of its own, because counting and a slow card must not hold up the window.
pub fn remembered_destinations(app: &App) -> Result<Vec<Remembered>> {
    let vault = app.vault()?;
    let one = |found: engine::catalog::destinations::Destination| -> Result<Remembered> {
        let waiting = vault.catalog.waiting(found.id)?;
        let systems = found.choice.rules.iter().filter_map(|rule| match rule {
            Rule::System { system } => Some(system.clone()),
            _ => None,
        });
        Ok(Remembered {
            card: match destinations::card(&vault, &found) {
                Card::Ready => "ready",
                Card::Away => "away",
                Card::NoRecord => "no_record",
                Card::OtherMark => "other_mark",
                Card::OtherDrive => "other_drive",
                Card::NoMark => "no_mark",
            },
            id: found.id,
            apps: found.apps.iter().map(|app| app.target.clone()).collect(),
            systems: systems.collect(),
            single_games: found.choice.added.len(),
            exported_at: found.exported_at,
            waiting: Waiting { added: waiting.added, gone: waiting.gone, changed: waiting.changed },
            name: found.name,
            path: found.root,
        })
    };
    vault.catalog.destinations()?.into_iter().map(one).collect()
}

/// Remembers the destination of an export in Activity. Returns its id.
pub fn remember_destination(app: &App, operation_id: i64, name: String) -> Result<i64> {
    // An export passes the mark of a remembered destination on as it writes.
    app.refuse_while_copying()?;
    app.change(|vault| Ok(destinations::remember_export(vault, operation_id, &name)?))
}

/// Which remembered destination a folder is, by the mark of the app's record there. Changes
/// nothing.
pub fn recognise_destination(app: &App, path: PathBuf) -> Result<KnownPlace> {
    app.read(|vault| {
        let (found, id) = match destinations::recognise(vault, &path)? {
            Found::New => ("new", None),
            Found::Remembered(id) => ("remembered", Some(id)),
            Found::Twin { of } => ("twin", Some(of)),
            Found::Copy { of } => ("copy", Some(of)),
            Found::SetUpAgain { of } => ("set_up_again", Some(of)),
        };
        let name = id.map(|id| vault.catalog.destination(id)).transpose()?.map(|found| found.name);
        Ok(KnownPlace { found, destination_id: id, name })
    })
}

/// The answer "This is the card": the remembered destination is at this folder from now on, and
/// takes the mark of the card there. Returns the folders of its apps that stayed where they
/// were, for the person to check.
pub fn move_destination_here(
    app: &App,
    destination_id: i64,
    path: PathBuf,
) -> Result<Vec<PathBuf>> {
    // An export passes the mark on as it writes.
    app.refuse_while_copying()?;
    app.change(|vault| Ok(destinations::move_here(vault, destination_id, &path)?))
}

/// The answer "This is the card" in the report of an export to the place of a remembered
/// destination: it takes the mark that this export wrote, whatever card is there now.
pub fn move_destination_to_export(app: &App, destination_id: i64, operation_id: i64) -> Result<()> {
    app.refuse_while_copying()?;
    app.change(|vault| Ok(destinations::move_to_export(vault, destination_id, operation_id)?))
}

/// How many remembered destinations have something waiting, counted from the vault alone, for
/// the header. Reads no card. With a handle of its own: in a large vault it takes long enough to
/// hold up the window otherwise.
pub fn destinations_waiting(app: &App) -> Result<usize> {
    Ok(app.vault()?.catalog.destinations_waiting()?)
}

/// Forgets a remembered destination. Nothing at its place changes, and Undo doesn't bring it
/// back. Refused while an update of it stopped and can go on.
pub fn forget_destination(app: &App, destination_id: i64) -> Result<()> {
    // An export passes the destination's mark on as it writes.
    app.refuse_while_copying()?;
    app.change(|vault| Ok(destinations::forget(vault, destination_id)?))
}

/// Adds the app of an export in Activity to the remembered destination at its place, such as
/// RetroArch beside ES-DE. Refused as `other_card` when the card there carries another mark.
pub fn add_destination_app(app: &App, destination_id: i64, operation_id: i64) -> Result<()> {
    app.refuse_while_copying()?;
    app.change(|vault| Ok(destinations::add_app(vault, destination_id, operation_id)?))
}

pub fn export_targets(_: &App) -> Result<Vec<ExportTarget>> {
    Ok(rules::all().iter().map(target).collect())
}

pub fn target(target: &Target) -> ExportTarget {
    ExportTarget {
        id: target.id.clone(),
        name: target.name.clone(),
        product: target.product.clone(),
        product_name: detect::product_name(&target.product).unwrap_or(&target.name).into(),
        runs_on: target.runs_on.clone(),
        tried: target.tried.as_ref().map(|tried| Tried {
            version: tried.version.clone(),
            device: tried.device.clone(),
            date: tried.date.clone(),
        }),
    }
}
