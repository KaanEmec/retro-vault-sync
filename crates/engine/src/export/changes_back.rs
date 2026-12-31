//! Brings back what changed at a remembered destination: favourites, play counts, play time, the
//! last time played and titles, only of the games that the card's own record says this vault put
//! there. It reads the destination and never writes to it.
//!
//! Counts add up over destinations. The vault notes what each one showed last and adds only what
//! was played there since, so two updates in a row count it once. A count that went down, after
//! a reset or on a card from a backup, adds nothing. Where a list has no value, or no entry for a
//! chosen game, the next export writes the vault's, so that counts as shown. A title is never
//! taken by itself: one that the export didn't make becomes a question. All of it is one change,
//! which Undo takes back.

use super::places::Places;
use super::records::Records;
use super::{Plan, PlannedGame, Request, lists, place, plan, update};
use crate::catalog::edits::FieldValue;
use crate::catalog::questions::{DESTINATION_TITLE, NewQuestion, Proposal};
use crate::catalog::seen::Seen;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::gamelist::{self, Dialect};
use formats::minui::parse_map;
use formats::model::{ExportGame, Field, Fields};
use formats::paths::file_name;
use formats::rules::{Target, Writer};
use formats::write::{Kept, kept, listed_as};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

const BATCH: usize = 1000;

/// What can come back, in the order of the report.
const BACK: [Field; 5] =
    [Field::Favorite, Field::PlayCount, Field::PlayTime, Field::LastPlayed, Field::Title];

/// What came back from one destination.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Brought {
    /// Games whose favourite mark changed.
    pub favourites: usize,
    /// Games with plays or play time added, or played later than the vault knew.
    pub played: usize,
    /// New questions about titles changed there.
    pub titles: usize,
    /// What the destination can't give back: its rule file has no place for it, or the app
    /// can't read where it is kept.
    pub cannot: Vec<Field>,
    /// Lists there that can't be read, as the person names them. Nothing came back from them.
    pub unreadable: Vec<String>,
}

/// The lists at a destination and the games that the card's own record names for this vault.
pub struct Lists {
    ours: HashSet<String>,
    files: HashMap<String, ListFile>,
}

enum ListFile {
    Missing,
    Unreadable,
    Bytes(Vec<u8>),
}

/// Brings back the changes of a remembered destination on their own. An update does the same
/// before it is planned. Refused when the card isn't the one that was written to last.
pub fn bring(vault: &Vault, destination: i64, progress: &dyn Progress) -> Result<Brought> {
    // The warnings about arcade sets don't matter here.
    let request = Request { arcade_list: None, ..update::request(vault, destination)? };
    // The plan checks the card's mark first.
    let plan = plan::plan(vault, request, progress)?;
    let lists = Lists::read(vault, &plan, progress)?;
    take(vault, &plan, &lists, progress)
}

impl Lists {
    /// Reads the card's record and the lists that the plan's games are in.
    pub fn read(vault: &Vault, plan: &Plan, progress: &dyn Progress) -> Result<Lists> {
        let target = &*plan.target;
        let mut lists = Lists { ours: HashSet::new(), files: HashMap::new() };
        if readable(target).is_empty() {
            return Ok(lists);
        }
        let rules: Vec<_> =
            plan.drives.iter().map(|on| place::name_rules(&on.file_system, target)).collect();
        let records = Records::load(&plan.places, target, &rules)?;
        let ours = format!("{}/", vault.id());
        for manifest in records.own() {
            let games = manifest.newest_all().flat_map(|entry| entry.games.split(' '));
            lists.ours.extend(games.filter(|game| game.starts_with(&ours)).map(String::from));
        }
        for game in plan.included() {
            for path in in_lists(target, game) {
                if let Entry::Vacant(new) = lists.files.entry(path) {
                    progress.check()?;
                    let file = read_list(&plan.places, new.key());
                    new.insert(file);
                }
            }
        }
        Ok(lists)
    }
}

fn read_list(places: &Places, path: &str) -> ListFile {
    match lists::read(places, path) {
        Ok(Some(bytes)) => ListFile::Bytes(bytes),
        Ok(None) => ListFile::Missing,
        Err(_) => ListFile::Unreadable,
    }
}

/// The lists that may name a game, the one that the launcher reads first.
fn in_lists<'a>(target: &'a Target, game: &'a PlannedGame) -> impl Iterator<Item = String> + 'a {
    target.lists.iter().map(|list| formats::write::place(target, list, &game.listed))
}

/// What the lists that the app can read keep of what can come back.
fn readable(target: &Target) -> Vec<Field> {
    let in_xml = target.lists.iter().any(|list| list.ends_with(".xml"));
    let held = |field: &Field| match target.writer {
        Writer::Minui => *field == Field::Title,
        _ if in_xml => target.fields.get(field).is_some_and(|rule| rule.file.is_none()),
        _ => false,
    };
    BACK.into_iter().filter(held).collect()
}

/// The fields of each entry of a list, by the file that it names. `None` when it can't be read.
fn entries(target: &Target, bytes: &[u8]) -> Option<HashMap<String, Fields>> {
    if target.writer == Writer::Minui {
        let lines = parse_map(bytes).into_iter();
        return Some(lines.map(|line| (line.file, [(Field::Title, line.title)].into())).collect());
    }
    let list = gamelist::read(bytes, Dialect::of(&target.product)).ok()?;
    let entries = list.entries.into_iter().filter(|entry| !entry.superseded && !entry.folder);
    Some(entries.map(|entry| (entry.file, entry.fields)).collect())
}

/// Compares the vault with what the lists show of this vault's games and takes what changed
/// there, as one change.
pub fn take(vault: &Vault, plan: &Plan, lists: &Lists, progress: &dyn Progress) -> Result<Brought> {
    let Some(destination) = plan.request.update.as_ref().map(|update| update.destination) else {
        return Err(Error::Refused("only a remembered destination gives changes back".into()));
    };
    let target = &*plan.target;
    let fields = readable(target);
    let mut brought = Brought {
        cannot: BACK.into_iter().filter(|field| !fields.contains(field)).collect(),
        ..Brought::default()
    };
    if fields.is_empty() {
        return Ok(brought);
    }
    let mut parsed: HashMap<&str, Option<HashMap<String, Fields>>> = HashMap::new();
    for (path, file) in &lists.files {
        progress.check()?;
        let found = match file {
            ListFile::Missing => continue,
            ListFile::Unreadable => None,
            ListFile::Bytes(bytes) => entries(target, bytes),
        };
        if found.is_none() {
            brought.unreadable.push(plan.places.shown(path));
        }
        parsed.insert(path, found);
    }
    brought.unreadable.sort();

    // Each game with what the list that the launcher reads has of it. `None` when no list has
    // it, or it isn't this vault's game there.
    let ours = format!("{}/", vault.id());
    let mut there: Vec<(&PlannedGame, Option<&Fields>)> = Vec::new();
    for game in plan.included() {
        let in_use = in_lists(target, game).find_map(|path| parsed.get(path.as_str()));
        let entries = match in_use {
            Some(None) => continue,
            Some(Some(entries)) => Some(entries),
            None => None,
        };
        let key = format!("{ours}{}/{}", game.release, game.added_at);
        let file = listed_as(target, &game.listed.entry);
        let file = if target.writer == Writer::Minui { file_name(file) } else { file };
        let entry = entries.filter(|_| lists.ours.contains(&key)).and_then(|e| e.get(file));
        there.push((game, entry));
    }

    let mut changes = Changes {
        target,
        fields: &fields,
        destination,
        taken: Vec::new(),
        seen: Vec::new(),
        asked: Vec::new(),
        favourites: 0,
        played: 0,
    };
    for batch in there.chunks(BATCH) {
        progress.check()?;
        let ids: Vec<i64> = batch.iter().map(|(game, _)| game.release).collect();
        let values = vault.catalog.details(&ids, &fields)?;
        let seen = vault.catalog.seen(destination, &ids)?;
        for &(game, entry) in batch {
            let vault = |field| values.get(&(game.release, field));
            let last = seen.get(&game.release).copied().unwrap_or_default();
            changes.compare(game, entry, &vault, last);
        }
    }
    let Changes { taken, seen, asked, favourites, played, .. } = changes;
    brought.titles = vault.catalog.bring_back(destination, &taken, &seen, &asked)?;
    (brought.favourites, brought.played) = (favourites, played);
    Ok(brought)
}

struct Changes<'t> {
    target: &'t Target,
    fields: &'t [Field],
    destination: i64,
    taken: Vec<(i64, Field, String)>,
    seen: Vec<(i64, Seen)>,
    asked: Vec<NewQuestion>,
    favourites: usize,
    played: usize,
}

impl Changes<'_> {
    /// What changed of one game. `entry` is `None` when the destination doesn't show it: the
    /// next export writes the vault's values there.
    fn compare<'a>(
        &mut self,
        game: &PlannedGame,
        entry: Option<&Fields>,
        vault: &dyn Fn(Field) -> Option<&'a FieldValue>,
        last: Seen,
    ) {
        let (target, fields, destination) = (self.target, self.fields, self.destination);
        let release = game.release;
        let shown = |field| vault(field).and_then(FieldValue::shown);
        let there = |field| entry.and_then(|entry: &Fields| entry.get(&field)).map(String::as_str);
        let mut seen = Seen::default();
        let mut played = false;

        if fields.contains(&Field::Favorite) {
            let ours = is_true(shown(Field::Favorite));
            // A launcher leaves out a mark that isn't set.
            let mark = entry.map(|_| is_true(there(Field::Favorite)));
            let changed = mark.filter(|mark| *mark != last.favorite.unwrap_or(ours));
            let new = match changed {
                Some(mark) if mark != ours => {
                    self.taken.push((release, Field::Favorite, mark.to_string()));
                    self.favourites += 1;
                    mark
                }
                _ => ours,
            };
            seen.favorite = Some(mark.unwrap_or(new));
        }
        for (field, slot) in
            [(Field::PlayCount, &mut seen.play_count), (Field::PlayTime, &mut seen.play_time)]
        {
            if !fields.contains(&field) {
                continue;
            }
            let ours = number(shown(field)).unwrap_or(0);
            let count = number(there(field));
            let since = count.map_or(0, |count| count - last_of(&last, field).unwrap_or(ours));
            let new = if since > 0 {
                let new = ours.saturating_add(since);
                self.taken.push((release, field, new.to_string()));
                played = true;
                new
            } else {
                ours
            };
            // Without a value there, the next export writes the vault's.
            *slot = Some(count.unwrap_or(new));
        }
        if fields.contains(&Field::LastPlayed)
            && let Some(when) = there(Field::LastPlayed).filter(|when| !when.is_empty())
            && Some(when) > shown(Field::LastPlayed)
        {
            self.taken.push((release, Field::LastPlayed, when.to_string()));
            played = true;
        }
        self.played += usize::from(played);
        if fields.contains(&Field::Title)
            && let Some(title) = there(Field::Title).filter(|title| !title.trim().is_empty())
            && !is_echo(target, game, vault(Field::Title), title)
        {
            self.asked.push(NewQuestion {
                group: DESTINATION_TITLE.into(),
                subject: format!("{DESTINATION_TITLE}:{destination}:{release}:{title}"),
                release: Some(release),
                proposal: Proposal::Field {
                    field: Field::Title,
                    value: title.into(),
                    raw: None,
                    source: None,
                    matched: None,
                },
            });
        }
        self.seen.push((release, seen));
    }
}

fn last_of(last: &Seen, field: Field) -> Option<i64> {
    if field == Field::PlayCount { last.play_count } else { last.play_time }
}

fn is_true(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

fn number(value: Option<&str>) -> Option<i64> {
    value?.parse().ok().filter(|count| *count >= 0)
}

/// Whether the export itself made this title of the vault's, now or before an edit: the vault's
/// title, the one that the export gives the game, or what the launcher makes of either.
fn is_echo(target: &Target, game: &PlannedGame, ours: Option<&FieldValue>, there: &str) -> bool {
    let vault = ours.into_iter().flat_map(|ours| [ours.shown(), ours.imported.as_deref()]);
    let listed = game.listed.fields.get(&Field::Title).map(String::as_str);
    let mut titles = vault.flatten().chain(listed).chain([game.title.as_str()]);
    titles.any(|title| {
        let made = || {
            let fields = [(Field::Title, title.to_string())].into();
            let game = ExportGame { fields, ..game.listed.clone() };
            matches!(kept(target, &game, Field::Title), Kept::As(shown) if shown == there)
        };
        title == there || made()
    })
}

#[cfg(test)]
mod tests;
