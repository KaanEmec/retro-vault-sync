//! The folders that a launcher can have apart from its games, for the rows under the location.

use crate::destinations::problem_name;
use crate::error::Result;
use crate::state::App;
use engine::drive::drive_of;
use engine::export::check::Problem;
use engine::export::place::Part;
use engine::export::{choose, propose};
use formats::rules;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFolder {
    pub part: Part,
    pub path: Option<PathBuf>,
    pub is_apart: bool,
    pub free_bytes: Option<u64>,
    pub problem: Option<&'static str>,
}

/// Without `chosen` the launcher's own settings say where the folders are.
pub fn export_folders(
    app: &App,
    target_id: String,
    path: PathBuf,
    chosen: Option<BTreeMap<Part, PathBuf>>,
) -> Result<Vec<ExportFolder>> {
    let vault = app.vault()?;
    let target = rules::get(&target_id)
        .ok_or_else(|| engine::Error::Invalid(format!("there are no rules for {target_id:?}")))?;
    let chosen = chosen.map(|chosen| {
        chosen.into_iter().map(|(part, folder)| (part, choose(target, part, &folder))).collect()
    });
    let runs_here = target.runs_on.iter().any(|system| system == std::env::consts::OS);
    let home = std::env::home_dir().filter(|_| runs_here);
    let found = propose(&vault, target, &path, home.as_deref(), chosen.as_ref())?;
    let folder = |one: engine::export::Proposal| ExportFolder {
        part: one.part,
        is_apart: one.is_apart,
        free_bytes: one
            .folder
            .as_ref()
            .filter(|_| one.is_apart && one.problem != Some(Problem::Offline))
            .and_then(|folder| drive_of(folder).ok()?.space)
            .map(|space| space.free),
        path: one.folder,
        problem: one.problem.map(problem_name),
    };
    Ok(found.into_iter().map(folder).collect())
}
