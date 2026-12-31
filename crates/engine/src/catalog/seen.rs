//! What each remembered destination showed of a game when its changes were last brought back,
//! so that what was played there is added to the vault once.

use super::edits::FieldValue;
use super::questions::NewQuestion;
use super::undo::Before;
use super::{Catalog, id_list};
use crate::Result;
use crate::export::Scope;
use formats::model::Field;
use std::collections::HashMap;

/// A destination's own values of one game. `None` where it can't give one back.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub favorite: Option<bool>,
    pub play_count: Option<i64>,
    pub play_time: Option<i64>,
}

/// A detail as the vault shows it, from a row of `release_fields`.
const SHOWN: &str = "SELECT CASE WHEN cleared THEN NULL ELSE COALESCE(edited, imported) END
                     FROM release_fields WHERE release_id = releases.id AND field = ";

impl Catalog {
    /// Notes the vault's values as shown at a new destination: an export just wrote them there,
    /// and plays that another destination brings back later must not count again.
    pub(super) fn note_vault_values(&self, destination: i64, scope: &Scope) -> Result<()> {
        let sql = format!(
            "INSERT OR IGNORE INTO destination_seen
               (destination_id, release_id, favorite, play_count, play_time)
             SELECT ?1, id, COALESCE(lower(({SHOWN}'favorite')) = 'true', 0),
               COALESCE(CAST(({SHOWN}'play_count') AS INTEGER), 0),
               COALESCE(CAST(({SHOWN}'play_time') AS INTEGER), 0)
             FROM releases
             WHERE (system IN (SELECT value FROM json_each(?2))
                    OR id IN (SELECT value FROM json_each(?3)))
               AND id NOT IN (SELECT value FROM json_each(?4))"
        );
        let systems = serde_json::Value::from(scope.systems.clone()).to_string();
        let (added, removed) = (id_list(&scope.added), id_list(&scope.removed));
        self.execute(&sql, (destination, systems, added, removed))?;
        Ok(())
    }

    /// What a destination showed of these games last, by game.
    pub(crate) fn seen(&self, destination: i64, releases: &[i64]) -> Result<HashMap<i64, Seen>> {
        let found = self.rows(
            "SELECT * FROM destination_seen
             WHERE destination_id = ?1 AND release_id IN (SELECT value FROM json_each(?2))",
            (destination, id_list(releases)),
            |r| {
                let seen = Seen {
                    favorite: r.get("favorite")?,
                    play_count: r.get("play_count")?,
                    play_time: r.get("play_time")?,
                };
                Ok((r.get("release_id")?, seen))
            },
        )?;
        Ok(found.into_iter().collect())
    }

    /// These details of these games, by game and detail. A detail that isn't stored is missing.
    pub(crate) fn details(
        &self,
        releases: &[i64],
        fields: &[Field],
    ) -> Result<HashMap<(i64, Field), FieldValue>> {
        let names: Vec<&str> = fields.iter().map(|field| field.as_str()).collect();
        let found = self.rows(
            "SELECT * FROM release_fields WHERE release_id IN (SELECT value FROM json_each(?1))
               AND field IN (SELECT value FROM json_each(?2))",
            (id_list(releases), serde_json::Value::from(names).to_string()),
            |r| {
                let field: String = r.get("field")?;
                Ok((r.get("release_id")?, Field::parse(&field), FieldValue::from_row(r)?))
            },
        )?;
        let known = found.into_iter().filter_map(|(id, field, value)| Some(((id, field?), value)));
        Ok(known.collect())
    }

    /// Takes values that a destination gave back as the person's own, notes what it showed and
    /// asks the questions: one change, which Undo takes back. What it showed stays noted after an
    /// Undo, so that the same plays don't come back. Returns how many questions are new.
    pub(crate) fn bring_back(
        &self,
        destination: i64,
        taken: &[(i64, Field, String)],
        seen: &[(i64, Seen)],
        asked: &[NewQuestion],
    ) -> Result<usize> {
        self.batch(|| {
            let mut before = Before::default();
            for (release, field, value) in taken {
                let old = self.field(*release, *field)?;
                let new = FieldValue { edited: Some(value.clone()), cleared: false, ..old.clone() };
                if new != old {
                    self.put_field(*release, *field, &new)?;
                    before.fields.push((*release, *field, old));
                }
            }
            for (release, seen) in seen {
                self.execute(
                    "INSERT OR REPLACE INTO destination_seen
                       (destination_id, release_id, favorite, play_count, play_time)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    (destination, release, seen.favorite, seen.play_count, seen.play_time),
                )?;
            }
            let mut new = 0;
            for question in asked {
                new += usize::from(self.ask(question)?);
            }
            self.remember("changes_back", &before)?;
            Ok(new)
        })
    }
}
