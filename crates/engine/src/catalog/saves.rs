//! Copies of saved games, brought from devices and sources (D-113). Nothing here writes to a
//! device, and every copy stays until the person removes it.
//!
//! Which copy is the newest is decided by what each place showed last, never by file times. A
//! save that changed only there is the newest. One that changed there while another place
//! brought a newer copy is a question: both copies stay, and the person says which is newer.

use super::files::{Status, StoredFile, stored_file};
use super::questions::{NewQuestion, Proposal};
use super::undo::Before;
use super::{Catalog, from_json, id_list, named, to_json};
use crate::Result;
use rusqlite::Row;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// The group of questions about a save that changed at two places.
pub const SAVE_CHANGED: &str = "save-changed";

/// What the slot of a save starts with whose name two games had. Nothing links it later: one of
/// them may have another name by then.
pub(crate) const SEVERAL: &str = "several:";

formats::named_enum! {
    SaveKind {
        /// Battery memory or a memory card.
        Save = "save",
        /// A save state, which only the same emulator can load.
        State = "state",
    }
}

/// A save that a backup found and stored in the vault, to be noted.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// The managed file with its bytes.
    pub file: i64,
    pub sha256: String,
    pub size: u64,
    /// One byte over and over, as a new or deleted save holds.
    pub blank: bool,
    pub release: Option<i64>,
    pub system: String,
    /// What the copies of this save share.
    pub slot: String,
    pub kind: SaveKind,
    /// Its name where it was found.
    pub name: String,
    /// Where it was found, as the person is shown it.
    pub found_at: String,
    /// Where it was found, as `save_seen` keeps it.
    pub seen_as: String,
}

/// One copy of a save in the vault.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCopy {
    pub id: i64,
    pub release: Option<i64>,
    pub system: String,
    pub kind: SaveKind,
    pub name: String,
    pub found_at: String,
    /// The destination or source, by the name it had then.
    pub came_from: String,
    pub brought_at: String,
    /// The backup that brought it.
    pub backup: i64,
    pub size: u64,
    /// Relative to the vault.
    pub path: String,
    /// The latest of its save, as far as the app can tell.
    pub newest: bool,
    /// A question asks whether it is newer than the newest one.
    pub asked: bool,
}

/// What a backup noted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recorded {
    /// `None` when it brought nothing new.
    pub backup: Option<i64>,
    /// The copies it added.
    pub copies: Vec<i64>,
    /// The saves that changed at two places, each a new question.
    pub questions: usize,
}

/// What Undo puts back after a backup.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Undo {
    /// The newest copy of each slot that it changed, before.
    newest: Vec<(String, Option<i64>)>,
    /// The questions that it asked.
    asked: Vec<i64>,
    /// What the place showed before, by where it was found. `None` where nothing was noted.
    seen: Vec<(String, Option<String>)>,
    /// The newest copy of each slot that it changed, after. An answer since changed it when it
    /// differs.
    set: Vec<(String, i64)>,
}

const COPIES: &str =
    "SELECT saves.*, save_backups.came_from, save_backups.at, files.size, files.path,
       EXISTS (SELECT 1 FROM questions q WHERE q.grp = 'save-changed' AND q.state = 'open'
               AND json_extract(q.proposal, '$.copy') = saves.id) AS asked
     FROM saves JOIN save_backups ON save_backups.id = saves.backup_id
       JOIN files ON files.id = saves.file_id";

fn save_copy(r: &Row) -> rusqlite::Result<SaveCopy> {
    Ok(SaveCopy {
        id: r.get("id")?,
        release: r.get("release_id")?,
        system: r.get("system")?,
        kind: named(r, "kind", SaveKind::parse)?,
        name: r.get("name")?,
        found_at: r.get("found_at")?,
        came_from: r.get("came_from")?,
        brought_at: r.get("at")?,
        backup: r.get("backup_id")?,
        size: r.get("size")?,
        path: r.get("path")?,
        newest: r.get("newest")?,
        asked: r.get("asked")?,
    })
}

impl Catalog {
    /// The fingerprint of each save as a place showed it last, by where it was found.
    pub(crate) fn seen_saves(&self, origin: &str) -> Result<HashMap<String, String>> {
        let found =
            self.rows("SELECT path, sha256 FROM save_seen WHERE origin = ?1", [origin], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        Ok(found.into_iter().collect())
    }

    /// The files with the copies of saves, by fingerprint.
    pub(crate) fn save_files(&self) -> Result<HashMap<String, Vec<(String, Status)>>> {
        let found = self.rows(
            "SELECT DISTINCT saves.sha256, files.path, files.status FROM saves
               JOIN files ON files.id = saves.file_id",
            [],
            |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, named(r, "status", Status::parse)?))),
        )?;
        let mut files: HashMap<_, Vec<_>> = HashMap::new();
        for (sha256, file) in found {
            files.entry(sha256).or_default().push(file);
        }
        Ok(files)
    }

    /// The fingerprint and name of each copy without a game that can still get one: its game
    /// wasn't in the vault, or left it.
    pub(crate) fn loose_saves(&self) -> Result<HashSet<(String, String)>> {
        let found = self.rows(
            "SELECT DISTINCT sha256, name FROM saves
             WHERE release_id IS NULL AND slot NOT LIKE ?1 || '%'",
            [SEVERAL],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(found.into_iter().collect())
    }

    /// Gives a save its copies that have no game, from before its game was in the vault. The
    /// newest of the game's copies stays.
    fn link_loose(&self, save: &Found) -> Result<()> {
        let slots: Vec<String> = self.rows(
            "SELECT slot FROM saves WHERE release_id IS NULL AND sha256 = ?1 AND name = ?2
               AND system IN (?3, 'unknown') AND slot NOT LIKE ?4 || '%' LIMIT 1",
            (&save.sha256, &save.name, &save.system, SEVERAL),
            |r| r.get(0),
        )?;
        let Some(slot) = slots.first() else { return Ok(()) };
        let has_newest = self.newest(&save.slot)?.is_some();
        self.execute(
            "UPDATE saves SET release_id = ?2, system = ?3, slot = ?4,
               newest = newest AND NOT ?5 WHERE slot = ?1 AND release_id IS NULL",
            (slot, save.release, &save.system, &save.slot, has_newest),
        )?;
        Ok(())
    }

    /// Notes the saves that a backup found, as one run that Undo takes back. A copy with the bytes
    /// of one that its slot has is not added again.
    pub(crate) fn record_backup(
        &self,
        origin: &str,
        came_from: &str,
        found: &[Found],
    ) -> Result<Recorded> {
        self.batch(|| {
            let seen = self.seen_saves(origin)?;
            let loose = self.loose_saves()?;
            let mut questioned = self.questioned()?;
            let backup = self.insert(
                "INSERT INTO save_backups (origin, came_from, undo) VALUES (?1, ?2, '{}')",
                (origin, came_from),
            )?;
            let mut undo = Undo::default();
            let mut recorded = Recorded::default();
            for save in found {
                if save.release.is_some()
                    && loose.contains(&(save.sha256.clone(), save.name.clone()))
                {
                    self.link_loose(save)?;
                }
                let last = seen.get(&save.seen_as);
                if last == Some(&save.sha256) {
                    continue;
                }
                undo.seen.push((save.seen_as.clone(), last.cloned()));
                self.execute(
                    "INSERT OR REPLACE INTO save_seen (origin, path, sha256) VALUES (?1, ?2, ?3)",
                    (origin, &save.seen_as, &save.sha256),
                )?;
                let same = self.rows(
                    "SELECT id FROM saves WHERE slot = ?1 AND sha256 = ?2 LIMIT 1",
                    (&save.slot, &save.sha256),
                    |r| r.get::<_, i64>(0),
                )?;
                let copy = match same.first() {
                    Some(&copy) => copy,
                    None => {
                        let copy = self.insert(
                            "INSERT INTO saves (backup_id, file_id, sha256, release_id, system,
                               slot, kind, name, found_at)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                            (
                                backup,
                                save.file,
                                &save.sha256,
                                save.release,
                                &save.system,
                                &save.slot,
                                save.kind.as_str(),
                                &save.name,
                                &save.found_at,
                            ),
                        )?;
                        recorded.copies.push(copy);
                        copy
                    }
                };
                let newest = self.newest(&save.slot)?;
                // Without a note of what was there, the vault's copy counts as changed too.
                let base = last.unwrap_or(&save.sha256);
                let is_doubtful = |size: u64| {
                    // Bytes that an older copy has: the save was put back, or the game started
                    // over. A blank or much smaller save: it was deleted.
                    !same.is_empty() || save.blank || save.size.saturating_mul(2) < size
                };
                match newest {
                    Some((id, ..)) if id == copy => {}
                    // A save of no single game is only ever found at one place, so what changed
                    // there is newer, and a doubtful one leaves the newest as it is.
                    Some((_, _, size)) if save.release.is_none() && is_doubtful(size) => {}
                    Some((_, sha256, size))
                        if save.release.is_some() && (sha256 != *base || is_doubtful(size)) =>
                    {
                        // One open question about a copy is enough.
                        if !questioned.insert(copy) {
                            continue;
                        }
                        let question = NewQuestion {
                            group: SAVE_CHANGED.into(),
                            subject: format!("{SAVE_CHANGED}:{copy}:{backup}"),
                            release: save.release,
                            proposal: Proposal::Save { copy },
                        };
                        undo.asked.extend(self.ask_id(&question)?);
                    }
                    old => {
                        if !undo.newest.iter().any(|(slot, _)| *slot == save.slot) {
                            undo.newest.push((save.slot.clone(), old.map(|(id, ..)| id)));
                        }
                        self.set_newest(&save.slot, Some(copy))?;
                        undo.set.retain(|(slot, _)| *slot != save.slot);
                        undo.set.push((save.slot.clone(), copy));
                    }
                }
            }
            recorded.questions = undo.asked.len();
            if recorded.copies.is_empty() && undo == Undo::default() {
                self.execute("DELETE FROM save_backups WHERE id = ?1", [backup])?;
                return Ok(recorded);
            }
            self.execute(
                "UPDATE save_backups SET undo = ?2 WHERE id = ?1",
                (backup, to_json(&undo)?),
            )?;
            recorded.backup = Some(backup);
            Ok(recorded)
        })
    }

    /// The newest copy of a slot, with its fingerprint and size.
    fn newest(&self, slot: &str) -> Result<Option<(i64, String, u64)>> {
        let found = self.rows(
            "SELECT saves.id, saves.sha256, files.size FROM saves
               JOIN files ON files.id = saves.file_id WHERE slot = ?1 AND newest",
            [slot],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok(found.into_iter().next())
    }

    /// The copies that an open question asks about.
    fn questioned(&self) -> Result<HashSet<i64>> {
        let open = self.rows(
            "SELECT json_extract(proposal, '$.copy') FROM questions
             WHERE grp = ?1 AND state = 'open'",
            [SAVE_CHANGED],
            |r| r.get(0),
        )?;
        Ok(open.into_iter().collect())
    }

    /// The copy that counts as the newest when the one that did is gone: the latest that no
    /// question doubts, or else the latest.
    fn latest(&self, slot: &str) -> Result<Option<i64>> {
        let found = self.rows(
            "SELECT id FROM saves WHERE slot = ?1 ORDER BY EXISTS (SELECT 1 FROM questions
               WHERE grp = ?2 AND state != 'accepted'
                 AND json_extract(proposal, '$.copy') = saves.id), id DESC LIMIT 1",
            (slot, SAVE_CHANGED),
            |r| r.get(0),
        )?;
        Ok(found.into_iter().next())
    }

    /// Puts back the newest copy of a slot. The person may have removed it since.
    fn put_back_newest(&self, slot: &str, copy: Option<i64>) -> Result<()> {
        let there = self.rows("SELECT 1 FROM saves WHERE id = ?1", [copy], |_| Ok(()))?;
        let copy = if there.is_empty() { self.latest(slot)? } else { copy };
        self.set_newest(slot, copy)
    }

    fn set_newest(&self, slot: &str, copy: Option<i64>) -> Result<()> {
        self.execute(
            "UPDATE saves SET newest = (id IS ?2) WHERE slot = ?1 AND (newest OR id IS ?2)",
            (slot, copy),
        )?;
        Ok(())
    }

    /// Makes a copy the newest of its save, for a yes to a question about it.
    pub(super) fn make_newest(&self, copy: i64, before: &mut Before) -> Result<()> {
        let slots: Vec<String> =
            self.rows("SELECT slot FROM saves WHERE id = ?1", [copy], |r| r.get(0))?;
        // Removed meanwhile.
        let Some(slot) = slots.into_iter().next() else { return Ok(()) };
        let old = self.newest(&slot)?.map(|(id, ..)| id);
        before.newest_saves.push((slot.clone(), old));
        self.set_newest(&slot, Some(copy))
    }

    /// Puts back the newest copies that answers changed.
    pub(super) fn put_newest(&self, newest: &[(String, Option<i64>)]) -> Result<()> {
        for (slot, copy) in newest.iter().rev() {
            self.put_back_newest(slot, *copy)?;
        }
        Ok(())
    }

    /// The copies of a game's saves, the latest backup first.
    pub fn save_copies(&self, release: i64) -> Result<Vec<SaveCopy>> {
        self.rows(
            &format!("{COPIES} WHERE saves.release_id = ?1 ORDER BY saves.id DESC"),
            [release],
            save_copy,
        )
    }

    /// The copies that a backup brought, in order.
    pub fn backup_copies(&self, backup: i64) -> Result<Vec<SaveCopy>> {
        self.rows(
            &format!("{COPIES} WHERE saves.backup_id = ?1 ORDER BY saves.id"),
            [backup],
            save_copy,
        )
    }

    /// The copies that the questions of a backup are about, in order.
    pub fn asked_copies(&self, backup: i64) -> Result<Vec<SaveCopy>> {
        let found: Vec<String> =
            self.rows("SELECT undo FROM save_backups WHERE id = ?1", [backup], |r| r.get(0))?;
        let Some(undo) = found.first() else { return Ok(Vec::new()) };
        let undo: Undo = from_json(undo)?;
        let questions = self.rows(
            "SELECT proposal FROM questions WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(&undo.asked)],
            |r| from_json::<Proposal>(&r.get::<_, String>(0)?),
        )?;
        let ids: Vec<i64> = questions
            .into_iter()
            .filter_map(|proposal| match proposal {
                Proposal::Save { copy } => Some(copy),
                _ => None,
            })
            .collect();
        self.rows(
            &format!(
                "{COPIES} WHERE saves.id IN (SELECT value FROM json_each(?1)) ORDER BY saves.id"
            ),
            [id_list(&ids)],
            save_copy,
        )
    }

    /// A copy that a question asks about, with the newest copy of its save.
    pub fn copy_and_newest(&self, copy: i64) -> Result<Option<(SaveCopy, Option<SaveCopy>)>> {
        let mut asked = self.rows(&format!("{COPIES} WHERE saves.id = ?1"), [copy], save_copy)?;
        let Some(asked) = asked.pop() else { return Ok(None) };
        let newest = self.rows(
            &format!(
                "{COPIES} WHERE saves.newest AND saves.slot = (SELECT slot FROM saves WHERE id = ?1)"
            ),
            [copy],
            save_copy,
        )?;
        Ok(Some((asked, newest.into_iter().next())))
    }

    /// The backup that Undo can take back: the latest one. `None` when there is none.
    pub fn last_backup(&self) -> Result<Option<i64>> {
        Ok(self.rows("SELECT max(id) FROM save_backups", [], |r| r.get(0))?.pop().flatten())
    }

    /// The copies that a backup added, and the files that only they use. They leave the vault
    /// when it is undone.
    pub(crate) fn backup_files(&self, backup: i64) -> Result<(Vec<i64>, Vec<StoredFile>)> {
        let copies =
            self.rows("SELECT id FROM saves WHERE backup_id = ?1", [backup], |r| r.get(0))?;
        let files = self.files_only_of(&copies)?;
        Ok((copies, files))
    }

    /// The files of these copies that nothing else uses: no other copy, game, picture
    /// (also a removed one, for its Undo), emulator or question.
    pub(crate) fn files_only_of(&self, copies: &[i64]) -> Result<Vec<StoredFile>> {
        self.rows(
            "WITH gone AS MATERIALIZED (SELECT value AS id FROM json_each(?1))
             SELECT * FROM files WHERE id IN (SELECT file_id FROM saves WHERE id IN gone)
               AND NOT EXISTS (SELECT 1 FROM saves o WHERE o.file_id = files.id
                 AND o.id NOT IN gone)
               AND NOT EXISTS (SELECT 1 FROM release_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM media o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM settings_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM system_files o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM removed_media o WHERE o.file_id = files.id)
               AND NOT EXISTS (SELECT 1 FROM questions o
                 WHERE json_extract(o.proposal, '$.file') = files.id)",
            [id_list(copies)],
            stored_file,
        )
    }

    /// Refused when an answer changed what a backup did: Undo would take it back too.
    pub(crate) fn check_undo_backup(&self, backup: i64) -> Result<()> {
        let found: Vec<String> =
            self.rows("SELECT undo FROM save_backups WHERE id = ?1", [backup], |r| r.get(0))?;
        let Some(undo) = found.first() else { return Ok(()) };
        let undo: Undo = from_json(undo)?;
        let answered = self.rows(
            "SELECT 1 FROM questions WHERE state != 'open'
               AND id IN (SELECT value FROM json_each(?1))",
            [id_list(&undo.asked)],
            |_| Ok(()),
        )?;
        let mut changed = !answered.is_empty();
        for (slot, copy) in &undo.set {
            changed |= self.newest(slot)?.map(|(id, ..)| id) != Some(*copy);
        }
        if changed {
            let why = "an answer or a removal since changed which copy of a save is the newest";
            return Err(crate::Error::Refused(why.into()));
        }
        Ok(())
    }

    /// Takes back a backup: its copies and questions go, and each save gets its newest copy from
    /// before. What the place showed is forgotten too, so that the next backup copies a save
    /// that is still there again: a copy too many costs only space. One that is gone already
    /// changes nothing.
    pub(crate) fn undo_backup(&self, backup: i64, files: &[i64]) -> Result<()> {
        self.batch(|| {
            let found: Vec<String> =
                self.rows("SELECT undo FROM save_backups WHERE id = ?1", [backup], |r| r.get(0))?;
            let Some(undo) = found.first() else { return Ok(()) };
            let undo: Undo = from_json(undo)?;
            self.execute(
                "DELETE FROM questions WHERE id IN (SELECT value FROM json_each(?1))",
                [id_list(&undo.asked)],
            )?;
            let copies: Vec<i64> =
                self.rows("SELECT id FROM saves WHERE backup_id = ?1", [backup], |r| r.get(0))?;
            self.forget_copies(&copies)?;
            for (slot, copy) in undo.newest.iter().rev() {
                self.put_back_newest(slot, *copy)?;
            }
            let origin: String = self.rows(
                "SELECT origin FROM save_backups WHERE id = ?1",
                [backup],
                |r| r.get(0),
            )?.remove(0);
            for (path, sha256) in undo.seen.iter().rev() {
                match sha256 {
                    Some(sha256) => self.execute(
                        "INSERT OR REPLACE INTO save_seen (origin, path, sha256) VALUES (?1, ?2, ?3)",
                        (&origin, path, sha256),
                    )?,
                    None => self.execute(
                        "DELETE FROM save_seen WHERE origin = ?1 AND path = ?2",
                        (&origin, path),
                    )?,
                };
            }
            self.execute("DELETE FROM save_backups WHERE id = ?1", [backup])?;
            self.drop_files(files)
        })
    }

    /// Removes copies that the person no longer wants. A save whose newest copy goes gets the
    /// latest of the others that no question doubts. `files` are those that only these copies
    /// used.
    pub(crate) fn remove_copies(&self, copies: &[i64], files: &[i64]) -> Result<()> {
        self.batch(|| {
            let slots: Vec<String> = self.rows(
                "SELECT DISTINCT slot FROM saves WHERE newest
                   AND id IN (SELECT value FROM json_each(?1))",
                [id_list(copies)],
                |r| r.get(0),
            )?;
            self.forget_copies(copies)?;
            for slot in slots {
                let latest = self.latest(&slot)?;
                self.set_newest(&slot, latest)?;
                // Nothing is newer than the only copy left.
                self.execute(
                    "DELETE FROM questions WHERE grp = ?2 AND state = 'open'
                       AND json_extract(proposal, '$.copy') = ?1",
                    (latest, SAVE_CHANGED),
                )?;
            }
            self.drop_files(files)
        })
    }

    /// Deletes copies with the questions about them.
    fn forget_copies(&self, copies: &[i64]) -> Result<()> {
        self.execute(
            "DELETE FROM questions WHERE grp = ?2
               AND json_extract(proposal, '$.copy') IN (SELECT value FROM json_each(?1))",
            (id_list(copies), SAVE_CHANGED),
        )?;
        self.execute(
            "DELETE FROM saves WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(copies)],
        )?;
        Ok(())
    }

    fn drop_files(&self, files: &[i64]) -> Result<()> {
        self.execute(
            "DELETE FROM files WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(files)],
        )?;
        Ok(())
    }

    /// Whether updates of a destination back up save states too. They do unless the person said
    /// no.
    pub fn save_states(&self, destination: i64) -> Result<bool> {
        let left = self.rows(
            "SELECT 1 FROM save_states_left WHERE destination_id = ?1",
            [destination],
            |r| r.get::<_, i64>(0),
        )?;
        Ok(left.is_empty())
    }

    pub fn set_save_states(&self, destination: i64, states: bool) -> Result<()> {
        let sql = if states {
            "DELETE FROM save_states_left WHERE destination_id = ?1"
        } else {
            "INSERT OR IGNORE INTO save_states_left (destination_id) VALUES (?1)"
        };
        self.execute(sql, [destination])?;
        Ok(())
    }
}
