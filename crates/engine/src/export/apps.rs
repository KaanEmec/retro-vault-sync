//! Several apps at one destination, such as ES-DE and RetroArch on one card.
//!
//! Each app gets the plan that it would get alone, in the order of the destination's apps, with
//! the launchers that start each game by its whole path last. A later app shares every file that
//! an earlier one puts at the same path with the same bytes, which is then written once. A
//! launcher that starts games by their whole paths takes an earlier app's copy of a game on
//! several files as it is. An app takes no name that an earlier app uses for another file, or
//! that differs only where one of them tells capitals apart: such a game stays behind for it,
//! and a list or other file of its own blocks the export. The record says which apps need each
//! file, so a file goes only once no app at the destination needs it.

use super::journal::{begin_after, ready};
use super::manifest::Manifest;
use super::place::{self, Look, Notice, name_rules};
use super::places::{Places, common_rules};
use super::plan::{draft, finish, target};
use super::records::Read;
use super::report::Report;
use super::write::run;
use super::{Blocker, Plan, PlannedFile, Request, Source, State, What};
use crate::catalog::operations::OperationState;
use crate::file_names::{self, FileSystem, key};
use crate::hash::sha256_of;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::paths::file_name;
use formats::rules::{Target, Writer};
use formats::write;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The plans of the apps at one destination, in the order that they are written.
#[derive(Debug, Clone)]
pub struct Together {
    pub plans: Vec<Plan>,
    /// Files of each plan that an earlier plan writes, by position, with the id of that app.
    shared: Vec<Vec<(usize, String)>>,
}

impl From<Plan> for Together {
    /// An app alone.
    fn from(plan: Plan) -> Together {
        Together { plans: vec![plan], shared: vec![Vec::new()] }
    }
}

/// Plans each app with what the apps before it put there.
pub fn plan(vault: &Vault, requests: Vec<Request>, progress: &dyn Progress) -> Result<Together> {
    let mut looks = Vec::new();
    for request in requests {
        let look = place::look(vault, &request, target(&request)?)?;
        looks.push((request, look));
    }
    plan_looked(vault, looks, progress)
}

/// The same with what each app finds at the destination.
pub(super) fn plan_looked(
    vault: &Vault,
    mut looks: Vec<(Request, Look)>,
    progress: &dyn Progress,
) -> Result<Together> {
    // Those that start games by their whole paths can share the copies of the others.
    looks.sort_by_key(|(_, look)| by_whole_path(&look.target));
    let rules = looks.iter().flat_map(|(_, look)| {
        look.drives.iter().map(|on| name_rules(&on.file_system, &look.target))
    });
    let rules = common_rules(&rules.collect::<Vec<_>>());
    let drives = looks.iter().flat_map(|(_, look)| &look.drives);
    let drives = drives.filter_map(|on| FileSystem::parse(&on.file_system)).collect();
    let mut others = OtherApps { rules, drives, ..OtherApps::default() };
    let (mut drafted, mut shared, mut read) = (Vec::new(), Vec::new(), Read::default());
    for (request, look) in looks {
        let mut one = draft(vault, request, look, &others, &mut read, progress)?;
        shared.push(others.share(&mut one.plan));
        others.add(&one.plan, |_| true);
        drafted.push(one);
    }
    finish(vault, &mut drafted, progress)?;
    let mut plans: Vec<Plan> = drafted.into_iter().map(|one| one.plan).collect();
    // The person's game lists come last.
    let is_list = |file: &PlannedFile| file.what == What::GameList;
    for plan in &mut plans {
        let mut lists = plan.files.iter().filter(|file| is_list(file));
        let clash = lists.find_map(|file| others.clash(plan, &file.path, &fingerprint(file)));
        plan.blockers.extend(clash);
        others.add(plan, is_list);
    }
    Ok(Together { plans, shared })
}

/// Writes the plans one after another, each as an export of its own. Nothing is written while
/// one of them can't go on.
pub fn write(vault: &Vault, together: Together, progress: &dyn Progress) -> Result<Vec<Report>> {
    let operations = begin_all(vault, &together)?;
    write_begun(vault, together, &operations, &mut |_, _| {}, progress)
}

/// Notes an export for each plan, once all of them can go on, so that each app's export is in
/// Activity from the start and can go on by itself after a stop.
pub fn begin_all(vault: &Vault, together: &Together) -> Result<Vec<i64>> {
    for plan in &together.plans {
        ready(vault, plan)?;
    }
    let mut operations = Vec::new();
    for plan in &together.plans {
        operations.push(begin_after(vault, plan, &operations)?);
    }
    Ok(operations)
}

/// Writes the plans that [`begin_all`] noted. `next` hears of each export before it is written.
/// When one stops, those after it are noted as stopped too, and each goes on by itself.
pub fn write_begun(
    vault: &Vault,
    together: Together,
    operations: &[i64],
    next: &mut dyn FnMut(i64, &Plan),
    progress: &dyn Progress,
) -> Result<Vec<Report>> {
    if let Some(blocker) = together.plans.iter().flat_map(|plan| &plan.blockers).next() {
        return Err(Error::Refused(blocker.text()));
    }
    let mut reports = Vec::new();
    let mut plans = together.plans.into_iter().zip(together.shared).zip(operations.iter().copied());
    while let Some(((mut plan, shared), operation)) = plans.next() {
        // An earlier app couldn't write it, so this one tries.
        let mut again = Vec::new();
        for (at, before) in shared {
            let file = &mut plan.files[at];
            if !plan.places.join(&file.path).is_file() {
                file.state = State::New;
                again.push((file.path.clone(), before));
            }
        }
        let (places, rules) = (plan.places.clone(), rules_of(&plan));
        next(operation, &plan);
        match run(vault, plan, operation, progress) {
            Ok(report) => reports.push(report),
            Err(error) => {
                for ((plan, _), operation) in plans {
                    let report = Report::new(&plan);
                    vault.catalog.set_operation(operation, OperationState::Interrupted, &report)?;
                }
                return Err(error);
            }
        }
        note_before(vault, &places, &rules, &again)?;
    }
    Ok(reports)
}

/// Notes in the record that the earlier apps need the files that a later one wrote for them. A
/// stop before that is no harm: the next plan of an earlier app finds its name missing.
fn note_before(
    vault: &Vault,
    places: &Places,
    rules: &[Vec<FileSystem>],
    files: &[(String, String)],
) -> Result<()> {
    for (at, folder) in places.folders().enumerate() {
        let here = files.iter().filter(|(path, _)| places.split(path).0 == at);
        let here: Vec<_> = here.map(|(path, app)| (places.split(path).1, app)).collect();
        if here.is_empty() {
            continue;
        }
        let mut record = Manifest::load(folder, rules.get(at).map_or(&[][..], Vec::as_slice))?;
        here.into_iter().for_each(|(path, app)| record.note_app(path, app));
        record.save(vault.id())?;
    }
    Ok(())
}

/// What the apps planned before this one put at the destination. Keys are whole paths, as the
/// drives tell names apart for every one of the apps.
#[derive(Default)]
pub(super) struct OtherApps {
    rules: Vec<FileSystem>,
    /// Those of the drives alone. Two names that they take for one are one file.
    drives: Vec<FileSystem>,
    files: HashMap<String, Other>,
    /// The folders above them, with the name of the app.
    folders: HashMap<String, String>,
    /// The apps of the games' files, by what their bytes are made from.
    games: HashMap<String, String>,
    /// The file that starts each game on several files, and all its files, by its id. Whole paths.
    copies: HashMap<i64, (String, Vec<PlannedFile>)>,
}

struct Other {
    /// The whole path as it is spelled.
    path: String,
    made_from: String,
    /// Its name, and its id.
    app: String,
    id: String,
    is_written: bool,
}

impl OtherApps {
    fn add(&mut self, plan: &Plan, which: impl Fn(&PlannedFile) -> bool) {
        let files = plan.files.iter().filter(|file| file.state != State::Excluded && which(file));
        for file in files {
            let path = whole(&plan.places, &file.path);
            let key = key(&path, &self.rules);
            for (end, _) in key.match_indices('/').filter(|(end, _)| *end > 0) {
                if !self.folders.contains_key(&key[..end]) {
                    self.folders.insert(key[..end].to_string(), plan.target.name.clone());
                }
            }
            let (made_from, app) = (fingerprint(file), plan.target.name.clone());
            if file.what == What::Game {
                self.games.insert(made_from.clone(), app.clone());
            }
            let (is_written, id) = (plan.is_written(file), plan.target.id.clone());
            self.files.insert(key, Other { path, made_from, app, id, is_written });
        }
        let mut by_game: HashMap<usize, Vec<&PlannedFile>> = HashMap::new();
        for file in plan.files.iter().filter(|file| file.what == What::Game && which(file)) {
            by_game.entry(file.game.unwrap_or(usize::MAX)).or_default().push(file);
        }
        for (at, game_files) in by_game.into_iter().filter(|(_, files)| files.len() > 1) {
            let Some(game) = plan.games.get(at).filter(|game| game.excluded.is_none()) else {
                continue;
            };
            let base = write::place(&plan.target, &plan.target.roms.path, &game.listed);
            let entry = format!("{base}/{}", game.listed.entry);
            // A folder that the launcher shows as a file starts the file of its name inside.
            let inside = format!("{entry}/{}", file_name(&game.listed.entry));
            let is_file = |path: &String| game_files.iter().any(|file| file.path == *path);
            let Some(entry) = [entry, inside].into_iter().find(is_file) else { continue };
            let copy = game_files
                .into_iter()
                .map(|file| PlannedFile { path: whole(&plan.places, &file.path), ..file.clone() });
            let copy = (whole(&plan.places, &entry), copy.collect());
            self.copies.insert(game.release, copy);
        }
    }

    /// The whole path of the file that starts the game, and its files with whole paths, as an
    /// app before put them there. Only for a game on several files.
    pub fn copy_of(&self, release: i64) -> Option<(&str, &[PlannedFile])> {
        let (entry, files) = self.copies.get(&release)?;
        Some((entry, files))
    }

    /// The app that has another file at this path, a file where it needs a folder, or a folder
    /// where it needs a file. `path` is below one of the places.
    pub fn holder(&self, places: &Places, path: &str, made_from: &str) -> Option<&str> {
        // An app alone pays nothing.
        if self.files.is_empty() {
            return None;
        }
        let path = whole(places, path);
        let key = key(&path, &self.rules);
        if let Some(app) = self.folders.get(&key) {
            return Some(app);
        }
        let above = key.match_indices('/').map(|(end, _)| &key[..end]);
        if let Some(other) = above.filter_map(|folder| self.files.get(folder)).next() {
            return Some(&other.app);
        }
        let other = self.files.get(&key)?;
        let on_drive = |path: &str| file_names::key(path, &self.drives);
        let is_one = on_drive(&other.path) == on_drive(&path);
        (!is_one || other.made_from != made_from).then_some(&other.app)
    }

    /// Why the export can't go on with a file at this path.
    fn clash(&self, plan: &Plan, path: &str, made_from: &str) -> Option<Blocker> {
        let app = self.holder(&plan.places, path, made_from)?;
        let (this, shown) = (&plan.target.name, plan.places.shown(path));
        let text = format!(
            "{app} and {this} each need another file at {shown}. Choose another folder for one \
             of them."
        );
        Some(Blocker::OtherFolder { text })
    }

    /// Takes the files that an earlier app writes as this one's, and returns their positions.
    /// Notes a clash of the files that aren't games' and pictures, which only the plan of this
    /// app can leave out with their games, and the games whose files get other names.
    fn share(&self, plan: &mut Plan) -> Vec<(usize, String)> {
        let (mut shared, mut clash) = (Vec::new(), None);
        let mut renamed: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (at, file) in plan.files.iter().enumerate() {
            if file.state == State::Excluded {
                continue;
            }
            let made_from = fingerprint(file);
            if self.holder(&plan.places, &file.path, &made_from).is_some() {
                // Only the first, as the others need the same answer.
                clash = clash.or_else(|| self.clash(plan, &file.path, &made_from));
                continue;
            }
            let path = whole(&plan.places, &file.path);
            match self.files.get(&key(&path, &self.rules)) {
                Some(other) if other.is_written => shared.push((at, other.id.clone())),
                Some(_) => {}
                None if file.what == What::Game => {
                    if let Some(app) = self.games.get(&file.made_from) {
                        renamed.entry(app).or_default().extend(file.game);
                    }
                }
                None => {}
            }
        }
        for (at, _) in &shared {
            let file = &mut plan.files[*at];
            (file.state, file.reason) = (State::Identical, None);
        }
        let renamed = renamed.into_iter().map(|(app, games)| (app.to_string(), games.len()));
        plan.notices.extend(renamed.map(|(app, games)| Notice::NotShared { games, app }));
        plan.blockers.extend(clash);
        shared
    }
}

/// What tells the bytes of a file apart. A list has its bytes already.
fn fingerprint(file: &PlannedFile) -> String {
    match (file.what, &file.source) {
        (What::List | What::GameList, Source::Bytes(bytes)) => sha256_of(bytes),
        _ => file.made_from.clone(),
    }
}

/// The rules of names at each place of a plan.
pub(super) fn rules_of(plan: &Plan) -> Vec<Vec<FileSystem>> {
    plan.drives.iter().map(|on| name_rules(&on.file_system, &plan.target)).collect()
}

/// Whether the launcher starts each game by its whole path, and so needs no folder of its own.
pub(super) fn by_whole_path(target: &Target) -> bool {
    matches!(target.writer, Writer::Playlist | Writer::SteamRomManager)
}

/// The path of a planned file as the computer names it, with `/`.
pub(super) fn whole(places: &Places, path: &str) -> String {
    places.join(path).to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests;
