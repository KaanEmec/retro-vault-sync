//! Filling empty details of every game from a database that knows all of them, taking the run
//! back, and finding, offering and taking better values than those that a library gave.

use crate::measure::Results;
use crate::{Result, expect};
use engine::catalog::questions::{Proposal, Question, QuestionState};
use engine::reference::Reference;
use engine::reference::database_details::{FIELDS, better, fill, offer};
use engine::reference::database_files::{add, files, read};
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
            "game (\n\tcomment \"{}\"\n\tgenre \"Racing\"\n\treleaseyear \"1994-05-02\"\n\tusers 2\n\t\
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
    let add_database = |name: &str| -> Result<()> {
        fixtures::write(folder, name, &fixtures::zip(&members));
        let database = read(&folder.join(name), &databases, &())?;
        add(database, &databases, &BTreeMap::new(), None)?;
        Ok(())
    };
    add_database("details.zip")?;
    let (reference, broken) = Reference::open_all(&files(&databases)?);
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
    expect("games still to fill", catalog.unfilled(&FIELDS)?.len() >= known, true)?;

    // A library gives every game all six details, and knows only the year of the release. Both
    // databases know the day, so each game has one better value: the most that one detail can have.
    let library = catalog.add_source("es-de", None, "/speed")?;
    let db = rusqlite::Connection::open(vault.root().join(engine::catalog::FILE_NAME))?;
    let had = ["Racing", "1994", "1-2", "Studio", "House", "Series"];
    for (field, value) in FIELDS.iter().zip(had) {
        db.execute(
            "INSERT OR REPLACE INTO release_fields (release_id, field, imported, source_id)
             SELECT release_id, ?1, ?2, ?3 FROM matches WHERE database = 'speed'",
            (field.as_str(), value, library),
        )?;
    }
    drop(db);
    add_database("more details.zip")?;
    drop(reference);
    let (reference, broken) = Reference::open_all(&files(&databases)?);
    expect("databases that can't be read", broken.len(), 0)?;
    let found = results.time("details: find better ones in 2 databases", 30_000, 3, |_| {
        Ok(better(catalog, &reference, &())?)
    })?;
    expect("better details", found.len(), known)?;
    let offered = results.time("details: offer them in Needs attention", 60_000, 2, |_| {
        Ok(offer(catalog, &reference, &())?)
    })?;
    expect("offered details", offered.fields, known)?;
    let open = results.time("details: read what is offered", 5000, 3, |_| {
        Ok(catalog.questions(QuestionState::Open)?)
    })?;
    let better = |question: &&Question| matches!(question.proposal, Proposal::Better { .. });
    let ids: Vec<i64> = open.iter().filter(better).map(|question| question.id).collect();
    expect("questions about better details", ids.len(), known)?;
    results.time("details: take all of them", 60_000, 1, |_| {
        Ok(catalog.answer(&ids, QuestionState::Accepted)?)
    })?;
    let change = catalog.last_change()?.ok_or("the answers can't be undone")?;
    results.time("details: undo the answers", 60_000, 1, |_| {
        Ok(engine::manage::undo(vault, change.id)?)
    })
}
