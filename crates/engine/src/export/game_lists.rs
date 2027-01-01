//! The person's game lists at the destination: a file for each, which names the games that will
//! be there, and the launcher's settings that show them.

use super::apps::OtherApps;
use super::assign::Assigner;
use super::consoles;
use super::gather::gather;
use super::lists;
use super::places::{Places, common_rules};
use super::plan::{incomplete, name_games};
use super::records::Records;
use super::states::Destination;
use super::{
    Blocker, Missing, Plan, PlannedFile, PlannedGame, PlannedList, Reason, Request, Scope, Source,
    State, Switch, What,
};
use crate::Result;
use crate::catalog::Catalog;
use crate::file_names::{FileSystem, holds};
use crate::progress::Progress;
use crate::vault::Vault;
use formats::model::{ExportGame, Field, MediaType};
use formats::paths::file_name;
use formats::rules::Target;
use formats::systems;
use formats::versions;
use formats::write::{self, GameList, ListFile, NoPlace, WriteError, list_place};
use std::collections::{HashMap, HashSet};

/// What the record of a game list holds instead of the fingerprint of an original.
pub(super) const GAME_LIST: &str = "game list";

/// The lists of the vault by id and name.
pub(super) type Names = Vec<(i64, String)>;

/// Every list of the vault by id and name, and the chosen ones with their games. A chosen list
/// that is gone since is left out.
pub(super) fn read(catalog: &Catalog, ids: &[i64]) -> Result<(Names, Vec<PlannedList>)> {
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
    Ok((all.into_iter().map(|list| (list.id, list.name)).collect(), chosen))
}

/// Each chosen list as a file of its own with the games that will be there, the games that won't,
/// and the launcher's settings that show the lists. `all` are the lists of the vault.
pub(super) fn add(
    vault: &Vault,
    plan: &mut Plan,
    records: &Records,
    rules: &[Vec<FileSystem>],
    all: &[(i64, String)],
    removed: &HashSet<i64>,
    progress: &dyn Progress,
) -> Result<()> {
    left_behind(vault.id(), plan, records, all)?;
    if plan.game_lists.is_empty() {
        return Ok(());
    }
    let target = plan.target.clone();
    for list in plan.game_lists.iter_mut().filter(|list| list.why.is_none()) {
        let name_rules = |path: &str| &rules[plan.places.split(path).0];
        match list_place(&target, &list.name) {
            Ok(path) if holds(file_name(&path), name_rules(&path)) => list.path = Some(path),
            Ok(_) => list.why = Some(Reason::NameRefused.text()),
            Err(no) => list.why = Some(why_not(&target, no)),
        }
    }
    plan.kept_in_lists = already_there(vault, plan, records, rules, removed, progress)?;
    plan.game_lists = missing(vault, plan, |index| !plan.files[index].is_blocked())?;
    let members = members(plan, |index| !plan.files[index].is_blocked());
    let lists: Vec<GameList> = members.iter().map(|(_, list)| list.clone()).collect();
    let root = plan.request.root_on_device.as_deref();
    let rendered = match write::render_game_lists(&target, root, &lists) {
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
    for (ListFile { path, bytes, too_long }, (ids, _)) in rendered.into_iter().zip(&members) {
        let list = plan.game_lists.iter_mut().find(|list| list.path.as_ref() == Some(&path));
        let Some(list) = list else { continue };
        list.entries = ids.len() - too_long.len();
        for at in too_long {
            let title = title(&plan.games, &plan.kept_in_lists, ids[at]);
            let reason = Some(Reason::LineTooLong);
            list.missing.push(Missing { release: ids[at], title, reason });
        }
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
    notes(plan, &members);
    let names = lists_there(plan, |file| plan.is_written(file) || file.state == State::Identical);
    plan.switch = switch(&plan.target, &plan.places, &names)?;
    if plan.switch.is_none()
        && !names.is_empty()
        && let Some((path, Some(old))) = lists::settings(&plan.target, &plan.places)?
        && write::switched_on(&old).is_none()
    {
        let text = "The launcher's settings file isn't plain text, so the lists can't be switched \
                    on there. Switch them on in the launcher.";
        plan.notes.push((plan.places.shown(&path), text.into()));
    }
    if let Some(Switch { path, names, is_there: true }) = &plan.switch
        && plan.request.switch_on_lists
        && let Some(file) = switch_file(&plan.places, path, names)?
    {
        plan.files.push(file);
    }
    Ok(())
}

fn why_not(target: &Target, no: NoPlace) -> String {
    match no {
        NoPlace::NoLists => target.game_lists.none.clone().unwrap_or_default(),
        NoPlace::Character(bad) => {
            format!("The launcher skips a list whose name has {bad:?}. Rename the list to send it.")
        }
        NoPlace::Console => {
            "The launcher skips a list with the name of a console. Rename the list to send it."
                .into()
        }
        NoPlace::OwnFile => "The launcher uses this name for a file of its own.".into(),
    }
}

/// What the report says about each list: why it stays behind, and the games it doesn't name.
fn notes(plan: &mut Plan, members: &[(Vec<i64>, GameList)]) {
    let commas = plan.target.game_lists.switch.is_some();
    for list in &plan.game_lists {
        if let Some(why) = &list.why {
            plan.notes.push((list.name.clone(), why.clone()));
        }
        let Some(path) = &list.path else { continue };
        let shown = plan.places.shown(path);
        for game in &list.missing {
            let text = match game.reason {
                Some(Reason::LineTooLong) => format!(
                    "{}: its path is longer than the launcher reads in a list, so the list \
                     doesn't name it.",
                    game.title
                ),
                _ => format!(
                    "{} won't be at the destination, so the list doesn't name it.",
                    game.title
                ),
            };
            plan.notes.push((shown.clone(), text));
        }
        let games = members.iter().find(|(_, member)| member.name == list.name);
        let hidden = games
            .into_iter()
            .flat_map(|(_, member)| &member.games)
            .filter(|game| game.fields.get(&Field::Hidden).is_some_and(|hidden| hidden == "true"));
        for game in hidden {
            let title = game.fields.get(&Field::Title).unwrap_or(&game.entry);
            let text =
                format!("{title} is hidden there, so the launcher may leave it out of the list.");
            plan.notes.push((shown.clone(), text));
        }
        if commas && list.name.contains(',') {
            let text =
                "The launcher's settings can't name a list with a comma. Switch it on there.";
            plan.notes.push((shown.clone(), text.into()));
        }
    }
}

/// Games of the lists that this export leaves out, and that an earlier one left at the
/// destination: each of their files is there, from the app and unchanged. The lists name them.
fn already_there(
    vault: &Vault,
    plan: &Plan,
    records: &Records,
    rules: &[Vec<FileSystem>],
    removed: &HashSet<i64>,
    progress: &dyn Progress,
) -> Result<HashMap<i64, ExportGame>> {
    let chosen: HashSet<i64> = plan.games.iter().map(|game| game.release).collect();
    let lists = plan.game_lists.iter().filter(|list| list.path.is_some());
    let ids = lists.flat_map(|list| &list.games).copied();
    let mut ids: Vec<i64> =
        ids.filter(|id| !chosen.contains(id) && !removed.contains(id)).collect();
    ids.sort_unstable();
    ids.dedup();
    let target: &Target = &plan.target;
    let Some(folders) = systems::folders(&target.folders).filter(|_| !ids.is_empty()) else {
        return Ok(HashMap::new());
    };
    let scope = Scope { added: ids, ..Scope::default() };
    let request = Request { scope, without: MediaType::ALL.to_vec(), ..plan.request.clone() };
    let catalog = &vault.catalog;
    let common = common_rules(rules);
    let gathered = catalog.read(|| gather(catalog, &request, target, folders, &common, progress));
    let (mut drafts, _) = gathered?;
    let version = plan.launcher_version.as_deref();
    consoles::settle(&mut drafts, &plan.places, target, version, &common, &mut Vec::new());
    let mut files = Vec::new();
    Assigner::new(vault, target, (&plan.places, &plan.drives), &common, &OtherApps::default())
        .games(&mut drafts, &mut files)?;
    // As the export that left them there named them, had it the same games.
    versions::tell_apart(
        target,
        &mut drafts.iter_mut().map(|d| &mut d.game.listed).collect::<Vec<_>>(),
    );
    let games: Vec<PlannedGame> = drafts.into_iter().map(|draft| draft.game).collect();
    name_games(vault.id(), &games, &mut files);
    let mut destination = Destination::new(&plan.places, rules, records, progress);
    let mut whole: Vec<Option<bool>> = vec![None; games.len()];
    for file in &mut files {
        let Some(at) = file.game else { continue };
        if file.state != State::Excluded {
            destination.judge(file)?;
        }
        let same = file.state == State::Identical;
        whole[at] = Some(whole[at].unwrap_or(true) && same);
    }
    let there = games
        .into_iter()
        .zip(whole)
        .filter(|(game, whole)| *whole == Some(true) && game.excluded.is_none() && !game.needed);
    Ok(there.map(|(game, _)| (game.release, game.listed)).collect())
}

/// The games of each list that won't be at the destination, and why.
fn missing(
    vault: &Vault,
    plan: &Plan,
    is_there: impl Fn(usize) -> bool,
) -> Result<Vec<PlannedList>> {
    let absent = incomplete(plan, &is_there);
    let mut first_reason: HashMap<usize, &Reason> = HashMap::new();
    for file in plan.files.iter().filter(|file| file.what == What::Game) {
        if let (Some(at), Some(reason)) = (file.game, &file.reason) {
            first_reason.entry(at).or_insert(reason);
        }
    }
    let chosen: HashMap<i64, usize> =
        plan.games.iter().enumerate().map(|(at, game)| (game.release, at)).collect();
    let not_there = |at: usize| -> Option<Reason> {
        if let Some(reason) = &plan.games[at].excluded {
            return Some(reason.clone());
        }
        let reason = first_reason.get(&at).map_or(Reason::ChangedThere, |reason| (*reason).clone());
        absent.contains(&at).then_some(reason)
    };
    let mut lists = plan.game_lists.clone();
    let mut unchosen = Vec::new();
    for list in lists.iter_mut().filter(|list| list.path.is_some()) {
        for &release in &list.games {
            if plan.kept_in_lists.contains_key(&release) {
                continue;
            }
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

/// The title of a game that the list names.
fn title(games: &[PlannedGame], kept: &HashMap<i64, ExportGame>, release: i64) -> String {
    if let Some(game) = games.iter().find(|game| game.release == release) {
        return game.title.clone();
    }
    let game = kept.get(&release);
    let title = game.and_then(|game| game.fields.get(&Field::Title).or(Some(&game.entry)));
    title.cloned().unwrap_or_default()
}

/// Each list that goes along with its games that will be at the destination, in its order, and
/// their ids. `is_there` answers for each file of the plan.
pub(super) fn members(plan: &Plan, is_there: impl Fn(usize) -> bool) -> Vec<(Vec<i64>, GameList)> {
    let absent = incomplete(plan, &is_there);
    let mut present: HashMap<i64, &ExportGame> =
        plan.kept_in_lists.iter().map(|(id, game)| (*id, game)).collect();
    let chosen = plan
        .games
        .iter()
        .enumerate()
        .filter(|(at, game)| game.excluded.is_none() && !game.needed && !absent.contains(at));
    present.extend(chosen.map(|(_, game)| (game.release, &game.listed)));
    let lists = plan.game_lists.iter().filter(|list| list.path.is_some());
    let list = |list: &PlannedList| {
        let ids: Vec<i64> =
            list.games.iter().copied().filter(|id| present.contains_key(id)).collect();
        let games = ids.iter().map(|id| present[id].clone()).collect();
        (ids, GameList { name: list.name.clone(), games })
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

/// The launcher's settings file and the lists in `names` that it doesn't show yet. `None` also
/// when the file isn't plain text.
pub(super) fn switch(target: &Target, places: &Places, names: &[String]) -> Result<Option<Switch>> {
    let Some((path, old)) = lists::settings(target, places)? else { return Ok(None) };
    let on = match old.as_deref().map(write::switched_on) {
        Some(None) => return Ok(None),
        Some(Some(on)) => on,
        None => Vec::new(),
    };
    // A comma would split the name in two there.
    let off = names.iter().filter(|name| !on.contains(name) && !name.contains(','));
    let names: Vec<String> = off.cloned().collect();
    Ok((!names.is_empty()).then_some(Switch { path, names, is_there: old.is_some() }))
}

/// The settings file with these lists switched on, when it is there and plain text.
pub(super) fn switch_file(
    places: &Places,
    path: &str,
    names: &[String],
) -> Result<Option<PlannedFile>> {
    let Some(old) = lists::read(places, path)? else { return Ok(None) };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let Some(bytes) = write::switch_on(&old, &names) else { return Ok(None) };
    Ok(Some(PlannedFile {
        state: State::Updated,
        size: bytes.len() as u64,
        old_size: old.len() as u64,
        source: Source::Bytes(bytes),
        ..PlannedFile::new(path, What::List)
    }))
}

/// Files that the app wrote for a list of this vault that has another name now, or is deleted.
/// They stay, as everything that the app didn't write this time, and the report names them.
fn left_behind(
    vault: &str,
    plan: &mut Plan,
    records: &Records,
    all: &[(i64, String)],
) -> Result<()> {
    let Some(template) = plan.target.game_lists.path.clone() else { return Ok(()) };
    let prefix = format!("{vault}/list/");
    let mut left = Vec::new();
    for (at, entry) in records.entries().filter(|(_, entry)| entry.made_from == GAME_LIST) {
        let id = entry.games.strip_prefix(&prefix).and_then(|id| id.parse::<i64>().ok());
        let Some(id) = id else { continue };
        let path = plan.places.path_of(at, &entry.path);
        let now = all.iter().find(|(list, _)| *list == id).map(|(_, name)| name.clone());
        let place = now.as_ref().and_then(|name| list_place(&plan.target, name).ok());
        if place.as_ref() != Some(&path) && plan.places.join(&path).is_file() {
            left.push((path, now));
        }
    }
    if left.is_empty() {
        return Ok(());
    }
    left.sort();
    let on = match lists::settings(&plan.target, &plan.places)? {
        Some((_, Some(old))) => write::switched_on(&old).unwrap_or_default(),
        _ => Vec::new(),
    };
    let (before, after) = template.split_once("{list}").unwrap_or_default();
    for (path, now) in left {
        let mut text = match now {
            Some(now) => {
                format!("The app wrote this file for the game list that is called {now} now.")
            }
            None => "The app wrote this file for a game list that is deleted since.".into(),
        };
        text += " It stays until you remove it.";
        let name = path.strip_prefix(before).and_then(|rest| rest.strip_suffix(after));
        if name.is_some_and(|name| on.iter().any(|on| on == name)) {
            text += " The launcher's settings still switch it on.";
        }
        plan.notes.push((plan.places.shown(&path), text));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
