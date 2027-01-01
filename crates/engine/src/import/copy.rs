//! Copies what the plan names into the vault, a few games at a time. Whenever the app ends,
//! the vault holds only finished games, and the import can go on from there.

use super::again::{self, compare_with, continues, file_of, releases_with};
use super::batch::{Batch, GameWork, LooseWork, Slot};
use super::enrich::{self, Answers, Had, Settle};
use super::journal::{self, Report, ReportItem, check_drive, ready};
use super::known::{Held, KnownFiles};
use super::layout::{numbered, part_paths};
use super::leftovers::{self, Owners};
use super::match_certainty::{Matcher, Verdict};
use super::pictures::{Loose, listed_type};
use super::plan::{self, Blocker, Choices, Goal, ImportPlan};
use super::saves;
use super::selection;
use super::source::{FoundGame, Source, SourceFile};
use super::stage::{self, Failure, Meter, Ready, Stage, Wanted};
use crate::bin;
use crate::catalog::files::{FileKind, check_relative};
use crate::catalog::operations::OperationState;
use crate::catalog::releases::{NewMedia, Release, ReleaseKind};
use crate::catalog::sources::Remembered;
use crate::catalog::undo::ImportChanges;
use crate::drive::drive_of;
use crate::error::IoPath;
use crate::export::own::OwnCard;
use crate::hash;
use crate::progress::Progress;
use crate::reference::Reference;
use crate::system_files::{self, Kept};
use crate::vault::{Vault, media_folder};
use crate::{Error, Result};
use formats::arcade::has_sets;
use formats::model::MediaType;
use formats::paths::stem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Does the work of an import that began, or goes on with one that stopped. An error means that
/// it stopped, and that it can continue. The game database checks the matches that the person
/// accepted once more.
pub fn run(
    vault: &Vault,
    source: &Source,
    choices: &Choices,
    reference: &Reference,
    operation: i64,
    progress: &dyn Progress,
) -> Result<Report> {
    let open = [OperationState::Running, OperationState::Interrupted];
    let mut report = journal::report(vault, operation, &open)?;
    let result = work(vault, source, choices, reference, operation, &mut report, progress);
    let state = match &result {
        Err(_) => OperationState::Interrupted,
        Ok(()) if report.failed.is_empty() => OperationState::Done,
        Ok(()) => OperationState::Partial,
    };
    // On a full disk this can fail too. Opening the vault again corrects the state.
    let stored = vault.catalog.set_operation(operation, state, &report);
    result?;
    stored?;
    Ok(report)
}

fn work(
    vault: &Vault,
    source: &Source,
    choices: &Choices,
    reference: &Reference,
    operation: i64,
    report: &mut Report,
    progress: &dyn Progress,
) -> Result<()> {
    check_drive(vault, operation, &ready(vault, source, Some(operation))?)?;
    let catalog = &vault.catalog;
    catalog.set_operation(operation, OperationState::Running, report)?;

    let mut known = KnownFiles::new(source, vault)?;
    let own = again::own_card(source)?;
    let compared = compare_with(source, vault, &mut known, own.as_ref(), progress)?;
    let space = drive_of(vault.root())?.space;
    let goal =
        Goal { vault: Some(vault.root()), space, compared: Some(&compared), ..Goal::default() };
    let plan = plan::plan(source, choices, &goal)?;
    if plan.blockers.contains(&Blocker::Question) {
        return Err(Error::Refused("answer the questions about the folders first".into()));
    }
    if plan.missing_bytes > 0 {
        let text = format!("the vault's drive needs {} more bytes", plan.missing_bytes);
        return Err(Error::Refused(text));
    }

    let source_id = catalog.add_source_on(
        &source.volume,
        &source.library.product,
        source.library.version.as_deref(),
        &source.root(),
    )?;
    catalog.keep_lists(source_id, &source.library.lists)?;
    let entries = again::known_entries(source, vault)?;
    let before = catalog.remembered_choices(source_id)?;
    let remembered = selection::to_remember(source, choices, &plan.taken, &compared, before);
    let stage = Stage::new(vault, operation)?;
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
        answers: choices.overwrite.answers(),
        reference,
        matcher: None,
        operation,
        source_id,
        known,
        lost: compared.lost,
        had: compared.media,
        owners: None,
        plan,
        remembered,
        own,
        entries,
        stage,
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
    result
}

pub(super) struct Run<'a> {
    pub vault: &'a Vault,
    source: &'a Source,
    pub choices: &'a Choices,
    pub answers: Answers<'a>,
    reference: &'a Reference,
    /// Made for the first match that the person accepted.
    matcher: Option<Matcher<'a>>,
    pub operation: i64,
    pub source_id: i64,
    pub known: KnownFiles<'a>,
    /// Files to put back, with their place in the vault.
    lost: HashMap<PathBuf, String>,
    /// What games of the vault had before the import.
    had: HashMap<i64, HashMap<MediaType, Had>>,
    /// Made for the first artwork without a game, when all games are in the catalog.
    owners: Option<Owners>,
    plan: ImportPlan,
    /// For the next import of the source.
    remembered: Remembered,
    /// Set when the app has exported to the source.
    pub own: Option<OwnCard>,
    /// Releases by the key of their entry.
    pub entries: HashMap<String, i64>,
    pub stage: Stage<'a>,
    pub meter: Meter<'a>,
    pub batch: Batch<'a>,
    pub report: &'a mut Report,
}

/// Counts files where the import counts bytes, so only its stop is passed on.
struct Quiet<'a>(&'a dyn Progress);

impl Progress for Quiet<'_> {
    fn cancelled(&self) -> bool {
        self.0.cancelled()
    }
}

enum Step<'a> {
    /// Each with its position in the source.
    Game(usize, &'a FoundGame),
    Loose(usize, &'a Loose),
}

impl Step<'_> {
    fn key(&self) -> String {
        match self {
            Step::Game(_, game) => game.key().to_string(),
            Step::Loose(_, loose) => format!("artwork {}", loose.file.path.display()),
        }
    }
}

impl<'a> Run<'a> {
    fn all(&mut self) -> Result<()> {
        // A source can have more games than before the stop, so the steps go by their names.
        let finished = self.vault.catalog.finished_steps(self.operation)?;
        let games = self.source.games.iter().enumerate().map(|(i, game)| Step::Game(i, game));
        let loose = self.source.loose.iter().enumerate().map(|(i, loose)| Step::Loose(i, loose));
        for step in games.chain(loose) {
            let key = step.key();
            if finished.contains(&key) {
                continue;
            }
            self.meter.progress.check()?;
            let result = match step {
                Step::Game(index, game) => self.game(index, game),
                Step::Loose(index, loose) => self.loose(index, loose),
            };
            match result {
                Ok(()) => {}
                Err(Failure::Stop(error)) => return Err(error),
                Err(Failure::File(reason)) => {
                    self.check_connected()?;
                    let name = match step {
                        Step::Game(_, game) => plan::title(game),
                        Step::Loose(_, loose) => loose.file.name(),
                    };
                    self.batch.failed.push(ReportItem { name, detail: reason });
                }
            }
            self.batch.steps.push(key);
            if self.batch.is_full() {
                self.commit()?;
            }
        }
        self.commit()?;
        self.system_files()?;

        self.report.saves = plan::saves(self.source, self.choices);
        if let Some(saves) = &mut self.report.saves {
            let names = saves::names(self.source, &self.entries, self.choices);
            let quiet = Quiet(self.meter.progress);
            let states = !self.choices.leave_states;
            let (vault, source) = (self.vault, self.source);
            let backup = saves::back_up(vault, source, self.source_id, names, states, &quiet)?;
            saves.in_vault = backup.in_vault;
            let detail = match backup.missing_bytes {
                0 => "this saved game couldn't be read or copied into the vault".to_string(),
                more => format!("the vault's drive needs {more} more bytes for the saved games"),
            };
            let failed = backup.unreadable.into_iter();
            let failed = failed.map(|name| ReportItem { name, detail: detail.clone() });
            self.report.failed.extend(failed);
        }
        self.report.notes = plan::other_notes(self.source);
        let is_left_out = !self.choices.keep_unmatched;
        self.report.artwork_left_out = if is_left_out { self.plan.unmatched.files } else { 0 };
        let catalog = &self.vault.catalog;
        let added = &self.report.releases;
        let is_added = |id| added.iter().any(|&(first, last)| (first..=last).contains(&id));
        let linked = catalog.batch(|| {
            let mut changes = ImportChanges::default();
            let linked = leftovers::link_arrived(self.vault, is_added, &mut changes)?;
            catalog.keep_import_changes(self.operation, &changes)?;
            for collection in &self.source.library.collections {
                catalog.keep_collection(self.source_id, collection)?;
            }
            catalog.remember_for_import(self.operation, self.source_id, &self.remembered)?;
            catalog.link_arcade_sets()?;
            Ok(linked)
        })?;
        self.report.artwork_linked += linked;
        Ok(())
    }

    /// The games are in the catalog now, and settings can be linked to them.
    fn system_files(&mut self) -> Result<()> {
        let games = again::known_entries(self.source, self.vault)?;
        let quiet = Quiet(self.meter.progress);
        let source = self.source;
        self.report.system_files.clear();
        let (files, settings) = (&self.plan.system_files, &self.plan.settings);
        let wanted: HashSet<PathBuf> = files.iter().chain(settings).cloned().collect();
        for file in source.system.files.iter().filter(|file| wanted.contains(&file.path)) {
            self.note_kept(&file.path, system_files::add_file(self.vault, file, &quiet))?;
        }
        for settings in source.system.settings.iter().filter(|one| wanted.contains(&one.path)) {
            let kept = system_files::add_settings(self.vault, settings, &games, &quiet);
            self.note_kept(&settings.path, kept)?;
        }
        self.meter.done = self.meter.done.max(self.meter.total);
        self.report_saving();
        Ok(())
    }

    /// Puts a system file into the report. An error that is only its own doesn't end the import.
    fn note_kept(&mut self, path: &Path, kept: Result<Kept>) -> Result<()> {
        let error = match kept {
            Ok(kept) => {
                if let Some(place) = self.lost.get(path)
                    && self.vault.resolve(place).is_ok_and(|path| path.is_file())
                {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into();
                    self.report.restored.push(ReportItem { name, detail: place.clone() });
                }
                self.report.system_files.push(kept);
                return Ok(());
            }
            Err(error) => error,
        };
        let is_its_own = match &error {
            Error::Io { path, .. } => !path.starts_with(self.vault.root()),
            Error::Refused(_) => true,
            _ => false,
        };
        if !is_its_own {
            return Err(error);
        }
        self.check_connected()?;
        let name = path.display().to_string();
        self.report.failed.push(ReportItem { name, detail: error.to_string() });
        Ok(())
    }

    /// One unreadable file is a matter of that file, unless the whole source is gone.
    fn check_connected(&self) -> Result<()> {
        let root = &self.source.request.chosen;
        match root.try_exists() {
            Ok(true) => Ok(()),
            _ => Err(Error::Refused(format!("{} is not connected any more", root.display()))),
        }
    }

    fn game(&mut self, index: usize, game: &'a FoundGame) -> std::result::Result<(), Failure> {
        let system = self.choices.of(&self.source.groups[game.group]).1;
        let (true, Some(system)) = (self.plan.taken[index].is_taken(), system) else {
            return Ok(());
        };
        self.meter.progress.system(system);
        self.commit_if_pending(game.files().map(|(_, file)| file))?;
        self.commit_if_pending(game.media.iter().map(|media| &media.file))?;
        let catalog = &self.vault.catalog;
        let before = again::entry_release(game, &self.entries, catalog)?;
        let mut stored = Vec::new();
        for (part, file) in game.files() {
            let last = before.as_ref().and_then(|release| file_of(release, part));
            stored.push(self.known.same(file, last, self.meter.progress)?);
        }
        // An entry without a file leads to the game it led to before, which nothing contradicts.
        let has_file = game.files().next().is_some();
        let mut existing = before.filter(|release| !has_file || continues(release, game, &stored));
        if existing.is_none() {
            let mut same = releases_with(game, &stored, catalog)?;
            same.retain(|release| release.system == system);
            existing = same.into_iter().next();
            // Its own playlist stands for one with the paths of another device.
            let known = existing.iter().flat_map(|release| &release.parts);
            let known = known.filter_map(|part| part.file.as_ref()).next();
            for ((part, _), held) in game.files().zip(&mut stored) {
                if held.is_none() && again::names_files(part) {
                    *held = known.map(|file| Held {
                        id: file.id,
                        path: file.path.clone(),
                        is_lost: false,
                    });
                }
            }
        }

        let is_match = existing.is_none() && self.choices.matched.contains_key(game.key());
        let mut is_other_edition = false;
        if is_match {
            let (release, verdict) = self.matched(game, system)?;
            // Only the very file gives all of its details (D-52), and only if Check matches
            // showed it so. For a list entry, the checksums it holds decide.
            let was_shown = self.choices.same_files.contains(game.key());
            is_other_edition = !(was_shown && verdict == Verdict::SameFile);
            existing = Some(release);
        }
        // The plan judged by samples; the route and the limit go by the game found now.
        let release = existing.as_ref().map(|release| release.id);
        if !selection::may_take(self.choices, game, Some(system), release) {
            return Ok(());
        }

        let mut new = Vec::new();
        // Its file is another one than the vault's, and stays out. Media and details alone
        // leave the game files of the vault as they are, missing ones included.
        let parts = if is_match || self.choices.no_new_games {
            Vec::new()
        } else {
            self.parts(game, system, existing.as_ref(), stored, &mut new)?
        };
        let media = self.media(game, system, existing.as_ref(), &mut new)?;
        self.make_room(&new)?;
        let system = system.into();
        let work =
            GameWork { game, system, existing, is_match, is_other_edition, parts, media, new };
        self.batch.games.push(work);
        Ok(())
    }

    /// The game of the vault that the person accepted this one as, checked once more. Never one
    /// of another system, a system file or an arcade set, or one that the game database knows
    /// as another game.
    fn matched(
        &mut self,
        game: &FoundGame,
        system: &str,
    ) -> std::result::Result<(Release, Verdict), Failure> {
        let refuse = |reason: &str| Err(Failure::File(format!("it can't be matched: {reason}")));
        let id = self.choices.matched.get(game.key()).copied().unwrap_or_default();
        let vault: &'a Vault = self.vault;
        let Some(release) = vault.catalog.releases(&[id])?.pop() else {
            return refuse("the game it was matched with isn't in the vault");
        };
        if release.system != system {
            return refuse("the other game is for another system");
        }
        if release.kind != ReleaseKind::Game || has_sets(system) {
            return refuse("the other one is a system file or an arcade set");
        }
        let matcher = match self.matcher.take() {
            Some(matcher) => matcher,
            None => Matcher::new(&vault.catalog, self.reference)?,
        };
        let side = matcher.side_of_found(game, system, self.meter.progress)?;
        let suggestions = match &side {
            Some(side) => matcher.suggest(side)?,
            None => Vec::new(),
        };
        self.matcher = Some(matcher);
        match suggestions.into_iter().find(|found| found.release == id).map(|found| found.verdict) {
            Some(verdict) if verdict == Verdict::SameFile || verdict.may_be_accepted() => {
                Ok((release, verdict))
            }
            Some(_) => refuse("the game database knows them as two games"),
            None => refuse("the other game isn't suggested for it"),
        }
    }

    /// Copies the parts that the vault doesn't have. One that fails fails the game.
    fn parts(
        &mut self,
        game: &FoundGame,
        system: &str,
        existing: Option<&Release>,
        stored: Vec<Option<Held>>,
        new: &mut Vec<Ready>,
    ) -> std::result::Result<Vec<Slot>, Failure> {
        let mut stored = stored.into_iter();
        let mut slots = Vec::new();
        // Copies without a place yet, with the names they would like to have.
        let mut unplaced = Vec::new();
        let mut names = Vec::new();
        for part in &game.parts {
            let Some(file) = &part.file else {
                slots.push(Slot::Missing);
                continue;
            };
            if check_relative(&part.name).is_err() {
                let text = "the vault can't keep a file with this name";
                return Err(Failure::File(format!("{}: {text}", part.name)));
            }
            let held = stored.next().flatten();
            let slot =
                self.copy(file, FileKind::Rom, held, new).map_err(|failure| match failure {
                    Failure::File(reason) => Failure::File(format!("{}: {reason}", part.name)),
                    stop => stop,
                })?;
            if let Slot::New(index) = slot {
                let copy = &mut new[index];
                if let Some(scanned) = &part.scanned {
                    copy.hashes = hash::listed(&copy.temp, scanned);
                }
                if copy.lost.is_none() {
                    unplaced.push(index);
                    names.push(part.name.as_str());
                }
            }
            slots.push(slot);
        }
        if names.is_empty() {
            return Ok(slots);
        }
        let paths = self
            .stage
            .choose(|number| part_paths(game, system, &names, existing.is_some(), number))?;
        for (index, path) in unplaced.into_iter().zip(paths) {
            new[index].file.path = path;
        }
        Ok(slots)
    }

    /// The stored file with the same bytes, or a new copy. Equal files of one game are kept
    /// once.
    fn copy(
        &mut self,
        file: &SourceFile,
        kind: FileKind,
        held: Option<Held>,
        new: &mut Vec<Ready>,
    ) -> std::result::Result<Slot, Failure> {
        if let Some(held) = held.as_ref().filter(|held| !held.is_lost) {
            return Ok(Slot::Stored(held.id));
        }
        let copy = self.stage.copy(file, &mut self.meter)?;
        let same = new.iter().position(|other| other.file.sha256.as_ref() == Some(&copy.sha256));
        if let Some(index) = same {
            std::fs::remove_file(&copy.temp).at(&copy.temp)?;
            return Ok(Slot::Again(index));
        }
        new.push(copy.ready(kind, held));
        Ok(Slot::New(new.len() - 1))
    }

    /// Only once everything is copied, or a stop would leave a game without its file.
    fn make_room(&self, new: &[Ready]) -> std::result::Result<(), Failure> {
        for ready in new.iter().filter(|ready| ready.lost.is_some()) {
            bin::make_room(self.vault, &ready.file.path).map_err(|error| match error {
                Error::Refused(reason) => Failure::File(reason),
                error => Failure::Stop(error),
            })?;
        }
        Ok(())
    }

    fn media(
        &mut self,
        game: &FoundGame,
        system: &str,
        existing: Option<&Release>,
        new: &mut Vec<Ready>,
    ) -> std::result::Result<Vec<(NewMedia, Slot)>, Failure> {
        // `Dr. Sea.ps3/` is a folder name, and `Sea` no file type.
        let name = if game.is_folder { &game.name } else { stem(&game.name) };
        let had = existing.map(|release| enrich::had_for(self.vault, release, game));
        let had = had.unwrap_or_default();
        let settle =
            Settle { overwrite: &self.choices.overwrite, answers: &self.answers, game: game.key() };
        let taken: Vec<_> = (game.media.iter())
            .map(|media| (media, self.choices.kind(self.source, media)))
            .filter(|(media, kind)| {
                self.choices.takes(*kind) && !self.is_copy(&media.file, existing)
            })
            .map(|(media, kind)| {
                let had = had.get(&kind).copied().unwrap_or_default();
                (media, kind, settle.takes_media(kind, had))
            })
            .collect();
        let mut found = Vec::new();
        for (picture, kind, is_used) in taken {
            if let Some(release) = existing
                && self.is_removed(release.id, kind, &picture.file)?
            {
                continue;
            }
            let copied = if is_used {
                self.picture(&picture.file, kind, system, name, new)
            } else {
                // Nothing would use a new file, so none is copied. The vault's own counts, and
                // comes back when it is lost.
                match self.known.same(&picture.file, None, self.meter.progress)? {
                    Some(held) if held.is_lost => {
                        self.picture(&picture.file, kind, system, name, new)
                    }
                    Some(held) => Ok(Slot::Stored(held.id)),
                    None => continue,
                }
            };
            let slot = match copied {
                Ok(slot) => slot,
                // The game is worth more than its cover.
                Err(Failure::File(reason)) => {
                    self.check_connected()?;
                    let name = picture.file.name();
                    self.batch.failed.push(ReportItem { name, detail: reason });
                    continue;
                }
                Err(stop) => return Err(stop),
            };
            let source = Some(self.source_id);
            let mut media = NewMedia::named(0, kind, &picture.file.name(), source);
            // A region folder says more than a name.
            media.region = picture.region.clone().or(media.region);
            let had = had.get(&kind).copied().unwrap_or_default();
            media.smaller = enrich::beside_only(picture, had);
            found.push((media, slot));
        }
        Ok(found)
    }

    fn is_removed(&self, release: i64, kind: MediaType, file: &SourceFile) -> Result<bool> {
        enrich::is_removed(&self.vault.catalog, release, kind, file, self.meter.progress)
    }

    /// Whether the app made the picture for this card from one that the game has.
    fn is_copy(&self, picture: &SourceFile, release: Option<&Release>) -> bool {
        let own = self.own.as_ref().zip(release);
        own.is_some_and(|(own, release)| own.is_copy(&picture.path, release))
    }

    fn picture(
        &mut self,
        file: &SourceFile,
        kind: MediaType,
        system: &str,
        name: &str,
        new: &mut Vec<Ready>,
    ) -> std::result::Result<Slot, Failure> {
        let held = self.known.same(file, None, self.meter.progress)?;
        let slot = self.copy(file, FileKind::Media, held, new)?;
        if let Slot::New(index) = slot
            && new[index].lost.is_none()
        {
            let folder = media_folder(system, kind);
            let kind = listed_type(&file.path).map_or_else(String::new, |(_, kind)| kind);
            let mut paths = self.stage.choose(|number| Wanted {
                files: vec![format!("{folder}/{name}{}.{kind}", numbered(number))],
                own_folder: None,
            })?;
            new[index].file.path = paths.pop().unwrap_or_default();
        }
        Ok(slot)
    }

    fn loose(&mut self, index: usize, loose: &Loose) -> std::result::Result<(), Failure> {
        if !self.choices.takes(loose.kind) || !self.plan.loose[index] {
            return Ok(());
        }
        // The games must be in the catalog before something can be asked about them.
        if !self.batch.games.is_empty() {
            self.commit()?;
        }
        self.commit_if_pending([&loose.file])?;
        let game = loose.game.map(|game| &self.source.games[game]);
        let release = game.and_then(|game| self.entries.get(game.key())).copied();
        if let Some(id) = release {
            let known = self.vault.catalog.releases(&[id])?;
            if self.is_copy(&loose.file, known.first())
                || self.is_removed(id, loose.kind, &loose.file)?
            {
                return Ok(());
            }
        }
        let owners = if loose.game.is_none() { self.owners_of(loose)? } else { None };
        // What the person deleted while it had no game stays out until it has one.
        let stays = match &owners {
            Some(owners) => owners.is_empty(),
            None => {
                release.is_none()
                    && enrich::is_deleted(&self.vault.catalog, &loose.file, self.meter.progress)?
            }
        };
        if stays {
            return Ok(());
        }
        let system = game.and_then(|game| self.choices.of(&self.source.groups[game.group]).1);
        let system = system.filter(|_| release.is_some()).or(loose.console.as_deref());
        let system = system.unwrap_or(leftovers::UNKNOWN_CONSOLE);
        let name = loose.file.name();
        let mut new = Vec::new();
        let file = self.picture(&loose.file, loose.kind, system, stem(&name), &mut new)?;
        self.make_room(&new)?;
        self.batch.loose.push(LooseWork {
            path: loose.file.path.clone(),
            kind: loose.kind,
            release,
            owners: owners.unwrap_or_default(),
            file,
            new,
        });
        Ok(())
    }

    /// The games of the vault that artwork belongs to for certain and that take it. `None` when
    /// it has no such game.
    fn owners_of(&mut self, loose: &Loose) -> Result<Option<Vec<i64>>> {
        let catalog = &self.vault.catalog;
        if self.owners.is_none() {
            self.owners = Some(Owners::of_vault(catalog)?);
        }
        let name = loose.file.name();
        let owners = self.owners.as_ref();
        let found = owners.and_then(|all| all.of(loose.console.as_deref(), &name, loose.kind));
        let Some((games, _)) = found else { return Ok(None) };
        let settle =
            Settle { overwrite: &self.choices.overwrite, answers: &self.answers, game: "" };
        let mut taking = Vec::new();
        for release in catalog.releases(games)? {
            let had = self.had.entry(release.id).or_insert_with(|| enrich::had(&release));
            let had = had.get(&loose.kind).copied().unwrap_or_default();
            if settle.takes_media(loose.kind, had)
                && !self.is_copy(&loose.file, Some(&release))
                && !self.is_removed(release.id, loose.kind, &loose.file)?
            {
                taking.push(release.id);
            }
        }
        Ok(Some(taking))
    }
}
