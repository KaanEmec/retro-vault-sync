//! Removing games and changing their system. The files are the business of `crate::manage`.

use super::files::{StoredFile, stored_file};
use super::undo::Before;
use super::{Catalog, id_list};
use crate::Result;
use std::collections::BTreeMap;

/// A file that some of the chosen games use.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsedFile {
    pub file: StoredFile,
    /// The chosen games that use it.
    pub releases: Vec<i64>,
    /// Something else needs it too: another game, also one that Undo can give it back to, an
    /// emulator, or a question.
    pub elsewhere: bool,
}

impl Catalog {
    /// Every file of these games, by path, also those of pictures the person removed from them.
    pub(crate) fn files_of(&self, releases: &[i64]) -> Result<Vec<UsedFile>> {
        let rows = self.rows(
            "WITH chosen AS MATERIALIZED (SELECT value AS id FROM json_each(?1)),
             asked AS MATERIALIZED (
               SELECT json_extract(proposal, '$.file') AS file_id, release_id FROM questions
               WHERE json_extract(proposal, '$.file') IS NOT NULL
             ),
             used AS MATERIALIZED (
               SELECT file_id, release_id FROM release_files
                 WHERE release_id IN chosen AND file_id IS NOT NULL
               UNION SELECT file_id, release_id FROM media WHERE release_id IN chosen
               UNION SELECT file_id, release_id FROM removed_media
                 WHERE release_id IN chosen AND file_id IS NOT NULL
               UNION SELECT file_id, release_id FROM settings_files WHERE release_id IN chosen
               UNION SELECT file_id, release_id FROM asked WHERE release_id IN chosen
             )
             SELECT files.*, used.release_id AS used_by,
               EXISTS (SELECT 1 FROM release_files o
                 WHERE o.file_id = files.id AND o.release_id NOT IN chosen)
               OR EXISTS (SELECT 1 FROM media o
                 WHERE o.file_id = files.id AND o.release_id NOT IN chosen)
               OR EXISTS (SELECT 1 FROM settings_files o WHERE o.file_id = files.id
                 AND (o.release_id IS NULL OR o.release_id NOT IN chosen))
               OR EXISTS (SELECT 1 FROM system_files o WHERE o.file_id = files.id)
               OR EXISTS (SELECT 1 FROM saves o WHERE o.file_id = files.id)
               OR files.id IN (SELECT file_id FROM asked
                 WHERE release_id IS NULL OR release_id NOT IN chosen)
               OR EXISTS (SELECT 1 FROM removed_media o
                 WHERE o.file_id = files.id AND o.release_id NOT IN chosen) AS elsewhere
             FROM used JOIN files ON files.id = used.file_id",
            [id_list(releases)],
            |r| Ok((stored_file(r)?, r.get::<_, i64>("used_by")?, r.get("elsewhere")?)),
        )?;
        let mut files: BTreeMap<String, UsedFile> = BTreeMap::new();
        for (file, release, elsewhere) in rows {
            files
                .entry(file.path.clone())
                .or_insert(UsedFile { file, releases: Vec::new(), elsewhere })
                .releases
                .push(release);
        }
        Ok(files.into_values().collect())
    }

    /// Removes games and the files that nothing else needs. What their sources said is kept,
    /// so that the next import knows they were removed on purpose.
    pub(crate) fn remove(&self, releases: &[i64], files: &[i64]) -> Result<()> {
        let list = id_list(releases);
        self.batch(|| {
            self.forget_undo()?;
            let games = self.rows(
                "SELECT DISTINCT game_id FROM releases
                 WHERE id IN (SELECT value FROM json_each(?1))",
                [&list],
                |r| r.get(0),
            )?;
            for sql in [
                "DELETE FROM settings_files WHERE release_id IN (SELECT value FROM json_each(?1))",
                "DELETE FROM releases WHERE id IN (SELECT value FROM json_each(?1))",
            ] {
                self.execute(sql, [&list])?;
            }
            self.execute(
                "DELETE FROM games WHERE id IN (SELECT value FROM json_each(?1))
                 AND NOT EXISTS (SELECT 1 FROM releases WHERE game_id = games.id)",
                [id_list(&games)],
            )?;
            self.execute(
                "DELETE FROM files WHERE id IN (SELECT value FROM json_each(?1))",
                [id_list(files)],
            )?;
            Ok(())
        })
    }

    /// Moves games to another system. Undo can take it back.
    pub(crate) fn set_system(&self, releases: &[i64], system: &str) -> Result<()> {
        self.batch(|| {
            let systems = self.systems_of(releases)?;
            self.put_systems(systems.keys().map(|&id| (id, system)))?;
            self.remember("system", &Before { systems, ..Before::default() })?;
            Ok(())
        })
    }

    /// The system of each of these games, without games that no longer exist.
    pub(crate) fn systems_of(&self, releases: &[i64]) -> Result<BTreeMap<i64, String>> {
        let rows = self.rows(
            "SELECT id, system FROM releases WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(releases)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(rows.into_iter().collect())
    }

    /// The systems that undoing this change would bring back.
    pub(crate) fn systems_before(&self, change: i64) -> Result<BTreeMap<i64, String>> {
        Ok(self.before(change)?.systems)
    }

    pub(super) fn put_systems<'a>(
        &self,
        systems: impl Iterator<Item = (i64, &'a str)>,
    ) -> Result<()> {
        for (release, system) in systems {
            self.execute("UPDATE releases SET system = ?2 WHERE id = ?1", (release, system))?;
            self.touch(&[release]);
        }
        Ok(())
    }
}
