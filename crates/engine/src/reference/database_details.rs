//! Fills empty details of the games from the game databases: genre, year, players, developer,
//! publisher, series and version, and the title of arcade games that have none. A game is found
//! by the entry it was recognised as, and an arcade game by its set name, which is the same in
//! every arcade list. A file name alone fills nothing but the version, see [`versions`]: the game
//! may be another than its name says. Only empty fields are filled: a value of an imported
//! library, an edit and a field that the person cleared all stay. Where databases differ, the
//! first one in the order of [`Reference`] gives the value and the others are kept.

use std::collections::BTreeMap;

use formats::arcade::has_sets;
use formats::model::Field;

use super::arcade_sets::DESCRIPTION;
use super::{Reference, versions};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::database_details::Found;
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

/// What one run filled.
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
    let mut found = Vec::new();
    for (index, game) in games.iter().enumerate() {
        if index % 1000 == 0 {
            progress.check()?;
            progress.report("details", index as u64, games.len() as u64, "");
        }
        let is_set = has_sets(&game.system);
        let name = match is_set {
            true => Some(versions::set_of(&game.file)),
            false => game.recognised.as_ref().map(|known| known.entry.clone()),
        };
        let mut values: BTreeMap<Field, Vec<(String, String)>> = BTreeMap::new();
        let details = name.map(|name| reference.details(&game.system, &[&name])).transpose()?;
        for detail in details.into_iter().flatten() {
            let given = match is_set && detail.key == DESCRIPTION {
                true => versions::of_set(&detail.value),
                false => value_of(&detail.key, &detail.value).into_iter().collect(),
            };
            for (field, value) in given.into_iter().filter(|(field, _)| game.empty.contains(field))
            {
                values.entry(field).or_default().push((detail.database.clone(), value));
            }
        }
        if is_set && let Some(given) = values.get_mut(&Field::Revision) {
            if versions::is_another_set(catalog, reference, game)? {
                given.iter_mut().for_each(|(_, version)| version.push_str(", by file name"));
            }
        } else if !is_set && game.empty.contains(&Field::Revision) {
            values.extend(versions::of_game(game).map(|found| (Field::Revision, vec![found])));
        }
        let release = game.release;
        if !values.is_empty() {
            // One that the person deleted fills nothing. It stays with the others for its Undo.
            let removed = catalog.removed_values(release)?;
            let is_removed = |field: Field, value: &str| {
                removed.iter().any(|(other, gone)| *other == field && gone == value)
            };
            values.retain(|&field, found| {
                found.sort_by_key(|(_, value)| is_removed(field, value));
                !is_removed(field, &found[0].1)
            });
        }
        found.extend(values.into_iter().map(|(field, values)| Found { release, field, values }));
    }
    progress.check()?;
    Ok(found)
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
    let is_year = value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit());
    // MAME writes `199?` for a year it doesn't know, and `<unknown>` for a maker.
    let is_known = match field {
        Field::ReleaseDate => is_year,
        _ => !value.is_empty() && value != "<unknown>",
    };
    is_known.then(|| (field, value.to_string()))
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
