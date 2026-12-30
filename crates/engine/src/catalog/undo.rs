//! Taking back the person's last change.

use super::edits::{FieldValue, MainMedia};
use super::questions::QuestionState;
use super::{Catalog, from_json, id_list, to_json};
use crate::{Error, Result};
use formats::model::{Field, MediaType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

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
}

impl Before {
    fn games(&self) -> u64 {
        let fields = self.fields.iter().map(|(game, ..)| game);
        let tags = self.tags.iter().flat_map(|(.., games)| games);
        let media = self.main_media.iter().map(|(game, ..)| game);
        fields.chain(tags).chain(media).chain(self.systems.keys()).collect::<HashSet<_>>().len()
            as u64
    }
}

/// The change that Undo would take back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub id: i64,
    /// Name of the field, `details`, `tag`, `tags`, `delete_tag`, `main_media`, `answers` or
    /// `system`.
    pub action: String,
    /// Games that Undo would change.
    pub games: u64,
}

impl Catalog {
    /// Keeps what the last change replaced. A change that changed nothing isn't one.
    pub(super) fn remember(&self, action: &str, before: &Before) -> Result<()> {
        if *before == Before::default() {
            return Ok(());
        }
        self.forget_undo()?;
        self.execute(
            "INSERT INTO last_change (action, before) VALUES (?1, ?2)",
            (action, to_json(before)?),
        )?;
        Ok(())
    }

    /// Must run with every change that a later Undo would collide with: an import that
    /// updates details, removing a game, renaming a tag.
    pub(crate) fn forget_undo(&self) -> Result<()> {
        self.execute("DELETE FROM last_change", [])?;
        Ok(())
    }

    pub fn last_change(&self) -> Result<Option<Change>> {
        let found = self.rows("SELECT id, action, before FROM last_change", [], |r| {
            let before: Before = from_json(&r.get::<_, String>(2)?)?;
            Ok(Change { id: r.get(0)?, action: r.get(1)?, games: before.games() })
        })?;
        Ok(found.into_iter().next())
    }

    /// Takes back the last change. `change` is its id, so that an old Undo button can't
    /// take back something newer. A change of system also moved files, so the window calls
    /// `manage::undo`.
    pub(crate) fn undo(&self, change: i64) -> Result<()> {
        self.batch(|| {
            self.restore(&self.before(change)?)?;
            self.forget_undo()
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
        for &media in &before.added_media {
            self.execute("DELETE FROM media WHERE id = ?1", [media])?;
        }
        for (release, kind, main) in before.main_media.iter().rev() {
            self.set_main_media(*release, *kind, *main)?;
            self.touch(&[*release]);
        }
        self.put_systems(before.systems.iter().map(|(&id, system)| (id, system.as_str())))?;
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
