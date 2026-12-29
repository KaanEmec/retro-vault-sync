//! Uncertain things that wait for the person.

use super::edits::FieldValue;
use super::releases::NewMedia;
use super::undo::Before;
use super::{Catalog, from_json, named, to_json};
use crate::{Error, Result};
use formats::model::{Field, MediaType};
use rusqlite::Row;
use serde::{Deserialize, Serialize};

formats::named_enum! {
    QuestionState {
        Open = "open",
        Accepted = "accepted",
        /// "Not this game". Kept, so that the same evidence never asks again.
        Rejected = "rejected",
        Ignored = "ignored",
    }
}

/// What happens when the person says yes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Proposal {
    /// Replace the value in the vault, a personal edit included, with one from a source.
    Field { field: Field, value: String, raw: Option<String>, source: Option<i64> },
    /// Link a file that is already in the vault to the game and make it the main one.
    Media { file: i64, media: MediaType, source: Option<i64> },
}

#[derive(Debug, Clone)]
pub struct NewQuestion {
    /// Questions with the same group are shown and answered together.
    pub group: String,
    /// Names the evidence, such as the source file and the game. The same subject is
    /// asked once, whatever the answer was.
    pub subject: String,
    /// `None` for a picture nobody could place. The person picks the game.
    pub release: Option<i64>,
    pub proposal: Proposal,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    pub id: i64,
    pub group: String,
    pub release: Option<i64>,
    pub proposal: Proposal,
    pub state: QuestionState,
}

fn question(r: &Row) -> rusqlite::Result<Question> {
    Ok(Question {
        id: r.get("id")?,
        group: r.get("grp")?,
        release: r.get("release_id")?,
        proposal: from_json(&r.get::<_, String>("proposal")?)?,
        state: named(r, "state", QuestionState::parse)?,
    })
}

impl Catalog {
    /// Stores a question. Returns `false` when the same one was asked before.
    pub fn ask(&self, new: &NewQuestion) -> Result<bool> {
        let added = self.execute(
            "INSERT INTO questions (grp, subject, release_id, proposal) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (subject) DO NOTHING",
            (&new.group, &new.subject, new.release, to_json(&new.proposal)?),
        )?;
        Ok(added > 0)
    }

    /// Questions in one state, group by group.
    pub fn questions(&self, state: QuestionState) -> Result<Vec<Question>> {
        self.rows(
            "SELECT * FROM questions WHERE state = ?1 ORDER BY grp, id",
            [state.as_str()],
            question,
        )
    }

    /// Notes which game a question is about, once the person has picked it.
    pub fn pick_game(&self, question: i64, release: i64) -> Result<()> {
        self.execute(
            "UPDATE questions SET release_id = ?2 WHERE id = ?1 AND state != 'accepted'",
            (question, release),
        )?;
        Ok(())
    }

    /// Answers one question or a whole group, and carries out what was accepted. `Open`
    /// brings an ignored or rejected question back. Undo takes back all answers at once.
    pub fn answer(&self, questions: &[i64], answer: QuestionState) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            for &id in questions {
                let found = self.rows("SELECT * FROM questions WHERE id = ?1", [id], question)?;
                // An accepted one is already carried out. Only Undo can take that back.
                let Some(question) = found
                    .into_iter()
                    .next()
                    .filter(|q| q.state != answer && q.state != QuestionState::Accepted)
                else {
                    continue;
                };
                if answer == QuestionState::Accepted {
                    self.accept(&question, &mut before)?;
                }
                before.questions.push((id, question.state));
                self.execute(
                    "UPDATE questions SET state = ?2 WHERE id = ?1",
                    (id, answer.as_str()),
                )?;
            }
            self.remember("answers", &before)
        })
    }

    fn accept(&self, question: &Question, before: &mut Before) -> Result<()> {
        let Some(release) = question.release else {
            return Err(Error::Refused("choose the game first".into()));
        };
        match &question.proposal {
            Proposal::Field { field, value, raw, source } => {
                let value = FieldValue {
                    imported: Some(value.clone()),
                    raw: raw.clone(),
                    source: *source,
                    ..FieldValue::default()
                };
                self.accept_value(release, *field, value, before)
            }
            Proposal::Media { file, media, source } => {
                self.link_main_media(release, *file, *media, *source, before)
            }
        }
    }

    fn link_main_media(
        &self,
        release: i64,
        file: i64,
        kind: MediaType,
        source: Option<i64>,
        before: &mut Before,
    ) -> Result<()> {
        let main = self.main_media(release, kind)?;
        let known = self.rows(
            "SELECT id FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
            (release, file, kind.as_str()),
            |r| r.get(0),
        )?;
        let media = match known.first() {
            Some(&media) => media,
            None => {
                let new = NewMedia { file, kind, region: None, language: None, disc: None, source };
                let media = self.add_media(release, &new)?;
                before.added_media.push(media);
                media
            }
        };
        before.main_media.push((release, kind, main));
        self.set_main_media(release, kind, Some((media, true)))
    }
}
