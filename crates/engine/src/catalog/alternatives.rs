//! A game's alternatives: the pictures of a kind beside the main one, and what its sources and
//! game databases said of a detail beside the value it shows. The person chooses which one is
//! used and deletes those they don't want (D-101, D-111). Deleting keeps every file and value in
//! the vault, and no import brings a deleted one back. Each is one change that Undo takes back.

use super::undo::Before;
use super::{Catalog, named};
use crate::{Error, Result};
use formats::model::{Field, MediaType, Provided};
use serde::{Deserialize, Serialize};

/// A value of a detail, with where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueAlternative {
    pub value: String,
    /// What the game shows.
    pub current: bool,
    /// The source that gave it. `None` for the person's own value and a database's.
    pub source: Option<i64>,
    /// The site that gave it to the source and when, or the game database that gave it.
    pub provided: Option<Provided>,
}

/// A link of a picture, video or manual to its game, as Undo puts it back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct MediaLink {
    id: i64,
    release: i64,
    file: i64,
    kind: MediaType,
    region: Option<String>,
    language: Option<String>,
    disc: Option<u32>,
    source: Option<i64>,
}

impl Catalog {
    /// The values of a detail: the shown one, the imported one, each source's own and its
    /// alternatives, and what game databases said, each once. Those the person deleted are left
    /// out, unless the game shows it.
    pub fn value_alternatives(&self, release: i64, field: Field) -> Result<Vec<ValueAlternative>> {
        let current = self.field(release, field)?;
        let shown = current.shown();
        let mut found: Vec<ValueAlternative> = Vec::new();
        let mut add = |value: &str, source: Option<i64>, provided: Option<Provided>| {
            match found.iter_mut().find(|known| known.value == value) {
                // The person's own value tells where it came from, when it is a site's.
                Some(known) if known.source.is_none() && known.provided.is_none() => {
                    (known.source, known.provided) = (source, provided);
                }
                Some(_) => {}
                None => found.push(ValueAlternative {
                    value: value.to_string(),
                    current: shown == Some(value),
                    source,
                    provided,
                }),
            }
        };
        let records = self.records(release)?;
        if let Some(edited) = current.edited.as_deref().filter(|_| !current.cleared) {
            add(edited, None, None);
        }
        if let Some(imported) = &current.imported {
            let record = records.iter().filter(|(source, _)| Some(*source) == current.source);
            let provided = record.into_iter().find_map(|(_, r)| r.provided.get(&field)).cloned();
            add(imported, current.source, provided);
        }
        for (source, record) in &records {
            if let Some(value) = record.fields.get(&field) {
                add(value, Some(*source), record.provided.get(&field).cloned());
            }
            for other in record.alternatives.fields.iter().filter(|other| other.field == field) {
                add(&other.value, Some(*source), Some(other.provided.clone()));
            }
        }
        let databases = self.rows(
            "SELECT database, value FROM database_details WHERE release_id = ?1 AND field = ?2
             ORDER BY place",
            (release, field.as_str()),
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (by, value) in databases {
            add(&value, None, Some(Provided { by, ..Provided::default() }));
        }
        let removed: Vec<String> = self.rows(
            "SELECT value FROM removed_values WHERE release_id = ?1 AND field = ?2",
            (release, field.as_str()),
            |r| r.get(0),
        )?;
        found.retain(|known| known.current || !removed.contains(&known.value));
        Ok(found)
    }

    /// Makes a value the one that a detail shows: the imported one again, or another as the
    /// person's own, which no import replaces.
    pub fn choose_value(&self, release: i64, field: Field, value: &str) -> Result<()> {
        self.batch(|| {
            let old = self.field(release, field)?;
            let edited = (old.imported.as_deref() != Some(value)).then(|| value.to_string());
            let new = super::edits::FieldValue { edited, cleared: false, ..old.clone() };
            if new != old {
                self.put_field(release, field, &new)?;
                let before = Before { fields: vec![(release, field, old)], ..Before::default() };
                self.remember("choose_value", &before)?;
            }
            Ok(())
        })
    }

    /// Deletes a value from a detail's alternatives. It stays where it is kept, such as the
    /// imported value, so the vault loses nothing. The shown value can't be deleted.
    pub fn remove_value(&self, release: i64, field: Field, value: &str) -> Result<()> {
        self.batch(|| {
            if self.field(release, field)?.shown() == Some(value) {
                return Err(Error::Refused("choose another value before deleting this one".into()));
            }
            let added = self.execute(
                "INSERT OR IGNORE INTO removed_values (release_id, field, value) VALUES (?1, ?2, ?3)",
                (release, field.as_str(), value),
            )?;
            let removed_values = vec![(release, field, value.to_string())];
            let before = Before { removed_values, ..Before::default() };
            if added > 0 { self.remember("remove_value", &before) } else { Ok(()) }
        })
    }

    /// Whether the person deleted this value from the detail's alternatives.
    pub(crate) fn is_removed_value(&self, release: i64, field: Field, value: &str) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM removed_values WHERE release_id = ?1 AND field = ?2 AND value = ?3",
            (release, field.as_str(), value),
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Unlinks a picture, video or manual from its game. The file stays in the vault, and no
    /// import links it to the game as this kind again. When it was the main one, the oldest
    /// other of its kind takes its place. Returns the game.
    pub fn remove_media(&self, media: i64) -> Result<i64> {
        self.batch(|| {
            let found = self.rows(
                "SELECT id, release_id, file_id, kind, region, language, disc, source_id
                 FROM media WHERE id = ?1",
                [media],
                |r| {
                    Ok(MediaLink {
                        id: r.get("id")?,
                        release: r.get("release_id")?,
                        file: r.get("file_id")?,
                        kind: named(r, "kind", MediaType::parse)?,
                        region: r.get("region")?,
                        language: r.get("language")?,
                        disc: r.get("disc")?,
                        source: r.get("source_id")?,
                    })
                },
            )?;
            let Some(link) = found.into_iter().next() else {
                return Err(Error::Invalid(format!("there is no media {media}")));
            };
            let main = self.main_media(link.release, link.kind)?;
            self.execute("DELETE FROM media WHERE id = ?1", [media])?;
            self.ensure_main_media(link.release, link.kind)?;
            self.execute(
                "INSERT OR IGNORE INTO removed_media (release_id, file_id, kind) VALUES (?1, ?2, ?3)",
                (link.release, link.file, link.kind.as_str()),
            )?;
            self.touch(&[link.release]);
            let release = link.release;
            let before = Before {
                main_media: vec![(release, link.kind, main)],
                removed_media: vec![link],
                ..Before::default()
            };
            self.remember("remove_media", &before)?;
            Ok(release)
        })
    }

    /// Whether the person deleted this file from the game's media of this kind.
    pub(crate) fn is_removed_media(
        &self,
        release: i64,
        file: i64,
        kind: MediaType,
    ) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM removed_media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
            (release, file, kind.as_str()),
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Puts back what [`Catalog::remove_media`] and [`Catalog::remove_value`] deleted. The main
    /// file of a kind follows from `main_media` of the same change.
    pub(super) fn restore_removed(
        &self,
        media: &[MediaLink],
        values: &[(i64, Field, String)],
    ) -> Result<()> {
        for link in media {
            self.execute(
                "INSERT INTO media (id, release_id, file_id, kind, region, language, disc, source_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                (
                    link.id,
                    link.release,
                    link.file,
                    link.kind.as_str(),
                    &link.region,
                    &link.language,
                    link.disc,
                    link.source,
                ),
            )?;
            self.execute(
                "DELETE FROM removed_media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
                (link.release, link.file, link.kind.as_str()),
            )?;
            self.touch(&[link.release]);
        }
        for (release, field, value) in values {
            self.execute(
                "DELETE FROM removed_values WHERE release_id = ?1 AND field = ?2 AND value = ?3",
                (release, field.as_str(), value),
            )?;
        }
        Ok(())
    }
}

impl MediaLink {
    pub(super) fn release(&self) -> i64 {
        self.release
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::edits::Edit;
    use crate::catalog::files::FileKind;
    use crate::catalog::releases::NewRelease;
    use crate::testing::{details, game, listed_file, media};
    use formats::model::{OtherValue, SourceEntry};

    /// Orbit with the genre `Action` from a scraper's cache, which also kept `Shooter` of
    /// another site, and `Arcade` from a game database.
    fn orbit() -> (Catalog, i64) {
        let catalog = Catalog::in_memory().unwrap();
        let source = catalog.add_source("skyscraper-cache", None, "/cache").unwrap();
        let details = details(Some(source), &[(Field::Genre, "Action")]);
        let id = catalog.add_release(&NewRelease { details, ..game("snes", "Orbit") }).unwrap();
        let site = |by: &str| Provided { by: by.into(), ..Provided::default() };
        let mut record = SourceEntry { key: "snes/orbit".into(), ..SourceEntry::default() };
        record.fields.insert(Field::Genre, "Action".into());
        record.provided.insert(Field::Genre, site("screenscraper"));
        let shooter =
            OtherValue { field: Field::Genre, value: "Shooter".into(), provided: site("igdb") };
        record.alternatives.fields.push(shooter);
        catalog.keep_record(source, Some(id), &record).unwrap();
        catalog
            .execute(
                "INSERT INTO database_details (release_id, field, place, database, value)
                 VALUES (?1, 'genre', 0, 'No-Intro', 'Arcade')",
                [id],
            )
            .unwrap();
        (catalog, id)
    }

    fn values(catalog: &Catalog, id: i64) -> Vec<(String, bool, Option<String>)> {
        let found = catalog.value_alternatives(id, Field::Genre).unwrap();
        let by = |found: &ValueAlternative| found.provided.as_ref().map(|p| p.by.clone());
        found.iter().map(|found| (found.value.clone(), found.current, by(found))).collect()
    }

    fn undo(catalog: &Catalog) {
        catalog.undo(catalog.last_change().unwrap().unwrap().id).unwrap();
    }

    #[test]
    fn a_detail_lists_every_value_once_with_where_it_came_from() {
        let (catalog, id) = orbit();
        let site = |value: &str, current, by: &str| (value.into(), current, Some(by.into()));
        let all = [
            site("Action", true, "screenscraper"),
            site("Shooter", false, "igdb"),
            site("Arcade", false, "No-Intro"),
        ];
        assert_eq!(values(&catalog, id), all);
        catalog.edit(&[id], Field::Genre, &Edit::Set("Space".into())).unwrap();
        let shown = values(&catalog, id);
        assert_eq!(shown[0], ("Space".into(), true, None), "the person's own value");
        assert_eq!(shown[1], site("Action", false, "screenscraper"));
    }

    #[test]
    fn choosing_a_value_is_the_persons_choice_and_can_be_undone() {
        let (catalog, id) = orbit();
        catalog.choose_value(id, Field::Genre, "Shooter").unwrap();
        let genre = catalog.field(id, Field::Genre).unwrap();
        assert_eq!((genre.shown(), genre.imported.as_deref()), (Some("Shooter"), Some("Action")));
        assert!(genre.is_personal(), "no import replaces it");
        assert_eq!(values(&catalog, id)[0], ("Shooter".into(), true, Some("igdb".into())));
        catalog.choose_value(id, Field::Genre, "Action").unwrap();
        assert!(!catalog.field(id, Field::Genre).unwrap().is_personal(), "the original again");
        undo(&catalog);
        assert_eq!(catalog.field(id, Field::Genre).unwrap().shown(), Some("Shooter"));
    }

    #[test]
    fn a_deleted_value_is_left_out_until_undo_and_the_shown_one_stays() {
        let (catalog, id) = orbit();
        assert!(matches!(catalog.remove_value(id, Field::Genre, "Action"), Err(Error::Refused(_))));
        catalog.remove_value(id, Field::Genre, "Shooter").unwrap();
        let left: Vec<String> = values(&catalog, id).into_iter().map(|(v, ..)| v).collect();
        assert_eq!(left, ["Action", "Arcade"]);
        assert!(catalog.is_removed_value(id, Field::Genre, "Shooter").unwrap());
        let change = catalog.last_change().unwrap().unwrap();
        assert_eq!((change.action.as_str(), change.games), ("remove_value", 1));
        undo(&catalog);
        assert_eq!(values(&catalog, id).len(), 3);
        assert!(!catalog.is_removed_value(id, Field::Genre, "Shooter").unwrap());
    }

    #[test]
    fn deleting_the_main_picture_keeps_its_file_and_undo_brings_it_back_as_chosen() {
        let (catalog, id) = orbit();
        let link = |name: &str| {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            (catalog.add_media(id, &media(file, MediaType::Cover)).unwrap(), file)
        };
        let ((first, file), (second, _)) = (link("one"), link("two"));
        catalog.choose_main_media(first, MediaType::Cover).unwrap();
        let files = catalog.file_count().unwrap();

        assert_eq!(catalog.remove_media(first).unwrap(), id);
        assert_eq!(catalog.main_media(id, MediaType::Cover).unwrap(), Some((second, false)));
        assert_eq!(catalog.file_count().unwrap(), files, "the file stays in the vault");
        assert!(catalog.is_removed_media(id, file, MediaType::Cover).unwrap());
        let change = catalog.last_change().unwrap().unwrap();
        assert_eq!((change.action.as_str(), change.games), ("remove_media", 1));

        undo(&catalog);
        assert_eq!(catalog.main_media(id, MediaType::Cover).unwrap(), Some((first, true)));
        assert_eq!(catalog.releases(&[id]).unwrap()[0].media.len(), 2);
        assert!(!catalog.is_removed_media(id, file, MediaType::Cover).unwrap());
    }
}
