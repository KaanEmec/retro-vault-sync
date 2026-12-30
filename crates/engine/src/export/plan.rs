//! Works out every file of an export. It reads the vault and the destination and writes to
//! neither.

use super::artwork;
use super::assign::{Assigner, Rivals};
use super::destination::size_on_drive;
use super::file_names::FileSystem;
use super::gather::{Draft, gather};
use super::layout::{base_name, split_type};
use super::lists::{self, List};
use super::manifest::Manifest;
use super::place::{self, Look, Notice, Settings};
use super::states::Destination;
use super::warnings::{Checker, Subject};
use super::{Blocker, Plan, PlannedFile, PlannedGame, Reason, Request, Source, State, What};
use crate::catalog::Catalog;
use crate::catalog::files::FileHash;
use crate::error::IoPath;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::arcade::{self, SetList};
use formats::model::{ExportGame, Field};
use formats::rules::{self, Target};
use formats::systems;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;

/// Fails when the destination can't take an export at all. Everything that the person can
/// change comes back as a [`Blocker`].
pub fn plan(vault: &Vault, request: Request, progress: &dyn Progress) -> Result<Plan> {
    let target = target(&request)?;
    let look = place::look(vault, &request, target)?;
    build(vault, request, target, look, progress)
}

fn target(request: &Request) -> Result<&'static Target> {
    rules::get(&request.target)
        .ok_or_else(|| Error::Invalid(format!("there are no rules for {:?}", request.target)))
}

pub(super) fn build(
    vault: &Vault,
    request: Request,
    target: &'static Target,
    look: Look,
    progress: &dyn Progress,
) -> Result<Plan> {
    let folders = systems::folders(&target.folders)
        .ok_or_else(|| Error::Invalid(format!("there is no folder table {:?}", target.folders)))?;
    let arcade = arcade_list(&request)?;
    let catalog = &vault.catalog;
    // One view, so that a change in the window can't end up half in the plan.
    let (mut drafts, losses, mut checker, hashes) = catalog.read(|| {
        let (drafts, losses) = gather(catalog, &request, target, folders, progress)?;
        let checker = Checker::new(catalog, target, arcade)?;
        let hashes = set_hashes(catalog, &checker, &drafts)?;
        Ok((drafts, losses, checker, hashes))
    })?;

    let mut notices = look.notices;
    follow_settings(&mut drafts, &request, target, &look.rules, &mut notices);
    let mut files = Vec::new();
    let mut assigner = Assigner::new(vault, target, &look.file_system, &look.rules);
    let lost_names = assigner.games(&mut drafts, &mut files)?;
    check(&mut checker, &drafts, &lost_names, &hashes);
    let (checks, system_files) = checker.finish();
    for copy in system_files {
        let file = assigner.copy(&copy.path, What::SystemFile, &copy.file);
        if assigner.take(&file, "A system file") {
            files.push(file);
        }
    }
    if drafts.iter().any(|draft| draft.game.excluded.is_none()) {
        files.extend(target.create.iter().map(|path| PlannedFile::new(path, What::Marker)));
    }
    let rivals = assigner.media(&mut drafts, &mut files);
    drop(assigner);
    files.extend(apart(&drafts));

    let mut games: Vec<PlannedGame> = drafts.into_iter().map(|draft| draft.game).collect();
    let manifest = Manifest::load(&request.root, &look.rules)?;
    let mut destination = Destination::new(&request.root, &look.rules, &manifest);
    judge(vault, &mut destination, &mut files, rivals, progress)?;
    for file in files.iter().filter(|file| file.what == What::Game && file.state == State::New) {
        if let Some(game) = file.game {
            games[game].is_new = true;
        }
    }

    let (losses, covers) = losses.finish();
    let mut plan = Plan {
        target,
        identity: look.identity,
        file_system: look.file_system,
        space: look.space,
        launcher_version: look.launcher_version,
        games,
        files,
        losses,
        covers,
        checks,
        notices,
        notes: Vec::new(),
        blockers: look.blockers,
        needed: 0,
        request,
    };
    progress.check()?;
    add_lists(&mut plan)?;
    if plan.included().next().is_none() {
        plan.blockers.push(Blocker::NothingChosen);
    }
    plan.needed = needed(&plan);
    if plan.needed > plan.space.free {
        let missing = plan.needed - plan.space.free;
        plan.blockers.push(Blocker::Space { missing });
    }
    Ok(plan)
}

/// Onion and TrimUI cards can keep a console's games and pictures anywhere. What a console shows
/// neither titles nor pictures of is said once.
fn follow_settings(
    drafts: &mut [Draft],
    request: &Request,
    target: &Target,
    rules: &[FileSystem],
    notices: &mut Vec<Notice>,
) {
    let mut known: HashMap<String, Settings> = HashMap::new();
    let (mut no_titles, mut own_pictures) = (BTreeSet::new(), BTreeSet::new());
    for draft in drafts.iter_mut().filter(|draft| draft.game.excluded.is_none()) {
        let listed = &mut draft.game.listed;
        let folder = listed.folder.clone();
        let find = || place::settings(&request.root, target, listed, rules, notices);
        let settings = known.entry(folder.clone()).or_insert_with(find);
        listed.moved = settings.moved.clone();
        let title = listed.fields.get(&Field::Title).filter(|title| !title.is_empty());
        if settings.no_titles
            && title.is_some_and(|title| title != split_type(base_name(&listed.entry)).0)
        {
            no_titles.insert(folder.clone());
        }
        if settings.own_pictures && !draft.choices.is_empty() {
            draft.choices.clear();
            own_pictures.insert(folder);
        }
    }
    notices.extend(no_titles.into_iter().map(|folder| Notice::NoTitles { folder }));
    notices.extend(own_pictures.into_iter().map(|folder| Notice::OwnPictures { folder }));
}

fn arcade_list(request: &Request) -> Result<Option<SetList>> {
    let Some(path) = &request.arcade_list else { return Ok(None) };
    let file = File::open(path).at(path)?;
    let list = SetList::read(BufReader::new(file));
    list.map(Some).map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))
}

/// What is inside the arcade archives, when there is a list to compare them with.
fn set_hashes(
    catalog: &Catalog,
    checker: &Checker,
    drafts: &[Draft],
) -> Result<HashMap<i64, Vec<FileHash>>> {
    if !checker.has_arcade_list() {
        return Ok(HashMap::new());
    }
    let sets = drafts.iter().filter(|draft| arcade::has_sets(&draft.game.system));
    let ids: Vec<i64> = sets.filter_map(|draft| Some(draft.entry_file()?.id)).collect();
    catalog.hashes(&ids)
}

fn check(
    checker: &mut Checker,
    drafts: &[Draft],
    lost_names: &[Vec<String>],
    hashes: &HashMap<i64, Vec<FileHash>>,
) {
    for draft in drafts.iter().filter(|draft| draft.game.excluded.is_none()) {
        if draft.game.needed || arcade::has_sets(&draft.game.system) {
            checker.add_set(&draft.game);
        }
    }
    for (draft, lost_names) in drafts.iter().zip(lost_names) {
        let game = &draft.game;
        match (&game.excluded, draft.folder) {
            _ if game.needed => {}
            (Some(Reason::NoConsole), _) => checker.no_console(game),
            (None, Some(folder)) => {
                let file = draft.entry_file();
                let starts_a_file = file.is_some() || draft.placed.playlist.is_some();
                let region = draft.region.as_str();
                let subject = Subject { game, folder, region, starts_a_file, lost_names };
                let hashes = file.and_then(|file| hashes.get(&file.id));
                checker.check(&subject, hashes.map_or(&[], Vec::as_slice));
            }
            _ => {}
        }
    }
}

/// Updates and add-ons stay in the vault, and the report names them.
fn apart(drafts: &[Draft]) -> Vec<PlannedFile> {
    let games = drafts.iter().enumerate().filter(|(_, draft)| draft.game.excluded.is_none());
    let files = games.flat_map(|(index, draft)| {
        draft.apart.iter().map(move |stored| PlannedFile {
            state: State::Excluded,
            size: stored.size,
            game: Some(index),
            reason: Some(Reason::InstalledSeparately),
            ..PlannedFile::new(super::layout::base_name(&stored.path), What::Game)
        })
    });
    files.collect()
}

fn judge(
    vault: &Vault,
    destination: &mut Destination,
    files: &mut [PlannedFile],
    rivals: Vec<Rivals>,
    progress: &dyn Progress,
) -> Result<()> {
    let total = files.len() as u64;
    for (done, file) in files.iter_mut().enumerate() {
        if done % 256 == 0 {
            progress.check()?;
            progress.report("comparing", done as u64, total, "");
        }
        if file.state != State::Excluded {
            destination.judge(file)?;
        }
    }
    for Rivals { file, mut paths } in rivals {
        let file = &mut files[file];
        // The person has to be asked about the picture that will really be replaced. To look
        // into every picture would take too long.
        if file.state == State::Conflicting
            && let Some(real) = real_path(vault, file)?.filter(|real| paths.contains(real))
        {
            let planned = std::mem::replace(&mut file.path, real);
            paths.push(planned.clone());
            file.planned_as = Some(planned);
            destination.judge(file)?;
        }
        destination.judge_rivals(file, &paths)?;
    }
    Ok(())
}

/// The path with the file type that the picture has inside.
fn real_path(vault: &Vault, file: &PlannedFile) -> Result<Option<String>> {
    let Source::Picture { path, .. } = &file.source else { return Ok(None) };
    let kind = artwork::type_inside(&vault.resolve(path)?);
    Ok(kind.map(|kind| format!("{}.{kind}", split_type(&file.path).0)))
}

/// Renders the lists as they will be. The writer does it again with what it really wrote.
fn add_lists(plan: &mut Plan) -> Result<()> {
    let games = present_games(plan, |_| true);
    let device = plan.request.root_on_device.as_deref();
    match lists::render(plan.target, &plan.request.root, device, &games)? {
        lists::Rendered::DeviceRoot(example) => {
            plan.blockers.push(Blocker::DeviceRoot { example });
        }
        lists::Rendered::Lists { lists, notes, pending } => {
            if !pending.is_empty() {
                plan.notices.push(Notice::UnsavedEdits { files: pending.len() });
            }
            let notes = notes.into_iter().map(|note| {
                let path = note.path.unwrap_or_default();
                (path.to_string_lossy().into_owned(), note.text)
            });
            plan.notes.extend(notes);
            plan.files.extend(lists.into_iter().map(planned_list));
        }
    }
    Ok(())
}

fn planned_list(list: List) -> PlannedFile {
    PlannedFile {
        state: list.state,
        reason: list.reason,
        old_size: list.old_size,
        size: list.bytes.len() as u64,
        source: Source::Bytes(list.bytes),
        ..PlannedFile::new(&list.path, What::List)
    }
}

/// Games that lack a file at the destination. `is_there` answers for each file that isn't
/// excluded, by its position in the plan.
pub(super) fn incomplete(plan: &Plan, is_there: impl Fn(usize) -> bool) -> HashSet<usize> {
    let absent = plan.files.iter().enumerate().filter(|(index, file)| {
        file.what == What::Game && file.state != State::Excluded && !is_there(*index)
    });
    let absent: Vec<&PlannedFile> = absent.map(|(_, file)| file).collect();
    let mut games: HashSet<usize> = absent.iter().filter_map(|file| file.game).collect();
    if !absent.is_empty() {
        let paths: HashSet<&str> = absent.iter().map(|file| file.path.as_str()).collect();
        let sharing = plan.games.iter().enumerate();
        let sharing = sharing.filter(|(_, g)| g.shared.iter().any(|p| paths.contains(p.as_str())));
        games.extend(sharing.map(|(index, _)| index));
    }
    games
}

/// What the lists say: games whose files are all there, with the artwork that is there.
pub(super) fn present_games(plan: &Plan, is_there: impl Fn(usize) -> bool) -> Vec<ExportGame> {
    let absent = incomplete(plan, &is_there);
    let mut media: HashMap<&str, &str> = HashMap::new();
    for (index, file) in plan.files.iter().enumerate() {
        if matches!(file.what, What::Media(_)) && file.state != State::Excluded && is_there(index) {
            media.insert(file.planned_as.as_deref().unwrap_or(&file.path), &file.path);
        }
    }
    let games =
        plan.games.iter().enumerate().filter(|(index, game)| {
            game.excluded.is_none() && !game.needed && !absent.contains(index)
        });
    let mut entries = lists::entries(games.map(|(_, game)| game));
    for entry in &mut entries {
        entry.media.retain_mut(|(_, path)| match media.get(path.as_str()) {
            Some(real) => {
                *path = real.to_string();
                true
            }
            None => false,
        });
    }
    entries
}

/// Room for the new files, and for one copy at a time while its older version is still there.
fn needed(plan: &Plan) -> u64 {
    let block = plan.space.block;
    let on_drive = |size| size_on_drive(size, block);
    let written = || plan.files.iter().filter(|file| plan.is_written(file));
    let added: u64 = written().map(|file| on_drive(file.size)).sum();
    let freed: u64 = written().map(|file| on_drive(file.old_size)).sum();
    let largest = written().filter(|file| file.old_size > 0).map(|file| on_drive(file.size)).max();
    // Older lists are kept beside the new ones.
    let lists = written().filter(|file| file.what == What::List);
    let kept: u64 = lists.map(|file| on_drive(file.old_size)).sum();
    added.saturating_sub(freed) + largest.unwrap_or(0) + kept
}

#[cfg(test)]
mod tests;
