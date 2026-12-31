//! `library.sqlite`, the one authoritative catalog of a vault. All SQL lives in this
//! module and its children. The search index is derived and can be rebuilt.
//!
//! Every method that writes is one transaction. Wrap several calls in [`Catalog::batch`]
//! to make them one: that is also what makes writing thousands of games fast.

pub mod alternatives;
pub mod compare;
pub mod database_details;
pub mod destinations;
pub mod edits;
pub mod files;
pub mod game_lists;
pub mod lookups;
pub(crate) mod manage;
pub mod matches;
pub mod online;
pub mod operations;
pub mod questions;
pub mod releases;
pub mod saves;
pub mod search;
pub mod seen;
pub mod sources;
pub mod system;
pub mod tags;
pub mod undo;

use crate::{Error, Result};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, Params, Row, Transaction, TransactionBehavior};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

pub const FILE_NAME: &str = "library.sqlite";

/// Migration steps. The index plus one is the schema version.
pub(crate) const MIGRATIONS: &[&str] = &[
    concat!(include_str!("schema.sql"), include_str!("search.sql")),
    // The game lists that were read from a source, with whole paths.
    "CREATE TABLE source_lists (
       source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
       path TEXT NOT NULL,
       PRIMARY KEY (source_id, path)
     ) WITHOUT ROWID;",
    // Games of the vault and files of a source that the person called "Not the same". The
    // other file has no id, so each of its checksums names it, such as `md5:<hex>`.
    "CREATE TABLE not_same (
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       other TEXT NOT NULL,
       PRIMARY KEY (release_id, other)
     ) WITHOUT ROWID;",
    // What the person left out at the last import of a source, and their answers for its
    // folders: JSON of `sources::Remembered`.
    "ALTER TABLE sources ADD COLUMN choices TEXT;",
    // What each step of the last import changed in games that the vault had, as JSON of
    // `undo::ImportChanges`, so that the whole import can be undone until the next one starts.
    "CREATE TABLE import_changes (
       id INTEGER PRIMARY KEY,
       operation_id INTEGER NOT NULL REFERENCES operations(id) ON DELETE CASCADE,
       changes TEXT NOT NULL
     );",
    // A main picture without a source was added by the person, before `add_own_media` marked
    // it as their choice (D-60).
    "UPDATE media SET chosen = 1 WHERE is_main AND source_id IS NULL;",
    // What game databases said of details that were empty, by the database's name (J25.4).
    // `place` 0 filled the field. The others differ from it, in the order of the databases.
    "CREATE TABLE database_details (
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       field TEXT NOT NULL,
       place INTEGER NOT NULL,
       database TEXT NOT NULL,
       value TEXT NOT NULL,
       PRIMARY KEY (release_id, field, place)
     ) WITHOUT ROWID;",
    // Finds a game file by the SHA-1 that a source recorded for it, such as Skyscraper's cache.
    "CREATE INDEX file_hashes_sha1 ON file_hashes(value) WHERE algo = 'sha1';",
    // The person's game lists. One by hand has its games in `list_games`, one by rule has
    // `rule`, JSON of `search::Filter`, and finds its games when asked. `name_key` is the name
    // as drives compare it, so that two lists never become one file in an export.
    // `answer` says whether the person made a list of a source's collection.
    "CREATE TABLE game_lists (
       id INTEGER PRIMARY KEY AUTOINCREMENT,
       name TEXT NOT NULL,
       name_key TEXT NOT NULL UNIQUE,
       rule TEXT
     );
     CREATE TABLE list_games (
       list_id INTEGER NOT NULL REFERENCES game_lists(id) ON DELETE CASCADE,
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       position INTEGER NOT NULL,
       PRIMARY KEY (list_id, release_id)
     ) WITHOUT ROWID;
     CREATE INDEX list_games_release ON list_games(release_id);
     ALTER TABLE source_collections ADD COLUMN answer TEXT;",
    // Destinations that the person asked the vault to remember, as `destinations::Destination`.
    // `apps` is JSON of export requests without games, `choice` JSON of `destinations::Choice`.
    "CREATE TABLE destinations (
       id INTEGER PRIMARY KEY AUTOINCREMENT,
       name TEXT NOT NULL,
       volume TEXT NOT NULL,
       mount TEXT NOT NULL,
       root TEXT NOT NULL,
       apps TEXT NOT NULL,
       choice TEXT NOT NULL,
       token TEXT,
       remembered_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
     );",
    // Games waiting to be looked up at a site online, oldest first, so that a lookup goes on
    // after the app was closed. What a site didn't find, by what it was asked, such as
    // `sha1:<hex>`, is not asked again until `until`.
    "CREATE TABLE online_queue (
       id INTEGER PRIMARY KEY,
       site TEXT NOT NULL,
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       UNIQUE (site, release_id)
     );
     CREATE INDEX online_queue_release ON online_queue(release_id);
     CREATE TABLE online_misses (
       site TEXT NOT NULL,
       asked TEXT NOT NULL,
       until TEXT NOT NULL,
       PRIMARY KEY (site, asked)
     ) WITHOUT ROWID;
     CREATE INDEX online_misses_until ON online_misses(until);",
    // What each remembered destination showed of a game when its changes were last brought
    // back, so that what was played there is added once and a change is told from the vault's.
    // Empty where it can't give it back. `exported_title` is the title the next export writes.
    "CREATE TABLE destination_seen (
       destination_id INTEGER NOT NULL REFERENCES destinations(id) ON DELETE CASCADE,
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       favorite INTEGER,
       play_count INTEGER,
       play_time INTEGER,
       last_played TEXT,
       title TEXT,
       exported_title TEXT,
       PRIMARY KEY (destination_id, release_id)
     ) WITHOUT ROWID;
     CREATE INDEX destination_seen_release ON destination_seen(release_id);",
    // The app whose lists showed it, by its target id. Each app's lists keep values of their
    // own, so another app's say nothing about what was played since. Empty for the vault's own
    // values, noted when a destination is remembered.
    "ALTER TABLE destination_seen ADD COLUMN app TEXT;",
    // The last Find artwork and details, as JSON of `lookups::LookupPlan`, until the next one,
    // and what it found for each game at each site, as JSON of `lookups::Found`, so that its
    // results and Undo outlast closing the app.
    "CREATE TABLE found_lookups (
       id INTEGER PRIMARY KEY,
       plan TEXT NOT NULL,
       state TEXT NOT NULL,
       started_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
     );
     CREATE TABLE found_games (
       lookup_id INTEGER NOT NULL REFERENCES found_lookups(id) ON DELETE CASCADE,
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       site TEXT NOT NULL,
       found TEXT NOT NULL,
       PRIMARY KEY (lookup_id, release_id, site)
     ) WITHOUT ROWID;
     CREATE INDEX found_games_release ON found_games(release_id);",
    // The games chosen for each remembered destination at its last export, and when that was, so
    // that Export counts what waits for it from the vault alone. `changed`: the vault changed the
    // game since. A game deleted from the vault stays until the next export, which takes it
    // away. A destination from before starts with the games it showed.
    "CREATE TABLE destination_games (
       destination_id INTEGER NOT NULL REFERENCES destinations(id) ON DELETE CASCADE,
       release_id INTEGER NOT NULL,
       changed INTEGER NOT NULL DEFAULT 0,
       PRIMARY KEY (destination_id, release_id)
     ) WITHOUT ROWID;
     CREATE INDEX destination_games_release ON destination_games(release_id);
     INSERT INTO destination_games (destination_id, release_id)
       SELECT destination_id, release_id FROM destination_seen;
     CREATE TABLE destination_exports (
       destination_id INTEGER PRIMARY KEY REFERENCES destinations(id) ON DELETE CASCADE,
       exported_at TEXT NOT NULL
     );",
    // What the person deleted among a game's alternatives, so that no import brings it back: a
    // picture by its file and kind, a detail by its value. Both stay in the vault (J22.8).
    // A removed picture is known by its file's SHA-256, or `file:<id>` without one, so that the
    // same bytes are known again after its file went to the computer's bin. `file_id` is the
    // file until then: when the app closes (D-119).
    "CREATE TABLE removed_media (
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       kind TEXT NOT NULL,
       content TEXT NOT NULL,
       file_id INTEGER REFERENCES files(id) ON DELETE SET NULL,
       PRIMARY KEY (release_id, kind, content)
     ) WITHOUT ROWID;
     CREATE INDEX removed_media_file ON removed_media(file_id) WHERE file_id IS NOT NULL;
     CREATE TABLE removed_values (
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       field TEXT NOT NULL,
       value TEXT NOT NULL,
       PRIMARY KEY (release_id, field, value)
     ) WITHOUT ROWID;
     -- The person's own values of a detail that another one took the place of. They stay
     -- among its alternatives until the person removes them.
     CREATE TABLE own_values (
       release_id INTEGER NOT NULL REFERENCES releases(id) ON DELETE CASCADE,
       field TEXT NOT NULL,
       value TEXT NOT NULL,
       PRIMARY KEY (release_id, field, value)
     ) WITHOUT ROWID;
     -- The highest id of a link in `media` that is gone. No new one gets it again, because what
     -- Undo keeps names links by their id: Undo of an import must never take a later picture.
     CREATE TABLE last_media (id INTEGER NOT NULL);
     INSERT INTO last_media SELECT ifnull(max(value), 0)
       FROM import_changes, json_each(import_changes.changes, '$.added_media');
     CREATE TRIGGER last_media_kept AFTER DELETE ON media
       WHEN old.id > (SELECT id FROM last_media)
       BEGIN UPDATE last_media SET id = old.id; END;",
    // Copies of saved games, brought from devices and sources and never written to one (D-113).
    // Each copy stays until the person removes it. `slot` is what the copies of one save share:
    // `game:<release>:<core>:<ending>`, or the place it was found for one of no single game.
    // `newest` marks the copy that counts as the latest of its slot. `save_backups` are the runs that
    // brought them, each with what Undo puts back as JSON of `saves::Undo`. `save_seen` is the
    // fingerprint of each save as a place showed it last, by `destination:<id>` or `source:<id>`.
    // `save_states_left` are the destinations whose save states the person leaves out.
    "CREATE TABLE save_backups (
       id INTEGER PRIMARY KEY,
       origin TEXT NOT NULL,
       came_from TEXT NOT NULL,
       at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
       undo TEXT NOT NULL
     );
     CREATE TABLE saves (
       id INTEGER PRIMARY KEY,
       backup_id INTEGER NOT NULL REFERENCES save_backups(id),
       file_id INTEGER NOT NULL REFERENCES files(id),
       sha256 TEXT NOT NULL,
       release_id INTEGER REFERENCES releases(id) ON DELETE SET NULL,
       system TEXT NOT NULL,
       slot TEXT NOT NULL,
       kind TEXT NOT NULL,
       name TEXT NOT NULL,
       found_at TEXT NOT NULL,
       newest INTEGER NOT NULL DEFAULT 0
     );
     CREATE INDEX saves_release ON saves(release_id);
     CREATE INDEX saves_slot ON saves(slot);
     CREATE INDEX saves_file ON saves(file_id);
     CREATE INDEX saves_backup ON saves(backup_id);
     CREATE TABLE save_seen (
       origin TEXT NOT NULL,
       path TEXT NOT NULL,
       sha256 TEXT NOT NULL,
       PRIMARY KEY (origin, path)
     ) WITHOUT ROWID;
     CREATE TABLE save_states_left (
       destination_id INTEGER PRIMARY KEY REFERENCES destinations(id) ON DELETE CASCADE
     );",
];

/// How many ids one query gets, so that memory stays small in a large vault.
const CHUNK: usize = 500;

pub struct Catalog {
    db: Connection,
    /// What a batch changed, while it runs.
    touched: RefCell<Option<Touched>>,
}

#[derive(Default)]
struct Touched {
    /// Releases whose row in the list and the search index is out of date.
    listing: BTreeSet<i64>,
    /// Releases with something changed that an export writes: files, chosen media or details.
    exported: BTreeSet<i64>,
    /// The destination that the changed values came back from, which shows them already.
    from: Option<i64>,
}

impl Catalog {
    /// An empty catalog for tests.
    pub fn in_memory() -> Result<Catalog> {
        let catalog = Self::prepare(Connection::open_in_memory()?)?;
        catalog.migrate()?;
        Ok(catalog)
    }

    /// Creates the file of a new vault.
    pub(crate) fn create(path: &Path) -> Result<Catalog> {
        let catalog = Self::prepare(Connection::open(path)?)?;
        catalog.migrate()?;
        Ok(catalog)
    }

    /// Opens an existing catalog without changing its schema. Never creates one, because
    /// an empty catalog would look like a vault that lost all its games.
    pub(crate) fn connect(path: &Path) -> Result<Catalog> {
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let catalog = Self::prepare(Connection::open_with_flags(path, flags)?)?;
        match catalog.version()? {
            0 => Err(Error::CatalogDamaged("the file is empty".into())),
            version if version > MIGRATIONS.len() as i64 => Err(Error::NewerVault(version)),
            _ => Ok(catalog),
        }
    }

    /// Every change is on the drive when its transaction ends, because files are renamed and
    /// removed on the strength of it, and because an edit must survive a power cut. macOS
    /// needs `fullfsync` for that.
    ///
    /// The cache of 64 MB holds the inner pages of the indexes of a million files. With the
    /// usual 2 MB, every added file reads some of them from the drive again.
    fn prepare(db: Connection) -> Result<Catalog> {
        db.busy_timeout(Duration::from_secs(30))?;
        db.set_prepared_statement_cache_capacity(64);
        db.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;
             PRAGMA fullfsync = ON; PRAGMA cache_size = -65536;",
        )?;
        Ok(Catalog { db, touched: RefCell::new(None) })
    }

    /// Brings the latest changes from the file beside the catalog into the catalog itself.
    pub(crate) fn fold_log(&self) -> Result<()> {
        Ok(self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?)
    }

    /// Closing the catalog will not touch its files.
    pub(crate) fn leave_log(&self) {
        let _ = self.db.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true);
    }

    fn version(&self) -> Result<i64> {
        Ok(self.db.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub(crate) fn is_older(&self) -> Result<bool> {
        Ok(self.version()? < MIGRATIONS.len() as i64)
    }

    pub(crate) fn migrate(&self) -> Result<()> {
        self.migrate_with(MIGRATIONS)
    }

    fn migrate_with(&self, steps: &[&str]) -> Result<()> {
        for (i, step) in steps.iter().enumerate().skip(self.version()? as usize) {
            let tx = self.db.unchecked_transaction()?;
            tx.execute_batch(step)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Runs `work` as one transaction: all of it is kept or, on an error, nothing.
    /// Batches inside a batch join the outer one, so pass their errors on.
    pub fn batch<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        if !self.db.is_autocommit() && self.touched.borrow().is_some() {
            return work();
        }
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        self.touched.replace(Some(Touched::default()));
        let result = work();
        let touched = self.touched.take().unwrap_or_default();
        let value = result?;
        self.refresh_listing(&Vec::from_iter(touched.listing))?;
        // One that isn't brought up to date yet, such as in a test, has no destinations to tell.
        if !self.is_older()? {
            self.note_changed(&Vec::from_iter(touched.exported), touched.from)?;
        }
        tx.commit()?;
        Ok(value)
    }

    /// Runs `work` inside a batch so that an error takes back only what `work` did.
    pub(crate) fn attempt<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        self.db.execute_batch("SAVEPOINT attempt")?;
        let result = work();
        let end = if result.is_ok() { "" } else { "ROLLBACK TO attempt;" };
        self.db.execute_batch(&format!("{end} RELEASE attempt"))?;
        result
    }

    /// Runs several reads against one unchanging view, while others may write.
    pub fn read<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        if !self.db.is_autocommit() {
            return work();
        }
        let _tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Deferred)?;
        work()
    }

    /// Notes that these releases changed in what an export writes, so that the list and the
    /// search index must be brought up to date and remembered destinations wait.
    fn touch(&self, releases: &[i64]) {
        self.touch_listing(releases);
        self.touch_exported(releases);
    }

    /// Notes that the list and the search index must be brought up to date for these releases.
    /// Nothing that an export writes changed.
    fn touch_listing(&self, releases: &[i64]) {
        if let Some(touched) = self.touched.borrow_mut().as_mut() {
            touched.listing.extend(releases);
        }
    }

    /// Notes that something an export writes changed, which the list doesn't show.
    fn touch_exported(&self, releases: &[i64]) {
        if let Some(touched) = self.touched.borrow_mut().as_mut() {
            touched.exported.extend(releases);
        }
    }

    /// The values that this batch changes came back from this destination.
    fn brought_from(&self, destination: i64) {
        if let Some(touched) = self.touched.borrow_mut().as_mut() {
            touched.from = Some(destination);
        }
    }

    fn execute(&self, sql: &str, params: impl Params) -> Result<usize> {
        Ok(self.db.prepare_cached(sql)?.execute(params)?)
    }

    fn insert(&self, sql: &str, params: impl Params) -> Result<i64> {
        Ok(self.db.prepare_cached(sql)?.insert(params)?)
    }

    fn rows<T>(
        &self,
        sql: &str,
        params: impl Params,
        map: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let rows = statement.query_map(params, map)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn meta(&self, key: &str) -> Result<Option<String>> {
        let found = self.rows("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))?;
        Ok(found.into_iter().next())
    }

    pub(crate) fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])?;
        Ok(())
    }

    pub(crate) fn delete_meta(&self, key: &str) -> Result<()> {
        self.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Writes a consistent copy of the whole catalog, also while others write.
    pub(crate) fn copy_to(&self, path: &Path) -> Result<()> {
        let path = path.to_str().ok_or_else(|| {
            Error::Invalid(format!("the path is not readable text: {}", path.display()))
        })?;
        self.execute("VACUUM INTO ?1", [path])?;
        Ok(())
    }

    /// The time as the catalog writes it.
    pub(crate) fn now(&self) -> Result<String> {
        let now = "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')";
        Ok(self.db.query_row(now, [], |r| r.get(0))?)
    }

    /// UTC time that sorts by name and fits into a file name.
    pub(crate) fn time_for_name(&self, days_ago: u32) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%Y-%m-%dT%H-%M-%fZ', 'now', ?1)",
            [format!("-{days_ago} days")],
            |r| r.get(0),
        )?)
    }

    /// Reads the whole catalog and reports the first damage.
    pub(crate) fn check(&self) -> Result<()> {
        let result: String = self.db.pragma_query_value(None, "integrity_check", |r| r.get(0))?;
        if result == "ok" { Ok(()) } else { Err(Error::CatalogDamaged(result)) }
    }
}

/// Text that goes into a JSON column.
fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| Error::Invalid(e.to_string()))
}

fn from_json<T: DeserializeOwned>(text: &str) -> rusqlite::Result<T> {
    serde_json::from_str(text).map_err(|e| unreadable(e.to_string()))
}

/// A list of ids as one parameter, read with `json_each`.
fn id_list(ids: &[i64]) -> String {
    serde_json::Value::from(ids).to_string()
}

fn unreadable(problem: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, problem.into())
}

/// Reads a column with the name of a `named_enum`.
fn named<T>(row: &Row, column: &str, parse: fn(&str) -> Option<T>) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    parse(&text).ok_or_else(|| unreadable(format!("unknown {column} {text:?}")))
}

#[cfg(test)]
mod tests;
