//! The title and the version of a game, such as `World, set 2` or `Rev 1, Proto` (D-140): of an
//! arcade set as its list describes it, of another game as the entry that it was recognised as
//! says, or else its file name.

use formats::arcade::{Entry, has_sets};
use formats::model::Field;
use formats::names::{self, title_key};
use formats::paths::file_stem;
use rusqlite::{Connection, params};
use std::collections::BTreeSet;

use super::arcade_sets::{self, DESCRIPTION};
use super::{Reference, unreadable};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::database_details::Unfilled;
use crate::catalog::files::members;
use crate::catalog::questions::{ARCADE_TITLE, NewQuestion, Proposal};
use crate::catalog::releases::ReleaseKind;
use crate::progress::Progress;

/// Stands in the place of a database for a version that the file name gives.
const FILE_NAME: &str = "the file name";

/// The name of the set that an arcade file is.
pub(super) fn set_of(file: &str) -> String {
    file_stem(file).to_lowercase()
}

/// The title and the version that an arcade list's description gives.
pub(super) fn of_set(description: &str) -> Vec<(Field, String)> {
    let (title, version) = names::described(description);
    let title = Some((Field::Title, title)).filter(|(_, title)| !title.is_empty());
    title.into_iter().chain(version.map(|version| (Field::Revision, version))).collect()
}

/// The version of a game that is no arcade set, and who says so. The name of a file whose entry
/// is known says nothing more. Several revisions can have one serial, so that entry is no proof.
pub(super) fn of_game(game: &Unfilled) -> Option<(String, String)> {
    let (by, name) = match &game.recognised {
        Some(known) if known.algo != "serial" => (known.database.clone(), known.entry.as_str()),
        _ => (FILE_NAME.to_string(), file_stem(&game.file)),
    };
    Some((by, names::parse(&format!("{name}.rom"), false).version()?))
}

/// Whether the archive of an arcade game holds another set than its file name says. `false` when
/// its content fits the name, and when no list can tell.
pub(super) fn is_another_set(
    catalog: &Catalog,
    lists: &Reference,
    game: &Unfilled,
) -> Result<bool> {
    let known = catalog.matches(&[game.release])?;
    if known.get(&game.release).is_some_and(|known| known.verified) {
        return Ok(false);
    }
    let releases = catalog.releases(&[game.release])?;
    let part = releases.first().and_then(|game| game.entry().or(game.parts.first()));
    let Some(file) = part.and_then(|part| part.file.as_ref()) else { return Ok(false) };
    let files = catalog.hashes(&[file.id])?.remove(&file.id).map(|all| members(&all));
    let files = files.unwrap_or_default();
    for (db, _) in lists.dbs.iter().zip(&lists.has_details).filter(|(_, has)| **has) {
        if holds_another(db, &set_of(&game.file), &files).map_err(unreadable)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an arcade list has another set that is there in full, with more files than are there
/// of `set`, which lacks some.
fn holds_another(db: &Connection, set: &str, files: &[Entry]) -> rusqlite::Result<bool> {
    let files: BTreeSet<(u32, u64)> = files.iter().map(|file| (file.crc32, file.size)).collect();
    let files = serde_json::to_string(&files).unwrap_or_default();
    let mut description = db.prepare_cached(
        "SELECT value FROM details WHERE name = ?1 AND list_id = ?2 AND field = ?3",
    )?;
    // Entries are named by their description. CROSS JOIN keeps the order: SQLite would go through
    // every entry of the list for each archive.
    let mut held = db.prepare_cached(
        "SELECT e.name, count(*),
           (SELECT count(*) FROM files WHERE entry_id = e.id AND crc32 IS NOT NULL)
         FROM json_each(?1) held
         CROSS JOIN files f ON f.crc32 = held.value ->> 0 AND f.size = held.value ->> 1
         CROSS JOIN entries e ON e.id = f.entry_id WHERE e.list_id = ?2 GROUP BY e.id",
    )?;
    for (list, ..) in arcade_sets::lists(db)? {
        let mut named = description.query(params![set, list, DESCRIPTION])?;
        let Some(named) = named.next()?.map(|row| row.get::<_, String>(0)).transpose()? else {
            continue;
        };
        let held: Vec<(String, i64, i64)> = held
            .query_map(params![files, list], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let (own, others): (Vec<_>, Vec<_>) = held.iter().partition(|(name, ..)| *name == named);
        let is_whole = |(_, there, all): &&(String, i64, i64)| there == all;
        let there = own.iter().map(|(_, there, _)| *there).max().unwrap_or(0);
        if !own.iter().any(is_whole)
            && others.iter().filter(|set| is_whole(set)).any(|(_, more, _)| *more > there)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The titles of the arcade lists for games that have another one, as questions of
/// [`ARCADE_TITLE`]. A title that the person wrote or cleared is never asked about.
pub(super) fn other_titles(
    catalog: &Catalog,
    reference: &Reference,
    progress: &dyn Progress,
) -> Result<Vec<NewQuestion>> {
    let mut asked = Vec::new();
    let sets = catalog.entry_names()?.into_iter().filter(|(_, system, _)| has_sets(system));
    let sets: Vec<i64> = sets.map(|(game, ..)| game).collect();
    for games in sets.chunks(1000) {
        progress.check()?;
        for game in catalog.releases(games)?.iter().filter(|g| g.kind != ReleaseKind::Needed) {
            let Some(title) = game.fields.get(&Field::Title).filter(|t| !t.is_personal()) else {
                continue;
            };
            let Some(part) = game.entry() else { continue };
            let set = set_of(&part.name);
            let details = reference.details(&game.system, &[&set])?;
            let Some(known) = details.into_iter().find(|detail| detail.key == DESCRIPTION) else {
                continue;
            };
            let (value, _) = names::described(&known.value);
            let (key, shown) = (title_key(&value), title_key(title.shown().unwrap_or_default()));
            // A list writes every name of a game: `Orbit Kite / Kite Battle`.
            if key.is_empty()
                || key == shown
                || value.split(" / ").any(|name| title_key(name) == shown)
                || catalog.is_removed_value(game.id, Field::Title, &value)?
            {
                continue;
            }
            asked.push(NewQuestion {
                group: ARCADE_TITLE.into(),
                // Another list with the same title for the set is the same answer.
                subject: format!("{ARCADE_TITLE}:{}:{set}:{key}", game.id),
                release: Some(game.id),
                proposal: Proposal::Field {
                    field: Field::Title,
                    value,
                    raw: None,
                    source: None,
                    matched: None,
                },
            });
        }
    }
    Ok(asked)
}
