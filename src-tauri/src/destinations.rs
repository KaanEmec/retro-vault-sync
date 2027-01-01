//! Where an export can go: drives, folders and the systems that the app has rules for.

use crate::error::{OtherLibrary, Result};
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
    /// `None` when several versions of the product fit and the person has to choose.
    pub target_id: Option<String>,
    pub product: String,
    pub name: String,
    pub version: Option<String>,
    pub evidence: Vec<String>,
    /// The other launchers in the folder, so that nobody takes it for this one's alone.
    pub others: Vec<OtherLibrary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTarget {
    pub id: String,
    pub name: String,
    pub product: String,
    pub product_name: String,
    pub runs_on: Vec<String>,
    /// The launcher finds artwork by itself, which works best with names of the game database.
    pub name_from_database: bool,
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
    let found = drive.as_ref().map(|_| {
        let found = detect::detect(&path);
        // One that the app can write is proposed before one that it only recognises, but one
        // in another folder doesn't make this folder its own.
        let root = found.first().map(|first| first.root.clone());
        detect::choose(found, |one| !one.targets.is_empty() && Some(&one.root) == root.as_ref())
    });
    // Folders and lists without a launcher leave the choice to the person.
    let found =
        found.filter(|(found, _)| !["folders", "gamelists"].contains(&found.product.as_str()));
    let unsupported = found.as_ref().filter(|(found, _)| found.targets.is_empty());
    let unsupported = unsupported.map(|(found, _)| {
        let is_ready_made = rules::all().iter().any(|t| t.never_into.contains(&found.product));
        if is_ready_made { "ready_made" } else { "unsupported" }
    });
    let detected = found.and_then(|(found, others)| {
        // The same signs can stand for several systems. This computer's own comes first.
        let targets: Vec<&Target> = found.targets.iter().filter_map(|id| rules::get(id)).collect();
        let runs_here = |t: &&&Target| t.runs_on.iter().any(|os| os == std::env::consts::OS);
        let target = targets.iter().find(runs_here).or(targets.first())?;
        // Versions for the same devices differ in what they read, so none is picked quietly.
        let is_open = targets.iter().filter(|other| other.runs_on == target.runs_on).count() > 1;
        Some(Detected {
            others: OtherLibrary::beside(&found.root, others),
            target_id: (!is_open).then(|| target.id.clone()),
            product: found.product,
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
        problem: problem.map(problem_name).or(unsupported),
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
        Problem::ReadyMade => "ready_made",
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
        name_from_database: target.roms.name_from_database,
        tried: target.tried.as_ref().map(|tried| Tried {
            version: tried.version.clone(),
            device: tried.device.clone(),
            date: tried.date.clone(),
        }),
    }
}
