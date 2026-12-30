//! Carries out a plan. A file arrives complete or not at all, and lists come last, so that no
//! list ever names a file that isn't there.

use super::artwork::{self, Fitted};
use super::destination::{Identity, check_closed, check_same, within};
use super::layout::{base_name, split_type};
use super::manifest::Manifest;
use super::plan::{incomplete, plan, present_games};
use super::report::{Item, Report};
use super::states::in_the_way;
use super::transfer::{Bytes, OLD_LISTS, forget_oldest, keep_old, put, remove_older, settle};
use super::{Plan, PlannedFile, Reason, Request, Source, State, What, lists, place};
use crate::catalog::operations::{OperationKind, OperationState};
use crate::error::IoPath;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, arcade_list, hash};
use formats::write;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Pictures that are fitted before they are copied.
const AT_ONCE: usize = 64;

/// What an operation needs to continue.
#[derive(Serialize, Deserialize)]
struct Stored {
    request: Request,
    identity: Identity,
    /// Where this export keeps the lists it replaces. Not named after the operation alone: a
    /// catalog from a backup gives its number again.
    old_lists: String,
}

impl Stored {
    fn new(vault: &Vault, plan: &Plan) -> Stored {
        let vault: String = vault.id().chars().take(8).collect();
        Stored {
            request: plan.request.clone(),
            identity: plan.identity.clone(),
            old_lists: format!("{OLD_LISTS}/{vault}-{}", Uuid::new_v4().simple()),
        }
    }
}

/// Writes everything and returns the operation and its report.
///
/// An error means that the export stopped. It can [`resume`] or be [`discard`]ed. A single
/// file that fails doesn't stop it and is named in the report.
pub fn write(vault: &Vault, plan: Plan, progress: &dyn Progress) -> Result<(i64, Report)> {
    ready(vault, &plan)?;
    let stored = Stored::new(vault, &plan);
    let place = plan.request.root.to_string_lossy();
    let operation =
        vault.catalog.start_operation(OperationKind::Export, &place, &plan.target.name, &stored)?;
    let report = run(vault, plan, (operation, stored.old_lists), false, progress)?;
    Ok((operation, report))
}

/// Continues at the same destination. Files that arrived are recognised and not sent again.
pub fn resume(vault: &Vault, operation: i64, progress: &dyn Progress) -> Result<Report> {
    let mut stored = unfinished_export(vault, operation)?;
    check_same(&stored.identity)?;
    // It only served the warnings, and those were answered.
    stored.request.arcade_list.take_if(|list| arcade_list::read(list).is_err());
    let plan = plan(vault, stored.request, progress)?;
    ready(vault, &plan)?;
    run(vault, plan, (operation, stored.old_lists), true, progress)
}

/// What an interrupted export left at its destination.
#[derive(Debug, PartialEq)]
pub enum Leftover {
    Nothing,
    Copy {
        path: PathBuf,
        size: u64,
    },
    /// This destination isn't connected, so a copy may still be there.
    Away(PathBuf),
}

pub fn unfinished(vault: &Vault, operation: i64) -> Result<Leftover> {
    let stored = unfinished_export(vault, operation)?;
    if check_same(&stored.identity).is_err() {
        return Ok(Leftover::Away(stored.request.root));
    }
    let copy = Manifest::load(&stored.request.root, &[])?.unfinished()?;
    Ok(copy.map_or(Leftover::Nothing, |(path, size)| Leftover::Copy { path, size }))
}

/// Gives up an interrupted export. Only its unfinished copy goes. Files that arrived are whole
/// and stay. A destination that is gone for good can't be cleaned, and the next export to it
/// removes the copy.
pub fn discard(vault: &Vault, operation: i64) -> Result<()> {
    let stored = unfinished_export(vault, operation)?;
    if check_same(&stored.identity).is_ok() {
        Manifest::load(&stored.request.root, &[])?.remove_unfinished()?;
    }
    let report = Report::open(&vault.catalog, operation)?;
    vault.catalog.set_operation(operation, OperationState::Discarded, &report)
}

fn unfinished_export(vault: &Vault, operation: i64) -> Result<Stored> {
    let (found, stored, _) = vault.catalog.operation(operation)?;
    let can_continue = matches!(found.state, OperationState::Interrupted | OperationState::Partial);
    if found.kind != OperationKind::Export || !can_continue {
        return Err(Error::Refused("this export has nothing left to do".into()));
    }
    serde_json::from_value(stored)
        .map_err(|e| Error::Invalid(format!("the export can't be continued: {e}")))
}

/// The checks of the plan once more, because time has passed.
fn ready(vault: &Vault, plan: &Plan) -> Result<()> {
    if let Some(blocker) = plan.blockers.first() {
        return Err(Error::Refused(blocker.text()));
    }
    place::check(vault, &plan.request.root)?;
    check_same(&plan.identity)?;
    check_closed(&plan.target.close)
}

fn run(
    vault: &Vault,
    plan: Plan,
    (operation, old_lists): (i64, String),
    again: bool,
    progress: &dyn Progress,
) -> Result<Report> {
    let mut report = Report::new(&plan);
    vault.catalog.set_operation(operation, OperationState::Running, &report)?;
    if plan.is_up_to_date() && !again {
        vault.catalog.set_operation(operation, OperationState::Done, &report)?;
        return Ok(report);
    }
    let result = Writer::new(vault, plan, old_lists, again, progress)
        .and_then(|mut writer| writer.run(&mut report));
    let state = match &result {
        Ok(()) if report.failed.is_empty() => OperationState::Done,
        Ok(()) => OperationState::Partial,
        Err(_) => OperationState::Interrupted,
    };
    vault.catalog.set_operation(operation, state, &report)?;
    result.map(|()| report)
}

struct Writer<'a> {
    vault: &'a Vault,
    plan: Plan,
    progress: &'a dyn Progress,
    manifest: Manifest,
    old_lists: String,
    /// By position in the plan.
    there: Vec<bool>,
    /// New pictures whose older version still has to go.
    replaced: Vec<PlannedFile>,
    /// Folders with new names in them.
    folders: BTreeSet<PathBuf>,
    done: u64,
    total: u64,
}

impl<'a> Writer<'a> {
    fn new(
        vault: &'a Vault,
        plan: Plan,
        old_lists: String,
        again: bool,
        progress: &'a dyn Progress,
    ) -> Result<Self> {
        let rules = place::name_rules(&plan.file_system, &plan.target);
        let mut manifest = Manifest::load(&plan.request.root, &rules)?;
        manifest.open(vault.id())?;
        let root = &plan.request.root;
        let is_there = |file: &PlannedFile| match file.state {
            State::Excluded => false,
            // Someone's file can stand under another type, or in a folder that can't be read.
            // Or a folder has the name.
            State::Conflicting => root.join(&file.path).is_file(),
            _ => true,
        };
        // The stop may have come before the drive kept the names of the files that arrived.
        let named = plan.files.iter().filter(|file| again || plan.is_written(file));
        let mut folders = BTreeSet::new();
        for file in named {
            let place = root.join(&file.path);
            let above = place.ancestors().skip(1).take_while(|folder| folder.starts_with(root));
            // Those above a known folder are known, too.
            above.map(Path::to_path_buf).find(|folder| !folders.insert(folder.clone()));
        }
        Ok(Writer {
            old_lists,
            there: plan.files.iter().map(is_there).collect(),
            replaced: Vec::new(),
            folders,
            total: plan.files.iter().filter(|f| plan.is_written(f)).map(|f| f.size).sum(),
            done: 0,
            vault,
            plan,
            progress,
            manifest,
        })
    }

    fn run(&mut self, report: &mut Report) -> Result<()> {
        (report.files_written, report.files_updated) = (0, 0);
        let of_kind = |plan: &Plan, wanted: fn(What) -> bool| -> Vec<usize> {
            let files = plan.files.iter().enumerate();
            files.filter(|(_, f)| wanted(f.what) && plan.is_written(f)).map(|(i, _)| i).collect()
        };
        for index in of_kind(&self.plan, |what| !matches!(what, What::Media(_) | What::List)) {
            let bytes = self.bytes(index);
            self.send_planned(index, bytes, report)?;
        }
        let media = of_kind(&self.plan, |what| matches!(what, What::Media(_)));
        for indexes in media.chunks(AT_ONCE) {
            self.progress.check()?;
            for (index, bytes) in self.fit(indexes) {
                self.send_planned(index, bytes, report)?;
            }
        }
        self.remove_caches(report)?;
        // A list must not name a file that a pulled card or a power cut takes away again.
        self.progress.report("lists", self.done, self.total, "");
        settle(&self.folders, &self.manifest)?;
        let stale = self.lists(report)?;
        settle(&self.folders, &self.manifest)?;
        if !self.replaced.is_empty() {
            self.remove_replaced(&stale, report)?;
            settle(&self.folders, &self.manifest)?;
        }

        let absent = incomplete(&self.plan, |index| self.there[index]);
        let games = self.plan.games.iter().enumerate().filter(|(index, game)| {
            game.excluded.is_none() && !game.needed && !absent.contains(index)
        });
        (report.games, report.games_added) =
            games.fold((0, 0), |(all, new), (_, game)| (all + 1, new + usize::from(game.is_new)));
        self.manifest.save(self.vault.id())
    }

    fn send_planned(
        &mut self,
        index: usize,
        bytes: Result<Bytes>,
        report: &mut Report,
    ) -> Result<()> {
        let file = self.plan.files[index].clone();
        // When it fails, an older file of that name is still whole.
        self.there[index] = self.send(&file, bytes, report)?
            || within(&self.plan.request.root, &file.path).is_ok_and(|place| place.is_file());
        Ok(())
    }

    /// Whether the file arrived. A failure is noted, and stops the export only when the
    /// destination or the vault is gone or the drive is full.
    fn send(
        &mut self,
        file: &PlannedFile,
        bytes: Result<Bytes>,
        report: &mut Report,
    ) -> Result<bool> {
        self.progress.check()?;
        if let Some(game) = file.game {
            self.progress.system(&self.plan.games[game].system);
        }
        self.progress.report("copying", self.done, self.total, &file.path);
        let root = &self.plan.request.root;
        let sent = bytes.and_then(|bytes| {
            let checking = || self.progress.report("checking", self.done, self.total, &file.path);
            put(root, &mut self.manifest, file, &bytes, self.progress, &checking)
        });
        self.done += file.size;
        let reason = match sent {
            Ok(None) => {
                match file.state {
                    State::New => report.files_written += 1,
                    _ => report.files_updated += 1,
                }
                if file.older().is_some() || !file.old_copies.is_empty() {
                    self.replaced.push(file.clone());
                }
                return Ok(true);
            }
            Ok(Some(reason)) => reason,
            Err(error) => self.only_here(error)?,
        };
        let title = file.game.map(|game| self.plan.games[game].title.clone());
        report.failed.push(Item { title, path: Some(file.path.clone()), reason });
        Ok(false)
    }

    /// The reason to go on without one file, or the error when nothing more can be written.
    fn only_here(&self, error: Error) -> Result<Reason> {
        check_same(&self.plan.identity)?;
        self.vault.check_present()?;
        let is_full = matches!(&error, Error::Io { source, .. }
            if source.kind() == ErrorKind::StorageFull);
        if is_full || matches!(error, Error::Cancelled) {
            return Err(error);
        }
        Ok(Reason::Failed { why: error.to_string() })
    }

    fn bytes(&self, index: usize) -> Result<Bytes> {
        Ok(match &self.plan.files[index].source {
            Source::Bytes(bytes) => Bytes::Text(bytes.clone()),
            Source::Vault { path, sha256 } | Source::Picture { path, sha256, .. } => {
                Bytes::File { path: self.vault.resolve(path)?, sha256: sha256.clone() }
            }
        })
    }

    /// Converts pictures side by side, because that is slower than copying them.
    fn fit(&mut self, indexes: &[usize]) -> Vec<(usize, Result<Bytes>)> {
        let mut results = Vec::new();
        let mut jobs = Vec::new();
        for &index in indexes {
            match self.bytes(index) {
                Ok(bytes) => jobs.push((index, bytes)),
                Err(error) => results.push((index, Err(error))),
            }
        }
        let (plan, progress) = (&self.plan, self.progress);
        let cache = &self.vault.root().join("cache");
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let ready: Vec<(usize, Result<Ready>)> = std::thread::scope(|scope| {
            let work = |(index, bytes): &(usize, Bytes)| {
                (*index, fit(plan, *index, bytes, cache, progress))
            };
            let groups = jobs.chunks(jobs.len().div_ceil(threads).max(1));
            let threads: Vec<_> = groups
                .map(|group| scope.spawn(move || group.iter().map(work).collect::<Vec<_>>()))
                .collect();
            let done = threads.into_iter().map(|thread| match thread.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            });
            done.flatten().collect()
        });
        for (index, ready) in ready {
            let bytes = ready.map(|ready| {
                if let Some(kind) = ready.kind {
                    self.set_type(index, &kind);
                }
                ready.bytes
            });
            results.push((index, bytes));
        }
        results
    }

    /// The content decides about the file type, and a name can lie about it.
    fn set_type(&mut self, index: usize, kind: &str) {
        let file = &mut self.plan.files[index];
        let path = format!("{}.{kind}", split_type(&file.path).0);
        if path != file.path {
            let old = std::mem::replace(&mut file.path, path);
            // It would be shown beside the new one, or instead of it.
            file.replaces.get_or_insert(old.clone());
            file.planned_as.get_or_insert(old);
        }
    }

    /// Lists with exactly the games and pictures that arrived. Returns those that had to stay
    /// as they were.
    fn lists(&mut self, report: &mut Report) -> Result<BTreeSet<String>> {
        let root = self.plan.request.root.clone();
        let games = present_games(&self.plan, |index| self.there[index]);
        let device = self.plan.request.root_on_device.as_deref();
        let rendered = lists::render(&self.plan.target, &root, device, &games)?;
        let lists::Rendered::Lists { lists, pending, .. } = rendered else {
            return Err(Error::Refused("the lists need the path that the device uses".into()));
        };
        let is_list = |item: &Item| lists.iter().any(|list| Some(&list.path) == item.path.as_ref());
        report.skipped.retain(|item| !is_list(item));
        let mut stale = BTreeSet::new();
        let mut all_there = true;
        for list in lists {
            let mut file = PlannedFile::new(&list.path, What::List);
            (file.state, file.size) = (list.state, list.bytes.len() as u64);
            match list.state {
                State::Excluded => {
                    stale.insert(list.path.clone());
                    let reason = list.reason.unwrap_or(Reason::UnreadableList);
                    report.skipped.push(Item { title: None, path: Some(list.path), reason });
                }
                State::New | State::Updated => {
                    let kept = match list.state {
                        State::Updated => {
                            keep_old(&root, &self.old_lists, &list.path, self.progress)
                        }
                        _ => Ok(()),
                    };
                    let bytes = kept.map(|()| Bytes::Text(list.bytes));
                    if !self.send(&file, bytes, report)? {
                        stale.insert(list.path);
                        all_there = false;
                    }
                }
                _ => {}
            }
        }
        // The launcher would put these older edits on top of the new list.
        for path in pending.merged.iter().chain(&pending.outdated).filter(|_| all_there) {
            let kept = keep_old(&root, &self.old_lists, path, self.progress);
            self.remove(path, kept, report)?;
        }
        forget_oldest(&root)?;
        Ok(stale)
    }

    /// Removes the pictures that no list names any more. A stop before this is no harm: the next
    /// export finds them.
    fn remove_replaced(&mut self, stale: &BTreeSet<String>, report: &mut Report) -> Result<()> {
        for file in std::mem::take(&mut self.replaced) {
            self.progress.check()?;
            let target = &self.plan.target;
            let is_stale = |game: usize| {
                let listed = &self.plan.games[game].listed;
                target.lists.iter().any(|list| stale.contains(&write::place(target, list, listed)))
            };
            if file.game.is_some_and(is_stale) {
                continue;
            }
            match remove_older(&self.plan.request.root, &mut self.manifest, &file, self.progress) {
                Ok(older) => report.notes.extend(
                    older.map(|older| (older, format!("Replaced by {}.", base_name(&file.path)))),
                ),
                Err(error) => {
                    let reason = self.only_here(error)?;
                    report.failed.push(Item { title: None, path: Some(file.path), reason });
                }
            }
        }
        Ok(())
    }

    /// Launchers make these again. Until then they would hide the new games.
    fn remove_caches(&self, report: &mut Report) -> Result<()> {
        let games = self.plan.included().map(|game| &game.listed);
        let caches: BTreeSet<String> = games
            .flat_map(|game| {
                self.plan
                    .target
                    .delete
                    .iter()
                    .map(|path| write::place(&self.plan.target, path, game))
            })
            .collect();
        for path in caches {
            self.remove(&path, Ok(()), report)?;
        }
        Ok(())
    }

    /// Removes a file that would hide the new list, unless `ready` says that it must stay.
    fn remove(&self, path: &str, ready: Result<()>, report: &mut Report) -> Result<()> {
        if in_the_way(&self.plan.request.root, path).is_some() {
            return Ok(());
        }
        let removed = ready.and_then(|()| {
            let place = within(&self.plan.request.root, path)?;
            if place.is_file() { fs::remove_file(&place).at(place) } else { Ok(()) }
        });
        if let Err(error) = removed {
            let reason = self.only_here(error)?;
            report.failed.push(Item { title: None, path: Some(path.into()), reason });
        }
        Ok(())
    }
}

/// A medium as it will be copied.
struct Ready {
    bytes: Bytes,
    /// The real type of a picture.
    kind: Option<String>,
}

fn fit(
    plan: &Plan,
    index: usize,
    bytes: &Bytes,
    cache: &Path,
    progress: &dyn Progress,
) -> Result<Ready> {
    let (Source::Picture { kind, slot, .. }, Bytes::File { path, sha256 }) =
        (&plan.files[index].source, bytes)
    else {
        return Ok(Ready { bytes: bytes.clone(), kind: None });
    };
    Ok(match artwork::fit(path, sha256, *kind, &plan.target.media[*slot], cache)? {
        Fitted::Original { ext } => Ready { bytes: bytes.clone(), kind: Some(ext) },
        Fitted::Converted { path, ext, .. } => Ready {
            bytes: Bytes::File { sha256: hash::sha256(&path, progress)?, path },
            kind: Some(ext),
        },
    })
}

#[cfg(test)]
mod tests;
