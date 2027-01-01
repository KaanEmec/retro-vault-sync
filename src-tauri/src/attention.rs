//! Problems with files, questions, and the check that finds the problems.

use crate::details::source_name;
use crate::error::{Result, refused};
use crate::library::RemovalPreview;
use crate::log::time_text;
use crate::state::App;
use crate::system_files::{self, GameRef};
use engine::catalog::files::{self, FileKind, Status, StoredFile};
use engine::catalog::questions::{
    ARCADE_TITLE, BETTER_DETAIL, DESTINATION_CHANGE, Proposal, Question as Asked, QuestionState,
    UNMATCHED,
};
use engine::catalog::releases::{NewMedia, Release};
use engine::catalog::saves::SaveCopy;
use engine::health::{self, Depth, LastCheck};
use engine::import::leftovers::{self, said_by_name};
use engine::import::recognise::{DATABASE_MATCH, FILE_NAME_MATCH};
use engine::locate::Wanted;
use engine::manage;
use engine::online_sources::screenscraper::{self, NAME_MATCH};
use engine::system_files as engine_files;
use engine::vault::Vault;
use formats::model::{Field, MediaType};
use formats::paths::file_name;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use time::OffsetDateTime;

const EXAMPLES: usize = 12;

/// Why a site's suggestion is a question.
const FOUND_BY_NAME: &str = "Found online by the file name, not by the checksum.";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attention {
    pub problems: Vec<Problem>,
    pub questions: Vec<QuestionGroup>,
    pub ignored: usize,
    /// Questions that the vault itself can answer.
    pub certain: usize,
    pub can_undo: bool,
    pub last_check: Option<CheckResult>,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub system: Option<String>,
    pub games: usize,
    pub examples: Vec<GameRef>,
    pub consequence: &'static str,
    pub evidence: String,
    pub expected: Option<FileFacts>,
    pub current: Option<FileFacts>,
    pub locate: Wanted,
    pub ignored: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFacts {
    pub path: String,
    pub bytes: u64,
    pub sha256: Option<String>,
    pub changed_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct QuestionGroup {
    pub id: String,
    pub kind: &'static str,
    pub questions: Vec<Question>,
}

#[derive(Debug, Serialize)]
pub struct Question {
    pub id: i64,
    pub kind: &'static str,
    pub game: Option<GameRef>,
    /// What a picture or another media file shows.
    pub shows: Option<MediaType>,
    /// The game's name in the name of a picture without a game.
    pub about: Option<String>,
    pub current: Option<QuestionSide>,
    pub incoming: QuestionSide,
    pub evidence: &'static str,
    pub ignored: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionSide {
    pub text: String,
    pub field: Option<Field>,
    pub file_id: Option<i64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Accept,
    Reject,
    Ignore,
    Restore,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckResult {
    pub finished_at: String,
    pub files: u64,
    pub missing: u64,
    pub changed: u64,
    pub unchecked: u64,
}

impl From<LastCheck> for CheckResult {
    fn from(last: LastCheck) -> CheckResult {
        CheckResult {
            finished_at: last.finished_at,
            files: last.files,
            missing: last.missing,
            changed: last.changed,
            unchecked: last.unreadable,
        }
    }
}

/// Files that are missing or changed, and system files that the last destination needs.
fn all_problems(vault: &Vault) -> Result<Vec<files::Problem>> {
    let mut problems = vault.catalog.problems()?;
    if let Some(target) = system_files::target(vault)? {
        problems.extend(engine_files::problems(vault, target)?);
    }
    Ok(problems)
}

pub fn open_problems(vault: &Vault) -> Result<usize> {
    Ok(all_problems(vault)?.iter().filter(|problem| !problem.ignored).count())
}

pub fn attention(app: &App, include_ignored: bool) -> Result<Attention> {
    app.read(|vault| {
        let users: HashMap<String, String> =
            engine_files::rows(vault, system_files::target(vault)?)?
                .into_iter()
                .map(|row| (row.id, row.used_by))
                .collect();
        let (ignored, mut shown): (Vec<_>, Vec<_>) =
            all_problems(vault)?.into_iter().partition(|problem| problem.ignored);
        let ignored_questions = vault.catalog.questions(QuestionState::Ignored)?;
        let count = ignored.len() + ignored_questions.len();
        let mut asked = vault.catalog.questions(QuestionState::Open)?;
        if include_ignored {
            shown.extend(ignored);
            asked.extend(ignored_questions);
        }
        let problems = shown.into_iter().map(|found| problem(vault, found, &users));
        Ok(Attention {
            problems: problems.collect::<Result<_>>()?,
            questions: groups(vault, asked)?,
            ignored: count,
            certain: leftovers::certain(vault)?,
            can_undo: vault.catalog.last_change()?.is_some_and(|last| last.action == "answers"),
            last_check: health::last_check(vault)?.map(CheckResult::from),
        })
    })
}

fn problem(
    vault: &Vault,
    problem: files::Problem,
    users: &HashMap<String, String>,
) -> Result<Problem> {
    let first = problem.releases.first();
    let is_missing = problem.status == Status::Missing;
    let evidence = match (&problem.file, users.get(&problem.id)) {
        (Some(_), _) if is_missing => "It wasn't in its folder at the last check.".into(),
        (Some(_), _) => "Its content is no longer the one that was imported.".into(),
        (None, Some(user)) => format!("{user} asks for it."),
        (None, None) => "A playlist or disc file names it, and it was never found.".into(),
    };
    let kind = problem.file.as_ref().map(|file| file.kind);
    let is_system = matches!(kind, Some(FileKind::Bios | FileKind::Settings))
        || (kind.is_none() && users.contains_key(&problem.id));
    let consequence = match (kind, is_missing) {
        (_, false) => "Accept it as it is now, or locate the original.",
        (Some(FileKind::Media), true) => "Exports leave it out.",
        (Some(FileKind::Settings), true) => "The emulator uses its own settings.",
        _ if is_system => "Games that need it may not start.",
        _ => "Exports leave the game out until it is found.",
    };
    let locate = match first.filter(|_| !is_system) {
        Some(game) => Wanted::GameFile { game_id: game.release, name: problem.name.clone() },
        None => Wanted::SystemFile { id: problem.id.clone() },
    };
    let current = problem.file.as_ref().filter(|_| !is_missing);
    Ok(Problem {
        kind: if is_missing { "missing" } else { "changed" },
        name: file_name(&problem.name).into(),
        system: first.map(|game| game.system.clone()),
        games: problem.releases.len(),
        examples: problem.releases.iter().take(EXAMPLES).map(GameRef::from).collect(),
        consequence,
        evidence,
        expected: problem.file.as_ref().map(expected),
        current: current.map(|file| now(vault, file)).transpose()?,
        locate,
        ignored: problem.ignored,
        id: problem.id,
    })
}

fn expected(file: &StoredFile) -> FileFacts {
    let changed_at = OffsetDateTime::from_unix_timestamp(file.mtime).ok().map(time_text);
    FileFacts { path: file.path.clone(), bytes: file.size, sha256: file.sha256.clone(), changed_at }
}

/// The file as it is on the drive. Its fingerprint would take a while to compute.
fn now(vault: &Vault, file: &StoredFile) -> Result<FileFacts> {
    let about = fs::metadata(vault.resolve(&file.path)?).ok();
    let changed_at = about.as_ref().and_then(|about| about.modified().ok());
    Ok(FileFacts {
        path: file.path.clone(),
        bytes: about.map_or(0, |about| about.len()),
        sha256: None,
        changed_at: changed_at.map(|time| time_text(time.into())),
    })
}

fn groups(vault: &Vault, asked: Vec<Asked>) -> Result<Vec<QuestionGroup>> {
    let games: Vec<i64> = asked.iter().filter_map(|question| question.release).collect();
    let games: HashMap<i64, Release> =
        vault.catalog.releases(&games)?.into_iter().map(|game| (game.id, game)).collect();
    let pictures: Vec<i64> =
        asked.iter().filter_map(|question| picture(&question.proposal)).collect();
    let pictures: HashMap<i64, StoredFile> =
        vault.catalog.files(&pictures)?.into_iter().map(|file| (file.id, file)).collect();
    let mut saves = HashMap::new();
    for question in &asked {
        if let Proposal::Save { copy } = question.proposal
            && let Some(found) = vault.catalog.copy_and_newest(copy)?
        {
            saves.insert(copy, found);
        }
    }
    let sources: HashMap<i64, String> =
        vault.catalog.sources()?.iter().map(|source| (source.id, source_name(source))).collect();

    let mut groups: Vec<QuestionGroup> = Vec::new();
    for asked in asked {
        let game = asked.release.and_then(|id| games.get(&id));
        let id = asked.group.clone();
        let question = question(asked, game, &pictures, &sources, &saves);
        match groups.iter_mut().find(|group| group.id == id && group.kind == question.kind) {
            Some(group) => group.questions.push(question),
            None => {
                groups.push(QuestionGroup { id, kind: question.kind, questions: vec![question] });
            }
        }
    }
    Ok(groups)
}

fn picture(proposal: &Proposal) -> Option<i64> {
    match proposal {
        Proposal::Media(media) => Some(media.file),
        Proposal::Field { .. }
        | Proposal::Fetched { .. }
        | Proposal::Match { .. }
        | Proposal::Better { .. }
        | Proposal::Save { .. } => None,
    }
}

fn question(
    asked: Asked,
    game: Option<&Release>,
    pictures: &HashMap<i64, StoredFile>,
    sources: &HashMap<i64, String>,
    saves: &HashMap<i64, (SaveCopy, Option<SaveCopy>)>,
) -> Question {
    let source = |id: Option<i64>| sources.get(&id?).cloned();
    let (mut shows, mut about) = (None, None);
    if let Proposal::Media(NewMedia { kind, .. }) | Proposal::Fetched { kind, .. } = asked.proposal
    {
        shows = Some(kind);
    }
    if let Proposal::Media(NewMedia { file, kind, .. }) = asked.proposal
        && asked.group == UNMATCHED
        && let Some(file) = pictures.get(&file)
    {
        let (name, kind) = said_by_name(&file.path, kind);
        (shows, about) = (Some(kind), Some(name));
    }
    let (kind, current, incoming, evidence) = match asked.proposal {
        Proposal::Field { field, value, source: from, .. } => {
            let is_similar = asked.group == FILE_NAME_MATCH;
            let is_match = is_similar || asked.group == DATABASE_MATCH;
            let from_database = is_match || asked.group == ARCADE_TITLE;
            let current = game.map(|game| QuestionSide {
                text: current_text(game, field, is_similar),
                field: Some(field),
                file_id: None,
                source: source(game.fields.get(&field).and_then(|value| value.source)),
            });
            let database = from_database.then(|| "Game database".to_string());
            let incoming = QuestionSide {
                text: value,
                field: Some(field),
                file_id: None,
                source: source(from).or(database),
            };
            let evidence = match asked.group.as_str() {
                FILE_NAME_MATCH => "The file name is similar.",
                DATABASE_MATCH => "Another game database knows the file by this title.",
                ARCADE_TITLE => "An arcade list has this title for the file name.",
                NAME_MATCH => FOUND_BY_NAME,
                DESTINATION_CHANGE => "Someone changed it at a remembered destination.",
                _ => "The source says something else.",
            };
            // The window shows both as a suggested match.
            let kind = if is_match { FILE_NAME_MATCH } else { "field" };
            (kind, current, incoming, evidence)
        }
        Proposal::Better { field, shown, value, by } => {
            let side =
                |text, source| QuestionSide { text, field: Some(field), file_id: None, source };
            let from = game.and_then(|game| game.fields.get(&field)?.source);
            let evidence = match by.len() {
                0 | 1 => "A game database that knows this detail well says something else.",
                _ => "More than one game database says something else.",
            };
            let current = side(shown, source(from));
            (BETTER_DETAIL, Some(current), side(value, Some(by.join(", "))), evidence)
        }
        // Settings asks these, right after a database changed (D-103).
        Proposal::Match { values, .. } => {
            let incoming = QuestionSide {
                text: values.get(&Field::Title).cloned().unwrap_or_default(),
                field: Some(Field::Title),
                file_id: None,
                source: Some("Game database".into()),
            };
            ("field", None, incoming, "A changed game database knows the file by this title.")
        }
        Proposal::Media(NewMedia { file, kind, source: from, .. }) => {
            let current = game.and_then(|game| main_picture(game, kind, &source));
            let incoming = QuestionSide {
                text: pictures
                    .get(&file)
                    .map(|file| file_name(&file.path).into())
                    .unwrap_or_default(),
                field: None,
                file_id: Some(file),
                source: source(from),
            };
            // It stays such a question when a picked game was taken back.
            match game.filter(|_| asked.group != UNMATCHED) {
                Some(_) if asked.group == NAME_MATCH => ("media", current, incoming, FOUND_BY_NAME),
                Some(_) => ("media", current, incoming, "The source has another file."),
                None => (UNMATCHED, None, incoming, "Its name leads to no single game."),
            }
        }
        // The window that shows the waiting picture itself comes with J22.5.
        Proposal::Fetched { path, kind, source: from, .. } => {
            let current = game.and_then(|game| main_picture(game, kind, &source));
            let text = file_name(&path).into();
            let incoming = QuestionSide { text, field: None, file_id: None, source: source(from) };
            ("media", current, incoming, FOUND_BY_NAME)
        }
        Proposal::Save { copy } => {
            let side = |copy: &SaveCopy| QuestionSide {
                text: format!(
                    "{}, {}, {} bytes",
                    copy.name,
                    &copy.brought_at[..10.min(copy.brought_at.len())],
                    copy.size
                ),
                field: None,
                file_id: None,
                source: Some(copy.came_from.clone()),
            };
            let (asked, newest) =
                saves.get(&copy).map_or((None, None), |(a, n)| (Some(a), n.as_ref()));
            let incoming = asked.map(side).unwrap_or(QuestionSide {
                text: String::new(),
                field: None,
                file_id: None,
                source: None,
            });
            let evidence = "This copy may not be the newer one: the save changed at another \
                            place too, or it was put back, deleted or started over. Both copies \
                            stay in the vault.";
            ("save", newest.map(side), incoming, evidence)
        }
    };
    Question {
        id: asked.id,
        kind,
        game: game.filter(|_| kind != UNMATCHED).map(|game| GameRef {
            id: game.id,
            title: game.title().into(),
            system: game.system.clone(),
        }),
        shows,
        about,
        current,
        incoming,
        evidence,
        ignored: asked.state == QuestionState::Ignored,
    }
}

/// What the vault has now. A similar name is compared with the file name.
fn current_text(game: &Release, field: Field, is_similar: bool) -> String {
    match game.entry().filter(|_| is_similar) {
        Some(entry) => file_name(&entry.name).into(),
        None => game.shown(field).unwrap_or_default().into(),
    }
}

fn main_picture(
    game: &Release,
    kind: MediaType,
    source: &dyn Fn(Option<i64>) -> Option<String>,
) -> Option<QuestionSide> {
    let main = game.media.iter().find(|media| media.kind == kind && media.is_main)?;
    Some(QuestionSide {
        text: file_name(&main.file.path).into(),
        field: None,
        file_id: Some(main.file.id),
        source: source(main.source),
    })
}

/// Answers each of them, and stops at the first that can't be.
pub fn answer_problems(app: &App, problem_ids: Vec<String>, answer: Answer) -> Result<()> {
    let vault = app.vault()?;
    let answer_one = |id: &String| -> Result<()> {
        match answer {
            Answer::Ignore => vault.catalog.ignore(id, true)?,
            Answer::Restore => vault.catalog.ignore(id, false)?,
            Answer::Accept => {
                let file = id.strip_prefix("file:").and_then(|id| id.parse().ok());
                let file = file.ok_or_else(|| refused("Only a changed file can be accepted."))?;
                health::accept_change(&vault, file, &())?;
            }
            Answer::Reject => return Err(refused("Locate the file or ignore the problem.")),
        }
        Ok(())
    };
    let answered = problem_ids.iter().try_for_each(answer_one);
    // Those before the one that failed are answered.
    app.library_changed();
    answered
}

/// Answers the questions that need no person. Returns how many there were.
pub fn settle_questions(app: &App) -> Result<usize> {
    app.change(|vault| Ok(leftovers::settle(vault)?))
}

/// What deleting this artwork without a game would take from the vault.
pub fn artwork_preview(app: &App, question_ids: Vec<i64>) -> Result<RemovalPreview> {
    app.read(|vault| Ok(manage::preview_artwork(vault, &question_ids)?.into()))
}

/// The files go to the computer's bin. Undo can't bring them back.
pub fn delete_artwork(app: &App, question_ids: Vec<i64>) -> Result<()> {
    app.change_files(|vault| Ok(manage::remove_artwork(vault, &question_ids)?))
}

/// `game_id` is the game that the person picked for a picture without one.
pub fn answer_questions(
    app: &App,
    question_ids: Vec<i64>,
    answer: Answer,
    game_id: Option<i64>,
) -> Result<()> {
    let state = match answer {
        Answer::Accept => QuestionState::Accepted,
        Answer::Reject => QuestionState::Rejected,
        Answer::Ignore => QuestionState::Ignored,
        Answer::Restore => QuestionState::Open,
    };
    app.change(|vault| {
        let catalog = &vault.catalog;
        if let Some(game) = game_id {
            catalog
                .batch(|| question_ids.iter().try_for_each(|id| catalog.pick_game(*id, game)))?;
        }
        // Pictures that wait in the cache are stored on yes and deleted otherwise.
        Ok(screenscraper::answer(vault, &question_ids, state, &())?)
    })
}

pub fn undo_answers(app: &App) -> Result<()> {
    app.change(|vault| {
        let last = vault.catalog.last_change()?.filter(|last| last.action == "answers");
        let last = last.ok_or_else(|| refused("These answers can no longer be undone."))?;
        Ok(manage::undo(vault, last.id)?)
    })
}

/// Reads every file, or compares only sizes and times when it is `quick`.
pub fn check_files(app: &App, quick: bool) -> Result<CheckResult> {
    let vault = app.vault()?;
    let depth = if quick { Depth::Quick } else { Depth::Full };
    let checked = app.run_task("check", |progress| Ok(health::check(&vault, depth, progress)?));
    // What was found before a stop counts.
    app.library_changed();
    checked?;
    let last = health::last_check(&vault)?.ok_or_else(|| refused("The check has no result."))?;
    Ok(last.into())
}
