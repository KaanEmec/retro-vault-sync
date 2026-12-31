//! Carries out a plan. A file arrives complete or not at all, and lists come last, so that no
//! list ever names a file that isn't there.

use super::artwork::{self, Fitted};
use super::game_lists::{lists_there, members, switch, switch_file};
use super::journal::{self, Stored, ready};
use super::layout::split_type;
use super::manifest::{Header, Owner, header};
use super::plan::{incomplete, plan, present_games};
use super::records::Records;
use super::report::{Item, Report};
use super::states::Destination;
use super::transfer::{Bytes, forget_oldest, keep_old, put, remove_older, settle};
use super::{
    Answer, KEPT, Plan, PlannedFile, Reason, Source, State, Switch, What, emulators, first_of,
    lists, place,
};
use crate::catalog::operations::OperationState;
use crate::drive::{check_closed, check_same};
use crate::error::IoPath;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, arcade_list, hash};
use formats::paths::{file_name, parent};
use formats::write;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Pictures that are fitted before they are copied.
const AT_ONCE: usize = 64;

/// Does the work of an export that [`begin`] gave a number.
///
/// An error means that the export stopped. It can [`resume`] or be [`discard`]ed. A single
/// file that fails doesn't stop it and is named in the report.
///
/// [`begin`]: super::journal::begin
/// [`discard`]: super::journal::discard
pub fn run(vault: &Vault, plan: Plan, operation: i64, progress: &dyn Progress) -> Result<Report> {
    let stored = journal::open(vault, operation, &[OperationState::Running])?;
    work(vault, plan, (operation, stored), false, progress)
}

/// Continues at the same destination. Files that arrived are recognised and not sent again.
pub fn resume(vault: &Vault, operation: i64, progress: &dyn Progress) -> Result<Report> {
    journal::check_earlier(vault, operation)?;
    let mut stored = journal::open(vault, operation, &journal::UNFINISHED)?;
    stored.check_same()?;
    // It only served the warnings, and those were answered.
    stored.request.arcade_list.take_if(|list| arcade_list::read(list).is_err());
    let plan = plan(vault, stored.request.clone(), progress)?;
    ready(vault, &plan)?;
    work(vault, plan, (operation, stored), true, progress)
}

fn work(
    vault: &Vault,
    plan: Plan,
    (operation, mut stored): (i64, Stored),
    again: bool,
    progress: &dyn Progress,
) -> Result<Report> {
    let mut report = Report::new(&plan);
    vault.catalog.set_operation(operation, OperationState::Running, &report)?;
    if plan.is_up_to_date() && !again {
        // Nothing is written, so the card keeps the token that it has, and remembering this export
        // takes that one.
        stored.token = match header(&plan.request.root) {
            Header::Written { token, .. } => token,
            _ => None,
        };
        vault.catalog.set_plan(operation, &stored)?;
        vault.catalog.set_operation(operation, OperationState::Done, &report)?;
        noted(vault, operation, &stored, again)?;
        return Ok(report);
    }
    let mut replaced = BTreeSet::new();
    let mut written = None;
    let result = Writer::new(vault, plan, &stored, again, progress).and_then(|mut writer| {
        let result = writer.run(&mut report);
        (replaced, written) = (writer.given_up, writer.emulators);
        result
    });
    let chosen = &stored.request.emulators;
    let new = |written: &BTreeMap<_, _>| *written != chosen.written || !chosen.replace.is_empty();
    if let Some(written) = written.filter(new) {
        // Also for remembering this export later.
        let chosen = &mut stored.request.emulators;
        (chosen.written, chosen.replace) = (written, BTreeSet::new());
        vault.catalog.set_plan(operation, &stored)?;
        let token = stored.token.as_deref().unwrap_or_default();
        emulators::remember(&vault.catalog, token, &stored.request)?;
    }
    if !replaced.is_empty() {
        // A yes counts once, whatever the person puts there before the export continues.
        stored.request.answers.retain(|_, answer| match answer {
            Answer::Replace { shown } => !replaced.contains(&shown.path),
            Answer::Keep => true,
        });
        vault.catalog.set_plan(operation, &stored)?;
    }
    let state = match &result {
        Ok(()) if report.failed.is_empty() => OperationState::Done,
        Ok(()) => OperationState::Partial,
        Err(_) => OperationState::Interrupted,
    };
    vault.catalog.set_operation(operation, state, &report)?;
    noted(vault, operation, &stored, again)?;
    result.map(|()| report)
}

/// An update came to its end: the games that the person ticked in its review go there next time,
/// too (D-116), also when a file failed. What it chose waits no longer once no file failed. With
/// several apps, each app of the same start has to be there. One that goes on `again` by itself
/// can't take what the others wrote, such as a playlist, so then the games go on waiting for the
/// next update. After a later update the older one says nothing about the destination any more.
fn noted(vault: &Vault, operation: i64, stored: &Stored, again: bool) -> Result<()> {
    let Some(update) = &stored.request.update else { return Ok(()) };
    let states = vault.catalog.states_begun_with(operation, &stored.earlier)?;
    let ended = |state: &_| matches!(state, OperationState::Done | OperationState::Partial);
    if !states.iter().all(ended) || vault.catalog.has_later_update(operation, update.destination)? {
        return Ok(());
    }
    let is_apart = again && states.len() > 1;
    vault.catalog.batch(|| {
        if let Some(choice) = stored.choice.clone() {
            vault.catalog.keep_choice(update.destination, choice)?;
        }
        if is_apart || states.contains(&OperationState::Partial) {
            return Ok(());
        }
        vault.catalog.note_exported(update.destination, &stored.request.scope)
    })
}

struct Writer<'a> {
    vault: &'a Vault,
    plan: Plan,
    progress: &'a dyn Progress,
    records: Records,
    kept_in: String,
    /// By position in the plan.
    there: Vec<bool>,
    /// New pictures whose older version still has to go.
    replaced: Vec<PlannedFile>,
    /// Paths of the files that someone else had put there and that a yes replaced.
    given_up: BTreeSet<String>,
    /// Files in another place that a yes gave up. That counts once the lists name ours instead.
    given_up_in_lists: Vec<String>,
    /// Folders with new names in them.
    folders: BTreeSet<PathBuf>,
    /// The emulator choices at the destination, once the lists were written.
    emulators: Option<BTreeMap<String, String>>,
    done: u64,
    total: u64,
}

impl<'a> Writer<'a> {
    fn new(
        vault: &'a Vault,
        plan: Plan,
        stored: &Stored,
        again: bool,
        progress: &'a dyn Progress,
    ) -> Result<Self> {
        let rules = plan.drives.iter().map(|on| place::name_rules(&on.file_system, &plan.target));
        let rules: Vec<_> = rules.collect();
        let mut records = Records::load(&plan.places, &plan.target, &rules, None)?;
        let before = records.token().map(String::from);
        let token = stored.token.as_deref();
        // A remembered destination goes on being the card at its place. The vault notes
        // the token first: a stop before the card has it leaves the card one behind, and then the
        // person is asked, so no clone is ever taken for the card by itself.
        if let (Some(before), Some(token)) = (before, token) {
            let place = (&*plan.request.root, &*stored.identity.volume);
            vault.catalog.pass_token(&before, token, place)?;
        }
        // The files that are there already are this app's, too. Opening the record saves that, so
        // a stop from here on can't let another app take them away.
        let identical = plan.files.iter().filter(|file| file.state == State::Identical);
        identical.for_each(|file| records.note_app(&file.path));
        records.open(vault.id(), token)?;
        let is_there = |file: &PlannedFile| match file.state {
            State::Excluded => false,
            // Someone's file can stand under another type, or in a folder that can't be read.
            // Or a folder has the name. When the person was shown a file in another place,
            // the lists go on naming that one.
            State::Conflicting => {
                file.shown.as_ref().is_none_or(|shown| shown.path == file.path)
                    && plan.places.join(&file.path).is_file()
            }
            _ => true,
        };
        // The stop may have come before the drive kept the names of the files that arrived.
        let named = plan.files.iter().filter(|file| again || plan.is_written(file));
        let mut folders = BTreeSet::new();
        for file in named {
            let place = plan.places.join(&file.path);
            let root = plan.places.of(&file.path).0;
            let above = place.ancestors().skip(1).take_while(|folder| folder.starts_with(root));
            // Those above a known folder are known, too.
            above.map(Path::to_path_buf).find(|folder| !folders.insert(folder.clone()));
        }
        Ok(Writer {
            kept_in: stored.kept_in.clone(),
            there: plan.files.iter().map(is_there).collect(),
            replaced: Vec::new(),
            given_up: BTreeSet::new(),
            given_up_in_lists: Vec::new(),
            folders,
            emulators: None,
            total: plan.size(|file| plan.is_written(file)),
            done: 0,
            vault,
            plan,
            progress,
            records,
        })
    }

    fn run(&mut self, report: &mut Report) -> Result<()> {
        (report.files_written, report.files_updated) = (0, 0);
        let of_kind = |plan: &Plan, wanted: fn(What) -> bool| -> Vec<usize> {
            let files = plan.files.iter().enumerate();
            files.filter(|(_, f)| wanted(f.what) && plan.is_written(f)).map(|(i, _)| i).collect()
        };
        let early = |what| !matches!(what, What::Media(_) | What::List | What::GameList);
        for index in of_kind(&self.plan, early) {
            let bytes = self.bytes(&self.plan.files[index].source);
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
        settle(&self.folders, &self.records)?;
        let stale = self.lists(report)?;
        self.game_lists(report)?;
        self.given_up.extend(std::mem::take(&mut self.given_up_in_lists));
        settle(&self.folders, &self.records)?;
        if !self.replaced.is_empty() {
            self.remove_replaced(&stale, report)?;
            settle(&self.folders, &self.records)?;
        }
        self.remove_gone(report)?;

        let absent = incomplete(&self.plan, |index| self.there[index]);
        let games = self.plan.games.iter().enumerate().filter(|(index, game)| {
            game.excluded.is_none() && !game.needed && !absent.contains(index)
        });
        (report.games, report.games_added) =
            games.fold((0, 0), |(all, new), (_, game)| (all + 1, new + usize::from(game.is_new)));
        self.records.save(self.vault.id())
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
            || self.plan.places.within(&file.path).is_ok_and(|place| place.is_file());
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
        let places = &self.plan.places;
        let sent = bytes.and_then(|bytes| {
            // A pulled card leaves its empty mount point, and nothing belongs there.
            if !places.join(parent(&file.path)).is_dir() {
                check_same(&self.plan.drives[places.split(&file.path).0].identity)?;
            }
            let checking = || self.progress.report("checking", self.done, self.total, &file.path);
            put(places, &mut self.records, file, &bytes, self.progress, &checking)
        });
        self.done += file.size;
        let reason = match sent {
            Ok(None) => {
                match file.state {
                    State::New => report.files_written += 1,
                    _ => report.files_updated += 1,
                }
                if let (State::Conflicting, Some(shown)) = (file.state, &file.shown) {
                    if shown.path == file.path {
                        self.given_up.insert(shown.path.clone());
                    } else {
                        self.given_up_in_lists.push(shown.path.clone());
                    }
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
        report.failed.push(Item { title, path: Some(self.plan.places.shown(&file.path)), reason });
        Ok(false)
    }

    /// The reason to go on without one file, or the error when nothing more can be written.
    fn only_here(&self, error: Error) -> Result<Reason> {
        self.plan.check_same()?;
        self.vault.check_present()?;
        let is_full = matches!(&error, Error::Io { source, .. }
            if source.kind() == ErrorKind::StorageFull);
        if is_full || matches!(error, Error::Cancelled) {
            return Err(error);
        }
        Ok(Reason::Failed { why: error.to_string() })
    }

    fn bytes(&self, source: &Source) -> Result<Bytes> {
        Ok(match source {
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
            match self.bytes(&self.plan.files[index].source) {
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
        let places = self.plan.places.clone();
        let games = present_games(&self.plan, |index| self.there[index]);
        // Somebody can have opened the launcher since the export began. It would write its own
        // lists over ours when it closes.
        check_closed(&self.plan.target.close)?;
        let rendered = lists::render(
            &self.plan.target,
            &places,
            &self.plan.request,
            &games,
            &self.plan.files,
        )?;
        let lists::Rendered::Lists { lists, pending, emulators, .. } = rendered else {
            return Err(Error::Refused("the lists need an answer that the plan asked for".into()));
        };
        let shown: BTreeSet<_> = lists.iter().map(|list| Some(places.shown(&list.path))).collect();
        report.skipped.retain(|item| !shown.contains(&item.path));
        let mut stale = BTreeSet::new();
        let mut all_there = true;
        let mut written = BTreeSet::new();
        // Large lists take a while to make.
        self.progress.check()?;
        check_closed(&self.plan.target.close)?;
        for list in lists {
            let mut file = PlannedFile::new(&list.path, What::List);
            (file.state, file.size) = (list.state, list.bytes.len() as u64);
            match list.state {
                State::Excluded => {
                    stale.insert(list.path.clone());
                    let reason = list.reason.unwrap_or(Reason::UnreadableList);
                    let path = Some(places.shown(&list.path));
                    report.skipped.push(Item { title: None, path, reason });
                }
                State::New | State::Updated => {
                    let kept = match list.state {
                        State::Updated => self.keep_old(&list.path),
                        _ => Ok(()),
                    };
                    let bytes = kept.map(|()| Bytes::Text(list.bytes));
                    if self.send(&file, bytes, report)? {
                        written.insert(list.path);
                    } else {
                        stale.insert(list.path);
                        all_there = false;
                    }
                }
                State::Identical => {
                    self.records.note_app(&list.path);
                    written.insert(list.path);
                }
                State::Conflicting => {}
            }
        }
        // A file that stays as it was keeps the values of the last export.
        let earlier = &self.plan.request.emulators.written;
        let emulators = (&emulators.0, &emulators.1);
        self.emulators = Some(write::written_after(emulators, earlier, |p| written.contains(p)));
        // The launcher would put these older edits on top of the new list.
        for path in pending.merged.iter().chain(&pending.outdated).filter(|_| all_there) {
            let kept = self.keep_old(path);
            self.remove(path, kept, report)?;
        }
        places.folders().try_for_each(|folder| forget_oldest(folder, &self.kept_in))?;
        Ok(stale)
    }

    /// The person's lists with exactly the games that arrived, and the launcher's settings that
    /// show them after a yes of their own.
    fn game_lists(&mut self, report: &mut Report) -> Result<()> {
        if self.plan.game_lists.is_empty() {
            return Ok(());
        }
        let members = members(&self.plan, |index| self.there[index]);
        let lists: Vec<_> = members.into_iter().map(|(_, list)| list).collect();
        let root = self.plan.request.root_on_device.as_deref();
        let rendered = write::render_game_lists(&self.plan.target, root, &lists);
        let rendered = rendered.map_err(|error| Error::Refused(error.to_string()))?;
        let rules: Vec<_> = (self.plan.drives.iter())
            .map(|on| place::name_rules(&on.file_system, &self.plan.target))
            .collect();
        let mut files = Vec::new();
        let mut destination =
            Destination::new(&self.plan.places, &rules, &self.records, self.progress);
        for write::ListFile { path, bytes, .. } in rendered {
            let planned = self.plan.files.iter().find(|file| file.path == path);
            // A console's list of the same name went first.
            let Some(planned) = planned.filter(|file| file.what == What::GameList) else {
                continue;
            };
            let (size, source) = (bytes.len() as u64, Source::Bytes(bytes));
            let mut file =
                PlannedFile { size, source, reason: None, shown: None, ..planned.clone() };
            destination.judge_list(&mut file)?;
            files.push(file);
        }
        drop(destination);
        let mut ours = Vec::new();
        for file in files {
            if file.state == State::Identical {
                self.records.note_app(&file.path);
                ours.push(file);
            } else if self.plan.is_written(&file) {
                let kept = match file.state {
                    State::New => Ok(()),
                    _ => self.keep_old(&file.path),
                };
                let bytes = kept.and_then(|()| self.bytes(&file.source));
                if self.send(&file, bytes, report)? {
                    ours.push(file);
                }
            }
        }
        if !self.plan.request.switch_on_lists {
            return Ok(());
        }
        let names = lists_there(&self.plan, |file| ours.iter().any(|our| our.path == file.path));
        let Some(Switch { path, names, .. }) =
            switch(&self.plan.target, &self.plan.places, &names)?
        else {
            return Ok(());
        };
        if let Some(file) = switch_file(&self.plan.places, &path, &names)? {
            let bytes = self.keep_old(&path).and_then(|()| self.bytes(&file.source));
            self.send(&file, bytes, report)?;
        }
        Ok(())
    }

    /// In the place that the list lies in.
    fn keep_old(&self, path: &str) -> Result<()> {
        let (folder, path) = self.plan.places.of(path);
        keep_old(folder, &self.kept_in, path, self.progress)
    }

    /// Removes the pictures that no list names any more. A stop before this is no harm: the next
    /// export finds them.
    fn remove_replaced(&mut self, stale: &BTreeSet<String>, report: &mut Report) -> Result<()> {
        let mut moved = Vec::new();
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
            let (places, kept_in) = (&self.plan.places, &self.kept_in);
            match remove_older(places, &mut self.records, &file, kept_in, self.progress) {
                Ok(older) => {
                    let text = format!("Replaced by {}.", file_name(&file.path));
                    report.notes.extend(older.map(|older| (places.shown(&older), text)));
                    moved.extend(file.old_copies.iter().map(|copy| places.shown(copy)));
                }
                Err(error) => {
                    let reason = self.only_here(error)?;
                    let path = Some(self.plan.places.shown(&file.path));
                    report.failed.push(Item { title: None, path, reason });
                }
            }
        }
        let text = format!("Moved to {KEPT}. The device would show it instead of new pictures.");
        report.notes.extend(first_of(&moved.iter().collect::<Vec<_>>()).map(|name| (name, text)));
        Ok(())
    }

    /// Removes the files of games that are no longer chosen, after the person said yes. A file
    /// that someone changed since the plan stays.
    fn remove_gone(&mut self, report: &mut Report) -> Result<()> {
        let removed: Vec<String> = self.plan.removed().into_iter().map(String::from).collect();
        let title = |plan: &Plan, path: &str| {
            let game = plan.gone.iter().find(|game| game.files.iter().any(|file| file == path));
            game.map(|game| game.title.clone())
        };
        let mut done = HashSet::new();
        for path in removed {
            self.progress.check()?;
            let shown = Some(self.plan.places.shown(&path));
            match self.remove_ours(&path) {
                Ok(true) => _ = done.insert(path),
                Ok(false) => {
                    let reason = Reason::ChangedThere;
                    report.skipped.push(Item {
                        title: title(&self.plan, &path),
                        path: shown,
                        reason,
                    });
                }
                Err(error) => {
                    let reason = self.only_here(error)?;
                    report.failed.push(Item {
                        title: title(&self.plan, &path),
                        path: shown,
                        reason,
                    });
                }
            }
        }
        for app in self.plan.gone_apps.iter().filter(|app| app.remove) {
            if let Some(path) = app.files.iter().find(|path| done.contains(*path)) {
                let text = format!(
                    "{} is no longer at the destination, so its files were removed.",
                    app.name
                );
                report.notes.push((self.plan.places.shown(path), text));
            }
            for path in &app.changed {
                let path = Some(self.plan.places.shown(path));
                report.skipped.push(Item { title: None, path, reason: Reason::ChangedThere });
            }
        }
        for game in self.plan.gone.iter().filter(|game| game.remove) {
            if let Some(path) = game.files.iter().find(|path| done.contains(*path)) {
                let text =
                    format!("{} is no longer chosen, so its files were removed.", game.title);
                report.notes.push((self.plan.places.shown(path), text));
            }
            for path in &game.changed {
                let (title, path) = (Some(game.title.clone()), Some(self.plan.places.shown(path)));
                report.skipped.push(Item { title, path, reason: Reason::ChangedThere });
            }
        }
        Ok(())
    }

    /// Whether the app's file is gone now. One that someone changed stays, and so does one whose
    /// line in the record is for a game that stays.
    fn remove_ours(&mut self, path: &str) -> Result<bool> {
        let (at, below) = self.plan.places.split(path);
        let place = self.plan.places.within(path)?;
        match fs::metadata(&place) {
            Ok(found) if found.is_file() => {
                let manifest = &self.records.own()[at];
                // Where case doesn't count, the line can be that of a chosen game's new file.
                match manifest.owner(below, &place, &found, self.progress)? {
                    Owner::App(entry) if self.plan.may_remove(entry) => {}
                    _ => return Ok(false),
                }
                fs::remove_file(&place).at(&place)?;
            }
            Ok(_) => return Ok(false),
            // A stop came after it went.
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).at(place),
        }
        self.records.forget(path);
        Ok(true)
    }

    /// Launchers make these again. Until then they would hide the new games.
    fn remove_caches(&self, report: &mut Report) -> Result<()> {
        let target = &self.plan.target;
        let games = self.plan.included().map(|game| &game.listed);
        let caches: BTreeSet<String> = games
            .flat_map(|game| target.delete.iter().map(|path| write::place(target, path, game)))
            .collect();
        let mut removed = Vec::new();
        for path in caches {
            if self.remove(&path, Ok(()), report)? {
                removed.push(self.plan.places.shown(&path));
            }
        }
        if let Some(name) = first_of(&removed.iter().collect::<Vec<_>>()) {
            let text = "Removed, or the menu would hide new games. The launcher makes it again.";
            report.notes.push((name, text.into()));
        }
        Ok(())
    }

    /// Removes a file that would hide the new list, unless `ready` says that it must stay.
    /// Answers whether one was there and is gone.
    fn remove(&self, path: &str, ready: Result<()>, report: &mut Report) -> Result<bool> {
        if self.plan.places.in_the_way(path).is_some() {
            return Ok(false);
        }
        let removed = ready.and_then(|()| {
            let place = self.plan.places.within(path)?;
            if place.is_file() {
                fs::remove_file(&place).at(place)?;
                return Ok(true);
            }
            Ok(false)
        });
        removed.or_else(|error| {
            let reason = self.only_here(error)?;
            let path = Some(self.plan.places.shown(path));
            report.failed.push(Item { title: None, path, reason });
            Ok(false)
        })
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
