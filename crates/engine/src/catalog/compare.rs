//! What a backup holds, and what the person has changed since.

use super::Catalog;
use crate::{Error, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// Details, tags and answers that differ between the catalog and the backup, each once.
const CHANGES: &str = "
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
        EXCEPT SELECT id, state FROM backup.questions))";

impl Catalog {
    /// Games in a catalog file, which stays as it is.
    pub(crate) fn count_games(path: &Path) -> Result<u64> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(path, flags)?;
        Ok(db.query_row("SELECT count(*) FROM listing", [], |r| r.get(0))?)
    }

    /// How many of the person's own changes a backup doesn't have.
    pub(crate) fn changes_since(&self, backup: &Path) -> Result<u64> {
        let path = backup.to_str().ok_or_else(|| {
            Error::Invalid(format!("the path is not readable text: {}", backup.display()))
        })?;
        self.db.execute("ATTACH ?1 AS backup", [path])?;
        let count = self.db.query_row(CHANGES, [], |r| r.get(0));
        self.db.execute("DETACH backup", [])?;
        Ok(count?)
    }
}
