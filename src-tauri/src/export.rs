//! Reviewing an export and starting it.

pub mod covers;
mod request;

pub use request::choices;

use crate::arcade::ArcadeList;
use crate::destinations::{ExportTarget, target};
use crate::error::{ApiError, Result, refused};
use crate::library::system;
use crate::names::file_name;
use crate::operations::{self, Copy, DiscardPreview, Operation};
use crate::state::{App, lock};
use crate::system_files::GameRef;
use engine::Error;
use engine::catalog::search::SystemTotal;
use engine::export::place;
use engine::export::plan;
use engine::export::report::{Loss as EngineLoss, LossKind};
use engine::export::warnings::{Cause, Warning};
use engine::export::write::{self, Leftover};
use engine::export::{
    self as engine_export, Answer, Plan, PlannedGame, Reason, Scope, State, What,
};
use engine::locate::Wanted;
use engine::system_files::{self, Condition, Row};
use engine::vault::Vault;
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const EXAMPLES: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub path: PathBuf,
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_root: Option<String>,
    pub scope: Scope,
    pub media: Vec<MediaType>,
    pub answers: Vec<ConflictAnswer>,
    pub accepted_risks: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictAnswer {
    pub path: String,
    pub action: Answer,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    pub id: String,
    pub request: ExportRequest,
    pub outcome: &'static str,
    pub blockers: Vec<Blocker>,
    pub notices: Vec<String>,
    pub target: ExportTarget,
    pub games: usize,
    pub new_games: usize,
    pub excluded_games: usize,
    pub bytes: u64,
    pub free_bytes: u64,
    pub systems: Vec<ExportSystem>,
    pub media: Vec<ExportMedia>,
    pub system_files: Vec<String>,
    pub losses: Vec<Loss>,
    pub warnings: Vec<ExportWarning>,
    pub files: BTreeMap<&'static str, usize>,
    pub conflicts: Vec<Conflict>,
    pub covers: covers::Covers,
    pub not_known: Vec<NotKnown>,
    /// `None` when no arcade game is chosen.
    pub arcade_list: Option<ArcadeList>,
}

/// What no source settles, so it is no warning.
#[derive(Debug, Serialize)]
pub struct NotKnown {
    pub text: String,
    pub games: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "cause", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Blocker {
    NothingChosen,
    Space { missing_bytes: u64 },
    FileTooLarge { name: String },
    ProgramOpen { name: String },
    Conflicts { files: usize },
    Risk { id: String },
    DeviceRoot { example: String },
    OtherFolder { text: String },
    Busy,
}

#[derive(Debug, Serialize)]
pub struct ExportSystem {
    pub system: String,
    pub folder: Option<String>,
    pub chosen: usize,
    pub total: u64,
    pub bytes: u64,
    pub unsupported: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ExportMedia {
    pub kind: MediaType,
    pub files: usize,
    pub bytes: u64,
    pub supported: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loss {
    pub kind: &'static str,
    pub field: Option<Field>,
    pub media_kind: Option<MediaType>,
    pub games: usize,
    pub example: Option<engine_export::report::Example>,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportWarning {
    pub id: String,
    pub cause: &'static str,
    pub text: String,
    pub games: usize,
    pub examples: Vec<GameRef>,
    pub locate: Option<Wanted>,
    pub needs_answer: bool,
}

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
    /// Why it can't be replaced.
    pub blocked: Option<String>,
    pub answer: Option<Answer>,
}

/// The export under review.
pub struct Planned {
    id: String,
    pub plan: Plan,
    blockers: Vec<Blocker>,
    /// State of the library that the plan was made for.
    changes: u64,
}

/// Games and bytes that are chosen, before a plan says what really has to be copied.
#[derive(Debug, PartialEq, Serialize)]
pub struct ExportTotal {
    pub games: u64,
    pub bytes: u64,
}

pub fn export_total(app: &App, request: ExportRequest) -> Result<ExportTotal> {
    let request = request::engine_request(&request, None);
    let (games, bytes) = app.read(|vault| Ok(plan::total(&vault.catalog, &request)?))?;
    Ok(ExportTotal { games, bytes })
}

pub fn plan_export(app: &App, request: ExportRequest) -> Result<ExportPlan> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let vault = app.vault()?;
    let changes = app.changes.load(Ordering::Relaxed);
    let (plan, arcade_list) = request::make_plan(app, &vault, &request)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let blockers = blockers(app, &plan, &request.accepted_risks);
    let rows = system_files::rows(&vault, Some(&plan.target))?;
    let warnings: Vec<ExportWarning> =
        plan.checks.warnings.iter().map(|found| warning(&plan, found, &rows)).collect();
    let conflicts: Vec<Conflict> = conflicts(&plan).collect();
    let answer = ExportPlan {
        id: id.clone(),
        outcome: if !blockers.is_empty() {
            "blocked"
        } else if plan.is_up_to_date() {
            "up_to_date"
        } else if warnings.is_empty() && plan.losses.is_empty() {
            "ready"
        } else {
            "warnings"
        },
        blockers: blockers.clone(),
        notices: notices(&plan),
        target: target(&plan.target),
        games: plan.included().count(),
        new_games: plan.included().filter(|game| game.is_new).count(),
        excluded_games: plan.games.iter().filter(|game| game.excluded.is_some()).count(),
        bytes: plan.size(|file| plan.is_written(file)),
        free_bytes: plan.space.free,
        systems: systems(&plan, vault.catalog.totals()?),
        media: media(&plan),
        system_files: plan
            .files
            .iter()
            .filter(|file| file.what == What::SystemFile && file.state != State::Excluded)
            .map(|file| file_name(&file.path).into())
            .collect(),
        losses: losses(
            &plan.losses,
            plan.files.iter().filter(|f| f.renamed_from.is_some()).count(),
        ),
        warnings,
        covers: covers::covers(&vault, &plan)?,
        not_known: plan
            .checks
            .not_known
            .iter()
            .map(|one| NotKnown { text: one.text.clone(), games: one.games.len() })
            .collect(),
        arcade_list: plan.games.iter().any(|game| has_sets(&game.system)).then_some(arcade_list),
        files: State::ALL.iter().map(|state| (state.as_str(), plan.count(*state))).collect(),
        conflicts,
        request,
    };
    *lock(&app.planned) = Some(Arc::new(Planned { id, plan, blockers, changes }));
    Ok(answer)
}

fn blockers(app: &App, plan: &Plan, accepted: &[String]) -> Vec<Blocker> {
    let mut blockers: Vec<Blocker> = plan
        .blockers
        .iter()
        .map(|blocker| match blocker {
            engine_export::Blocker::NothingChosen => Blocker::NothingChosen,
            engine_export::Blocker::Space { missing } => Blocker::Space { missing_bytes: *missing },
            engine_export::Blocker::ProgramOpen { name } => {
                Blocker::ProgramOpen { name: name.clone() }
            }
            engine_export::Blocker::DeviceRoot { example } => {
                Blocker::DeviceRoot { example: example.to_string() }
            }
            engine_export::Blocker::OtherFolder { text } => {
                Blocker::OtherFolder { text: text.clone() }
            }
        })
        .collect();
    let is_too_large = |game: &&PlannedGame| game.excluded == Some(Reason::TooLarge);
    let too_large = plan.games.iter().filter(is_too_large);
    blockers.extend(too_large.map(|game| Blocker::FileTooLarge { name: game.title.clone() }));
    let files = conflicts(plan).filter(|conflict| conflict.answer.is_none()).count();
    if files > 0 {
        blockers.push(Blocker::Conflicts { files });
    }
    let risks = plan.checks.warnings.iter().filter(|warning| needs_answer(warning));
    let open = risks.map(Warning::id).filter(|id| !accepted.contains(id));
    blockers.extend(open.map(|id| Blocker::Risk { id }));
    if app.is_copying() {
        blockers.push(Blocker::Busy);
    }
    blockers
}

/// The games are left out in any case when there is no folder for their console.
fn needs_answer(warning: &Warning) -> bool {
    warning.cause != Cause::Console
}

/// What only the person can do comes first, such as closing the launcher on a handheld.
fn notices(plan: &Plan) -> Vec<String> {
    let mut notices = plan.target.before.clone();
    for notice in plan.notices.iter().map(place::Notice::text) {
        if !notices.contains(&notice) {
            notices.push(notice);
        }
    }
    notices
}

fn title(plan: &Plan, file: &engine_export::PlannedFile) -> Option<String> {
    Some(plan.games[file.game?].title.clone())
}

fn size_there(plan: &Plan, file: &engine_export::PlannedFile) -> Option<u64> {
    let there = std::fs::metadata(plan.request.root.join(&file.path));
    there.ok().map(|about| about.len())
}

fn conflicts(plan: &Plan) -> impl Iterator<Item = Conflict> {
    plan.files.iter().filter(|file| file.state == State::Conflicting).map(|file| Conflict {
        path: file.path.clone(),
        title: title(plan, file),
        vault_bytes: file.size,
        destination_bytes: size_there(plan, file).unwrap_or_default(),
        blocked: file.reason.as_ref().filter(|_| file.is_blocked()).map(Reason::text),
        answer: plan.request.answers.get(&file.path).copied(),
    })
}

/// Every console of the vault, because the person ticks them here.
fn systems(plan: &Plan, totals: Vec<SystemTotal>) -> Vec<ExportSystem> {
    let mut chosen: HashMap<&str, (usize, u64)> = HashMap::new();
    // One planned game says which folder its console has at the destination.
    let mut planned: HashMap<&str, &PlannedGame> = HashMap::new();
    for game in plan.games.iter().filter(|game| !game.needed) {
        chosen.entry(&game.system).or_default().0 += 1;
        planned.entry(&game.system).or_insert(game);
    }
    for file in plan.files.iter().filter(|file| file.state != State::Excluded) {
        if let Some(game) = file.game {
            chosen.entry(&plan.games[game].system).or_default().1 += file.size;
        }
    }
    let folders = systems::folders(&plan.target.folders);
    let mut all: Vec<ExportSystem> = totals
        .into_iter()
        .map(|total| {
            let folder = folders.and_then(|folders| folders.for_system(&total.system));
            let (chosen, bytes) = chosen.get(total.system.as_str()).copied().unwrap_or_default();
            let planned = planned.get(total.system.as_str());
            let there = planned.and_then(|game| game.folder.clone());
            let not_set_up = planned.is_some_and(|game| game.excluded == Some(Reason::NotSetUp));
            ExportSystem {
                folder: there.or_else(|| folder.map(|folder| folder.name.to_string())),
                chosen,
                total: total.games,
                bytes,
                unsupported: match folder {
                    None => Some(Reason::NoConsole.text()),
                    Some(_) => not_set_up.then(|| Reason::NotSetUp.text()),
                },
                system: total.system,
            }
        })
        .collect();
    all.sort_by_cached_key(|one| system(&one.system).name.to_lowercase());
    all
}

/// What would be copied of each kind, also of those that are left out this time.
fn media(plan: &Plan) -> Vec<ExportMedia> {
    let lost = |kind| {
        let mut losses = plan.losses.iter();
        losses.find(|loss| loss.kind == LossKind::Media && loss.media == Some(kind))
    };
    let of_kind = |kind: MediaType| {
        let is_open = |file: &&engine_export::PlannedFile| {
            file.what == What::Media(kind)
                && (plan.is_written(file) || file.reason == Some(Reason::LeftOut))
        };
        let (files, bytes) = plan
            .files
            .iter()
            .filter(is_open)
            .fold((0, 0), |(files, bytes), file| (files + 1, bytes + file.size));
        let supported = plan.target.media.iter().any(|slot| slot.from.contains(&kind));
        let files = if supported { files } else { lost(kind).map_or(0, |loss| loss.games) };
        ExportMedia { kind, files, bytes, supported }
    };
    let all = MediaType::ALL.iter().map(|kind| of_kind(*kind));
    all.filter(|media| media.files > 0).collect()
}

pub fn losses(found: &[EngineLoss], renamed: usize) -> Vec<Loss> {
    let loss = |loss: &EngineLoss| Loss {
        kind: match loss.kind {
            LossKind::Edit => "edit",
            LossKind::Field => "field",
            LossKind::Media => "media",
            LossKind::Alternate => "alternate",
            LossKind::Changed => "changed",
            LossKind::Unknown => "unknown",
        },
        field: loss.field,
        media_kind: loss.media,
        games: loss.games,
        example: loss.example.clone(),
        detail: loss.detail.clone(),
    };
    let renamed = (renamed > 0).then_some(Loss {
        kind: "renamed",
        field: None,
        media_kind: None,
        games: renamed,
        example: None,
        detail: None,
    });
    found.iter().map(loss).chain(renamed).collect()
}

fn warning(plan: &Plan, warning: &Warning, rows: &[Row]) -> ExportWarning {
    let games: HashMap<i64, &PlannedGame> =
        plan.games.iter().map(|game| (game.release, game)).collect();
    let examples = warning.games.iter().filter_map(|id| games.get(id)).take(EXAMPLES);
    // The row of the missing file, which `locate` understands.
    let row = warning.file.as_ref().and_then(|file| {
        rows.iter().find(|row| {
            // The warning names every file that would do, and the row the first of them.
            let is_gone = matches!(row.condition, Condition::Missing | Condition::Changed);
            (is_gone || !row.id.starts_with("file:"))
                && file.split(" or ").any(|name| name == row.name)
                && row.system.as_deref() == Some(&warning.system)
        })
    });
    ExportWarning {
        id: warning.id(),
        cause: match warning.cause {
            Cause::Console => "excluded",
            cause => cause.as_str(),
        },
        text: warning.text.clone(),
        games: warning.games.len(),
        examples: examples
            .map(|game| GameRef {
                id: game.release,
                title: game.title.clone(),
                system: game.system.clone(),
            })
            .collect(),
        locate: row.map(|row| Wanted::SystemFile { id: row.id.clone() }),
        needs_answer: needs_answer(warning),
    }
}

fn planned(app: &App, id: &str) -> Result<Arc<Planned>> {
    let planned = lock(&app.planned).clone().filter(|planned| planned.id == id);
    planned.ok_or_else(|| ApiError::new("invalid", "This plan is no longer open."))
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
    let row = |file: &engine_export::PlannedFile| PlannedFile {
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

pub fn warning_games(app: &App, plan_id: String, warning_id: String) -> Result<Vec<i64>> {
    let planned = planned(app, &plan_id)?;
    let warning = planned.plan.checks.warnings.iter().find(|one| one.id() == warning_id);
    let warning = warning.ok_or_else(|| ApiError::new("invalid", "This warning is gone."))?;
    Ok(warning.games.clone())
}

pub fn start_export(app: &Arc<App>, plan_id: String) -> Result<Operation> {
    let planned = planned(app, &plan_id)?;
    if app.changes.load(Ordering::Relaxed) != planned.changes {
        return Err(refused("The library changed. Review the export again."));
    }
    // A copy may have ended since.
    if planned.blockers.iter().any(|blocker| *blocker != Blocker::Busy) {
        return Err(refused("The export isn't ready yet."));
    }
    let games = planned.plan.included().count() as u64;
    operations::start(app, None, move |vault, copy: &Copy| {
        copy.expect_games(games);
        write::write(vault, planned.plan.clone(), copy)?;
        Ok(())
    })
}

pub fn resume(app: &Arc<App>, operation: i64) -> Result<Operation> {
    operations::start(app, Some(operation), move |vault, copy: &Copy| {
        write::resume(vault, operation, copy)?;
        Ok(())
    })
}

pub fn unfinished(vault: &Vault, operation: i64) -> Result<DiscardPreview> {
    let nothing = DiscardPreview { files: 0, bytes: 0, places: Vec::new(), offline: false };
    Ok(match write::unfinished(vault, operation)? {
        Leftover::Nothing => nothing,
        Leftover::Copy { path, size } => {
            let places = path.parent().map(Path::to_path_buf).into_iter().collect();
            DiscardPreview { files: 1, bytes: size, places, ..nothing }
        }
        Leftover::Away(root) => DiscardPreview { places: vec![root], offline: true, ..nothing },
    })
}

pub fn discard(vault: &Vault, operation: i64) -> Result<()> {
    write::discard(vault, operation).map_err(Error::into)
}
