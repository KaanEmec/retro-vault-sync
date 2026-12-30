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
                before.fields.push((release, *field, self.field(release, *field)?));
                self.put_field(release, *field, &value)
            }
            Proposal::Media { file, media, source } => {
                self.link_main_media(release, *file, *media, *source, before)
            }
        }
    }

    pub(super) fn link_main_media(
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::edits::Edit;
    use crate::catalog::files::FileKind;
    use crate::testing::{game, listed_file, media};

    fn undo_last(catalog: &Catalog) {
        catalog.undo(catalog.last_change().unwrap().unwrap().id).unwrap();
    }

    fn ids(catalog: &Catalog, state: QuestionState) -> Vec<i64> {
        catalog.questions(state).unwrap().iter().map(|q| q.id).collect()
    }

    /// Games that each have a cover, and a question about a better one.
    fn better_covers(count: usize) -> (Catalog, Vec<i64>) {
        let catalog = Catalog::in_memory().unwrap();
        let mut games = Vec::new();
        for i in 0..count {
            let picture = |name: &str| {
                let path = format!("media/nes/covers/{i} {name}.png");
                listed_file(&catalog, FileKind::Media, &path, 1)
            };
            let release = catalog.add_release(&game("nes", &format!("Game {i}"))).unwrap();
            catalog.add_media(release, &media(picture("old"), MediaType::Cover)).unwrap();
            catalog.ask(&cover_question(i, Some(release), picture("new"))).unwrap();
            games.push(release);
        }
        (catalog, games)
    }

    fn cover_question(i: usize, release: Option<i64>, file: i64) -> NewQuestion {
        NewQuestion {
            group: "covers from old card".into(),
            subject: format!("cover:{i}"),
            release,
            proposal: Proposal::Media { file, media: MediaType::Cover, source: None },
        }
    }

    #[test]
    fn accepting_38_covers_is_one_action_and_undo_brings_back_38_questions() {
        let (catalog, games) = better_covers(38);
        let open = ids(&catalog, QuestionState::Open);
        let before = catalog.releases(&games).unwrap();
        catalog.answer(&open, QuestionState::Accepted).unwrap();
        assert!(ids(&catalog, QuestionState::Open).is_empty());
        for release in catalog.releases(&games).unwrap() {
            assert!(release.media[0].file.path.ends_with("new.png"));
            assert!(release.media[0].chosen);
            assert_eq!(release.media.len(), 2);
        }
        undo_last(&catalog);
        assert_eq!(ids(&catalog, QuestionState::Open), open);
        assert_eq!(catalog.releases(&games).unwrap(), before);
    }

    #[test]
    fn a_rejected_pairing_is_never_asked_again() {
        let (catalog, games) = better_covers(1);
        catalog.answer(&ids(&catalog, QuestionState::Open), QuestionState::Rejected).unwrap();
        assert!(!catalog.ask(&cover_question(0, Some(games[0]), 1)).unwrap());
        assert!(ids(&catalog, QuestionState::Open).is_empty());
    }

    #[test]
    fn an_ignored_question_can_be_shown_and_opened_again() {
        let (catalog, _) = better_covers(2);
        let open = ids(&catalog, QuestionState::Open);
        catalog.answer(&open[..1], QuestionState::Ignored).unwrap();
        assert_eq!(ids(&catalog, QuestionState::Ignored), open[..1]);
        catalog.answer(&open[..1], QuestionState::Open).unwrap();
        assert_eq!(ids(&catalog, QuestionState::Open), open);
    }

    #[test]
    fn accepting_an_incoming_title_replaces_the_edit_until_undo() {
        let catalog = Catalog::in_memory().unwrap();
        let id = catalog.add_release(&game("nes", "Orbit")).unwrap();
        catalog.edit(&[id], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
        let proposal = Proposal::Field {
            field: Field::Title,
            value: "Orbit Deluxe".into(),
            raw: None,
            source: None,
        };
        let question = NewQuestion {
            group: "titles".into(),
            subject: "title:1:Orbit Deluxe".into(),
            release: Some(id),
            proposal,
        };
        catalog.ask(&question).unwrap();
        catalog.answer(&ids(&catalog, QuestionState::Open), QuestionState::Accepted).unwrap();
        let title = catalog.field(id, Field::Title).unwrap();
        assert_eq!((title.shown(), title.is_personal()), (Some("Orbit Deluxe"), false));

        undo_last(&catalog);
        assert_eq!(catalog.field(id, Field::Title).unwrap().shown(), Some("My Orbit"));
    }

    #[test]
    fn a_picture_without_a_game_waits_until_the_person_picks_one() {
        let catalog = Catalog::in_memory().unwrap();
        let id = catalog.add_release(&game("nes", "Orbit")).unwrap();
        let file = listed_file(&catalog, FileKind::Media, "media/nes/covers/Orb.png", 1);
        catalog.ask(&cover_question(0, None, file)).unwrap();
        let open = ids(&catalog, QuestionState::Open);
        let refused = catalog.answer(&open, QuestionState::Accepted);
        assert!(matches!(refused, Err(Error::Refused(_))));

        catalog.pick_game(open[0], id).unwrap();
        catalog.answer(&open, QuestionState::Accepted).unwrap();
        assert_eq!(catalog.releases(&[id]).unwrap()[0].media[0].file.id, file);
    }
}
