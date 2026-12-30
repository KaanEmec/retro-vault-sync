//! What a backup holds, and what came into the vault since.

use super::Catalog;
use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::path::Path;

/// What the catalog has and a backup doesn't.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Later {
    /// The person's edits, tags, answers, game lists and remembered destinations.
    pub changes: u64,
    pub games: u64,
    /// Videos and manuals too.
    pub pictures: u64,
    /// BIOS files and settings.
    pub system_files: u64,
}

/// Details, tags and answers that differ between the catalog and the backup, each once, and what
/// was added. After a restore the ids of games count on from there, so the time tells two apart.
const LATER: &str = "
  WITH
    now_fields AS (SELECT release_id, field, edited, cleared FROM main.release_fields
      WHERE edited IS NOT NULL OR cleared),
    old_fields AS (SELECT release_id, field, edited, cleared FROM backup.release_fields
      WHERE edited IS NOT NULL OR cleared),
    now_tags AS (SELECT release_id, name FROM main.release_tags JOIN main.tags ON id = tag_id),
    old_tags AS (SELECT release_id, name FROM backup.release_tags JOIN backup.tags ON id = tag_id)
  SELECT
    (SELECT count(DISTINCT release_id || ' ' || field) FROM (
      SELECT * FROM (SELECT * FROM now_fields EXCEPT SELECT * FROM old_fields)
      UNION ALL SELECT * FROM (SELECT * FROM old_fields EXCEPT SELECT * FROM now_fields)))
    + (SELECT count(*) FROM (SELECT * FROM now_tags EXCEPT SELECT * FROM old_tags))
    + (SELECT count(*) FROM (SELECT * FROM old_tags EXCEPT SELECT * FROM now_tags))
    + (SELECT count(*) FROM (
        SELECT id, state FROM main.questions WHERE state != 'open'
        EXCEPT SELECT id, state FROM backup.questions)),
    (SELECT count(*) FROM main.listing JOIN main.releases r ON r.id = release_id
      WHERE NOT EXISTS (SELECT 1 FROM backup.releases o
        WHERE o.id = r.id AND o.added_at = r.added_at)),
    (SELECT count(*) FROM (
        SELECT release_id, file_id, kind FROM main.media
        EXCEPT SELECT release_id, file_id, kind FROM backup.media)),
    (SELECT count(*) FROM main.files f WHERE kind IN ('bios', 'settings')
      AND NOT EXISTS (SELECT 1 FROM backup.files o WHERE o.path = f.path AND o.sha256 IS f.sha256))";

/// Game lists whose name, rule or games differ between the catalog and the backup, each once.
const LATER_LISTS: &str = "
  WITH
    now_lists AS (SELECT id, name, rule FROM main.game_lists),
    old_lists AS (SELECT id, name, rule FROM backup.game_lists),
    now_games AS (SELECT list_id, release_id, position FROM main.list_games),
    -- A game that was removed since counts as a game, not as a change of its lists.
    old_games AS (SELECT list_id, release_id, position FROM backup.list_games
      WHERE release_id IN (SELECT id FROM main.releases))
  SELECT count(*) FROM (
    SELECT id FROM (SELECT * FROM now_lists EXCEPT SELECT * FROM old_lists)
    UNION SELECT id FROM (SELECT * FROM old_lists EXCEPT SELECT * FROM now_lists)
    UNION SELECT list_id FROM (SELECT * FROM now_games EXCEPT SELECT * FROM old_games)
    UNION SELECT list_id FROM (SELECT * FROM old_games EXCEPT SELECT * FROM now_games))";

/// Remembered destinations that differ between the catalog and the backup, each once.
const LATER_DESTINATIONS: &str = "
  SELECT count(*) FROM (
    SELECT id FROM (SELECT * FROM main.destinations EXCEPT SELECT * FROM backup.destinations)
    UNION SELECT id FROM (SELECT * FROM backup.destinations EXCEPT SELECT * FROM main.destinations))";

impl Catalog {
    /// Games in a catalog file, which stays as it is.
    pub(crate) fn count_games(path: &Path) -> Result<u64> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(path, flags)?;
        Ok(db.query_row("SELECT count(*) FROM listing", [], |r| r.get(0))?)
    }

    /// What a restore of this backup would take back.
    pub(crate) fn later_than(&self, backup: &Path) -> Result<Later> {
        let path = backup.to_str().ok_or_else(|| {
            Error::Invalid(format!("the path is not readable text: {}", backup.display()))
        })?;
        self.db.execute("ATTACH ?1 AS backup", [path])?;
        let later = self.db.query_row(LATER, [], |r| {
            Ok(Later {
                changes: r.get(0)?,
                games: r.get(1)?,
                pictures: r.get(2)?,
                system_files: r.get(3)?,
            })
        });
        let later = later.and_then(|later| {
            let lists = self.later_in("game_lists", LATER_LISTS)?;
            let destinations = self.later_in("destinations", LATER_DESTINATIONS)?;
            Ok(Later { changes: later.changes + lists + destinations, ..later })
        });
        self.db.execute("DETACH backup", [])?;
        Ok(later?)
    }

    /// Runs `sql`, or counts every row of `table` for a backup from before it.
    fn later_in(&self, table: &str, sql: &str) -> rusqlite::Result<u64> {
        let has_table = "SELECT count(*) FROM backup.sqlite_schema WHERE name = ?1";
        if self.db.query_row(has_table, [table], |r| r.get(0))? {
            self.db.query_row(sql, [], |r| r.get(0))
        } else {
            self.db.query_row(&format!("SELECT count(*) FROM main.{table}"), [], |r| r.get(0))
        }
    }
}
