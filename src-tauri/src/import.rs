//! Reading a source, reviewing what comes in, and starting the import.

use crate::arcade::{self, ArcadeList};
use crate::error::{ApiError, FolderQuestion, Result, refused};
use crate::names::place_name;
use crate::operations::{self, Copy, Operation};
use crate::state::{App, TaskReporter, lock};
use crate::{database, log, vault};
use engine::Error;
use engine::catalog::operations::Reached;
use engine::drive::{check_apart, drive_of};
use engine::import::again::Compared;
use engine::import::{self as engine_import, Choices, Goal, Lists, Request, Source};
use engine::progress::Progress;
use engine::reference::Reference;
use engine::vault::Vault;
use formats::arcade::{SetList, has_sets};
use formats::detect::{self, Found};
use formats::read::{self, ReadError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRequest {
    pub path: PathBuf,
    pub media_path: Option<PathBuf>,
    /// Answers to `source_folder_missing`: the folder as the settings name it, and where it is.
    #[serde(default)]
    pub folders: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportChoices {
    #[serde(flatten)]
    pub choices: Choices,
    pub new_vault_path: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub scan_id: String,
    pub source: ImportSource,
    pub choices: ImportChoices,
    pub groups: Vec<engine_import::plan::PlannedGroup>,
    pub new_games: usize,
    pub existing_games: usize,
    pub left_out_games: usize,
    pub restored_files: usize,
    pub media: Vec<engine_import::plan::MediaTotal>,
    pub system_files: Vec<String>,
    pub settings: Vec<String>,
    pub excluded: Vec<engine_import::plan::Excluded>,
    pub saves: Option<engine_import::plan::Saves>,
    pub vault_path: PathBuf,
    pub needed_bytes: u64,
    pub free_bytes: u64,
    /// Without one, titles come from the source and from file names.
    pub game_database: bool,
    /// `None` when the source has no arcade games.
    pub arcade_list: Option<ArcadeList>,
    pub blockers: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSource {
    #[serde(flatten)]
    pub origin: engine_import::plan::Origin,
    pub support: &'static str,
    pub stays_behind: Vec<&'static str>,
}

/// The source that was read last. It stays for other choices and for the import.
pub struct Scan {
    id: String,
    source: Source,
    /// The list that its arcade games were compared with.
    arcade: ArcadeList,
    /// What the open vault has of it, and the state of the library that this is true for.
    compared: Mutex<Option<(u64, Arc<Compared>)>>,
}

/// The app has no game database at first, and an import works without it.
fn lists(app: &App) -> Reference {
    Reference::open(&database::path(app)).unwrap_or_else(|error| {
        log::failure(app, "opening the game database", &error.into());
        Reference::none()
    })
}

pub fn scan_source(app: &App, request: ScanRequest) -> Result<ImportPlan> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    app.run_task("scan", |progress| {
        if let Ok(vault) = app.vault() {
            let chosen = [Some(request.path.clone()), request.media_path.clone()];
            let chosen: Vec<PathBuf> = chosen.into_iter().flatten().collect();
            if let Err(Error::Refused(message)) = check_apart(vault.root(), &chosen) {
                return Err(ApiError::new("source_in_vault", message));
            }
        }
        let (arcade, list) = arcade::open(app)?;
        let source = read(app, request, one(&list), progress)?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let scan = Arc::new(Scan { id, source, arcade, compared: Mutex::default() });
        let choices = Choices::default();
        let plan = plan(app, &scan, ImportChoices { choices, new_vault_path: None }, progress)?;
        if plan.groups.iter().all(|group| group.games == 0)
            && plan.system_files.is_empty()
            && plan.media.is_empty()
        {
            let message = format!("{} has no games.", scan.source.request.chosen.display());
            return Err(ApiError::new("source_empty", message));
        }
        *lock(&app.scan) = Some(scan);
        Ok(plan)
    })
}

fn read(
    app: &App,
    request: ScanRequest,
    arcade: &[SetList],
    progress: &TaskReporter,
) -> Result<Source> {
    let ScanRequest { path, media_path, folders } = request;
    if let Err(error) = std::fs::metadata(&path) {
        return Err(ApiError::new("source_unreadable", format!("{}: {error}", path.display())));
    }
    let mut found = detect::detect(&path).into_iter().next().unwrap_or_else(|| Found {
        product: "folders".into(),
        root: path.clone(),
        ..Found::default()
    });
    found.moved = folders;
    let request = Request { chosen: path, found, media: media_path };
    read_source(request, Lists { reference: &lists(app), arcade }, progress)
}

fn one(list: &Option<Arc<SetList>>) -> &[SetList] {
    list.as_deref().map_or(&[], std::slice::from_ref)
}

fn read_source(request: Request, lists: Lists, progress: &dyn Progress) -> Result<Source> {
    let found = request.found.clone();
    Source::read(request, lists, progress).map_err(|error| match error {
        Error::Io { .. } => ApiError::new("source_unreadable", error.to_string()),
        Error::Invalid(message) => question(&found, message),
        error => error.into(),
    })
}

/// A folder from the source's settings that isn't here is a question. Everything else means
/// that the source can't be read.
fn question(found: &Found, message: String) -> ApiError {
    let mut error = ApiError::new("source_unreadable", message);
    if found.can_read
        && let Err(ReadError::FolderMissing { holds, configured, suggestion }) = read::read(found)
    {
        error.kind = "source_folder_missing";
        error.folder = Some(FolderQuestion { holds, configured, suggestion });
    }
    error
}

/// `task` is a name from `TaskProgress`.
pub fn cancel_task(app: &App, task: String) -> Result<()> {
    app.job(&task).cancel();
    Ok(())
}

pub fn plan_import(app: &App, scan_id: String, choices: ImportChoices) -> Result<ImportPlan> {
    let scan = scan(app, &scan_id)?;
    plan(app, &scan, choices, &())
}

fn scan(app: &App, id: &str) -> Result<Arc<Scan>> {
    let scan = lock(&app.scan).clone().filter(|scan| scan.id == id);
    scan.ok_or_else(|| refused("This scan is no longer open. Scan the source again."))
}

/// What the vault has already. Comparing takes a while, so it is done again only after the
/// library changed.
fn compared(
    app: &App,
    scan: &Scan,
    vault: &Vault,
    progress: &dyn Progress,
) -> Result<Arc<Compared>> {
    let state = app.changes.load(Ordering::Relaxed);
    let mut kept = lock(&scan.compared);
    if let Some((then, compared)) = &*kept
        && *then == state
    {
        return Ok(compared.clone());
    }
    let compared = Arc::new(engine_import::compare(&scan.source, vault, progress)?);
    *kept = Some((state, compared.clone()));
    Ok(compared)
}

fn engine_plan(
    app: &App,
    scan: &Scan,
    choices: &ImportChoices,
    progress: &dyn Progress,
) -> Result<engine_import::ImportPlan> {
    let vault = match &choices.new_vault_path {
        Some(_) => None,
        None => app.vault().ok(),
    };
    let compared = match &vault {
        Some(vault) => Some(compared(app, scan, vault, progress)?),
        None => None,
    };
    let root = choices.new_vault_path.as_deref().or(vault.as_ref().map(Vault::root));
    // The folder of a new vault may not exist yet, but its drive does.
    let folder = root.and_then(|root| root.ancestors().find(|folder| folder.is_dir()));
    let space = match folder {
        Some(folder) => drive_of(folder)?.space,
        None => None,
    };
    let goal = Goal { vault: root, space, compared: compared.as_deref(), ..Goal::default() };
    Ok(engine_import::plan(&scan.source, &choices.choices, &goal)?)
}

fn plan(
    app: &App,
    scan: &Scan,
    choices: ImportChoices,
    progress: &dyn Progress,
) -> Result<ImportPlan> {
    let plan = engine_plan(app, scan, &choices, progress)?;
    let found = &scan.source.request.found;
    let names = |paths: Vec<PathBuf>| paths.iter().map(|path| place_name(path)).collect();
    let mut blockers: Vec<String> = plan.blockers.iter().map(ToString::to_string).collect();
    if app.is_copying() {
        blockers.push("busy".into());
    }
    // The window repeats these choices, so it gets one for every group.
    let groups = plan.groups.iter().map(|group| engine_import::plan::GroupChoice {
        id: group.id.clone(),
        system: group.system.clone(),
        included: group.included,
    });
    let choices = ImportChoices {
        choices: Choices { groups: groups.collect(), ..choices.choices },
        ..choices
    };
    // An answer on the review screen comes too late for a comparison with the list.
    let is_compared = |group: &engine_import::plan::PlannedGroup| {
        group.suggestion.is_none() && group.system.as_deref().is_some_and(has_sets)
    };
    let has_arcade = plan.groups.iter().any(is_compared);
    Ok(ImportPlan {
        scan_id: scan.id.clone(),
        source: ImportSource {
            origin: plan.source,
            support: if found.can_read { "full" } else { "games_only" },
            stays_behind: match found.can_read {
                true => Vec::new(),
                false => vec!["Titles and other edits", "Favourites", "Artwork"],
            },
        },
        choices,
        groups: plan.groups,
        new_games: plan.new_games,
        existing_games: plan.existing_games,
        left_out_games: plan.left_out_games,
        restored_files: plan.restored.len(),
        media: plan.media,
        system_files: names(plan.system_files),
        settings: names(plan.settings),
        excluded: plan.excluded,
        saves: plan.saves,
        vault_path: plan.vault_path.unwrap_or_default(),
        needed_bytes: plan.needed_bytes,
        free_bytes: plan.free_bytes.unwrap_or_default(),
        game_database: database::is_installed(app),
        arcade_list: has_arcade.then(|| scan.arcade.clone()),
        blockers,
    })
}

pub fn start_import(app: &Arc<App>, scan_id: String, choices: ImportChoices) -> Result<Operation> {
    app.refuse_while_copying()?;
    let scan = scan(app, &scan_id)?;
    // Checked before the folder of a new vault is made: inside the source it would change it.
    let plan = engine_plan(app, &scan, &choices, &())?;
    if !plan.blockers.is_empty() {
        return Err(refused("This import isn't ready yet."));
    }
    if let Some(path) = &choices.new_vault_path {
        let state = vault::create_vault(app, path.clone())?;
        if let Some(list) = &scan.arcade.path {
            app.read(|vault| Ok(vault.catalog.set_arcade_list(Some(list))?))?;
        }
        app.emit("vault-changed", &state);
    }
    let reached =
        Reached { games: plan.new_games as u64, total: plan.needed_bytes, ..Reached::default() };
    let (for_copy, chosen, for_lists) = (scan.clone(), choices.choices.clone(), app.clone());
    let begin =
        |vault: &Vault| Ok((engine_import::begin(vault, &scan.source, &choices.choices)?, reached));
    operations::start(app, begin, move |vault, id, copy: &Copy| {
        engine_import::run(vault, &for_copy.source, &chosen, &lists(&for_lists), id, copy)?;
        Ok(())
    })
}

/// Reads the source once more, because it may have changed since.
pub fn resume(app: &Arc<App>, operation: i64) -> Result<Operation> {
    let for_reading = app.clone();
    operations::go_on(app, operation, move |vault, id, copy: &Copy| {
        let (request, choices) = engine_import::journal(vault, id)?;
        let (_, list) = arcade::open(&for_reading)?;
        let lists = Lists { reference: &lists(&for_reading), arcade: one(&list) };
        let source = read_source(request, lists, copy)?;
        engine_import::run(vault, &source, &choices, lists.reference, id, copy)?;
        Ok(())
    })
}

/// Reads new files for their fingerprints and looks up their games, in the background. It goes
/// on where it stopped, so it is called at every start and after every import. The end of a
/// download calls it, too, and until then the database file must stay closed.
pub fn recognise_games(app: &Arc<App>) {
    struct Quiet<'a>(&'a AtomicBool);
    impl Progress for Quiet<'_> {
        fn cancelled(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }
    if app.download.is_running() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        let done = app.hashing.run("recognise", |stop| {
            let vault = app.vault()?;
            Ok(engine_import::recognise(&vault, &lists(&app), &Quiet(stop))?)
        });
        match done.and_then(|done| done) {
            Ok(()) => app.library_changed(),
            // The vault was closed meanwhile.
            Err(error) if matches!(error.kind, "cancelled" | "refused") => {}
            Err(error) => log::failure(&app, "recognising games", &error),
        }
    });
}
