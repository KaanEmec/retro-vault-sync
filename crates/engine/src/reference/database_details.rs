//! Fills empty details of the games from the game databases: genre, year, players, developer,
//! publisher, series and version, and the title of arcade games that have none. A game is found
//! by the entry it was recognised as, and an arcade game by its set name, which is the same in
//! every arcade list. A file name alone fills nothing but the version, see [`versions`]: the game
//! may be another than its name says. Only empty fields are filled: a value of an imported
//! library, an edit and a field that the person cleared all stay. Where databases differ, the
//! best value is taken, as [`best_details`] decides, and the others are kept. A title and a
//! version are never compared: the first database in the order of [`Reference`] gives them.
//!
//! [`better`] finds values that are better than those the vault has, and [`offer`] puts them into
//! Needs attention when the person asks. Nothing is replaced until they say so there.

use std::collections::{BTreeMap, HashSet};

use formats::arcade::has_sets;
use formats::model::Field;

use super::arcade_sets::DESCRIPTION;
use super::best_details::{self, Meaning, Said, source_of};
use super::{Reference, database_files, versions};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::database_details::{Found, Impersonal, Unfilled};
use crate::catalog::questions::{BETTER_DETAIL, NewQuestion, Proposal};
use crate::progress::Progress;

#[cfg(test)]
mod tests;

/// The details that databases fill.
pub const FIELDS: [Field; 6] = [
    Field::Genre,
    Field::ReleaseDate,
    Field::Players,
    Field::Developer,
    Field::Publisher,
    Field::Series,
];

/// What the description of an arcade set gives.
pub const OF_SETS: [Field; 2] = [Field::Title, Field::Revision];

/// What one run filled, or offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Filled {
    pub games: usize,
    pub fields: usize,
    /// Titles of arcade lists that now wait as questions, because the games have others.
    pub titles: usize,
}

/// Fills the empty details of every game, as one change that Undo takes back. Nothing is
/// written before the databases were read for all games, so a stopped run fills nothing.
pub fn fill(catalog: &Catalog, reference: &Reference, progress: &dyn Progress) -> Result<Filled> {
    let found = find(catalog, reference, None, progress)?;
    let titles = versions::other_titles(catalog, reference, progress)?;
    let (games, fields, titles) = catalog.fill_from_databases(&found, &titles)?;
    Ok(Filled { games, fields, titles })
}

/// What the databases say of the empty details of the games, or only of `only`.
pub fn find(
    catalog: &Catalog,
    reference: &Reference,
    only: Option<&[i64]>,
    progress: &dyn Progress,
) -> Result<Vec<Found>> {
    let mut games = catalog.unfilled(&[&FIELDS[..], &OF_SETS].concat())?;
    if let Some(only) = only {
        let only: std::collections::HashSet<&i64> = only.iter().collect();
        games.retain(|game| only.contains(&game.release));
    }
    let order = database_files::chosen_order(catalog)?;
    let mut found = Vec::new();
    for_each(&games, progress, |game| {
        let release = game.release;
        let mut said = said_of(reference, game, &order)?;
        said.retain(|field, _| game.empty.contains(field));
        if let Some(given) = said.get_mut(&Field::Revision) {
            if versions::is_another_set(catalog, reference, game)? {
                given.iter_mut().for_each(|said| said.value.push_str(", by file name"));
            }
        } else if !has_sets(&game.system) && game.empty.contains(&Field::Revision) {
            let version = versions::of_game(game).map(|(database, value)| {
                (Field::Revision, vec![Said { database, value, source: None, place: None }])
            });
            said.extend(version);
        }
        if said.is_empty() {
            return Ok(());
        }
        let removed = catalog.removed_values(release)?;
        for (field, mut said) in said {
            // One that the person deleted fills nothing. It stays with the others for its Undo.
            let gone = take_removed(field, &mut said, &removed);
            if !said.is_empty() {
                if FIELDS.contains(&field) {
                    best_details::sort(field, &mut said);
                }
                let values = said.into_iter().chain(gone).map(|said| (said.database, said.value));
                found.push(Found { release, field, values: values.collect() });
            }
        }
        Ok(())
    })?;
    Ok(found)
}

/// A detail for which the databases have a better value than the vault.
#[derive(Debug, Clone, PartialEq)]
pub struct Better {
    pub release: i64,
    pub field: Field,
    /// What the vault has.
    pub shown: String,
    /// The databases whose value agrees with the better one, the one that gives it first.
    pub by: Vec<String>,
    /// What every database says, as `(database, value)`, the better one first.
    pub values: Vec<(String, String)>,
}

/// The details of every game for which the databases know a better value, and changes nothing.
/// A detail that the person edited or cleared is left out, and so is a value they deleted.
pub fn better(
    catalog: &Catalog,
    reference: &Reference,
    progress: &dyn Progress,
) -> Result<Vec<Better>> {
    let games = catalog.games_for_databases(&FIELDS)?;
    let shown = catalog.impersonal_values()?;
    let order = database_files::chosen_order(catalog)?;
    let mut found = Vec::new();
    for_each(&games, progress, |game| {
        let Some(shown) = shown.get(&game.release) else { return Ok(()) };
        let mut said = said_of(reference, game, &order)?;
        for Impersonal { field, value: shown, is_library } in shown {
            let (field, is_library) = (*field, *is_library);
            if !best_details::is_compared(field) {
                continue;
            }
            let Some(mut said) = said.remove(&field) else { continue };
            // Few games have one, and asking for each would take as long as all the rest.
            if best_details::better(field, shown, is_library, &said).is_none() {
                continue;
            }
            let gone = take_removed(field, &mut said, &catalog.removed_values(game.release)?);
            let Some(at) = best_details::better(field, shown, is_library, &said) else { continue };
            let best = said.remove(at);
            best_details::sort(field, &mut said);
            said.insert(0, best);
            let meaning = Meaning::of(field, &said[0].value);
            let agree =
                said.iter().filter(|other| meaning.agrees(&Meaning::of(field, &other.value)));
            let mut by: Vec<String> = Vec::new();
            for said in agree {
                if !by.contains(&said.database) {
                    by.push(said.database.clone());
                }
            }
            let values = said.into_iter().chain(gone).map(|said| (said.database, said.value));
            found.push(Better {
                release: game.release,
                field,
                shown: shown.clone(),
                by,
                values: values.collect(),
            });
        }
        Ok(())
    })?;
    Ok(found)
}

/// Offers the better values in Needs attention, in place of those that waited there. The same
/// value is never offered again for a game that refused it. Returns what waits now.
pub fn offer(catalog: &Catalog, reference: &Reference, progress: &dyn Progress) -> Result<Filled> {
    let found = better(catalog, reference, progress)?;
    let questions: Vec<_> = found
        .into_iter()
        .map(|Better { release, field, shown, by, values }| {
            let value = values[0].1.clone();
            let meaning = Meaning::of(field, &value).key();
            let question = NewQuestion {
                group: format!("{BETTER_DETAIL}:{field}"),
                subject: format!("{BETTER_DETAIL}:{release}:{field}:{meaning}"),
                release: Some(release),
                proposal: Proposal::Better { field, shown, value, by },
            };
            (question, values)
        })
        .collect();
    let asked = catalog.offer_better(&questions)?;
    let games: HashSet<&i64> = asked.iter().collect();
    Ok(Filled { games: games.len(), fields: asked.len(), titles: 0 })
}

fn for_each(
    games: &[Unfilled],
    progress: &dyn Progress,
    mut work: impl FnMut(&Unfilled) -> Result<()>,
) -> Result<()> {
    for (index, game) in games.iter().enumerate() {
        if index % 1000 == 0 {
            progress.check()?;
            progress.report("details", index as u64, games.len() as u64, "");
        }
        work(game)?;
    }
    progress.check()
}

/// What the databases say of a game. `order` is the person's order of the databases.
fn said_of(
    reference: &Reference,
    game: &Unfilled,
    order: &[String],
) -> Result<BTreeMap<Field, Vec<Said>>> {
    let mut all: BTreeMap<Field, Vec<Said>> = BTreeMap::new();
    let is_set = has_sets(&game.system);
    let name = match is_set {
        true => Some(versions::set_of(&game.file)),
        false => game.recognised.as_ref().map(|known| known.entry.clone()),
    };
    let Some(name) = name else { return Ok(all) };
    for detail in reference.details(&game.system, &[&name])? {
        let given = match is_set && detail.key == DESCRIPTION {
            true => versions::of_set(&detail.value),
            false => value_of(&detail.key, &detail.value).into_iter().collect(),
        };
        for (field, value) in given {
            all.entry(field).or_default().push(Said {
                source: source_of(&detail.list, &detail.key),
                place: order.iter().position(|id| *id == detail.id),
                database: detail.database.clone(),
                value,
            });
        }
    }
    Ok(all)
}

/// Takes out the values that the person deleted from the detail's alternatives.
fn take_removed(field: Field, said: &mut Vec<Said>, removed: &[(Field, String)]) -> Vec<Said> {
    said.extract_if(.., |said| removed.iter().any(|(of, gone)| *of == field && *gone == said.value))
        .collect()
}

/// The field that a detail fills, by the key that a list gives it: libretro's keys, MAME's, and
/// the sections of catver.ini, genre.ini and nplayers.ini.
pub(super) fn field_of(key: &str) -> Option<Field> {
    Some(match key {
        "genre" | "Category" => Field::Genre,
        "users" | "players" | "NPlayers" => Field::Players,
        "releaseyear" | "year" => Field::ReleaseDate,
        "developer" | "manufacturer" => Field::Developer,
        "publisher" => Field::Publisher,
        "franchise" => Field::Series,
        _ => return None,
    })
}

/// The field and the value in the app's form, for a detail as a list writes it.
fn value_of(key: &str, value: &str) -> Option<(Field, String)> {
    let value = value.trim();
    let field = field_of(key)?;
    if field == Field::Players {
        return Some((field, players(value)?));
    }
    // MAME writes `199?` for a year it doesn't know, `<unknown>` for a maker, and `bootleg` or
    // `hack`, sometimes with a name in brackets, where nobody has the rights.
    let is_known = match field {
        Field::ReleaseDate => is_date(value),
        Field::Developer => {
            let word = value.split(" (").next().unwrap_or_default();
            !["", "<unknown>", "bootleg", "hack"].contains(&word)
        }
        _ => !value.is_empty(),
    };
    is_known.then(|| (field, value.to_string()))
}

/// A year, or a date such as `1991-07-15` or `1991-07`.
fn is_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
    [&[4][..], &[4, 2], &[4, 2, 2]].contains(&&lengths[..])
        && parts.iter().all(|part| part.bytes().all(|b| b.is_ascii_digit()))
}

/// `2` from libretro and MAME, `2P sim` from nplayers.ini, as `1-2`. Nothing for `???` or
/// `Non-arcade`.
fn players(value: &str) -> Option<String> {
    let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
    match digits.parse::<u32>().ok()? {
        0 => None,
        1 => Some("1".into()),
        most => Some(format!("1-{most}")),
    }
}
