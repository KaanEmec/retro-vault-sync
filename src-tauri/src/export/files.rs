//! The files of an export under review, and those that the person must decide about.

use super::planned;
use crate::error::Result;
use crate::state::App;
use engine::export::{Answer, Plan, PlannedFile as EnginePlannedFile, Reason, Shown, State};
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
    /// Why it isn't written, or which files have to make room for it.
    pub reason: Option<String>,
    /// Of the file that an update replaces.
    pub bytes_before: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Names the file in an answer.
    pub path: String,
    /// What the person sees of it.
    pub place: String,
    pub title: Option<String>,
    pub vault_bytes: u64,
    pub destination_bytes: u64,
    /// Why the person is asked.
    pub reason: String,
    /// The file there, which a yes to replacing it has to name. `None` when it can't be replaced.
    pub shown: Option<Shown>,
    pub answer: Option<&'static str>,
}

pub fn planned_files(
    app: &App,
    plan_id: String,
    state: State,
    offset: usize,
    limit: usize,
) -> Result<PlannedFiles> {
    let (planned, at) = planned(app, &plan_id)?;
    let plan = &planned.together.plans[at];
    let row = |file: &EnginePlannedFile| PlannedFile {
        path: plan.places.shown(&file.path),
        state,
        bytes: file.size,
        title: title(plan, file),
        reason: file.reason.as_ref().map(Reason::text).or_else(|| file.moved()),
        bytes_before: (state == State::Updated).then(|| size_there(plan, file)).flatten(),
    };
    let files = plan.files.iter().filter(|file| file.state == state);
    Ok(PlannedFiles {
        total: plan.count(state),
        rows: files.skip(offset).take(limit).map(row).collect(),
    })
}

fn title(plan: &Plan, file: &EnginePlannedFile) -> Option<String> {
    Some(plan.games[file.game?].title.clone())
}

fn size_there(plan: &Plan, file: &EnginePlannedFile) -> Option<u64> {
    let there = plan.places.within(&file.path).ok()?.metadata();
    there.ok().map(|about| about.len())
}

pub fn conflicts(plan: &Plan) -> impl Iterator<Item = Conflict> {
    plan.files.iter().filter(|file| file.state == State::Conflicting).map(|file| Conflict {
        path: file.path.clone(),
        place: plan.places.shown(&file.path),
        title: title(plan, file),
        vault_bytes: file.size,
        destination_bytes: file.shown.as_ref().map_or(0, |shown| shown.size),
        reason: file.reason.as_ref().map(Reason::text).unwrap_or_default(),
        shown: file.shown.clone().filter(|_| !file.is_blocked()),
        answer: match plan.request.answers.get(&file.path) {
            Some(Answer::Keep) => Some("keep"),
            // A yes for another file doesn't count, and the person is asked again.
            Some(Answer::Replace { .. }) => plan.is_written(file).then_some("replace"),
            None => None,
        },
    })
}
