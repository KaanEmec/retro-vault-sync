//! `library.sqlite`, the one authoritative catalog of a vault. All SQL lives in this
//! module and its children. The search index is derived and can be rebuilt.

pub mod edits;
pub mod files;
pub mod operations;
pub mod questions;
pub mod releases;
pub mod search;
pub mod tags;

use crate::{Error, Result};
use rusqlite::Connection;
use std::path::Path;

pub const FILE_NAME: &str = "library.sqlite";

/// Migration steps. The index plus one is the schema version.
const MIGRATIONS: &[&str] = &[include_str!("schema.sql")];

pub struct Catalog {
    pub(crate) db: Connection,
}

impl Catalog {
    /// Opens the catalog and brings an older one up to date.
    pub fn open(path: &Path) -> Result<Catalog> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Catalog> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut db: Connection) -> Result<Catalog> {
        db.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;",
        )?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let newest = MIGRATIONS.len() as i64;
        if version > newest {
            return Err(Error::NewerVault(version));
        }
        for (i, step) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = db.transaction()?;
            tx.execute_batch(step)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Catalog { db })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_catalog_has_the_newest_schema() {
        let catalog = Catalog::in_memory().unwrap();
        let version: i64 =
            catalog.db.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
    }
}
