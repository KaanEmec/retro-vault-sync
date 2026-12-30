//! Imported libraries and what they said, word for word.

use super::{Catalog, from_json, to_json};
use crate::Result;
use formats::model::{SourceCollection, SourceEntry};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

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

/// The places of an imported library, for telling whether it is still there.
pub(crate) struct SourcePlace {
    pub product: String,
    pub root: PathBuf,
    /// Its folders of games by name.
    pub games: BTreeMap<String, PathBuf>,
    /// Every launched file.
    pub files: Vec<PathBuf>,
    /// Some of the pictures and videos.
    pub media: Vec<PathBuf>,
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

    /// Where the files of every source lay when it was imported.
    pub(crate) fn source_places(&self) -> Result<Vec<SourcePlace>> {
        let mut places: Vec<SourcePlace> = Vec::new();
        for Source { id, product, root, .. } in self.sources()? {
            let entries: Vec<(String, String, String)> = self.rows(
                "SELECT key, json_extract(record, '$.folder'), json_extract(record, '$.path')
                 FROM source_records WHERE source_id = ?1 ORDER BY key",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let mut games = BTreeMap::new();
            let mut files = Vec::with_capacity(entries.len());
            for (key, folder, path) in entries {
                let path = PathBuf::from(path);
                // `<folder>/<path below it>` is the end of the path.
                if !games.contains_key(&folder)
                    && let Some(below) = key.strip_prefix(&folder)
                {
                    let depth = Path::new(below.trim_start_matches('/')).components().count();
                    if let Some(place) = path.ancestors().nth(depth) {
                        games.insert(folder, place.to_path_buf());
                    }
                }
                files.push(path);
            }
            // Two of each kind and console say where the others are.
            let media: Vec<[String; 2]> = self.rows(
                "SELECT min(json_extract(m.value, '$.path')), max(json_extract(m.value, '$.path'))
                 FROM source_records, json_each(record, '$.media') m WHERE source_id = ?1
                 GROUP BY json_extract(record, '$.folder'), json_extract(m.value, '$.kind')",
                [id],
                |r| Ok([r.get(0)?, r.get(1)?]),
            )?;
            let media = media.into_iter().flatten().map(PathBuf::from).collect();
            places.push(SourcePlace { product, root: root.into(), games, files, media });
        }
        Ok(places)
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
