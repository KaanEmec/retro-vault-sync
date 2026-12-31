//! Updating a remembered destination: an export of the games that its rules choose now, compared
//! with what the card's own record says that the app left there.
//!
//! A game that is no longer chosen stays until the person says yes, and so do the files of a
//! chosen game at a place that it no longer has, such as after a rename. Then only the files go
//! that the card's record lists for those games of this vault alone, as the app left them. What
//! the vault's Activity says it wrote counts for nothing: a clone or a card set up again holds
//! other files. Saves never are in the record, so they stay. The game's entry stays in a list that
//! only describes the files, because launchers hide an entry without its file and it keeps what
//! was played. Where the list is the launcher's menu, as RetroArch's playlists, nothing is
//! removed (D-90).
//!
//! Where several apps share the destination, a file goes only once none of them needs it any
//! more, as the record says, and only where none of them would still show its game in its menu.
//! The files that only apps that left the destination need go after a yes of their own, but only
//! those that the app made whole: games, pictures and the lists that are its menu, unless the
//! app merged them with a list that was there. Its settings and the lists that keep the person's
//! edits stay (D-90). A line that doesn't say which apps need a file, from before v1.5, is for
//! any of them.
//!
//! The drive alone doesn't prove the card, because a clone has the same id (D-83). So the card at
//! the root has to carry the token of the destination's last export before anything is planned
//! or written.

use super::apps::by_whole_path;
use super::manifest::{Entry, Header, Owner, header};
use super::places::{Places, common_rules};
use super::records::Records;
use super::{KEPT, Plan, Source, What, apps, place};
use crate::catalog::releases::ReleaseKind;
use crate::drive;
use crate::file_names::{FileSystem, key};
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::paths::fits;
use formats::rules::{self, Target, Writer};
use formats::write;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

const BATCH: usize = 1000;

/// What makes an export the update of a remembered destination.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub destination: i64,
    /// Games that are no longer chosen and whose files the person agreed to remove.
    #[serde(default)]
    pub remove: Vec<i64>,
    /// Apps that are no longer at the destination and whose files the person agreed to remove,
    /// by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_apps: Vec<String>,
}

/// A game of this vault with files at the destination that nothing planned needs: it is no longer
/// chosen, or they are at a place that it no longer has.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub release: i64,
    pub title: String,
    pub system: String,
    /// Still chosen, and these files are at an old place.
    pub chosen: bool,
    /// How the card's record names the game.
    pub key: String,
    /// Its files as the app left them, which nothing else needs. Planned paths.
    pub files: Vec<String>,
    /// Its files that someone changed since. They stay.
    pub changed: Vec<String>,
    /// The person said yes, and no app at the destination shows anything that has no file.
    pub remove: bool,
}

/// An app that is no longer at the destination, with the files that only it and other such apps
/// needed. They are its own, such as its lists and pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct GoneApp {
    /// Its id.
    pub app: String,
    pub name: String,
    /// As the app left them. Planned paths.
    pub files: Vec<String>,
    /// Those that someone changed since. They stay.
    pub changed: Vec<String>,
    /// Its settings and the lists that keep the person's edits, which the launcher may still
    /// read. They stay (D-90).
    pub kept: Vec<String>,
    /// The person said yes.
    pub remove: bool,
}

/// An update of a remembered destination: each of its apps, in order, with the games that its
/// rules choose now. [`super::apps::plan`] plans them together.
pub fn requests(vault: &Vault, destination: i64) -> Result<Vec<super::Request>> {
    let found = vault.catalog.destination(destination)?;
    let scope = vault.catalog.scope_of(&found.choice)?;
    let update = Some(Update { destination, ..Update::default() });
    let request = |app| super::Request {
        scope: scope.clone(),
        update: update.clone(),
        answers: Default::default(),
        ..app
    };
    Ok(found.apps.into_iter().map(request).collect())
}

/// Fails unless the card at the root carries the token of the destination's last export. Nothing
/// else tells a clone from the card it was copied from.
pub(super) fn check_card(vault: &Vault, request: &super::Request) -> Result<()> {
    let Some(update) = &request.update else { return Ok(()) };
    let destination = vault.catalog.destination(update.destination)?;
    let token = match header(&request.root) {
        Header::Written { vault: by, token } if by == vault.id() => token,
        _ => None,
    };
    let name = &destination.name;
    if token.is_some() && token == destination.token && request.root == destination.root {
        if destination.is_at(&request.root, &drive::volume(&request.root)?.id) {
            return Ok(());
        }
        return Err(Error::OtherCard {
            destination: destination.id,
            folder: request.root.clone(),
            message: format!(
                "This is another drive than {name}'s last export went to, so it may be a copy. \
                 If it is the card of {name}, say so, and it is updated from now on."
            ),
        });
    }
    // Moved since, such as an update that stopped before the person said where the card is now.
    // Saying that this is the card would take the destination back.
    if request.root != destination.root {
        return Err(Error::Refused(format!(
            "{name} is remembered at {} now. Review its update again there.",
            destination.root.display()
        )));
    }
    // The person can say that it is the card, and then it takes the card's mark.
    if token.is_some() {
        return Err(Error::OtherCard {
            destination: destination.id,
            folder: request.root.clone(),
            message: format!(
                "The mark on this card differs from the one of {name}'s last export, so it may \
                 be a copy. If it is the card of {name}, say so, and it is updated from now on."
            ),
        });
    }
    // D-90: a card from before v1.5.
    let is_ours =
        matches!(header(&request.root), Header::Written { vault: by, .. } if by == vault.id());
    if is_ours {
        return Err(Error::Refused(format!(
            "This card carries no mark that proves it is {name}. Export to it once, then confirm \
             that it is {name}."
        )));
    }
    Err(Error::Refused(format!(
        "This folder doesn't hold the card that {name} was written to last. It may be a copy. \
         Choose it again, so that the app can ask which card it is."
    )))
}

impl Plan {
    /// Files that go because the person said yes. One that another game has as well goes only
    /// with that one.
    pub fn removed(&self) -> BTreeSet<&str> {
        let paths = |remove| {
            let games = self.gone.iter().filter(move |game| game.remove == remove);
            games.flat_map(|game| game.files.iter().map(String::as_str))
        };
        let staying: HashSet<&str> = paths(false).collect();
        let apps = self.gone_apps.iter().filter(|app| app.remove);
        let apps = apps.flat_map(|app| app.files.iter().map(String::as_str));
        paths(true).filter(|path| !staying.contains(path)).chain(apps).collect()
    }

    /// Whether a line of the record is only for games whose files the person agreed to remove,
    /// or only for apps that are no longer there and whose files the person agreed to remove.
    pub(super) fn may_remove(&self, entry: &Entry) -> bool {
        let gone_apps = || self.gone_apps.iter().filter(|app| app.remove).map(|app| &app.app);
        if let Some(mut apps) = entry.apps()
            && apps.all(|app| gone_apps().any(|gone| gone == app))
        {
            return true;
        }
        let removed = || self.gone.iter().filter(|game| game.remove).map(|game| &game.key);
        let mut games = entry.games.split(' ').filter(|game| !game.is_empty()).peekable();
        games.peek().is_some() && games.all(|game| removed().any(|key| key == game))
    }
}

/// Whether removing files is offered for this app: not where its lists are its menu.
fn can_remove(plan: &Plan) -> bool {
    can_remove_from(&plan.target)
}

fn can_remove_from(target: &Target) -> bool {
    let shows_all =
        matches!(target.writer, Writer::Launchbox | Writer::Hyperspin | Writer::AttractMode);
    !shows_all && !by_whole_path(target)
}

/// What the plans of all apps at one destination have, for the comparison of each. Made once.
#[derive(Default)]
pub(super) struct AllPlans {
    /// As every app's drives tell names apart: where case doesn't count, `KITE.gba` is `Kite.gba`.
    rules: Vec<FileSystem>,
    /// Every planned file, by its whole path.
    files: HashSet<String>,
    /// The games that some app has chosen, and those of them that go along.
    chosen: HashSet<String>,
    included: HashSet<String>,
    /// The lines of a record that the comparison of one app took, by their address. The apps
    /// share the records of the places that they read with the same rules.
    taken: HashSet<usize>,
}

impl AllPlans {
    /// Nothing for exports that aren't updates.
    pub fn of(vault: &Vault, plans: &[&Plan]) -> AllPlans {
        if plans.iter().all(|plan| plan.request.update.is_none()) {
            return AllPlans::default();
        }
        let rules: Vec<Vec<FileSystem>> =
            plans.iter().flat_map(|one| apps::rules_of(one)).collect();
        let mut all = AllPlans { rules: common_rules(&rules), ..AllPlans::default() };
        for one in plans {
            let mut files = HashSet::new();
            for file in &one.files {
                let paths = [Some(&file.path), file.planned_as.as_ref(), file.replaces.as_ref()];
                let paths = paths.into_iter().flatten().chain(&file.old_copies);
                files.extend(paths.map(|path| all.whole(one, path)));
            }
            all.files.extend(files);
            for game in &one.games {
                let key = key_of(vault, game);
                if game.excluded.is_none() {
                    all.included.insert(key.clone());
                }
                all.chosen.insert(key);
            }
        }
        all
    }

    fn whole(&self, plan: &Plan, path: &str) -> String {
        key(&apps::whole(&plan.places, path), &self.rules)
    }
}

/// How the card's record names a game.
fn key_of(vault: &Vault, game: &super::PlannedGame) -> String {
    format!("{}/{}/{}", vault.id(), game.release, game.added_at)
}

/// Compares the plan with what the card's own records say the app left there: which games are
/// new and which change, and the files that no app at the destination needs. `others` are the
/// plans of the other apps there, and what one of them offers already isn't offered again. Reads
/// every record line once, and looks only at the files of those games.
pub(super) fn compare(
    vault: &Vault,
    plan: &mut Plan,
    records: &Records,
    others: &[&Plan],
    all: &mut AllPlans,
    progress: &dyn Progress,
) -> Result<()> {
    let Some(update) = plan.request.update.clone() else {
        return Ok(());
    };
    let ours = format!("{}/", vault.id());
    let chosen: HashSet<String> = plan.games.iter().map(|game| key_of(vault, game)).collect();
    // What another app's plan offers already.
    let mut offered: HashSet<String> = HashSet::new();
    for one in others {
        let games = one.gone.iter().flat_map(|game| game.files.iter().chain(&game.changed));
        let apps = one
            .gone_apps
            .iter()
            .flat_map(|app| app.files.iter().chain(&app.changed).chain(&app.kept));
        offered.extend(games.chain(apps).map(|path| all.whole(one, path)));
    }
    // The apps at the destination, and whether each may take files off its menu. One that
    // isn't planned here, as when one app's update goes on alone, keeps all files it needs.
    let mut here: HashMap<String, Option<bool>> = HashMap::new();
    for app in vault.catalog.destination(update.destination)?.apps {
        here.insert(app.target, None);
    }
    let plans = std::iter::once(&*plan).chain(others.iter().copied());
    here.extend(plans.map(|one| (one.target.id.clone(), Some(can_remove(one)))));
    let mut on_card: HashSet<&str> = HashSet::new();
    // The files that only games no longer chosen need, or only one chosen game, by game.
    let mut by_game: BTreeMap<&str, Vec<(usize, &str)>> = BTreeMap::new();
    // Games with a file that an app at the destination would still show in its menu.
    let mut listed: HashSet<&str> = HashSet::new();
    // The files that only apps that are no longer there need, by the first of them, and those
    // of them that stay.
    let mut by_app: BTreeMap<&str, [Lines; 2]> = BTreeMap::new();
    for (at, manifest) in records.own().iter().enumerate() {
        for entry in manifest.newest_of_all() {
            let games = entry.games.split(' ').filter(|game| !game.is_empty());
            if !games.clone().all(|game| game.starts_with(&ours)) {
                continue;
            }
            on_card.extend(games.clone().filter(|game| chosen.contains(*game)));
            // The apps share the record of a place, and another app's comparison took this line.
            let line = std::ptr::from_ref(entry) as usize;
            if all.taken.contains(&line) {
                continue;
            }
            // Those that need it. All of them, when the record doesn't say.
            let needed: Vec<Option<bool>> = match entry.apps() {
                Some(apps) => apps.filter_map(|app| here.get(app).copied()).collect(),
                None => here.values().copied().collect(),
            };
            if needed.contains(&None) {
                continue;
            }
            let mut games = games.peekable();
            if !needed.is_empty() {
                let Some(first) = games.peek().copied() else { continue };
                let is_gone = games.clone().all(|game| !chosen.contains(game));
                let is_left =
                    games.clone().all(|game| game == first) && all.included.contains(first);
                if !(is_gone || is_left) {
                    continue;
                }
            }
            // A line of a folder that lies apart now would lead to another place's file.
            let path = plan.places.path_of(at, &entry.path);
            if plan.places.split(&path).0 != at {
                continue;
            }
            all.taken.insert(line);
            let key = all.whole(plan, &path);
            if all.files.contains(&key) || offered.contains(&key) {
                continue;
            }
            if needed.is_empty() {
                // A chosen game that no app takes now may have its last copy here.
                let is_left_out =
                    |game: &str| all.chosen.contains(game) && !all.included.contains(game);
                if games.clone().any(is_left_out) {
                    continue;
                }
                let app = entry.apps().and_then(|mut apps| apps.next()).unwrap_or_default();
                let [files, kept] = by_app.entry(app).or_default();
                let folder = plan.places.folders().nth(at).unwrap_or(&plan.request.root);
                let is_whole = made_whole(app, &path) && !has_original(folder, &entry.path);
                match games.peek().is_some() || is_whole {
                    true => files.push((at, &entry.path)),
                    false => kept.push((at, &entry.path)),
                }
                continue;
            }
            if needed.contains(&Some(false)) {
                listed.extend(games.clone());
            }
            games.for_each(|game| by_game.entry(game).or_default().push((at, &entry.path)));
        }
    }
    let news = news(plan, &on_card, &|game| key_of(vault, game))?;
    (plan.added, plan.changed) = news;

    // Only games that are still in the vault. After a restore from a backup another game can
    // have the same id, so the time it came in has to match as well.
    let ids = by_game.keys().filter_map(|game| game[ours.len()..].split('/').next()?.parse().ok());
    let ids: Vec<i64> = ids.collect::<BTreeSet<i64>>().into_iter().collect();
    let mut found = Vec::new();
    for batch in ids.chunks(BATCH) {
        progress.check()?;
        found.extend(vault.catalog.releases(batch)?);
    }
    let mut gone = Vec::new();
    for release in found.into_iter().filter(|release| release.kind != ReleaseKind::Orphan) {
        let key = format!("{ours}{}/{}", release.id, release.added_at);
        let Some(files) = by_game.get(key.as_str()) else { continue };
        let (files, changed) = as_left(&plan.places, records, files, progress)?;
        if files.is_empty() && changed.is_empty() {
            continue;
        }
        let stays = listed.contains(key.as_str());
        let remove = !stays && !files.is_empty() && update.remove.contains(&release.id);
        gone.push(Gone {
            release: release.id,
            title: release.title().into(),
            system: release.system.clone(),
            chosen: chosen.contains(&key),
            key,
            files,
            changed,
            remove,
        });
    }
    gone.sort_by(|a, b| (&a.title, a.release).cmp(&(&b.title, b.release)));
    // Their lists are the launchers' menus and would still show the games.
    let stay = gone.iter().filter(|game| listed.contains(game.key.as_str()));
    let stay = stay.filter(|game| !game.files.is_empty()).count();
    plan.notices.extend((stay > 0).then_some(place::Notice::StayListed { games: stay }));
    plan.gone = gone;

    let mut gone_apps = Vec::new();
    for (app, [files, kept]) in by_app {
        let (files, changed) = as_left(&plan.places, records, &files, progress)?;
        let (kept, kept_changed) = as_left(&plan.places, records, &kept, progress)?;
        let kept: Vec<String> = kept.into_iter().chain(kept_changed).collect();
        if files.is_empty() && changed.is_empty() && kept.is_empty() {
            continue;
        }
        let name: String = rules::get(app).map_or(app, |target| &target.name).into();
        let notice = place::Notice::AppGone { app: name.clone(), kept: kept.len() };
        plan.notices.push(notice);
        gone_apps.push(GoneApp {
            app: app.into(),
            name,
            remove: !files.is_empty() && update.remove_apps.iter().any(|one| one == app),
            files,
            changed,
            kept,
        });
    }
    plan.gone_apps = gone_apps;
    Ok(())
}

/// Whether the app kept the first copy of this list before it changed it. Then the list may hold
/// items of the person's that the app merged with its own, and it stays.
fn has_original(folder: &Path, below: &str) -> bool {
    folder.join(KEPT).join("original").join(below).exists()
}

/// Lines of the record: the position of the place, and the path below it.
type Lines<'a> = Vec<(usize, &'a str)>;

/// Whether the app made this file whole, so that nothing of the person's is in it: one of its
/// lists that are its menu, or one of the person's game lists. Not its settings, and not a list
/// that keeps the person's edits.
fn made_whole(app: &str, path: &str) -> bool {
    let Some(target) = rules::get(app) else { return false };
    let is_menu = by_whole_path(target) && target.lists.iter().any(|list| fits(list, path));
    is_menu || target.game_lists.path.as_deref().is_some_and(|list| fits(list, path))
}

/// The files that are there as the app left them, and those that someone changed since. Planned
/// paths, in order.
fn as_left(
    places: &Places,
    records: &Records,
    files: &[(usize, &str)],
    progress: &dyn Progress,
) -> Result<(Vec<String>, Vec<String>)> {
    let (mut left, mut changed) = (Vec::new(), Vec::new());
    for &(at, below) in files {
        progress.check()?;
        let path = places.path_of(at, below);
        let place = places.join(&path);
        let found = match fs::metadata(&place) {
            Ok(found) if found.is_file() => found,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            // A folder, or something that can't be read, is the person's to look at.
            _ => {
                changed.push(path);
                continue;
            }
        };
        match records.own()[at].owner(below, &place, &found, progress)? {
            Owner::App(_) => left.push(path),
            Owner::Someone => changed.push(path),
        }
    }
    left.sort();
    changed.sort();
    Ok((left, changed))
}

/// The games that are new at the destination and those that change, by position. A game that
/// gets a new place there, after a rename, changes. So does one whose entry in a list changes.
fn news(
    plan: &Plan,
    on_card: &HashSet<&str>,
    key_of: &dyn Fn(&super::PlannedGame) -> String,
) -> Result<(Vec<usize>, Vec<usize>)> {
    let mut changed: BTreeSet<usize> = BTreeSet::new();
    let written = plan.files.iter().filter(|file| plan.is_written(file));
    changed.extend(written.clone().filter_map(|file| file.game));
    for list in written.filter(|file| file.what == What::List) {
        changed.extend(in_changed_list(plan, &list.path, &list.source)?);
    }
    let (mut added, mut news) = (Vec::new(), Vec::new());
    for (at, game) in plan.games.iter().enumerate() {
        if game.excluded.is_some() || game.needed {
            continue;
        }
        if game.is_new && !on_card.contains(key_of(game).as_str()) {
            added.push(at);
        } else if game.is_new || changed.contains(&at) {
            news.push(at);
        }
    }
    Ok((added, news))
}

/// The games whose entry is different in the new list. Every game in it, when the list can't be
/// compared entry by entry.
fn in_changed_list(plan: &Plan, path: &str, new: &Source) -> Result<Vec<usize>> {
    let target = &plan.target;
    let in_list = |game: &super::PlannedGame| {
        target.lists.iter().any(|list| write::place(target, list, &game.listed) == path)
    };
    let games = plan.games.iter().enumerate().filter(|(_, game)| in_list(game));
    let entries = |bytes: &[u8]| {
        let list = gamelist::read(bytes, Dialect::of(&target.product)).ok()?;
        let entries = list.entries.into_iter().filter(|entry| !entry.superseded && !entry.folder);
        Some(entries.map(|entry| (entry.file.clone(), entry)).collect::<HashMap<_, _>>())
    };
    let old = fs::read(plan.places.within(path)?).ok();
    let compared = match (target.writer, old, new) {
        (Writer::Gamelist, Some(old), Source::Bytes(new)) => entries(&old).zip(entries(new)),
        _ => None,
    };
    let Some((old, new)) = compared else { return Ok(games.map(|(at, _)| at).collect()) };
    let is_changed =
        |game: &super::PlannedGame| old.get(&game.listed.entry) != new.get(&game.listed.entry);
    Ok(games.filter(|(_, game)| is_changed(game)).map(|(at, _)| at).collect())
}

#[cfg(test)]
mod tests;
