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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub favorite: Option<bool>,
    pub play_count: Option<i64>,
    pub play_time: Option<i64>,
    pub last_played: Option<String>,
    pub title: Option<String>,
    /// The title that the next export writes there, which is no change when it comes back.
    pub exported_title: Option<String>,
    /// The app whose lists showed them, by its target id. `None` for the vault's own values.
    pub app: Option<String>,
}

/// A detail as the vault shows it, from a row of `release_fields`.
const SHOWN: &str = "SELECT CASE WHEN cleared THEN NULL ELSE COALESCE(edited, imported) END
                     FROM release_fields WHERE release_id = releases.id AND field = ";

impl Catalog {
    /// Notes the vault's values as shown at a new destination: an export just wrote them there,
    /// and plays that another destination brings back later must not count again. Which titles
    /// it wrote with the version behind them isn't known here, so each counts as sent like that.
    pub(super) fn note_vault_values(&self, destination: i64, scope: &Scope) -> Result<()> {
        let sql = format!(
            "INSERT OR IGNORE INTO destination_seen (destination_id, release_id, favorite,
               play_count, play_time, last_played, title, exported_title)
             SELECT ?1, id, COALESCE(lower(({SHOWN}'favorite')) = 'true', 0),
               COALESCE(CAST(({SHOWN}'play_count') AS INTEGER), 0),
               COALESCE(CAST(({SHOWN}'play_time') AS INTEGER), 0),
               ({SHOWN}'last_played'), ({SHOWN}'title'), ({SHOWN}'title')
                 || COALESCE(' (' || nullif(trim(({SHOWN}'revision')), '') || ')', '')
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
                    last_played: r.get("last_played")?,
                    title: r.get("title")?,
                    exported_title: r.get("exported_title")?,
                    app: r.get("app")?,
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
    /// asks the questions: one change, which Undo takes back with its questions. What it showed
    /// stays noted after an Undo, so that the same values don't come back. `seen` holds only
    /// what differs from what was noted. Returns how many questions are new, and the id of the
    /// change when there is one to undo.
    pub(crate) fn bring_back(
        &self,
        destination: i64,
        taken: &[(i64, Field, String)],
        seen: &[(i64, Seen)],
        asked: &[NewQuestion],
    ) -> Result<(usize, Option<i64>)> {
        self.batch(|| {
            self.brought_from(destination);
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
                    "INSERT OR REPLACE INTO destination_seen (destination_id, release_id, favorite,
                       play_count, play_time, last_played, title, exported_title, app)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    (
                        destination,
                        release,
                        seen.favorite,
                        seen.play_count,
                        seen.play_time,
                        &seen.last_played,
                        &seen.title,
                        &seen.exported_title,
                        &seen.app,
                    ),
                )?;
            }
            for question in asked {
                before.asked.extend(self.ask_id(question)?);
            }
            let new = before.asked.len();
            Ok((new, self.remember("changes_back", &before)?))
        })
    }
}
