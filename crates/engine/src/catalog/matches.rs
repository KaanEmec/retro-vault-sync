//! What the game database said about the games.

use super::{Catalog, id_list};
use crate::Result;
use std::collections::HashMap;

/// The entry of a game database that a release was recognised as.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    pub database: String,
    pub list: String,
    pub version: String,
    pub entry: String,
    /// `sha1`, `md5`, `crc32`, `serial` or `name`.
    pub algo: String,
    pub verified: bool,
}

impl Catalog {
    pub fn set_match(&self, release: i64, found: &Match) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO matches
               (release_id, database, list, version, entry, algo, verified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                release,
                &found.database,
                &found.list,
                &found.version,
                &found.entry,
                &found.algo,
                found.verified,
            ),
        )?;
        Ok(())
    }

    pub fn matches(&self, releases: &[i64]) -> Result<HashMap<i64, Match>> {
        let rows = self.rows(
            "SELECT * FROM matches WHERE release_id IN (SELECT value FROM json_each(?1))",
            [id_list(releases)],
            |r| {
                let found = Match {
                    database: r.get("database")?,
                    list: r.get("list")?,
                    version: r.get("version")?,
                    entry: r.get("entry")?,
                    algo: r.get("algo")?,
                    verified: r.get("verified")?,
                };
                Ok((r.get("release_id")?, found))
            },
        )?;
        Ok(rows.into_iter().collect())
    }

    /// Releases that weren't looked up in this game database yet.
    pub(crate) fn releases_to_look_up(&self, database: &str) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE NOT EXISTS
               (SELECT 1 FROM lookups WHERE release_id = id AND database = ?1) ORDER BY id",
            [database],
            |r| r.get(0),
        )
    }

    pub(crate) fn set_looked_up(&self, release: i64, database: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO lookups (release_id, database) VALUES (?1, ?2)";
        self.execute(sql, (release, database))?;
        Ok(())
    }
}
