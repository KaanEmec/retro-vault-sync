//! Imported libraries and what they said, word for word.

use super::{Catalog, from_json, to_json};
use crate::Result;
use formats::model::{SourceCollection, SourceEntry};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const ARCADE_LIST: &str = "arcade_list";

/// A library that was imported. The same root and product is the same source.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub id: i64,
    pub product: String,
    pub version: Option<String>,
    /// Where it was, on the computer that imported it.
    pub root: String,
    pub imported_at: String,
}

impl Catalog {
    /// Finds or adds a source and notes that it is imported now.
    pub fn add_source(&self, product: &str, version: Option<&str>, root: &str) -> Result<i64> {
        let id = self.rows(
            "INSERT INTO sources (product, version, root) VALUES (?1, ?2, ?3)
             ON CONFLICT (product, root) DO UPDATE SET version = excluded.version,
               imported_at = excluded.imported_at
             RETURNING id",
            (product, version, root),
            |r| r.get(0),
        )?;
        Ok(id[0])
    }

    pub fn sources(&self) -> Result<Vec<Source>> {
        self.rows("SELECT * FROM sources ORDER BY id", [], |r| {
            Ok(Source {
                id: r.get("id")?,
                product: r.get("product")?,
                version: r.get("version")?,
                root: r.get("root")?,
                imported_at: r.get("imported_at")?,
            })
        })
    }

    /// The DAT file of arcade sets that the person chose for this vault.
    pub fn arcade_list(&self) -> Result<Option<PathBuf>> {
        Ok(self.meta(ARCADE_LIST)?.map(PathBuf::from))
    }

    pub fn set_arcade_list(&self, list: Option<&Path>) -> Result<()> {
        match list {
            Some(list) => self.set_meta(ARCADE_LIST, &list.to_string_lossy()),
            None => self.delete_meta(ARCADE_LIST),
        }
    }

    /// The folders of games in all sources, as they were when they were imported.
    pub(crate) fn source_folders(&self) -> Result<Vec<PathBuf>> {
        // One entry per console is enough: `<folder>/<path below it>` is the end of its path.
        let entries: Vec<SourceEntry> = self.rows(
            "SELECT record, min(key) FROM source_records
             GROUP BY source_id, json_extract(record, '$.folder')",
            [],
            |r| from_json(&r.get::<_, String>(0)?),
        )?;
        let folder = |entry: SourceEntry| {
            let below = entry.key.strip_prefix(&entry.folder)?.trim_start_matches('/').to_string();
            let depth = Path::new(&below).components().count();
            entry.path.ancestors().nth(depth).map(Path::to_path_buf)
        };
        Ok(entries.into_iter().filter_map(folder).collect())
    }

    /// Keeps what a source said about a game, unknown fields included. An entry that led
    /// to no release is kept as well.
    pub fn keep_record(
        &self,
        source: i64,
        release: Option<i64>,
        entry: &SourceEntry,
    ) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO source_records (source_id, key, release_id, record)
             VALUES (?1, ?2, ?3, ?4)",
            (source, &entry.key, release, to_json(entry)?),
        )?;
        Ok(())
    }

    /// Which release each entry of a source became, by entry key. `None` once the person
    /// has removed that game.
    pub fn known_entries(&self, source: i64) -> Result<HashMap<String, Option<i64>>> {
        let rows = self.rows(
            "SELECT key, release_id FROM source_records WHERE source_id = ?1",
            [source],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(rows.into_iter().collect())
    }

    /// Everything the sources said about one release, as `(source id, entry)`.
    pub fn records(&self, release: i64) -> Result<Vec<(i64, SourceEntry)>> {
        self.rows(
            "SELECT source_id, record FROM source_records WHERE release_id = ?1
             ORDER BY source_id, key",
            [release],
            |r| Ok((r.get(0)?, from_json(&r.get::<_, String>(1)?)?)),
        )
    }

    pub fn keep_collection(&self, source: i64, collection: &SourceCollection) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO source_collections (source_id, name, record)
             VALUES (?1, ?2, ?3)",
            (source, &collection.name, to_json(collection)?),
        )?;
        Ok(())
    }

    pub fn collections(&self, source: i64) -> Result<Vec<SourceCollection>> {
        self.rows(
            "SELECT record FROM source_collections WHERE source_id = ?1 ORDER BY name",
            [source],
            |r| from_json(&r.get::<_, String>(0)?),
        )
    }
}
