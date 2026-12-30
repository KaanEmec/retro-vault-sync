//! Fills empty details of the games from the game databases: genre, year, players, developer,
//! publisher and series. A game is found by the entry it was recognised as and by the name of
//! its file, so an arcade game by its set name. Only empty fields are filled: a value of an
//! imported library, an edit and a field that the person cleared all stay. Where databases
//! differ, the first one in the order of [`Reference`] gives the value and the others are kept.

use std::collections::BTreeMap;

use formats::model::Field;
use formats::paths::file_stem;

use super::Reference;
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

/// What one run filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Filled {
    pub games: usize,
    pub fields: usize,
}

/// Fills the empty details of every game, as one change that Undo takes back. Nothing is
/// written before the databases were read for all games, so a stopped run fills nothing.
pub fn fill(catalog: &Catalog, reference: &Reference, progress: &dyn Progress) -> Result<Filled> {
    let games = catalog.unfilled(&FIELDS)?;
    let mut found = Vec::new();
    for (index, game) in games.iter().enumerate() {
        if index % 1000 == 0 {
            progress.check()?;
            progress.report("details", index as u64, games.len() as u64, "");
        }
        let file = file_stem(&game.file);
        let entry = game.entry.as_deref().filter(|entry| *entry != file);
        let names: Vec<&str> = entry.into_iter().chain([file]).collect();
        let mut values: BTreeMap<Field, Vec<(String, String)>> = BTreeMap::new();
        for detail in reference.details(&game.system, &names)? {
            if let Some((field, value)) = value_of(&detail.key, &detail.value)
                && game.empty.contains(&field)
            {
                values.entry(field).or_default().push((detail.database, value));
            }
        }
        let release = game.release;
        found.extend(values.into_iter().map(|(field, values)| Found { release, field, values }));
    }
    progress.check()?;
    let fields = catalog.fill_from_databases(&found)?;
    let mut games: Vec<i64> = found.iter().map(|found| found.release).collect();
    games.dedup();
    Ok(Filled { games: games.len(), fields })
}

/// The field and the value in the app's form, for a detail as a list writes it: libretro's
/// keys, MAME's, and the sections of catver.ini, genre.ini and nplayers.ini.
fn value_of(key: &str, value: &str) -> Option<(Field, String)> {
    let value = value.trim();
    let field = match key {
        "genre" | "Category" => Field::Genre,
        "users" | "players" | "NPlayers" => return Some((Field::Players, players(value)?)),
        "releaseyear" | "year" => Field::ReleaseDate,
        "developer" | "manufacturer" => Field::Developer,
        "publisher" => Field::Publisher,
        "franchise" => Field::Series,
        _ => return None,
    };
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
