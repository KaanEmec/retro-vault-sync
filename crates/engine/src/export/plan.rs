//! Works out every file of an export. It reads the vault and the destination and writes to
//! neither.

use super::apps::OtherApps;
use super::artwork;
use super::assign::{Assigner, Rivals};
use super::consoles;
use super::game_lists;
use super::gather::{Draft, gather};
use super::layout::split_type;
use super::lists::{self, List};
use super::place::{self, Look, Notice, name_rules};
use super::places::{OnDrive, common_rules};
use super::records::{Read, Records};
use super::states::Destination;
use super::update;
use super::warnings::{Checker, Subject};
use super::{Blocker, Plan, PlannedFile, PlannedGame, Reason, Request, Source, State, What};
use crate::catalog::Catalog;
use crate::catalog::files::FileHash;
use crate::drive::{drive_of, usual_block};
use crate::file_names::FileSystem;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, arcade_list};
use formats::arcade;
use formats::model::{ExportGame, MediaType};
use formats::paths::{file_name, parent};
use formats::rules::{self, Target};
use formats::systems;
use formats::versions;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// Fails when the destination can't take an export at all. Everything that the person can
/// change comes back as a [`Blocker`].
pub fn plan(vault: &Vault, request: Request, progress: &dyn Progress) -> Result<Plan> {
    let target = target(&request)?;
    let look = place::look(vault, &request, target)?;
    build(vault, request, look, progress)
}

/// Games and bytes of what the person chose, at once and without a look into the destination. Only
/// the plan knows what is there already and what has to stay behind.
pub fn total(catalog: &Catalog, request: &Request) -> Result<(u64, u64)> {
    let target = target(request)?;
    let folders = systems::folders(&target.folders);
    let mut systems: Vec<String> =
        catalog.totals()?.into_iter().map(|total| total.system).collect();
    systems.retain(|id| folders.is_some_and(|folders| folders.for_system(id).is_some()));
    let mut kinds = MediaType::ALL.to_vec();
    kinds.retain(|kind| {
        !request.without.contains(kind) && target.media.iter().any(|slot| slot.from.contains(kind))
    });
    let drive = drive_of(&request.root)?;
    let block = drive.space.map_or(usual_block(&drive.file_system, 0), |space| space.block);
    catalog.size_of(&request.scope, &systems, &kinds, block)
}

pub(super) fn target(request: &Request) -> Result<&'static Target> {
    rules::get(&request.target)
        .ok_or_else(|| Error::Invalid(format!("there are no rules for {:?}", request.target)))
}

pub(super) fn build(
    vault: &Vault,
    request: Request,
    look: Look,
    progress: &dyn Progress,
) -> Result<Plan> {
    let (others, mut read) = (OtherApps::default(), Read::default());
    let mut drafted = [draft(vault, request, look, &others, &mut read, progress)?];
    finish(vault, &mut drafted, progress)?;
    let [drafted] = drafted;
    Ok(drafted.plan)
}

/// A plan with its files and lists, before it is compared with what the app left there.
pub(super) struct Drafted {
    pub plan: Plan,
    records: Records,
    rules: Vec<Vec<FileSystem>>,
    /// Every game list of the vault.
    all_lists: game_lists::Names,
}

/// Plans the files and lists of one app. `others` are what the apps before it at the same
/// destination put there.
pub(super) fn draft(
    vault: &Vault,
    request: Request,
    look: Look,
    others: &OtherApps,
    read: &mut Read,
    progress: &dyn Progress,
) -> Result<Drafted> {
    update::check_card(vault, &request)?;
    let Look { target: followed, places, drives, .. } = look;
    let target: &Target = &followed;
    let folders = systems::folders(&target.folders)
        .ok_or_else(|| Error::Invalid(format!("there is no folder table {:?}", target.folders)))?;
    let arcade = request.arcade_list.as_deref().map(arcade_list::read).transpose()?;
    let (mut notices, blockers) = (look.notices, look.blockers);
    if target.keeps_only_games() {
        notices.insert(0, Notice::OnlyGames);
    }
    let rules: Vec<_> = drives.iter().map(|on| name_rules(&on.file_system, target)).collect();
    let common = common_rules(&rules);
    let catalog = &vault.catalog;
    // One view, so that a change in the window can't end up half in the plan.
    let (mut drafts, losses, mut checker, hashes, (all_lists, game_lists)) =
        catalog.read(|| {
            let (drafts, losses) = gather(catalog, &request, target, folders, &common, progress)?;
            let checker =
                Checker::new(catalog, target, arcade, request.emulators.consoles.clone())?;
            let hashes = set_hashes(catalog, &checker, &drafts)?;
            let game_lists = game_lists::read(catalog, &request.game_lists)?;
            Ok((drafts, losses, checker, hashes, game_lists))
        })?;

    if let Some(depth) = target.roms.max_depth {
        let games = drafts.iter().filter(|draft| draft.is_flattened).count();
        notices.extend((games > 0).then_some(Notice::Flattened { games, depth }));
    }
    let version = look.launcher_version.as_deref();
    consoles::settle(&mut drafts, &places, target, version, &common, &mut notices);
    let mut files = Vec::new();
    let mut assigner = Assigner::new(vault, target, (&places, &drives), &common, others);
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
    // The pictures are named after the titles, so these have to be final first.
    let included = drafts.iter_mut().filter(|draft| draft.game.excluded.is_none());
    let mut listed: Vec<&mut ExportGame> =
        included.filter(|draft| !draft.game.needed).map(|draft| &mut draft.game.listed).collect();
    versions::tell_apart(target, &mut listed);
    let titles = lists::settle_titles(target, &places, &request, &mut listed);
    let longer = listed.iter().filter(|game| game.plain_title.is_some()).count();
    notices.extend((longer > 0).then_some(Notice::LongerTitles { games: longer }));
    let rivals = assigner.media(&mut drafts, &mut files);
    drop(assigner);
    files.extend(apart(&drafts));

    let mut games: Vec<PlannedGame> = drafts.into_iter().map(|draft| draft.game).collect();
    name_games(vault.id(), &games, &mut files);
    let records = Records::load(&places, target, &rules, Some(read))?;
    let mut destination = Destination::new(&places, &rules, &records, progress);
    judge(vault, &mut destination, &mut files, rivals, progress)?;
    judge_renamed(&mut destination, &records, &games, &mut files)?;
    drop(destination);
    let renamed = records.games_under_other_names(&files);
    // An update offers to remove these files.
    let stays = renamed > 0 && request.update.is_none();
    notices.extend(stays.then_some(Notice::OtherNames { games: renamed }));
    for file in files.iter().filter(|file| file.what == What::Game && file.state == State::New) {
        if let Some(game) = file.game {
            games[game].is_new = true;
        }
    }

    let marked = match records.token() {
        Some(token) => catalog.with_token(token)?,
        None => None,
    };
    let drive = &drives[0].identity.volume;
    let is_copy = marked.is_some_and(|found| !found.is_at(&request.root, drive));

    let (losses, covers) = losses.finish();
    let mut plan = Plan {
        target: followed,
        places,
        drives,
        launcher_version: look.launcher_version,
        games,
        files,
        losses,
        covers,
        checks,
        notices,
        notes: Vec::new(),
        changed_choices: Vec::new(),
        blockers,
        request,
        gone: Vec::new(),
        gone_apps: Vec::new(),
        added: Vec::new(),
        changed: Vec::new(),
        game_lists,
        kept_in_lists: HashMap::new(),
        switch: None,
        unnoted: 0,
        is_copy,
    };
    let titles = titles.into_iter().map(|note| {
        let path = note.path.unwrap_or_default();
        (plan.places.shown(&path.to_string_lossy()), note.text)
    });
    plan.notes.extend(titles);
    let chosen = plan.included().count();
    if let Some(most) = plan.target.most_games.filter(|most| chosen > *most) {
        plan.notices.push(Notice::ManyGames { games: chosen, most });
    }
    progress.check()?;
    add_lists(&mut plan, &records, &rules, progress)?;
    Ok(Drafted { plan, records, rules, all_lists })
}

/// Compares the plans of the apps at one destination with what the app left there, and adds the
/// person's game lists.
pub(super) fn finish(
    vault: &Vault,
    drafted: &mut [Drafted],
    progress: &dyn Progress,
) -> Result<()> {
    let mut all =
        update::AllPlans::of(vault, &drafted.iter().map(|one| &one.plan).collect::<Vec<_>>());
    for at in 0..drafted.len() {
        let (before, rest) = drafted.split_at_mut(at);
        let (one, after) = rest.split_first_mut().expect("a plan at each position");
        let others: Vec<&Plan> = before.iter().chain(after.iter()).map(|one| &one.plan).collect();
        update::compare(vault, &mut one.plan, &one.records, &others, &mut all, progress)?;
    }
    // An update removes these, so no list may name them.
    let all = drafted.iter().flat_map(|one| &one.plan.gone);
    let removed: HashSet<i64> = all.filter(|game| game.remove).map(|game| game.release).collect();
    for Drafted { plan, records, rules, all_lists } in drafted.iter_mut() {
        game_lists::add(vault, plan, records, rules, all_lists, &removed, progress)?;
        let identical = plan.files.iter().filter(|file| file.state == State::Identical);
        let unnoted = identical.filter_map(|file| records.newest(&file.path));
        plan.unnoted = unnoted.filter(|entry| !records.serves(entry)).count();
        plan.notices.extend(consoles::elsewhere(plan));
        // A game list alone can name games that an earlier export left there. One that would
        // name none is nothing to export.
        let names_games = |file: &PlannedFile| {
            let list = plan.game_lists.iter().find(|list| list.path.as_ref() == Some(&file.path));
            file.what == What::GameList
                && matches!(file.state, State::New | State::Updated | State::Identical)
                && list.is_some_and(|list| list.entries > 0)
        };
        if plan.included().next().is_none() && !plan.files.iter().any(names_games) {
            plan.blockers.push(Blocker::NothingChosen);
        }
    }
    for (at, blocker) in full_drives(&drafted.iter().map(|one| &one.plan).collect::<Vec<_>>()) {
        drafted[at].plan.blockers.push(blocker);
    }
    Ok(())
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
    let shown = drafts.iter().filter(|draft| draft.game.excluded.is_none() && !draft.game.needed);
    checker.same_names(shown.map(|draft| (&draft.game, &draft.choices[..])));
    for (draft, lost_names) in drafts.iter().zip(lost_names) {
        let game = &draft.game;
        match (&game.excluded, draft.folder) {
            _ if game.needed => {}
            (Some(Reason::NoConsole), _) => checker.no_console(game),
            (Some(Reason::NotSetUp), _) => checker.not_set_up(game),
            (Some(Reason::Hidden { why }), _) => checker.hidden(game, why),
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

/// Notes which games each file is for, so that the record can tell them from other games later.
pub(super) fn name_games(vault: &str, games: &[PlannedGame], files: &mut [PlannedFile]) {
    let mut sharing: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, game) in games.iter().enumerate() {
        game.shared.iter().for_each(|path| sharing.entry(path).or_default().push(index));
    }
    for file in files {
        let others = sharing.get(file.path.as_str()).into_iter().flatten().copied();
        let names = file.game.into_iter().chain(others).map(|index| {
            let PlannedGame { release, added_at, .. } = &games[index];
            format!("{vault}/{release}/{added_at}")
        });
        file.games = names.collect::<Vec<_>>().join(" ");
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
            ..PlannedFile::new(file_name(&stored.path), What::Game)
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
    for Rivals { file, mut paths, copies } in rivals {
        let file = &mut files[file];
        destination.judge_copies(file, &copies)?;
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

/// Pictures that have the title of their game in the name get another one with the title. The app
/// takes the older one away.
fn judge_renamed(
    destination: &mut Destination,
    records: &Records,
    games: &[PlannedGame],
    files: &mut [PlannedFile],
) -> Result<()> {
    let mut older: HashMap<(String, String), Vec<&str>> = HashMap::new();
    let key = |path: &str, games: &str| (parent(path).to_string(), games.to_string());
    let is_named = |file: &PlannedFile| {
        matches!(file.what, What::Media(_))
            && file.game.is_some_and(|game| games[game].listed.picture_name.is_some())
    };
    if !files.iter().any(is_named) {
        return Ok(());
    }
    let paths = files.iter().flat_map(|file| file.planned_as.iter().chain([&file.path]));
    let planned: HashSet<String> = paths.map(|path| path.to_lowercase()).collect();
    for entry in records.of_exports() {
        if !planned.contains(&entry.path.to_lowercase()) {
            older.entry(key(&entry.path, &entry.games)).or_default().push(&entry.path);
        }
    }
    for file in files.iter_mut().filter(|file| is_named(file)) {
        for path in older.get(&key(&file.path, &file.games)).into_iter().flatten() {
            destination.judge_renamed(file, path)?;
        }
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
fn add_lists(
    plan: &mut Plan,
    records: &Records,
    rules: &[Vec<FileSystem>],
    progress: &dyn Progress,
) -> Result<()> {
    let games = present_games(plan, |index| !plan.files[index].is_blocked());
    match lists::render(&plan.target, &plan.places, &plan.request, &games, &plan.files)? {
        lists::Rendered::DeviceRoot(example, why) => {
            plan.blockers.push(Blocker::DeviceRoot { example, why });
        }
        lists::Rendered::LaunchCommand(example, why) => {
            plan.blockers.push(Blocker::LaunchCommand { example, why });
        }
        lists::Rendered::Lists {
            lists, notes, pending, hidden, replaced, changed_choices, ..
        } => {
            plan.changed_choices = changed_choices;
            let mut destination = Destination::new(&plan.places, rules, records, progress);
            let media =
                plan.files.iter().enumerate().filter(|(_, f)| matches!(f.what, What::Media(_)));
            let by_path: HashMap<String, usize> = media
                .map(|(index, file)| {
                    (file.planned_as.as_ref().unwrap_or(&file.path).clone(), index)
                })
                .collect();
            for (ours, theirs) in replaced {
                if let Some(index) = by_path.get(&ours) {
                    destination.judge_named(&mut plan.files[*index], &theirs)?;
                }
            }
            if !pending.merged.is_empty() {
                plan.notices.push(Notice::UnsavedEdits { files: pending.merged.len() });
            }
            plan.notices.extend(hidden_lists(hidden));
            // Before the export, because the person can still choose another place.
            let (moved, notes): (Vec<_>, Vec<_>) =
                notes.into_iter().partition(|note| note.code == "other-folder");
            let moved = moved.into_iter().map(|note| Notice::OtherFolder { text: note.text });
            plan.notices.extend(moved);
            let notes = notes.into_iter().map(|note| {
                let path = note.path.unwrap_or_default();
                (plan.places.shown(&path.to_string_lossy()), note.text)
            });
            plan.notes.extend(notes);
            plan.files.extend(lists.into_iter().map(planned_list));
        }
    }
    Ok(())
}

/// One notice for all consoles with their old lists below the same folder.
fn hidden_lists(hidden: Vec<(String, PathBuf)>) -> impl Iterator<Item = Notice> {
    let mut places: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (folder, list) in hidden {
        // `gamelists/gba/gamelist.xml`
        let place = list.ancestors().nth(2).unwrap_or(&list).display().to_string();
        places.entry(place).or_default().push(folder);
    }
    places.into_iter().map(|(place, folders)| Notice::HiddenLists { folders, place })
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

/// The drives without enough room, each with the position of the first plan on it. Two places
/// on one drive share what is free there, and so do the apps at one destination.
fn full_drives(plans: &[&Plan]) -> Vec<(usize, Blocker)> {
    let mut drives: Vec<(usize, &OnDrive, u64)> = Vec::new();
    for (at, plan) in plans.iter().enumerate() {
        for first in plan.first_on_drive() {
            let on = &plan.drives[first];
            let need = needed(plan, |file| plan.drive(file) == first);
            let volume = &on.identity.volume;
            match drives.iter_mut().find(|(_, known, _)| known.identity.volume == *volume) {
                Some((_, _, all)) => *all += need,
                None => drives.push((at, on, need)),
            }
        }
    }
    let full = drives.into_iter().filter_map(|(at, on, need)| {
        let missing = need.checked_sub(on.space.free).filter(|missing| *missing > 0)?;
        let folder = (plans[at].drives.len() > 1).then(|| on.identity.path.clone());
        Some((at, Blocker::Space { missing, folder }))
    });
    full.collect()
}

/// Room for the new files, and for one copy at a time while its older version is still there.
pub(super) fn needed(plan: &Plan, is_here: impl Fn(&PlannedFile) -> bool) -> u64 {
    let written = || plan.files.iter().filter(|file| plan.is_written(file) && is_here(file));
    let new = |file: &PlannedFile| plan.on_drive(file, file.size);
    let old = |file: &PlannedFile| plan.on_drive(file, file.old_size);
    let added: u64 = written().map(new).sum();
    // An older picture of another type goes only at the end.
    let freed: u64 = written().filter(|file| file.replaces.is_none()).map(old).sum();
    let largest = written().filter(|file| file.old_size > 0).map(new).max();
    // Older lists are kept beside the new ones.
    let kept: u64 = written().filter(|file| file.what == What::List).map(old).sum();
    added.saturating_sub(freed) + largest.unwrap_or(0) + kept
}

#[cfg(test)]
mod tests;
