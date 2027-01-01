//! The end of each step of an import: finished copies get their names, and the catalog lists
//! them with their games in one transaction.

use super::again::{Incoming, ask_media, bring_up_to_date};
use super::copy::Run;
use super::enrich::{Brought, Kind, Rule, Settle};
use super::journal::{Report, ReportItem};
use super::known::is_among;
use super::layout::details;
use super::match_certainty::takes_from_another_edition;
use super::plan;
use super::source::{FoundGame, SourceFile};
use super::stage::Ready;
use crate::catalog::operations::OperationState;
use crate::catalog::releases::{NewMedia, NewPart, NewRelease, Release, ReleaseKind};
use crate::catalog::undo::ImportChanges;
use crate::file_names::composed;
use crate::{Error, Result};
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use formats::paths::file_name;
use std::path::PathBuf;

/// A transaction holds this many games or bytes, whichever comes first.
const GAMES: usize = 32;
const BYTES: u64 = 256 << 20;

/// Games whose copies are finished and that aren't in the catalog yet.
#[derive(Default)]
pub(super) struct Batch<'a> {
    pub games: Vec<GameWork<'a>>,
    pub loose: Vec<LooseWork>,
    pub failed: Vec<ReportItem>,
    /// Everything that was dealt with, also what failed or was left out.
    pub steps: Vec<String>,
}

pub(super) struct GameWork<'a> {
    pub game: &'a FoundGame,
    pub system: String,
    /// The game in the vault that this one is.
    pub existing: Option<Release>,
    /// The person accepted `existing` as this game, whose file is another one.
    pub is_match: bool,
    /// An accepted match that the checksums don't show to be the same file: it brings only
    /// what another edition may give (D-52).
    pub is_other_edition: bool,
    pub parts: Vec<Slot>,
    pub media: Vec<(NewMedia, Slot)>,
    pub new: Vec<Ready>,
}

/// Artwork without a sure game.
pub(super) struct LooseWork {
    pub path: PathBuf,
    pub kind: MediaType,
    pub release: Option<i64>,
    /// The games of the vault that it belongs to for certain. Nothing is asked then.
    pub owners: Vec<i64>,
    pub file: Slot,
    pub new: Vec<Ready>,
}

/// Where the bytes of a part are. The positions are those in `new`.
#[derive(Clone, Copy)]
pub(super) enum Slot {
    Missing,
    Stored(i64),
    New(usize),
    /// The same bytes as another file of this game.
    Again(usize),
}

impl Slot {
    fn id(self, new: &[i64]) -> Option<i64> {
        match self {
            Slot::Missing => None,
            Slot::Stored(id) => Some(id),
            Slot::New(index) | Slot::Again(index) => Some(new[index]),
        }
    }

    fn is_identical(self) -> bool {
        matches!(self, Slot::Stored(_) | Slot::Again(_))
    }
}

impl Batch<'_> {
    pub fn is_full(&self) -> bool {
        self.games.len() + self.loose.len() >= GAMES
            || self.files().map(|ready| ready.file.size).sum::<u64>() >= BYTES
    }

    fn files(&self) -> impl Iterator<Item = &Ready> + Clone {
        let loose = self.loose.iter().flat_map(|work| &work.new);
        self.games.iter().flat_map(|work| &work.new).chain(loose)
    }
}

/// What a game became in the catalog.
struct Stored {
    release: i64,
    files: Vec<i64>,
    brought: Brought,
    changes: ImportChanges,
}

impl Run<'_> {
    /// Two games of one batch can share a file. The second one must find it in the vault.
    pub(super) fn commit_if_pending<'f>(
        &mut self,
        files: impl IntoIterator<Item = &'f SourceFile>,
    ) -> Result<()> {
        let pending: Vec<&Ready> = self.batch.files().collect();
        let is_pending = files.into_iter().any(|file| is_among(file, &pending));
        if is_pending { self.commit() } else { Ok(()) }
    }

    /// Gives the copies of the batch their names, then lists everything in one transaction.
    pub(super) fn commit(&mut self) -> Result<()> {
        let batch = std::mem::take(&mut self.batch);
        if batch.steps.is_empty() {
            return Ok(());
        }
        self.report_saving();
        self.stage.place(batch.files())?;
        self.report_saving();
        let mut report = self.report.clone();
        report.failed.extend(batch.failed.iter().cloned());

        let catalog = &self.vault.catalog;
        let mut files = Vec::new();
        let mut entries = Vec::new();
        let mut refused = Vec::new();
        let mut changes = ImportChanges::default();
        catalog.batch(|| {
            for work in &batch.games {
                let title = plan::title(work.game);
                match catalog.attempt(|| self.store_game(work)) {
                    Ok(stored) => {
                        count_files(&mut report, &work.new, &title);
                        count_game(&mut report, work, &stored);
                        if !work.is_match {
                            entries.push((work.game.key().to_string(), stored.release));
                        }
                        files.extend(stored.files);
                        changes.extend(stored.changes);
                    }
                    Err(error) => refused.push(of_one_game(title, error)?),
                }
            }
            for work in &batch.loose {
                let name = work.path.file_name().unwrap_or_default().to_string_lossy();
                match catalog.attempt(|| self.store_loose(work)) {
                    Ok(stored) => {
                        count_files(&mut report, &work.new, &name);
                        report.files_identical += usize::from(work.file.is_identical());
                        report.questions += stored.brought.asked;
                        report.artwork_linked += usize::from(stored.brought.linked > 0);
                        files.extend(stored.files);
                        changes.extend(stored.changes);
                    }
                    Err(error) => refused.push(of_one_game(name.into(), error)?),
                }
            }
            report.failed.extend(refused.iter().cloned());
            catalog.keep_import_changes(self.operation, &changes)?;
            catalog.finish_steps(self.operation, &batch.steps)?;
            catalog.set_operation(self.operation, OperationState::Running, &report)
        })?;
        *self.report = report;
        self.entries.extend(entries);
        self.report_saving();
        self.stage.committed(!refused.is_empty())?;
        self.known.add(catalog.files(&files)?);
        Ok(())
    }

    /// Nothing can stop here: these steps are short, and the copies are done.
    pub(super) fn report_saving(&self) {
        self.meter.progress.report("saving", self.meter.done, self.meter.total, "");
    }

    /// Lists the new files, in their order.
    fn store_files(&self, new: &[Ready], changes: &mut ImportChanges) -> Result<Vec<i64>> {
        let catalog = &self.vault.catalog;
        let mut ids = Vec::new();
        for Ready { file, lost, hashes, .. } in new {
            let id = match lost {
                Some(id) => {
                    let sha256 = file.sha256.as_deref().unwrap_or_default();
                    catalog.set_content(*id, file.size, file.mtime, sha256)?;
                    *id
                }
                None => {
                    let id = catalog.add_file(file)?;
                    changes.added_files.push(id);
                    id
                }
            };
            catalog.set_hashes(id, hashes)?;
            ids.push(id);
        }
        Ok(ids)
    }

    fn store_loose(&self, work: &LooseWork) -> Result<Stored> {
        let mut changes = ImportChanges::default();
        let files = self.store_files(&work.new, &mut changes)?;
        let mut brought = Brought::default();
        if let Some(file) = work.file.id(&files) {
            let name = work.path.file_name().unwrap_or_default().to_string_lossy();
            let media = NewMedia::named(file, work.kind, &name, Some(self.source_id));
            // A game that shows the same bytes has answered already.
            let catalog = &self.vault.catalog;
            for &owner in &work.owners {
                // Beside what the game has, as with an answer to the question.
                catalog.link_imported(owner, &media, None, &mut changes)?;
            }
            brought.linked = changes.added_media.len();
            let is_new = work.owners.is_empty()
                && (work.release.is_some() || !catalog.is_shown(file)?)
                && ask_media(catalog, media, work.release, &mut changes)?;
            brought.asked = usize::from(is_new);
        }
        let release = work.release.unwrap_or_default();
        Ok(Stored { release, files, brought, changes })
    }

    fn store_game(&self, work: &GameWork) -> Result<Stored> {
        let game = work.game;
        let catalog = &self.vault.catalog;
        let mut changes = ImportChanges::default();
        let files = self.store_files(&work.new, &mut changes)?;
        let part = |(part, slot): (&super::source::FoundPart, &Slot)| NewPart {
            name: part.name.clone(),
            file: slot.id(&files),
            role: part.role,
            is_entry: part.is_entry,
            disc: part.disc,
        };
        let parts: Vec<NewPart> = game.parts.iter().zip(&work.parts).map(part).collect();
        let with_file = |(media, slot): &(NewMedia, Slot)| {
            Some(NewMedia { file: slot.id(&files)?, ..media.clone() })
        };
        let media: Vec<NewMedia> = work.media.iter().filter_map(with_file).collect();

        let (mut details, mut guesses) = details(game, self.source_id);
        let mut brought = Brought::default();
        let release = if let Some(existing) = &work.existing {
            if let Some(own) = &self.own {
                let is_echo = |field, value: &str| {
                    game.entries.iter().any(|entry| own.is_echo(entry, existing, field, value))
                };
                details.values.retain(|field, value| !is_echo(*field, value));
            }
            let is_other_edition = work.is_other_edition;
            if is_other_edition {
                details.values.retain(|field, _| takes_from_another_edition(*field));
            }
            let incoming = Incoming { details, is_other_edition, parts, media };
            let settle = Settle {
                overwrite: &self.choices.overwrite,
                answers: &self.answers,
                game: game.key(),
            };
            brought = bring_up_to_date(catalog, existing, &incoming, &settle, &mut changes)?;
            existing.id
        } else {
            // Skip leaves a detail out of new games too.
            let rules = &self.choices.overwrite;
            let takes = |field: &Field| rules.rule(Kind::Detail(*field)) != Rule::Skip;
            details.values.retain(|field, _| takes(field));
            guesses.values.retain(|field, _| takes(field));
            let release = catalog.add_release(&NewRelease {
                system: work.system.clone(),
                kind: game.kind,
                game: self.same_game(work)?,
                details,
                parts,
                media,
            })?;
            catalog.merge_fields(release, &guesses)?;
            if let Some(found) = &game.arcade {
                catalog.set_match(release, found)?;
            }
            release
        };
        // Linked, its record would make the other edition's details and folders those of the
        // game. Kept without a game, it still keeps exports out of the source. A record that
        // names another game already stays.
        for entry in &game.entries {
            if !work.is_match {
                catalog.keep_record(self.source_id, Some(release), entry)?;
            } else if !self.entries.contains_key(&entry.key) {
                catalog.keep_record(self.source_id, None, entry)?;
            }
        }
        Ok(Stored { release, files, brought, changes })
    }

    /// The game of another archive that holds the same files, however it was packed. Arcade
    /// sets go by their names instead.
    fn same_game(&self, work: &GameWork) -> Result<Option<i64>> {
        match (&work.parts[..], &work.new[..]) {
            ([Slot::New(_)], [archive, ..]) if !has_sets(&work.system) => {
                self.vault.catalog.game_with_members(&work.system, &archive.hashes)
            }
            _ => Ok(None),
        }
    }
}

/// An error that only this game has. Everything else ends the import.
fn of_one_game(name: String, error: Error) -> Result<ReportItem> {
    use rusqlite::ErrorCode::{ConstraintViolation, TooBig};
    let is_its_own = match &error {
        Error::Invalid(_) | Error::Refused(_) => true,
        Error::Catalog(e) => {
            matches!(e.sqlite_error_code(), Some(ConstraintViolation | TooBig))
        }
        _ => false,
    };
    if is_its_own { Ok(ReportItem { name, detail: error.to_string() }) } else { Err(error) }
}

fn count_files(report: &mut Report, new: &[Ready], name: &str) {
    report.files_written += new.len();
    report.bytes_written += new.iter().map(|ready| ready.file.size).sum::<u64>();
    let restored = new.iter().filter(|ready| ready.lost.is_some());
    report.restored.extend(
        restored.map(|ready| ReportItem { name: name.into(), detail: ready.file.path.clone() }),
    );
}

fn count_game(report: &mut Report, work: &GameWork, stored: &Stored) {
    for (part, slot) in work.game.parts.iter().zip(&work.parts) {
        let Slot::New(index) = *slot else { continue };
        let ready = &work.new[index];
        if ready.lost.is_none() && file_name(&ready.file.path) != composed(file_name(&part.name)) {
            let detail = ready.file.path.clone();
            report.renamed.push(ReportItem { name: part.name.clone(), detail });
        }
    }
    let slots = work.parts.iter().chain(work.media.iter().map(|(_, slot)| slot));
    report.files_identical += slots.filter(|slot| slot.is_identical()).count();
    let brought = &stored.brought;
    report.questions += brought.asked;
    report.edits_kept += brought.kept;
    report.filled_details += brought.filled;
    report.replaced += brought.replaced;
    // BIOS and device sets come along, but nobody plays them.
    if work.game.kind != ReleaseKind::Needed {
        if work.existing.is_some() {
            report.games_existing += 1;
            report.games_updated += usize::from(brought.changed());
        } else {
            report.games_added += 1;
            report.added(stored.release);
        }
    }
}
