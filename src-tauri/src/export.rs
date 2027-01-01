//! Reviewing an export and starting it.

pub mod covers;
mod files;
mod folders;
mod request;

pub use files::{PlannedFiles, planned_files};
pub use folders::{ExportFolder, export_folders};
pub use request::choices;

use self::files::{Conflict, conflicts};
use crate::arcade::ArcadeList;
use crate::destinations::{ExportTarget, target};
use crate::error::{ApiError, Result, refused};
use crate::library::system;
use crate::operations::{self, Copy, DiscardPreview, Operation};
use crate::saves::{self, SavesBackup};
use crate::state::{App, lock};
use crate::system_files::GameRef;
use engine::Error;
use engine::catalog::game_lists::GameList;
use engine::catalog::operations::Reached;
use engine::catalog::search::SystemTotal;
use engine::export::apps::{self, Together};
use engine::export::changes_back::{self, Brought};
use engine::export::journal::{self, Leftover};
use engine::export::place;
use engine::export::plan;
use engine::export::report::{Loss as EngineLoss, LossKind};
use engine::export::saves as export_saves;
use engine::export::update;
use engine::export::warnings::{Cause, Warning};
use engine::export::write;
use engine::export::{
    self as engine_export, Answer, Plan, PlannedGame, Reason, Scope, State, Update, What,
};
use engine::locate::Wanted;
use engine::system_files::{self, Condition, Row};
use engine::vault::Vault;
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use formats::paths::file_name;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

const EXAMPLES: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub path: PathBuf,
    pub target_id: String,
    /// Parts of the library that go to a folder of their own.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<place::Part, PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch_command: Option<String>,
    pub scope: Scope,
    pub media: Vec<MediaType>,
    #[serde(default)]
    pub database_names: bool,
    pub answers: Vec<ConflictAnswer>,
    pub accepted_risks: Vec<String>,
    /// When the export updates a remembered destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<Update>,
    /// The person's game lists that go along, by id.
    #[serde(default)]
    pub game_lists: Vec<i64>,
    /// A yes to switching them on in the launcher's settings.
    #[serde(default)]
    pub switch_on_lists: bool,
    /// The other apps at the destination, planned together with this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<ExportRequest>,
}

impl ExportRequest {
    /// This app's request and those of the others, in order.
    fn all(&self) -> Vec<ExportRequest> {
        let first = ExportRequest { apps: Vec::new(), ..self.clone() };
        std::iter::once(first).chain(self.apps.iter().cloned()).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictAnswer {
    pub path: String,
    #[serde(flatten)]
    pub answer: Answer,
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
    pub drives: Vec<ExportDrive>,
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
    /// What changed since the last export to a remembered destination.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<ExportUpdate>,
    /// Every game list of the vault, and what the chosen ones will be at the destination.
    pub game_lists: Vec<ExportList>,
    /// The launcher's settings file, when it doesn't show some of the chosen lists yet.
    pub switch: Option<ExportSwitch>,
    /// The reviews of the other apps at the destination, which are written after this one, in
    /// this order. `request.apps` has their requests.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<ExportPlan>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportUpdate {
    /// The remembered destination's name.
    pub destination: String,
    /// Games that aren't there yet.
    pub added_games: usize,
    /// Games that are there and change, also only in a list or by a new place.
    pub changed_games: usize,
    /// Games with files there that nothing chosen needs: no longer chosen, or left at an old
    /// place. They stay until the person says yes.
    pub left_over: Vec<GoneGame>,
    /// What came back from the destination before this review. Only in the review of its first
    /// app, as it is the whole destination's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes_back: Option<ChangesBack>,
    /// The saves there that came into the vault before this review, as `changes_back`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saves: Option<SavesBackup>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesBack {
    /// Games whose favourite mark came back.
    pub favourites: usize,
    /// Games with plays or play time added, or played later than the vault knew.
    pub played: usize,
    /// New questions in Needs attention: titles changed there, favourites against an edit.
    pub questions: usize,
    /// What the destination can't give back.
    pub cannot: Vec<Field>,
    /// Lists there that couldn't be read, as the person names them.
    pub unreadable: Vec<String>,
    /// For `undo_changes_back`. `None` when nothing came back.
    pub change: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoneGame {
    pub id: i64,
    pub title: String,
    pub system: String,
    /// Still chosen, and the files are at an old place.
    pub chosen: bool,
    /// Files that go with a yes.
    pub files: usize,
    /// Files that someone changed there. They stay.
    pub changed: Vec<String>,
    pub remove: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportList {
    pub id: i64,
    pub name: String,
    pub chosen: bool,
    /// Where its file goes, as the person sees it.
    pub place: Option<String>,
    /// Why it can't go along.
    pub why: Option<String>,
    /// How many games its file names.
    pub entries: usize,
    pub missing: Vec<MissingGame>,
    /// What the launcher does instead of keeping its order.
    pub order: Option<String>,
    /// The target has no game lists at all, so only the games can go.
    pub no_lists: bool,
}

/// A game of a list that won't be at the destination. Without a reason the export can take it
/// along.
#[derive(Debug, Serialize)]
pub struct MissingGame {
    pub id: i64,
    pub title: String,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSwitch {
    pub place: String,
    /// The chosen lists that it doesn't show yet.
    pub names: Vec<String>,
    /// Before the launcher's first start it isn't there, and nothing can be switched on.
    pub is_there: bool,
}

/// Folders on one drive count together.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDrive {
    pub path: PathBuf,
    pub bytes: u64,
    pub free_bytes: u64,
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
    Space {
        missing_bytes: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        folder: Option<PathBuf>,
    },
    FileTooLarge {
        name: String,
    },
    ProgramOpen {
        name: String,
    },
    Conflicts {
        files: usize,
    },
    Risk {
        id: String,
    },
    DeviceRoot {
        example: String,
        why: Option<String>,
    },
    LaunchCommand {
        example: String,
        why: Option<String>,
    },
    OtherFolder {
        text: String,
    },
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

/// The export under review, with a plan for each app.
pub struct Planned {
    /// Of the review of each app, in the order of the plans.
    ids: Vec<String>,
    pub together: Together,
    /// Of every app.
    blockers: Vec<Blocker>,
    /// State of the library that the plans were made for.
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
    let vault = app.vault()?;
    let changes = app.changes.load(Ordering::Relaxed);
    let requests = request.all();
    let planned = request::make_plans(app, &vault, &requests, &())?;
    review(app, &vault, requests, planned, changes, None)
}

/// Reviews the update of a remembered destination like any export, once what changed there is
/// in the vault, with every app there. Refused when the card at its place isn't the one that it
/// was written to last. The plans are made again only when the vault changed.
pub fn plan_update(app: &App, destination_id: i64) -> Result<ExportPlan> {
    let vault = app.vault()?;
    let requests = update::requests(&vault, destination_id)?.into_iter().map(|request| {
        ExportRequest { update: request.update.clone(), ..request::choices(request) }
    });
    let requests: Vec<ExportRequest> = requests.collect();
    let (planned, brought, changes) = app.run_task("update", |progress| {
        // Read before planning, so that a change made meanwhile isn't taken as in the plan.
        let changes = app.changes.load(Ordering::Relaxed);
        let planned = request::make_plans(app, &vault, &requests, progress)?;
        let plans = &planned.0.plans;
        // The card's record is read once, for the changes and the saves.
        let lists = changes_back::Lists::read(&vault, plans, progress)?;
        // The saves first: reading them can take a while, and Stop then leaves no change that
        // the window hasn't heard of.
        let saves = export_saves::back_up(&vault, plans, &lists.old_names, progress)?;
        if saves.backup.recorded.backup.is_some() {
            app.saves_changed();
        }
        let saves = saves::backup_of(&vault, destination_id, saves)?;
        let brought = changes_back::take(&vault, plans, &lists, progress)?;
        drop(lists);
        let brought = (brought, Some(saves));
        if !brought.0.changed_vault() {
            return Ok((planned, brought, changes));
        }
        // Also when Stop is pressed while it plans again.
        app.library_changed();
        let changes = app.changes.load(Ordering::Relaxed);
        // A large plan takes gigabytes, so the old one goes first.
        drop(planned);
        Ok((request::make_plans(app, &vault, &requests, progress)?, brought, changes))
    })?;
    review(app, &vault, requests, planned, changes, Some(brought))
}

/// What the window shows of the plans: the review of the first app, with those of the others in
/// it. It keeps the plans for the export.
fn review(
    app: &App,
    vault: &Vault,
    mut requests: Vec<ExportRequest>,
    (together, arcade_list): (Together, ArcadeList),
    changes: u64,
    brought: Option<(Brought, Option<SavesBackup>)>,
) -> Result<ExportPlan> {
    let (mut reviews, mut ids, mut all) = (Vec::new(), Vec::new(), Vec::new());
    for plan in &together.plans {
        // The plans have an order of their own, with the apps that start games by their whole
        // paths last.
        let at = requests.iter().position(|request| request.target_id == plan.target.id);
        let request = requests.remove(at.ok_or_else(|| refused("An app wasn't planned."))?);
        // What came back is the whole destination's, so the first app's review shows it.
        let brought = reviews.is_empty().then(|| brought.clone().unwrap_or_default());
        let (review, blockers) = review_of(app, vault, request, plan, &arcade_list, brought)?;
        ids.push(review.id.clone());
        all.extend(blockers);
        reviews.push(review);
    }
    let mut first = reviews.remove(0);
    first.request.apps = reviews.iter().map(|review| review.request.clone()).collect();
    first.apps = reviews;
    *lock(&app.planned) = Some(Arc::new(Planned { ids, together, blockers: all, changes }));
    Ok(first)
}

/// The review of one app's plan, and what blocks it.
fn review_of(
    app: &App,
    vault: &Vault,
    request: ExportRequest,
    plan: &Plan,
    arcade_list: &ArcadeList,
    brought: Option<(Brought, Option<SavesBackup>)>,
) -> Result<(ExportPlan, Vec<Blocker>)> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let blockers = blockers(app, plan, &request.accepted_risks);
    let rows = system_files::rows(vault, Some(&plan.target))?;
    let warnings: Vec<ExportWarning> =
        plan.checks.warnings.iter().map(|found| warning(plan, found, &rows)).collect();
    let conflicts: Vec<Conflict> = conflicts(plan).collect();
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
        notices: notices(plan),
        target: target(&plan.target),
        games: plan.included().count(),
        new_games: plan.included().filter(|game| game.is_new).count(),
        excluded_games: plan.games.iter().filter(|game| game.excluded.is_some()).count(),
        bytes: plan.size(|file| plan.is_written(file)),
        free_bytes: plan.drives[0].space.free,
        drives: plan
            .sizes()
            .into_iter()
            .map(|(on, bytes)| ExportDrive {
                path: on.identity.path.clone(),
                bytes,
                free_bytes: on.space.free,
            })
            .collect(),
        systems: systems(plan, vault.catalog.totals()?),
        media: media(plan),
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
        covers: covers::covers(vault, plan)?,
        not_known: plan
            .checks
            .not_known
            .iter()
            .map(|one| NotKnown { text: one.text.clone(), games: one.games.len() })
            .collect(),
        arcade_list: plan
            .games
            .iter()
            .any(|game| has_sets(&game.system))
            .then(|| arcade_list.clone()),
        files: State::ALL.iter().map(|state| (state.as_str(), plan.count(*state))).collect(),
        conflicts,
        update: request
            .update
            .as_ref()
            .map(|update| update_of(vault, plan, update, brought))
            .transpose()?,
        game_lists: game_lists(plan, vault.catalog.game_lists()?),
        switch: plan.switch.as_ref().map(|switch| ExportSwitch {
            place: plan.places.shown(&switch.path),
            names: switch.names.clone(),
            is_there: switch.is_there,
        }),
        request,
        apps: Vec::new(),
    };
    Ok((answer, blockers))
}

fn update_of(
    vault: &Vault,
    plan: &Plan,
    update: &Update,
    brought: Option<(Brought, Option<SavesBackup>)>,
) -> Result<ExportUpdate> {
    let (brought, saves) = brought.map_or((None, None), |(brought, saves)| (Some(brought), saves));
    let gone = plan.gone.iter().map(|game| GoneGame {
        id: game.release,
        title: game.title.clone(),
        system: game.system.clone(),
        chosen: game.chosen,
        files: game.files.len(),
        changed: game.changed.iter().map(|path| plan.places.shown(path)).collect(),
        remove: game.remove,
    });
    Ok(ExportUpdate {
        destination: vault.catalog.destination(update.destination)?.name,
        added_games: plan.added.len(),
        changed_games: plan.changed.len(),
        left_over: gone.collect(),
        changes_back: brought.map(|brought| ChangesBack {
            favourites: brought.favourites,
            played: brought.played,
            questions: brought.questions,
            cannot: brought.cannot,
            unreadable: brought.unreadable,
            change: brought.change,
        }),
        saves,
    })
}

/// Every list of the vault in its order, so that the person can tick them here.
fn game_lists(plan: &Plan, all: Vec<GameList>) -> Vec<ExportList> {
    let row = |list: GameList| {
        let planned = plan.game_lists.iter().find(|planned| planned.id == list.id);
        let missing = planned.into_iter().flat_map(|planned| &planned.missing);
        ExportList {
            id: list.id,
            chosen: planned.is_some(),
            place: planned.and_then(|planned| planned.path.as_ref()).map(|p| plan.places.shown(p)),
            no_lists: plan.target.game_lists.path.is_none(),
            order: planned
                .filter(|planned| planned.path.is_some())
                .and_then(|_| plan.target.game_lists.order.clone()),
            why: planned.and_then(|planned| planned.why.clone()),
            entries: planned.map_or(0, |planned| planned.entries),
            missing: missing
                .map(|game| MissingGame {
                    id: game.release,
                    title: game.title.clone(),
                    reason: game.reason.as_ref().map(Reason::text),
                })
                .collect(),
            name: list.name,
        }
    };
    all.into_iter().map(row).collect()
}

fn blockers(app: &App, plan: &Plan, accepted: &[String]) -> Vec<Blocker> {
    let mut blockers: Vec<Blocker> = plan
        .blockers
        .iter()
        .map(|blocker| match blocker {
            engine_export::Blocker::NothingChosen => Blocker::NothingChosen,
            engine_export::Blocker::Space { missing, folder } => {
                Blocker::Space { missing_bytes: *missing, folder: folder.clone() }
            }
            engine_export::Blocker::ProgramOpen { name } => {
                Blocker::ProgramOpen { name: name.clone() }
            }
            engine_export::Blocker::DeviceRoot { example, why } => {
                Blocker::DeviceRoot { example: example.to_string(), why: why.map(str::to_string) }
            }
            engine_export::Blocker::LaunchCommand { example, why } => {
                let why = why.map(str::to_string);
                Blocker::LaunchCommand { example: example.to_string(), why }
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

/// The games are left out in any case when there is no folder for their console, and a wrong
/// picture keeps no game from starting.
fn needs_answer(warning: &Warning) -> bool {
    !matches!(warning.cause, Cause::Console | Cause::SameName)
}

/// What only the person can do comes first, such as closing the launcher on a handheld.
fn notices(plan: &Plan) -> Vec<String> {
    let mut notices = plan.target.before.clone();
    for notice in plan.moved().into_iter().chain(plan.notices.iter().map(place::Notice::text)) {
        if !notices.contains(&notice) {
            notices.push(notice);
        }
    }
    notices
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
            let not_shown = planned.and_then(|game| game.excluded.as_ref());
            let not_shown =
                not_shown.filter(|why| matches!(why, Reason::NotSetUp | Reason::Hidden { .. }));
            ExportSystem {
                folder: there.or_else(|| folder.map(|folder| folder.name.to_string())),
                chosen,
                total: total.games,
                bytes,
                unsupported: match folder {
                    None => Some(Reason::NoConsole.text()),
                    Some(_) => not_shown.map(Reason::text),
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
                && row.systems.contains(&warning.system)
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

/// The plans under review, and the position of the app whose review has this id.
fn planned(app: &App, id: &str) -> Result<(Arc<Planned>, usize)> {
    let planned = lock(&app.planned).clone();
    let found = planned.and_then(|planned| {
        let at = planned.ids.iter().position(|one| one == id)?;
        Some((planned, at))
    });
    found.ok_or_else(|| ApiError::new("invalid", "This plan is no longer open."))
}

pub fn warning_games(app: &App, plan_id: String, warning_id: String) -> Result<Vec<i64>> {
    let (planned, at) = planned(app, &plan_id)?;
    let warnings = &planned.together.plans[at].checks.warnings;
    let warning = warnings.iter().find(|one| one.id() == warning_id);
    let warning = warning.ok_or_else(|| ApiError::new("invalid", "This warning is gone."))?;
    Ok(warning.games.clone())
}

/// Writes the plans of every app under review, one after another, each as an export of its own
/// in Activity from the start. The review of any of them starts all.
pub fn start_export(app: &Arc<App>, plan_id: String) -> Result<Operation> {
    let (planned, _) = planned(app, &plan_id)?;
    if app.changes.load(Ordering::Relaxed) != planned.changes {
        return Err(refused("The library changed. Review the export again."));
    }
    // A copy may have ended since.
    if planned.blockers.iter().any(|blocker| *blocker != Blocker::Busy) {
        return Err(refused("The export isn't ready yet."));
    }
    let ids = Arc::new(OnceLock::new());
    let begun = ids.clone();
    let begin = |vault: &Vault| {
        let together = &planned.together;
        let all = apps::begin_all(vault, together)?;
        let first = all[0];
        _ = begun.set(all);
        Ok((first, reached(&together.plans[0])))
    };
    let for_copy = planned.clone();
    operations::start(app, begin, move |vault, first, copy: &Copy| {
        let all = ids.get().map_or(&[][..], Vec::as_slice);
        // The copy shows the export that is written now.
        let mut next = |operation, plan: &Plan| {
            if operation != first {
                copy.next(vault, operation, reached(plan));
            }
        };
        apps::write_begun(vault, for_copy.together.clone(), all, &mut next, copy)?;
        Ok(())
    })
}

/// What an export of this plan will have done.
fn reached(plan: &Plan) -> Reached {
    Reached {
        games: plan.included().count() as u64,
        total: plan.size(|file| plan.is_written(file)),
        ..Reached::default()
    }
}

pub fn resume(app: &Arc<App>, operation: i64) -> Result<Operation> {
    // An app's export after one that hasn't finished, and another card at a remembered
    // destination's place, are for the person at once. Anything else the copy meets as it goes
    // on, and Activity names it.
    app.read(|vault| Ok(journal::check_earlier(vault, operation)?))?;
    let checked = app.read(|vault| Ok(journal::check_card(vault, operation)?));
    if let Err(error) = checked
        && error.card.is_some()
    {
        return Err(error);
    }
    operations::go_on(app, operation, |vault, id, copy: &Copy| {
        write::resume(vault, id, copy)?;
        Ok(())
    })
}

pub fn unfinished(vault: &Vault, operation: i64) -> Result<DiscardPreview> {
    let Leftover { copies, away } = journal::unfinished(vault, operation)?;
    let folders = copies.iter().filter_map(|(path, _)| path.parent()).map(Path::to_path_buf);
    Ok(DiscardPreview {
        files: copies.len(),
        bytes: copies.iter().map(|(_, size)| size).sum(),
        offline: !away.is_empty(),
        places: folders.chain(away).collect(),
    })
}

pub fn discard(vault: &Vault, operation: i64) -> Result<()> {
    journal::discard(vault, operation).map_err(Error::into)
}
