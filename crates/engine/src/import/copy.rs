//! Copies what the plan names into the vault, a few games at a time. Whenever the app ends,
//! the vault holds only finished games, and the import can go on from there.

use super::again::{
    self, Incoming, KnownFiles, ask_media, bring_up_to_date, compare, continues, releases_with,
    unchanged,
};
use super::arcade::is_arcade;
use super::pictures::Loose;
use super::plan::{self, Blocker, Choices, Goal, Saves, check_source};
use super::source::{FoundGame, Request, Source, SourceFile};
use super::stage::{self, Failure, Meter, Ready, Stage, Wanted};
use crate::catalog::edits::Imported;
use crate::catalog::files::{FileHash, FileKind};
use crate::catalog::operations::{OperationKind, OperationState};
use crate::catalog::releases::{NewMedia, NewPart, NewRelease, Release, ReleaseKind};
use crate::export::destination::drive_of;
use crate::hash;
use crate::progress::Progress;
use crate::scan::{extension, file_name, stem};
use crate::vault::{Vault, media_folder};
use crate::{Error, Result};
use formats::model::{Field, Fields, MediaType, Note};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

/// A transaction holds this many games or bytes, whichever comes first.
const BATCH_GAMES: usize = 32;
const BATCH_BYTES: u64 = 256 << 20;
/// Folder in `media/` for artwork that waits for its game.
const UNMATCHED: &str = "unmatched";

/// What an import did. It is stored with every step, so it is right after a crash too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    pub games_added: usize,
    /// Games that the vault had before.
    pub games_existing: usize,
    pub files_written: usize,
    pub bytes_written: u64,
    /// Files whose bytes were in the vault already.
    pub files_identical: usize,
    /// New questions for Needs attention.
    pub questions: usize,
    /// Files with another name in the vault.
    pub renamed: Vec<ReportItem>,
    /// Games and artwork that didn't come in.
    pub failed: Vec<ReportItem>,
    /// They are still only in the source.
    pub saves: Option<Saves>,
    pub notes: Vec<Note>,
    /// First and last id of the added games, for showing what this import brought.
    pub releases: Vec<(i64, i64)>,
    /// The last finished step. Continuing starts after it.
    last: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportItem {
    pub name: String,
    pub detail: String,
}

impl Report {
    fn added(&mut self, release: i64) {
        match self.releases.last_mut() {
            Some((_, last)) if *last + 1 == release => *last = release,
            _ => self.releases.push((release, release)),
        }
    }
}

/// The plan of an operation in the catalog: enough to read the source again.
#[derive(Serialize, Deserialize)]
struct Journal<R, C> {
    request: R,
    choices: C,
}

/// What a stopped import was about. Read the source with it again, then call [`run`] with the
/// same operation.
pub fn journal(vault: &Vault, operation: i64) -> Result<(Request, Choices)> {
    let (_, plan, _) = vault.catalog.operation(operation)?;
    let journal: Journal<Request, Choices> = from_json(plan)?;
    Ok((journal.request, journal.choices))
}

fn from_json<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    let broken = |e| Error::Invalid(format!("the record of this import can't be read: {e}"));
    serde_json::from_value(value).map_err(broken)
}

/// Unfinished copies that [`discard`] removes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiscardPreview {
    pub files: usize,
    pub bytes: u64,
    pub places: Vec<PathBuf>,
}

pub fn discard_preview(vault: &Vault, operation: i64) -> Result<DiscardPreview> {
    let files = stage::leftovers(vault, operation)?;
    let places: BTreeSet<_> = files.iter().filter_map(|(path, _)| path.parent()).collect();
    Ok(DiscardPreview {
        files: files.len(),
        bytes: files.iter().map(|(_, size)| size).sum(),
        places: places.into_iter().map(PathBuf::from).collect(),
    })
}

/// Gives up the rest of a stopped import. Games that are in the vault stay.
pub fn discard(vault: &Vault, operation: i64) -> Result<Report> {
    let report = stopped(vault, operation)?;
    stage::clean_up(vault, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)?;
    Ok(report)
}

/// The report of an import that can continue.
fn stopped(vault: &Vault, operation: i64) -> Result<Report> {
    let (about, _, report) = vault.catalog.operation(operation)?;
    if about.kind != OperationKind::Import || about.state != OperationState::Interrupted {
        return Err(Error::Refused("this is not an import that was stopped".into()));
    }
    report.map_or(Ok(Report::default()), from_json)
}

/// Imports a source, or goes on with the import `continued`. An error means that it stopped,
/// and that it can continue.
pub fn run(
    vault: &Vault,
    source: &Source,
    choices: &Choices,
    continued: Option<i64>,
    progress: &dyn Progress,
) -> Result<Report> {
    vault.check_present()?;
    check_source(&source.request, vault.root())?;
    let catalog = &vault.catalog;
    if catalog.operations()?.iter().any(|other| other.state == OperationState::Running) {
        return Err(Error::Refused("another import or export is still running".into()));
    }
    let report = continued.map(|id| stopped(vault, id)).transpose()?.unwrap_or_default();

    let compared = compare(source, vault, progress)?;
    let space = drive_of(vault.root())?.space;
    let goal = Goal { vault: Some(vault.root()), space, compared: Some(&compared) };
    let plan = plan::plan(source, choices, &goal)?;
    if plan.blockers.contains(&Blocker::Question) {
        return Err(Error::Refused("choose a console for every folder first".into()));
    }
    if plan.missing_bytes > 0 {
        let text = format!("the vault's drive needs {} more bytes", plan.missing_bytes);
        return Err(Error::Refused(text));
    }

    let operation = match continued {
        Some(id) => {
            catalog.set_operation(id, OperationState::Running, &report)?;
            id
        }
        None => {
            let place = source.request.chosen.to_string_lossy();
            let journal = Journal { request: &source.request, choices };
            catalog.start_operation(
                OperationKind::Import,
                &place,
                &source.library.product,
                &journal,
            )?
        }
    };
    let meter = Meter {
        progress,
        done: 0,
        total: plan.needed_bytes,
        block: space.map_or(1, |space| space.block),
    };
    let mut run = Run {
        vault,
        source,
        choices,
        operation,
        source_id: catalog.add_source(
            &source.library.product,
            source.library.version.as_deref(),
            &source.root(),
        )?,
        known: KnownFiles::new(source, vault)?,
        entries: again::known_entries(source, vault)?,
        stage: Stage::new(vault, operation)?,
        meter,
        batch: Batch::default(),
        report,
    };
    let result = run.all();
    if result.is_err() {
        // Keep the games that are complete. If that fails as well, continuing copies them.
        let _ = run.commit();
    }
    let _ = stage::clean_up(vault, operation);
    let state = match &result {
        Err(_) => OperationState::Interrupted,
        Ok(()) if run.report.failed.is_empty() => OperationState::Done,
        Ok(()) => OperationState::Partial,
    };
    // On a full disk this can fail too. Opening the vault again corrects the state.
    let stored = catalog.set_operation(operation, state, &run.report);
    result?;
    stored?;
    Ok(run.report)
}

struct Run<'a> {
    vault: &'a Vault,
    source: &'a Source,
    choices: &'a Choices,
    operation: i64,
    source_id: i64,
    known: KnownFiles<'a>,
    /// Releases by the key of their entry.
    entries: HashMap<String, i64>,
    stage: Stage<'a>,
    meter: Meter<'a>,
    batch: Batch<'a>,
    report: Report,
}

/// Finished copies that aren't in the catalog yet.
#[derive(Default)]
struct Batch<'a> {
    files: Vec<(Ready, Vec<FileHash>)>,
    games: Vec<GameWork<'a>>,
    loose: Vec<LooseWork>,
    failed: Vec<ReportItem>,
    last: Option<String>,
}

struct GameWork<'a> {
    game: &'a FoundGame,
    system: String,
    /// The game in the vault that this one is.
    existing: Option<Release>,
    parts: Vec<Slot>,
    media: Vec<(NewMedia, Slot)>,
}

struct LooseWork {
    kind: MediaType,
    release: Option<i64>,
    file: Slot,
}

/// Where the bytes of a part are.
#[derive(Clone, Copy)]
enum Slot {
    Missing,
    Stored(i64),
    /// Position in the batch.
    New(usize),
}

impl Slot {
    fn id(self, new: &[i64]) -> Option<i64> {
        match self {
            Slot::Missing => None,
            Slot::Stored(id) => Some(id),
            Slot::New(index) => Some(new[index]),
        }
    }
}

enum Step<'a> {
    Game(&'a FoundGame),
    Loose(&'a Loose),
}

impl Step<'_> {
    fn key(&self) -> String {
        match self {
            Step::Game(game) => game.key().to_string(),
            Step::Loose(loose) => format!("artwork {}", loose.file.path.display()),
        }
    }
}

impl<'a> Run<'a> {
    fn all(&mut self) -> Result<()> {
        let games = self.source.games.iter().map(Step::Game);
        let steps: Vec<Step> = games.chain(self.source.loose.iter().map(Step::Loose)).collect();
        let last = self.report.last.as_ref();
        let start = steps.iter().position(|step| Some(&step.key()) == last).map_or(0, |i| i + 1);
        for step in &steps[start..] {
            self.meter.progress.check()?;
            let result = match step {
                Step::Game(game) => self.game(game),
                Step::Loose(loose) => self.loose(loose),
            };
            match result {
                Ok(()) => {}
                Err(Failure::Stop(error)) => return Err(error),
                Err(Failure::File(reason)) => {
                    self.check_connected()?;
                    let name = match step {
                        Step::Game(game) => plan::title(game),
                        Step::Loose(loose) => name_of(&loose.file),
                    };
                    self.batch.failed.push(ReportItem { name, detail: reason });
                }
            }
            self.batch.last = Some(step.key());
            let bytes: u64 = self.batch.files.iter().map(|(ready, _)| ready.file.size).sum();
            if self.batch.games.len() + self.batch.loose.len() >= BATCH_GAMES
                || bytes >= BATCH_BYTES
            {
                self.commit()?;
            }
        }
        self.commit()?;

        self.report.saves = plan::saves(self.source);
        self.report.notes = plan::other_notes(self.source);
        let catalog = &self.vault.catalog;
        catalog.batch(|| {
            for collection in &self.source.library.collections {
                catalog.keep_collection(self.source_id, collection)?;
            }
            catalog.link_arcade_sets()
        })
    }

    /// One unreadable file is a matter of that file, unless the whole source is gone.
    fn check_connected(&self) -> Result<()> {
        let root = &self.source.request.chosen;
        match root.try_exists() {
            Ok(true) => Ok(()),
            _ => Err(Error::Refused(format!("{} is not connected any more", root.display()))),
        }
    }

    fn game(&mut self, game: &'a FoundGame) -> std::result::Result<(), Failure> {
        let (true, Some(system)) = self.choices.of(&self.source.groups[game.group]) else {
            return Ok(());
        };
        self.commit_if_pending(game.files().map(|(_, file)| file))?;
        self.commit_if_pending(game.media.iter().map(|media| &media.file))?;
        let catalog = &self.vault.catalog;
        let before = again::entry_release(game, &self.entries, catalog)?;
        let mut stored = Vec::new();
        for (part, file) in game.files() {
            let same = before.as_ref().and_then(|release| unchanged(release, part, file));
            stored.push(same.or_else(|| self.known.same(file)));
        }
        let mut existing = before.filter(|release| continues(release, game, &stored));
        if existing.is_none() {
            let mut same = releases_with(game, &stored, catalog)?;
            same.retain(|release| release.system == system);
            existing = same.into_iter().next();
        }

        let mut new = Vec::new();
        let parts = self.parts(game, system, existing.as_ref(), stored, &mut new)?;
        let media = self.media(game, system, &mut new)?;
        self.batch.files.extend(new);
        self.batch.games.push(GameWork { game, system: system.into(), existing, parts, media });
        Ok(())
    }

    /// Copies the parts that the vault doesn't have. One that fails fails the game.
    fn parts(
        &mut self,
        game: &FoundGame,
        system: &str,
        existing: Option<&Release>,
        stored: Vec<Option<i64>>,
        new: &mut Vec<(Ready, Vec<FileHash>)>,
    ) -> std::result::Result<Vec<Slot>, Failure> {
        let mut stored = stored.into_iter();
        let mut slots = Vec::new();
        let mut copies = Vec::new();
        for part in &game.parts {
            let Some(file) = &part.file else {
                slots.push(Slot::Missing);
                continue;
            };
            if let Some(Some(id)) = stored.next() {
                slots.push(Slot::Stored(id));
                continue;
            }
            let copy = self.stage.copy(file, &mut self.meter).map_err(|failure| match failure {
                Failure::File(reason) => Failure::File(format!("{}: {reason}", part.name)),
                stop => stop,
            })?;
            let hashes = part.scanned.as_ref().map(|scanned| hash::listed(&copy.temp, scanned));
            slots.push(Slot::New(self.batch.files.len() + new.len() + copies.len()));
            copies.push((part.name.as_str(), copy, hashes.unwrap_or_default()));
        }
        let names: Vec<&str> = copies.iter().map(|(name, ..)| *name).collect();
        if names.is_empty() {
            return Ok(slots);
        }
        let paths = self
            .stage
            .choose(|number| part_paths(game, system, &names, existing.is_some(), number))?;
        for ((_, copy, hashes), path) in copies.into_iter().zip(paths) {
            new.push((copy.ready(path, FileKind::Rom), hashes));
        }
        Ok(slots)
    }

    fn media(
        &mut self,
        game: &FoundGame,
        system: &str,
        new: &mut Vec<(Ready, Vec<FileHash>)>,
    ) -> std::result::Result<Vec<(NewMedia, Slot)>, Failure> {
        // `Dr. Sea.ps3/` is a folder name, and `Sea` no file type.
        let name = if game.is_folder { &game.name } else { stem(&game.name) };
        let mut found = Vec::new();
        for picture in game.media.iter().filter(|media| self.choices.takes(media.kind)) {
            let offset = self.batch.files.len() + new.len();
            let slot = match self.picture(&picture.file, picture.kind, system, name) {
                Ok((slot, copy)) => {
                    new.extend(copy.map(|copy| (copy, Vec::new())));
                    slot.unwrap_or(Slot::New(offset))
                }
                // The game is worth more than its cover.
                Err(Failure::File(reason)) => {
                    self.check_connected()?;
                    let name = name_of(&picture.file);
                    self.batch.failed.push(ReportItem { name, detail: reason });
                    continue;
                }
                Err(stop) => return Err(stop),
            };
            let media = NewMedia {
                file: 0,
                kind: picture.kind,
                region: picture.region.clone(),
                language: None,
                disc: None,
                source: Some(self.source_id),
            };
            found.push((media, slot));
        }
        Ok(found)
    }

    /// The stored file with the same bytes, or a new copy.
    fn picture(
        &mut self,
        file: &SourceFile,
        kind: MediaType,
        system: &str,
        name: &str,
    ) -> std::result::Result<(Option<Slot>, Option<Ready>), Failure> {
        if let Some(id) = self.known.same(file) {
            return Ok((Some(Slot::Stored(id)), None));
        }
        let copy = self.stage.copy(file, &mut self.meter)?;
        let folder = media_folder(system, kind);
        let kind = extension(&name_of(file));
        let mut paths = self.stage.choose(|number| Wanted {
            files: vec![format!("{folder}/{name}{}.{kind}", numbered(number))],
            own_folder: None,
        })?;
        Ok((None, paths.pop().map(|path| copy.ready(path, FileKind::Media))))
    }

    fn loose(&mut self, loose: &Loose) -> std::result::Result<(), Failure> {
        if !self.choices.takes(loose.kind)
            || !plan::is_wanted(self.source, self.choices, loose.game)
        {
            return Ok(());
        }
        // The games must be in the catalog before something can be asked about them.
        if !self.batch.games.is_empty() {
            self.commit()?;
        }
        self.commit_if_pending([&loose.file])?;
        let game = loose.game.map(|game| &self.source.games[game]);
        let release = game.and_then(|game| self.entries.get(game.key())).copied();
        let system = game.and_then(|game| self.choices.of(&self.source.groups[game.group]).1);
        let system = system.filter(|_| release.is_some()).unwrap_or(UNMATCHED);
        let name = name_of(&loose.file);
        let (slot, copy) = self.picture(&loose.file, loose.kind, system, stem(&name))?;
        let file = slot.unwrap_or(Slot::New(self.batch.files.len()));
        self.batch.files.extend(copy.map(|copy| (copy, Vec::new())));
        self.batch.loose.push(LooseWork { kind: loose.kind, release, file });
        Ok(())
    }

    /// Two games of one batch can share a file. The second one must find it in the vault.
    fn commit_if_pending<'f>(
        &mut self,
        files: impl IntoIterator<Item = &'f SourceFile>,
    ) -> Result<()> {
        let pending: Vec<&Ready> = self.batch.files.iter().map(|(ready, _)| ready).collect();
        let is_pending = files.into_iter().any(|file| again::is_among(file, &pending));
        if is_pending { self.commit() } else { Ok(()) }
    }

    /// Gives the copies of the batch their names, then lists everything in one transaction.
    fn commit(&mut self) -> Result<()> {
        let batch = std::mem::take(&mut self.batch);
        let Some(last) = batch.last.clone() else { return Ok(()) };
        self.report_saving();
        self.stage.place(batch.files.iter().map(|(ready, _)| ready))?;
        self.report_saving();
        let mut report = self.report.clone();
        report.last = Some(last);
        report.failed.extend(batch.failed);
        report.files_written += batch.files.len();
        report.bytes_written += batch.files.iter().map(|(ready, _)| ready.file.size).sum::<u64>();

        let catalog = &self.vault.catalog;
        let (ids, entries) = catalog.batch(|| {
            let mut ids = Vec::new();
            for (ready, hashes) in &batch.files {
                let id = catalog.add_file(&ready.file)?;
                catalog.set_hashes(id, hashes)?;
                ids.push(id);
            }
            let mut entries = Vec::new();
            for work in &batch.games {
                let release = self.store_game(work, &ids, &batch.files, &mut report)?;
                entries.push((work.game.key().to_string(), release));
            }
            for work in &batch.loose {
                let Some(file) = work.file.id(&ids) else { continue };
                report.files_identical += usize::from(matches!(work.file, Slot::Stored(_)));
                let source = Some(self.source_id);
                let is_new = ask_media(catalog, file, work.kind, work.release, source)?;
                report.questions += usize::from(is_new);
            }
            catalog.set_operation(self.operation, OperationState::Running, &report)?;
            Ok((ids, entries))
        })?;
        self.report = report;
        self.entries.extend(entries);
        self.report_saving();
        self.stage.committed()?;
        self.known.add(catalog.files(&ids)?);
        Ok(())
    }

    /// Nothing can stop here: these steps are short, and the copies are done.
    fn report_saving(&self) {
        self.meter.progress.report("saving", self.meter.done, self.meter.total, "");
    }

    fn store_game(
        &self,
        work: &GameWork,
        ids: &[i64],
        files: &[(Ready, Vec<FileHash>)],
        report: &mut Report,
    ) -> Result<i64> {
        let game = work.game;
        let catalog = &self.vault.catalog;
        let mut parts = Vec::new();
        for (part, slot) in game.parts.iter().zip(&work.parts) {
            if let Slot::New(index) = *slot {
                let path = &files[index].0.file.path;
                if file_name(path) != file_name(&part.name) {
                    report
                        .renamed
                        .push(ReportItem { name: part.name.clone(), detail: path.clone() });
                }
            }
            parts.push(NewPart {
                name: part.name.clone(),
                file: slot.id(ids),
                role: part.role,
                is_entry: part.is_entry,
                disc: part.disc,
            });
        }
        let with_file = |(media, slot): &(NewMedia, Slot)| {
            Some(NewMedia { file: slot.id(ids)?, ..media.clone() })
        };
        let media: Vec<NewMedia> = work.media.iter().filter_map(with_file).collect();
        let slots = work.parts.iter().chain(work.media.iter().map(|(_, slot)| slot));
        report.files_identical += slots.filter(|slot| matches!(slot, Slot::Stored(_))).count();

        let (fields, guesses) = details(game);
        let release = if let Some(existing) = &work.existing {
            let incoming = Incoming { source: self.source_id, fields, parts, media };
            report.questions += bring_up_to_date(catalog, existing, &incoming)?;
            existing.id
        } else {
            let details =
                Imported { source: Some(self.source_id), values: fields, raw: Fields::new() };
            let release = catalog.add_release(&NewRelease {
                system: work.system.clone(),
                kind: game.kind,
                game: None,
                details,
                parts,
                media,
                record: None,
            })?;
            let guesses = Imported { source: None, values: guesses, raw: Fields::new() };
            catalog.merge_fields(release, &guesses)?;
            if let Some(found) = &game.arcade {
                catalog.set_match(release, found)?;
            }
            release
        };
        for entry in &game.entries {
            catalog.keep_record(self.source_id, Some(release), entry)?;
        }
        // BIOS and device sets come along, but nobody plays them.
        if game.kind != ReleaseKind::Needed {
            if work.existing.is_some() {
                report.games_existing += 1;
            } else {
                report.games_added += 1;
                report.added(release);
            }
        }
        Ok(release)
    }
}

/// What the source says about a game, and what the app works out for the gaps.
fn details(game: &FoundGame) -> (Fields, Fields) {
    let mut fields = game.entries[0].fields.clone();
    let mut guesses = game.guesses.clone();
    // Launchers without a title show `orbitk`. The name in the arcade list says more.
    let title = fields.get(&Field::Title);
    if title.is_some_and(|title| title.eq_ignore_ascii_case(stem(&game.name)))
        && guesses.contains_key(&Field::Title)
    {
        fields.remove(&Field::Title);
    }
    if fields.contains_key(&Field::Title) {
        // These two come from the file name's title and would contradict the source's.
        guesses.remove(&Field::SortTitle);
        guesses.remove(&Field::AltTitles);
    }
    guesses.retain(|field, _| !fields.contains_key(field));
    (fields, guesses)
}

/// Paths for new files of a game. A single file lies in the console's folder. Several share a
/// folder of their own, and additions to a game in the vault go into a folder of that name.
fn part_paths(
    game: &FoundGame,
    system: &str,
    names: &[&str],
    is_addition: bool,
    number: u32,
) -> Wanted {
    let console = format!("roms/{system}");
    let own = format!("{console}/{}{}", stem(&game.name), numbered(number));
    let in_folder = |folder: &str| names.iter().map(|name| format!("{folder}/{name}")).collect();
    // The names of arcade sets and of folders that are games must stay.
    if is_arcade(system) || game.is_folder {
        let folder = if number == 1 { &console } else { &own };
        let own_folder = (game.is_folder && !is_addition).then_some(3);
        return Wanted { files: in_folder(folder), own_folder };
    }
    match names {
        [name] if game.parts.len() == 1 => {
            let (stem, kind) = name.split_at(stem(name).len());
            let file = format!("{console}/{stem}{}{kind}", numbered(number));
            Wanted { files: vec![file], own_folder: None }
        }
        _ => Wanted { files: in_folder(&own), own_folder: (!is_addition).then_some(3) },
    }
}

fn numbered(number: u32) -> String {
    if number == 1 { String::new() } else { format!(" ({number})") }
}

fn name_of(file: &SourceFile) -> String {
    file.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
