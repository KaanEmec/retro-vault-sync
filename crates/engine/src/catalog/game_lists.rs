//! The person's game lists. A list by hand keeps its games in their order. A list by rule keeps
//! the vault's search and filters and finds its games when asked, so a game joins it as soon as
//! it matches. A list only names games: a tag describes them, and a list never changes them.
//!
//! The collections that sources had are offered for review and become lists by hand.

use super::search::{Filter, Sort};
use super::{Catalog, from_json, id_list, to_json};
use crate::file_names::{ANY_DRIVE, composed, key};
use crate::{Error, Result};
use formats::model::SourceCollection;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct GameList {
    pub id: i64,
    pub name: String,
    /// `None` for a list by hand.
    pub rule: Option<Filter>,
    /// The number of games of a list by hand. A list by rule is counted when it is opened, with
    /// [`Catalog::list`], because counting is a search of the whole vault.
    pub games: Option<u64>,
    /// The rule can't be read, such as one from a newer version of the app. The list can be
    /// renamed, deleted or given a new rule, but not opened.
    pub broken: bool,
}

/// A collection of a source that the person hasn't answered yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub source: i64,
    /// The product that had it, such as `es-de`.
    pub product: String,
    pub name: String,
    /// Its games in the vault, in its order.
    pub games: Vec<i64>,
    /// Entries that lead to no game that a list can hold: the source's key of a game that was
    /// left out or removed, or the line of the source that led to no game at all.
    pub unresolved: Vec<String>,
}

impl Catalog {
    /// Every list by name.
    pub fn game_lists(&self) -> Result<Vec<GameList>> {
        self.rows(
            "SELECT id, name, rule, iif(rule IS NULL,
               (SELECT count(*) FROM list_games WHERE list_id = id), NULL)
             FROM game_lists ORDER BY name_key",
            [],
            |r| {
                let rule: Option<String> = r.get(2)?;
                let read = rule.as_deref().map(serde_json::from_str::<Filter>);
                Ok(GameList {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    broken: matches!(read, Some(Err(_))),
                    rule: read.and_then(|read| read.ok()),
                    games: r.get(3)?,
                })
            },
        )
    }

    /// Makes a list by hand, or by rule with `rule`. Returns its id.
    pub fn new_list(&self, name: &str, rule: Option<&Filter>) -> Result<i64> {
        let rule = rule.map(rule_json).transpose()?;
        let name = list_name(name)?;
        self.batch(|| {
            self.refuse_taken(&name, None)?;
            self.insert(
                "INSERT INTO game_lists (name, name_key, rule) VALUES (?1, ?2, ?3)",
                (&name, key(&name, ANY_DRIVE), rule),
            )
        })
    }

    pub fn rename_list(&self, list: i64, name: &str) -> Result<()> {
        let name = list_name(name)?;
        self.batch(|| {
            self.refuse_taken(&name, Some(list))?;
            self.change_list(
                "UPDATE game_lists SET name = ?2, name_key = ?3 WHERE id = ?1",
                (list, &name, key(&name, ANY_DRIVE)),
            )
        })
    }

    /// Gives a list by rule another rule.
    pub fn change_rule(&self, list: i64, rule: &Filter) -> Result<()> {
        let rule = rule_json(rule)?;
        self.batch(|| {
            let by_hand = "SELECT rule IS NULL FROM game_lists WHERE id = ?1";
            if self.rows(by_hand, [list], |r| r.get(0))?.into_iter().next().ok_or_else(gone)? {
                return Err(Error::Refused("a list by hand has no rule".into()));
            }
            self.execute("UPDATE game_lists SET rule = ?2 WHERE id = ?1", (list, rule))?;
            Ok(())
        })
    }

    /// Deletes a list. Its games and their tags stay as they are.
    pub fn delete_list(&self, list: i64) -> Result<()> {
        self.change_list("DELETE FROM game_lists WHERE id = ?1", [list])
    }

    /// The games of a list in its order. A list by rule is in title order.
    pub fn list_games(&self, list: i64) -> Result<Vec<i64>> {
        self.read(|| match self.rule(list)? {
            Some(rule) => self.list_ids(&rule, Sort::Title, false),
            None => self.rows(
                "SELECT release_id FROM list_games WHERE list_id = ?1 ORDER BY position",
                [list],
                |r| r.get(0),
            ),
        })
    }

    /// Adds games at the end of a list by hand. A game that is in it already keeps its place.
    pub fn add_to_list(&self, list: i64, releases: &[i64]) -> Result<()> {
        self.batch(|| {
            self.by_hand(list)?;
            self.execute(
                "INSERT INTO list_games (list_id, release_id, position)
                 SELECT ?1, value, key + 1 +
                   (SELECT coalesce(max(position), 0) FROM list_games WHERE list_id = ?1)
                 FROM json_each(?2) WHERE value IN (SELECT id FROM releases WHERE kind != 'needed')
                 ON CONFLICT DO NOTHING",
                (list, id_list(releases)),
            )?;
            Ok(())
        })
    }

    /// Puts a game of a list by hand at place `to`, counted from 0. The games between move by one,
    /// and no other game changes its place.
    pub fn move_in_list(&self, list: i64, release: i64, to: u64) -> Result<()> {
        self.batch(|| {
            self.by_hand(list)?;
            let at = |sql: &str, param: i64| -> Result<Option<i64>> {
                Ok(self.rows(sql, (list, param), |r| r.get(0))?.into_iter().next())
            };
            let from = at(
                "SELECT position FROM list_games WHERE list_id = ?1 AND release_id = ?2",
                release,
            )?
            .ok_or_else(|| Error::Refused("the game isn't in this list".into()))?;
            let no_place = || Error::Invalid("the list has no such place".into());
            let to = at(
                "SELECT position FROM list_games WHERE list_id = ?1
                 ORDER BY position LIMIT 1 OFFSET ?2",
                i64::try_from(to).map_err(|_| no_place())?,
            )?
            .ok_or_else(no_place)?;
            let (low, high, step) = if to > from { (from + 1, to, -1) } else { (to, from - 1, 1) };
            self.execute(
                "UPDATE list_games SET position = position + ?4
                 WHERE list_id = ?1 AND position BETWEEN ?2 AND ?3",
                (list, low, high, step),
            )?;
            self.execute(
                "UPDATE list_games SET position = ?3 WHERE list_id = ?1 AND release_id = ?2",
                (list, release, to),
            )?;
            Ok(())
        })
    }

    pub fn remove_from_list(&self, list: i64, releases: &[i64]) -> Result<()> {
        self.batch(|| {
            self.by_hand(list)?;
            self.execute(
                "DELETE FROM list_games
                 WHERE list_id = ?1 AND release_id IN (SELECT value FROM json_each(?2))",
                (list, id_list(releases)),
            )?;
            Ok(())
        })
    }

    /// Gives a list by hand exactly these games in this order, as after moving or removing some.
    pub fn set_list_games(&self, list: i64, releases: &[i64]) -> Result<()> {
        self.batch(|| {
            self.by_hand(list)?;
            self.execute("DELETE FROM list_games WHERE list_id = ?1", [list])?;
            self.add_to_list(list, releases)
        })
    }

    /// The collections of sources that wait for a yes or a no, with their games in the vault.
    pub fn list_offers(&self) -> Result<Vec<Offer>> {
        self.offers(None)
    }

    /// The offers, or only the one of this source and collection.
    fn offers(&self, only: Option<(i64, &str)>) -> Result<Vec<Offer>> {
        self.read(|| {
            let collections: Vec<(i64, String, SourceCollection)> = self.rows(
                "SELECT source_id, product, record FROM source_collections
                 JOIN sources ON sources.id = source_id
                 WHERE answer IS NULL AND (?1 IS NULL OR source_id = ?1 AND name = ?2)
                 ORDER BY source_id, name",
                (only.map(|(source, _)| source), only.map(|(_, name)| name)),
                |r| Ok((r.get(0)?, r.get(1)?, from_json(&r.get::<_, String>(2)?)?)),
            )?;
            let mut offers = Vec::with_capacity(collections.len());
            for (source, product, collection) in collections {
                offers.push(self.offer(source, product, collection)?);
            }
            Ok(offers)
        })
    }

    /// Makes a list by hand named `list_name` of a collection that a source had.
    pub fn accept_offer(&self, source: i64, collection: &str, list_name: &str) -> Result<i64> {
        self.batch(|| {
            let offer = self.offers(Some((source, collection)))?.into_iter().next();
            let offer = offer
                .ok_or_else(|| Error::Refused("the collection is no longer offered".into()))?;
            let list = self.new_list(list_name, None)?;
            self.add_to_list(list, &offer.games)?;
            self.answer_offer(source, collection, "accepted")?;
            Ok(list)
        })
    }

    /// Offers the collection no more, until the source has it with other games.
    pub fn decline_offer(&self, source: i64, collection: &str) -> Result<()> {
        self.answer_offer(source, collection, "declined")
    }

    fn answer_offer(&self, source: i64, collection: &str, answer: &str) -> Result<()> {
        let changed = self.execute(
            "UPDATE source_collections SET answer = ?3 WHERE source_id = ?1 AND name = ?2",
            (source, collection, answer),
        )?;
        if changed == 0 {
            return Err(Error::Refused("the source has no such collection".into()));
        }
        Ok(())
    }

    fn offer(&self, source: i64, product: String, collection: SourceCollection) -> Result<Offer> {
        let entries: Vec<(String, Option<i64>)> = self.rows(
            "SELECT entry.value, (
               SELECT release_id FROM source_records JOIN releases ON releases.id = release_id
               WHERE source_id = ?1 AND key = entry.value AND kind != 'needed')
             FROM json_each(?2) AS entry ORDER BY entry.key",
            (source, to_json(&collection.entries)?),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (mut games, mut seen, mut unresolved) = (Vec::new(), HashSet::new(), Vec::new());
        for (entry, game) in entries {
            match game {
                Some(game) if seen.insert(game) => games.push(game),
                Some(_) => {}
                None => unresolved.push(entry),
            }
        }
        unresolved.extend(collection.missing);
        Ok(Offer { source, product, name: collection.name, games, unresolved })
    }

    fn refuse_taken(&self, name: &str, other_than: Option<i64>) -> Result<()> {
        let taken: Vec<String> = self.rows(
            "SELECT name FROM game_lists WHERE name_key = ?1 AND id IS NOT ?2",
            (key(name, ANY_DRIVE), other_than),
            |r| r.get(0),
        )?;
        match taken.first() {
            Some(other) => Err(Error::Refused(format!("another list is called {other}"))),
            None => Ok(()),
        }
    }

    /// The rule of a list, `None` for a list by hand.
    fn rule(&self, list: i64) -> Result<Option<Filter>> {
        let found: Vec<Option<String>> =
            self.rows("SELECT rule FROM game_lists WHERE id = ?1", [list], |r| r.get(0))?;
        let rule = found.into_iter().next().ok_or_else(gone)?;
        let unreadable = |_| Error::Invalid("the rule of this list can't be read".into());
        rule.map(|json| serde_json::from_str(&json).map_err(unreadable)).transpose()
    }

    fn by_hand(&self, list: i64) -> Result<()> {
        match self.rule(list)? {
            Some(_) => Err(Error::Refused("a list by rule finds its games itself".into())),
            None => Ok(()),
        }
    }

    fn change_list(&self, sql: &str, params: impl rusqlite::Params) -> Result<()> {
        if self.execute(sql, params)? == 0 {
            return Err(gone());
        }
        Ok(())
    }
}

fn gone() -> Error {
    Error::Refused("this list is gone".into())
}

/// The longest name of a list in characters. Its file name has room to spare on every drive.
pub const LONGEST_NAME: usize = 64;

/// The name as it is kept: without spaces around it, and with `é` as one letter.
fn list_name(name: &str) -> Result<String> {
    match composed(name.trim()) {
        name if name.is_empty() => Err(Error::Invalid("a list needs a name".into())),
        name if name.chars().count() > LONGEST_NAME => {
            Err(Error::Invalid(format!("a list name has at most {LONGEST_NAME} characters")))
        }
        name => Ok(name),
    }
}

fn rule_json(rule: &Filter) -> Result<String> {
    if rule.among.is_some() {
        return Err(Error::Invalid("a rule can't name single games".into()));
    }
    to_json(rule)
}

#[cfg(test)]
mod tests;
