//! Imported values and the person's own, kept apart.

use super::undo::Before;
use super::{Catalog, named};
use crate::{Error, Result};
use formats::model::{Field, Fields, MediaType};
use rusqlite::Row;
use serde::{Deserialize, Serialize};

/// Details from one source.
#[derive(Debug, Clone, Default)]
pub struct Imported {
    /// `None` when they come from file names or from the app itself.
    pub source: Option<i64>,
    pub values: Fields,
    /// The text as the source had it, for values that were converted.
    pub raw: Fields,
}

impl Imported {
    /// `current` with the imported value replaced and the person's own left alone.
    pub(super) fn value(&self, field: Field, current: FieldValue) -> FieldValue {
        FieldValue {
            imported: self.values.get(&field).cloned(),
            raw: self.raw.get(&field).cloned(),
            source: self.source,
            ..current
        }
    }
}

/// One detail of a release.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FieldValue {
    pub imported: Option<String>,
    pub raw: Option<String>,
    pub source: Option<i64>,
    pub edited: Option<String>,
    /// The person wants no value here. That is not the same as a missing one.
    pub cleared: bool,
}

impl FieldValue {
    pub fn shown(&self) -> Option<&str> {
        if self.cleared { None } else { self.edited.as_deref().or(self.imported.as_deref()) }
    }

    /// Whether the person decided about this detail.
    pub fn is_personal(&self) -> bool {
        self.cleared || self.edited.is_some()
    }

    pub(super) fn from_row(r: &Row) -> rusqlite::Result<FieldValue> {
        Ok(FieldValue {
            imported: r.get("imported")?,
            raw: r.get("imported_raw")?,
            source: r.get("source_id")?,
            edited: r.get("edited")?,
            cleared: r.get("cleared")?,
        })
    }
}

/// What the person does with a detail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edit {
    Set(String),
    /// No value, also after the next import.
    Clear,
    /// Back to the imported value.
    UseOriginal,
}

/// An incoming value that was not taken over.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub field: Field,
    /// What the vault shows. `None` when the person cleared it.
    pub shown: Option<String>,
    pub incoming: String,
    /// `true` against a personal edit, `false` against the value of another source.
    pub personal: bool,
}

impl Catalog {
    /// Brings in the details of a source, comparing the last import, the person's edit and
    /// the incoming value. Fills gaps and follows changes of the same source. Returns
    /// everything that would replace a personal edit or the value of another source.
    /// Details the source doesn't have stay as they are. Values without a source are
    /// guesses: any source replaces them, and they never compete with one.
    pub fn merge_fields(&self, release: i64, incoming: &Imported) -> Result<Vec<Conflict>> {
        self.batch(|| {
            let mut conflicts = Vec::new();
            for (&field, value) in &incoming.values {
                let current = self.field(release, field)?;
                if current.imported.as_ref() == Some(value) {
                    continue;
                }
                let agrees = current.edited.as_ref() == Some(value);
                let replaces = current.imported.is_none()
                    || current.source.is_none()
                    || current.source == incoming.source;
                if replaces && (agrees || !current.is_personal()) {
                    // Undo would bring back the value from before this import.
                    self.forget_undo()?;
                    self.put_field(release, field, &incoming.value(field, current))?;
                } else if !agrees && incoming.source.is_some() {
                    conflicts.push(Conflict {
                        field,
                        shown: current.shown().map(String::from),
                        incoming: value.clone(),
                        personal: current.is_personal(),
                    });
                }
            }
            Ok(conflicts)
        })
    }

    /// One detail of a release, empty when nothing is stored.
    pub fn field(&self, release: i64, field: Field) -> Result<FieldValue> {
        let found = self.rows(
            "SELECT * FROM release_fields WHERE release_id = ?1 AND field = ?2",
            (release, field.as_str()),
            FieldValue::from_row,
        )?;
        Ok(found.into_iter().next().unwrap_or_default())
    }

    pub(super) fn put_field(&self, release: i64, field: Field, value: &FieldValue) -> Result<()> {
        self.touch(&[release]);
        self.execute(
            "INSERT OR REPLACE INTO release_fields
               (release_id, field, imported, imported_raw, source_id, edited, cleared)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                release,
                field.as_str(),
                &value.imported,
                &value.raw,
                value.source,
                &value.edited,
                value.cleared,
            ),
        )?;
        Ok(())
    }

    /// Changes one detail of one or many games. The last change can be undone.
    pub fn edit(&self, releases: &[i64], field: Field, edit: &Edit) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            for &release in releases {
                let old = self.field(release, field)?;
                let (edited, cleared) = match edit {
                    Edit::Set(text) if text.trim().is_empty() => (None, true),
                    Edit::Set(text) => (Some(text.clone()), false),
                    Edit::Clear => (None, true),
                    Edit::UseOriginal => (None, false),
                };
                let new = FieldValue { edited, cleared, ..old.clone() };
                if new != old {
                    self.put_field(release, field, &new)?;
                    before.fields.push((release, field, old));
                }
            }
            self.remember(field.as_str(), &before)
        })
    }

    /// Puts an incoming value in the place of both the imported and the personal one.
    pub(super) fn accept_value(
        &self,
        release: i64,
        field: Field,
        accepted: FieldValue,
        before: &mut Before,
    ) -> Result<()> {
        before.fields.push((release, field, self.field(release, field)?));
        self.put_field(release, field, &accepted)
    }

    /// Makes a file the person's choice for its kind. The others stay in the vault.
    pub fn choose_main_media(&self, media: i64) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            self.replace_main_media(media, &mut before)?;
            self.remember("main_media", &before)
        })
    }

    pub(super) fn replace_main_media(&self, media: i64, before: &mut Before) -> Result<()> {
        let found =
            self.rows("SELECT release_id, kind FROM media WHERE id = ?1", [media], |r| {
                Ok((r.get(0)?, named(r, "kind", MediaType::parse)?))
            })?;
        let Some(&(release, kind)) = found.first() else {
            return Err(Error::Invalid(format!("there is no media {media}")));
        };
        before.main_media.push((release, kind, self.main_media(release, kind)?));
        self.set_main_media(release, kind, Some((media, true)))
    }

    /// The main file of a kind, and whether the person chose it.
    pub(super) fn main_media(&self, release: i64, kind: MediaType) -> Result<Option<(i64, bool)>> {
        let found = self.rows(
            "SELECT id, chosen FROM media WHERE release_id = ?1 AND kind = ?2 AND is_main",
            (release, kind.as_str()),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(found.first().copied())
    }

    pub(super) fn set_main_media(
        &self,
        release: i64,
        kind: MediaType,
        main: Option<(i64, bool)>,
    ) -> Result<()> {
        self.execute(
            "UPDATE media SET is_main = 0, chosen = 0 WHERE release_id = ?1 AND kind = ?2",
            (release, kind.as_str()),
        )?;
        if let Some((media, chosen)) = main {
            self.execute(
                "UPDATE media SET is_main = 1, chosen = ?2 WHERE id = ?1",
                (media, chosen),
            )?;
        }
        self.ensure_main_media(release, kind)
    }
}
