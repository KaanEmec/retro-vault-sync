//! Taking back the person's last change, and each picture or value they removed until the app
//! closes (D-119).

use super::alternatives::MediaLink;
use super::edits::{FieldValue, MainMedia};
use super::files::{StoredFile, stored_file};
use super::matches::Match;
use super::questions::{NewQuestion, QuestionState};
use super::releases::NewMedia;
use super::sources::Remembered;
use super::{Catalog, from_json, id_list, named, to_json};
use crate::{Error, Result};
use formats::model::{Field, MediaType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What a change replaced. Only what really changed is listed.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Before {
    pub fields: Vec<(i64, Field, FieldValue)>,
    /// Tag, whether the releases had it, releases.
    pub tags: Vec<(String, bool, Vec<i64>)>,
    /// Release, kind, main file.
    pub main_media: Vec<(i64, MediaType, MainMedia)>,
    /// Links that the change added.
    pub added_media: Vec<i64>,
    pub questions: Vec<(i64, QuestionState)>,
    /// The system each release had.
    pub systems: BTreeMap<i64, String>,
    /// The match of a game database that each release had.
    pub matches: Vec<(i64, Option<Match>)>,
    /// Fields that game databases filled, each with its releases. They were empty before.
    pub filled: Vec<(Field, Vec<i64>)>,
    /// Questions that the change asked. They go with it.
    pub asked: Vec<i64>,
    /// The newest copy that each save had, by its slot.
    pub newest_saves: Vec<(String, Option<i64>)>,
    /// Links of media that the person deleted.
    pub removed_media: Vec<MediaLink>,
    /// Values that the person deleted from a detail's alternatives.
    pub removed_values: Vec<(i64, Field, String)>,
}

impl Before {
    fn games(&self) -> u64 {
        let fields = self.fields.iter().map(|(game, ..)| game);
        let tags = self.tags.iter().flat_map(|(.., games)| games);
        let media = self.main_media.iter().map(|(game, ..)| game);
        let filled = self.filled.iter().flat_map(|(_, games)| games);
        let systems = self.systems.keys().copied();
        let values = self.removed_values.iter().map(|(game, ..)| *game);
        let removed = self.removed_media.iter().map(MediaLink::release).chain(values);
        let games = fields.chain(tags).chain(media).chain(filled).copied();
        games.chain(systems).chain(removed).collect::<HashSet<_>>().len() as u64
    }
}

/// Removals among a game's alternatives. Nothing that happens later collides with their Undo, so
/// each is kept until the app closes, while any other change is only kept until the next one.
const REMOVALS: &str = "('remove_media', 'remove_value')";

/// The change that Undo would take back.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub id: i64,
    /// Name of the field, `details`, `tag`, `tags`, `delete_tag`, `main_media`, `answers`,
    /// `system`, `database_details`, `choose_value`, `choose_for_games`, `remove_media`
    /// or `remove_value`.
    pub action: String,
    /// Games that Undo would change.
    pub games: u64,
}

impl Catalog {
    /// Keeps what the last change replaced. A change that changed nothing isn't one.
    /// Returns the id of the change, or `None` when nothing changed.
    pub(super) fn remember(&self, action: &str, before: &Before) -> Result<Option<i64>> {
        if *before == Before::default() {
            return Ok(None);
        }
        self.forget_undo()?;
        let id = self.insert(
            "INSERT INTO last_change (action, before) VALUES (?1, ?2)",
            (action, to_json(before)?),
        )?;
        Ok(Some(id))
    }

    /// Must run with every change that a later Undo would collide with: an import that
    /// updates details, removing a game, renaming a tag. Removals stay.
    pub(crate) fn forget_undo(&self) -> Result<()> {
        self.execute(&format!("DELETE FROM last_change WHERE action NOT IN {REMOVALS}"), [])?;
        Ok(())
    }

    /// Ends Undo of the removals, as the app closes.
    pub(crate) fn forget_removals(&self) -> Result<()> {
        self.execute(&format!("DELETE FROM last_change WHERE action IN {REMOVALS}"), [])?;
        Ok(())
    }

    pub fn last_change(&self) -> Result<Option<Change>> {
        Ok(self.changes()?.pop())
    }

    /// The changes that Undo can still take back: the removals, and the last change.
    pub fn changes(&self) -> Result<Vec<Change>> {
        self.rows("SELECT id, action, before FROM last_change ORDER BY id", [], |r| {
            let before: Before = from_json(&r.get::<_, String>(2)?)?;
            Ok(Change { id: r.get(0)?, action: r.get(1)?, games: before.games() })
        })
    }

    /// Takes back the last change, or an earlier removal. `change` is its id, so that an old
    /// Undo button can't take back something newer. A change of system also moved files, so the
    /// window calls `manage::undo`.
    pub(crate) fn undo(&self, change: i64) -> Result<()> {
        self.batch(|| {
            let before = self.before(change)?;
            self.restore(&before)?;
            self.restore_removed(change, &before.removed_media, &before.removed_values)?;
            self.execute("DELETE FROM last_change WHERE id = ?1", [change])?;
            Ok(())
        })
    }

    pub(super) fn before(&self, change: i64) -> Result<Before> {
        let found = self.rows("SELECT before FROM last_change WHERE id = ?1", [change], |r| {
            from_json(&r.get::<_, String>(0)?)
        })?;
        let gone = || Error::Refused("this change can no longer be undone".into());
        found.into_iter().next().ok_or_else(gone)
    }

    fn restore(&self, before: &Before) -> Result<()> {
        // Backwards, in case one change touched the same thing twice.
        for (release, field, value) in before.fields.iter().rev() {
            self.put_field(*release, *field, value)?;
        }
        for (name, had, releases) in before.tags.iter().rev() {
            self.put_tag(releases, name, *had)?;
        }
        let mut lost: Vec<(i64, MediaType)> = Vec::new();
        for &media in &before.added_media {
            let sql = "DELETE FROM media WHERE id = ?1 RETURNING release_id, kind";
            lost.extend(
                self.rows(sql, [media], |r| Ok((r.get(0)?, named(r, "kind", MediaType::parse)?)))?,
            );
        }
        for (release, kind, main) in before.main_media.iter().rev() {
            self.set_main_media(*release, *kind, *main)?;
            self.touch(&[*release]);
        }
        // One that took the place of a removed picture leaves it to another.
        for (release, kind) in lost {
            self.ensure_main_media(release, kind)?;
            self.touch(&[release]);
        }
        self.unfill(&before.filled)?;
        self.put_newest(&before.newest_saves)?;
        self.put_systems(before.systems.iter().map(|(&id, system)| (id, system.as_str())))?;
        for (release, found) in before.matches.iter().rev() {
            match found {
                Some(found) => self.set_match(*release, found)?,
                None => drop(self.execute("DELETE FROM matches WHERE release_id = ?1", [release])?),
            }
        }
        self.execute(
            "DELETE FROM questions WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(&before.asked)],
        )?;
        for state in QuestionState::ALL {
            let ids: Vec<i64> =
                before.questions.iter().filter(|(_, s)| s == state).map(|(id, _)| *id).collect();
            self.execute(
                "UPDATE questions SET state = ?2 WHERE id IN (SELECT value FROM json_each(?1))",
                (id_list(&ids), state.as_str()),
            )?;
        }
        Ok(())
    }
}

/// What an import changed in games that the vault had, and the files it brought, so that the
/// whole import can be taken back until the next one starts. Each step of the import keeps its
/// own, in the transaction that stores it.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ImportChanges {
    /// Release, detail, the value before and the one the import left.
    pub fields: Vec<(i64, Field, FieldValue, FieldValue)>,
    /// Release, kind, main file before and after.
    pub main_media: Vec<(i64, MediaType, MainMedia, MainMedia)>,
    /// Links that the import added.
    pub added_media: Vec<i64>,
    /// Questions that the import asked.
    pub asked: Vec<i64>,
    /// Questions about artwork that the import answered, because its game came, and their state
    /// before.
    pub answered: Vec<(i64, QuestionState)>,
    /// Files that the import put into the vault.
    pub added_files: Vec<i64>,
    /// The source, with what it remembered from the import before this one.
    pub choices: Option<(i64, Remembered)>,
}

impl ImportChanges {
    pub fn is_empty(&self) -> bool {
        *self == ImportChanges::default()
    }

    pub fn extend(&mut self, other: ImportChanges) {
        self.fields.extend(other.fields);
        self.main_media.extend(other.main_media);
        self.added_media.extend(other.added_media);
        self.asked.extend(other.asked);
        self.answered.extend(other.answered);
        self.added_files.extend(other.added_files);
        // What the source remembered before the import's first step.
        if self.choices.is_none() {
            self.choices = other.choices;
        }
    }
}

impl Catalog {
    /// Gives a game a detail from an import.
    pub(crate) fn take_field(
        &self,
        release: i64,
        field: Field,
        value: FieldValue,
        changes: &mut ImportChanges,
    ) -> Result<()> {
        let before = self.field(release, field)?;
        if before == value {
            return Ok(());
        }
        // The person's last change can't be undone over it.
        self.forget_undo()?;
        self.put_field(release, field, &value)?;
        changes.fields.push((release, field, before, value));
        Ok(())
    }

    /// Links a picture, video or manual from an import. `main` makes it the main one of its
    /// kind, and says whether the person chose it. The others stay.
    pub(crate) fn link_imported(
        &self,
        release: i64,
        new: &NewMedia,
        main: Option<bool>,
        changes: &mut ImportChanges,
    ) -> Result<()> {
        let mut before = Before::default();
        let was = self.main_media(release, new.kind)?;
        let media = self.link_media(release, new, &mut before)?;
        if let Some(chosen) = main {
            self.set_main_media(release, new.kind, Some((media, chosen)))?;
        }
        let now = self.main_media(release, new.kind)?;
        if now != was {
            changes.main_media.push((release, new.kind, was, now));
        }
        changes.added_media.extend(before.added_media);
        self.touch(&[release]);
        Ok(())
    }

    /// Asks a question for an import. Returns `false` when the same one was asked before.
    pub(crate) fn ask_for_import(
        &self,
        new: &NewQuestion,
        changes: &mut ImportChanges,
    ) -> Result<bool> {
        let asked = self.ask_id(new)?;
        changes.asked.extend(asked);
        Ok(asked.is_some())
    }

    pub(crate) fn keep_import_changes(
        &self,
        operation: i64,
        changes: &ImportChanges,
    ) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        self.execute(
            "INSERT INTO import_changes (operation_id, changes) VALUES (?1, ?2)",
            (operation, to_json(changes)?),
        )?;
        Ok(())
    }

    /// When the next import starts, the one before can no longer be undone. The new one keeps
    /// an empty first step, which tells it from an import of an earlier version, whose changes
    /// nobody kept.
    pub(crate) fn start_import_changes(&self, operation: i64) -> Result<()> {
        self.execute("DELETE FROM import_changes", [])?;
        self.execute(
            "INSERT INTO import_changes (operation_id, changes) VALUES (?1, ?2)",
            (operation, to_json(&ImportChanges::default())?),
        )?;
        Ok(())
    }

    /// Everything that the steps of an import kept, in their order. `None` for an import that
    /// kept nothing, such as one of an earlier version.
    pub(crate) fn import_changes(&self, operation: i64) -> Result<Option<ImportChanges>> {
        let steps: Vec<ImportChanges> = self.rows(
            "SELECT changes FROM import_changes WHERE operation_id = ?1 ORDER BY id",
            [operation],
            |r| from_json(&r.get::<_, String>(0)?),
        )?;
        if steps.is_empty() {
            return Ok(None);
        }
        let mut all = ImportChanges::default();
        steps.into_iter().for_each(|step| all.extend(step));
        Ok(Some(all))
    }

    /// Remembers the choices of an import's source, and for Undo what it remembered before.
    pub(crate) fn remember_for_import(
        &self,
        operation: i64,
        source: i64,
        remembered: &Remembered,
    ) -> Result<()> {
        let before = self.remembered_choices(source)?;
        let changes = ImportChanges { choices: Some((source, before)), ..ImportChanges::default() };
        self.keep_import_changes(operation, &changes)?;
        self.remember_choices(source, remembered)
    }

    /// The games that an import changed and that are still there: details, main pictures,
    /// links beside the others and questions.
    pub(crate) fn changed_by_import(&self, changes: &ImportChanges) -> Result<BTreeSet<i64>> {
        let mut changed: BTreeSet<i64> = (changes.fields.iter().map(|(release, ..)| *release))
            .chain(changes.main_media.iter().map(|(release, ..)| *release))
            .collect();
        changed.extend(self.rows(
            "SELECT release_id FROM media WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(&changes.added_media)],
            |r| r.get::<_, i64>(0),
        )?);
        changed.extend(self.rows(
            "SELECT release_id FROM questions WHERE release_id IS NOT NULL
               AND id IN (SELECT value FROM json_each(?1))",
            [id_list(&changes.asked)],
            |r| r.get::<_, i64>(0),
        )?);
        let existing = self.systems_of(&Vec::from_iter(changed.iter().copied()))?;
        changed.retain(|release| existing.contains_key(release));
        Ok(changed)
    }

    /// Those of the questions that an import asked that nobody answered yet.
    fn open_of(&self, asked: &[i64]) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM questions WHERE state = ?2 AND id IN (SELECT value FROM json_each(?1))",
            (id_list(asked), QuestionState::Open.as_str()),
            |r| r.get(0),
        )
    }

    /// Games that Undo of an import leaves without a picture of some kind, because the person
    /// removed the others that they had of it.
    pub(crate) fn left_without(&self, changes: &ImportChanges) -> Result<Vec<i64>> {
        self.rows(
            "WITH added AS MATERIALIZED (SELECT value AS id FROM json_each(?1))
             SELECT DISTINCT release_id FROM media m WHERE id IN added
               AND NOT EXISTS (SELECT 1 FROM media o
                 WHERE o.release_id = m.release_id AND o.kind = m.kind AND o.id NOT IN added)
               AND EXISTS (SELECT 1 FROM removed_media r
                 WHERE r.release_id = m.release_id AND r.kind = m.kind)",
            [id_list(&changes.added_media)],
            |r| r.get(0),
        )
    }

    /// Games whose details or main pictures were changed since the import left them.
    pub(crate) fn changed_since(&self, changes: &ImportChanges) -> Result<BTreeSet<i64>> {
        let mut changed = BTreeSet::new();
        for (release, field, _, after) in &changes.fields {
            if self.field(*release, *field)? != *after {
                changed.insert(*release);
            }
        }
        for (release, kind, _, after) in &changes.main_media {
            if self.main_media(*release, *kind)? != *after {
                changed.insert(*release);
            }
        }
        let existing = self.systems_of(&Vec::from_iter(changed.iter().copied()))?;
        changed.retain(|release| existing.contains_key(release));
        Ok(changed)
    }

    /// Those of these games that the person edited, tagged, gave a picture of their choice or
    /// put in a game list by hand.
    pub(crate) fn edited(&self, releases: &[i64]) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE id IN (SELECT value FROM json_each(?1)) AND (
               EXISTS (SELECT 1 FROM release_fields f
                 WHERE f.release_id = releases.id AND (f.edited IS NOT NULL OR f.cleared))
               OR EXISTS (SELECT 1 FROM media m WHERE m.release_id = releases.id AND m.chosen)
               OR EXISTS (SELECT 1 FROM release_tags t WHERE t.release_id = releases.id)
               OR EXISTS (SELECT 1 FROM list_games l WHERE l.release_id = releases.id))",
            [id_list(releases)],
            |r| r.get(0),
        )
    }

    /// Brings back every detail and main picture from before an import, and what its source
    /// remembered, and takes away the links and open questions it added. Games that were
    /// removed since are left alone, and so are answers and what they did.
    pub(crate) fn undo_import_changes(&self, operation: i64) -> Result<()> {
        self.batch(|| {
            let Some(changes) = self.import_changes(operation)? else { return Ok(()) };
            let releases = changes.fields.iter().map(|(release, ..)| *release);
            let releases = releases.chain(changes.main_media.iter().map(|(release, ..)| *release));
            let existing = self.systems_of(&releases.collect::<Vec<_>>())?;
            let is_there = |release: &i64| existing.contains_key(release);
            let before = Before {
                fields: (changes.fields.iter())
                    .filter(|(release, ..)| is_there(release))
                    .map(|(release, field, before, _)| (*release, *field, before.clone()))
                    .collect(),
                main_media: (changes.main_media.iter())
                    .filter(|(release, ..)| is_there(release))
                    .map(|(release, kind, before, _)| (*release, *kind, *before))
                    .collect(),
                added_media: changes.added_media.clone(),
                questions: changes.answered.clone(),
                ..Before::default()
            };
            self.restore(&before)?;
            // A detail that the game didn't have isn't there again.
            self.execute(
                "DELETE FROM release_fields WHERE imported IS NULL AND edited IS NULL
                   AND NOT cleared AND release_id IN (SELECT value FROM json_each(?1))",
                [id_list(&Vec::from_iter(existing.keys().copied()))],
            )?;
            self.execute(
                "DELETE FROM questions WHERE id IN (SELECT value FROM json_each(?1))",
                [id_list(&self.open_of(&changes.asked)?)],
            )?;
            if let Some((source, before)) = &changes.choices {
                self.remember_choices(*source, before)?;
                // Its games may have left a list that was made of a collection, so the
                // collections are offered again.
                self.execute(
                    "UPDATE source_collections SET answer = NULL WHERE source_id = ?1",
                    [source],
                )?;
            }
            self.execute("DELETE FROM import_changes WHERE operation_id = ?1", [operation])?;
            self.forget_undo()
        })
    }

    /// Files that an import brought and that nothing uses once it is undone: neither a game
    /// that stays, nor an emulator, nor a question that stays. A picture that the person removed
    /// stays until the app closes, because its removal can still be undone.
    pub(crate) fn unused_after_undo(
        &self,
        changes: &ImportChanges,
        removed: &[i64],
    ) -> Result<Vec<StoredFile>> {
        self.rows(
            "WITH brought AS MATERIALIZED (SELECT value AS id FROM json_each(?1)),
             added AS MATERIALIZED (SELECT value AS id FROM json_each(?2)),
             asked AS MATERIALIZED (SELECT value AS id FROM json_each(?3)),
             gone AS MATERIALIZED (SELECT value AS id FROM json_each(?4))
             SELECT * FROM files WHERE id IN brought
               AND NOT EXISTS (SELECT 1 FROM release_files o
                 WHERE o.file_id = files.id AND o.release_id NOT IN gone)
               AND NOT EXISTS (SELECT 1 FROM media o
                 WHERE o.file_id = files.id AND o.id NOT IN added AND o.release_id NOT IN gone)
               AND NOT EXISTS (SELECT 1 FROM removed_media o
                 WHERE o.file_id = files.id AND o.release_id NOT IN gone)
               AND NOT EXISTS (SELECT 1 FROM settings_files o WHERE o.file_id = files.id
                 AND (o.release_id IS NULL OR o.release_id NOT IN gone))
               AND NOT EXISTS (SELECT 1 FROM system_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM saves o WHERE o.file_id = files.id)
               AND files.id NOT IN (SELECT json_extract(o.proposal, '$.file') FROM questions o
                 WHERE json_extract(o.proposal, '$.file') IS NOT NULL AND o.id NOT IN asked
                 AND (o.release_id IS NULL OR o.release_id NOT IN gone))",
            (
                id_list(&changes.added_files),
                id_list(&changes.added_media),
                // An answered question stays, with the file it is about.
                id_list(&self.open_of(&changes.asked)?),
                id_list(removed),
            ),
            stored_file,
        )
    }
}
