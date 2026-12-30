//! The files of an export under review, and those that the person must decide about.

use super::planned;
use crate::error::Result;
use crate::state::App;
use engine::export::{Answer, Plan, PlannedFile as EnginePlannedFile, Reason, State};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct PlannedFiles {
    pub total: usize,
    pub rows: Vec<PlannedFile>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFile {
    pub path: String,
    pub state: State,
    pub bytes: u64,
    pub title: Option<String>,
    pub reason: Option<String>,
    /// Of the file that an update replaces.
    pub bytes_before: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub path: String,
    pub title: Option<String>,
    pub vault_bytes: u64,
    pub destination_bytes: u64,
    pub answer: Option<Answer>,
}

pub fn planned_files(
    app: &App,
    plan_id: String,
    state: State,
    offset: usize,
    limit: usize,
) -> Result<PlannedFiles> {
    let planned = planned(app, &plan_id)?;
    let plan = &planned.plan;
    let row = |file: &EnginePlannedFile| PlannedFile {
        path: file.path.clone(),
        state,
        bytes: file.size,
        title: title(plan, file),
        reason: file.reason.as_ref().map(Reason::text),
        bytes_before: (state == State::Updated).then(|| size_there(plan, file)).flatten(),
    };
    let files = plan.files.iter().filter(|file| file.state == state);
    Ok(PlannedFiles {
        total: plan.count(state),
        rows: files.skip(offset).take(limit).map(row).collect(),
    })
}

pub fn is_written(plan: &Plan, file: &EnginePlannedFile) -> bool {
    let replaces = plan.request.answers.get(&file.path) == Some(&Answer::Replace);
    matches!(file.state, State::New | State::Updated)
        || (file.state == State::Conflicting && replaces)
}

fn title(plan: &Plan, file: &EnginePlannedFile) -> Option<String> {
    Some(plan.games[file.game?].title.clone())
}

fn size_there(plan: &Plan, file: &EnginePlannedFile) -> Option<u64> {
    let there = std::fs::metadata(plan.request.root.join(&file.path));
    there.ok().map(|about| about.len())
}

pub fn conflicts(plan: &Plan) -> impl Iterator<Item = Conflict> {
    plan.files.iter().filter(|file| file.state == State::Conflicting).map(|file| Conflict {
        path: file.path.clone(),
        title: title(plan, file),
        vault_bytes: file.size,
        destination_bytes: size_there(plan, file).unwrap_or_default(),
        answer: plan.request.answers.get(&file.path).copied(),
    })
}
