//! Find artwork and details (J22.5): looks up ticked games with the libretro thumbnails and
//! the game databases, in the background, and shows what each found beside what the game has.
//! ScreenScraper is left out of the window (D-118).

use crate::error::{Result, refused};
use crate::state::{App, EVENT_PAUSE, Job, lock};
use crate::{database, import};
use engine::Error;
use engine::catalog::lookups::{
    Found, FoundPicture, How, Lookup, LookupPlan, LookupState, Placed, Take,
};
use engine::catalog::questions::QuestionState;
use engine::lookup::{self, Choice, DATABASES, KINDS, Sources};
use engine::online_sources::{
    LIBRETRO_THUMBNAILS, Online, SystemKeys, THUMBNAILS_SERVER, cover_request,
};
use engine::progress::Progress;
use engine::reference::database_details::FIELDS;
use engine::vault::Vault;
use formats::model::{Field, MediaType, utc};
use formats::paths::file_name;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The lookup that runs in the background, and why the last one stopped by itself.
pub struct Looking {
    job: Job,
    error: Mutex<Option<String>>,
    /// Held while details are filled from the databases, and while a database changes: Windows
    /// neither removes nor replaces a file that is open.
    pub databases: Mutex<()>,
    /// The thumbnails' server. Tests ask none.
    pub server: Mutex<String>,
}

impl Default for Looking {
    fn default() -> Looking {
        Looking {
            job: Job::default(),
            error: Mutex::default(),
            databases: Mutex::default(),
            server: Mutex::new(THUMBNAILS_SERVER.into()),
        }
    }
}

impl Looking {
    /// Ends the lookup that runs, as closing the app does: it goes on when the person says so.
    pub fn stop(&self) {
        self.job.stop();
    }

    /// Whether the lookup works in the background now.
    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }
}

/// `LookupSetup` of `types.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupSetup {
    pub games: Vec<SetupGame>,
    /// How many of the games lack each kind, in the order offered; `details` for details.
    pub missing: Vec<(String, usize)>,
    pub sites: Vec<OnlineSource>,
    /// A game database or database file is there, so details can be filled.
    pub databases: bool,
}

#[derive(Debug, Serialize)]
pub struct SetupGame {
    pub id: i64,
    pub title: String,
    pub system: String,
    /// The kinds it lacks, and `details` when a detail is empty.
    pub lacks: Vec<String>,
}

/// `OnlineSource` of `types.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineSource {
    pub id: &'static str,
    pub name: &'static str,
    pub sends: &'static [&'static str],
    pub licence: &'static str,
    /// `None` until the person answered the question about what it is sent.
    pub allowed: Option<bool>,
    /// The request for the cover of the first game, exactly as it would be sent.
    pub example: Option<String>,
    /// UTC until which it asked not to be asked.
    pub waits_until: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupRequest {
    pub games: Vec<i64>,
    pub kinds: Vec<MediaType>,
    pub details: bool,
    pub scope: String,
}

/// `LookupStatus` of `types.ts`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupStatus {
    /// `running`, `waiting`, `stopped`, `closed` (it ran when the app closed), `finished` or
    /// `undone`.
    pub state: &'static str,
    pub scope: String,
    pub games: usize,
    pub kinds: Vec<MediaType>,
    pub details: bool,
    pub started_at: String,
    pub sites: Vec<SiteProgress>,
    pub same_file: usize,
    pub to_check: usize,
    pub nothing: usize,
    /// It waits until the games are recognised, such as after an import, to fill their details.
    pub recognising: bool,
    /// Questions of this lookup that wait for an answer.
    pub open: usize,
    /// Why it stopped by itself, such as no connection.
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteProgress {
    /// A site's id, or `databases`.
    pub id: &'static str,
    pub asked: usize,
    pub total: usize,
    /// UTC until which the site asked not to be asked. No remaining site has a daily limit.
    pub waits_until: Option<String>,
}

/// `FoundGame` of `types.ts`: one game of the results.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundGame {
    pub id: i64,
    pub title: String,
    pub system: String,
    pub region: Option<String>,
    /// `same_file`, `known`, `same_name`, `title_only`, `nothing` or `queued`.
    pub verdict: &'static str,
    /// The person's answer to a match by name: `yes` or `no`.
    pub answer: Option<&'static str>,
    /// The questions of a match by name, answered together.
    pub questions: Vec<i64>,
    /// The game's own file, to compare with what the site found.
    pub file: Option<String>,
    pub fields: Vec<FoundValue>,
    pub pictures: Vec<FoundPictureView>,
    pub credits: Vec<FoundCredit>,
}

#[derive(Debug, Serialize)]
pub struct FoundValue {
    pub field: Field,
    /// `None` where it was empty. An import can have brought a value since.
    pub mine: Option<String>,
    pub found: String,
    /// The person's own edit.
    pub edited: bool,
    /// It was empty.
    pub gap: bool,
    /// The game shows the found value.
    pub taken: bool,
    /// The database that gave it.
    pub by: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundPictureView {
    /// The site's name of the picture, which choices name.
    pub id: String,
    pub kind: MediaType,
    pub how: How,
    pub site: &'static str,
    /// `waiting`, `refused`, `out`, `beside` or `main`.
    pub placed: &'static str,
    /// Found beside one of its kind that the game has.
    pub beside: bool,
    /// The found picture in the vault, for `pictureUrl`.
    pub file_id: Option<i64>,
    /// One waiting in the cache, for `foundPictureUrl`.
    pub question: Option<i64>,
    /// The game's main one of its kind, for comparing.
    pub yours: Option<i64>,
    /// Whether the person chose the game's main one.
    pub chosen: bool,
}

#[derive(Debug, Serialize)]
pub struct FoundCredit {
    /// A site's id, or `databases`.
    pub site: &'static str,
    /// The databases that gave details.
    pub by: Vec<String>,
    /// What came from it: fields and kinds.
    pub what: Vec<String>,
    pub id: Option<String>,
    pub at: String,
    pub licence: Option<&'static str>,
}

/// What the person chooses about one found thing.
#[derive(Debug, Deserialize)]
#[serde(tag = "about", rename_all = "snake_case")]
pub enum FoundChoice {
    Picture { id: String, take: Take },
    Field { field: Field, take: bool },
}

pub fn lookup_setup(app: &App, game_ids: Vec<i64>) -> Result<LookupSetup> {
    let databases = has_databases(app);
    let online = online(app);
    app.read(|vault| {
        let catalog = &vault.catalog;
        let games = catalog.releases(&game_ids)?;
        let wanted: HashSet<i64> = game_ids.iter().copied().collect();
        let unfilled: HashSet<i64> = (catalog.unfilled(&FIELDS)?.into_iter())
            .map(|game| game.release)
            .filter(|release| wanted.contains(release))
            .collect();
        let games: Vec<SetupGame> = games
            .iter()
            .map(|game| {
                let has: HashSet<MediaType> = game.media.iter().map(|media| media.kind).collect();
                let mut lacks: Vec<String> = (KINDS.iter())
                    .filter(|kind| !has.contains(kind))
                    .map(|kind| kind.as_str().to_string())
                    .collect();
                if unfilled.contains(&game.id) {
                    lacks.push("details".into());
                }
                SetupGame {
                    id: game.id,
                    title: game.title().into(),
                    system: game.system.clone(),
                    lacks,
                }
            })
            .collect();
        let kinds = KINDS.iter().map(|kind| kind.as_str()).chain(["details"]);
        let missing = kinds
            .map(|kind| {
                (
                    kind.to_string(),
                    games.iter().filter(|g| g.lacks.iter().any(|k| k == kind)).count(),
                )
            })
            .collect();
        let example = match game_ids.first() {
            Some(&first) => cover_request(vault, first)?,
            None => None,
        };
        Ok(LookupSetup { games, missing, sites: vec![source(&online, example)?], databases })
    })
}

/// The sites that the window offers: ScreenScraper is set aside (D-118).
pub fn online_sources(app: &App) -> Result<Vec<OnlineSource>> {
    Ok(vec![source(&online(app), None)?])
}

/// The person's answer to what a site is sent. After "Not now" only Settings asks again (D-109).
pub fn answer_online_source(app: &App, site: String, allow: bool) -> Result<()> {
    if site != LIBRETRO_THUMBNAILS.id {
        return Err(refused("The app asks no such site."));
    }
    Ok(online(app).answer(&LIBRETRO_THUMBNAILS, allow)?)
}

/// Starts looking up and answers at once. The thumbnails are asked only when the person allowed
/// them; without, only the databases fill details.
pub fn start_lookup(app: &Arc<App>, request: LookupRequest) -> Result<LookupStatus> {
    if request.games.is_empty() || (request.kinds.is_empty() && !request.details) {
        return Err(refused("Choose games and what to look for."));
    }
    app.looking.stop();
    let allowed = online(app).asked(&LIBRETRO_THUMBNAILS)? == Some(true);
    let kinds: Vec<MediaType> =
        request.kinds.into_iter().filter(|kind| KINDS.contains(kind)).collect();
    let thumbnails = allowed && !kinds.is_empty();
    let plan = LookupPlan {
        games: request.games,
        kinds,
        details: request.details && has_databases(app),
        sites: if thumbnails { vec![LIBRETRO_THUMBNAILS.id.into()] } else { Vec::new() },
        scope: request.scope,
    };
    app.change(|vault| Ok(lookup::start(vault, &plan)?))?;
    go_on(app);
    status(app)?.ok_or_else(|| refused("The lookup could not start."))
}

pub fn lookup_status(app: &App) -> Result<Option<LookupStatus>> {
    status(app)
}

pub fn stop_lookup(app: &App) -> Result<()> {
    app.looking.stop();
    app.read(|vault| {
        let lookup = vault.catalog.lookup()?;
        if let Some(lookup) = lookup.filter(|lookup| lookup.state == LookupState::Running) {
            vault.catalog.set_lookup_state(lookup.id, LookupState::Stopped)?;
        }
        Ok(())
    })?;
    send(app);
    Ok(())
}

/// Goes on where the lookup stopped, also after the app was closed.
pub fn continue_lookup(app: &Arc<App>) -> Result<LookupStatus> {
    let lookup = app.read(|vault| Ok(vault.catalog.lookup()?))?;
    let open = lookup.filter(|l| matches!(l.state, LookupState::Running | LookupState::Stopped));
    if open.is_none() {
        return Err(refused("This lookup has ended."));
    }
    go_on(app);
    status(app)?.ok_or_else(|| refused("This lookup has ended."))
}

pub fn lookup_results(app: &App) -> Result<Vec<FoundGame>> {
    app.read(|vault| Ok(vault.catalog.read(|| results(vault))?))
}

pub fn choose_found(app: &App, game_id: i64, choice: FoundChoice) -> Result<()> {
    let choice = match choice {
        FoundChoice::Picture { id, take } => Choice::Picture { id, take },
        FoundChoice::Field { field, take } => Choice::Field { field, take },
    };
    app.change(|vault| Ok(lookup::choose(vault, game_id, &choice)?))
}

/// Takes back everything the last lookup brought. "Not the same" stays remembered.
pub fn undo_lookup(app: &App) -> Result<()> {
    app.looking.stop();
    app.change(|vault| Ok(lookup::undo(vault)?))?;
    send(app);
    Ok(())
}

/// A picture that waits in the cache for the person's answer.
pub fn waiting_picture(app: &App, question: i64) -> Option<PathBuf> {
    app.read(|vault| {
        let question = vault.catalog.question(question)?;
        let Some(engine::catalog::questions::Proposal::Fetched { path, .. }) =
            question.map(|question| question.proposal)
        else {
            return Ok(None);
        };
        Ok(Some(vault.resolve(&path)?))
    })
    .ok()
    .flatten()
}

fn online(app: &App) -> Online {
    Online::new(&app.folders.config, Box::new(SystemKeys))
}

fn has_databases(app: &App) -> bool {
    database::in_order(app).iter().any(|path| path.is_file())
}

fn source(online: &Online, example: Option<String>) -> Result<OnlineSource> {
    let site = &LIBRETRO_THUMBNAILS;
    Ok(OnlineSource {
        id: site.id,
        name: site.name,
        sends: site.sends,
        licence: site.licence,
        allowed: online.asked(site)?,
        example,
        waits_until: online.waits_until(site)?.map(|until| utc(until * 1000)),
    })
}

/// Runs the lookup in the background until it ends, stops or the app closes. A site that asks
/// to wait is waited for.
fn go_on(app: &Arc<App>) {
    app.looking.stop();
    *lock(&app.looking.error) = None;
    let app = app.clone();
    // The status says "running" from the answer on.
    let (begun, started) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = app.looking.job.run("lookup", |stop| {
            let _ = begun.send(());
            if let Err(error) = work(&app, stop) {
                *lock(&app.looking.error) = Some(error.message);
                let _ = app.read(|vault| {
                    let lookup = vault.catalog.lookup()?;
                    let running = lookup.filter(|lookup| lookup.state == LookupState::Running);
                    if let Some(lookup) = running {
                        vault.catalog.set_lookup_state(lookup.id, LookupState::Stopped)?;
                    }
                    Ok(())
                });
            }
        });
        app.library_changed();
        send(&app);
    });
    let _ = started.recv();
}

fn work(app: &App, stop: &AtomicBool) -> Result<()> {
    let vault = app.vault()?;
    let online = online(app);
    let lists = app.folders.data.join("thumbnail-lists");
    let server = lock(&app.looking.server).clone();
    let sources = Sources { online: &online, server: &server, lists: &lists };
    let progress = Reporter { app, stop, last: Mutex::new(None) };
    let mut lacks_details = lookup::lacks_details(&vault)?;
    while lacks_details {
        if progress.cancelled() {
            return Ok(());
        }
        // Not waited for, so that Stop works while a database is downloaded.
        let databases = app.looking.databases.try_lock();
        // The details of games that are still being recognised, such as after a database was
        // added, would quietly stay empty.
        if matches!(databases, Err(TryLockError::WouldBlock)) || app.hashing.is_running() {
            drop(databases);
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        match lookup::fill_details(&vault, &import::lists(app), &progress) {
            Ok(()) => lacks_details = false,
            Err(Error::Cancelled) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
    loop {
        match lookup::run(&vault, &sources, &progress) {
            Ok(outcome) => {
                let Some(until) = outcome.waits_until else { return Ok(()) };
                send(app);
                while seconds_now() < until {
                    if progress.cancelled() {
                        return Ok(());
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
            Err(Error::Cancelled) => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    }
}

fn seconds_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Sends the status at most a few times a second, and stops when asked.
struct Reporter<'a> {
    app: &'a App,
    stop: &'a AtomicBool,
    last: Mutex<Option<Instant>>,
}

impl Progress for Reporter<'_> {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        let mut last = lock(&self.last);
        if last.is_some_and(|last| last.elapsed() < EVENT_PAUSE) {
            return;
        }
        *last = Some(Instant::now());
        drop(last);
        send(self.app);
    }

    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

fn send(app: &App) {
    if let Ok(status) = status(app) {
        app.emit("lookup", &status);
    }
}

fn status(app: &App) -> Result<Option<LookupStatus>> {
    let running = app.looking.job.is_running();
    let hashing = app.hashing.is_running();
    let online = online(app);
    let waits = online.waits_until(&LIBRETRO_THUMBNAILS)?.map(|until| utc(until * 1000));
    let error = lock(&app.looking.error).clone();
    app.read(|vault| {
        Ok(vault.catalog.read(|| {
            let Some(mut lookup) = vault.catalog.lookup()? else { return Ok(None) };
            lookup.plan.games = vault.catalog.still_there(&lookup.plan.games)?;
            let found = vault.catalog.found(lookup.id)?;
            let queued: HashSet<i64> = (lookup.plan.sites.iter())
                .map(|site| vault.catalog.queued_lookups(site))
                .collect::<engine::Result<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
            let total = lookup.plan.games.len();
            let mut sites = Vec::new();
            if lookup.plan.details {
                let asked = found.iter().filter(|(_, site, _)| site == DATABASES).count();
                sites.push(SiteProgress { id: DATABASES, asked, total, waits_until: None });
            }
            if !lookup.plan.sites.is_empty() {
                let asked = lookup.plan.games.iter().filter(|g| !queued.contains(g)).count();
                let site = LIBRETRO_THUMBNAILS.id;
                sites.push(SiteProgress { id: site, asked, total, waits_until: waits.clone() });
            }
            let verdicts = verdicts(&lookup, &found, &queued);
            let count = |wanted: &[&str]| verdicts.values().filter(|v| wanted.contains(v)).count();
            let state = match lookup.state {
                LookupState::Running if running && waits.is_some() => "waiting",
                LookupState::Running if running => "running",
                LookupState::Running => "closed",
                LookupState::Stopped => "stopped",
                LookupState::Finished => "finished",
                LookupState::Undone => "undone",
            };
            let details_done = found.iter().any(|(_, site, _)| site == DATABASES);
            let is_filling = state == "running" && lookup.plan.details && !details_done;
            Ok(Some(LookupStatus {
                state,
                scope: lookup.plan.scope.clone(),
                games: total,
                kinds: lookup.plan.kinds.clone(),
                details: lookup.plan.details,
                started_at: lookup.started_at.clone(),
                sites,
                same_file: count(&["same_file"]),
                to_check: count(&["same_name", "title_only"]),
                nothing: count(&["nothing"]),
                recognising: is_filling && hashing,
                open: open_questions(vault, &found)?.len(),
                error: error.filter(|_| lookup.state == LookupState::Stopped),
            }))
        })?)
    })
}

/// Each game's verdict: `queued` while a site still waits to be asked about it, else the least
/// sure of what was found, so that a game with a question is among those to check.
fn verdicts(
    lookup: &Lookup,
    found: &[(i64, String, Found)],
    queued: &HashSet<i64>,
) -> HashMap<i64, &'static str> {
    let mut least: HashMap<i64, Option<How>> = HashMap::new();
    for (release, _, found) in found {
        let how = found.pictures.iter().map(|picture| picture.how).chain(found.how).max();
        let known = least.entry(*release).or_default();
        *known = (*known).max(how);
    }
    let details_done = !lookup.plan.details || found.iter().any(|(_, site, _)| site == DATABASES);
    let verdict = |game: &i64| match least.get(game).copied().flatten() {
        _ if queued.contains(game) || !details_done => "queued",
        Some(How::SameFile) => "same_file",
        Some(How::Known) => "known",
        Some(How::SameName) => "same_name",
        Some(How::TitleOnly) => "title_only",
        None => "nothing",
    };
    lookup.plan.games.iter().map(|game| (*game, verdict(game))).collect()
}

fn open_questions(vault: &Vault, found: &[(i64, String, Found)]) -> engine::Result<Vec<i64>> {
    let mut open = Vec::new();
    for (_, _, found) in found {
        for id in found.pictures.iter().filter_map(|picture| picture.question) {
            let question = vault.catalog.question(id)?;
            if question.is_some_and(|question| question.state == QuestionState::Open) {
                open.push(id);
            }
        }
    }
    Ok(open)
}

fn results(vault: &Vault) -> engine::Result<Vec<FoundGame>> {
    let catalog = &vault.catalog;
    let Some(lookup) = catalog.lookup()? else { return Ok(Vec::new()) };
    let found = catalog.found(lookup.id)?;
    let queued: HashSet<i64> = (lookup.plan.sites.iter())
        .map(|site| catalog.queued_lookups(site))
        .collect::<engine::Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    let verdicts = verdicts(&lookup, &found, &queued);
    let mut by_game: BTreeMap<i64, Vec<(String, Found)>> = BTreeMap::new();
    for (release, site, found) in found {
        by_game.entry(release).or_default().push((site, found));
    }
    let games = catalog.releases(&lookup.plan.games)?;
    let mut results = Vec::new();
    for game in &games {
        let mut fields = Vec::new();
        let mut pictures = Vec::new();
        let mut credits = Vec::new();
        let mut questions = Vec::new();
        let mut answers = HashSet::new();
        for (site, found) in by_game.get(&game.id).map(Vec::as_slice).unwrap_or_default() {
            for field in &found.fields {
                let current = catalog.field(game.id, field.field)?;
                let taken = field.is_taken(&current);
                let mine = match field.before.as_ref().filter(|_| taken) {
                    Some(before) => before.shown().map(String::from),
                    None => current.shown().map(String::from),
                }
                .or_else(|| (field.field == Field::Title).then(|| game.title().to_string()));
                fields.push(FoundValue {
                    field: field.field,
                    edited: (field.before.as_ref().filter(|_| taken).unwrap_or(&current))
                        .is_personal(),
                    mine,
                    found: field.value.clone(),
                    gap: field.gap,
                    taken,
                    by: field.by.clone(),
                });
            }
            for picture in &found.pictures {
                questions.extend(picture.question);
                pictures.push(picture_view(vault, game.id, site, picture, &mut answers)?);
            }
            let what: Vec<String> = (found.fields.iter().filter(|f| f.before.is_some()))
                .map(|field| field.field.as_str().to_string())
                .chain(found.pictures.iter().map(|p| p.kind.as_str().to_string()))
                .collect();
            if !what.is_empty() {
                let is_site = site != DATABASES;
                let mut by: Vec<String> = found.fields.iter().map(|f| f.by.clone()).collect();
                by.dedup();
                credits.push(FoundCredit {
                    site: if is_site { LIBRETRO_THUMBNAILS.id } else { DATABASES },
                    by,
                    what,
                    id: found.pictures.first().map(|picture| picture.id.clone()),
                    at: lookup.started_at.clone(),
                    licence: is_site.then_some(LIBRETRO_THUMBNAILS.licence),
                });
            }
        }
        let answer = if answers.contains("no") {
            Some("no")
        } else if answers.contains("yes") && !pictures.iter().any(|p| p.placed == "waiting") {
            Some("yes")
        } else {
            None
        };
        results.push(FoundGame {
            id: game.id,
            title: game.title().into(),
            system: game.system.clone(),
            region: game.shown(Field::Region).map(String::from),
            verdict: verdicts.get(&game.id).copied().unwrap_or("queued"),
            answer,
            questions,
            file: game.entry().map(|part| file_name(&part.name).to_string()),
            fields,
            pictures,
            credits,
        });
    }
    Ok(results)
}

fn picture_view(
    vault: &Vault,
    release: i64,
    site: &str,
    picture: &FoundPicture,
    answers: &mut HashSet<&'static str>,
) -> engine::Result<FoundPictureView> {
    let (placed, file) = vault.catalog.placed(release, picture)?;
    if let Some(question) = picture.question.and_then(|id| vault.catalog.question(id).ok()?) {
        match question.state {
            QuestionState::Accepted => drop(answers.insert("yes")),
            QuestionState::Rejected => drop(answers.insert("no")),
            _ => {}
        }
    }
    let game = vault.catalog.releases(&[release])?.pop();
    let yours = game.as_ref().and_then(|game| {
        (game.media.iter())
            .find(|media| {
                media.kind == picture.kind && media.is_main && Some(media.file.id) != file
            })
            .or_else(|| {
                let before = picture.main_before?;
                game.media.iter().find(|media| media.id == before.0)
            })
    });
    Ok(FoundPictureView {
        id: picture.id.clone(),
        kind: picture.kind,
        how: picture.how,
        site: if site == DATABASES { DATABASES } else { LIBRETRO_THUMBNAILS.id },
        placed: match placed {
            Placed::Waiting => "waiting",
            Placed::Refused => "refused",
            Placed::Out => "out",
            Placed::Beside => "beside",
            Placed::Main => "main",
        },
        beside: picture.beside,
        file_id: file,
        question: picture.question.filter(|_| placed == Placed::Waiting),
        yours: yours.map(|media| media.file.id),
        chosen: yours.is_some_and(|media| media.chosen),
    })
}
