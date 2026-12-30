//! Releases with everything that belongs to them.

use super::edits::{FieldValue, Imported};
use super::files::{FileHash, Status, StoredFile, check_relative, stored_file};
use super::{CHUNK, Catalog, id_list, named};
use crate::Result;
use formats::model::{Field, MediaType};
use formats::names::{self, sort_title};
use formats::paths::file_stem;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

formats::named_enum! {
    ReleaseKind {
        Game = "game",
        /// A small file that only names a game elsewhere.
        Pointer = "pointer",
        Shortcut = "shortcut",
        /// An arcade BIOS or device set. Kept for other games and not listed.
        Needed = "needed",
        /// An update or add-on whose game wasn't found. Kept and reported.
        Orphan = "orphan",
    }
}

formats::named_enum! {
    /// What a part is within its release.
    Role {
        /// The file of a game that has only one.
        Entry = "entry",
        Playlist = "playlist",
        /// A cue sheet or another file that describes a disc.
        Descriptor = "descriptor",
        Track = "track",
        Disc = "disc",
        /// A file inside a game that is a folder.
        Member = "member",
        Patch = "patch",
        Sidecar = "sidecar",
        Update = "update",
        Addon = "addon",
    }
}

/// A release to store. Its files must be in the catalog already.
#[derive(Debug, Clone)]
pub struct NewRelease {
    pub system: String,
    pub kind: ReleaseKind,
    /// The work it belongs to, when another edition of it is in the vault.
    pub game: Option<i64>,
    pub details: Imported,
    /// In order: a playlist, then its discs, each followed by its tracks.
    pub parts: Vec<NewPart>,
    pub media: Vec<NewMedia>,
}

#[derive(Debug, Clone)]
pub struct NewPart {
    /// Path relative to the game's own folder, with `/`.
    pub name: String,
    /// `None` for a part that something refers to and nobody found.
    pub file: Option<i64>,
    pub role: Role,
    /// Whether this is what gets launched.
    pub is_entry: bool,
    pub disc: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewMedia {
    pub file: i64,
    pub kind: MediaType,
    pub region: Option<String>,
    pub language: Option<String>,
    pub disc: Option<u32>,
    pub source: Option<i64>,
}

impl NewMedia {
    /// A file whose own name may say which edition or disc it shows, such as
    /// `Voyage (Japan) (Disc 2).png`.
    pub fn named(file: i64, kind: MediaType, name: &str, source: Option<i64>) -> NewMedia {
        let name = names::parse(name, false);
        let mut said = name.fields();
        let (region, language) = (said.remove(&Field::Region), said.remove(&Field::Language));
        NewMedia { file, kind, region, language, disc: name.disc, source }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Release {
    pub id: i64,
    pub game: i64,
    pub system: String,
    pub kind: ReleaseKind,
    pub added_at: String,
    pub fields: BTreeMap<Field, FieldValue>,
    pub parts: Vec<Part>,
    /// By kind, the main file of each kind first.
    pub media: Vec<Media>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Part {
    pub name: String,
    pub file: Option<StoredFile>,
    pub role: Role,
    pub is_entry: bool,
    pub disc: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Media {
    pub id: i64,
    pub file: StoredFile,
    pub kind: MediaType,
    pub is_main: bool,
    /// The person picked this one as the main file.
    pub chosen: bool,
    pub region: Option<String>,
    pub language: Option<String>,
    pub disc: Option<u32>,
    pub source: Option<i64>,
}

/// The entry of a game database that a release was recognised as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub database: String,
    pub list: String,
    pub version: String,
    pub entry: String,
    /// `sha1`, `md5`, `crc32`, `serial` or `name`.
    pub algo: String,
    pub verified: bool,
}

impl Release {
    /// A sort title that the app worked out itself belongs to the title of that time. It changes
    /// with the title, and one that says the same as the title is none.
    fn follow_title(&mut self) {
        let title = self.shown(Field::Title).unwrap_or_default();
        let new = Some(sort_title(title)).filter(|new| new != title);
        let Some(sort) = self.fields.get_mut(&Field::SortTitle) else { return };
        if sort.source.is_some() || sort.is_personal() {
            return;
        }
        match new {
            Some(new) => sort.imported = Some(new),
            None => _ = self.fields.remove(&Field::SortTitle),
        }
    }

    /// The value to show and export, or `None` when there is none or it was cleared.
    pub fn shown(&self, field: Field) -> Option<&str> {
        self.fields.get(&field)?.shown()
    }

    /// The part that is launched.
    pub fn entry(&self) -> Option<&Part> {
        self.parts.iter().find(|p| p.is_entry)
    }

    /// The first disc that is missing from a game that has others.
    pub fn missing_disc(&self) -> Option<u32> {
        let is_missing =
            |part: &Part| part.file.as_ref().is_none_or(|f| f.status == Status::Missing);
        let missing = self.parts.iter().filter(|p| is_missing(p)).find_map(|p| p.disc)?;
        let has_others = self.parts.iter().any(|p| !is_missing(p) && p.disc != Some(missing));
        has_others.then_some(missing)
    }

    /// The title, or the file name of a game without one.
    pub fn title(&self) -> &str {
        self.shown(Field::Title)
            .or_else(|| Some(file_stem(&self.entry()?.name)))
            .unwrap_or_default()
    }
}

impl Catalog {
    /// Stores a release with its parts, details, media and source record.
    pub fn add_release(&self, new: &NewRelease) -> Result<i64> {
        self.batch(|| {
            let game = match new.game {
                Some(game) => game,
                None => self.insert("INSERT INTO games DEFAULT VALUES", [])?,
            };
            let release = self.insert(
                "INSERT INTO releases (game_id, system, kind) VALUES (?1, ?2, ?3)",
                (game, &new.system, new.kind.as_str()),
            )?;
            self.touch(&[release]);
            for (position, part) in new.parts.iter().enumerate() {
                self.insert_part(release, position, part)?;
            }
            for media in &new.media {
                self.add_media(release, media)?;
            }
            for &field in new.details.values.keys() {
                let value = new.details.value(field, FieldValue::default());
                self.put_field(release, field, &value)?;
            }
            Ok(release)
        })
    }

    fn insert_part(&self, release: i64, position: usize, part: &NewPart) -> Result<()> {
        if part.file.is_some() {
            check_relative(&part.name)?;
        }
        self.execute(
            "INSERT INTO release_files (release_id, name, file_id, role, is_entry, disc, position)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                release,
                &part.name,
                part.file,
                part.role.as_str(),
                part.is_entry,
                part.disc,
                position,
            ),
        )?;
        Ok(())
    }

    /// Adds parts after the ones a release has, such as an update.
    pub fn add_parts(&self, release: i64, parts: &[NewPart]) -> Result<()> {
        self.batch(|| {
            let last: usize = self.rows(
                "SELECT ifnull(max(position), 0) FROM release_files WHERE release_id = ?1",
                [release],
                |r| r.get(0),
            )?[0];
            self.touch(&[release]);
            for (i, part) in parts.iter().enumerate() {
                self.insert_part(release, last + 1 + i, part)?;
            }
            Ok(())
        })
    }

    /// Gives a part its file, such as a missing disc that was found. The part keeps its
    /// name, role and place.
    pub fn set_part_file(&self, release: i64, name: &str, file: i64) -> Result<()> {
        check_relative(name)?;
        self.batch(|| {
            self.touch(&[release]);
            self.execute(
                "UPDATE release_files SET file_id = ?3 WHERE release_id = ?1 AND name = ?2",
                (release, name, file),
            )?;
            Ok(())
        })
    }

    /// Gives arcade games the BIOS, parent and device sets they lack, once these are in the
    /// vault as sets of their own.
    pub fn link_arcade_sets(&self) -> Result<()> {
        self.batch(|| {
            let found: Vec<(i64, String, i64)> = self.rows(
                "SELECT missing.release_id, missing.name, min(set_file.file_id)
                 FROM release_files missing JOIN releases r ON r.id = missing.release_id
                 JOIN releases other ON other.system = r.system AND other.id != r.id
                 JOIN release_files set_file ON set_file.release_id = other.id
                   AND set_file.name = missing.name COLLATE NOCASE
                 WHERE missing.file_id IS NULL AND missing.role = 'member'
                   AND set_file.file_id IS NOT NULL
                   AND (set_file.is_entry OR missing.name NOT LIKE '%.zip')
                   AND EXISTS (SELECT 1 FROM matches WHERE release_id = missing.release_id
                               AND database = 'arcade')
                 GROUP BY missing.release_id, missing.name",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            for (release, name, file) in found {
                self.set_part_file(release, &name, file)?;
            }
            Ok(())
        })
    }

    /// Links a picture, video or manual. The first one of its kind becomes the main one.
    /// Linking the same file again changes nothing. Returns the id of the link.
    pub fn add_media(&self, release: i64, media: &NewMedia) -> Result<i64> {
        self.batch(|| {
            let id = self.rows(
                "INSERT INTO media (release_id, file_id, kind, region, language, disc, source_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT DO UPDATE SET file_id = file_id RETURNING id",
                (
                    release,
                    media.file,
                    media.kind.as_str(),
                    &media.region,
                    &media.language,
                    media.disc,
                    media.source,
                ),
                |r| r.get(0),
            )?[0];
            self.touch(&[release]);
            self.ensure_main_media(release, media.kind)?;
            Ok(id)
        })
    }

    /// Makes the oldest file of a kind the main one when there is none.
    pub(super) fn ensure_main_media(&self, release: i64, kind: MediaType) -> Result<()> {
        self.execute(
            "UPDATE media SET is_main = 1 WHERE id =
               (SELECT min(id) FROM media WHERE release_id = ?1 AND kind = ?2
                HAVING max(is_main) = 0)",
            (release, kind.as_str()),
        )?;
        Ok(())
    }

    pub fn set_match(&self, release: i64, found: &Match) -> Result<()> {
        self.execute(
            "INSERT OR REPLACE INTO matches
               (release_id, database, list, version, entry, algo, verified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                release,
                &found.database,
                &found.list,
                &found.version,
                &found.entry,
                &found.algo,
                found.verified,
            ),
        )?;
        Ok(())
    }

    pub fn matches(&self, releases: &[i64]) -> Result<HashMap<i64, Match>> {
        let rows = self.rows(
            "SELECT * FROM matches WHERE release_id IN (SELECT value FROM json_each(?1))",
            [id_list(releases)],
            |r| {
                let found = Match {
                    database: r.get("database")?,
                    list: r.get("list")?,
                    version: r.get("version")?,
                    entry: r.get("entry")?,
                    algo: r.get("algo")?,
                    verified: r.get("verified")?,
                };
                Ok((r.get("release_id")?, found))
            },
        )?;
        Ok(rows.into_iter().collect())
    }

    /// The game of an archive of this console with these files inside, given by their listed
    /// CRC32 and size. Names and order don't matter.
    pub(crate) fn game_with_members(
        &self,
        system: &str,
        members: &[FileHash],
    ) -> Result<Option<i64>> {
        let sums = |hashes: &[FileHash]| -> BTreeSet<(String, Option<u64>)> {
            let is_member = |h: &&FileHash| h.algo == "crc32" && h.scope.starts_with("member:");
            hashes.iter().filter(is_member).map(|h| (h.value.clone(), h.size)).collect()
        };
        let wanted = sums(members);
        // The largest one is the least likely to be a note that many archives share.
        let Some(largest) = wanted.iter().max_by_key(|(_, size)| *size) else { return Ok(None) };
        let candidates: Vec<(i64, i64)> = self.rows(
            "SELECT DISTINCT p.file_id, r.game_id FROM file_hashes h
             JOIN release_files p ON p.file_id = h.file_id
             JOIN releases r ON r.id = p.release_id
             WHERE h.algo = 'crc32' AND h.value = ?1 AND h.size = ?2 AND r.system = ?3
               AND h.scope LIKE 'member:%' AND p.is_entry
             ORDER BY r.id",
            (&largest.0, largest.1, system),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        for (file, game) in candidates {
            let hashes = self.hashes(&[file])?;
            if hashes.get(&file).is_some_and(|hashes| sums(hashes) == wanted) {
                return Ok(Some(game));
            }
        }
        Ok(None)
    }

    /// Releases that weren't looked up in this game database yet.
    pub(crate) fn releases_to_look_up(&self, database: &str) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE NOT EXISTS
               (SELECT 1 FROM lookups WHERE release_id = id AND database = ?1) ORDER BY id",
            [database],
            |r| r.get(0),
        )
    }

    pub(crate) fn set_looked_up(&self, release: i64, database: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO lookups (release_id, database) VALUES (?1, ?2)";
        self.execute(sql, (release, database))?;
        Ok(())
    }

    /// Every release of the vault, in the order they were added.
    pub fn all_releases(&self) -> Result<Vec<i64>> {
        self.rows("SELECT id FROM releases ORDER BY id", [], |r| r.get(0))
    }

    /// Everything of these consoles, or only the sets that other games need.
    pub fn releases_in(&self, systems: &[String], only_needed: bool) -> Result<Vec<i64>> {
        self.rows(
            "SELECT id FROM releases WHERE system IN (SELECT value FROM json_each(?1))
               AND (NOT ?2 OR kind = 'needed') ORDER BY system, id",
            (super::to_json(&systems)?, only_needed),
            |r| r.get(0),
        )
    }

    /// Releases in the order of `ids`, without those that no longer exist. Parts, media,
    /// details and tags come from one query each, so nothing is repeated or multiplied.
    pub fn releases(&self, ids: &[i64]) -> Result<Vec<Release>> {
        self.read(|| {
            let mut all = Vec::with_capacity(ids.len());
            for chunk in ids.chunks(CHUNK) {
                all.extend(self.load(chunk)?);
            }
            Ok(all)
        })
    }

    fn load(&self, ids: &[i64]) -> Result<Vec<Release>> {
        let list = id_list(ids);
        let releases = self.rows(
            "SELECT * FROM releases WHERE id IN (SELECT value FROM json_each(?1))",
            [&list],
            |r| {
                Ok(Release {
                    id: r.get("id")?,
                    game: r.get("game_id")?,
                    system: r.get("system")?,
                    kind: named(r, "kind", ReleaseKind::parse)?,
                    added_at: r.get("added_at")?,
                    fields: BTreeMap::new(),
                    parts: Vec::new(),
                    media: Vec::new(),
                    tags: Vec::new(),
                })
            },
        )?;
        let mut releases: HashMap<i64, Release> = releases.into_iter().map(|r| (r.id, r)).collect();

        for (id, field, value) in self.field_values(&list)? {
            if let Some(release) = releases.get_mut(&id) {
                release.fields.insert(field, value);
            }
        }
        releases.values_mut().for_each(Release::follow_title);
        for (id, part) in self.parts(&list)? {
            if let Some(release) = releases.get_mut(&id) {
                release.parts.push(part);
            }
        }
        for (id, media) in self.media(&list)? {
            if let Some(release) = releases.get_mut(&id) {
                release.media.push(media);
            }
        }
        for (id, tag) in self.tags_of(&list)? {
            if let Some(release) = releases.get_mut(&id) {
                release.tags.push(tag);
            }
        }
        Ok(ids.iter().filter_map(|id| releases.remove(id)).collect())
    }

    fn parts(&self, list: &str) -> Result<Vec<(i64, Part)>> {
        self.rows(
            "SELECT * FROM release_files LEFT JOIN files ON files.id = file_id
             WHERE release_id IN (SELECT value FROM json_each(?1)) ORDER BY release_id, position",
            [list],
            |r| {
                let file: Option<i64> = r.get("file_id")?;
                let part = Part {
                    name: r.get("name")?,
                    file: file.map(|_| stored_file(r)).transpose()?,
                    role: named(r, "role", Role::parse)?,
                    is_entry: r.get("is_entry")?,
                    disc: r.get("disc")?,
                };
                Ok((r.get("release_id")?, part))
            },
        )
    }

    fn media(&self, list: &str) -> Result<Vec<(i64, Media)>> {
        self.rows(
            // `files` has a kind of its own, and both have an id.
            "SELECT files.*, media.id AS media_id, media.kind AS media_kind, release_id, is_main,
               chosen, region, language, disc, source_id
             FROM media JOIN files ON files.id = file_id
             WHERE release_id IN (SELECT value FROM json_each(?1))
             ORDER BY release_id, media_kind, is_main DESC, media_id",
            [list],
            |r| {
                let media = Media {
                    id: r.get("media_id")?,
                    file: stored_file(r)?,
                    kind: named(r, "media_kind", MediaType::parse)?,
                    is_main: r.get("is_main")?,
                    chosen: r.get("chosen")?,
                    region: r.get("region")?,
                    language: r.get("language")?,
                    disc: r.get("disc")?,
                    source: r.get("source_id")?,
                };
                Ok((r.get("release_id")?, media))
            },
        )
    }

    fn field_values(&self, list: &str) -> Result<Vec<(i64, Field, FieldValue)>> {
        self.rows(
            "SELECT * FROM release_fields WHERE release_id IN (SELECT value FROM json_each(?1))",
            [list],
            |r| {
                let value = FieldValue::from_row(r)?;
                Ok((r.get("release_id")?, named(r, "field", Field::parse)?, value))
            },
        )
    }
}
