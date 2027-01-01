//! What an added database keeps of each set of an arcade list: its description, its parent and
//! its chip files, which the archives of the vault are compared with. They are rows of
//! `details` under the set's file name. Databases that an earlier version added lack them until
//! their list is read again. Such a list only knows the names of its sets.

use std::collections::HashSet;

use formats::arcade::{SetList, has_sets};
use formats::dat::{Dat, Game, Header, Rom};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

/// The words of the list for a set, such as `Orbit Kite (World, set 2)`.
pub const DESCRIPTION: &str = "description";
/// A [`Set`] as JSON.
pub(super) const SET: &str = "set";
/// A row without a name says that the sets of its list were kept.
const KEPT: &str = "";

/// Name, size, CRC-32 and the name in the parent.
type SetFile = (String, Option<u64>, Option<u32>, Option<String>);

#[derive(Serialize, Deserialize)]
struct Set {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cloneof: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    romof: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bios: bool,
    /// Files that were never dumped are left out.
    files: Vec<SetFile>,
}

/// Keeps the sets of a list. Call it for every list that may be for arcade games.
pub(super) fn write(db: &Connection, list: i64, dat: &Dat) -> rusqlite::Result<()> {
    let mut insert = db.prepare_cached(
        "INSERT INTO details (list_id, name, field, value) VALUES (?1, ?2, ?3, ?4)",
    )?;
    insert.execute(params![list, KEPT, SET, ""])?;
    for game in dat.games.iter().filter(|game| !game.name.is_empty()) {
        let files = game.roms.iter().filter(|rom| !rom.nodump && !rom.optional);
        let set = Set {
            cloneof: game.cloneof.clone(),
            romof: game.romof.clone(),
            bios: game.isbios,
            files: files
                .map(|rom| (rom.name.clone(), rom.size, rom.crc32, rom.merge.clone()))
                .collect(),
        };
        let set = serde_json::to_string(&set).unwrap_or_default();
        insert.execute(params![list, game.name, SET, set])?;
        if !game.description.is_empty() {
            insert.execute(params![list, game.name, DESCRIPTION, game.description])?;
        }
    }
    Ok(())
}

/// The game lists for arcade sets in a database with details: id, name and version.
pub(super) fn lists(db: &Connection) -> rusqlite::Result<Vec<(i64, String, String)>> {
    let mut query = db.prepare_cached("SELECT id, name, version, system FROM lists ORDER BY id")?;
    let rows = query.query_map([], |r| {
        let system: Option<String> = r.get(3)?;
        let is_arcade = system.is_some_and(|system| has_sets(&system));
        Ok(is_arcade.then_some((r.get(0)?, r.get(1)?, r.get(2)?)))
    })?;
    rows.filter_map(Result::transpose).collect()
}

/// Whether the database kept the sets of all its arcade lists, `None` when it has no such list.
pub(super) fn are_kept(db: &Connection) -> rusqlite::Result<Option<bool>> {
    let lists = lists(db)?;
    let mut query = db.prepare_cached("SELECT 1 FROM details WHERE name = ?1 AND list_id = ?2")?;
    let mut all = true;
    for (list, ..) in &lists {
        all &= query.exists(params![KEPT, list])?;
    }
    Ok((!lists.is_empty()).then_some(all))
}

/// The arcade lists of a database, each with those of the named sets that it has and the sets
/// that they rely on.
pub(super) fn read(db: &Connection, names: &[String]) -> rusqlite::Result<Vec<SetList>> {
    let mut query =
        db.prepare_cached("SELECT field, value FROM details WHERE name = ?1 AND list_id = ?2")?;
    let mut found = Vec::new();
    for (list, name, version) in lists(db)? {
        let mut games = Vec::new();
        let mut seen: HashSet<String> = HashSet::from([KEPT.into()]);
        let mut wanted = names.to_vec();
        while let Some(name) = wanted.pop() {
            if seen.contains(&name) {
                continue;
            }
            let rows: Vec<(String, String)> = query
                .query_map(params![name, list], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            if !rows.is_empty() {
                let set = rows.iter().find(|(field, _)| field == SET);
                let set = set.and_then(|(_, json)| serde_json::from_str::<Set>(json).ok());
                let game = game(name.clone(), set);
                wanted.extend(game.cloneof.iter().chain(&game.romof).cloned());
                games.push(game);
            }
            seen.insert(name);
        }
        if !games.is_empty() {
            let header = Header { name, version, ..Header::default() };
            found.push(SetList::new(Dat { header, games }));
        }
    }
    Ok(found)
}

fn game(name: String, set: Option<Set>) -> Game {
    let Some(set) = set else { return Game { name, ..Game::default() } };
    let rom = |(name, size, crc32, merge)| Rom { name, size, crc32, merge, ..Rom::default() };
    Game {
        name,
        cloneof: set.cloneof,
        romof: set.romof,
        isbios: set.bios,
        roms: set.files.into_iter().map(rom).collect(),
        ..Game::default()
    }
}
