//! Details that game databases filled in, and which database gave each.

use super::questions::NewQuestion;
use super::undo::Before;
use super::{Catalog, id_list};
use crate::Result;
use formats::model::Field;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A game with details that a database may fill.
#[derive(Debug, Clone, PartialEq)]
pub struct Unfilled {
    pub release: i64,
    pub system: String,
    /// The started file, as the game names it.
    pub file: String,
    /// What the game was recognised as, by content or with the person's yes; a name alone is not
    /// enough.
    pub recognised: Option<Recognised>,
    /// Those of the asked fields that have no value, no edit and were not cleared.
    pub empty: Vec<Field>,
}

/// An entry of a game database, and what it was known by.
#[derive(Debug, Clone, PartialEq)]
pub struct Recognised {
    pub database: String,
    pub entry: String,
    pub algo: String,
}

/// What the databases said of one field of a game, as `(database, value)` in the order in
/// which databases are used.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub release: i64,
    pub field: Field,
    pub values: Vec<(String, String)>,
}

impl Catalog {
    /// Games that lack any of `fields`. A value of a source, an edit and a field that the
    /// person cleared all count as there.
    pub fn unfilled(&self, fields: &[Field]) -> Result<Vec<Unfilled>> {
        let rows = self.rows(
            "SELECT r.id, r.system,
               (SELECT f.name FROM release_files f WHERE f.release_id = r.id
                ORDER BY f.is_entry DESC, f.position LIMIT 1) AS name,
               m.database, m.entry, m.algo,
               (SELECT group_concat(v.field, ' ') FROM release_fields v WHERE v.release_id = r.id
                AND (v.imported IS NOT NULL OR v.edited IS NOT NULL OR v.cleared)) AS taken
             FROM releases r LEFT JOIN matches m ON m.release_id = r.id AND m.algo <> 'name'
             WHERE r.kind <> 'needed' AND name IS NOT NULL ORDER BY r.id",
            [],
            |r| {
                let taken: Option<String> = r.get("taken")?;
                let taken: Vec<&str> = taken.as_deref().unwrap_or_default().split(' ').collect();
                let recognised = match r.get("entry")? {
                    Some(entry) => {
                        let (database, algo) = (r.get("database")?, r.get("algo")?);
                        Some(Recognised { database, entry, algo })
                    }
                    None => None,
                };
                let empty = fields.iter().filter(|f| !taken.contains(&f.as_str())).copied();
                Ok(Unfilled {
                    release: r.get(0)?,
                    system: r.get(1)?,
                    file: r.get(2)?,
                    recognised,
                    empty: empty.collect(),
                })
            },
        )?;
        Ok(rows.into_iter().filter(|game| !game.empty.is_empty()).collect())
    }

    /// Fills each empty field with the first database's value, and keeps the values of the
    /// others that differ from it. A field that has a value, an edit or was cleared meanwhile
    /// stays as it is. Asks those of `questions` that are new. The whole run is one change that
    /// Undo takes back. Returns how many games and fields it filled and questions it asked.
    pub fn fill_from_databases(
        &self,
        found: &[Found],
        questions: &[NewQuestion],
    ) -> Result<(usize, usize, usize)> {
        self.batch(|| {
            let filled = self.fill_found(found)?;
            let fields = filled.iter().map(|(_, releases)| releases.len()).sum();
            let games: HashSet<i64> = filled.iter().flat_map(|(_, r)| r).copied().collect();
            let mut asked = Vec::new();
            for question in questions {
                asked.extend(self.ask_id(question)?);
            }
            let titles = asked.len();
            self.remember("database_details", &Before { filled, asked, ..Before::default() })?;
            Ok((games.len(), fields, titles))
        })
    }

    /// Fills as [`Catalog::fill_from_databases`] does, without its Undo, and returns the fields
    /// that it filled, each with its releases. Find artwork and details keeps its own Undo.
    pub fn fill_found(&self, found: &[Found]) -> Result<Vec<(Field, Vec<i64>)>> {
        self.batch(|| {
            let mut filled: HashMap<Field, Vec<i64>> = HashMap::new();
            for Found { release, field, values } in found {
                let Some((_, first)) = values.first() else { continue };
                let changed = self.execute(
                    "INSERT INTO release_fields (release_id, field, imported) VALUES (?1, ?2, ?3)
                     ON CONFLICT (release_id, field) DO UPDATE
                       SET imported = excluded.imported, imported_raw = NULL, source_id = NULL
                       WHERE imported IS NULL AND edited IS NULL AND NOT cleared",
                    (release, field.as_str(), first),
                )?;
                if changed == 0 {
                    continue;
                }
                self.touch_listed(*release, *field);
                self.execute(
                    "DELETE FROM database_details WHERE release_id = ?1 AND field = ?2",
                    (release, field.as_str()),
                )?;
                let mut kept: Vec<&(String, String)> = Vec::new();
                for found in values {
                    if !kept.iter().any(|(_, value)| *value == found.1) {
                        kept.push(found);
                    }
                }
                for (place, (database, value)) in kept.into_iter().enumerate() {
                    self.execute(
                        "INSERT INTO database_details
                           (release_id, field, place, database, value) VALUES (?1, ?2, ?3, ?4, ?5)",
                        (release, field.as_str(), place, database, value),
                    )?;
                }
                filled.entry(*field).or_default().push(*release);
            }
            let mut filled: Vec<(Field, Vec<i64>)> = filled.into_iter().collect();
            filled.sort();
            Ok(filled)
        })
    }

    /// What the databases said of each detail of a release that still shows the value they
    /// filled in: `(database, value)`, the one shown first, then those that differ from it.
    pub fn database_values(&self, release: i64) -> Result<BTreeMap<Field, Vec<(String, String)>>> {
        let rows = self.rows(
            "SELECT d.field, d.database, d.value FROM database_details d
             WHERE d.release_id = ?1 AND EXISTS (SELECT 1 FROM release_fields v
               JOIN database_details first ON first.release_id = v.release_id
                 AND first.field = v.field AND first.place = 0
               WHERE v.release_id = d.release_id AND v.field = d.field
                 AND v.source_id IS NULL AND v.imported = first.value)
             ORDER BY d.field, d.place",
            [release],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )?;
        let mut values: BTreeMap<Field, Vec<(String, String)>> = BTreeMap::new();
        for (field, database, value) in rows {
            if let Some(field) = Field::parse(&field) {
                values.entry(field).or_default().push((database, value));
            }
        }
        Ok(values)
    }

    /// Empties the fields that a run filled, and forgets what the databases said of them.
    pub(super) fn unfill(&self, filled: &[(Field, Vec<i64>)]) -> Result<()> {
        for (field, releases) in filled {
            for table in ["release_fields", "database_details"] {
                // A value that a library brought or the person changed since stays.
                let unchanged = match table {
                    "release_fields" => "AND source_id IS NULL AND edited IS NULL AND NOT cleared",
                    _ => "",
                };
                self.execute(
                    &format!(
                        "DELETE FROM {table} WHERE field = ?1 {unchanged}
                           AND release_id IN (SELECT value FROM json_each(?2))"
                    ),
                    (field.as_str(), id_list(releases)),
                )?;
            }
            for &release in releases {
                self.touch_listed(release, *field);
            }
        }
        Ok(())
    }

    /// Empties the details of a release that still show what databases filled in.
    pub(super) fn drop_database_values(&self, release: i64) -> Result<()> {
        self.execute(
            "DELETE FROM release_fields WHERE release_id = ?1 AND source_id IS NULL
               AND edited IS NULL AND NOT cleared AND imported = (SELECT d.value
                 FROM database_details d WHERE d.release_id = release_fields.release_id
                   AND d.field = release_fields.field AND d.place = 0)",
            [release],
        )?;
        self.execute("DELETE FROM database_details WHERE release_id = ?1", [release])?;
        self.touch(&[release]);
        Ok(())
    }

    /// Of the details that databases fill, the list and search show only the title, the version
    /// and the genre. Listing a game anew takes as long as reading it, so the others leave it
    /// alone. An export writes them all.
    fn touch_listed(&self, release: i64, field: Field) {
        if matches!(field, Field::Title | Field::Revision | Field::Genre) {
            self.touch(&[release]);
        } else {
            self.touch_exported(&[release]);
        }
    }
}
