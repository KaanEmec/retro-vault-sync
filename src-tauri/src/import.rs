//! Reading a source, reviewing what comes in, and starting the import.

use crate::arcade::{self, ArcadeList};
use crate::error::{ApiError, FolderQuestion, OtherLibrary, Result, refused};
use crate::names::place_name;
use crate::operations::{self, Copy, Operation};
use crate::review::best;
use crate::state::{App, TaskReporter, lock};
use crate::{database, log, vault};
use engine::Error;
use engine::catalog::operations::Reached;
use engine::drive::{check_apart, drive_of};
use engine::import::again::Compared;
use engine::import::match_certainty::{Candidate, Side, same_files};
use engine::import::plan::GroupChoice;
use engine::import::{
    self as engine_import, Answer, Answered, Choices, Goal, Kind, Limit, Lists, Overwrite, Request,
    Rule, Source,
};
use engine::progress::Progress;
use engine::reference::Reference;
use engine::vault::Vault;
use formats::arcade::{SetList, has_sets};
use formats::detect::{self, Found};
use formats::model::{Field, MediaType};
use formats::read::{self, ReadError};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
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
    /// The launcher that the person chose, where the folder holds several.
    #[serde(default)]
    pub library: Option<Library>,
}

/// One of the libraries that were recognised in a folder.
#[derive(Debug, Clone, Deserialize)]
pub struct Library {
    pub product: String,
    pub root: PathBuf,
}

/// What the person decided in the wizard, in the window's words. Every field has to be there
/// and no other, so that nothing that the window means is lost on the way to the engine. An
/// `Option` may be `null`, but not missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportChoices {
    pub groups: Vec<GroupChoice>,
    pub include_videos: bool,
    #[serde(deserialize_with = "Option::deserialize")]
    pub new_vault_path: Option<PathBuf>,
    pub route: Route,
    /// Only on the route `part`: the chosen games, by entry key.
    #[serde(deserialize_with = "Option::deserialize")]
    pub picked: Option<BTreeSet<String>>,
    pub left_out: BTreeSet<String>,
    pub rule: RuleForAll,
    /// Only with the rule `per_kind`, by the name of a kind of media or a detail.
    pub kinds: BTreeMap<String, KindRule>,
    pub matched: BTreeMap<String, i64>,
    /// Games answered with "Not the same", with the game of the vault. Remembered at the start.
    pub not_same: BTreeMap<String, i64>,
    pub answers: Vec<ImportAnswer>,
    /// The same answer for the other differences of a kind, never for a personal edit.
    pub rest: BTreeMap<String, CompareAnswer>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub limit: Option<ImportLimit>,
    /// Save states stay at the source.
    #[serde(default)]
    pub leave_states: bool,
    /// What the pictures of a numbered artwork folder show, by the folder's id.
    pub artwork: BTreeMap<String, MediaType>,
    /// Artwork whose game isn't there comes along too.
    pub keep_unmatched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    Everything,
    Part,
    /// Media and details for games that the vault has: no game is added.
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleForAll {
    Fill,
    Overwrite,
    Ask,
    PerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KindRule {
    Skip,
    Fill,
    Beside,
    Overwrite,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareAnswer {
    Mine,
    New,
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImportAnswer {
    pub game: String,
    pub kind: String,
    pub answer: CompareAnswer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportLimit {
    System(String),
    Games(BTreeSet<i64>),
}

impl ImportChoices {
    /// What every import starts with: everything, and Fill gaps only.
    fn usual(remembered: Choices) -> ImportChoices {
        ImportChoices {
            groups: remembered.groups,
            include_videos: remembered.include_videos,
            new_vault_path: None,
            route: Route::Everything,
            picked: None,
            left_out: remembered.left_out,
            rule: RuleForAll::Fill,
            kinds: BTreeMap::new(),
            matched: BTreeMap::new(),
            not_same: BTreeMap::new(),
            answers: Vec::new(),
            rest: BTreeMap::new(),
            limit: None,
            leave_states: remembered.leave_states,
            artwork: remembered.artwork,
            keep_unmatched: remembered.keep_unmatched,
        }
    }

    /// The same choices in the engine's words. Refuses a route that contradicts the games.
    pub fn engine(&self) -> Result<Choices> {
        if (self.route == Route::Part) != self.picked.is_some() {
            return Err(refused("Only a part, and only it, names the chosen games."));
        }
        let mut overwrite = Overwrite {
            all: match self.rule {
                RuleForAll::Fill | RuleForAll::PerKind => Rule::FillGaps,
                RuleForAll::Overwrite => Rule::Overwrite,
                RuleForAll::Ask => Rule::Ask,
            },
            ..Overwrite::default()
        };
        if self.rule == RuleForAll::PerKind {
            for (name, rule) in &self.kinds {
                let rule = match rule {
                    KindRule::Skip => Rule::Skip,
                    KindRule::Fill => Rule::FillGaps,
                    KindRule::Beside => Rule::AddBeside,
                    KindRule::Overwrite => Rule::Overwrite,
                    KindRule::Ask => Rule::Ask,
                };
                match kind(name)? {
                    Kind::Media(media) => overwrite.media.insert(media, rule),
                    Kind::Detail(field) => overwrite.details.insert(field, rule),
                };
            }
        }
        let answer = |answer: &CompareAnswer| match answer {
            CompareAnswer::Mine => Answer::KeepMine,
            CompareAnswer::New => Answer::TakeNew,
            CompareAnswer::Both => Answer::KeepBoth,
        };
        for (name, given) in &self.rest {
            overwrite.answers.push(Answered {
                kind: kind(name)?,
                game: None,
                answer: answer(given),
            });
        }
        for given in &self.answers {
            let game = Some(given.game.clone());
            overwrite.answers.push(Answered {
                kind: kind(&given.kind)?,
                game,
                answer: answer(&given.answer),
            });
        }
        Ok(Choices {
            groups: self.groups.clone(),
            include_videos: self.include_videos,
            matched: self.matched.clone(),
            no_new_games: self.route == Route::Media,
            limit: self.limit.clone().map(|limit| match limit {
                ImportLimit::System(system) => Limit::System(system),
                ImportLimit::Games(games) => Limit::Games(games),
            }),
            overwrite,
            picked: self.picked.clone(),
            left_out: self.left_out.clone(),
            // From what Check matches showed, when the import starts.
            same_files: BTreeSet::new(),
            leave_states: self.leave_states,
            artwork: self.artwork.clone(),
            keep_unmatched: self.keep_unmatched,
        })
    }
}

/// A kind of media or a detail by its name. Their names don't overlap.
pub fn kind(name: &str) -> Result<Kind> {
    let media = MediaType::parse(name).map(Kind::Media);
    let kind = media.or_else(|| Field::parse(name).map(Kind::Detail));
    kind.ok_or_else(|| refused(format!("There is no kind of media or detail called {name}.")))
}

pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Media(media) => media.as_str(),
        Kind::Detail(field) => field.as_str(),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPlan {
    pub scan_id: String,
    pub source: ImportSource,
    pub choices: ImportChoices,
    pub groups: Vec<ImportGroup>,
    pub new_games: usize,
    pub existing_games: usize,
    pub left_out_games: usize,
    pub restored_files: usize,
    pub media: Vec<engine_import::plan::MediaTotal>,
    pub artwork: Vec<engine_import::plan::PlannedArtwork>,
    pub unmatched: engine_import::plan::Unmatched,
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
    pub filled_details: usize,
    pub replaced: usize,
    pub edits_kept: usize,
    pub questions: usize,
    pub unanswered: usize,
    pub familiar_games: usize,
    pub not_in_vault: usize,
    pub along: Vec<String>,
    pub lists: Vec<engine_import::plan::PlannedList>,
    pub kinds: Vec<KindPlan>,
}

#[derive(Debug, Serialize)]
pub struct ImportGroup {
    #[serde(flatten)]
    pub group: engine_import::plan::PlannedGroup,
    /// The system's name, or the folder's while the system isn't known.
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct KindPlan {
    pub kind: &'static str,
    #[serde(flatten)]
    pub count: engine_import::plan::KindCount,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSource {
    #[serde(flatten)]
    pub origin: engine_import::plan::Origin,
    pub support: &'static str,
    pub stays_behind: Vec<&'static str>,
    /// The other launchers in the folder, which this reading leaves out.
    pub others: Vec<OtherLibrary>,
}

/// The source that was read last. It stays for other choices and for the import.
pub struct Scan {
    pub id: String,
    pub source: Source,
    others: Vec<OtherLibrary>,
    /// The list that its arcade games were compared with.
    arcade: ArcadeList,
    /// What the open vault has of it, and the state of the library that this is true for.
    compared: Mutex<Option<(u64, Arc<Compared>)>>,
    /// What Check matches showed, with the folder systems that it was asked for. The summary,
    /// Compare and the copy go by these, also when the library changed meanwhile, so that an
    /// import never brings what wasn't shown. They count only for the vault that they were
    /// found in, by [`App::vaults`] when Check matches began.
    pub candidates: Mutex<Option<(Asked, Arc<Vec<Candidate>>)>>,
    /// The pictures, videos and manuals that it found, numbered for `sourcePictureUrl`.
    pub pictures: Vec<PathBuf>,
}

/// The vault, by [`App::vaults`], and the folder systems that Check matches was asked for.
pub type Asked = (u64, Systems);

/// The system of each folder, by its id.
pub type Systems = BTreeMap<String, Option<String>>;

pub fn systems(groups: &[GroupChoice]) -> Systems {
    groups.iter().map(|group| (group.id.clone(), group.system.clone())).collect()
}

/// The databases in the order of Settings. The app has no game database at first, and an
/// import works without it. A database file that can't be read is left out, and the others are
/// still used.
pub fn lists(app: &App) -> Reference {
    let (reference, broken) = Reference::open_all(&database::in_order(app));
    for error in broken {
        log::failure(app, "opening a game database", &error.into());
    }
    reference
}

pub fn scan_source(app: &App, request: ScanRequest) -> Result<ImportPlan> {
    app.run_task("scan", |progress| {
        if let Ok(vault) = app.vault() {
            let chosen = [Some(request.path.clone()), request.media_path.clone()];
            let chosen: Vec<PathBuf> = chosen.into_iter().flatten().collect();
            if let Err(Error::Refused(message)) = check_apart(vault.root(), &chosen) {
                return Err(ApiError::new("source_in_vault", message));
            }
        }
        let (found, others) = recognise(app, &request)?;
        read(app, request, found, others.clone(), progress)
            .map_err(|error| ApiError { others, ..error })
    })
}

/// The library to read, and the other launchers in the folder. The one that the person chose or
/// imported last comes first, and otherwise the first that the app can read.
fn recognise(app: &App, request: &ScanRequest) -> Result<(Found, Vec<OtherLibrary>)> {
    let path = &request.path;
    if let Err(error) = std::fs::metadata(path) {
        return Err(ApiError::new("source_unreadable", format!("{}: {error}", path.display())));
    }
    let (first, others) = detect::choose(detect::detect(path), |found| found.can_read);
    if path.is_file() {
        // Only the file is read, whatever is around it.
        return Ok((first, Vec::new()));
    }
    let mut launchers = vec![first];
    launchers.extend(others);
    let wanted = match (&request.library, app.vault()) {
        (Some(Library { product, root }), _) => {
            let is_wanted = |one: &Found| one.product == *product && one.root == *root;
            let Some(wanted) = launchers.iter().position(is_wanted) else {
                let name = detect::product_name(product).unwrap_or(product);
                let text = format!("{name} is no longer in {}.", root.display());
                launchers.retain(|one| one.product != "folders");
                let others = OtherLibrary::beside(root, launchers);
                return Err(ApiError { others, ..ApiError::new("source_changed", text) });
            };
            wanted
        }
        (None, Ok(vault)) if launchers.len() > 1 => {
            engine_import::imported_last(path, &launchers, &vault)?.unwrap_or(0)
        }
        _ => 0,
    };
    let found = launchers.remove(wanted);
    let others = OtherLibrary::beside(&found.root, launchers);
    Ok((found, others))
}

fn read(
    app: &App,
    request: ScanRequest,
    mut found: Found,
    others: Vec<OtherLibrary>,
    progress: &TaskReporter,
) -> Result<ImportPlan> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let (arcade, list) = arcade::open(app)?;
    found.moved = request.folders;
    let request = Request { chosen: request.path, found, media: request.media_path };
    let lists = Lists { reference: &lists(app), arcade: one(&list) };
    let source = read_source(request, lists, progress)?;
    // The answers for its folders, and what the last import of it left out.
    let usual = match app.vault() {
        Ok(vault) => engine_import::remembered(&source, &vault)?,
        Err(_) => Choices::default(),
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
    let pictures = source.pictures().map(Path::to_path_buf).collect();
    let scan = Arc::new(Scan {
        id,
        source,
        others,
        arcade,
        compared: Mutex::default(),
        candidates: Mutex::default(),
        pictures,
    });
    let plan = plan(app, &scan, ImportChoices::usual(usual), progress)?;
    if plan.groups.iter().all(|group| group.group.games == 0)
        && plan.system_files.is_empty()
        && plan.media.is_empty()
        && plan.unmatched.files == 0
    {
        let message = format!("{} has no games.", scan.source.request.chosen.display());
        return Err(ApiError::new("source_empty", message));
    }
    *lock(&app.scan) = Some(scan);
    Ok(plan)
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
        && let Err(ReadError::FolderMissing { holds, configured, suggestion, link_to, games }) =
            read::read(found)
    {
        error.kind = "source_folder_missing";
        let question = FolderQuestion { holds, configured, suggestion, link_to, games };
        error.folder = Some(Box::new(question));
    }
    error
}

/// Skyscraper's cache on this computer, for the wizard to offer: the usual folder, or that of a
/// build that follows the XDG folders. Only a folder with at least one platform counts.
pub fn skyscraper_cache(_: &App) -> Result<Option<PathBuf>> {
    let Some(home) = std::env::home_dir() else { return Ok(None) };
    let cache =
        std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from);
    let places = [home.join(".skyscraper/cache"), cache.join("skyscraper")];
    let holds_platform = |folder: &PathBuf| {
        let platforms = std::fs::read_dir(folder).into_iter().flatten().flatten();
        platforms.into_iter().any(|platform| platform.path().join("db.xml").is_file())
    };
    Ok(places.into_iter().find(holds_platform))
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

pub fn scan(app: &App, id: &str) -> Result<Arc<Scan>> {
    let scan = lock(&app.scan).clone().filter(|scan| scan.id == id);
    scan.ok_or_else(|| refused("This scan is no longer open. Scan the source again."))
}

/// What the vault has already. Comparing takes a while, so it is done again only after the
/// library changed.
pub fn compared(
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

/// What Check matches showed for these folder systems in the open vault.
pub fn candidates(app: &App, scan: &Scan, groups: &[GroupChoice]) -> Option<Arc<Vec<Candidate>>> {
    let kept = lock(&scan.candidates);
    let now = (app.vaults.load(Ordering::SeqCst), systems(groups));
    kept.as_ref().filter(|(asked, _)| *asked == now).map(|(_, found)| found.clone())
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
    // They are about the open vault's games, not a new one's.
    let candidates = vault.as_ref().and_then(|_| candidates(app, scan, &choices.groups));
    let candidates = candidates.as_deref().map(Vec::as_slice);
    let goal = Goal { vault: root, space, compared: compared.as_deref(), candidates };
    Ok(engine_import::plan(&scan.source, &choices.engine()?, &goal)?)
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
    let choices = ImportChoices { groups: groups.collect(), ..choices };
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
            others: scan.others.clone(),
        },
        choices,
        groups: plan
            .groups
            .into_iter()
            .map(|group| {
                let system = group.system.as_deref().and_then(systems::get);
                let name = system.map_or(group.folder.clone(), |system| system.name.into());
                ImportGroup { group, name }
            })
            .collect(),
        new_games: plan.new_games,
        existing_games: plan.existing_games,
        left_out_games: plan.left_out_games,
        restored_files: plan.restored.len(),
        media: plan.media,
        artwork: plan.artwork,
        unmatched: plan.unmatched,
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
        filled_details: plan.effects.filled_details,
        replaced: plan.effects.replaced,
        edits_kept: plan.effects.edits_kept,
        questions: plan.effects.questions,
        unanswered: plan.effects.unanswered,
        familiar_games: plan.familiar_games,
        not_in_vault: plan.not_in_vault,
        along: plan.along,
        lists: plan.lists,
        kinds: plan
            .kinds
            .into_iter()
            .map(|(kind, count)| KindPlan { kind: kind_name(kind), count })
            .collect(),
    })
}

pub fn start_import(app: &Arc<App>, scan_id: String, choices: ImportChoices) -> Result<Operation> {
    app.refuse_while_copying()?;
    let scan = scan(app, &scan_id)?;
    // The vault that the answers are about.
    let answered = app.vaults.load(Ordering::SeqCst);
    let mut chosen = choices.engine()?;
    let not_same = match choices.matched.is_empty() && choices.not_same.is_empty() {
        true => Vec::new(),
        false => {
            let shown = shown(app, &scan, &choices)?;
            chosen.same_files = same_files(&shown, &choices.matched);
            not_same(&shown, &choices)?
        }
    };
    // Checked before the folder of a new vault is made: inside the source it would change it.
    let plan = engine_plan(app, &scan, &choices, &())?;
    if !plan.blockers.is_empty() {
        return Err(refused("This import isn't ready yet."));
    }
    if let Some(path) = &choices.new_vault_path {
        // The import couldn't begin then, and the new vault would stay behind.
        let chosen = &scan.source.request.chosen;
        if let Err(error) = std::fs::metadata(chosen) {
            let message = format!("{}: {error}", chosen.display());
            return Err(ApiError::new("source_unreadable", message));
        }
        let state = vault::create_vault(app, path.clone())?;
        if let Some(list) = &scan.arcade.path {
            app.read(|vault| Ok(vault.catalog.set_arcade_list(Some(list))?))?;
        }
        app.emit("vault-changed", &state);
    }
    let mut systems: Vec<String> = Vec::new();
    for system in plan.groups.iter().filter(|group| group.chosen > 0).flat_map(|g| &g.system) {
        if !systems.contains(system) {
            systems.push(system.clone());
        }
    }
    let reached = Reached {
        games: plan.new_games as u64,
        total: plan.needed_bytes,
        systems,
        ..Reached::default()
    };
    let (for_copy, for_lists) = (scan.clone(), app.clone());
    // Not the same is remembered with the beginning of the import, so that one that is refused
    // leaves nothing behind.
    let begin = |vault: &Vault| {
        let has_answers = !(choices.matched.is_empty() && choices.not_same.is_empty());
        if has_answers && app.vaults.load(Ordering::SeqCst) != answered {
            return Err(refused("Check matches again: another vault opened meanwhile."));
        }
        let id = vault.catalog.batch(|| {
            let id = engine_import::begin(vault, &scan.source, &chosen)?;
            for (release, theirs) in &not_same {
                vault.catalog.set_not_same(*release, &theirs.identity())?;
            }
            Ok(id)
        })?;
        Ok((id, reached))
    };
    let chosen = chosen.clone();
    operations::start(app, begin, move |vault, id, copy: &Copy| {
        engine_import::run(vault, &for_copy.source, &chosen, &lists(&for_lists), id, copy)?;
        Ok(())
    })
}

/// What Check matches showed, when every answer is for a match that it showed with a game that
/// the open vault still has. Answers about the open vault are no answers for a new one.
fn shown(app: &App, scan: &Scan, choices: &ImportChoices) -> Result<Arc<Vec<Candidate>>> {
    let again = |why: &str| refused(format!("Check matches again: {why}"));
    if choices.new_vault_path.is_some() {
        return Err(again("its answers are for the open vault, not for a new one."));
    }
    let shown = candidates(app, scan, &choices.groups);
    let shown = shown.ok_or_else(|| again("the vault or the folders' systems changed."))?;
    let answers = || choices.matched.iter().chain(&choices.not_same);
    // The window shows only the best suggestion for a game.
    for (game, &release) in answers() {
        let candidate = shown.iter().find(|candidate| candidate.key == *game);
        if !candidate.and_then(best).is_some_and(|found| found.release == release) {
            return Err(again("an answer is for a match that it didn't show."));
        }
    }
    let releases: BTreeSet<i64> = answers().map(|(_, &release)| release).collect();
    let releases = Vec::from_iter(releases);
    let there = app.read(|vault| Ok(vault.catalog.releases(&releases)?.len()))?;
    if there != releases.len() {
        return Err(again("a game that it showed has left the vault."));
    }
    Ok(shown)
}

/// The answers "Not the same", each for a game and a vault game that Check matches showed
/// together. They are remembered for those two files, so that they are never suggested again.
fn not_same(shown: &[Candidate], choices: &ImportChoices) -> Result<Vec<(i64, Side)>> {
    let mut pairs = Vec::new();
    for (game, &release) in &choices.not_same {
        if choices.matched.contains_key(game) {
            return Err(refused("A game can't be the same and not the same."));
        }
        let candidate = shown.iter().find(|candidate| candidate.key == *game);
        pairs.extend(candidate.map(|candidate| (release, candidate.theirs.clone())));
    }
    Ok(pairs)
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
    // Claimed before the thread begins, so that Fill in details can't miss it.
    let stop = match app.hashing.claim("recognise") {
        Ok(stop) => stop,
        Err(error) => return log::failure(app, "recognising games", &error),
    };
    let app = app.clone();
    thread::spawn(move || {
        let done = app.hashing.run_claimed(stop, |stop| -> Result<()> {
            let vault = app.vault()?;
            engine_import::recognise(&vault, &lists(&app), &Quiet(stop))?;
            // Before it counts as ended, as at the end of a copy.
            app.changes.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        match done {
            Ok(()) => app.emit("library-changed", &()),
            // The vault was closed meanwhile.
            Err(error) if matches!(error.kind, "cancelled" | "refused") => {}
            Err(error) => log::failure(&app, "recognising games", &error),
        }
    });
}
