//! A game's alternatives: the pictures of a kind beside the main one, and what its sources and
//! game databases said of a detail beside the value it shows. The person chooses which one is
//! used and deletes those they don't want (D-101, D-111). Deleting keeps every file and value in
//! the vault, and no import brings a deleted one back. Each is one change that Undo takes back, a
//! deletion until the app closes, whatever was changed since (D-119).

use super::edits::FieldValue;
use super::files::{StoredFile, stored_file};
use super::questions::QuestionState;
use super::undo::Before;
use super::{CHUNK, Catalog, from_json, id_list, named, to_json};
use crate::{Error, Result};
use formats::model::{Field, MediaType, Provided};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    is_main: bool,
    chosen: bool,
    /// The main one of its kind once this one was gone.
    next_main: i64,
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
        let own: Vec<String> = self.rows(
            "SELECT value FROM own_values WHERE release_id = ?1 AND field = ?2 ORDER BY value",
            (release, field.as_str()),
            |r| r.get(0),
        )?;
        for value in &own {
            add(value, None, None);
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
    /// person's own, which no import replaces. An own value that it takes the place of stays
    /// among the alternatives.
    pub fn choose_value(&self, release: i64, field: Field, value: &str) -> Result<()> {
        self.batch(|| {
            let old = self.field(release, field)?;
            if let Some(edited) = old.edited.as_deref().filter(|own| *own != value) {
                self.execute(
                    "INSERT OR IGNORE INTO own_values (release_id, field, value) VALUES (?1, ?2, ?3)",
                    (release, field.as_str(), edited),
                )?;
            }
            let edited = (old.imported.as_deref() != Some(value)).then(|| value.to_string());
            let new = FieldValue { edited, cleared: false, ..old.clone() };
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
            if added > 0 {
                self.remember("remove_value", &before)?;
            }
            Ok(())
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

    /// Every value that the person deleted from the alternatives of the game's details.
    pub(crate) fn removed_values(&self, release: i64) -> Result<Vec<(Field, String)>> {
        self.rows("SELECT field, value FROM removed_values WHERE release_id = ?1", [release], |r| {
            Ok((named(r, "field", Field::parse)?, r.get("value")?))
        })
    }

    /// Unlinks a picture, video or manual from its game. The file stays in the vault, and no
    /// import links it to the game as this kind again. When it was the main one, the oldest
    /// other of its kind takes its place. The last one of its kind stays. Returns the game.
    pub fn remove_media(&self, media: i64) -> Result<i64> {
        self.batch(|| {
            let found = self.rows(
                "SELECT release_id, file_id, kind, region, language, disc, source_id, is_main,
                   chosen FROM media WHERE id = ?1",
                [media],
                |r| {
                    Ok(MediaLink {
                        id: media,
                        release: r.get("release_id")?,
                        file: r.get("file_id")?,
                        kind: named(r, "kind", MediaType::parse)?,
                        region: r.get("region")?,
                        language: r.get("language")?,
                        disc: r.get("disc")?,
                        source: r.get("source_id")?,
                        is_main: r.get("is_main")?,
                        chosen: r.get("chosen")?,
                        next_main: 0,
                    })
                },
            )?;
            let Some(mut link) = found.into_iter().next() else {
                return Err(Error::Invalid(format!("there is no media {media}")));
            };
            let of_kind: Vec<i64> = self.rows(
                "SELECT id FROM media WHERE release_id = ?1 AND kind = ?2",
                (link.release, link.kind.as_str()),
                |r| r.get(0),
            )?;
            if of_kind.len() < 2 {
                return Err(Error::Refused("a game keeps its last picture of a kind".into()));
            }
            self.execute("DELETE FROM media WHERE id = ?1", [media])?;
            self.ensure_main_media(link.release, link.kind)?;
            link.next_main = self.main_media(link.release, link.kind)?.map_or(0, |(id, _)| id);
            self.execute(
                "INSERT INTO removed_media (release_id, kind, content, file_id)
                 SELECT ?1, ?2, coalesce(sha256, 'file:' || id), id FROM files WHERE id = ?3
                 ON CONFLICT DO UPDATE SET file_id = excluded.file_id",
                (link.release, link.kind.as_str(), link.file),
            )?;
            self.touch(&[link.release]);
            let release = link.release;
            let before = Before { removed_media: vec![link], ..Before::default() };
            self.remember("remove_media", &before)?;
            Ok(release)
        })
    }

    /// The files of removed pictures that nothing uses, for the computer's bin (D-119).
    pub(crate) fn removed_files(&self) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT DISTINCT files.* FROM removed_media r JOIN files ON files.id = r.file_id
             WHERE NOT EXISTS (SELECT 1 FROM media o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM release_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM settings_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM system_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM saves o WHERE o.file_id = files.id)
               AND files.id NOT IN (SELECT json_extract(proposal, '$.file') FROM questions
                 WHERE json_extract(proposal, '$.file') IS NOT NULL
                   AND state IN (?1, ?2))
             ORDER BY files.path",
            // An answered question needs its file no more. An ignored one can be asked again.
            (QuestionState::Open.as_str(), QuestionState::Ignored.as_str()),
            stored_file,
        )
    }

    /// Ends Undo of the removals and leaves their files in the vault. A restored catalog doesn't
    /// know what the one it replaced uses, which can be restored again.
    pub(crate) fn keep_removed_files(&self) -> Result<()> {
        self.batch(|| {
            self.execute("UPDATE removed_media SET file_id = NULL", [])?;
            self.forget_removals()
        })
    }

    /// Whether the person removed this file, or the same bytes, from the game's media of
    /// this kind.
    pub(crate) fn is_removed_media(
        &self,
        release: i64,
        file: i64,
        kind: MediaType,
    ) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM removed_media r JOIN files f ON f.id = ?2
             WHERE r.release_id = ?1 AND r.kind = ?3 AND r.content = coalesce(f.sha256, 'file:' || f.id)",
            (release, file, kind.as_str()),
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// The SHA-256 of every file that the person removed from the game's media of this kind,
    /// also when it is in the computer's bin by now.
    pub(crate) fn removed_contents(&self, release: i64, kind: MediaType) -> Result<Vec<String>> {
        self.rows(
            "SELECT content FROM removed_media WHERE release_id = ?1 AND kind = ?2",
            (release, kind.as_str()),
            |r| r.get(0),
        )
    }

    /// Puts back what [`Catalog::remove_media`] and [`Catalog::remove_value`] deleted as
    /// `change`, a main file as the main one again, unless another one was chosen since.
    pub(super) fn restore_removed(
        &self,
        change: i64,
        media: &[MediaLink],
        values: &[(i64, Field, String)],
    ) -> Result<()> {
        for link in media {
            let there = self.rows(
                "SELECT 1 FROM releases, files WHERE releases.id = ?1 AND files.id = ?2",
                (link.release, link.file),
                |_| Ok(()),
            )?;
            if there.is_empty() {
                return Err(Error::Refused("this change can no longer be undone".into()));
            }
            // It is there already when the person made a screenshot with this file the cover.
            self.execute(
                "INSERT OR IGNORE INTO media
                   (id, release_id, file_id, kind, region, language, disc, source_id)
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
            let id = self.rows(
                "SELECT id FROM media WHERE release_id = ?1 AND kind = ?2 AND file_id = ?3",
                (link.release, link.kind.as_str(), link.file),
                |r| r.get(0),
            )?[0];
            if link.is_main && self.is_main_again(change, link, id)? {
                self.set_main_media(link.release, link.kind, Some((id, link.chosen)))?;
            }
            // Undo of an import can have left the game without a picture of the kind.
            self.ensure_main_media(link.release, link.kind)?;
            self.execute(
                "DELETE FROM removed_media WHERE release_id = ?1 AND kind = ?2 AND file_id = ?3",
                (link.release, link.kind.as_str(), link.file),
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

    /// Whether a removed main picture, back as `id`, is the main one again: only what took its
    /// place by itself gives way. A picture that was chosen since stays, and Undo of that choice
    /// then brings back this one instead of what had taken its place.
    fn is_main_again(&self, change: i64, link: &MediaLink, id: i64) -> Result<bool> {
        let later: Vec<(i64, Before)> = self.rows(
            "SELECT id, before FROM last_change WHERE id > ?1 ORDER BY id",
            [change],
            |r| Ok((r.get(0)?, from_json(&r.get::<_, String>(1)?)?)),
        )?;
        let mut main = link.next_main;
        for (later, mut before) in later {
            if let Some(removed) = before.removed_media.iter().find(|removed| removed.id == main) {
                if !removed.is_main {
                    return Ok(false);
                }
                main = removed.next_main;
            }
            let chosen = before
                .main_media
                .iter_mut()
                .find(|(release, kind, _)| (*release, *kind) == (link.release, link.kind));
            if let Some((_, _, was)) = chosen {
                if was.is_some_and(|(was, _)| was == main) {
                    *was = Some((id, link.chosen));
                    self.execute(
                        "UPDATE last_change SET before = ?2 WHERE id = ?1",
                        (later, to_json(&before)?),
                    )?;
                }
                return Ok(false);
            }
        }
        Ok(self.main_media(link.release, link.kind)? == Some((main, false)))
    }
}

/// What one picture or value is chosen by for many games at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Among {
    /// The library it came from, by its id.
    Source(i64),
    /// The region of a picture, such as `Europe`.
    Region(String),
}

/// What choosing for many games does, by game, before anything changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ForGames {
    /// Games that would use another one.
    pub changes: Vec<i64>,
    /// Games that use it already.
    pub already: Vec<i64>,
    /// Games where the person chose one themselves. They stay as they are (D-60).
    pub own: Vec<i64>,
    /// Games that have none from it.
    pub none: Vec<i64>,
}

impl Catalog {
    /// For each game, the first picture of `kind` that fits `among` and what using it means.
    fn media_choices(
        &self,
        releases: &[i64],
        kind: MediaType,
        among: &Among,
    ) -> Result<(ForGames, Vec<(i64, i64)>)> {
        /// The picture that is in use, and the first one that fits.
        #[derive(Default)]
        struct OfGame {
            main_fits: bool,
            main_chosen: bool,
            first: Option<i64>,
        }
        let mut found: HashMap<i64, OfGame> = HashMap::new();
        for chunk in releases.chunks(CHUNK) {
            let rows: Vec<(i64, i64, bool, bool, bool)> = self.rows(
                "SELECT release_id, id, is_main, chosen, region, source_id FROM media
                 WHERE kind = ?1 AND release_id IN (SELECT value FROM json_each(?2))
                 ORDER BY id",
                (kind.as_str(), id_list(chunk)),
                |r| {
                    let fits = match among {
                        Among::Source(source) => r.get::<_, Option<i64>>(5)? == Some(*source),
                        Among::Region(region) => {
                            r.get::<_, Option<String>>(4)?.as_ref() == Some(region)
                        }
                    };
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, fits))
                },
            )?;
            for (release, media, is_main, chosen, fits) in rows {
                let game = found.entry(release).or_default();
                if is_main {
                    (game.main_fits, game.main_chosen) = (fits, chosen);
                }
                if fits {
                    game.first.get_or_insert(media);
                }
            }
        }
        let mut counts = ForGames::default();
        let mut picks = Vec::new();
        for &release in releases {
            match found.get(&release) {
                Some(game) if game.main_fits => counts.already.push(release),
                Some(OfGame { first: Some(_), main_chosen: true, .. }) => counts.own.push(release),
                Some(&OfGame { first: Some(media), .. }) => {
                    counts.changes.push(release);
                    picks.push((release, media));
                }
                _ => counts.none.push(release),
            }
        }
        Ok((counts, picks))
    }

    /// For each game, the value of `field` that the source itself gives, not one of its
    /// alternatives, and what using it means.
    fn value_choices(
        &self,
        releases: &[i64],
        field: Field,
        source: i64,
    ) -> Result<(ForGames, Vec<(i64, FieldValue)>)> {
        let mut counts = ForGames::default();
        let mut picks = Vec::new();
        for &release in releases {
            let records = self.records(release)?;
            let record =
                records.iter().find(|(id, r)| *id == source && r.fields.contains_key(&field));
            let current = self.field(release, field)?;
            match record.map(|(_, record)| (&record.fields[&field], record)) {
                None => counts.none.push(release),
                Some((value, _)) if current.shown() == Some(value) => counts.already.push(release),
                Some(_) if current.is_personal() => counts.own.push(release),
                // The person doesn't want it.
                Some((value, _)) if self.is_removed_value(release, field, value)? => {
                    counts.none.push(release)
                }
                Some((value, record)) => {
                    counts.changes.push(release);
                    let raw = record.raw.get(&field).cloned();
                    let imported = Some(value.clone());
                    let value = FieldValue { imported, raw, source: Some(source), ..current };
                    picks.push((release, value));
                }
            }
        }
        Ok((counts, picks))
    }

    /// What [`Catalog::choose_media_for`] would do.
    pub fn preview_media_for(
        &self,
        releases: &[i64],
        kind: MediaType,
        among: &Among,
    ) -> Result<ForGames> {
        Ok(self.media_choices(releases, kind, among)?.0)
    }

    /// Makes the first picture of `kind` that fits `among` the main one of each game, apart from
    /// games where the person chose one themselves. It is a choice for now, not a rule that
    /// later imports follow, so it marks none as the person's own and can run again. One Undo
    /// takes it back.
    pub fn choose_media_for(
        &self,
        releases: &[i64],
        kind: MediaType,
        among: &Among,
    ) -> Result<ForGames> {
        self.batch(|| {
            let (counts, picks) = self.media_choices(releases, kind, among)?;
            let mut before = Before::default();
            for (release, media) in picks {
                before.main_media.push((release, kind, self.main_media(release, kind)?));
                self.set_main_media(release, kind, Some((media, false)))?;
                self.touch(&[release]);
            }
            self.remember("choose_for_games", &before)?;
            Ok(counts)
        })
    }

    /// What [`Catalog::choose_values_for`] would do.
    pub fn preview_values_for(
        &self,
        releases: &[i64],
        field: Field,
        source: i64,
    ) -> Result<ForGames> {
        Ok(self.value_choices(releases, field, source)?.0)
    }

    /// Makes the source's value the one each game shows, apart from games where the person has
    /// their own. It becomes the imported value, as if that source had given it, so it is no
    /// choice of the person: it can run again, and imports can change it (D-121). The value it
    /// replaces stays in its source's record. One Undo takes it back.
    pub fn choose_values_for(
        &self,
        releases: &[i64],
        field: Field,
        source: i64,
    ) -> Result<ForGames> {
        self.batch(|| {
            let (counts, picks) = self.value_choices(releases, field, source)?;
            let mut before = Before::default();
            for (release, value) in picks {
                before.fields.push((release, field, self.field(release, field)?));
                self.put_field(release, field, &value)?;
            }
            self.remember("choose_for_games", &before)?;
            Ok(counts)
        })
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
    use crate::catalog::releases::{NewMedia, NewRelease};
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
    fn choosing_for_many_games_counts_first_and_leaves_the_persons_own_choice() {
        let catalog = Catalog::in_memory().unwrap();
        let (card, cache) = (
            catalog.add_source("es-de", None, "/card").unwrap(),
            catalog.add_source("skyscraper-cache", None, "/cache").unwrap(),
        );
        let mut games = Vec::new();
        let link = |id: i64, name: &str, source: Option<i64>| {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            let new = NewMedia { source, ..media(file, MediaType::Cover) };
            catalog.add_media(id, &new).unwrap()
        };
        for title in ["Changes", "Already", "Own", "None"] {
            let id = catalog.add_release(&game("snes", title)).unwrap();
            link(id, &format!("{title} card"), Some(card));
            games.push(id);
        }
        let changes = link(games[0], "Changes cache", Some(cache));
        let already = link(games[1], "Already cache", Some(cache));
        catalog.choose_main_media(already, MediaType::Cover).unwrap();
        link(games[2], "Own cache", Some(cache));
        let own = catalog.releases(&[games[2]]).unwrap()[0].media[0].id;
        catalog.choose_main_media(own, MediaType::Cover).unwrap();

        let among = Among::Source(cache);
        let expected = ForGames {
            changes: vec![games[0]],
            already: vec![games[1]],
            own: vec![games[2]],
            none: vec![games[3]],
        };
        assert_eq!(catalog.preview_media_for(&games, MediaType::Cover, &among).unwrap(), expected);
        let main = |id| catalog.main_media(id, MediaType::Cover).unwrap();
        let before: Vec<_> = games.iter().map(|&id| main(id)).collect();
        assert_eq!(catalog.choose_media_for(&games, MediaType::Cover, &among).unwrap(), expected);
        assert_eq!(main(games[0]), Some((changes, false)), "no lasting choice of the person");
        assert_eq!(main(games[2]), Some((own, true)));
        let change = catalog.last_change().unwrap().unwrap();
        assert_eq!((change.action.as_str(), change.games), ("choose_for_games", 1));
        undo(&catalog);
        assert_eq!(games.iter().map(|&id| main(id)).collect::<Vec<_>>(), before);
    }

    #[test]
    fn choosing_a_sources_value_for_many_games_leaves_an_edit_and_keeps_the_original() {
        let (catalog, orbit) = orbit();
        let cache = catalog.field(orbit, Field::Genre).unwrap().source.unwrap();
        let card = catalog.add_source("es-de", None, "/card").unwrap();
        let details = details(Some(card), &[(Field::Genre, "Puzzle")]);
        let comet = catalog.add_release(&NewRelease { details, ..game("snes", "Comet") }).unwrap();
        let mut record = SourceEntry { key: "snes/comet".into(), ..SourceEntry::default() };
        record.fields.insert(Field::Genre, "Puzzle".into());
        catalog.keep_record(card, Some(comet), &record).unwrap();
        record.fields.insert(Field::Genre, "Action".into());
        catalog.keep_record(cache, Some(comet), &record).unwrap();
        let edited = catalog.add_release(&game("snes", "Edited")).unwrap();
        record.key = "snes/edited".into();
        catalog.keep_record(cache, Some(edited), &record).unwrap();
        catalog.edit(&[edited], Field::Genre, &Edit::Set("Space".into())).unwrap();
        let none = catalog.add_release(&game("snes", "None")).unwrap();

        let games = [orbit, comet, edited, none];
        let expected = ForGames {
            changes: vec![comet],
            already: vec![orbit],
            own: vec![edited],
            none: vec![none],
        };
        assert_eq!(catalog.preview_values_for(&games, Field::Genre, cache).unwrap(), expected);
        assert_eq!(catalog.choose_values_for(&games, Field::Genre, cache).unwrap(), expected);
        let genre = |id| catalog.field(id, Field::Genre).unwrap();
        assert_eq!(genre(comet).shown(), Some("Action"));
        let listed = catalog.value_alternatives(comet, Field::Genre).unwrap();
        assert_eq!(listed[1].value, "Puzzle", "the original stays among the alternatives");
        assert_eq!(genre(edited).shown(), Some("Space"));
        undo(&catalog);
        assert_eq!(genre(comet).shown(), Some("Puzzle"));

        catalog.remove_value(comet, Field::Genre, "Action").unwrap();
        let counts = catalog.choose_values_for(&games, Field::Genre, cache).unwrap();
        assert_eq!((counts.changes, counts.none), (vec![], vec![comet, none]));
        assert_eq!(genre(comet).shown(), Some("Puzzle"), "a removed value isn't brought back");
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
        let back = catalog.releases(&[id]).unwrap().remove(0).media;
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].file.id, back[0].is_main, back[0].chosen), (file, true, true));
        assert!(!catalog.is_removed_media(id, file, MediaType::Cover).unwrap());
    }

    #[test]
    fn the_persons_own_value_stays_an_alternative_when_another_is_chosen() {
        let (catalog, id) = orbit();
        catalog.edit(&[id], Field::Genre, &Edit::Set("Space".into())).unwrap();
        catalog.choose_value(id, Field::Genre, "Action").unwrap();
        catalog.choose_value(id, Field::Genre, "Shooter").unwrap();
        let listed = |catalog: &Catalog| -> Vec<String> {
            values(catalog, id).into_iter().map(|(value, ..)| value).collect()
        };
        assert_eq!(listed(&catalog), ["Shooter", "Space", "Action", "Arcade"]);
        assert_eq!(values(&catalog, id)[1], ("Space".into(), false, None), "the person's own");
        catalog.remove_value(id, Field::Genre, "Space").unwrap();
        assert_eq!(listed(&catalog), ["Shooter", "Action", "Arcade"]);
    }
    #[test]
    fn a_choice_for_many_games_is_no_own_choice_and_can_be_made_again() {
        let (catalog, id) = orbit();
        let other = |root: &str, genre: &str| {
            let source = catalog.add_source("es-de", None, root).unwrap();
            let mut record = SourceEntry { key: "snes/orbit".into(), ..SourceEntry::default() };
            record.fields.insert(Field::Genre, genre.into());
            catalog.keep_record(source, Some(id), &record).unwrap();
            source
        };
        let (b, c) = (other("/b", "Puzzle"), other("/c", "Racing"));
        catalog.choose_values_for(&[id], Field::Genre, b).unwrap();
        let genre = catalog.field(id, Field::Genre).unwrap();
        assert_eq!((genre.shown(), genre.is_personal()), (Some("Puzzle"), false));
        let counts = catalog.preview_values_for(&[id], Field::Genre, c).unwrap();
        assert_eq!((counts.changes, counts.own), (vec![id], vec![]));
        let listed: Vec<String> = values(&catalog, id).into_iter().map(|(v, ..)| v).collect();
        assert!(listed.contains(&"Action".to_string()), "the cache's value stays: {listed:?}");
    }

    #[test]
    fn undoing_a_removal_after_another_picture_was_added_keeps_both() {
        let (catalog, id) = orbit();
        let other = catalog.add_release(&game("snes", "Comet")).unwrap();
        let link = |game: i64, name: &str| {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            catalog.add_media(game, &media(file, MediaType::Cover)).unwrap()
        };
        let (_, newest) = (link(id, "one"), link(id, "two"));
        catalog.remove_media(newest).unwrap();
        link(other, "comet");
        undo(&catalog);
        let count = |game| catalog.releases(&[game]).unwrap()[0].media.len();
        assert_eq!((count(id), count(other)), (2, 1));
    }

    /// D-119: a removal can be undone until the app closes, whatever else was changed since.
    #[test]
    fn every_removal_can_be_undone_after_other_changes() {
        let (catalog, id) = orbit();
        let covers: Vec<i64> = ["one", "two", "three", "four"]
            .iter()
            .map(|name| {
                let path = format!("media/snes/covers/{name}.png");
                let file = listed_file(&catalog, FileKind::Media, &path, 1);
                catalog.add_media(id, &media(file, MediaType::Cover)).unwrap();
                file
            })
            .collect();
        let linked = || catalog.releases(&[id]).unwrap().remove(0).media;
        let link = |file| linked().iter().find(|m| m.file.id == file).unwrap().id;
        let main = || linked().iter().find(|m| m.is_main).unwrap().file.id;
        let last = || catalog.last_change().unwrap().unwrap().id;

        let mut removals = Vec::new();
        for file in [covers[0], covers[1]] {
            catalog.remove_media(link(file)).unwrap();
            removals.push(last());
        }
        catalog.remove_value(id, Field::Genre, "Shooter").unwrap();
        removals.push(last());
        catalog.edit(&[id], Field::Title, &Edit::Set("Orbit 2".into())).unwrap();
        let edit = last();
        catalog.undo(removals[1]).unwrap();
        assert_eq!(main(), covers[1], "in use again");
        catalog.undo(removals[2]).unwrap();
        assert_eq!(values(&catalog, id).len(), 3);
        assert_eq!(last(), edit, "the last change can still be undone");

        catalog.choose_main_media(link(covers[3]), MediaType::Cover).unwrap();
        catalog.undo(removals[0]).unwrap();
        assert_eq!((linked().len(), main()), (4, covers[3]), "the later choice stays");
        catalog.undo(last()).unwrap();
        assert_eq!(main(), covers[0], "as before every removal");
        assert!(catalog.changes().unwrap().is_empty());
        assert!(matches!(catalog.undo(removals[0]), Err(Error::Refused(_))));
    }

    /// Undo of a removal takes a picture's place back from what took it by itself, never from a
    /// later choice, in whatever order the person undoes things.
    #[test]
    fn undoing_a_removal_leaves_a_later_choice_for_many_games() {
        let (catalog, id) = orbit();
        let cache = catalog.add_source("skyscraper-cache", None, "/other").unwrap();
        let link = |name: &str, source: Option<i64>| {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            let new = NewMedia { source, ..media(file, MediaType::Cover) };
            catalog.add_media(id, &new).unwrap()
        };
        let (one, two, three) = (link("one", None), link("two", None), link("three", Some(cache)));
        let main = || catalog.main_media(id, MediaType::Cover).unwrap().unwrap().0;
        let last = || catalog.last_change().unwrap().unwrap().id;
        let choose = || {
            catalog.choose_media_for(&[id], MediaType::Cover, &Among::Source(cache)).unwrap();
            last()
        };

        catalog.remove_media(one).unwrap();
        let removal = last();
        let bulk = choose();
        catalog.undo(removal).unwrap();
        assert_eq!(main(), three, "the later choice stays");
        catalog.undo(bulk).unwrap();
        assert_eq!(main(), one, "in use before both");

        // The second one took the first one's place by itself, and was then removed too.
        catalog.remove_media(one).unwrap();
        let first = last();
        catalog.remove_media(two).unwrap();
        let second = last();
        catalog.undo(first).unwrap();
        assert_eq!(main(), one);
        catalog.undo(second).unwrap();
        assert_eq!(main(), one);
        assert_eq!(catalog.releases(&[id]).unwrap()[0].media.len(), 3);
    }

    /// Undo of an import and the lists it keeps name links by their id.
    #[test]
    fn the_id_of_a_link_that_is_gone_is_never_given_again() {
        let (catalog, id) = orbit();
        let link = |game: i64, name: &str| {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            catalog.add_media(game, &media(file, MediaType::Cover)).unwrap()
        };
        let (_, two) = (link(id, "one"), link(id, "two"));
        catalog.remove_media(two).unwrap();
        let three = link(id, "three");
        assert!(three > two);
        undo(&catalog);
        let ids: Vec<i64> =
            catalog.releases(&[id]).unwrap()[0].media.iter().map(|m| m.id).collect();
        assert!(ids.contains(&two), "back under its own id: {ids:?}");
        // The same when a game takes its links along.
        catalog.remove(&[id], &[]).unwrap();
        let other = catalog.add_release(&game("snes", "Comet")).unwrap();
        assert!(link(other, "comet") > three);
    }

    /// J22.8 needs no other answer for a hundred thousand ticked games than for ten.
    #[test]
    fn a_choice_for_many_ticked_games_takes_time_by_their_number_only() {
        let catalog = Catalog::in_memory().unwrap();
        let cache = catalog.add_source("skyscraper-cache", None, "/cache").unwrap();
        let mut games = Vec::new();
        let add = |n: usize| {
            let id = catalog.add_release(&game("gb", &format!("Game {n}")))?;
            for source in [None, Some(cache)] {
                let path = format!("media/gb/covers/{n} {source:?}.png");
                let file = listed_file(&catalog, FileKind::Media, &path, 1);
                catalog.add_media(id, &NewMedia { source, ..media(file, MediaType::Cover) })?;
            }
            Ok(id)
        };
        catalog.batch(|| (0..4_000).try_for_each(|n| add(n).map(|id| games.push(id)))).unwrap();
        // The shortest of a few, because the machine does other things too.
        let took = |games: &[i64]| {
            let once = |_| {
                let start = std::time::Instant::now();
                let among = Among::Source(cache);
                let found = catalog.preview_media_for(games, MediaType::Cover, &among).unwrap();
                assert_eq!(found.changes.len(), games.len());
                start.elapsed()
            };
            (0..5).map(once).min().unwrap()
        };
        let (few, many) = (took(&games[..400]), took(&games));
        // Ten times the games. Looking through every picture for each game takes a hundred
        // times as long.
        assert!(many < few * 40, "400 games: {few:?}, 4,000 games: {many:?}");
    }

    #[test]
    fn a_removal_from_a_game_that_is_gone_is_refused() {
        let (catalog, id) = orbit();
        for name in ["one", "two"] {
            let path = format!("media/snes/covers/{name}.png");
            let file = listed_file(&catalog, FileKind::Media, &path, 1);
            catalog.add_media(id, &media(file, MediaType::Cover)).unwrap();
        }
        let main = catalog.main_media(id, MediaType::Cover).unwrap().unwrap().0;
        catalog.remove_media(main).unwrap();
        let removal = catalog.last_change().unwrap().unwrap().id;
        catalog.remove(&[id], &[]).unwrap();
        assert!(matches!(catalog.undo(removal), Err(Error::Refused(_))));
    }

    /// The vault's own Undo takes a choice for ticked games back as a whole, long after its
    /// dialog closed.
    #[test]
    fn one_undo_takes_back_a_choice_for_every_ticked_game() {
        let (_dir, vault) = crate::testing::vault();
        let catalog = &vault.catalog;
        let card = catalog.add_source("es-de", None, "/card").unwrap();
        let cache = catalog.add_source("skyscraper-cache", None, "/cache").unwrap();
        let mut games = Vec::new();
        for title in ["Orbit", "Comet", "Kite"] {
            let id = catalog.add_release(&game("snes", title)).unwrap();
            for source in [card, cache] {
                let path = format!("media/snes/covers/{title} {source}.png");
                let file = listed_file(catalog, FileKind::Media, &path, 1);
                let new = NewMedia { source: Some(source), ..media(file, MediaType::Cover) };
                catalog.add_media(id, &new).unwrap();
            }
            games.push(id);
        }
        let mains = || -> Vec<_> {
            games.iter().map(|&id| catalog.main_media(id, MediaType::Cover).unwrap()).collect()
        };
        let before = mains();
        catalog.choose_media_for(&games, MediaType::Cover, &Among::Source(cache)).unwrap();
        assert!(mains().iter().zip(&before).all(|(now, before)| now != before));
        let change = catalog.last_change().unwrap().unwrap();
        assert_eq!((change.action.as_str(), change.games), ("choose_for_games", 3));
        crate::manage::undo(&vault, change.id).unwrap();
        assert_eq!(mains(), before);
        assert_eq!(catalog.last_change().unwrap(), None);
    }

    #[test]
    fn the_last_picture_of_a_kind_is_not_removed_here() {
        let (catalog, id) = orbit();
        let file = listed_file(&catalog, FileKind::Media, "media/snes/covers/one.png", 1);
        let only = catalog.add_media(id, &media(file, MediaType::Cover)).unwrap();
        assert!(matches!(catalog.remove_media(only), Err(Error::Refused(_))));
        assert_eq!(catalog.releases(&[id]).unwrap()[0].media.len(), 1);
    }
}
