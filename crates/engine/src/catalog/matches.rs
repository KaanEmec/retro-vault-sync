//! What the game database said about the games.

use super::{Catalog, id_list, to_json};
use crate::Result;
use std::collections::{HashMap, HashSet};

/// The entry of a game database that a release was recognised as.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Match {
    pub database: String,
    pub list: String,
    pub version: String,
    pub entry: String,
    /// `sha1`, `md5`, `crc32`, `serial`, `name`, or [`ANSWER`].
    pub algo: String,
    pub verified: bool,
}

/// A match by name that the person accepted. Unlike a name alone, it fills details.
pub const ANSWER: &str = "answer";

/// How many databases a game remembers being looked up in.
const KEPT_LOOKUPS: usize = 8;

impl Match {
    /// Whether the game's file is the entry's by its checksum. A serial, a name and the person's
    /// answer say no such thing, and neither does an arcade archive that shares only some of its
    /// files with the set, which is unverified.
    pub fn by_checksum(&self) -> bool {
        matches!(self.algo.as_str(), "sha1" | "md5" | "crc32")
            && (self.verified || !self.names_a_set())
    }

    /// Whether the entry is the name of an arcade set, such as `sf2`, and not of a game.
    pub fn names_a_set(&self) -> bool {
        matches!(self.database.as_str(), "arcade" | "mame")
    }
}

impl Catalog {
    /// A game that becomes another entry loses the details that databases filled in for the
    /// one before. The next filling brings those of the new one. An arcade set is the same in
    /// every list.
    pub fn set_match(&self, release: i64, found: &Match) -> Result<()> {
        let is_other = |old: &Match| match old.names_a_set() && found.names_a_set() {
            true => old.entry != found.entry,
            false => {
                (&old.database, &old.list, &old.entry)
                    != (&found.database, &found.list, &found.entry)
            }
        };
        if self.matches(&[release])?.get(&release).is_some_and(is_other) {
            self.drop_database_values(release)?;
        }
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

    /// Releases that weren't looked up in one of these game databases yet. A database that is
    /// gone asks for nothing, so removing one changes no game.
    pub(crate) fn releases_to_look_up(&self, databases: &[String]) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE NOT EXISTS
               (SELECT 1 FROM lookups l WHERE l.release_id = id AND NOT EXISTS
                  (SELECT 1 FROM json_each(?1) WHERE instr(l.database, value) = 0)) ORDER BY id",
            [to_json(&databases)?],
            |r| r.get(0),
        )
    }

    /// Those of the releases that were looked up before, in some database, since their files or
    /// console last changed.
    pub fn looked_up(&self, releases: &[i64]) -> Result<HashSet<i64>> {
        let found: Vec<i64> = self.rows(
            "SELECT release_id FROM lookups WHERE release_id IN (SELECT value FROM json_each(?1))",
            [id_list(releases)],
            |r| r.get(0),
        )?;
        Ok(found.into_iter().collect())
    }

    /// Keeps the databases that the game was looked up in before, too, so that a vault used on
    /// two computers with different files isn't looked up again at each change. Old versions
    /// of the project's database drop out after a few.
    pub(crate) fn set_looked_up(&self, release: i64, databases: &[String]) -> Result<()> {
        let before: Vec<String> =
            self.rows("SELECT database FROM lookups WHERE release_id = ?1", [release], |r| {
                r.get(0)
            })?;
        let mut all = databases.to_vec();
        for id in before.iter().flat_map(|ids| ids.split(' ')) {
            if !id.is_empty() && !all.iter().any(|known| known == id) {
                all.push(id.to_string());
            }
        }
        all.truncate(databases.len().max(KEPT_LOOKUPS));
        let sql = "INSERT OR REPLACE INTO lookups (release_id, database) VALUES (?1, ?2)";
        self.execute(sql, (release, all.join(" ")))?;
        Ok(())
    }

    /// Notes that a game of the vault and another file are not the same game. `other` names
    /// the file by each of its checksums.
    pub fn set_not_same(&self, release: i64, other: &[String]) -> Result<()> {
        self.execute(
            "INSERT OR IGNORE INTO not_same SELECT ?1, value FROM json_each(?2)",
            (release, to_json(&other)?),
        )?;
        Ok(())
    }

    /// The games that the person called "Not the same" as some file.
    pub fn not_same_releases(&self) -> Result<HashSet<i64>> {
        let ids: Vec<i64> =
            self.rows("SELECT DISTINCT release_id FROM not_same", [], |r| r.get(0))?;
        Ok(ids.into_iter().collect())
    }

    /// Whether the person said that they are not the same. One checksum that agrees is enough.
    pub fn is_not_same(&self, release: i64, other: &[String]) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM not_same WHERE release_id = ?1
               AND other IN (SELECT value FROM json_each(?2)) LIMIT 1",
            (release, to_json(&other)?),
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// The system and the name of the started file of every ordinary game, to find games by
    /// name.
    pub(crate) fn game_names(&self) -> Result<Vec<(i64, String, String)>> {
        self.rows(
            "SELECT r.id, r.system, (SELECT f.name FROM release_files f WHERE f.release_id = r.id
                                     ORDER BY f.is_entry DESC, f.position LIMIT 1) AS name
             FROM releases r WHERE r.kind = 'game' AND name IS NOT NULL ORDER BY r.id",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }
}
