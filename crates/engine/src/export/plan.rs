//! Works out every file of an export. It reads the vault and the destination and writes to
//! neither.

use super::artwork;
use super::assign::{Assigner, Rivals};
use super::consoles;
use super::gather::{Draft, gather};
use super::layout::split_type;
use super::lists::{self, List};
use super::place::{self, Look, Notice, name_rules};
use super::places::{Places, common_rules};
use super::records::Records;
use super::states::Destination;
use super::warnings::{Checker, Subject};
use super::{
    Blocker, Missing, Plan, PlannedFile, PlannedGame, PlannedList, Reason, Request, Source, State,
    Switch, What,
};
use crate::catalog::Catalog;
use crate::catalog::files::FileHash;
use crate::drive::{drive_of, usual_block};
use crate::file_names::{FileSystem, holds};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result, arcade_list};
use formats::arcade;
use formats::model::{ExportGame, MediaType};
use formats::paths::file_name;
use formats::rules::{self, Target};
use formats::systems;
use formats::write::{self, GameList, WriteError, list_place};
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

fn target(request: &Request) -> Result<&'static Target> {
    rules::get(&request.target)
        .ok_or_else(|| Error::Invalid(format!("there are no rules for {:?}", request.target)))
}

pub(super) fn build(
    vault: &Vault,
    request: Request,
    look: Look,
    progress: &dyn Progress,
) -> Result<Plan> {
    let Look { target: followed, places, drives, .. } = look;
    let target: &Target = &followed;
    let folders = systems::folders(&target.folders)
        .ok_or_else(|| Error::Invalid(format!("there is no folder table {:?}", target.folders)))?;
    let arcade = request.arcade_list.as_deref().map(arcade_list::read).transpose()?;
    let (mut notices, blockers) = (look.notices, look.blockers);
    let rules: Vec<_> = drives.iter().map(|on| name_rules(&on.file_system, target)).collect();
    let common = common_rules(&rules);
    let catalog = &vault.catalog;
    // One view, so that a change in the window can't end up half in the plan.
    let (mut drafts, losses, mut checker, hashes, game_lists) = catalog.read(|| {
        let (drafts, losses) = gather(catalog, &request, target, folders, progress)?;
        let checker = Checker::new(catalog, target, arcade)?;
        let hashes = set_hashes(catalog, &checker, &drafts)?;
        let game_lists = chosen_lists(catalog, &request.game_lists)?;
        Ok((drafts, losses, checker, hashes, game_lists))
    })?;

    if let Some(depth) = target.roms.max_depth {
        let games = drafts.iter().filter(|draft| draft.is_flattened).count();
        notices.extend((games > 0).then_some(Notice::Flattened { games, depth }));
    }
    let version = look.launcher_version.as_deref();
    consoles::settle(&mut drafts, &places, target, version, &common, &mut notices);
    let mut files = Vec::new();
    let mut assigner = Assigner::new(vault, target, (&places, &drives), &common);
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
    let titles = lists::settle_titles(target, &places, &request, &mut listed);
    let rivals = assigner.media(&mut drafts, &mut files);
    drop(assigner);
    files.extend(apart(&drafts));

    let mut games: Vec<PlannedGame> = drafts.into_iter().map(|draft| draft.game).collect();
    name_games(vault.id(), &games, &mut files);
    let records = Records::load(&places, target, &rules)?;
    let mut destination = Destination::new(&places, &rules, &records, progress);
    judge(vault, &mut destination, &mut files, rivals, progress)?;
    drop(destination);
    for file in files.iter().filter(|file| file.what == What::Game && file.state == State::New) {
        if let Some(game) = file.game {
            games[game].is_new = true;
        }
    }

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
        blockers,
        request,
        game_lists,
        switch: None,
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
    add_game_lists(vault, &mut plan, &records, &rules, progress)?;
    plan.notices.extend(consoles::elsewhere(&plan));
    if plan.included().next().is_none() {
        plan.blockers.push(Blocker::NothingChosen);
    }
    plan.blockers.extend(full_drives(&plan));
    Ok(plan)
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
            (Some(Reason::NotSetUp), _) => checker.not_set_up(game),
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
fn name_games(vault: &str, games: &[PlannedGame], files: &mut [PlannedFile]) {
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
    match lists::render(&plan.target, &plan.places, &plan.request, &games)? {
        lists::Rendered::DeviceRoot(example, why) => {
            plan.blockers.push(Blocker::DeviceRoot { example, why });
        }
        lists::Rendered::LaunchCommand(example, why) => {
            plan.blockers.push(Blocker::LaunchCommand { example, why });
        }
        lists::Rendered::Lists { lists, notes, pending, hidden, replaced } => {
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

/// The person's lists that go along, with their games. A list that is gone since is left out.
fn chosen_lists(catalog: &Catalog, ids: &[i64]) -> Result<Vec<PlannedList>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let all = catalog.game_lists()?;
    let mut chosen = Vec::new();
    for list in ids.iter().filter_map(|id| all.iter().find(|list| list.id == *id)) {
        let (games, why) = match list.broken {
            true => (Vec::new(), Some("This version of the app can't read its rule.".to_string())),
            false => (catalog.list_games(list.id)?, None),
        };
        let (id, name, path) = (list.id, list.name.clone(), None);
        chosen.push(PlannedList { id, name, path, why, games, entries: 0, missing: Vec::new() });
    }
    Ok(chosen)
}

/// Each of the person's lists as a file of its own with the games that will be there, the games
/// that won't, and the launcher's settings that show the lists.
fn add_game_lists(
    vault: &Vault,
    plan: &mut Plan,
    records: &Records,
    rules: &[Vec<FileSystem>],
    progress: &dyn Progress,
) -> Result<()> {
    if plan.game_lists.is_empty() {
        return Ok(());
    }
    let target = plan.target.clone();
    for list in plan.game_lists.iter_mut().filter(|list| list.why.is_none()) {
        let name_rules = |path: &str| &rules[plan.places.split(path).0];
        match (list_place(&target, &list.name), &target.game_lists.none) {
            (Some(path), _) if holds(file_name(&path), name_rules(&path)) => list.path = Some(path),
            (Some(_), _) => list.why = Some(Reason::NameRefused.text()),
            (None, Some(why)) => list.why = Some(why.clone()),
            (None, None) => {
                list.why = Some("The launcher uses this name for a file of its own.".into());
            }
        }
    }
    let lists = missing(vault, plan, |index| !plan.files[index].is_blocked())?;
    plan.game_lists = lists;
    let members = members(plan, |index| !plan.files[index].is_blocked());
    let root = plan.request.root_on_device.as_deref();
    let rendered = match write::render_game_lists(&target, root, &members) {
        Ok(rendered) => rendered,
        Err(WriteError::DeviceRoot { example, why, .. }) => {
            plan.blockers.push(Blocker::DeviceRoot { example, why });
            Vec::new()
        }
        Err(WriteError::LaunchCommand { example, why, .. }) => {
            plan.blockers.push(Blocker::LaunchCommand { example, why });
            Vec::new()
        }
    };
    let mut destination = Destination::new(&plan.places, rules, records, progress);
    let mut files = Vec::new();
    for (path, bytes) in rendered {
        let list = plan.game_lists.iter_mut().find(|list| list.path.as_ref() == Some(&path));
        let Some(list) = list else { continue };
        list.entries = members.iter().find(|m| m.name == list.name).map_or(0, |m| m.games.len());
        let mut file = list_file(vault.id(), list.id, path, bytes);
        // The launcher's own list, such as the playlist of a console, goes first.
        if plan.files.iter().any(|planned| planned.path == file.path) {
            file.state = State::Excluded;
            file.reason = Some(Reason::NameTaken { by: "The list of a console".into() });
        } else {
            destination.judge_list(&mut file)?;
        }
        files.push(file);
    }
    drop(destination);
    plan.files.extend(files);
    for list in &plan.game_lists {
        if let Some(why) = &list.why {
            plan.notes.push((list.name.clone(), why.clone()));
        }
        let Some(path) = &list.path else { continue };
        for game in &list.missing {
            let text =
                format!("{} won't be at the destination, so the list doesn't name it.", game.title);
            plan.notes.push((plan.places.shown(path), text));
        }
        if target.game_lists.switch.is_some() && list.name.contains(',') {
            let text =
                "The launcher's settings can't name a list with a comma. Switch it on there.";
            plan.notes.push((plan.places.shown(path), text.into()));
        }
    }
    let names = lists_there(plan, |file| plan.is_written(file) || file.state == State::Identical);
    plan.switch = switch(&plan.target, &plan.places, &names)?;
    if let Some(Switch { path, names, is_there: true }) = &plan.switch
        && plan.request.switch_on_lists
        && let Some(file) = switch_file(&plan.places, path, names)?
    {
        plan.files.push(file);
    }
    Ok(())
}

/// The games of each list that won't be at the destination, and why.
fn missing(
    vault: &Vault,
    plan: &Plan,
    is_there: impl Fn(usize) -> bool,
) -> Result<Vec<PlannedList>> {
    let absent = incomplete(plan, &is_there);
    let chosen: HashMap<i64, usize> =
        plan.games.iter().enumerate().map(|(at, g)| (g.release, at)).collect();
    let not_there = |at: usize| -> Option<Reason> {
        if let Some(reason) = &plan.games[at].excluded {
            return Some(reason.clone());
        }
        let files = plan.files.iter().filter(|file| file.game == Some(at));
        let mut reasons =
            files.filter(|file| file.what == What::Game).filter_map(|f| f.reason.clone());
        absent.contains(&at).then(|| reasons.next().unwrap_or(Reason::ChangedThere))
    };
    let mut lists = plan.game_lists.clone();
    let mut unchosen = Vec::new();
    for list in lists.iter_mut().filter(|list| list.path.is_some()) {
        for &release in &list.games {
            let (title, reason) = match chosen.get(&release) {
                None => (String::new(), None),
                Some(&at) => match not_there(at) {
                    Some(reason) => (plan.games[at].title.clone(), Some(reason)),
                    None => continue,
                },
            };
            unchosen.extend(reason.is_none().then_some(release));
            list.missing.push(Missing { release, title, reason });
        }
    }
    if !unchosen.is_empty() {
        let titles: HashMap<i64, String> = vault
            .catalog
            .releases(&unchosen)?
            .into_iter()
            .map(|release| (release.id, release.title().to_string()))
            .collect();
        for game in
            lists.iter_mut().flat_map(|list| &mut list.missing).filter(|game| game.reason.is_none())
        {
            game.title = titles.get(&game.release).cloned().unwrap_or_default();
        }
    }
    Ok(lists)
}

/// Each list with its games that will be at the destination, in its order. `is_there` answers for
/// each file of the plan.
pub(super) fn members(plan: &Plan, is_there: impl Fn(usize) -> bool) -> Vec<GameList> {
    let absent = incomplete(plan, &is_there);
    let present: HashMap<i64, &PlannedGame> = plan
        .games
        .iter()
        .enumerate()
        .filter(|(at, game)| game.excluded.is_none() && !game.needed && !absent.contains(at))
        .map(|(_, game)| (game.release, game))
        .collect();
    let lists = plan.game_lists.iter().filter(|list| list.path.is_some());
    let list = |list: &PlannedList| GameList {
        name: list.name.clone(),
        games: list
            .games
            .iter()
            .filter_map(|id| present.get(id))
            .map(|g| g.listed.clone())
            .collect(),
    };
    lists.map(list).collect()
}

/// A list as one file. Its record tells it from the launcher's own files and from the lists of
/// another vault.
pub(super) fn list_file(vault: &str, list: i64, path: String, bytes: Vec<u8>) -> PlannedFile {
    PlannedFile {
        size: bytes.len() as u64,
        source: Source::Bytes(bytes),
        made_from: GAME_LIST.into(),
        games: format!("{vault}/list/{list}"),
        ..PlannedFile::new(&path, What::GameList)
    }
}

/// What the record of a game list holds instead of the fingerprint of an original.
pub(super) const GAME_LIST: &str = "game list";

/// The names of the lists whose files will be the app's at the destination.
pub(super) fn lists_there(plan: &Plan, is_ours: impl Fn(&PlannedFile) -> bool) -> Vec<String> {
    let files = plan.files.iter().filter(|file| file.what == What::GameList && is_ours(file));
    let paths: Vec<&String> = files.map(|file| &file.path).collect();
    let lists = plan
        .game_lists
        .iter()
        .filter(|list| list.path.as_ref().is_some_and(|p| paths.contains(&p)));
    lists.map(|list| list.name.clone()).collect()
}

/// The launcher's settings file and the lists in `names` that it doesn't show yet.
pub(super) fn switch(target: &Target, places: &Places, names: &[String]) -> Result<Option<Switch>> {
    let Some((path, old)) = lists::settings(target, places)? else { return Ok(None) };
    let on = old.as_deref().map(write::switched_on).unwrap_or_default();
    // A comma would split the name in two there.
    let off = names.iter().filter(|name| !on.contains(name) && !name.contains(','));
    let names: Vec<String> = off.cloned().collect();
    Ok((!names.is_empty()).then_some(Switch { path, names, is_there: old.is_some() }))
}

/// The settings file with these lists switched on, when it is there.
pub(super) fn switch_file(
    places: &Places,
    path: &str,
    names: &[String],
) -> Result<Option<PlannedFile>> {
    let Some(old) = lists::read(places, path)? else { return Ok(None) };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let bytes = write::switch_on(&old, &names);
    Ok(Some(PlannedFile {
        state: State::Updated,
        size: bytes.len() as u64,
        old_size: old.len() as u64,
        source: Source::Bytes(bytes),
        ..PlannedFile::new(path, What::List)
    }))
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

/// The drives without enough room. Two places on one drive share what is free there.
fn full_drives(plan: &Plan) -> Vec<Blocker> {
    let full = plan.first_on_drive().filter_map(|first| {
        let on = &plan.drives[first];
        let missing = needed(plan, |file| plan.drive(file) == first).checked_sub(on.space.free)?;
        let folder = (plan.drives.len() > 1).then(|| on.identity.path.clone());
        (missing > 0).then_some(Blocker::Space { missing, folder })
    });
    full.collect()
}

/// Room for the new files, and for one copy at a time while its older version is still there.
fn needed(plan: &Plan, is_here: impl Fn(&PlannedFile) -> bool) -> u64 {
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
mod game_lists;
#[cfg(test)]
mod tests;
