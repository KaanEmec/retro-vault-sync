//! Where an export can go: drives, folders and the systems that the app has rules for.

use crate::error::Result;
use crate::names::place_name;
use crate::state::App;
use engine::drive::{self, drive_of};
use engine::export::check::{self, Problem};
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
        let targets: Vec<&Target> = found.targets.iter().filter_map(|id| rules::get(id)).collect();
        let runs_here = |t: &&&Target| t.runs_on.iter().any(|os| os == std::env::consts::OS);
        let target = targets.iter().find(runs_here).or(targets.first())?;
        // Versions for the same devices differ in what they read, so none is picked quietly.
        let is_open = targets.iter().filter(|other| other.runs_on == target.runs_on).count() > 1;
        Some(Detected {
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
