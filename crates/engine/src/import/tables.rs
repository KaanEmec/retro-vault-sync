//! Libraries in SQLite, read from a copy. A launcher that is open can go on with its own file,
//! and nothing beside it changes.

use crate::error::IoPath;
use crate::{Error, Result};
use formats::read::database::{Database, Row};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The database, and the files beside it with changes that aren't in it yet or that SQLite would
/// take back. The third one, `-shm`, is only an index of `-wal`, which SQLite makes again.
const FILES: [&str; 3] = ["", "-wal", "-journal"];

/// All tables of a database with their rows.
pub(super) fn read(path: &Path) -> Result<Database> {
    read_while(path, || ())
}

/// A program that is open can write between the copy of one file and the next. A test does that
/// in `copied`.
pub(super) fn read_while(path: &Path, copied: impl FnOnce()) -> Result<Database> {
    let folder = tempfile::tempdir().at(std::env::temp_dir())?;
    let copy = folder.path().join("library.sqlite");
    let before = state(path);
    let mut has_all = true;
    for (end, about) in FILES.iter().zip(before) {
        if end.is_empty() || about.is_some() {
            let (from, to) = (with_end(path, end), with_end(&copy, end));
            let mut from = match File::open(&from) {
                // Its program has just taken in the changes.
                Err(error) if error.kind() == io::ErrorKind::NotFound && !end.is_empty() => {
                    has_all = false;
                    continue;
                }
                file => file.at(&from)?,
            };
            // Not `fs::copy`: a copy that can't be written couldn't take in its changes.
            io::copy(&mut from, &mut File::create(&to).at(&to)?).at(path)?;
        }
    }
    copied();
    if !has_all || state(path) != before {
        return Err(Error::Invalid(format!(
            "{} changed while it was read. Close the program that uses it, and try again.",
            path.display()
        )));
    }
    let tables = tables(&copy)
        .map_err(|problem| Error::Invalid(format!("{}: {problem}", path.display())))?;
    Ok(Database { path: path.to_path_buf(), tables })
}

/// Size and time of the database and the files beside it.
fn state(path: &Path) -> [Option<(u64, SystemTime)>; 3] {
    FILES.map(|end| {
        let about = fs::metadata(with_end(path, end)).ok()?;
        Some((about.len(), about.modified().ok()?))
    })
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(end);
    name.into()
}

fn tables(copy: &Path) -> rusqlite::Result<BTreeMap<String, Vec<Row>>> {
    let db = Connection::open(copy)?;
    // The rows of a file that was cut short or damaged can be wrong without an error.
    let check: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if check != "ok" {
        let damaged = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
        return Err(rusqlite::Error::SqliteFailure(
            damaged,
            Some("the database is damaged".into()),
        ));
    }
    // A virtual table can need a part of SQLite that only its program has.
    let names: Vec<String> = db
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
             AND sql NOT LIKE 'CREATE VIRTUAL %'",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut tables = BTreeMap::new();
    for name in names {
        let mut query = db.prepare(&format!("SELECT * FROM \"{}\"", name.replace('"', "\"\"")))?;
        let columns: Vec<String> = query.column_names().into_iter().map(String::from).collect();
        let rows = query.query_map([], |row| {
            let mut found = Row::new();
            for (index, column) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Integer(number) => number.to_string(),
                    ValueRef::Real(number) => number.to_string(),
                    ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
                    ValueRef::Null | ValueRef::Blob(_) => continue,
                };
                found.insert(column.clone(), value);
            }
            Ok(found)
        })?;
        let rows = rows.collect::<rusqlite::Result<_>>()?;
        tables.insert(name, rows);
    }
    Ok(tables)
}
