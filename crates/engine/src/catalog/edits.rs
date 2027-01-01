//! Imported values and the person's own, kept apart.

use super::Catalog;
use super::releases::NewMedia;
use super::undo::Before;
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
    pub(crate) fn value(&self, field: Field, current: FieldValue) -> FieldValue {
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

    /// What the vault shows, and what came before an edit.
    pub(crate) fn now_and_before(&self) -> impl Iterator<Item = &str> {
        [self.shown(), self.imported.as_deref()].into_iter().flatten()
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
#[derive(Debug, Clone, PartialEq)]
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

/// The main file of a kind, and whether the person chose it.
pub(super) type MainMedia = Option<(i64, bool)>;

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
                    // A library that says what a database filled in makes it the library's
                    // value, which Undo of the filling must leave alone.
                    if current.source.is_none() && incoming.source.is_some() {
                        self.forget_undo()?;
                        self.put_field(release, field, &incoming.value(field, current))?;
                    }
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
                self.edit_one(release, field, edit, &mut before)?;
            }
            self.remember(field.as_str(), &before)?;
            Ok(())
        })
    }

    /// Changes several details of one game together: all of them or none.
    pub fn edit_details(&self, release: i64, edits: &[(Field, Edit)]) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            for (field, edit) in edits {
                self.edit_one(release, *field, edit, &mut before)?;
            }
            self.remember("details", &before)?;
            Ok(())
        })
    }

    fn edit_one(&self, release: i64, field: Field, edit: &Edit, before: &mut Before) -> Result<()> {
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
        Ok(())
    }

    /// Makes a file the person's choice for `kind`, which may be another kind than its own: a
    /// screenshot can become the cover. The others stay in the vault. Returns the game.
    pub fn choose_main_media(&self, media: i64, kind: MediaType) -> Result<i64> {
        self.batch(|| {
            let found = self.rows(
                "SELECT release_id, file_id, region, language, disc, source_id FROM media
                 WHERE id = ?1",
                [media],
                |r| {
                    let new = NewMedia {
                        file: r.get("file_id")?,
                        kind,
                        region: r.get("region")?,
                        language: r.get("language")?,
                        disc: r.get("disc")?,
                        source: r.get("source_id")?,
                        smaller: false,
                    };
                    Ok((r.get("release_id")?, new))
                },
            )?;
            let Some((release, new)) = found.first() else {
                return Err(Error::Invalid(format!("there is no media {media}")));
            };
            let mut before = Before::default();
            self.link_main_media(*release, new, &mut before)?;
            self.remember("main_media", &before)?;
            Ok(*release)
        })
    }

    pub(crate) fn main_media(&self, release: i64, kind: MediaType) -> Result<MainMedia> {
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
        main: MainMedia,
    ) -> Result<()> {
        self.touch(&[release]);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::files::FileKind;
    use crate::catalog::releases::NewRelease;
    use crate::testing::{details, game, listed_file, media};

    /// A game whose title came from a source, with that source.
    fn orbit() -> (Catalog, i64, i64) {
        let catalog = Catalog::in_memory().unwrap();
        let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
        let details = details(Some(source), &[(Field::Title, "Orbit")]);
        let id = catalog.add_release(&NewRelease { details, ..game("nes", "") }).unwrap();
        (catalog, source, id)
    }

    fn title(catalog: &Catalog, id: i64) -> Option<String> {
        catalog.field(id, Field::Title).unwrap().shown().map(String::from)
    }

    fn import(catalog: &Catalog, id: i64, source: i64, values: &[(Field, &str)]) -> Vec<Conflict> {
        catalog.merge_fields(id, &details(Some(source), values)).unwrap()
    }

    #[test]
    fn a_change_in_the_source_is_taken_over_without_an_edit() {
        let (catalog, source, id) = orbit();
        assert_eq!(import(&catalog, id, source, &[(Field::Title, "Orbit Deluxe")]), []);
        assert_eq!(title(&catalog, id).unwrap(), "Orbit Deluxe");
    }

    #[test]
    fn an_edit_survives_the_same_import() {
        let (catalog, source, id) = orbit();
        catalog.edit(&[id], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
        assert_eq!(import(&catalog, id, source, &[(Field::Title, "Orbit")]), []);
        assert_eq!(title(&catalog, id).unwrap(), "My Orbit");
    }

    #[test]
    fn an_edit_and_a_new_source_value_are_both_kept_as_a_conflict() {
        let (catalog, source, id) = orbit();
        catalog.edit(&[id], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
        let conflict = Conflict {
            field: Field::Title,
            shown: Some("My Orbit".into()),
            incoming: "Orbit Deluxe".into(),
            personal: true,
        };
        assert_eq!(import(&catalog, id, source, &[(Field::Title, "Orbit Deluxe")]), [conflict]);
        let kept = catalog.field(id, Field::Title).unwrap();
        assert_eq!(
            (kept.imported.unwrap(), kept.edited.unwrap()),
            ("Orbit".into(), "My Orbit".into())
        );
    }

    #[test]
    fn a_cleared_title_stays_cleared() {
        let (catalog, source, id) = orbit();
        catalog.edit(&[id], Field::Title, &Edit::Clear).unwrap();
        assert_eq!(import(&catalog, id, source, &[(Field::Title, "Orbit")]), []);
        assert_eq!(title(&catalog, id), None);
    }

    #[test]
    fn a_missing_value_is_filled_and_remembers_its_source() {
        let (catalog, _, id) = orbit();
        let other = catalog.add_source("folders", None, "/more").unwrap();
        assert_eq!(import(&catalog, id, other, &[(Field::Genre, "Puzzle")]), []);
        let genre = catalog.field(id, Field::Genre).unwrap();
        assert_eq!((genre.shown(), genre.source), (Some("Puzzle"), Some(other)));
    }

    #[test]
    fn a_cleared_description_stays_cleared_after_the_same_library_again() {
        let (catalog, source, id) = orbit();
        let text = [(Field::Description, "A trip around a small moon.")];
        import(&catalog, id, source, &text);
        catalog.edit(&[id], Field::Description, &Edit::Clear).unwrap();
        assert_eq!(import(&catalog, id, source, &text), []);
        assert_eq!(catalog.field(id, Field::Description).unwrap().shown(), None);
    }

    #[test]
    fn a_detail_the_source_no_longer_has_is_kept() {
        let (catalog, source, id) = orbit();
        import(&catalog, id, source, &[(Field::Genre, "Puzzle")]);
        assert_eq!(title(&catalog, id).unwrap(), "Orbit");
    }

    #[test]
    fn two_sources_that_disagree_are_a_conflict() {
        let (catalog, _, id) = orbit();
        let other = catalog.add_source("folders", None, "/more").unwrap();
        let conflicts = import(&catalog, id, other, &[(Field::Title, "Orbit!")]);
        assert!(!conflicts[0].personal);
        assert_eq!(title(&catalog, id).unwrap(), "Orbit");
    }

    #[test]
    fn a_title_guessed_from_the_file_name_gives_way_to_any_source() {
        let catalog = Catalog::in_memory().unwrap();
        let id = catalog.add_release(&game("nes", "orbit_final")).unwrap();
        let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
        assert_eq!(import(&catalog, id, source, &[(Field::Title, "Orbit")]), []);
        let guess = details(None, &[(Field::Title, "orbit_final")]);
        assert_eq!(catalog.merge_fields(id, &guess).unwrap(), []);
        assert_eq!(title(&catalog, id).unwrap(), "Orbit");
    }

    #[test]
    fn use_the_original_returns_the_imported_title() {
        let (catalog, _, id) = orbit();
        catalog.edit(&[id], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
        catalog.edit(&[id], Field::Title, &Edit::UseOriginal).unwrap();
        assert_eq!(title(&catalog, id).unwrap(), "Orbit");
    }

    #[test]
    fn an_unmarked_favourite_is_not_marked_again_by_the_source() {
        let (catalog, source, id) = orbit();
        import(&catalog, id, source, &[(Field::Favorite, "true")]);
        catalog.edit(&[id], Field::Favorite, &Edit::Set("false".into())).unwrap();
        import(&catalog, id, source, &[(Field::Favorite, "true")]);
        assert_eq!(catalog.field(id, Field::Favorite).unwrap().shown(), Some("false"));
    }

    #[test]
    fn dates_and_ratings_keep_their_precision_and_raw_text() {
        let (catalog, source, id) = orbit();
        let mut incoming =
            details(Some(source), &[(Field::ReleaseDate, "1998"), (Field::Rating, "0")]);
        incoming.raw.insert(Field::Rating, "0%".into());
        catalog.merge_fields(id, &incoming).unwrap();
        let release = &catalog.releases(&[id]).unwrap()[0];
        assert_eq!(release.shown(Field::ReleaseDate), Some("1998"));
        assert_eq!(release.shown(Field::Rating), Some("0"));
        assert_eq!(release.fields[&Field::Rating].raw.as_deref(), Some("0%"));

        let unrated = catalog.add_release(&game("nes", "Comet")).unwrap();
        assert_eq!(catalog.field(unrated, Field::Rating).unwrap().shown(), None);
    }

    #[test]
    fn the_chosen_cover_stays_and_the_others_are_kept() {
        let (catalog, _, id) = orbit();
        let link = |name: &str| {
            let path = format!("media/nes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            catalog.add_media(id, &media(file, MediaType::Cover)).unwrap()
        };
        let (first, second) = (link("one"), link("two"));
        assert_eq!(catalog.main_media(id, MediaType::Cover).unwrap(), Some((first, false)));
        catalog.choose_main_media(second, MediaType::Cover).unwrap();
        link("three");
        assert_eq!(catalog.main_media(id, MediaType::Cover).unwrap(), Some((second, true)));
        assert_eq!(catalog.releases(&[id]).unwrap()[0].media.len(), 3);

        let change = catalog.last_change().unwrap().unwrap();
        catalog.undo(change.id).unwrap();
        assert_eq!(catalog.main_media(id, MediaType::Cover).unwrap(), Some((first, false)));
    }

    #[test]
    fn a_screenshot_becomes_the_cover_and_stays_a_screenshot() {
        let (catalog, _, id) = orbit();
        let file = listed_file(&catalog, FileKind::Media, "media/nes/screenshots/a.png", 1);
        let shot = catalog.add_media(id, &media(file, MediaType::Screenshot)).unwrap();
        assert_eq!(catalog.choose_main_media(shot, MediaType::Cover).unwrap(), id);
        let kinds = |catalog: &Catalog| {
            let release = catalog.releases(&[id]).unwrap().remove(0);
            release.media.iter().map(|m| (m.kind, m.file.id, m.is_main)).collect::<Vec<_>>()
        };
        assert_eq!(
            kinds(&catalog),
            [(MediaType::Cover, file, true), (MediaType::Screenshot, file, true)]
        );
        catalog.undo(catalog.last_change().unwrap().unwrap().id).unwrap();
        assert_eq!(kinds(&catalog), [(MediaType::Screenshot, file, true)]);
    }

    #[test]
    fn several_details_are_undone_together() {
        let (catalog, _, id) = orbit();
        let edits =
            [(Field::Title, Edit::Set("My Orbit".into())), (Field::Genre, Edit::Set("Fun".into()))];
        catalog.edit_details(id, &edits).unwrap();
        assert_eq!(title(&catalog, id).unwrap(), "My Orbit");
        catalog.undo(catalog.last_change().unwrap().unwrap().id).unwrap();
        assert_eq!(title(&catalog, id).unwrap(), "Orbit");
        assert_eq!(catalog.field(id, Field::Genre).unwrap().shown(), None);
    }
}
