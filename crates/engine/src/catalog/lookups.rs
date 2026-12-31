//! Find artwork and details (J22.5): the last lookup, what it found for each game at each site,
//! and the person's choices about it. Its Undo stays possible until the next lookup starts.

use super::edits::FieldValue;
use super::questions::{Proposal, QuestionState};
use super::releases::NewMedia;
use super::{Catalog, from_json, named, to_json};
use crate::online_sources::thumbnails::record_key;
use crate::{Error, Result};
use formats::model::{Field, MediaType};
use serde::{Deserialize, Serialize};

/// What the person asked to look up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookupPlan {
    pub games: Vec<i64>,
    /// Kinds of picture that are looked for.
    pub kinds: Vec<MediaType>,
    /// Empty details are filled from the game databases.
    pub details: bool,
    /// The sites asked online, by id. Empty when none was allowed.
    pub sites: Vec<String>,
    /// Where the person started, for the window: `one`, `ticked` or `filter:<kind>`.
    pub scope: String,
}

formats::named_enum! {
    LookupState {
        /// Running, or it was when the app closed.
        Running = "running",
        /// The person stopped it. The queues keep the rest.
        Stopped = "stopped",
        Finished = "finished",
        /// Everything it brought left the vault again.
        Undone = "undone",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lookup {
    pub id: i64,
    pub plan: LookupPlan,
    pub state: LookupState,
    pub started_at: String,
}

/// How a site found a game, in the words of the import's Check matches (J26.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// By its checksum: the same file.
    SameFile,
    /// By the serial of a disc, by the set name of an arcade game, or by a match that the person
    /// accepted before. Only the databases find so, and only details.
    Known,
    /// By the whole name with region. Can't tell; answered together per console.
    SameName,
    /// By the title only. Can't tell; answered one by one.
    TitleOnly,
}

/// What one site found for one game. `how` is `None` when it found nothing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub how: Option<How>,
    pub pictures: Vec<FoundPicture>,
    pub fields: Vec<FoundField>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundPicture {
    pub kind: MediaType,
    pub how: How,
    /// The site's own name of the picture.
    pub id: String,
    /// In the vault, for a picture found by checksum. One found by name waits for `question`.
    pub file: Option<i64>,
    pub region: Option<String>,
    pub source: Option<i64>,
    /// It came beside a picture of its kind that the game had, which stays the main one.
    pub beside: bool,
    /// The main one of its kind before, which becomes main again when this one leaves.
    pub main_before: Option<(i64, bool)>,
    pub question: Option<i64>,
    /// The question was asked by an earlier lookup, whose answer this one only shows.
    #[serde(default)]
    pub earlier: bool,
    /// The person made it the main one in this lookup's results.
    #[serde(default)]
    pub made_main: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundField {
    pub field: Field,
    pub value: String,
    /// The database that gave it.
    pub by: String,
    /// It was empty and was filled in. Otherwise it differs from the game's and is only offered.
    pub gap: bool,
    /// The detail before the lookup changed it, while it is changed.
    pub before: Option<FieldValue>,
}

impl FoundField {
    /// Whether the game has the found value from the lookup now. An import or the person can
    /// bring another one after it.
    pub fn is_taken(&self, current: &FieldValue) -> bool {
        let now = if self.gap { &current.imported } else { &current.edited };
        self.before.is_some() && now.as_ref() == Some(&self.value)
    }
}

/// What the person makes of a found picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Take {
    Leave,
    Beside,
    Main,
}

/// Where a found picture is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// It waits in the cache for an answer.
    Waiting,
    /// The person said Not the same.
    Refused,
    Out,
    Beside,
    Main,
}

impl Catalog {
    /// Starts a lookup: the one before can no longer be undone. The games wait in the queue of
    /// each site, which keeps only them.
    pub fn start_lookup(&self, plan: &LookupPlan) -> Result<i64> {
        self.batch(|| {
            self.execute("DELETE FROM found_lookups", [])?;
            for site in &plan.sites {
                self.execute("DELETE FROM online_queue WHERE site = ?1", [site])?;
                self.queue_lookups(site, &plan.games)?;
            }
            self.insert(
                "INSERT INTO found_lookups (plan, state) VALUES (?1, ?2)",
                (to_json(plan)?, LookupState::Running.as_str()),
            )
        })
    }

    /// The last lookup, until the next one starts.
    pub fn lookup(&self) -> Result<Option<Lookup>> {
        let found = self.rows("SELECT * FROM found_lookups ORDER BY id DESC LIMIT 1", [], |r| {
            Ok(Lookup {
                id: r.get("id")?,
                plan: from_json(&r.get::<_, String>("plan")?)?,
                state: named(r, "state", LookupState::parse)?,
                started_at: r.get("started_at")?,
            })
        })?;
        Ok(found.into_iter().next())
    }

    pub fn set_lookup_state(&self, lookup: i64, state: LookupState) -> Result<()> {
        self.execute(
            "UPDATE found_lookups SET state = ?2 WHERE id = ?1",
            (lookup, state.as_str()),
        )?;
        Ok(())
    }

    /// Keeps what a site found for a game.
    pub fn keep_found(&self, lookup: i64, release: i64, site: &str, found: &Found) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO found_games (lookup_id, release_id, site, found)
             VALUES (?1, ?2, ?3, ?4)",
            (lookup, release, site, to_json(found)?),
        )?;
        Ok(())
    }

    /// Adds a picture to what a site found for a game, which a game cut off part-way already
    /// has, and with `None` only notes that the game was asked. A picture noted before stays as
    /// it is.
    pub fn add_found(
        &self,
        lookup: i64,
        release: i64,
        site: &str,
        picture: Option<&FoundPicture>,
    ) -> Result<()> {
        self.batch(|| {
            let mut found = self
                .found_for(lookup, release)?
                .into_iter()
                .find_map(|(from, found)| (from == site).then_some(found))
                .unwrap_or_default();
            if let Some(picture) = picture.filter(|p| found.pictures.iter().all(|f| f.id != p.id)) {
                found.pictures.push(picture.clone());
            }
            found.how = found.pictures.iter().map(|picture| picture.how).min();
            self.keep_found(lookup, release, site, &found)
        })
    }

    /// `(game, site, found)` of a lookup, by game and site.
    pub fn found(&self, lookup: i64) -> Result<Vec<(i64, String, Found)>> {
        self.rows(
            "SELECT release_id, site, found FROM found_games WHERE lookup_id = ?1
             ORDER BY release_id, site",
            [lookup],
            |r| Ok((r.get(0)?, r.get(1)?, from_json(&r.get::<_, String>(2)?)?)),
        )
    }

    /// What each site found for one game of a lookup, without reading the other games.
    pub fn found_for(&self, lookup: i64, release: i64) -> Result<Vec<(String, Found)>> {
        self.rows(
            "SELECT site, found FROM found_games WHERE lookup_id = ?1 AND release_id = ?2
             ORDER BY site",
            (lookup, release),
            |r| Ok((r.get(0)?, from_json(&r.get::<_, String>(1)?)?)),
        )
    }

    /// Where a found picture is now. One that was found by name is in the vault after Same
    /// game, as the file that the question links.
    pub fn placed(&self, release: i64, picture: &FoundPicture) -> Result<(Placed, Option<i64>)> {
        let mut file = picture.file;
        if let Some(id) = picture.question {
            let Some(question) = self.question(id)? else { return Ok((Placed::Out, None)) };
            match (question.state, question.proposal) {
                (QuestionState::Rejected, _) => return Ok((Placed::Refused, None)),
                (QuestionState::Accepted, Proposal::Media(media)) => file = Some(media.file),
                (QuestionState::Accepted, _) => return Ok((Placed::Out, None)),
                _ => return Ok((Placed::Waiting, None)),
            }
        }
        // The person can have removed it, and then it went to the computer's bin.
        let file = match file {
            Some(file) => self.files(&[file])?.pop().map(|file| file.id),
            None => None,
        };
        let Some(file) = file else { return Ok((Placed::Out, None)) };
        let linked = self.rows(
            "SELECT is_main FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
            (release, file, picture.kind.as_str()),
            |r| r.get::<_, bool>(0),
        )?;
        let placed = match linked.first() {
            None => Placed::Out,
            Some(true) => Placed::Main,
            Some(false) => Placed::Beside,
        };
        Ok((placed, Some(file)))
    }

    /// Puts a found picture where the person wants it. Leaving it takes the link away, and the
    /// main picture of its kind is the one from before again.
    pub fn place_found(&self, release: i64, picture: &FoundPicture, take: Take) -> Result<()> {
        self.batch(|| {
            let (placed, file) = self.placed(release, picture)?;
            if (placed, file) == (Placed::Out, None) && take != Take::Leave {
                return Err(Error::Refused("this picture is no longer in the vault".into()));
            }
            let Some(file) = file.filter(|_| placed != Placed::Refused) else { return Ok(()) };
            let kind = picture.kind;
            let before_is_there = |main: (i64, bool)| -> Result<bool> {
                let found = self.rows(
                    "SELECT 1 FROM media WHERE id = ?1 AND release_id = ?2 AND kind = ?3",
                    (main.0, release, kind.as_str()),
                    |r| r.get::<_, i64>(0),
                )?;
                Ok(!found.is_empty())
            };
            let before = match picture.main_before {
                Some(main) if before_is_there(main)? => Some(main),
                _ => None,
            };
            if take == Take::Leave {
                self.execute(
                    "DELETE FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
                    (release, file, kind.as_str()),
                )?;
                // Another one can be the main one by the person's choice since.
                if placed == Placed::Main {
                    self.set_main_media(release, kind, before)?;
                }
            } else {
                let new = NewMedia {
                    file,
                    kind,
                    region: picture.region.clone(),
                    language: None,
                    disc: None,
                    source: picture.source,
                    smaller: false,
                };
                // A picture of a kind that the game lacked is its main one by itself.
                let media = self.add_media(release, &new)?;
                match (take, before) {
                    (Take::Main, _) if picture.beside => {
                        self.set_main_media(release, kind, Some((media, true)))?
                    }
                    (Take::Beside, Some(before)) => {
                        self.set_main_media(release, kind, Some(before))?
                    }
                    _ => {}
                }
            }
            self.touch(&[release]);
            Ok(())
        })
    }

    /// Gives a detail a found value, or the one it had before. Returns what it had, for the
    /// way back.
    pub fn take_found_field(
        &self,
        release: i64,
        found: &FoundField,
        take: bool,
    ) -> Result<Option<FieldValue>> {
        self.batch(|| {
            let current = self.field(release, found.field)?;
            match (take, found.before.as_ref().filter(|_| found.is_taken(&current))) {
                (true, None) => {
                    let value = match found.gap {
                        true => FieldValue {
                            imported: Some(found.value.clone()),
                            raw: None,
                            source: None,
                            ..current.clone()
                        },
                        false => FieldValue {
                            edited: Some(found.value.clone()),
                            cleared: false,
                            ..current.clone()
                        },
                    };
                    self.put_field(release, found.field, &value)?;
                    // What every database said stays while the value is left out, and shows again.
                    if found.gap {
                        self.execute(
                            "INSERT OR IGNORE INTO database_details
                               (release_id, field, place, database, value)
                             VALUES (?1, ?2, 0, ?3, ?4)",
                            (release, found.field.as_str(), &found.by, &found.value),
                        )?;
                    }
                    Ok(Some(current))
                }
                (false, Some(before)) => {
                    // A value that an import has too stays.
                    if !found.gap {
                        let (edited, cleared) = (before.edited.clone(), before.cleared);
                        let value = FieldValue { edited, cleared, ..current };
                        self.put_field(release, found.field, &value)?;
                    } else if current.source.is_none() {
                        let (edited, cleared) = (current.edited, current.cleared);
                        let value = FieldValue { edited, cleared, ..before.clone() };
                        self.put_field(release, found.field, &value)?;
                    }
                    Ok(None)
                }
                (_, before) => Ok(before.cloned()),
            }
        })
    }

    /// Asks a question and returns its id, or the id of the same one asked before with `true`.
    pub(crate) fn ask_or_find(&self, new: &super::questions::NewQuestion) -> Result<(i64, bool)> {
        match self.ask_id(new)? {
            Some(id) => Ok((id, false)),
            None => Ok((self.asked(&new.subject)?.unwrap_or_default(), true)),
        }
    }

    /// Takes back what the lookup brought: its pictures and details leave, with the site's
    /// records of them, so that the next lookup can find them again, and the questions it asked
    /// are forgotten, except "Not the same". A picture that the person made the main one
    /// elsewhere since stays, and so does one that an import or the person brought too, as a
    /// detail changed since does. Returns the files that left.
    pub fn undo_lookup(&self, lookup: i64) -> Result<Vec<i64>> {
        self.batch(|| {
            let mut files = Vec::new();
            for (release, _, found) in self.found(lookup)? {
                for picture in found.pictures.iter().filter(|picture| !picture.earlier) {
                    let (placed, file) = self.placed(release, picture)?;
                    if placed == Placed::Main
                        && !picture.made_main
                        && self.is_chosen(release, picture, file)?
                    {
                        continue;
                    }
                    if let Some(file) = file
                        && self.is_also_from_elsewhere(release, picture, file)?
                    {
                        if picture.made_main {
                            self.place_found(release, picture, Take::Beside)?;
                        }
                        continue;
                    }
                    files.extend(file);
                    self.place_found(release, picture, Take::Leave)?;
                    if let Some(id) = picture.question.filter(|_| placed != Placed::Refused) {
                        self.forget_question(id)?;
                    }
                    if let Some(source) = picture.source {
                        self.execute(
                            "DELETE FROM source_records WHERE source_id = ?1 AND key = ?2",
                            (source, record_key(release, &picture.id)),
                        )?;
                    }
                }
                for field in found.fields.iter().filter(|field| field.before.is_some()) {
                    self.take_found_field(release, field, false)?;
                }
            }
            self.set_lookup_state(lookup, LookupState::Undone)?;
            files.sort_unstable();
            files.dedup();
            Ok(files)
        })
    }

    /// Whether an import or the person added the same picture after the lookup, whose own it is
    /// since then ([`Catalog::brought_too`]).
    fn is_also_from_elsewhere(
        &self,
        release: i64,
        picture: &FoundPicture,
        file: i64,
    ) -> Result<bool> {
        let sources: Vec<Option<i64>> = self.rows(
            "SELECT source_id FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3",
            (release, file, picture.kind.as_str()),
            |r| r.get(0),
        )?;
        Ok(sources.first().is_some_and(|source| *source != picture.source))
    }

    /// Whether the person chose the picture as the main one of its kind.
    fn is_chosen(&self, release: i64, picture: &FoundPicture, file: Option<i64>) -> Result<bool> {
        let chosen = self.rows(
            "SELECT 1 FROM media WHERE release_id = ?1 AND file_id = ?2 AND kind = ?3
               AND is_main AND chosen",
            (release, file, picture.kind.as_str()),
            |r| r.get::<_, i64>(0),
        )?;
        Ok(!chosen.is_empty())
    }
}
