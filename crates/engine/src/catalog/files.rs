//! Managed files, their hashes and their condition.

use super::{CHUNK, Catalog, id_list, named};
use crate::{Error, Result};
use formats::arcade::Entry;
use formats::paths::file_name;
use rusqlite::Row;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

formats::named_enum! {
    FileKind {
        Rom = "rom",
        Media = "media",
        Bios = "bios",
        Settings = "settings",
        /// A copy of a saved game, of [`super::saves`].
        Save = "save",
    }
}

formats::named_enum! {
    /// Condition of a file or a game, best first.
    Status {
        Available = "available",
        /// Never checked, or a game without files.
        Unknown = "unknown",
        Changed = "changed",
        Missing = "missing",
    }
}

/// A file that was just copied into the vault and compared with its source.
#[derive(Debug, Clone)]
pub struct NewFile {
    /// Relative to the vault, with `/`.
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    /// Seconds since 1970.
    pub mtime: i64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredFile {
    pub id: i64,
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    pub mtime: i64,
    pub sha256: Option<String>,
    pub status: Status,
    pub checked_at: Option<String>,
}

/// One digest of a file or of a part of it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileHash {
    /// `raw`, `headerless`, `member:<name>` or `track:<n>`.
    pub scope: String,
    /// `crc32`, `md5`, `sha1`.
    pub algo: String,
    pub value: String,
    /// Bytes the digest covers.
    pub size: Option<u64>,
}

/// The files in an archive, as the lists of arcade sets compare them.
pub(crate) fn members(hashes: &[FileHash]) -> Vec<Entry> {
    let member = |hash: &FileHash| {
        let path = hash.scope.strip_prefix("member:").filter(|_| hash.algo == "crc32")?;
        Some(Entry {
            name: file_name(path).into(),
            size: hash.size.unwrap_or_default(),
            crc32: u32::from_str_radix(&hash.value, 16).ok()?,
        })
    };
    hashes.iter().filter_map(member).collect()
}

/// Something wrong with one file, however many games it touches.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// Stays the same as long as the problem does.
    pub id: String,
    /// The person doesn't want to see it for now.
    pub ignored: bool,
    /// `None` for a part that was never found.
    pub file: Option<StoredFile>,
    /// Path of the file in the vault, or the name of the part.
    pub name: String,
    pub status: Status,
    pub releases: Vec<Affected>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Affected {
    pub release: i64,
    pub title: String,
    pub system: String,
}

/// `path` must stay below the folder it is relative to, on every operating system.
pub(crate) fn check_relative(path: &str) -> Result<()> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    let steps = path.split('/').any(|part| matches!(part, "" | "." | ".."));
    if drive || steps || path.contains(['\\', '\0']) {
        return Err(Error::Invalid(format!("not a path inside its folder: {path:?}")));
    }
    Ok(())
}

/// Reads a row that has all columns of `files`.
pub(super) fn stored_file(r: &Row) -> rusqlite::Result<StoredFile> {
    Ok(StoredFile {
        id: r.get("id")?,
        path: r.get("path")?,
        kind: named(r, "kind", FileKind::parse)?,
        size: r.get("size")?,
        mtime: r.get("mtime")?,
        sha256: r.get("sha256")?,
        status: named(r, "status", Status::parse)?,
        checked_at: r.get("checked_at")?,
    })
}

impl Catalog {
    pub fn add_file(&self, file: &NewFile) -> Result<i64> {
        check_relative(&file.path)?;
        self.insert(
            "INSERT INTO files (path, kind, size, mtime, sha256, status, checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'available', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            (&file.path, file.kind.as_str(), file.size, file.mtime, &file.sha256),
        )
    }

    /// Files by id, in no particular order.
    pub fn files(&self, ids: &[i64]) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT * FROM files WHERE id IN (SELECT value FROM json_each(?1))",
            [id_list(ids)],
            stored_file,
        )
    }

    /// The managed file with this path. Case doesn't matter for plain letters.
    pub fn file_at(&self, path: &str) -> Result<Option<StoredFile>> {
        let found = self.rows("SELECT * FROM files WHERE path = ?1", [path], stored_file)?;
        Ok(found.into_iter().next())
    }

    /// Files whose bytes are already in the vault, by SHA-256.
    pub fn files_with_sha256(&self, values: &[String]) -> Result<HashMap<String, StoredFile>> {
        let mut found = HashMap::new();
        for chunk in values.chunks(CHUNK) {
            let files = self.rows(
                "SELECT * FROM files WHERE sha256 IN (SELECT value FROM json_each(?1))",
                [super::to_json(&chunk)?],
                stored_file,
            )?;
            found.extend(files.into_iter().filter_map(|f| Some((f.sha256.clone()?, f))));
        }
        Ok(found)
    }

    /// Files whose whole bytes have one of these SHA-1 checksums, in lower-case hex.
    pub fn files_with_sha1(&self, values: &[String]) -> Result<Vec<i64>> {
        self.rows(
            "SELECT DISTINCT file_id FROM file_hashes WHERE algo = 'sha1' AND scope = 'raw'
               AND value IN (SELECT value FROM json_each(?1)) ORDER BY file_id",
            [super::to_json(&values)?],
            |r| r.get(0),
        )
    }

    /// Files that could be a copy of one with such a size.
    pub fn files_with_sizes(&self, sizes: &[u64]) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT * FROM files WHERE size IN (SELECT value FROM json_each(?1)) ORDER BY id",
            [super::to_json(&sizes)?],
            stored_file,
        )
    }

    /// The next game files after `after` that nobody read for their hashes yet.
    pub fn files_without_hashes(&self, after: i64, limit: usize) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT * FROM files WHERE id > ?1 AND kind = 'rom' AND NOT EXISTS
               (SELECT 1 FROM file_hashes WHERE file_id = id AND scope = 'raw' AND algo = 'sha1')
             ORDER BY id LIMIT ?2",
            (after, limit),
            stored_file,
        )
    }

    /// Releases that have any of these files as a part, as `(file, release)`.
    pub fn releases_with_files(&self, files: &[i64]) -> Result<Vec<(i64, i64)>> {
        self.rows(
            "SELECT DISTINCT file_id, release_id FROM release_files
             WHERE file_id IN (SELECT value FROM json_each(?1)) ORDER BY file_id, release_id",
            [id_list(files)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub fn set_hashes(&self, file: i64, hashes: &[FileHash]) -> Result<()> {
        self.batch(|| {
            for hash in hashes {
                self.execute(
                    "INSERT OR REPLACE INTO file_hashes (file_id, scope, algo, value, size)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    (file, &hash.scope, &hash.algo, &hash.value, hash.size),
                )?;
            }
            // The game database may know the game by them.
            self.execute(
                "DELETE FROM lookups WHERE release_id IN
                   (SELECT release_id FROM release_files WHERE file_id = ?1)",
                [file],
            )?;
            Ok(())
        })
    }

    pub fn hashes(&self, files: &[i64]) -> Result<HashMap<i64, Vec<FileHash>>> {
        let mut found: HashMap<i64, Vec<FileHash>> = HashMap::new();
        let rows = self.rows(
            "SELECT * FROM file_hashes WHERE file_id IN (SELECT value FROM json_each(?1))
             ORDER BY file_id, scope, algo",
            [id_list(files)],
            |r| {
                let hash = FileHash {
                    scope: r.get("scope")?,
                    algo: r.get("algo")?,
                    value: r.get("value")?,
                    size: r.get("size")?,
                };
                Ok((r.get::<_, i64>("file_id")?, hash))
            },
        )?;
        for (file, hash) in rows {
            found.entry(file).or_default().push(hash);
        }
        Ok(found)
    }

    pub fn file_count(&self) -> Result<u64> {
        Ok(self.rows("SELECT count(*) FROM files", [], |r| r.get(0))?[0])
    }

    /// Bytes of the managed files by what they are. A file that several games share counts once.
    pub(crate) fn file_bytes(&self) -> Result<Vec<(FileKind, u64)>> {
        self.rows("SELECT kind, sum(size) AS size FROM files GROUP BY kind", [], |r| {
            Ok((named(r, "kind", FileKind::parse)?, r.get("size")?))
        })
    }

    /// The next files after `after`, for work that goes through the whole vault in steps.
    pub fn files_after(&self, after: i64, limit: usize) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT * FROM files WHERE id > ?1 ORDER BY id LIMIT ?2",
            (after, limit),
            stored_file,
        )
    }

    pub fn files_with_status(&self, status: Status) -> Result<Vec<StoredFile>> {
        self.rows(
            "SELECT * FROM files WHERE status = ?1 ORDER BY path",
            [status.as_str()],
            stored_file,
        )
    }

    /// Stores what a check found, and the time of the check. A file whose condition changed
    /// is no longer ignored.
    pub fn set_status(&self, files: &[i64], status: Status) -> Result<()> {
        let files = id_list(files);
        self.batch(|| {
            self.execute(
                "DELETE FROM ignored_problems WHERE id IN (
                   SELECT 'file:' || id FROM files
                   WHERE id IN (SELECT value FROM json_each(?1)) AND status != ?2)",
                (&files, status.as_str()),
            )?;
            let affected = self.rows(
                "SELECT DISTINCT release_id FROM files JOIN release_files ON file_id = id
                 WHERE id IN (SELECT value FROM json_each(?1)) AND status != ?2",
                (&files, status.as_str()),
                |r| r.get(0),
            )?;
            // What is written stays the same, and an export reports a missing file by itself.
            self.touch_listing(&affected);
            self.execute(
                "UPDATE files SET status = ?2, checked_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                 WHERE id IN (SELECT value FROM json_each(?1))",
                (&files, status.as_str()),
            )?;
            Ok(())
        })
    }

    /// Stores a new modification time of a file whose bytes are still the same.
    pub(crate) fn set_mtime(&self, file: i64, mtime: i64) -> Result<()> {
        self.execute("UPDATE files SET mtime = ?2 WHERE id = ?1", (file, mtime))?;
        Ok(())
    }

    /// Notes that a file has these bytes from now on and that they are there. What was known
    /// about other bytes goes.
    pub fn set_content(&self, file: i64, size: u64, mtime: i64, sha256: &str) -> Result<()> {
        self.batch(|| {
            self.execute(
                "DELETE FROM file_hashes WHERE file_id IN (
                   SELECT id FROM files WHERE id = ?1 AND sha256 IS NOT ?2)",
                (file, sha256),
            )?;
            self.execute(
                "UPDATE files SET size = ?2, mtime = ?3, sha256 = ?4 WHERE id = ?1",
                (file, size, mtime, sha256),
            )?;
            self.touch(
                &self.releases_with_files(&[file])?.iter().map(|(_, r)| *r).collect::<Vec<_>>(),
            );
            self.set_status(&[file], Status::Available)
        })
    }

    /// Whether a managed file, missing ones included, has this path or lies below it.
    pub(crate) fn is_taken(&self, path: &str) -> Result<bool> {
        let below = (format!("{path}/"), format!("{path}0"));
        let found = self.rows(
            "SELECT EXISTS (SELECT 1 FROM files WHERE path = ?1)
               OR EXISTS (SELECT 1 FROM files WHERE path > ?2 AND path < ?3)",
            (path, below.0, below.1),
            |r| r.get(0),
        )?;
        Ok(found[0])
    }

    /// Notes that a file now has another path in the vault. Its id and all links stay.
    pub fn move_file(&self, file: i64, path: &str) -> Result<()> {
        check_relative(path)?;
        self.execute("UPDATE files SET path = ?2 WHERE id = ?1", (file, path))?;
        Ok(())
    }

    /// Missing and changed files, each once with every game it touches, then parts that
    /// were never found. Ignored ones are marked, not left out.
    pub fn problems(&self) -> Result<Vec<Problem>> {
        self.read(|| {
            let mut problems = self.file_problems()?;
            problems.extend(self.missing_parts()?);
            let ignored = self.ignored()?;
            problems.iter_mut().for_each(|p| p.ignored = ignored.contains(&p.id));
            Ok(problems)
        })
    }

    fn file_problems(&self) -> Result<Vec<Problem>> {
        let files = self.rows(
            "SELECT * FROM files WHERE status IN ('missing', 'changed') ORDER BY path",
            [],
            stored_file,
        )?;
        let mut affected: HashMap<i64, Vec<Affected>> = HashMap::new();
        for (file, release) in self.affected(&files.iter().map(|f| f.id).collect::<Vec<_>>())? {
            affected.entry(file).or_default().push(release);
        }
        let problem = |file: StoredFile| Problem {
            id: format!("file:{}", file.id),
            ignored: false,
            name: file.path.clone(),
            status: file.status,
            releases: affected.remove(&file.id).unwrap_or_default(),
            file: Some(file),
        };
        Ok(files.into_iter().map(problem).collect())
    }

    /// The games that use any of these files, in list order, as `(file, game)`. A system
    /// file touches all games of its system.
    pub fn affected(&self, files: &[i64]) -> Result<Vec<(i64, Affected)>> {
        self.rows(
            "WITH chosen AS MATERIALIZED (SELECT value AS id FROM json_each(?1)),
             used AS (
               SELECT file_id, release_id FROM release_files WHERE file_id IN chosen
               UNION SELECT file_id, release_id FROM media WHERE file_id IN chosen
               UNION SELECT file_id, release_id FROM settings_files WHERE file_id IN chosen
               UNION SELECT s.file_id, r.id FROM system_files s JOIN releases r
                 ON r.system = s.system WHERE s.file_id IN chosen
             )
             SELECT file_id, release_id, title, system FROM used JOIN listing USING (release_id)
             ORDER BY sort_key, release_id",
            [id_list(files)],
            |r| Ok((r.get("file_id")?, affected(r)?)),
        )
    }

    fn missing_parts(&self) -> Result<Vec<Problem>> {
        self.rows(
            "SELECT name, release_id, title, system FROM release_files JOIN listing USING (release_id)
             WHERE file_id IS NULL ORDER BY sort_key, release_id, position",
            [],
            |r| {
                let (name, game): (String, _) = (r.get("name")?, affected(r)?);
                Ok(Problem {
                    id: format!("part:{}:{name}", game.release),
                    ignored: false,
                    file: None,
                    name,
                    status: Status::Missing,
                    releases: vec![game],
                })
            },
        )
    }

    /// Hides a problem, or shows it again. `id` is that of a [`Problem`].
    pub fn ignore(&self, id: &str, ignored: bool) -> Result<()> {
        let sql = match ignored {
            true => "INSERT OR IGNORE INTO ignored_problems (id) VALUES (?1)",
            false => "DELETE FROM ignored_problems WHERE id = ?1",
        };
        self.execute(sql, [id])?;
        Ok(())
    }

    pub(crate) fn ignored(&self) -> Result<HashSet<String>> {
        Ok(self.rows("SELECT id FROM ignored_problems", [], |r| r.get(0))?.into_iter().collect())
    }
}

pub(super) fn affected(r: &Row) -> rusqlite::Result<Affected> {
    Ok(Affected { release: r.get("release_id")?, title: r.get("title")?, system: r.get("system")? })
}
