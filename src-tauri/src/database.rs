//! The optional game database, and the credits.

use crate::error::{Result, refused};
use crate::log;
use crate::state::{App, lock};
use engine::reference::database_files::{self, Console, Prepared, Skipped, Support};
use engine::reference::database_sources::{self as sources, How, Source};
use engine::reference::{Reference, database_details, database_download as download};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

/// The database files that the person added, apart from the project's database. They stay on
/// this computer: what they recognised is in the vault's catalog.
pub fn added(app: &App) -> PathBuf {
    app.folders.data.join("databases")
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

/// Whether imported games are compared with a game database.
pub fn is_installed(app: &App) -> bool {
    path(app).is_file()
}

pub fn game_database(app: &App) -> Result<GameDatabase> {
    let path = path(app);
    let lists = Reference::open(&path)?.lists()?;
    let installed = std::fs::metadata(&path).ok().map(|about| Installed {
        // The database has no version of its own. The newest of its lists says how old it is.
        version: lists.iter().map(|list| list.version.as_str()).max().unwrap_or_default().into(),
        bytes: about.len(),
    });
    // Without a connection there is nothing to offer, and that is no error.
    let manifest = download::offer().unwrap_or_else(|error| {
        log::failure(app, "looking for the game database", &error.into());
        None
    });
    let offer = manifest
        .filter(|manifest| installed.as_ref().is_none_or(|now| now.version < manifest.version))
        .map(|manifest| Offer {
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
        Ok(database_files::read(&path, &added(app), progress)?)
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

/// Whether a list of a database that was added for this vault changed on its site, `None` when
/// none was added. A site is asked about a list at most once a day.
pub fn check_database(app: &App, source: String) -> Result<Option<bool>> {
    let source = sources::source(&source)?;
    let (systems, folder) = (vault_systems(app)?, added(app));
    sources::check(source, &systems, &folder, sources::today()).or_else(|error| {
        log::failure(app, "asking whether a database changed", &error.into());
        // The answer from before stands, and the site isn't asked again today.
        Ok(sources::check(source, &systems, &folder, sources::today())?)
    })
}

/// Downloads a database after the person's yes, and reads it as a file from the computer.
pub fn download_database(app: &Arc<App>, source: String) -> Result<DatabaseFile> {
    lock(&app.database_file).take();
    let source = sources::source(&source)?;
    let systems = vault_systems(app)?;
    let prepared = app.run_task("database-file", |progress| {
        Ok(sources::download(source, &systems, &added(app), sources::today(), progress)?)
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

/// Adds the file that was read last. `systems` holds the person's answer for a console, `None`
/// to leave it out.
pub fn add_database_file(app: &Arc<App>, systems: BTreeMap<String, Option<String>>) -> Result<()> {
    let prepared = lock(&app.database_file).take();
    let mut prepared = prepared.ok_or_else(|| refused("Choose the database file again."))?;
    let downloaded = prepared.take_downloaded();
    database_files::add(prepared, &added(app), &systems)?;
    // The database is in: without this the app only can't say when its lists change.
    if let Some(Err(error)) = downloaded.map(|downloaded| downloaded.remember(&added(app))) {
        log::failure(app, "remembering a downloaded database", &error.into());
    }
    // The games are looked up again, now also in this file.
    app.hashing.stop();
    crate::import::recognise_games(app);
    Ok(())
}

/// What one run of Fill in details filled.
#[derive(Debug, PartialEq, Serialize)]
pub struct FilledDetails {
    pub games: usize,
    pub details: usize,
    /// What `undo_fill` takes back, while nothing else changed since.
    pub change: Option<i64>,
}

/// Fills empty details of every game from the databases, as one change that Undo takes back.
pub fn fill_details(app: &Arc<App>) -> Result<FilledDetails> {
    let reference = crate::import::lists(app);
    let filled = app.run_task("details", |progress| {
        let vault = app.vault()?;
        Ok(database_details::fill(&vault.catalog, &reference, progress)?)
    })?;
    app.library_changed();
    let last = app.read(|vault| Ok(vault.catalog.last_change()?))?;
    let change = last.filter(|last| filled.fields > 0 && last.action == "database_details");
    Ok(FilledDetails { games: filled.games, details: filled.fields, change: change.map(|c| c.id) })
}

/// Takes back one run of Fill in details, and nothing else: a newer change refuses it.
pub fn undo_fill(app: &Arc<App>, change: i64) -> Result<()> {
    app.change(|vault| Ok(engine::manage::undo(vault, change)?))
}

pub fn forget_database_file(app: &App) -> Result<()> {
    lock(&app.database_file).take();
    Ok(())
}

/// Recognition reads the database, and Windows doesn't replace a file that is open. It goes on
/// afterwards, also when nothing was replaced.
fn replace(app: &Arc<App>, work: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    app.hashing.stop();
    let done = work(&path(app));
    if done.is_ok() {
        // The lists say whether there is a database.
        app.library_changed();
    }
    crate::import::recognise_games(app);
    done
}

/// Made by `npm run credits`, already in the shape of `Credit` in `types.ts`.
pub fn credits(_: &App) -> Result<Value> {
    serde_json::from_str(include_str!("../credits.json")).map_err(|e| refused(e.to_string()))
}
