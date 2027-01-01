//! The game databases, their order and updates, and the credits.

use crate::error::{Result, refused};
use crate::log;
use crate::state::{App, lock};
use crate::system_files::GameRef;
use engine::catalog::Catalog;
use engine::catalog::matches::ANSWER;
use engine::catalog::questions::Proposal;
use engine::import::recognise;
use engine::progress::Progress;
use engine::reference::database_details::{self, Filled};
use engine::reference::database_files::{self, Console, PROJECT, Prepared, Skipped, Support};
use engine::reference::database_sources::{self as sources, How, Source};
use engine::reference::{Reference, database_download as download};
use engine::vault::Vault;
use formats::model::Field;
use formats::paths::file_name;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard};

#[derive(Debug, Serialize)]
pub struct GameDatabase {
    pub installed: Option<Installed>,
    pub offer: Option<Offer>,
}

#[derive(Debug, Serialize)]
pub struct Installed {
    pub version: String,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Offer {
    pub version: String,
    pub bytes: u64,
    /// The server that it comes from.
    pub source: String,
}

pub fn path(app: &App) -> PathBuf {
    app.folders.data.join("games.sqlite")
}

/// The database files that the person added, apart from the project's database. They are in
/// the open vault, so that they move with it (D-100).
pub fn added(app: &App) -> Result<PathBuf> {
    app.read(|vault| Ok(database_files::folder(vault)))
}

/// The databases in the order of Settings, the first one first. Without a vault, only the
/// project's.
pub fn in_order(app: &App) -> Vec<PathBuf> {
    let found = app.vault().and_then(|vault| Ok(database_files::in_order(&vault, &path(app))?));
    match found {
        Ok(found) => found.into_iter().map(|(_, path)| path).collect(),
        Err(_) => vec![path(app)],
    }
}

/// Copies the databases that earlier versions kept in the app's data folder into the vault that
/// was just opened (D-100). They leave that folder once every vault that the app knows has its
/// copy; until then Settings names the vaults that wait. What could not be copied is tried
/// again at the next opening, and until then those databases aren't used, which changes no
/// game.
pub fn move_old_files(app: &App) {
    let old = app.folders.data.join(database_files::FOLDER);
    if !old.exists() {
        return;
    }
    let known = crate::vault::remembered(app);
    let ids: Vec<String> = known.iter().map(|vault| vault.id.clone()).collect();
    let open = app.vault().map(|vault| vault.id().to_string());
    let moved = app.vault().and_then(|vault| Ok(database_files::move_into(&old, &vault, &ids)?));
    let waiting = match moved {
        Ok(waiting) => waiting,
        Err(error) => {
            log::failure(app, "copying the added databases into the vault", &error);
            open.into_iter().collect()
        }
    };
    let known = known.into_iter().filter(|vault| waiting.contains(&vault.id));
    *lock(&app.old_databases) =
        known.map(|vault| WaitingVault { id: vault.id, name: vault.name }).collect();
}

/// A vault that waits for its copies of the databases in the app's data folder.
#[derive(Debug, Clone, Serialize)]
pub struct WaitingVault {
    pub id: String,
    pub name: String,
}

pub fn databases_waiting(app: &App) -> Result<Vec<WaitingVault>> {
    Ok(lock(&app.old_databases).clone())
}

/// The databases in the app's data folder stop waiting for this vault, such as one that was
/// deleted, and leave once every other vault has its copy.
pub fn stop_waiting_for(app: &App, id: String) -> Result<()> {
    let old = app.folders.data.join(database_files::FOLDER);
    database_files::stop_waiting(&old, &id)?;
    move_old_files(app);
    Ok(())
}

/// One database in Settings.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Database {
    /// `project`, or the number of an added one.
    pub id: String,
    pub name: String,
    /// `project`, `download` (from `source`) or `file` (from the person's computer).
    pub kind: &'static str,
    pub source: Option<&'static str>,
    pub consoles: usize,
    pub games: usize,
    pub bytes: u64,
    pub version: String,
    /// `None` when the file doesn't say.
    pub licence: Option<&'static str>,
    /// Where it came from and on which terms, as its lists say.
    pub credit: String,
    /// The details that it can fill in.
    pub fields: Vec<Field>,
    /// An earlier version of the app read its arcade list and kept no chip files.
    pub read_again: bool,
    /// Whether its site has a newer version, as the last Check now found. `None` before a
    /// check, and for a file of the person's.
    pub newer: Option<bool>,
    /// What an update downloads, as its site says.
    pub size: Option<String>,
    /// Check now couldn't reach its site.
    pub unreachable: bool,
}

/// Every database in use, in the order of Settings. Asks no site.
pub fn databases(app: &App) -> Result<Vec<Database>> {
    let vault = app.vault()?;
    let (systems, folder) = (vault_systems(app)?, database_files::folder(&vault));
    let mut found = Vec::new();
    for (id, path) in database_files::in_order(&vault, &path(app))? {
        let about = match database_files::about(&path) {
            Ok(about) => about,
            Err(error) => {
                log::failure(app, "reading a game database", &error.into());
                continue;
            }
        };
        let project = id == PROJECT;
        let source = sources::of_database(&about.name, &about.notice).filter(|_| !project);
        found.push(Database {
            name: match (project, source) {
                (true, _) => "Retro Vault Sync game database".into(),
                (_, Some(source)) => source.name.into(),
                _ => about.name,
            },
            kind: if project {
                "project"
            } else if source.is_some() {
                "download"
            } else {
                "file"
            },
            source: source.map(|source| source.id),
            consoles: about.consoles,
            games: about.games,
            bytes: about.bytes,
            version: about.version,
            licence: if project {
                Some("Each source’s own terms")
            } else {
                source.map(|s| s.licence)
            },
            credit: about.notice,
            fields: about.fields,
            read_again: about.read_again,
            newer: source.and_then(|source| sources::known(source, &systems, &folder)),
            size: source.map(|source| source.size.into()),
            unreachable: false,
            id,
        });
    }
    Ok(found)
}

/// What one database knows of the games in the vault, whatever the others know.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseKnown {
    pub games: usize,
    /// Those of them that it knows by their file name only.
    pub by_name: usize,
    /// The empty details that it can fill in, and of how many games.
    pub details: usize,
    pub unfilled: usize,
}

/// Counts what the database `id` knows, such as right after it was added. Changes nothing.
pub fn database_known(app: &App, id: String) -> Result<DatabaseKnown> {
    let vault = app.vault()?;
    // Removing it waits: Windows removes no file that is open.
    let _reading = lock(&app.looking.databases);
    let all = database_files::in_order(&vault, &path(app))?;
    let found = all.into_iter().find(|(other, _)| *other == id);
    let (_, path) = found.ok_or_else(|| refused("This database is no longer there."))?;
    let reference = Reference::open(&path)?;
    let known = recognise::count_known(&vault, &reference)?;
    let found = database_details::find(&vault.catalog, &reference, None, &())?;
    let unfilled: HashSet<i64> = found.iter().map(|found| found.release).collect();
    Ok(DatabaseKnown {
        games: known.games,
        by_name: known.by_name,
        details: found.len(),
        unfilled: unfilled.len(),
    })
}

/// Asks whether a newer version of each database is out, only on request (D-105), and
/// downloads nothing. A site that can't be reached marks its database, and the others keep
/// their answers.
pub fn check_databases(app: &App) -> Result<Vec<Database>> {
    let mut found = databases(app)?;
    let (systems, folder) = (vault_systems(app)?, added(app)?);
    let installed = installed_version(app);
    ask_each(app, &mut found, |database| {
        if database.kind == "project" {
            let newer = download::offer()?.filter(|offer| offer.version > installed);
            database.size = newer.as_ref().map(|offer| megabytes(offer.size));
            database.newer = Some(newer.is_some());
        } else if let Some(source) = database.source {
            let source = sources::source(source)?;
            database.newer = sources::check(source, &systems, &folder, sources::today())?;
        }
        Ok(())
    });
    Ok(found)
}

/// Asks about each database in turn. One whose site fails is marked `unreachable`.
pub(crate) fn ask_each(
    app: &App,
    found: &mut [Database],
    mut ask: impl FnMut(&mut Database) -> Result<()>,
) {
    for database in found {
        if let Err(error) = ask(database) {
            log::failure(app, "asking whether a database changed", &error);
            database.unreachable = true;
        }
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", (bytes as f64 / 1_048_576.0).max(1.0))
}

/// The newest list of the project's database says how old it is.
fn installed_version(app: &App) -> String {
    let lists = Reference::open(&path(app)).and_then(|reference| reference.lists());
    let lists = lists.unwrap_or_default();
    lists.iter().map(|list| list.version.as_str()).max().unwrap_or_default().into()
}

/// Puts the databases in this order: the first one wins where two differ on a match, or give
/// details that are equally good.
pub fn set_database_order(app: &App, ids: Vec<String>) -> Result<()> {
    let vault = app.vault()?;
    Ok(database_files::set_order(&vault, &path(app), &ids)?)
}

/// Stops recognition, which reads the databases, and lets no lookup fill details from them until
/// the answer is dropped: Windows neither removes nor replaces a file that is open. Filling
/// takes moments, so it is waited for.
fn close_databases(app: &App) -> MutexGuard<'_, ()> {
    app.hashing.stop();
    lock(&app.looking.databases)
}

/// Removes a database. Games keep their titles, matches and details.
pub fn remove_database(app: &Arc<App>, id: String) -> Result<()> {
    // An import, a scan and Fill in details read the databases, and Windows doesn't remove a
    // file that is open.
    app.refuse_while_copying()?;
    app.task.run("files", |_| {
        if id == PROJECT {
            return remove_game_database(app);
        }
        let folder = added(app)?;
        // Recognition goes on without this one.
        let _closed = close_databases(app);
        let done = database_files::remove(&folder, &id);
        app.library_changed();
        crate::import::recognise_games(app);
        Ok(done?)
    })?
}

/// A game that a changed database would match differently.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseChange {
    pub question_id: i64,
    pub game: GameRef,
    /// The entry that it is matched with now, `None` while it has none.
    pub now: Option<String>,
    /// The name of its file, for a game without a match.
    pub file: String,
    pub after: String,
    /// The title that it gets, `None` when it keeps its own.
    pub title: Option<String>,
    /// The person edited its title, and that stays.
    pub edited: bool,
    /// The person chose its present match, so it isn't ticked.
    pub chosen: bool,
}

/// The games that the last database change would match differently, until the person
/// answers.
pub fn database_changes(app: &App) -> Result<Vec<DatabaseChange>> {
    app.read(|vault| {
        let catalog = &vault.catalog;
        let asked = catalog.database_updates()?;
        let ids: Vec<i64> = asked.iter().filter_map(|question| question.release).collect();
        let games: HashMap<i64, _> =
            catalog.releases(&ids)?.into_iter().map(|game| (game.id, game)).collect();
        let now = catalog.matches(&ids)?;
        let mut changes = Vec::new();
        for question in asked {
            let (Some(game), Proposal::Match { matched, values }) =
                (question.release.and_then(|id| games.get(&id)), &question.proposal)
            else {
                continue;
            };
            let title = game.fields.get(&Field::Title).cloned().unwrap_or_default();
            let after = values.get(&Field::Title).filter(|new| Some(new.as_str()) != title.shown());
            let file = game.entry().or(game.parts.first()).map(|part| file_name(&part.name));
            changes.push(DatabaseChange {
                question_id: question.id,
                game: GameRef {
                    id: game.id,
                    title: game.title().into(),
                    system: game.system.clone(),
                },
                now: now.get(&game.id).map(|found| found.entry.clone()),
                file: file.unwrap_or_default().into(),
                after: matched.entry.clone(),
                title: after.filter(|_| !title.is_personal() && title.source.is_none()).cloned(),
                edited: title.is_personal(),
                chosen: now.get(&game.id).is_some_and(|found| found.algo == ANSWER)
                    || catalog.accepted_title(game.id)?,
            });
        }
        Ok(changes)
    })
}

/// Right after a database changed, looks every game up in it, so that Settings can ask about
/// those that it matches differently. Reading new files goes on in the background.
fn look_up_now(app: &Arc<App>) {
    app.hashing.stop();
    let looked = app
        .vault()
        .and_then(|vault| Ok(recognise::look_up_again(&vault, &crate::import::lists(app), &())?));
    match looked {
        Err(error) if error.kind != "refused" => log::failure(app, "looking up games", &error),
        _ => {}
    }
    app.library_changed();
    crate::import::recognise_games(app);
}

/// What a database file brings, before it is added.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseFile {
    pub name: String,
    pub consoles: Vec<Console>,
    pub support: Vec<Support>,
    pub skipped: Vec<Skipped>,
}

/// The databases of `vault` in their order, for work that holds the vault already.
pub fn of(app: &App, vault: &Vault) -> Result<Reference> {
    let paths = database_files::in_order(vault, &path(app))?;
    let paths: Vec<PathBuf> = paths.into_iter().map(|(_, path)| path).collect();
    Ok(Reference::open_all(&paths).0)
}

/// Whether imported games are compared with the project's database.
pub fn is_installed(app: &App) -> bool {
    path(app).is_file()
}

/// The project's database, and its download while it isn't there. Whether a newer one is out
/// is asked only by Check now (D-105).
pub fn game_database(app: &App) -> Result<GameDatabase> {
    let path = path(app);
    Reference::open(&path)?;
    let installed = std::fs::metadata(&path)
        .ok()
        .map(|about| Installed { version: installed_version(app), bytes: about.len() });
    // Without a connection there is nothing to offer, and that is no error.
    let manifest = match installed {
        Some(_) => None,
        None => download::offer().unwrap_or_else(|error| {
            log::failure(app, "looking for the game database", &error.into());
            None
        }),
    };
    let offer = manifest.map(|manifest| Offer {
        source: host(&manifest.url).into(),
        version: manifest.version,
        bytes: manifest.size,
    });
    Ok(GameDatabase { installed, offer })
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or(rest)
}

pub fn download_game_database(app: &Arc<App>) -> Result<()> {
    let manifest =
        download::offer()?.ok_or_else(|| refused("There is no game database to download yet."))?;
    replace(app, |to| {
        app.run_task("database", |progress| Ok(download::download(&manifest, to, progress)?))
    })
}

pub fn use_game_database_file(app: &Arc<App>, path: PathBuf) -> Result<()> {
    replace(app, |to| Ok(download::install(&path, to)?))
}

pub fn remove_game_database(app: &Arc<App>) -> Result<()> {
    replace(app, |path| Ok(download::remove(path)?))
}

/// Reads a list, a pack of lists or a support file that the person dropped or picked.
pub fn read_database_file(app: &Arc<App>, path: PathBuf) -> Result<DatabaseFile> {
    // Its staged copy goes before the next one is read.
    lock(&app.database_file).take();
    let prepared = app.run_task("database-file", |progress| {
        Ok(database_files::read(&path, &added(app)?, progress)?)
    })?;
    Ok(keep(app, prepared))
}

/// Keeps what was read until the person says which consoles it is for.
fn keep(app: &App, prepared: Prepared) -> DatabaseFile {
    let answer = DatabaseFile {
        name: prepared.name.clone(),
        consoles: prepared.consoles.clone(),
        support: prepared.support.clone(),
        skipped: prepared.skipped.clone(),
    };
    *lock(&app.database_file) = Some(prepared);
    answer
}

/// A database that the app may download for this vault, or one that the person adds from its
/// site.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseSource {
    #[serde(flatten)]
    pub source: &'static Source,
    pub site: String,
}

/// The consoles of the open vault.
fn vault_systems(app: &App) -> Result<Vec<String>> {
    app.read(|vault| Ok(vault.catalog.totals()?.into_iter().map(|t| t.system).collect()))
}

/// The databases for the consoles of this vault. No site is asked.
pub fn database_sources(app: &App) -> Result<Vec<DatabaseSource>> {
    let systems = vault_systems(app)?;
    let offered = sources::SOURCES.iter().filter(|source| sources::is_offered(source, &systems));
    Ok(offered
        .map(|source| DatabaseSource { source, site: sources::host(source.address) })
        .collect())
}

/// Downloads a database after the person's yes, and reads it as a file from the computer.
pub fn download_database(app: &Arc<App>, source: String) -> Result<DatabaseFile> {
    lock(&app.database_file).take();
    let source = sources::source(&source)?;
    let systems = vault_systems(app)?;
    let prepared = app.run_task("database-file", |progress| {
        Ok(sources::download(source, &systems, &added(app)?, sources::today(), progress)?)
    })?;
    Ok(keep(app, prepared))
}

/// Opens the download page of a database whose site refuses apps.
pub fn open_database_page(_: &App, source: String) -> Result<()> {
    let source = sources::source(&source)?;
    if source.how != How::Person {
        return Err(refused("The app downloads this database itself."));
    }
    tauri_plugin_opener::open_url(source.address, None::<&str>).map_err(|e| refused(e.to_string()))
}

/// Adds the file that was read last, or with `replaces` puts it in the place of an added
/// database as its newer version. `systems` holds the person's answer for a console, `None` to
/// leave it out. Every game is looked up in it before this returns: [`database_changes`] then
/// says which games it would match differently. Returns the id of the database.
pub fn add_database_file(
    app: &Arc<App>,
    systems: BTreeMap<String, Option<String>>,
    replaces: Option<String>,
) -> Result<String> {
    let prepared = lock(&app.database_file).take();
    let mut prepared = prepared.ok_or_else(|| refused("Choose the database file again."))?;
    let downloaded = prepared.take_downloaded();
    let folder = added(app)?;
    let _closed = close_databases(app);
    let done = database_files::add(prepared, &folder, &systems, replaces.as_deref());
    // The database is in: without this the app only can't say when its lists change.
    if done.is_ok()
        && let Some(Err(error)) = downloaded.map(|downloaded| downloaded.remember(&folder))
    {
        log::failure(app, "remembering a downloaded database", &error.into());
    }
    look_up_now(app);
    Ok(done?)
}

/// What one run of Fill in details filled.
#[derive(Debug, PartialEq, Serialize)]
pub struct FilledDetails {
    pub games: usize,
    pub details: usize,
    /// Titles of arcade lists that now wait in Needs attention.
    pub titles: usize,
    /// What `undo_fill` takes back, while nothing else changed since.
    pub change: Option<i64>,
}

/// The better details that wait in Needs attention.
#[derive(Debug, PartialEq, Serialize)]
pub struct BetterDetails {
    pub games: usize,
    pub details: usize,
}

/// Compares the details of every game with the databases and offers the better ones in Needs
/// attention, only on request. Changes no game.
pub fn find_better_details(app: &Arc<App>) -> Result<BetterDetails> {
    let found = with_databases(app, database_details::offer)?;
    app.library_changed();
    Ok(BetterDetails { games: found.games, details: found.fields })
}

/// Work on the details of all games.
fn with_databases(
    app: &Arc<App>,
    work: impl FnOnce(&Catalog, &Reference, &dyn Progress) -> engine::Result<Filled>,
) -> Result<Filled> {
    app.run_task("details", |progress| {
        // Games that are still being looked up, such as after a database was added, would
        // quietly get nothing.
        while app.hashing.is_running() {
            if progress.cancelled() {
                return Err(engine::Error::Cancelled.into());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let reference = crate::import::lists(app);
        let vault = app.vault()?;
        Ok(work(&vault.catalog, &reference, progress)?)
    })
}

/// Fills empty details of every game from the databases, as one change that Undo takes back.
pub fn fill_details(app: &Arc<App>) -> Result<FilledDetails> {
    let filled = with_databases(app, database_details::fill)?;
    app.library_changed();
    let last = app.read(|vault| Ok(vault.catalog.last_change()?))?;
    let change =
        last.filter(|last| filled.fields + filled.titles > 0 && last.action == "database_details");
    Ok(FilledDetails {
        games: filled.games,
        details: filled.fields,
        titles: filled.titles,
        change: change.map(|c| c.id),
    })
}

/// Takes back one run of Fill in details, and nothing else: a newer change refuses it.
pub fn undo_fill(app: &Arc<App>, change: i64) -> Result<()> {
    app.change(|vault| Ok(engine::manage::undo(vault, change)?))
}

pub fn forget_database_file(app: &App) -> Result<()> {
    lock(&app.database_file).take();
    Ok(())
}

/// Recognition goes on afterwards, also when nothing was replaced.
fn replace(app: &Arc<App>, work: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let _closed = close_databases(app);
    let done = work(&path(app));
    look_up_now(app);
    done
}

/// Made by `npm run credits`, already in the shape of `Credit` in `types.ts`. The databases in
/// use are credited by [`databases`].
pub fn credits(_: &App) -> Result<Value> {
    serde_json::from_str(include_str!("../credits.json")).map_err(|e| refused(e.to_string()))
}
