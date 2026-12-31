//! Filling empty details of every game from a database that knows all of them, and taking the
//! run back.

use crate::measure::Results;
use crate::{Result, expect};
use engine::reference::Reference;
use engine::reference::database_details::{FIELDS, fill};
use engine::reference::database_files::{add, read};
use engine::vault::Vault;
use formats::paths::file_stem;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

/// Tells which list belongs to which console: `source, list, system, download`.
const LISTS: &str = include_str!("../../../data/gamedb/lists.tsv");

pub fn work(vault: &Vault, folder: &Path, results: &mut Results) -> Result<()> {
    let catalog = &vault.catalog;
    // Every game lacks these details again, as after an import from a folder of files.
    let fields: Vec<String> = FIELDS.iter().map(|field| format!("'{field}'")).collect();
    let db = rusqlite::Connection::open(vault.root().join(engine::catalog::FILE_NAME))?;
    db.execute(&format!("DELETE FROM release_fields WHERE field IN ({})", fields.join(", ")), [])?;

    // One list in libretro's shape for each console, naming each game by its file, and each
    // game recognised as the entry of its name.
    let list_of = |system: &str| {
        let row = LISTS.lines().map(|line| line.split('\t').collect::<Vec<_>>());
        row.filter(|row| row.len() > 2 && row[2] == system).map(|row| row[1].to_string()).next()
    };
    let mut lists: BTreeMap<String, String> = BTreeMap::new();
    let mut known = 0;
    let insert = db.unchecked_transaction()?;
    for game in catalog.unfilled(&FIELDS)? {
        let Some(list) = list_of(&game.system) else { continue };
        let text = lists
            .entry(list.clone())
            .or_insert_with(|| format!("clrmamepro (\n\tname \"{list}\"\n)\n\n"));
        writeln!(
            text,
            "game (\n\tcomment \"{}\"\n\tgenre \"Racing\"\n\treleaseyear \"1994\"\n\tusers 2\n\t\
             developer \"Studio\"\n\tpublisher \"House\"\n\tfranchise \"Series\"\n\t\
             rom ( crc 00000001 )\n)\n",
            file_stem(&game.file)
        )?;
        insert.execute(
            "INSERT OR REPLACE INTO matches (release_id, database, list, version, entry, algo,
               verified) VALUES (?1, 'speed', ?2, '1', ?3, 'sha1', 1)",
            (game.release, &list, file_stem(&game.file)),
        )?;
        known += 1;
    }
    insert.commit()?;
    drop(db);
    let members: Vec<(String, &[u8])> =
        lists.iter().map(|(list, text)| (format!("{list}.dat"), text.as_bytes())).collect();
    let members: Vec<(&str, &[u8])> =
        members.iter().map(|(name, text)| (name.as_str(), *text)).collect();
    let databases = folder.join("databases");
    fixtures::write(folder, "details.zip", &fixtures::zip(&members));
    add(read(&folder.join("details.zip"), &databases, &())?, &databases, &BTreeMap::new())?;
    let (reference, broken) = Reference::open_all(&folder.join("none.sqlite"), &databases);
    expect("databases that can't be read", broken.len(), 0)?;

    let filled = results.time("details: fill 6 details of each game", 60_000, 1, |_| {
        Ok(fill(catalog, &reference, &())?)
    })?;
    expect("games with filled details", filled.games, known)?;
    expect("filled details", filled.fields, known * FIELDS.len())?;
    let change = catalog.last_change()?.ok_or("the run can't be undone")?;
    results.time("details: undo the run", 30_000, 1, |_| {
        Ok(engine::manage::undo(vault, change.id)?)
    })?;
    expect("games still to fill", catalog.unfilled(&FIELDS)?.len() >= known, true)
}
