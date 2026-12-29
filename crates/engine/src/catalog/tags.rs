//! The person's own tags. Genres and collections of a source are kept elsewhere.
//! A tag is there as long as a game has it.

use super::undo::Before;
use super::{Catalog, id_list};
use crate::{Error, Result};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tag {
    pub name: String,
    pub games: u64,
}

impl Catalog {
    pub fn tags(&self) -> Result<Vec<Tag>> {
        self.rows(
            "SELECT name, count(*) FROM tags JOIN release_tags ON tag_id = id
             GROUP BY id ORDER BY name COLLATE NOCASE",
            [],
            |r| Ok(Tag { name: r.get(0)?, games: r.get(1)? }),
        )
    }

    /// Gives or takes a tag from one or many games. The last change can be undone.
    pub fn tag(&self, releases: &[i64], name: &str, on: bool) -> Result<()> {
        let name = tag_name(name)?;
        self.batch(|| {
            let changed = self.put_tag(releases, name, on)?;
            self.remember_tag("tag", name, !on, changed)
        })
    }

    fn remember_tag(&self, action: &str, name: &str, had: bool, changed: Vec<i64>) -> Result<()> {
        let mut before = Before::default();
        if !changed.is_empty() {
            before.tags.push((name.to_string(), had, changed));
        }
        self.remember(action, &before)
    }

    /// Returns the releases that changed.
    pub(super) fn put_tag(&self, releases: &[i64], name: &str, on: bool) -> Result<Vec<i64>> {
        let sql = if on {
            self.execute("INSERT INTO tags (name) VALUES (?1) ON CONFLICT DO NOTHING", [name])?;
            "INSERT INTO release_tags (release_id, tag_id)
             SELECT value, (SELECT id FROM tags WHERE name = ?2) FROM json_each(?1) WHERE true
             ON CONFLICT DO NOTHING RETURNING release_id"
        } else {
            "DELETE FROM release_tags WHERE release_id IN (SELECT value FROM json_each(?1))
               AND tag_id = (SELECT id FROM tags WHERE name = ?2) RETURNING release_id"
        };
        let changed = self.rows(sql, (id_list(releases), name), |r| r.get(0))?;
        self.touch(&changed);
        Ok(changed)
    }

    /// Renames a tag. When the new name exists already, the two become one.
    pub fn rename_tag(&self, old: &str, new: &str) -> Result<()> {
        let new = tag_name(new)?;
        self.batch(|| {
            let games = self.tagged(old)?;
            self.forget_undo()?;
            self.put_tag(&games, old, false)?;
            self.execute("DELETE FROM tags WHERE name = ?1", [old])?;
            self.put_tag(&games, new, true)?;
            Ok(())
        })
    }

    /// Takes a tag from every game that has it. No game is deleted.
    pub fn delete_tag(&self, name: &str) -> Result<()> {
        self.batch(|| {
            let changed = self.put_tag(&self.tagged(name)?, name, false)?;
            self.remember_tag("delete_tag", name, true, changed)
        })
    }

    fn tagged(&self, name: &str) -> Result<Vec<i64>> {
        self.rows(
            "SELECT release_id FROM release_tags
             WHERE tag_id = (SELECT id FROM tags WHERE name = ?1)",
            [name],
            |r| r.get(0),
        )
    }

    /// Tags of the releases in a JSON list of ids, as `(release, name)`.
    pub(super) fn tags_of(&self, list: &str) -> Result<Vec<(i64, String)>> {
        self.rows(
            "SELECT release_id, name FROM release_tags JOIN tags ON tags.id = tag_id
             WHERE release_id IN (SELECT value FROM json_each(?1))
             ORDER BY release_id, name COLLATE NOCASE",
            [list],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }
}

fn tag_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() { Err(Error::Invalid("a tag needs a name".into())) } else { Ok(name) }
}
