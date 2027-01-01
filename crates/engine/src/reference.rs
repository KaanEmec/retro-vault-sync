//! The optional game database, built by the `gamedb` crate, and the database files that the
//! person added. Without any every lookup answers nothing and the app takes names from the
//! files.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use formats::arcade::{SetList, has_sets};
use formats::dat::name_key;
use formats::names::{self, title_key};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params, params_from_iter};

use crate::{Error, Result, hash};

pub mod arcade_sets;
pub mod best_details;
pub mod database_details;
pub mod database_download;
pub mod database_files;
pub mod database_sources;
#[cfg(test)]
mod tests;
mod versions;
pub mod write;

/// The `user_version` this reader understands.
const SCHEMA: i64 = 1;
/// Below this two titles are not worth asking about.
const SIMILAR: f32 = 0.75;

/// Digests of one file or one of its forms, as lower case hex.
#[derive(Debug, Clone, Default)]
pub struct Fingerprint {
    pub size: Option<u64>,
    pub crc32: Option<String>,
    pub md5: Option<String>,
    pub sha1: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Sha1,
    Md5,
    Crc32,
    Serial,
    Name,
}

impl Evidence {
    /// As the catalog stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Md5 => "md5",
            Self::Crc32 => "crc32",
            Self::Serial => "serial",
            Self::Name => "name",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// `redump`, `no-intro` or `mame`.
    pub source: String,
    pub list: String,
    pub version: String,
    /// The name of the entry as the list writes it.
    pub entry: String,
    pub title: String,
    pub region: Option<String>,
    pub revision: Option<String>,
    pub system: String,
    /// Entries of one list with the same value are editions of one game.
    pub parent: String,
    pub by: Evidence,
    /// The content is a known good copy. A serial or a name never says that.
    pub verified: bool,
}

/// What a downloaded database holds, for Settings and for the credits.
#[derive(Debug, Clone)]
pub struct List {
    pub source: String,
    pub name: String,
    pub version: String,
    pub notice: String,
}

/// A title of one console, prepared for comparing.
struct Candidate {
    entry: i64,
    /// Sorted.
    pairs: Vec<(char, char)>,
    numbers: Vec<String>,
}

pub struct Reference {
    /// In the order of Settings, by default the project's database first, then the files
    /// that the person added, oldest first. A match by content in any of them comes before a match by name in any, and among matches
    /// of one kind the first database decides. Recognition asks before such a match changes a
    /// game that has a match already.
    dbs: Vec<Connection>,
    /// Whether each database has details of games, as added files can.
    has_details: Vec<bool>,
    /// The name of each database's file without its ending, which is the id of an added one.
    names: Vec<String>,
    /// Titles per database and console, read on the first unknown name.
    titles: RefCell<HashMap<(usize, String), Vec<Candidate>>>,
}

/// One detail that a database gives of a game.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    /// The source of its list, such as `libretro-database` or `catver.ini`.
    pub database: String,
    /// The name of its list, such as `MAME`.
    pub list: String,
    /// The id of the added database, as the order of Settings names it.
    pub id: String,
    /// As the list writes it, such as `Category`, `users` or `year`.
    pub key: String,
    pub value: String,
}

fn unreadable(e: rusqlite::Error) -> Error {
    Error::Invalid(format!("the game database could not be read: {e}"))
}

fn blob(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}

/// Two-letter pairs of the title key, so that a typo costs little. Sorted, each once.
fn pairs(title: &str) -> Vec<(char, char)> {
    let chars: Vec<char> = format!(" {} ", title_key(title)).chars().collect();
    let mut pairs: Vec<_> = chars.windows(2).map(|w| (w[0], w[1])).collect();
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}

/// How many pairs both have. A title is compared with every one of its console, and walking
/// two sorted lists is much quicker than looking up each pair.
fn common(mut a: &[(char, char)], mut b: &[(char, char)]) -> usize {
    let mut count = 0;
    while let ([first, rest @ ..], [other, others @ ..]) = (a, b) {
        count += usize::from(first == other);
        (a, b) = match first.cmp(other) {
            Ordering::Less => (rest, b),
            Ordering::Equal => (rest, others),
            Ordering::Greater => (a, others),
        };
    }
    count
}

/// `Star Hopper 2` is another game than `Star Hopper 3`, however alike.
fn numbers(title: &str) -> Vec<String> {
    let roman = ["ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
    let is_number =
        |w: &String| w.bytes().all(|b| b.is_ascii_digit()) || roman.contains(&w.as_str());
    let words = title.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase);
    words.filter(|w| !w.is_empty() && is_number(w)).collect()
}

impl Reference {
    /// No database.
    pub fn none() -> Self {
        let (dbs, has_details, names) = (Vec::new(), Vec::new(), Vec::new());
        Self { dbs, has_details, names, titles: RefCell::default() }
    }

    /// Opens the database read-only. A file that is not there is not an error.
    pub fn open(path: &Path) -> Result<Self> {
        let mut found = Self::none();
        if let Some(db) = connect(path)? {
            found.add(path, db)?;
        }
        Ok(found)
    }

    fn add(&mut self, path: &Path, db: Connection) -> Result<()> {
        let has_details = db
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'details'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map_err(unreadable)?;
        self.has_details.push(has_details == 1);
        self.names.push(path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        self.dbs.push(db);
        Ok(())
    }

    /// The databases at `paths`, the first one first: the order of Settings, see
    /// [`database_files::in_order`]. One that can't be read is left out, and returned with the
    /// reason.
    pub fn open_all(paths: &[PathBuf]) -> (Self, Vec<Error>) {
        let (mut found, mut broken) = (Self::none(), Vec::new());
        for file in paths {
            match connect(file).and_then(|db| db.map_or(Ok(()), |db| found.add(file, db))) {
                Ok(()) => {}
                Err(error) => broken.push(error),
            }
        }
        (found, broken)
    }

    pub fn is_available(&self) -> bool {
        !self.dbs.is_empty()
    }

    /// One for each database, which changes with every list or version in it.
    pub(crate) fn ids(&self) -> Result<Vec<String>> {
        self.dbs.iter().zip(&self.has_details).map(|(db, details)| id_of(db, *details)).collect()
    }

    /// The arcade lists of the databases in their order, each only with those of the named sets
    /// that it knows and the sets that these rely on.
    pub(crate) fn arcade_lists(&self, sets: &[String]) -> Result<Vec<SetList>> {
        let mut found = Vec::new();
        for (db, _) in self.dbs.iter().zip(&self.has_details).filter(|(_, has)| **has) {
            found.extend(arcade_sets::read(db, sets).map_err(unreadable)?);
        }
        Ok(found)
    }

    pub fn lists(&self) -> Result<Vec<List>> {
        let mut all = Vec::new();
        for db in &self.dbs {
            all.extend(lists(db)?);
        }
        Ok(all)
    }

    /// A file by its content. Give every form of it, such as raw and without header.
    /// An entry of `system` is preferred, another console still counts.
    pub fn file(&self, system: Option<&str>, forms: &[Fingerprint]) -> Result<Option<Match>> {
        for db in &self.dbs {
            if let Some(found) = file(db, system, forms).map_err(unreadable)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// A disc by the content of its tracks, cue or GDI text left out, else by the
    /// serial on the disc. It is verified only when exactly the entry's tracks are there.
    pub fn disc(
        &self,
        system: Option<&str>,
        tracks: &[Fingerprint],
        serial: Option<&str>,
    ) -> Result<Option<Match>> {
        for db in &self.dbs {
            if let Some(found) = by_tracks(db, system, tracks).map_err(unreadable)? {
                return Ok(Some(found));
            }
        }
        let Some(serial) = serial else { return Ok(None) };
        for db in &self.dbs {
            if let Some(found) = by_serial(db, system, serial).map_err(unreadable)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// An entry of this console with the same name, tags included. `name` has no
    /// extension. This is a suggestion, never proof.
    pub fn name(&self, system: &str, name: &str) -> Result<Option<Match>> {
        for db in &self.dbs {
            let mut query = db
                .prepare_cached("SELECT id FROM entries WHERE name_key = ?1")
                .map_err(unreadable)?;
            let ids = query
                .query_map([name_key(name)], |r| r.get(0))
                .and_then(Iterator::collect::<rusqlite::Result<Vec<i64>>>)
                .map_err(unreadable)?;
            let mut found = matches(db, &ids, Evidence::Name).map_err(unreadable)?;
            found.retain(|(_, m)| m.system == system);
            if let Some((_, found)) = prefer(found, Some(system)) {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// What the databases say of a game of `system` by these names, such as its set name or the
    /// entry it was recognised as. The first database comes first. A list of another console
    /// says nothing, and a support file, which has no console, speaks only of arcade sets. An
    /// arcade set is known by its name in every arcade list.
    pub fn details(&self, system: &str, names: &[&str]) -> Result<Vec<Detail>> {
        let is_arcade = has_sets(system);
        let mut found = Vec::new();
        let all = self.dbs.iter().zip(&self.names).zip(&self.has_details);
        for ((db, id), _) in all.filter(|(_, has)| **has) {
            let mut query = db
                .prepare_cached(
                    "SELECT l.source, l.system, l.name, d.field, d.value FROM details d
                     JOIN lists l ON l.id = d.list_id
                     WHERE d.name = ?1 AND d.field <> 'set' ORDER BY d.list_id, d.rowid",
                )
                .map_err(unreadable)?;
            for name in names {
                let rows = query
                    .query_map([name], |r| {
                        let system: Option<String> = r.get(1)?;
                        let detail = Detail {
                            database: r.get(0)?,
                            list: r.get(2)?,
                            id: id.clone(),
                            key: r.get(3)?,
                            value: r.get(4)?,
                        };
                        Ok((system, detail))
                    })
                    .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
                    .map_err(unreadable)?;
                found.extend(rows.into_iter().filter_map(|(of, detail)| {
                    // Arcade sets have one name in MAME, FinalBurn Neo and the support files.
                    let fits = match of {
                        Some(of) => of == system || is_arcade && has_sets(&of),
                        None => is_arcade,
                    };
                    fits.then_some(detail)
                }));
            }
        }
        Ok(found)
    }

    /// Up to three games of this console with a similar title, best first, to ask
    /// about. The score is the share of two-letter pairs both titles have, from 0 to 1.
    /// Tags are ignored and numbers must be equal.
    pub fn similar(&self, system: &str, name: &str) -> Result<Vec<(Match, f32)>> {
        let title = names::parse(&format!("{name}.rom"), false).title;
        let (wanted, wanted_numbers) = (pairs(&title), numbers(&title));
        let mut titles = self.titles.borrow_mut();
        let mut scored: Vec<(f32, usize, i64)> = Vec::new();
        for (at, db) in self.dbs.iter().enumerate() {
            let key = (at, system.to_string());
            if !titles.contains_key(&key) {
                titles.insert(key.clone(), candidates(db, system).map_err(unreadable)?);
            }
            scored.extend(titles[&key].iter().filter(|c| c.numbers == wanted_numbers).filter_map(
                |c| {
                    let common = common(&wanted, &c.pairs);
                    let score = 2.0 * common as f32 / (wanted.len() + c.pairs.len()).max(1) as f32;
                    (score >= SIMILAR).then_some((score, at, c.entry))
                },
            ));
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let mut seen = HashSet::new();
        let mut result = Vec::new();
        for (score, at, id) in scored {
            for (_, m) in matches(&self.dbs[at], &[id], Evidence::Name).map_err(unreadable)? {
                if seen.insert(m.parent.clone()) {
                    result.push((m, score));
                }
            }
            if result.len() == 3 {
                break;
            }
        }
        Ok(result)
    }
}

/// A game database, read-only. `None` when there is no file.
fn connect(path: &Path) -> Result<Option<Connection>> {
    if !path.exists() {
        return Ok(None);
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = Connection::open_with_flags(path, flags).map_err(unreadable)?;
    // The file may be one a person picked: its schema gets no say.
    db.execute_batch("PRAGMA trusted_schema = OFF").map_err(unreadable)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(unreadable)?;
    let tables: i64 = db
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table'
             AND name IN ('lists', 'entries', 'files', 'serials')",
            [],
            |r| r.get(0),
        )
        .map_err(unreadable)?;
    if version != SCHEMA || tables != 4 {
        return Err(Error::Invalid(format!(
            "{}: not a game database this app can read",
            path.display()
        )));
    }
    Ok(Some(db))
}

fn id_of(db: &Connection, has_details: bool) -> Result<String> {
    let lists = lists(db)?.into_iter();
    let names: Vec<_> = lists.map(|list| (list.source, list.name, list.version)).collect();
    let sets = if has_details { arcade_sets::are_kept(db).map_err(unreadable)? } else { None };
    // An arcade list that is read again says more of the same sets, also in the same version.
    Ok(hash::sha256_of(match sets {
        Some(kept) => format!("{names:?} sets: {kept}"),
        None => format!("{names:?}"),
    }))
}

fn lists(db: &Connection) -> Result<Vec<List>> {
    let mut query = db
        .prepare("SELECT source, name, version, notice FROM lists ORDER BY id")
        .map_err(unreadable)?;
    let rows = query
        .query_map([], |r| {
            Ok(List { source: r.get(0)?, name: r.get(1)?, version: r.get(2)?, notice: r.get(3)? })
        })
        .map_err(unreadable)?;
    rows.collect::<rusqlite::Result<_>>().map_err(unreadable)
}

fn file(
    db: &Connection,
    system: Option<&str>,
    forms: &[Fingerprint],
) -> rusqlite::Result<Option<Match>> {
    for by in [Evidence::Sha1, Evidence::Md5, Evidence::Crc32] {
        for form in forms {
            let found = hits(db, form, by)?;
            if found.is_empty() {
                continue;
            }
            // Without a SHA-1 a CRC32 can stand for two different files.
            let distinct: HashSet<_> = found.iter().filter_map(|h| h.sha1.as_ref()).collect();
            let ambiguous = by == Evidence::Crc32 && form.sha1.is_none() && distinct.len() > 1;
            let ids: Vec<i64> = found.iter().map(|h| h.entry).collect();
            let matches = matches(db, &ids, by)?;
            if ambiguous && !same_game(&matches) {
                return Ok(None);
            }
            return Ok(prefer(matches, system).map(|(id, mut m)| {
                m.verified = !found.iter().any(|h| h.entry == id && h.bad);
                m
            }));
        }
    }
    Ok(None)
}

fn by_serial(
    db: &Connection,
    system: Option<&str>,
    serial: &str,
) -> rusqlite::Result<Option<Match>> {
    let serial: String = serial.chars().filter(char::is_ascii_alphanumeric).collect();
    let mut query = db.prepare_cached("SELECT entry_id FROM serials WHERE serial = ?1")?;
    let ids = query
        .query_map([serial.to_ascii_uppercase()], |r| r.get(0))
        .and_then(Iterator::collect::<rusqlite::Result<Vec<i64>>>)?;
    let mut found = matches(db, &ids, Evidence::Serial)?;
    if let Some(system) = system {
        found.retain(|(_, m)| m.system == system);
    }
    if !same_game(&found) {
        return Ok(None);
    }
    // Several revisions can carry one serial: then the revision is not known.
    let several = found.iter().any(|(_, m)| m.revision != found[0].1.revision);
    Ok(prefer(found, system).map(|(_, mut m)| {
        if several {
            m.revision = None;
        }
        m
    }))
}

fn candidates(db: &Connection, system: &str) -> rusqlite::Result<Vec<Candidate>> {
    let mut query = db.prepare(
        "SELECT min(e.id), e.title FROM entries e JOIN lists l ON l.id = e.list_id
         WHERE l.system = ?1 GROUP BY e.title",
    )?;
    let rows = query.query_map([system], |r| {
        let title: String = r.get(1)?;
        Ok(Candidate { entry: r.get(0)?, pairs: pairs(&title), numbers: numbers(&title) })
    })?;
    rows.collect()
}

struct Hit {
    entry: i64,
    sha1: Option<Vec<u8>>,
    bad: bool,
}

/// Files that agree with the form on one kind of digest and contradict it on none.
fn hits(db: &Connection, form: &Fingerprint, by: Evidence) -> rusqlite::Result<Vec<Hit>> {
    let sha1 = form.sha1.as_deref().and_then(blob);
    let md5 = form.md5.as_deref().and_then(blob);
    let crc32 = form.crc32.as_deref().and_then(|c| u32::from_str_radix(c, 16).ok());
    let size = form.size.and_then(|s| i64::try_from(s).ok());
    let (condition, keys): (&str, Vec<&dyn rusqlite::ToSql>) = match by {
        Evidence::Sha1 if sha1.is_some() => ("sha1 = ?1", vec![&sha1]),
        Evidence::Md5 if md5.is_some() => ("md5 = ?1", vec![&md5]),
        Evidence::Crc32 if crc32.is_some() && size.is_some() => {
            ("crc32 = ?1 AND size = ?2", vec![&crc32, &size])
        }
        _ => return Ok(Vec::new()),
    };
    let sql = format!("SELECT entry_id, sha1, md5, size, bad FROM files WHERE {condition}");
    let mut query = db.prepare_cached(&sql)?;
    let mut rows = query.query(params_from_iter(keys))?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let other_sha1: Option<Vec<u8>> = row.get(1)?;
        let other_md5: Option<Vec<u8>> = row.get(2)?;
        let other_size: Option<i64> = row.get(3)?;
        let differs =
            |a: &Option<Vec<u8>>, b: &Option<Vec<u8>>| a.is_some() && b.is_some() && a != b;
        let other_length = size.is_some() && other_size.is_some() && size != other_size;
        if differs(&sha1, &other_sha1) || differs(&md5, &other_md5) || other_length {
            continue;
        }
        found.push(Hit { entry: row.get(0)?, sha1: other_sha1, bad: row.get(4)? });
    }
    Ok(found)
}

/// The entries with their lists. Redump and No-Intro come before MAME.
fn matches(db: &Connection, ids: &[i64], by: Evidence) -> rusqlite::Result<Vec<(i64, Match)>> {
    let mut query = db.prepare_cached(
        "SELECT l.source, l.name, l.version, e.name, e.title, e.region, l.system, e.parent
         FROM entries e JOIN lists l ON l.id = e.list_id WHERE e.id = ?1",
    )?;
    let mut found = Vec::new();
    for &id in ids {
        let row = query.query_row(params![id], |r| {
            let entry: String = r.get(3)?;
            Ok(Match {
                source: r.get(0)?,
                list: r.get(1)?,
                version: r.get(2)?,
                title: r.get(4)?,
                region: r.get(5)?,
                // Lists added by an earlier version know fewer words in their own column.
                revision: names::parse(&format!("{entry}.rom"), false).version(),
                entry,
                system: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                parent: r.get(7)?,
                by,
                verified: false,
            })
        });
        found.extend(row.optional()?.map(|m| (id, m)));
    }
    found.sort_by_key(|(id, m)| (m.source == "mame", *id));
    Ok(found)
}

fn same_game(found: &[(i64, Match)]) -> bool {
    found.windows(2).all(|w| (&w[0].1.title, &w[0].1.region) == (&w[1].1.title, &w[1].1.region))
}

fn prefer(found: Vec<(i64, Match)>, system: Option<&str>) -> Option<(i64, Match)> {
    let at = found.iter().position(|(_, m)| Some(m.system.as_str()) == system).unwrap_or(0);
    found.into_iter().nth(at)
}

/// The entry that holds the largest track and most of the others.
fn by_tracks(
    db: &Connection,
    system: Option<&str>,
    tracks: &[Fingerprint],
) -> rusqlite::Result<Option<Match>> {
    let mut found: Vec<Vec<Hit>> = Vec::new();
    for track in tracks {
        let mut entries = Vec::new();
        for by in [Evidence::Sha1, Evidence::Md5, Evidence::Crc32] {
            entries = hits(db, track, by)?;
            if !entries.is_empty() {
                break;
            }
        }
        found.push(entries);
    }
    // Short audio tracks and pregaps are shared between discs, the largest is not.
    let largest = (0..tracks.len()).max_by_key(|&i| tracks[i].size);
    let Some(largest) = largest else { return Ok(None) };
    let count = |id: i64| found.iter().filter(|hits| hits.iter().any(|h| h.entry == id)).count();
    let best = found[largest].iter().map(|h| count(h.entry)).max().unwrap_or(0);
    let ids: Vec<i64> =
        found[largest].iter().map(|h| h.entry).filter(|&id| count(id) == best).collect();
    let by = match &tracks[largest] {
        t if t.sha1.is_some() => Evidence::Sha1,
        t if t.md5.is_some() => Evidence::Md5,
        _ => Evidence::Crc32,
    };
    let matches = matches(db, &ids, by)?;
    if !same_game(&matches) {
        return Ok(None);
    }
    let Some((id, mut m)) = prefer(matches, system) else { return Ok(None) };
    let expected: usize =
        db.query_row("SELECT count(*) FROM files WHERE entry_id = ?1 AND NOT sheet", [id], |r| {
            r.get(0)
        })?;
    let bad = found.iter().flatten().any(|h| h.entry == id && h.bad);
    m.verified = !bad && best == tracks.len() && expected == tracks.len();
    Ok(Some(m))
}
