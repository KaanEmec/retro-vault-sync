//! Media and details for games that the vault has. The rules settle before the copy what an
//! import may replace, on every route. The rule "Ask me" shows the differences side by side,
//! and what isn't answered waits in Needs attention. A personal edit is never replaced by a
//! rule, only by an answer for its own game, and a replaced picture stays in the vault. A picture
//! that the source may have made smaller takes the place of one that the game has only when that
//! one has fewer pixels, and another site's picture only comes beside.

use super::again::{Compared, ask_media, own_card, same_source};
use super::layout::details;
use super::match_certainty::{Candidate, Verdict, accepted, takes_from_another_edition};
use super::plan::{Choices, KindCount};
use super::selection;
use super::source::{FoundGame, FoundMedia, Source, SourceFile};
use crate::catalog::Catalog;
use crate::catalog::edits::{FieldValue, Imported};
use crate::catalog::questions::{NewQuestion, Proposal};
use crate::catalog::releases::{NewMedia, Release};
use crate::catalog::undo::ImportChanges;
use crate::hash;
use crate::media::pixels;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::model::{Field, MediaType};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

formats::named_enum! {
    /// What an import does with one kind of media or one detail of a game that the vault has.
    Rule {
        /// Leaves the kind out, also for new games.
        Skip = "skip",
        /// Adds what a game lacks. Anything it has stays. The usual answer.
        FillGaps = "fill_gaps",
        /// Adds new media beside what the game has. Only for media.
        AddBeside = "add_beside",
        /// Takes the source's media and details where they differ. The new picture becomes the
        /// main one, and the old one stays.
        Overwrite = "overwrite",
        /// Shows each difference side by side.
        Ask = "ask",
    }
}

formats::named_enum! {
    /// An answer in Compare.
    Answer {
        KeepMine = "keep_mine",
        TakeNew = "take_new",
        /// Only for media: the new one comes in beside the old one.
        KeepBoth = "keep_both",
    }
}

/// A kind of media or a detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "of", content = "name")]
pub enum Kind {
    Media(MediaType),
    Detail(Field),
}

impl Kind {
    /// The group of its questions in Needs attention.
    pub fn group(self) -> String {
        match self {
            Kind::Media(kind) => format!("media:{kind}"),
            Kind::Detail(field) => format!("field:{field}"),
        }
    }
}

/// What an import may replace in games that the vault has. Every import starts with Fill gaps
/// only, so that nobody overwrites something by habit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Overwrite {
    /// The rule for every kind that `media` and `details` don't name.
    pub all: Rule,
    pub media: BTreeMap<MediaType, Rule>,
    pub details: BTreeMap<Field, Rule>,
    /// What the person answered in Compare.
    pub answers: Vec<Answered>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    pub kind: Kind,
    /// The game of the source, by the key of its entry. `None` answers the rest of the kind,
    /// apart from personal edits.
    pub game: Option<String>,
    pub answer: Answer,
}

impl Default for Overwrite {
    fn default() -> Overwrite {
        Overwrite {
            all: Rule::FillGaps,
            media: BTreeMap::new(),
            details: BTreeMap::new(),
            answers: Vec::new(),
        }
    }
}

/// Where an import that starts from the vault may bring media and details.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Limit {
    /// Games of this system.
    System(String),
    /// These games of the vault.
    Games(BTreeSet<i64>),
}

impl Overwrite {
    pub fn rule(&self, kind: Kind) -> Rule {
        let named = match kind {
            Kind::Media(kind) => self.media.get(&kind),
            Kind::Detail(field) => self.details.get(&field),
        };
        named.copied().unwrap_or(self.all)
    }

    /// Fill gaps only, with no answers: what every import starts with.
    pub fn is_usual(&self) -> bool {
        *self == Overwrite::default()
    }

    /// Refuses what has no meaning: adding a detail beside another, or keeping both texts.
    pub(super) fn check(&self) -> Result<()> {
        let beside = self.all == Rule::AddBeside
            || self.details.values().any(|rule| *rule == Rule::AddBeside);
        let both = |answered: &Answered| {
            answered.answer == Answer::KeepBoth && matches!(answered.kind, Kind::Detail(_))
        };
        if beside || self.answers.iter().any(both) {
            return Err(Error::Invalid("only media can be added beside".into()));
        }
        Ok(())
    }

    pub(crate) fn answers(&self) -> Answers<'_> {
        let given = self.answers.iter();
        Answers(given.map(|a| ((a.kind, a.game.as_deref()), a.answer)).collect())
    }
}

/// The answers of Compare, found quickly. A later answer wins.
pub(crate) struct Answers<'a>(HashMap<(Kind, Option<&'a str>), Answer>);

impl Answers<'_> {
    /// The answer for one game. A personal edit takes only an answer for its own game.
    pub fn of(&self, kind: Kind, game: &str, is_personal: bool) -> Option<Answer> {
        let own = self.0.get(&(kind, Some(game)));
        own.or_else(|| self.0.get(&(kind, None)).filter(|_| !is_personal)).copied()
    }
}

/// A kind of media or a detail that a game of the vault has otherwise than the source.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub kind: Kind,
    /// The game of the source, by the key of its entry. An answer names it.
    pub game: String,
    /// The game of the vault.
    pub release: i64,
    pub title: String,
    /// What the vault shows: the text, or the place of the main file in the vault. `None` for
    /// a detail that the person cleared.
    pub old: Option<String>,
    /// The text, or the path of the file in the source.
    pub new: String,
    /// The person edited the detail or chose the main file. Only an answer for this game
    /// replaces it.
    pub edited: bool,
}

/// Every difference between the games of the source that the choices take and their games in
/// the vault, whatever the rules: for the number of games per kind beside each rule, and with
/// the rule "Ask me" for Compare. Media that a game only lacks are no difference, because every
/// rule but Skip adds them. Only the catalog is read, and one file of a game's kind is shown.
/// An accepted match gives all of its details only with the verdict Same file in `candidates`
/// (D-52), as [`super::match_certainty::candidates`] judges them.
pub fn differences(
    vault: &Vault,
    source: &Source,
    compared: &Compared,
    choices: &Choices,
    candidates: &[Candidate],
) -> Result<Vec<Difference>> {
    let taken = selection::taken(source, choices, Some(compared));
    let mut pairs = Vec::new();
    for (index, game) in source.games.iter().enumerate().filter(|(i, _)| taken[*i].is_taken()) {
        let system = choices.of(&source.groups[game.group]).1;
        let known = &compared.games[index];
        if let Some(release) = selection::in_vault(game, system, choices, Some(known)) {
            pairs.push((index, game, release, known.release(system).is_none()));
        }
    }
    let ids: Vec<i64> = pairs.iter().map(|(_, _, release, _)| *release).collect();
    let releases: HashMap<i64, Release> =
        vault.catalog.releases(&ids)?.into_iter().map(|release| (release.id, release)).collect();
    // A source that wasn't imported before has no id yet, and no source has 0.
    let source_id = same_source(source, vault)?.unwrap_or(0);
    let own = own_card(source)?;
    let mut found = Vec::new();
    for (index, game, release, is_match) in pairs {
        let Some(release) = releases.get(&release) else { continue };
        let difference = |kind, old: Option<&str>, new: String, edited| Difference {
            kind,
            game: game.key().to_string(),
            release: release.id,
            title: release.title().to_string(),
            old: old.map(str::to_string),
            new,
            edited,
        };
        let (mut details, _) = details(game, source_id);
        // What the app wrote to its own card is no difference, as in the import itself.
        if let Some(own) = &own {
            own.take_echoes(&game.entries, release, &mut details.values);
        }
        if is_match && !is_same_file(candidates, index, release.id) {
            details.values.retain(|field, _| takes_from_another_edition(*field));
        }
        for (field, value) in &vault.catalog.removed_values(release.id)? {
            details.values.retain(|other, found| other != field || found != value);
        }
        for (&field, value) in &details.values {
            let current = release.fields.get(&field).cloned().unwrap_or_default();
            if let Look::Differs { personal } = look(&current, value)
                && !is_counter(field)
            {
                found.push(difference(
                    Kind::Detail(field),
                    current.shown(),
                    value.clone(),
                    personal,
                ));
            }
        }
        let had = had_for(vault, release, game);
        let mut seen = HashSet::new();
        for picture in &game.media {
            let held = compared.held.get(&picture.file.path);
            let media = choices.kind(source, picture);
            let is_linked =
                release.media.iter().any(|m| Some(&m.file.id) == held && m.kind == media);
            let had = had.get(&media).copied().unwrap_or_default();
            // A picture that only comes beside is asked about by nobody, and neither is one that
            // the person removed from the game.
            if is_linked
                || !had.any
                || beside_only(picture, had)
                || is_removed(&vault.catalog, release.id, media, &picture.file, &())?
                || !seen.insert(media)
            {
                continue;
            }
            let main = release.media.iter().find(|m| m.kind == media && m.is_main);
            let old = main.map(|main| main.file.path.as_str());
            let new = picture.file.path.to_string_lossy().into_owned();
            found.push(difference(Kind::Media(media), old, new, had.chosen));
        }
    }
    Ok(found)
}

/// Whether a game of the source that the person accepted as `release` is that very file.
pub(super) fn is_same_file(candidates: &[Candidate], game: usize, release: i64) -> bool {
    accepted(candidates, game, release).is_some_and(|(_, found)| found.verdict == Verdict::SameFile)
}

/// How an incoming detail stands to the one in the vault.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Look {
    Same,
    /// A gap, or a guess: every rule but Skip fills it.
    Fill,
    Differs {
        personal: bool,
    },
}

/// Fill gaps fills only gaps (D-50): a value that the game has stays, also one that nobody
/// edited and that came from the same source. Another value comes only by Overwrite or Ask.
/// A value that the app only guessed, from the file name or the game database, has no source
/// and counts as a gap (D-59).
pub(crate) fn look(current: &FieldValue, incoming: &str) -> Look {
    let personal = current.is_personal();
    if current.imported.as_deref() == Some(incoming) {
        return Look::Same;
    }
    match current.shown() {
        _ if !personal && current.source.is_none() => Look::Fill,
        Some(shown) if shown == incoming => Look::Same,
        _ => Look::Differs { personal },
    }
}

/// What happens to a detail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Change {
    Leave,
    /// Takes the value and keeps a personal edit over it.
    Fill,
    /// Takes the value in place of everything, a personal edit included.
    Replace,
    /// A personal edit that the rule would have replaced. It stays.
    Kept,
    Ask,
}

pub(super) fn change(look: Look, rule: Rule, answer: Option<Answer>, field: Field) -> Change {
    match (look, rule) {
        (_, Rule::Skip) | (Look::Same, _) => Change::Leave,
        (Look::Fill, _) => Change::Fill,
        // These go up by playing. A lower or higher number is nothing to replace.
        _ if is_counter(field) => Change::Leave,
        (Look::Differs { personal: true }, Rule::Overwrite) => Change::Kept,
        (Look::Differs { .. }, Rule::Overwrite) => Change::Replace,
        (Look::Differs { .. }, Rule::Ask) => match answer {
            Some(Answer::TakeNew) => Change::Replace,
            Some(_) => Change::Leave,
            None => Change::Ask,
        },
        _ => Change::Leave,
    }
}

/// What happens to a new picture, video or manual of a game that the vault has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Placing {
    Leave,
    /// Linked beside the others. It is the main one only when the game had none of its kind.
    Link,
    /// Linked as the main one. The old one stays, and can be chosen again.
    Main {
        chosen: bool,
    },
    Ask,
}

/// What the game has of the kind.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Had {
    pub any: bool,
    /// The person chose the main one.
    pub chosen: bool,
    /// How many pixels the main picture has, read only when a picture that the source may have
    /// made smaller comes (D-102).
    pub main_pixels: Option<u64>,
}

/// `is_first` tells the first new file of its kind for the game from the others: only it can
/// become the main one.
pub(super) fn placing(rule: Rule, had: Had, answer: Option<Answer>, is_first: bool) -> Placing {
    let main = |chosen| if is_first { Placing::Main { chosen } } else { Placing::Link };
    match rule {
        Rule::Skip => Placing::Leave,
        _ if !had.any => Placing::Link,
        Rule::FillGaps => Placing::Leave,
        Rule::AddBeside => Placing::Link,
        // The person's own choice stays the main one.
        Rule::Overwrite if had.chosen => Placing::Link,
        Rule::Overwrite => main(false),
        Rule::Ask => match answer {
            Some(Answer::TakeNew) => main(true),
            Some(Answer::KeepBoth) => Placing::Link,
            Some(Answer::KeepMine) => Placing::Leave,
            None => Placing::Ask,
        },
    }
}

pub(super) fn is_counter(field: Field) -> bool {
    matches!(field, Field::PlayCount | Field::PlayTime | Field::LastPlayed)
}

/// The rules and answers of an import, for one game of the source.
pub(crate) struct Settle<'a> {
    pub overwrite: &'a Overwrite,
    pub answers: &'a Answers<'a>,
    /// The key of the game's entry in the source.
    pub game: &'a str,
}

/// What the rules did, and what they left to the person.
#[derive(Debug, Default)]
pub(crate) struct Brought {
    /// New questions for Needs attention.
    pub asked: usize,
    /// Personal edits that a rule would have replaced.
    pub kept: usize,
    /// Details that filled a gap.
    pub filled: usize,
    /// Details and main pictures that a rule or an answer replaced.
    pub replaced: usize,
    /// Pictures, videos and manuals that the game got.
    pub linked: usize,
}

impl Brought {
    pub fn add(&mut self, other: Brought) {
        self.asked += other.asked;
        self.kept += other.kept;
        self.filled += other.filled;
        self.replaced += other.replaced;
        self.linked += other.linked;
    }

    /// The game got something.
    pub fn changed(&self) -> bool {
        self.filled + self.replaced + self.linked > 0
    }
}

/// What the rules would do to the games of the vault, as far as a plan can tell.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Effects {
    pub filled_details: usize,
    /// Details and main pictures. The old pictures stay in the vault.
    pub replaced: usize,
    pub edits_kept: usize,
    /// Differences of the kinds with the rule Ask, and those of them without an answer.
    pub questions: usize,
    pub unanswered: usize,
}

impl Settle<'_> {
    pub fn details(
        &self,
        catalog: &Catalog,
        release: i64,
        details: &Imported,
        is_other_edition: bool,
        changes: &mut ImportChanges,
    ) -> Result<Brought> {
        let mut brought = Brought::default();
        for (&field, value) in &details.values {
            // The person deleted it from the detail's alternatives.
            if catalog.is_removed_value(release, field, value)? {
                continue;
            }
            let kind = Kind::Detail(field);
            let current = catalog.field(release, field)?;
            let raw = details.raw.get(&field).cloned();
            let source = details.source;
            match self.change(field, look(&current, value), is_other_edition) {
                Change::Leave => {}
                Change::Fill => {
                    brought.filled += 1;
                    catalog.take_field(release, field, details.value(field, current), changes)?;
                }
                Change::Replace => {
                    brought.replaced += 1;
                    let imported = Some(value.clone());
                    let value = FieldValue { imported, raw, source, ..FieldValue::default() };
                    catalog.take_field(release, field, value, changes)?;
                }
                Change::Kept => brought.kept += 1,
                Change::Ask => {
                    let question = NewQuestion {
                        group: kind.group(),
                        subject: format!("field:{release}:{field}:{value}"),
                        release: Some(release),
                        proposal: Proposal::Field {
                            field,
                            value: value.clone(),
                            raw,
                            source,
                            matched: None,
                        },
                    };
                    brought.asked += usize::from(catalog.ask_for_import(&question, changes)?);
                }
            }
        }
        Ok(brought)
    }

    pub fn media(
        &self,
        catalog: &Catalog,
        release: &Release,
        media: &[NewMedia],
        changes: &mut ImportChanges,
    ) -> Result<Brought> {
        let mut brought = Brought::default();
        let had = had(release);
        let mut seen = HashSet::new();
        for new in media {
            if release.media.iter().any(|m| m.file.id == new.file && m.kind == new.kind) {
                catalog.brought_too(release.id, new)?;
                continue;
            }
            if catalog.is_removed_media(release.id, new.file, new.kind)? {
                continue;
            }
            let had = had.get(&new.kind).copied().unwrap_or_default();
            let rule = self.overwrite.rule(Kind::Media(new.kind));
            let is_first = seen.insert(new.kind);
            match self.place(new.kind, had, is_first, new.smaller) {
                Placing::Leave => {}
                Placing::Link => {
                    brought.kept += usize::from(rule == Rule::Overwrite && had.chosen && is_first);
                    brought.linked += 1;
                    catalog.link_imported(release.id, new, None, changes)?;
                }
                Placing::Main { chosen } => {
                    brought.replaced += 1;
                    catalog.link_imported(release.id, new, Some(chosen), changes)?;
                }
                Placing::Ask => {
                    let is_new = ask_media(catalog, new.clone(), Some(release.id), changes)?;
                    brought.asked += usize::from(is_new);
                }
            }
        }
        Ok(brought)
    }

    /// What the rules do with an incoming detail, by how it stands to the game's.
    pub fn change(&self, field: Field, look: Look, is_other_edition: bool) -> Change {
        let kind = Kind::Detail(field);
        let answer = self.answers.of(kind, self.game, look == Look::Differs { personal: true });
        // Another edition's details only fill gaps. Its description may be asked about.
        let rule = match self.overwrite.rule(kind) {
            Rule::Overwrite if is_other_edition => Rule::FillGaps,
            rule => rule,
        };
        change(look, rule, answer, field)
    }

    /// Counts what details that stand so to a game's would do, for the plan. Returns whether
    /// any would fill a gap, replace a value or ask.
    pub fn count_details(
        &self,
        looks: &[(Field, Look)],
        is_other_edition: bool,
        effects: &mut Effects,
        kinds: &mut BTreeMap<Kind, KindCount>,
    ) -> bool {
        let mut brings = false;
        for &(field, look) in looks {
            let change = self.change(field, look, is_other_edition);
            let is_asked = self.overwrite.rule(Kind::Detail(field)) == Rule::Ask
                && matches!(look, Look::Differs { .. })
                && !is_counter(field);
            effects.questions += usize::from(is_asked);
            let count = kinds.entry(Kind::Detail(field)).or_default();
            count.questions += usize::from(is_asked);
            match change {
                Change::Leave => {}
                Change::Fill => {
                    effects.filled_details += 1;
                    count.planned += 1;
                }
                Change::Replace => {
                    effects.replaced += 1;
                    count.replaced += 1;
                    count.planned += 1;
                }
                Change::Kept => {
                    effects.edits_kept += 1;
                    count.kept += 1;
                }
                Change::Ask => {
                    effects.unanswered += 1;
                    count.unanswered += 1;
                }
            }
            brings |= !matches!(change, Change::Leave | Change::Kept);
        }
        brings
    }

    /// Where a new picture goes. One that only comes beside never takes the place of the main
    /// one, and isn't asked about. It comes beside it, where the person can choose it.
    fn place(&self, kind: MediaType, had: Had, is_first: bool, beside: bool) -> Placing {
        let rule = self.overwrite.rule(Kind::Media(kind));
        match placing(
            rule,
            had,
            self.answers.of(Kind::Media(kind), self.game, had.chosen),
            is_first,
        ) {
            Placing::Main { .. } | Placing::Ask if beside => Placing::Link,
            placing => placing,
        }
    }

    /// Counts what a new file of a kind would do to a game that has some of it, for the plan.
    /// Which files come is counted by the plan, because games can share one.
    pub fn count_media(
        &self,
        kind: MediaType,
        had: Had,
        beside: bool,
        effects: &mut Effects,
        count: &mut KindCount,
    ) {
        let rule = self.overwrite.rule(Kind::Media(kind));
        let is_asked = usize::from(rule == Rule::Ask && !beside);
        effects.questions += is_asked;
        count.questions += is_asked;
        match self.place(kind, had, true, beside) {
            Placing::Main { .. } => {
                effects.replaced += 1;
                count.replaced += 1;
            }
            Placing::Ask => {
                effects.unanswered += 1;
                count.unanswered += 1;
            }
            Placing::Link => {
                let is_kept = usize::from(rule == Rule::Overwrite && had.chosen);
                effects.edits_kept += is_kept;
                count.kept += is_kept;
            }
            Placing::Leave => {}
        }
    }

    /// Whether a new file of this kind waits for an answer, unless it only comes beside.
    pub fn asks_media(&self, kind: MediaType, had: Had) -> bool {
        self.place(kind, had, true, false) == Placing::Ask
    }

    /// Whether a new file of this kind would be used at all. Others aren't copied.
    pub fn takes_media(&self, kind: MediaType, had: Had) -> bool {
        let answer = self.answers.of(Kind::Media(kind), self.game, had.chosen);
        placing(self.overwrite.rule(Kind::Media(kind)), had, answer, true) != Placing::Leave
    }
}

/// [`had`], with the pixels of the main picture of each kind that the game of the source may
/// bring smaller.
pub(super) fn had_for(
    vault: &Vault,
    release: &Release,
    game: &FoundGame,
) -> HashMap<MediaType, Had> {
    let mut had = had(release);
    for picture in game.media.iter().filter(|picture| picture.smaller && !picture.alternative) {
        let Some(kind) = had.get_mut(&picture.kind).filter(|kind| kind.main_pixels.is_none())
        else {
            continue;
        };
        let main = release.media.iter().find(|m| m.kind == picture.kind && m.is_main);
        kind.main_pixels = main.and_then(|main| pixels(&vault.resolve(&main.file.path).ok()?));
    }
    had
}

/// Whether the person removed a file with the same bytes from the game, so that no import brings
/// them again. Its file may be in the computer's bin by now, so the vault's files don't tell.
pub(super) fn is_removed(
    catalog: &Catalog,
    release: i64,
    kind: MediaType,
    file: &SourceFile,
    progress: &dyn Progress,
) -> Result<bool> {
    let removed = catalog.removed_contents(release, kind)?;
    if removed.is_empty() {
        return Ok(false);
    }
    Ok(content(file, progress)?.is_some_and(|sha256| removed.contains(&sha256)))
}

/// Whether the person deleted a file with the same bytes as artwork without a game.
pub(super) fn is_deleted(
    catalog: &Catalog,
    file: &SourceFile,
    progress: &dyn Progress,
) -> Result<bool> {
    if !catalog.has_deleted_artwork()? {
        return Ok(false);
    }
    content(file, progress)?.map_or(Ok(false), |sha256| catalog.is_deleted_artwork(&sha256))
}

/// The SHA-256 of a file, or `None` when it can't be read. Copying it says what is wrong.
fn content(file: &SourceFile, progress: &dyn Progress) -> Result<Option<String>> {
    match hash::sha256(&file.path, progress) {
        Ok(sha256) => Ok(Some(sha256)),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        Err(_) => Ok(None),
    }
}

/// Whether a picture only comes beside the game's main one of its kind, never in its place:
/// another site's picture (D-101), or one that the source may have made smaller, unless the main
/// one has fewer pixels still (D-80, D-102). A main picture that can't be read counts as larger.
pub(super) fn beside_only(picture: &FoundMedia, had: Had) -> bool {
    let is_larger = || {
        let new = pixels(&picture.file.path);
        had.main_pixels.zip(new).is_some_and(|(main, new)| new > main)
    };
    picture.alternative || picture.smaller && !is_larger()
}

/// What a game has of each kind of media.
pub(crate) fn had(release: &Release) -> HashMap<MediaType, Had> {
    let mut had: HashMap<MediaType, Had> = HashMap::new();
    for media in &release.media {
        let kind = had.entry(media.kind).or_default();
        kind.any = true;
        kind.chosen |= media.is_main && media.chosen;
    }
    had
}
