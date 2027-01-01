//! Uncertain things that wait for the person.

use super::edits::FieldValue;
use super::files::StoredFile;
use super::matches::{ANSWER, Match};
use super::releases::NewMedia;
use super::undo::{Before, ImportChanges};
use super::{Catalog, from_json, id_list, named, to_json};
use crate::import::leftovers::said_by_name;
use crate::{Error, Result};
use formats::model::{Field, Fields, MediaType};
use rusqlite::Row;
use serde::{Deserialize, Serialize};

/// The group of pictures that nobody could place. Linking one doesn't make it the main one
/// of a game that has another.
pub const UNMATCHED: &str = "unmatched-media";
/// Start of the subject of artwork that the person deleted. Its SHA-256 follows.
const DELETED: &str = "unmatched-media:sha256:";
/// Games that a changed database would match differently. Settings asks about them right
/// after the change, so they never wait in Needs attention, also when they were kept (D-103).
pub const DATABASE_UPDATE: &str = "database-update";

/// The group of what a site online suggests for a game that it found only by name. A yes never
/// replaces anything: a detail is filled only while it is empty, and a picture comes beside the
/// others, as the main one only when its kind has none.
pub const NAME_MATCH: &str = "online-name-match";

/// The group of details that someone changed at a remembered destination, such as a title. A yes
/// makes the value the person's own, and the one that came in stays underneath.
pub const DESTINATION_CHANGE: &str = "destination-change";

/// Begins the group of better values that game databases have for details of a library, such as
/// `better-detail:players`. A yes makes the value the person's own, so that no import brings the
/// old one back, and the library's stays underneath.
pub const BETTER_DETAIL: &str = "better-detail";
/// Leaves out a better value for a detail that the person or an import changed since: nothing is
/// suggested against an edit, and nothing that the person didn't see is replaced.
const IS_STILL_BETTER: &str = "(substr(q.grp, 1, 14) != 'better-detail:' OR EXISTS (
    SELECT 1 FROM release_fields v WHERE v.release_id = q.release_id
      AND v.field = json_extract(q.proposal, '$.field') AND v.edited IS NULL AND NOT v.cleared
      AND v.imported = json_extract(q.proposal, '$.shown')))";

/// The group of titles that an arcade list has for the set of a game with another title (D-140).
/// A yes makes the title the person's own, as with [`DESTINATION_CHANGE`].
pub const ARCADE_TITLE: &str = "arcade-title";

/// Whether a group is [`NAME_MATCH`], or one of its parts, such as `online-name-match:snes`
/// for what can be answered together for a console.
pub fn is_name_match(group: &str) -> bool {
    group.strip_prefix(NAME_MATCH).is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
}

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
#[serde(tag = "about", rename_all = "snake_case")]
pub enum Proposal {
    /// Replace the value in the vault, a personal edit included, with one from a source.
    Field {
        field: Field,
        value: String,
        raw: Option<String>,
        source: Option<i64>,
        /// The entry of a game database that the value comes from. It becomes the game's match.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        matched: Option<Match>,
    },
    /// Link a file that is already in the vault to the game. It becomes the main one, except
    /// in the group [`UNMATCHED`].
    Media(NewMedia),
    /// A picture fetched online for a match that the person hasn't confirmed. It waits at
    /// `path` in the vault's rebuildable `cache/` folder and goes into the vault only on yes,
    /// by
    /// [`crate::online_sources::screenscraper::answer`].
    Fetched { path: String, kind: MediaType, region: Option<String>, source: Option<i64> },
    /// Make a copy of a save the newest one. Both copies stay either way.
    Save { copy: i64 },
    /// Another entry of a game database, with the title, region and revision that it gives.
    /// They replace only guesses: the person's edits and a library's values stay.
    Match { matched: Match, values: Fields },
    /// A better value for a detail, from the databases in `by`, while the vault has `shown`.
    Better { field: Field, shown: String, value: String, by: Vec<String> },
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

#[derive(Debug, Clone, PartialEq)]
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
        Ok(self.ask_id(new)?.is_some())
    }

    /// Stores a question and returns its id, or `None` when the same one was asked before.
    pub(super) fn ask_id(&self, new: &NewQuestion) -> Result<Option<i64>> {
        let added = self.rows(
            "INSERT INTO questions (grp, subject, release_id, proposal) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (subject) DO NOTHING RETURNING id",
            (&new.group, &new.subject, new.release, to_json(&new.proposal)?),
            |r| r.get(0),
        )?;
        Ok(added.into_iter().next())
    }

    /// Whether the person answered a question about the title that a game database suggested.
    pub(crate) fn answered_title(&self, release: i64) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM questions WHERE release_id = ?1 AND state != 'open'
               AND grp IN ('file-name-match', 'database-match') LIMIT 1",
            [release],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Whether the person said yes to a title for the game, which made its match theirs.
    pub fn accepted_title(&self, release: i64) -> Result<bool> {
        let found = self.rows(
            "SELECT 1 FROM questions WHERE release_id = ?1 AND state = 'accepted'
               AND grp IN ('file-name-match', 'database-match') LIMIT 1",
            [release],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Questions in one state, group by group, for Needs attention: without those of
    /// [`DATABASE_UPDATE`], and of [`ARCADE_TITLE`] once the person wrote or cleared the title.
    pub fn questions(&self, state: QuestionState) -> Result<Vec<Question>> {
        self.rows(
            &format!(
                "SELECT * FROM questions q WHERE state = ?1 AND grp != ?2
                   AND NOT (grp = ?3 AND EXISTS (SELECT 1 FROM release_fields v
                     WHERE v.release_id = q.release_id AND v.field = 'title'
                       AND (v.edited IS NOT NULL OR v.cleared)))
                   AND {IS_STILL_BETTER}
                 ORDER BY grp, id"
            ),
            [state.as_str(), DATABASE_UPDATE, ARCADE_TITLE],
            question,
        )
    }

    /// The open questions of [`DATABASE_UPDATE`], game by game.
    pub fn database_updates(&self) -> Result<Vec<Question>> {
        self.rows(
            "SELECT * FROM questions WHERE state = 'open' AND grp = ?1 ORDER BY release_id, id",
            [DATABASE_UPDATE],
            question,
        )
    }

    /// Forgets what a database change asked about a game and nobody answered: a newer look-up
    /// replaces it.
    pub(crate) fn forget_database_updates(&self, release: i64) -> Result<()> {
        self.execute(
            "DELETE FROM questions WHERE state = 'open' AND grp = ?1 AND release_id = ?2",
            (DATABASE_UPDATE, release),
        )?;
        Ok(())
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
            // Of several new pictures for one game the last one becomes the main one.
            let (mut first, mut own_region) = (Vec::new(), Vec::new());
            for &id in questions {
                let found = self.rows("SELECT * FROM questions WHERE id = ?1", [id], question)?;
                // An accepted one is already carried out. Only Undo can take that back.
                let is_new = |q: &Question| q.state != answer && q.state != QuestionState::Accepted;
                for question in found.into_iter().filter(is_new) {
                    let is_own = self.is_of_own_region(&question)?;
                    if is_own { own_region.push(question) } else { first.push(question) }
                }
            }
            for question in first.into_iter().chain(own_region) {
                if answer == QuestionState::Accepted {
                    self.accept(&question, &mut before)?;
                }
                before.questions.push((question.id, question.state));
                self.execute(
                    "UPDATE questions SET state = ?2 WHERE id = ?1",
                    (question.id, answer.as_str()),
                )?;
            }
            self.remember("answers", &before)?;
            Ok(())
        })
    }

    /// The open questions of [`UNMATCHED`] among these, and their files that nothing else uses.
    pub(crate) fn artwork_of(&self, questions: &[i64]) -> Result<(Vec<i64>, Vec<StoredFile>)> {
        let found = self.rows(
            "SELECT id, json_extract(proposal, '$.file') FROM questions
             WHERE grp = ?1 AND state = 'open' AND id IN (SELECT value FROM json_each(?2))",
            (UNMATCHED, id_list(questions)),
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )?;
        let (asked, files): (Vec<_>, Vec<_>) = found.into_iter().unzip();
        let about =
            ImportChanges { added_files: files, asked: asked.clone(), ..ImportChanges::default() };
        Ok((asked, self.unused_after_undo(&about, &[])?))
    }

    /// Forgets the files of these questions and keeps the questions as rejected, known by the
    /// bytes, so that [`Catalog::is_deleted_artwork`] knows the files again.
    pub(crate) fn remove_artwork(&self, questions: &[i64], files: &[i64]) -> Result<()> {
        self.batch(|| {
            self.execute(
                "UPDATE questions SET state = 'rejected'
                 WHERE id IN (SELECT value FROM json_each(?1))",
                [id_list(questions)],
            )?;
            self.execute(
                "UPDATE OR REPLACE questions SET subject = ?1 || f.sha256 FROM files f
                 WHERE f.id = json_extract(questions.proposal, '$.file') AND f.sha256 IS NOT NULL
                   AND questions.id IN (SELECT value FROM json_each(?2))
                   AND f.id IN (SELECT value FROM json_each(?3))",
                (DELETED, id_list(questions), id_list(files)),
            )?;
            self.remove(&[], files)
        })
    }

    /// Whether any artwork without a game was ever deleted. Spares reading files to know them.
    pub(crate) fn has_deleted_artwork(&self) -> Result<bool> {
        let found = self.rows(
            // `;` follows `:`, so this is the part of the index with that start.
            "SELECT 1 FROM questions WHERE subject > ?1 AND subject < 'unmatched-media:sha256;'
             LIMIT 1",
            [DELETED],
            |_| Ok(()),
        )?;
        Ok(!found.is_empty())
    }

    /// Whether the person deleted a file with these bytes while it had no game.
    pub(crate) fn is_deleted_artwork(&self, sha256: &str) -> Result<bool> {
        let subject = format!("{DELETED}{sha256}");
        let found =
            self.rows("SELECT 1 FROM questions WHERE subject = ?1", [subject], |_| Ok(()))?;
        Ok(!found.is_empty())
    }

    /// Whether a game has the file as a picture, video or manual.
    pub(crate) fn is_shown(&self, file: i64) -> Result<bool> {
        let found =
            self.rows("SELECT 1 FROM media WHERE file_id = ?1 LIMIT 1", [file], |_| Ok(()))?;
        Ok(!found.is_empty())
    }

    /// Answers questions of [`UNMATCHED`] without the person: links each file to its games, or
    /// to none when a game shows it already. Undo takes all of it back at once.
    pub(crate) fn settle(&self, settled: &[(i64, Vec<(i64, NewMedia)>)]) -> Result<()> {
        self.batch(|| {
            let mut before = Before::default();
            for (question, links) in settled {
                for (release, media) in links {
                    self.link_media(*release, media, &mut before)?;
                }
                let answer = settled_as(links);
                before.questions.push((*question, QuestionState::Open));
                self.execute(
                    "UPDATE questions SET state = ?2 WHERE id = ?1",
                    (question, answer.as_str()),
                )?;
            }
            self.remember("answers", &before)?;
            Ok(())
        })
    }

    /// The same at the end of an import, for questions in this state. Undo of the import takes
    /// it back.
    pub(crate) fn settle_for_import(
        &self,
        settled: &[(i64, Vec<(i64, NewMedia)>)],
        state: QuestionState,
        changes: &mut ImportChanges,
    ) -> Result<()> {
        if !settled.is_empty() {
            // The person's last answers can't be undone over it.
            self.forget_undo()?;
        }
        for (question, links) in settled {
            for (release, media) in links {
                self.link_imported(*release, media, None, changes)?;
            }
            changes.answered.push((*question, state));
            self.execute(
                "UPDATE questions SET state = ?2 WHERE id = ?1",
                (question, settled_as(links).as_str()),
            )?;
        }
        Ok(())
    }

    /// The started file of each game, by its console.
    pub(crate) fn entry_names(&self) -> Result<Vec<(i64, String, String)>> {
        self.rows(
            "SELECT r.id, r.system, p.name FROM releases r
             JOIN release_files p ON p.release_id = r.id WHERE p.is_entry",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    }

    fn accept(&self, question: &Question, before: &mut Before) -> Result<()> {
        let Some(release) = question.release else {
            return Err(Error::Refused("choose the game first".into()));
        };
        match &question.proposal {
            Proposal::Field { field, value, raw, source, .. } if is_name_match(&question.group) => {
                let current = self.field(release, *field)?;
                // Filled meanwhile, by the person or another source.
                if current.is_personal() || (current.shown().is_some() && current.source.is_some())
                {
                    return Ok(());
                }
                let value = FieldValue {
                    imported: Some(value.clone()),
                    raw: raw.clone(),
                    source: *source,
                    ..current.clone()
                };
                before.fields.push((release, *field, current));
                self.put_field(release, *field, &value)
            }
            Proposal::Field { field, value, .. }
                if [DESTINATION_CHANGE, ARCADE_TITLE].contains(&question.group.as_str()) =>
            {
                let current = self.field(release, *field)?;
                if question.group == ARCADE_TITLE && current.is_personal() {
                    return Ok(());
                }
                let value =
                    FieldValue { edited: Some(value.clone()), cleared: false, ..current.clone() };
                before.fields.push((release, *field, current));
                self.put_field(release, *field, &value)
            }
            Proposal::Field { field, value, raw, source, matched } => {
                if let Some(matched) = matched {
                    before.matches.push((release, self.matches(&[release])?.remove(&release)));
                    self.set_match(release, &accepted(matched))?;
                }
                let value = FieldValue {
                    imported: Some(value.clone()),
                    raw: raw.clone(),
                    source: *source,
                    ..FieldValue::default()
                };
                before.fields.push((release, *field, self.field(release, *field)?));
                self.put_field(release, *field, &value)
            }
            Proposal::Better { field, shown, value, .. } => {
                let current = self.field(release, *field)?;
                if current.is_personal() || current.shown() != Some(shown) {
                    return Ok(());
                }
                let value = FieldValue { edited: Some(value.clone()), ..current.clone() };
                before.fields.push((release, *field, current));
                self.put_field(release, *field, &value)
            }
            Proposal::Match { matched, values } => {
                before.matches.push((release, self.matches(&[release])?.remove(&release)));
                self.set_match(release, &accepted(matched))?;
                for (&field, value) in values {
                    let current = self.field(release, field)?;
                    if current.is_personal() || current.source.is_some() {
                        continue;
                    }
                    before.fields.push((release, field, current.clone()));
                    let value = FieldValue { imported: Some(value.clone()), raw: None, ..current };
                    self.put_field(release, field, &value)?;
                }
                Ok(())
            }
            Proposal::Media(new) if question.group == UNMATCHED => {
                // Version 1.5.0 took most of them for covers, whatever their names say.
                let file = self.files(&[new.file])?.pop();
                let kind = file.map_or(new.kind, |file| said_by_name(&file.path, new.kind).1);
                self.link_media(release, &NewMedia { kind, ..new.clone() }, before).map(drop)
            }
            Proposal::Media(new) if is_name_match(&question.group) => {
                self.link_media(release, new, before).map(drop)
            }
            Proposal::Media(new) => self.link_main_media(release, new, before),
            Proposal::Fetched { .. } => {
                Err(Error::Refused("a fetched picture is stored before it is linked".into()))
            }
            Proposal::Save { copy } => self.make_newest(*copy, before),
        }
    }
}

/// The answer to a question about a picture: none of its links says that a game shows it already.
fn settled_as(links: &[(i64, NewMedia)]) -> QuestionState {
    if links.is_empty() { QuestionState::Rejected } else { QuestionState::Accepted }
}

/// A match by name that the person said yes to counts as their answer.
fn accepted(matched: &Match) -> Match {
    let mut matched = matched.clone();
    if matched.algo == "name" {
        matched.algo = ANSWER.into();
    }
    matched
}

impl Catalog {
    /// The question about this subject, if it was asked, whatever its answer.
    pub(crate) fn asked(&self, subject: &str) -> Result<Option<i64>> {
        let found: Vec<i64> =
            self.rows("SELECT id FROM questions WHERE subject = ?1", [subject], |r| r.get(0))?;
        Ok(found.first().copied())
    }

    pub fn question(&self, id: i64) -> Result<Option<Question>> {
        Ok(self.rows("SELECT * FROM questions WHERE id = ?1", [id], question)?.pop())
    }

    /// Offers better values of details in place of those that were offered before and nobody
    /// answered, each with what every database says. One that the person refused or ignored isn't
    /// asked again. Returns the games of those that it asks.
    pub(crate) fn offer_better(
        &self,
        better: &[(NewQuestion, Vec<(String, String)>)],
    ) -> Result<Vec<i64>> {
        self.batch(|| {
            self.execute(
                "DELETE FROM questions WHERE state = 'open' AND grp > ?1 || ':' AND grp < ?1 || ';'",
                [BETTER_DETAIL],
            )?;
            let mut asked = Vec::new();
            for (question, values) in better {
                let (Some(release), Proposal::Better { field, shown, .. }) =
                    (question.release, &question.proposal)
                else {
                    continue;
                };
                self.keep_said(release, *field, shown, values)?;
                if self.ask(question)? {
                    asked.push(release);
                }
            }
            Ok(asked)
        })
    }

    /// Takes back a question, so that the same evidence may ask it again.
    pub(crate) fn forget_question(&self, id: i64) -> Result<()> {
        self.execute("DELETE FROM questions WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Replaces what a question proposes, such as a fetched picture once it is stored.
    pub(crate) fn set_proposal(&self, id: i64, proposal: &Proposal) -> Result<()> {
        self.execute("UPDATE questions SET proposal = ?2 WHERE id = ?1", (id, to_json(proposal)?))?;
        Ok(())
    }

    /// Whether the question is about a picture of the region that its game is of.
    fn is_of_own_region(&self, question: &Question) -> Result<bool> {
        let (Proposal::Media(NewMedia { region: Some(region), .. }), Some(release)) =
            (&question.proposal, question.release)
        else {
            return Ok(false);
        };
        let own = self.field(release, Field::Region)?;
        let own = own.shown().unwrap_or_default();
        Ok(region.split("; ").any(|region| own.split("; ").any(|own| own == region)))
    }

    pub(super) fn link_media(
        &self,
        release: i64,
        new: &NewMedia,
        before: &mut Before,
    ) -> Result<i64> {
        let known = self.rows(
            "SELECT id FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
            (release, new.file, new.kind.as_str()),
            |r| r.get(0),
        )?;
        if let Some(&media) = known.first() {
            self.brought_too(release, new)?;
            return Ok(media);
        }
        let media = self.add_media(release, new)?;
        before.added_media.push(media);
        Ok(media)
    }

    pub(super) fn link_main_media(
        &self,
        release: i64,
        new: &NewMedia,
        before: &mut Before,
    ) -> Result<()> {
        let main = self.main_media(release, new.kind)?;
        let media = self.link_media(release, new, before)?;
        before.main_media.push((release, new.kind, main));
        self.set_main_media(release, new.kind, Some((media, true)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::edits::Edit;
    use crate::catalog::files::FileKind;
    use crate::testing::{game, listed_file, media};
    use formats::model::MediaType;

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
            proposal: Proposal::Media(media(file, MediaType::Cover)),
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
            matched: None,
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

    #[test]
    fn linking_a_picture_does_not_replace_the_cover_of_the_game() {
        let (catalog, games) = better_covers(1);
        let had = catalog.releases(&games).unwrap()[0].media[0].clone();
        let file = listed_file(&catalog, FileKind::Media, "media/unmatched/covers/Orb.png", 1);
        let question =
            NewQuestion { group: UNMATCHED.into(), ..cover_question(1, Some(games[0]), file) };
        catalog.ask(&question).unwrap();
        let asked = catalog.questions(QuestionState::Open).unwrap();
        let asked = asked.iter().find(|question| question.group == UNMATCHED).unwrap();
        catalog.answer(&[asked.id], QuestionState::Accepted).unwrap();
        let now = catalog.releases(&games).unwrap().remove(0).media;
        assert_eq!((now.len(), &now[0]), (2, &had));
        undo_last(&catalog);
        assert_eq!(catalog.releases(&games).unwrap()[0].media, [had]);
    }
}
