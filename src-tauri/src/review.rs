//! What the import wizard shows beside the plan: the games of a scan, the matches to check,
//! the differences to compare and the pictures of the source. And Undo of an import.

use crate::error::{Result, refused};
use crate::import::{self, ImportChoices, kind_name};
use crate::state::{App, lock};
use crate::system_files::GameRef;
use engine::catalog::releases::Release;
use engine::import::match_certainty::{self, Candidate, Likeness, Suggestion, Verdict};
use engine::import::{
    self as engine_import, Choices, GameRow, ImportUndo, Kind, ListRow, Rule, differences,
};
use engine::reference::Fingerprint;
use formats::model::{Field, MediaType};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// The games and lists of a scan, all at once. The window searches, filters and ticks them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCollection {
    pub games: Vec<GameRow>,
    pub lists: Vec<ListRow>,
    /// Only lists and media, no game file.
    pub no_game_files: bool,
}

/// A game of the source with the name of a game of the vault and another file.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMatch {
    pub game: String,
    pub vault_game: GameRef,
    pub verdict: &'static str,
    pub ours: MatchSide,
    pub theirs: MatchSide,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchSide {
    pub system: String,
    pub region: Option<String>,
    pub file: Option<String>,
    pub bytes: Option<u64>,
    pub checksum: Option<String>,
    /// The entry of the game database.
    pub known: Option<String>,
    /// Ours: a file of the vault. Theirs: a picture of the source.
    pub cover: Option<i64>,
}

/// One difference for a kind with the rule Ask.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportQuestion {
    pub game: String,
    pub vault_game: GameRef,
    pub kind: &'static str,
    pub mine: CompareSide,
    pub theirs: CompareSide,
    pub edited: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct CompareSide {
    pub text: Option<String>,
    pub picture: Option<i64>,
}

/// The choices that a source starts with: the answers for its folders.
fn usual(source: &engine_import::Source, vault: Option<&engine::vault::Vault>) -> Result<Choices> {
    match vault {
        Some(vault) => Ok(engine_import::remembered(source, vault)?),
        None => Ok(Choices::default()),
    }
}

pub fn import_games(app: &App, scan_id: String) -> Result<ImportCollection> {
    let scan = import::scan(app, &scan_id)?;
    let vault = app.vault().ok();
    let compared = match &vault {
        Some(vault) => Some(import::compared(app, &scan, vault, &())?),
        None => None,
    };
    let source = &scan.source;
    Ok(ImportCollection {
        games: engine_import::games(source, &usual(source, vault.as_ref())?, compared.as_deref()),
        lists: engine_import::lists(source),
        no_game_files: !source.has_game_files(),
    })
}

/// Reads the files of the games whose title the vault has, with `scan` progress. Once per state
/// of the library.
pub fn import_matches(app: &App, scan_id: String) -> Result<Vec<ImportMatch>> {
    let scan = import::scan(app, &scan_id)?;
    let Ok(vault) = app.vault() else { return Ok(Vec::new()) };
    let candidates = match import::candidates(app, &scan) {
        Some(found) => found,
        None => app.run_task("scan", |progress| {
            let state = app.changes.load(Ordering::Relaxed);
            let compared = import::compared(app, &scan, &vault, progress)?;
            let usual = usual(&scan.source, Some(&vault))?;
            let reference = import::lists(app);
            let found = match_certainty::candidates(
                &vault,
                &scan.source,
                &compared,
                &usual,
                &reference,
                progress,
            )?;
            let found = Arc::new(found);
            *lock(&scan.candidates) = Some((state, found.clone()));
            Ok(found)
        })?,
    };
    let best: Vec<(&Candidate, &Suggestion)> =
        candidates.iter().filter_map(|c| Some((c, best(c)?))).collect();
    let ids: Vec<i64> = best.iter().map(|(_, found)| found.release).collect();
    let releases = releases(&vault, &ids)?;
    let pictures = picture_ids(&scan.source);
    let mut matches = Vec::new();
    for (candidate, found) in best {
        let Some(release) = releases.get(&found.release) else { continue };
        let side = match_certainty::side_of(&vault.catalog, release)?;
        let (our_region, their_region) = match &found.verdict {
            Verdict::AnotherEdition { ours, theirs } => (ours.clone(), theirs.clone()),
            _ => (None, None),
        };
        let region = |named: Option<String>, known: Option<&engine::reference::Match>| {
            named.or_else(|| known.and_then(|known| known.region.clone()))
        };
        let ours = MatchSide {
            system: release.system.clone(),
            region: region(our_region, found.ours.as_ref())
                .or_else(|| release.shown(Field::Region).map(str::to_string)),
            file: Some(side.name).filter(|name| !name.is_empty()),
            bytes: release.parts.iter().filter_map(|part| Some(part.file.as_ref()?.size)).max(),
            checksum: checksum(&side.prints),
            known: found.ours.as_ref().map(|known| known.entry.clone()),
            cover: main_media(release, MediaType::Cover),
        };
        let theirs = MatchSide {
            system: candidate.theirs.system.clone(),
            region: region(their_region, found.theirs.as_ref()).or(candidate.region.clone()),
            file: candidate.file.clone(),
            bytes: candidate.bytes,
            checksum: checksum(&candidate.theirs.prints),
            known: found.theirs.as_ref().map(|known| known.entry.clone()),
            cover: candidate.cover.as_deref().and_then(|path| pictures.get(path).copied()),
        };
        matches.push(ImportMatch {
            game: candidate.key.clone(),
            vault_game: game_ref(release),
            verdict: verdict_name(&found.verdict),
            ours,
            theirs,
        });
    }
    Ok(matches)
}

/// The one suggestion that Check matches shows: the surest of the game's own system, or else
/// one of another system, to say why it isn't one.
fn best(candidate: &Candidate) -> Option<&Suggestion> {
    let rank = |found: &&Suggestion| match found.verdict {
        Verdict::SameFile => 0,
        Verdict::AnotherEdition { .. } => 1,
        Verdict::CantTell(Likeness::FullName) => 2,
        Verdict::CantTell(Likeness::TitleOnly) => 3,
        Verdict::DifferentGame => 4,
        Verdict::OtherSystem { .. } => 5,
    };
    candidate.suggestions.iter().min_by_key(rank)
}

fn verdict_name(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::SameFile => "same_file",
        Verdict::AnotherEdition { .. } => "another_edition",
        Verdict::CantTell(Likeness::FullName) => "same_full_name",
        Verdict::CantTell(Likeness::TitleOnly) => "title_only",
        Verdict::DifferentGame => "different_game",
        Verdict::OtherSystem { .. } => "other_system",
    }
}

/// The checksum that a person can compare, as lists of games write it.
fn checksum(prints: &[Fingerprint]) -> Option<String> {
    let first = |value: fn(&Fingerprint) -> Option<&String>| prints.iter().find_map(value);
    let found = first(|print| print.crc32.as_ref()).or_else(|| first(|print| print.md5.as_ref()));
    found.or_else(|| first(|print| print.sha1.as_ref())).map(|value| value.to_uppercase())
}

pub fn import_questions(
    app: &App,
    scan_id: String,
    choices: ImportChoices,
) -> Result<Vec<ImportQuestion>> {
    let scan = import::scan(app, &scan_id)?;
    let vault = app.vault()?;
    let compared = import::compared(app, &scan, &vault, &())?;
    let choices = choices.engine()?;
    let candidates = import::candidates(app, &scan).unwrap_or_default();
    let found = differences(&vault, &scan.source, &compared, &choices, &candidates)?;
    let is_asked = |kind: Kind| {
        choices.overwrite.rule(kind) == Rule::Ask
            && (choices.include_videos || kind != Kind::Media(MediaType::Video))
    };
    let found: Vec<_> = found.into_iter().filter(|one| is_asked(one.kind)).collect();
    let ids: Vec<i64> = found.iter().map(|one| one.release).collect();
    let releases = releases(&vault, &ids)?;
    let pictures = picture_ids(&scan.source);
    let mut questions = Vec::new();
    for one in found {
        let Some(release) = releases.get(&one.release) else { continue };
        let (mine, theirs) = match one.kind {
            Kind::Detail(_) => (
                CompareSide { text: one.old, picture: None },
                CompareSide { text: Some(one.new), picture: None },
            ),
            Kind::Media(kind) => (
                CompareSide { text: None, picture: main_media(release, kind) },
                CompareSide { text: None, picture: pictures.get(Path::new(&one.new)).copied() },
            ),
        };
        questions.push(ImportQuestion {
            game: one.game,
            vault_game: game_ref(release),
            kind: kind_name(one.kind),
            mine,
            theirs,
            edited: one.edited,
        });
    }
    Ok(questions)
}

fn releases(vault: &engine::vault::Vault, ids: &[i64]) -> Result<HashMap<i64, Release>> {
    let found = vault.catalog.releases(ids)?;
    Ok(found.into_iter().map(|release| (release.id, release)).collect())
}

fn game_ref(release: &Release) -> GameRef {
    GameRef { id: release.id, title: release.title().into(), system: release.system.clone() }
}

/// The file of the main picture, video or manual of a kind, for `pictureUrl`.
fn main_media(release: &Release, kind: MediaType) -> Option<i64> {
    let main = release.media.iter().find(|media| media.kind == kind && media.is_main);
    main.map(|media| media.file.id)
}

/// The pictures of a scan by their place, numbered for `sourcePictureUrl`.
fn picture_ids(source: &engine_import::Source) -> HashMap<&Path, i64> {
    source.pictures().enumerate().map(|(id, path)| (path, id as i64)).collect()
}

/// A picture that the scan found, read where it lies. Nothing else of the source, and nothing
/// outside its folders, is ever served.
pub fn source_picture(app: &App, scan_id: &str, picture: usize) -> Option<PathBuf> {
    let scan = import::scan(app, scan_id).ok()?;
    let path = scan.source.pictures().nth(picture)?;
    let request = &scan.source.request;
    let folders = [Some(&request.chosen), Some(&request.found.root), request.media.as_ref()];
    let mut folders = folders.into_iter().flatten().chain(request.found.moved.values());
    let is_inside =
        folders.any(|folder| !folder.as_os_str().is_empty() && path.starts_with(folder));
    is_inside.then(|| path.to_path_buf())
}

/// What Undo this import would take back. Only the last import can be undone.
pub fn undo_import_preview(app: &App, operation_id: i64) -> Result<ImportUndo> {
    let preview = app.read(|vault| Ok(engine_import::undo_preview(vault)?))?;
    let preview = preview.filter(|preview| preview.operation == operation_id);
    preview.ok_or_else(|| refused("This import can no longer be undone."))
}

/// `preview` is the one that the person confirmed. Games edited since then stop it.
pub fn undo_import(app: &App, preview: ImportUndo) -> Result<()> {
    app.change_files(|vault| Ok(engine_import::undo(vault, &preview)?))
}
