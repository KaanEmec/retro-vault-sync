//! Imported libraries and what they said, word for word.

use super::{Catalog, from_json, id_list, to_json};
use crate::Result;
use crate::drive::Volume;
use formats::model::{MediaType, SourceCollection, SourceEntry};
use formats::paths::parent;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const ARCADE_LIST: &str = "arcade_list";

/// A library that was imported. The same root and product on the same drive is the same source.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub id: i64,
    pub product: String,
    pub version: Option<String>,
    /// The drive, if it can be unplugged.
    pub volume: Volume,
    /// Where it was, on the computer that imported it.
    pub root: String,
    pub imported_at: String,
}

/// What the person decided at the last import of a source, for the next one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Remembered {
    /// The system that the person gave a folder, by the id of its group. `None` is "Leave it
    /// out".
    pub folders: BTreeMap<String, Option<String>>,
    /// Games that stayed out and aren't in the vault, by entry key.
    pub left_out: BTreeSet<String>,
    /// What the pictures of a folder show that the launcher only numbers.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub artwork: BTreeMap<String, MediaType>,
    /// Artwork whose game isn't there came along.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub keep_unmatched: bool,
}

/// The places of an imported library, for telling whether it is still there.
pub(crate) struct SourcePlace {
    pub product: String,
    pub root: PathBuf,
    /// Its folders of games by name.
    pub games: BTreeMap<String, PathBuf>,
    /// Every launched file.
    pub files: Vec<PathBuf>,
    /// One picture or video of every folder that has some.
    pub media: Vec<PathBuf>,
    /// The game lists that were read. Imports by an earlier version of the app noted none.
    pub lists: Vec<PathBuf>,
}

/// The part of a [`SourceEntry`] that says where its files lay.
#[derive(Deserialize)]
struct Place {
    folder: String,
    path: PathBuf,
    media: Vec<MediaPlace>,
}

#[derive(Deserialize)]
struct MediaPlace {
    path: PathBuf,
}

/// What the source said about a game besides its details.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Origin {
    /// Folders between the console folder and the game, such as `Sea`.
    pub folder: String,
    /// Names of the fields that the vault has no place for.
    pub unknown: Vec<String>,
}

impl Catalog {
    /// Where these games lay in the source that brought them first, and the unknown fields of
    /// all their sources.
    pub(crate) fn origins(&self, releases: &[i64]) -> Result<HashMap<i64, Origin>> {
        let rows: Vec<(i64, String, String, String)> = self.rows(
            "SELECT release_id, key, json_extract(record, '$.folder'),
                    json_extract(record, '$.extra')
             FROM source_records WHERE release_id IN (SELECT value FROM json_each(?1))
             ORDER BY source_id, length(key), key",
            [id_list(releases)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let mut origins: HashMap<i64, Origin> = HashMap::new();
        for (release, key, console, extra) in rows {
            let origin = origins.entry(release).or_insert_with(|| {
                let below = key.strip_prefix(&console).unwrap_or(&key).trim_start_matches('/');
                Origin { folder: parent(below).into(), unknown: Vec::new() }
            });
            if extra != "[]" {
                let extra: Vec<(String, String)> = from_json(&extra)?;
                let filled = extra.into_iter().filter(|(_, value)| !value.trim().is_empty());
                origin.unknown.extend(filled.map(|(name, _)| name));
            }
        }
        Ok(origins)
    }

    /// Finds or adds a source on the computer's own drive and notes that it is imported now.
    pub fn add_source(&self, product: &str, version: Option<&str>, root: &str) -> Result<i64> {
        self.add_source_on(&Volume::default(), product, version, root)
    }

    /// The same for a source on a drive that can be unplugged.
    pub fn add_source_on(
        &self,
        volume: &Volume,
        product: &str,
        version: Option<&str>,
        root: &str,
    ) -> Result<i64> {
        let id = self.rows(
            "INSERT INTO sources (product, version, root, volume, mount)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (product, volume, root) DO UPDATE SET version = excluded.version,
               imported_at = excluded.imported_at
             RETURNING id",
            (product, version, root, &volume.id, volume.mount.to_string_lossy()),
            |r| r.get(0),
        )?;
        Ok(id[0])
    }

    /// Notes the game lists that an import reads. Those of earlier imports stay noted.
    pub fn keep_lists(&self, source: i64, lists: &[PathBuf]) -> Result<()> {
        self.execute(
            "INSERT OR IGNORE INTO source_lists SELECT ?1, value FROM json_each(?2)",
            (source, to_json(&lists)?),
        )?;
        Ok(())
    }

    pub fn sources(&self) -> Result<Vec<Source>> {
        self.rows("SELECT * FROM sources ORDER BY id", [], |r| {
            Ok(Source {
                id: r.get("id")?,
                product: r.get("product")?,
                version: r.get("version")?,
                volume: Volume { id: r.get("volume")?, mount: r.get::<_, String>("mount")?.into() },
                root: r.get("root")?,
                imported_at: r.get("imported_at")?,
            })
        })
    }

    /// Replaces what is remembered of a source.
    pub fn remember_choices(&self, source: i64, remembered: &Remembered) -> Result<()> {
        let json = to_json(remembered)?;
        self.execute("UPDATE sources SET choices = ?2 WHERE id = ?1", (source, json))?;
        Ok(())
    }

    /// What the last import of a source left out. Empty for a source that an earlier version
    /// of the app imported.
    pub fn remembered_choices(&self, source: i64) -> Result<Remembered> {
        let found: Vec<Option<String>> =
            self.rows("SELECT choices FROM sources WHERE id = ?1", [source], |r| r.get(0))?;
        match found.into_iter().flatten().next() {
            Some(json) => Ok(from_json(&json)?),
            None => Ok(Remembered::default()),
        }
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

    /// Where the files of every source lay when it was imported. For sources on the drive `here`,
    /// it is where they are now.
    pub(crate) fn source_places(&self, here: &Volume) -> Result<Vec<SourcePlace>> {
        let mut places: Vec<SourcePlace> = Vec::new();
        for Source { id, product, root, volume, .. } in self.sources()? {
            let now = |path: PathBuf| match path.strip_prefix(&volume.mount) {
                Ok(below) if volume.id == here.id => here.mount.join(below),
                _ => path,
            };
            let entries: Vec<(String, Place)> = self.rows(
                "SELECT key, record FROM source_records WHERE source_id = ?1 ORDER BY key",
                [id],
                |r| Ok((r.get(0)?, from_json(r.get_ref(1)?.as_str()?)?)),
            )?;
            let mut games = BTreeMap::new();
            let mut files = Vec::with_capacity(entries.len());
            let mut media = BTreeMap::new();
            for (key, mut entry) in entries {
                entry.path = now(entry.path);
                // `<folder>/<path below it>` is the end of the path.
                if !games.contains_key(&entry.folder)
                    && let Some(below) = key.strip_prefix(&entry.folder)
                {
                    let depth = Path::new(below.trim_start_matches('/')).components().count();
                    if let Some(place) = entry.path.ancestors().nth(depth) {
                        games.insert(entry.folder, place.to_path_buf());
                    }
                }
                files.push(entry.path);
                for file in entry.media {
                    let path = now(file.path);
                    let Some(folder) = path.parent() else { continue };
                    if !media.contains_key(folder) {
                        media.insert(folder.to_path_buf(), path);
                    }
                }
            }
            let media = media.into_values().collect();
            let lists: Vec<String> = self.rows(
                "SELECT path FROM source_lists WHERE source_id = ?1 ORDER BY path",
                [id],
                |r| r.get(0),
            )?;
            let lists = lists.into_iter().map(|list| now(list.into())).collect();
            let root = now(root.into());
            places.push(SourcePlace { product, root, games, files, media, lists });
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

    /// Keeps a collection of a source. One with other games than before is offered again as a
    /// game list.
    pub fn keep_collection(&self, source: i64, collection: &SourceCollection) -> Result<()> {
        self.execute(
            "INSERT INTO source_collections (source_id, name, record) VALUES (?1, ?2, ?3)
             ON CONFLICT DO UPDATE SET record = excluded.record,
               answer = iif(record = excluded.record, answer, NULL)",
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
