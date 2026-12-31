//! The person's own tags. Genres and collections of a source are kept elsewhere.
//! A tag is there as long as a game has it.

use super::undo::Before;
use super::{Catalog, id_list};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub games: u64,
}

impl Catalog {
    pub fn tags(&self) -> Result<Vec<Tag>> {
        self.rows(
            "SELECT id, name, count(*) FROM tags JOIN release_tags ON tag_id = id
             GROUP BY id ORDER BY name COLLATE NOCASE",
            [],
            tag,
        )
    }

    /// Tags of these games, counting only them.
    pub fn tags_among(&self, releases: &[i64]) -> Result<Vec<Tag>> {
        self.rows(
            "SELECT id, name, count(*) FROM tags JOIN release_tags ON tag_id = id
             WHERE release_id IN (SELECT value FROM json_each(?1))
             GROUP BY id ORDER BY name COLLATE NOCASE",
            [id_list(releases)],
            tag,
        )
    }

    pub fn tag_name(&self, id: i64) -> Result<String> {
        let found = self.rows("SELECT name FROM tags WHERE id = ?1", [id], |r| r.get(0))?;
        found.into_iter().next().ok_or_else(|| Error::Refused("this tag is gone".into()))
    }

    /// Gives some tags and takes others, as one change that can be undone.
    pub fn change_tags(&self, releases: &[i64], add: &[String], remove: &[String]) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            let names = add.iter().map(|name| (name, true));
            for (name, on) in names.chain(remove.iter().map(|name| (name, false))) {
                let name = tag_name(name)?;
                let changed = self.put_tag(releases, name, on)?;
                if !changed.is_empty() {
                    before.tags.push((self.spelling(name)?, !on, changed));
                }
            }
            self.remember("tags", &before)?;
            Ok(())
        })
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
            before.tags.push((self.spelling(name)?, had, changed));
        }
        self.remember(action, &before)?;
        Ok(())
    }

    /// The name as it is stored, for Undo.
    fn spelling(&self, name: &str) -> Result<String> {
        let found = self.rows("SELECT name FROM tags WHERE name = ?1", [name], |r| r.get(0))?;
        Ok(found.into_iter().next().unwrap_or_else(|| name.to_string()))
    }

    /// Returns the releases that changed.
    pub(super) fn put_tag(&self, releases: &[i64], name: &str, on: bool) -> Result<Vec<i64>> {
        let sql = if on {
            // A tag that no game has is gone for the person, so a new one is spelled anew.
            self.execute(
                "INSERT INTO tags (name) VALUES (?1) ON CONFLICT DO UPDATE SET name = ?1
                 WHERE NOT EXISTS (SELECT 1 FROM release_tags WHERE tag_id = tags.id)",
                [name],
            )?;
            "INSERT INTO release_tags (release_id, tag_id)
             SELECT value, (SELECT id FROM tags WHERE name = ?2) FROM json_each(?1) WHERE true
             ON CONFLICT DO NOTHING RETURNING release_id"
        } else {
            "DELETE FROM release_tags WHERE release_id IN (SELECT value FROM json_each(?1))
               AND tag_id = (SELECT id FROM tags WHERE name = ?2) RETURNING release_id"
        };
        let changed = self.rows(sql, (id_list(releases), name), |r| r.get(0))?;
        // No app is given the tags. A rule for one counts the games it has instead.
        self.touch_listing(&changed);
        Ok(changed)
    }

    /// Renames a tag. When the new name exists already, the two become one.
    pub fn rename_tag(&self, old: &str, new: &str) -> Result<()> {
        let new = tag_name(new)?;
        self.batch(|| {
            let games = self.tagged(old)?;
            self.forget_undo()?;
            // A list by rule follows its tag.
            self.execute(
                "UPDATE game_lists SET rule = json_set(rule, '$.tag', ?2)
                 WHERE json_extract(rule, '$.tag') = ?1 COLLATE NOCASE",
                [old, new],
            )?;
            self.follow_tag(old, new)?;
            let other = "SELECT 1 FROM tags WHERE name = ?2 AND name != ?1";
            if self.rows(other, [old, new], |_| Ok(()))?.is_empty() {
                // The tag keeps its id, so a list that shows it stays open.
                self.execute("UPDATE tags SET name = ?2 WHERE name = ?1", [old, new])?;
                self.touch_listing(&games);
                return Ok(());
            }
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

fn tag(r: &rusqlite::Row) -> rusqlite::Result<Tag> {
    Ok(Tag { id: r.get(0)?, name: r.get(1)?, games: r.get(2)? })
}

fn tag_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() { Err(Error::Invalid("a tag needs a name".into())) } else { Ok(name) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::edits::Edit;
    use crate::testing::{details, game};
    use formats::model::Field;

    fn games(count: usize) -> (Catalog, Vec<i64>) {
        let catalog = Catalog::in_memory().unwrap();
        let add = || {
            (0..count).map(|i| catalog.add_release(&game("nes", &format!("Game {i}")))).collect()
        };
        let ids = catalog.batch(add).unwrap();
        (catalog, ids)
    }

    fn tags_of(catalog: &Catalog, id: i64) -> Vec<String> {
        catalog.releases(&[id]).unwrap().remove(0).tags
    }

    fn undo_last(catalog: &Catalog) {
        catalog.undo(catalog.last_change().unwrap().unwrap().id).unwrap();
    }

    fn tag(name: &str, games: u64) -> (String, u64) {
        (name.into(), games)
    }

    fn all_tags(catalog: &Catalog) -> Vec<(String, u64)> {
        catalog.tags().unwrap().into_iter().map(|tag| (tag.name, tag.games)).collect()
    }

    #[test]
    fn tagging_a_thousand_games_is_one_change_that_can_be_undone() {
        let (catalog, ids) = games(1000);
        catalog.tag(&ids[..10], "Party", true).unwrap();
        catalog.tag(&ids[..5], "Short", true).unwrap();
        catalog.tag(&ids, "Party", true).unwrap();
        assert_eq!(all_tags(&catalog), [tag("Party", 1000), tag("Short", 5)]);

        undo_last(&catalog);
        assert_eq!(all_tags(&catalog), [tag("Party", 10), tag("Short", 5)]);
        assert_eq!(tags_of(&catalog, ids[0]), ["Party", "Short"]);
        assert_eq!(tags_of(&catalog, ids[7]), ["Party"]);
        assert!(catalog.last_change().unwrap().is_none());
    }

    #[test]
    fn marking_favourites_can_be_undone_for_each_game() {
        let (catalog, ids) = games(3);
        let set = |ids: &[i64], value: &str| {
            catalog.edit(ids, Field::Favorite, &Edit::Set(value.into())).unwrap()
        };
        set(&ids[..1], "true");
        set(&ids, "true");
        undo_last(&catalog);
        let favorite = |id| catalog.field(id, Field::Favorite).unwrap().edited;
        assert_eq!(favorite(ids[0]).as_deref(), Some("true"));
        assert_eq!(favorite(ids[1]), None);
    }

    #[test]
    fn an_old_undo_button_does_not_take_back_a_newer_change() {
        let (catalog, ids) = games(1);
        catalog.tag(&ids, "Party", true).unwrap();
        let old = catalog.last_change().unwrap().unwrap();
        catalog.tag(&ids, "Short", true).unwrap();
        assert!(matches!(catalog.undo(old.id), Err(Error::Refused(_))));
        assert_eq!(tags_of(&catalog, ids[0]), ["Party", "Short"]);
    }

    #[test]
    fn deleting_a_tag_deletes_no_game_and_can_be_undone() {
        let (catalog, ids) = games(3);
        catalog.tag(&ids, "Party", true).unwrap();
        catalog.delete_tag("Party").unwrap();
        assert_eq!(all_tags(&catalog), []);
        assert_eq!(catalog.all_releases().unwrap(), ids);
        undo_last(&catalog);
        assert_eq!(all_tags(&catalog), [tag("Party", 3)]);
    }

    #[test]
    fn a_renamed_tag_joins_one_with_the_same_name() {
        let (catalog, ids) = games(3);
        catalog.tag(&ids[..2], "party", true).unwrap();
        catalog.rename_tag("party", "Party").unwrap();
        assert_eq!(all_tags(&catalog), [tag("Party", 2)]);
        catalog.tag(&ids[1..], "Co-op", true).unwrap();
        catalog.rename_tag("Party", "co-op").unwrap();
        assert_eq!(all_tags(&catalog), [tag("Co-op", 3)]);
    }

    #[test]
    fn a_renamed_tag_keeps_its_id() {
        let (catalog, ids) = games(2);
        catalog.tag(&ids, "Party", true).unwrap();
        let id = catalog.tags().unwrap()[0].id;
        catalog.rename_tag("Party", "Friends").unwrap();
        assert_eq!(catalog.tag_name(id).unwrap(), "Friends");
        assert_eq!(tags_of(&catalog, ids[0]), ["Friends"]);
    }

    #[test]
    fn giving_and_taking_tags_is_undone_together() {
        let (catalog, ids) = games(3);
        catalog.tag(&ids[..1], "Party", true).unwrap();
        catalog.change_tags(&ids, &["Short".into(), "Travel".into()], &["party".into()]).unwrap();
        assert_eq!(all_tags(&catalog), [tag("Short", 3), tag("Travel", 3)]);
        assert_eq!(catalog.last_change().unwrap().unwrap().games, 3);
        undo_last(&catalog);
        assert_eq!(all_tags(&catalog), [tag("Party", 1)]);
        assert_eq!(catalog.tags_among(&ids[1..]).unwrap(), []);
    }

    #[test]
    fn a_deleted_tag_comes_back_as_it_is_written_now() {
        let (catalog, ids) = games(2);
        catalog.tag(&ids, "party", true).unwrap();
        catalog.delete_tag("PARTY").unwrap();
        undo_last(&catalog);
        assert_eq!(all_tags(&catalog), [tag("party", 2)], "undo knows the old spelling");
        catalog.delete_tag("party").unwrap();
        catalog.tag(&ids[..1], "Party", true).unwrap();
        assert_eq!(all_tags(&catalog), [tag("Party", 1)]);
        catalog.tag(&ids[1..], "PARTY", true).unwrap();
        assert_eq!(all_tags(&catalog), [tag("Party", 2)], "a tag in use keeps its spelling");
    }

    #[test]
    fn importing_again_changes_no_tag() {
        let (catalog, ids) = games(1);
        catalog.tag(&ids, "Party", true).unwrap();
        let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
        let again = details(Some(source), &[(Field::Title, "New"), (Field::Genre, "Racing")]);
        catalog.merge_fields(ids[0], &again).unwrap();
        assert_eq!(tags_of(&catalog, ids[0]), ["Party"]);
        assert!(catalog.last_change().unwrap().is_none(), "undo would collide with the import");
    }

    #[test]
    fn a_tag_without_a_name_is_refused() {
        let (catalog, ids) = games(1);
        assert!(matches!(catalog.tag(&ids, "  ", true), Err(Error::Invalid(_))));
    }
}
