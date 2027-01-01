//! Database files that the person adds from the computer: DAT lists in Logiqx XML or
//! clrmamepro text, MAME's `-listxml` and software lists, a zip with a whole pack of them, and
//! support files such as `catver.ini`. Each added file becomes a game database of its own in
//! one folder, apart from the project's, so that removing it takes nothing else along.
//!
//! They live in the vault's `databases` folder, so that they move with it (D-100), and the
//! catalog keeps their order. The vault keeps what recognition found: titles go into the catalog
//! like other details, and `lookups` remembers which databases a game was looked up in.
//! Removing a file therefore changes no game, and adding one looks every game up again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write as _};
use std::path::{Path, PathBuf};

use formats::arcade::has_sets;
use formats::dat::{self, Dat, Header};
use formats::model::Field;
use formats::systems;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::database_sources::{self, Downloaded};
use super::write::{self, ListRow, SCHEMA};
use super::{arcade_sets, connect, database_details, unreadable};
use crate::catalog::Catalog;
use crate::error::IoPath;
use crate::progress::Progress;
use crate::vault::Vault;
use crate::{Error, Result};
use crate::{durable, hash};

#[cfg(test)]
mod tests;

/// What a file brings, shown before it is added.
#[derive(Debug)]
pub struct Prepared {
    /// The file's name.
    pub name: String,
    pub consoles: Vec<Console>,
    pub support: Vec<Support>,
    /// Files in it that are no list, or that could not be read, with the reason.
    pub skipped: Vec<Skipped>,
    staged: NamedTempFile,
    /// The game lists of each console.
    lists: HashMap<String, Vec<i64>>,
    /// What the sites said of the downloaded files, remembered once it is added.
    pub(super) downloaded: Option<Downloaded>,
}

impl Prepared {
    /// For a download, what to remember once it is added: [`Downloaded::remember`].
    pub fn take_downloaded(&mut self) -> Option<Downloaded> {
        self.downloaded.take()
    }
}

/// The lists of one console, as their names call it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Console {
    /// Such as `Commodore Amiga` for TOSEC's `Commodore Amiga - Games - [ADF]`.
    pub name: String,
    /// The vault's console, `None` when the name says nothing the app knows. Then the person
    /// is asked.
    pub system: Option<String>,
    pub lists: usize,
    /// Each edition and disc of a game counts once.
    pub games: usize,
}

/// A support file such as `catver.ini`: details of sets by name.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Support {
    pub name: String,
    pub sets: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Skipped {
    pub name: String,
    pub reason: String,
}

fn failed(e: rusqlite::Error) -> Error {
    Error::Invalid(format!("the database file could not be written: {e}"))
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The folder of the vault with the databases that the person added.
pub const FOLDER: &str = "databases";
/// The project's database, in the order of the databases.
pub const PROJECT: &str = "project";
/// The key of the order in the catalog's `meta`: JSON of the ids, the first one wins.
const ORDER: &str = "database_order";
/// Begins the notice of a file of the person's.
const PERSONS: &str = "Added by you from ";

/// Whether a notice is that of a file of the person's, also as earlier versions worded it.
pub(crate) fn is_persons(notice: &str) -> bool {
    notice.starts_with(PERSONS)
        || (notice.starts_with("Added from ") && notice.ends_with(" on this computer"))
}

pub fn folder(vault: &Vault) -> PathBuf {
    vault.root().join(FOLDER)
}

/// The databases with their ids in the order that the person chose: [`PROJECT`] for the
/// project's database at `project`, when it is there, and the number of each added one. By
/// default the project's comes first and the added ones follow in the order they came. One
/// that is new goes last.
pub fn in_order(vault: &Vault, project: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut all = Vec::new();
    if project.is_file() {
        all.push((PROJECT.to_string(), project.to_path_buf()));
    }
    for path in files(&folder(vault))? {
        all.push((stem(&path.to_string_lossy()).to_string(), path));
    }
    let order = chosen_order(&vault.catalog)?;
    all.sort_by_key(|(id, _)| order.iter().position(|known| known == id).unwrap_or(usize::MAX));
    Ok(all)
}

/// The ids of the databases as the person put them in order, empty until they do.
pub(crate) fn chosen_order(catalog: &Catalog) -> Result<Vec<String>> {
    Ok(serde_json::from_str(&catalog.meta(ORDER)?.unwrap_or_default()).unwrap_or_default())
}

/// Puts the databases in this order. It has to name each of them once.
pub fn set_order(vault: &Vault, project: &Path, ids: &[String]) -> Result<()> {
    let mut known: Vec<String> = in_order(vault, project)?.into_iter().map(|(id, _)| id).collect();
    let mut wanted = ids.to_vec();
    known.sort();
    wanted.sort();
    if known != wanted {
        return Err(Error::Refused("The databases changed meanwhile. Try again.".into()));
    }
    let text = serde_json::to_string(ids).map_err(|e| Error::Invalid(e.to_string()))?;
    vault.catalog.set_meta(ORDER, &text)
}

/// What a database holds, for Settings and the credits.
#[derive(Debug, Clone, PartialEq)]
pub struct About {
    /// As its first list names its source: the file, or the site it was downloaded from.
    pub name: String,
    pub consoles: usize,
    /// Each edition and disc of a game counts once.
    pub games: usize,
    /// The newest date of its lists, else their newest version.
    pub version: String,
    /// Where it came from and on which terms, as its lists say, each once.
    pub notice: String,
    pub bytes: u64,
    /// The details that it can fill in, in the order of [`database_details::FIELDS`], then those
    /// that only arcade sets get.
    pub fields: Vec<Field>,
    /// An earlier version read its arcade list and kept no chip files, so it only knows the
    /// names of its sets until it is read again.
    pub read_again: bool,
}

pub fn about(path: &Path) -> Result<About> {
    let db = connect(path)?.ok_or_else(|| Error::Invalid(format!("{} is gone", path.display())))?;
    let read = || -> rusqlite::Result<About> {
        let (name, consoles, version) = db.query_row(
            "SELECT (SELECT source FROM lists ORDER BY id LIMIT 1),
                    count(DISTINCT system), coalesce(max(nullif(date, '')), max(version))
             FROM lists",
            [],
            |r| Ok((r.get::<_, Option<String>>(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?)),
        )?;
        let games = db.query_row(
            "SELECT count(*) FROM (SELECT DISTINCT list_id, parent FROM entries)",
            [],
            |r| r.get(0),
        )?;
        let notice = db.query_row(
            "SELECT group_concat(notice, ' ') FROM
               (SELECT notice FROM lists WHERE notice != '' GROUP BY notice ORDER BY min(id))",
            [],
            |r| r.get::<_, Option<String>>(0),
        )?;
        let [name, version, notice] = [name, version, notice].map(Option::unwrap_or_default);
        let (mut fields, mut read_again) = (Vec::new(), false);
        // The project's database has no details.
        if db.table_exists(None, "details")? {
            let mut keys = db.prepare("SELECT DISTINCT field FROM details")?;
            let keys: Vec<String> =
                keys.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            let given: HashSet<Field> =
                keys.iter().filter_map(|key| database_details::field_of(key)).collect();
            fields = database_details::FIELDS.into_iter().filter(|f| given.contains(f)).collect();
            if keys.iter().any(|key| key == arcade_sets::DESCRIPTION) {
                fields.extend(database_details::OF_SETS);
            }
            read_again = arcade_sets::are_kept(&db)? == Some(false);
        }
        Ok(About { name, consoles, games, version, notice, bytes: 0, fields, read_again })
    };
    let bytes = fs::metadata(path).at(path)?.len();
    Ok(About { bytes, ..read().map_err(unreadable)? })
}

/// The added databases in `folder`, oldest first. A folder that isn't there holds none.
pub fn files(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.at(folder)?,
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry.at(folder)?.path();
        let name = path.to_string_lossy();
        // Only names that the app gave, which are numbers.
        if let Ok(number) = stem(&name).parse::<u64>()
            && is_id(stem(&name))
            && extension(&name) == "sqlite"
        {
            found.push((number, path));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

/// Added files are numbered in the order they came.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

/// Reads a file into a staged database in `folder`, which [`add`] keeps. Nothing is added
/// until then, and the staged copy goes when the answer is dropped. One file is read at a time:
/// a read removes what an earlier one left, also after a crash.
pub fn read(path: &Path, folder: &Path, progress: &dyn Progress) -> Result<Prepared> {
    let name = file_name(&path.to_string_lossy()).to_string();
    let notice = format!("{PERSONS}{name}");
    read_files(&name, &notice, &[path.to_path_buf()], folder, progress)
}

/// [`read`] for several files that come as one database, such as the lists of a download.
/// `notice` goes into each list, for the credits.
pub(crate) fn read_files(
    name: &str,
    notice: &str,
    paths: &[PathBuf],
    folder: &Path,
    progress: &dyn Progress,
) -> Result<Prepared> {
    fs::create_dir_all(folder).at(folder)?;
    // What a read left that the app could not finish.
    for entry in fs::read_dir(folder).at(folder)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGED) {
            fs::remove_file(entry.path()).at(entry.path())?;
        }
    }
    let staged = tempfile::Builder::new().prefix(STAGED).tempfile_in(folder).at(folder)?;
    let db = Connection::open(staged.path()).map_err(failed)?;
    // A staged file that is cut off is thrown away, so it needs no journal.
    db.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")
        .and_then(|()| db.execute_batch(SCHEMA))
        .and_then(|()| db.execute_batch(DETAILS))
        .and_then(|()| db.execute_batch("BEGIN"))
        .map_err(failed)?;
    let mut reading = Reading::new(&db, name, notice);
    // A zip says how large its members are, but it can lie. The budget counts what was read.
    let mut unpacked = 0;
    for path in paths {
        let file = file_name(&path.to_string_lossy()).to_string();
        if extension(&file) != "zip" {
            reading.one(&file, BufReader::new(File::open(path).at(path)?))?;
            continue;
        }
        let broken = |e: zip::result::ZipError| Error::Invalid(format!("{file}: {e}"));
        let mut archive = zip::ZipArchive::new(File::open(path).at(path)?).map_err(broken)?;
        let total = archive.len() as u64;
        // One member at a time, straight from the zip: a pack is never unpacked.
        for index in 0..archive.len() {
            progress.check()?;
            let name = archive.name_for_index(index).unwrap_or_default().to_string();
            progress.report("database-file", index as u64, total, &name);
            match archive.by_index(index) {
                Ok(member) if member.is_dir() => {}
                Ok(member) => {
                    let packed = member.compressed_size();
                    let limit = (packed.saturating_mul(MAX_RATIO)).max(MIN_LIMIT);
                    let left = MAX_UNPACKED.saturating_sub(unpacked).min(limit);
                    let member = Capped { inner: member, left, read: &mut unpacked };
                    reading.one(&name, BufReader::new(member))?;
                }
                // Such as a way of packing that the app doesn't read.
                Err(e) => reading.skipped.push(Skipped { name, reason: e.to_string() }),
            }
        }
    }
    let Reading { consoles, lists, support, skipped, .. } = reading;
    db.execute_batch("COMMIT").map_err(failed)?;
    db.close().map_err(|(_, e)| failed(e))?;
    if consoles.is_empty() && support.is_empty() {
        let why = skipped.first().map_or(String::new(), |s| format!(": {}", s.reason));
        return Err(Error::Refused(format!("{name} holds no game list or support file{why}")));
    }
    let consoles =
        consoles.into_values().map(|(console, games)| Console { games: games.len(), ..console });
    let name = name.to_string();
    let consoles = consoles.collect();
    Ok(Prepared { name, consoles, support, skipped, staged, lists, downloaded: None })
}

/// Details of sets and entries by name, from support files and from lists that have them, such
/// as MAME's and libretro's. Only added files have them: the project's database holds names and
/// fingerprints and nothing else.
const DETAILS: &str = "
    CREATE TABLE details (
      list_id INTEGER NOT NULL REFERENCES lists(id),
      name TEXT NOT NULL,  -- the set, or the entry as the list names or describes it; empty for
                           -- the mark of `arcade_sets`
      field TEXT NOT NULL, -- the section, such as Category, the kind of file, such as genre, or
                           -- the list's own key, such as year or users
      value TEXT NOT NULL
    );
    CREATE INDEX details_name ON details(name);";

/// Real lists unpack to a few times their packed size: MAME's 0.289 list 17 times, the lists of
/// the TOSEC pack at most 6.7 times. A member that unpacks to far more is a bomb.
const MAX_RATIO: u64 = 40;
/// A list is kept in memory while it is written, about a kilobyte a game. MAME's list has
/// 48,000 machines, the largest TOSEC list 61,454 games.
const MAX_GAMES: usize = 250_000;
/// A small member may pack better than a large one.
const MIN_LIMIT: u64 = 1 << 20;
/// All members of one zip together. The TOSEC pack holds 417 MB, MAME's list 327 MB.
const MAX_UNPACKED: u64 = 2 << 30;

/// Stops reading a member of a zip at its limit.
struct Capped<'a, R> {
    inner: R,
    left: u64,
    /// Of all members so far.
    read: &'a mut u64,
}

impl<R: Read> Read for Capped<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 {
            // Exactly at the limit is still fine.
            return match self.inner.read(&mut [0])? {
                0 => Ok(0),
                _ => Err(std::io::Error::other("it unpacks to far more than a game list does")),
            };
        }
        let most = buffer.len().min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let length = self.inner.read(&mut buffer[..most])?;
        self.left -= length as u64;
        *self.read += length as u64;
        Ok(length)
    }
}

/// The start of the name of a database that is being read.
const STAGED: &str = ".adding-";
/// Which vaults had their copies of the files in the app's data folder.
const COPIED: &str = "copied.json";
/// The databases that left a vault, by SHA-256.
const REMOVED: &str = "removed.json";

struct Reading<'a> {
    db: &'a Connection,
    /// The added file, which every list names as its source.
    source: &'a str,
    /// Where the lists came from and on which terms.
    notice: &'a str,
    /// By name, with the games of its lists.
    consoles: BTreeMap<String, (Console, HashSet<String>)>,
    lists: HashMap<String, Vec<i64>>,
    support: Vec<Support>,
    skipped: Vec<Skipped>,
}

impl<'a> Reading<'a> {
    fn new(db: &'a Connection, source: &'a str, notice: &'a str) -> Self {
        let (consoles, lists, support, skipped) =
            (BTreeMap::new(), HashMap::new(), Vec::new(), Vec::new());
        Reading { db, source, notice, consoles, lists, support, skipped }
    }

    /// One file, or one member of a zip. A file that is no list is named and skipped.
    fn one(&mut self, name: &str, reader: impl BufRead) -> Result<()> {
        let why = match extension(name).as_str() {
            "dat" | "xml" => {
                let (mut games, mut over) = (Vec::new(), false);
                let read = dat::read(reader, |game| match games.len() < MAX_GAMES {
                    true => games.push(game),
                    false => over = true,
                });
                match read {
                    Ok(header) if !over => return self.list(name, &Dat { header, games }),
                    Ok(_) => "it holds more games than any game list does".into(),
                    Err(e) => e.problem,
                }
            }
            "ini" => match self.details(name, reader)? {
                None => return Ok(()),
                Some(why) => why,
            },
            _ => "not a game list or a support file".into(),
        };
        self.skipped.push(Skipped { name: name.into(), reason: why });
        Ok(())
    }

    fn add_list(&self, name: &str, header: &Header, system: Option<&str>) -> Result<i64> {
        let date = if header.date.is_empty() { &header.version } else { &header.date };
        let (source, version, notice) = (self.source, header.version.as_str(), self.notice);
        let row = ListRow { source, name, version, date, notice, system };
        write::add_list(self.db, &row).map_err(failed)
    }

    fn list(&mut self, file: &str, list: &Dat) -> Result<()> {
        let header = &list.header;
        let name = if header.name.is_empty() { stem(file) } else { header.name.as_str() };
        let console = console_name(name, header);
        let system = write::system_of(None, name).or_else(|| suggest(&console));
        let id = self.add_list(name, header, system)?;
        // Titles come from descriptions: MAME and FBNeo name a set by a short code, and the
        // description of a game in other lists is its name.
        let games = write::add_entries(self.db, id, true, list, None).map_err(failed)?;
        self.game_details(id, list).map_err(failed)?;
        // A list without a known console may become one of arcade games.
        if system.is_none_or(has_sets) {
            arcade_sets::write(self.db, id, list).map_err(failed)?;
        }
        let (found, known) = self.consoles.entry(console.clone()).or_insert_with(|| {
            let found = Console { name: console.clone(), system: None, lists: 0, games: 0 };
            (found, HashSet::new())
        });
        found.lists += 1;
        found.system = found.system.take().or(system.map(Into::into));
        known.extend(games);
        self.lists.entry(console).or_default().push(id);
        Ok(())
    }

    /// What a list says of its games beyond names, such as MAME's year and players or
    /// libretro's genre. A set is found by its name, an entry also by its description.
    fn game_details(&self, list: i64, dat: &Dat) -> rusqlite::Result<()> {
        let mut insert = self.db.prepare_cached(
            "INSERT INTO details (list_id, name, field, value) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for game in dat.games.iter().filter(|game| !game.name.is_empty()) {
            let year = ("year".to_string(), game.year.clone());
            let maker = ("manufacturer".to_string(), game.manufacturer.clone());
            let details = [year, maker].into_iter().chain(game.details.iter().cloned());
            let details: Vec<_> = details.filter(|(_, value)| !value.trim().is_empty()).collect();
            let described = Some(&game.description).filter(|d| !d.is_empty() && **d != game.name);
            for name in std::iter::once(&game.name).chain(described) {
                for (field, value) in &details {
                    insert.execute(params![list, name, field, value.trim()])?;
                }
            }
        }
        Ok(())
    }

    /// A support file, or why it was skipped.
    fn details(&mut self, file: &str, reader: impl BufRead) -> Result<Option<String>> {
        let mut rows = Vec::new();
        let kind = stem(file).to_lowercase();
        let read = dat::read_support(reader, &kind, |set, field, value| {
            rows.push([set, field, value].map(String::from));
        });
        let version = match read {
            Ok(version) => version,
            Err(e) => return Ok(Some(e.problem)),
        };
        let header = Header { version, ..Header::default() };
        let id = self.add_list(file_name(file), &header, None)?;
        let mut insert = self
            .db
            .prepare_cached(
                "INSERT INTO details (list_id, name, field, value) VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(failed)?;
        for [set, field, value] in &rows {
            insert.execute(params![id, set, field, value]).map_err(failed)?;
        }
        let sets = rows.iter().map(|[set, ..]| set).collect::<HashSet<_>>().len();
        self.support.push(Support { name: file_name(file).into(), sets });
        Ok(None)
    }
}

/// The console in the name of a list. TOSEC writes `Commodore Amiga - Games - [ADF]`, other
/// lists `Nintendo - Game Boy (Parent-Clone)`.
fn console_name(list: &str, header: &Header) -> String {
    let mut name = list.trim();
    while let Some((shorter, _)) = name
        .strip_suffix(')')
        .and_then(|n| n.rsplit_once(" ("))
        .or_else(|| name.strip_suffix(']').and_then(|n| n.rsplit_once(" [")))
    {
        name = shorter.trim_end();
    }
    if header.description.contains("TOSEC") {
        name = name.split(" - ").next().unwrap_or(name);
    }
    name.to_string()
}

/// The vault's console for a console name. TOSEC joins names of one console with `&` and puts
/// the maker first: `Nintendo Famicom & Entertainment System`, `MSX MSX2`.
fn suggest(console: &str) -> Option<&'static str> {
    let maker = console.split(' ').next().unwrap_or_default();
    let parts = console.split(" & ").enumerate().map(|(at, part)| match at {
        0 => part.to_string(),
        _ => format!("{maker} {part}"),
    });
    let names = parts.flat_map(|part| {
        // A short rest such as `II` names too many things.
        let rest = part.split_once(' ').map(|(_, rest)| rest.to_string());
        [Some(part), rest.filter(|rest| rest.len() > 3)]
    });
    // FinalBurn Neo has one list for arcade games and one for each console it plays.
    let arcade = console.strip_suffix(" - Arcade Games").map(String::from);
    std::iter::once(console.to_string())
        .chain(arcade)
        .chain(names.flatten())
        .find_map(|name| systems::find(&name))
        .map(|system| system.id)
}

/// Keeps a file that [`read`] read. `systems` gives the person's console for a console name,
/// `None` to leave its lists out. A console that it doesn't name keeps the suggestion, and
/// one without a console is left out. It `replaces` an added file with its newer version,
/// which keeps the old one's place. Returns the id of the added file.
pub fn add(
    prepared: Prepared,
    folder: &Path,
    systems: &BTreeMap<String, Option<String>>,
    replaces: Option<&str>,
) -> Result<String> {
    let replaced = replaces.map(|id| path_of(folder, id)).transpose()?;
    let (mut keep, mut leave) = (Vec::new(), Vec::new());
    for console in &prepared.consoles {
        let system = systems.get(&console.name).unwrap_or(&console.system);
        if let Some(system) = system
            && systems::get(system).is_none()
        {
            return Err(Error::Invalid(format!("{system} is no console that the app knows")));
        }
        let ids = to_json(&prepared.lists[&console.name]);
        match system {
            Some(system) => keep.push((system, ids)),
            None => leave.push(ids),
        }
    }
    if keep.is_empty() && prepared.support.is_empty() {
        return Err(Error::Refused("Nothing is left to add: no list has a console.".into()));
    }
    let db = Connection::open(prepared.staged.path()).map_err(failed)?;
    let ids = "SELECT value FROM json_each(?1)";
    let entries = format!("SELECT id FROM entries WHERE list_id IN ({ids})");
    let change = || -> rusqlite::Result<()> {
        db.execute_batch("BEGIN")?;
        for (system, lists) in &keep {
            db.execute(
                &format!("UPDATE lists SET system = ?2 WHERE id IN ({ids})"),
                (lists, system),
            )?;
        }
        for lists in &leave {
            db.execute(&format!("DELETE FROM details WHERE list_id IN ({ids})"), [lists])?;
            db.execute(&format!("DELETE FROM serials WHERE entry_id IN ({entries})"), [lists])?;
            db.execute(&format!("DELETE FROM files WHERE entry_id IN ({entries})"), [lists])?;
            db.execute(&format!("DELETE FROM entries WHERE list_id IN ({ids})"), [lists])?;
            db.execute(&format!("DELETE FROM lists WHERE id IN ({ids})"), [lists])?;
        }
        db.execute_batch("COMMIT")?;
        if !leave.is_empty() {
            db.execute_batch("VACUUM")?;
        }
        Ok(())
    };
    change().map_err(failed)?;
    db.close().map_err(|(_, e)| failed(e))?;
    match replaced {
        Some((id, path)) => {
            forget(folder, &path)?;
            prepared.staged.persist(&path).map_err(|e| e.error).at(&path)?;
            Ok(id)
        }
        None => keep_new(prepared.staged, folder),
    }
}

/// Gives a staged database the next number.
fn keep_new(staged: NamedTempFile, folder: &Path) -> Result<String> {
    let last =
        files(folder)?.last().map_or(Some(0), |path| stem(&path.to_string_lossy()).parse().ok());
    let next = last.and_then(|last: u64| last.checked_add(1));
    let next = next.ok_or_else(|| Error::Invalid("no number is left for an added file".into()))?;
    let id = format!("{next:04}");
    let path = folder.join(format!("{id}.sqlite"));
    staged.persist_noclobber(&path).map_err(|e| e.error).at(&path)?;
    Ok(id)
}

/// The file of an added database, which has to be there.
fn path_of(folder: &Path, id: &str) -> Result<(String, PathBuf)> {
    let path = folder.join(format!("{id}.sqlite"));
    if !is_id(id) || !path.is_file() {
        return Err(Error::Invalid(format!("{id} is no added database file")));
    }
    Ok((id.to_string(), path))
}

/// Copies the databases that earlier versions kept in `old`, the app's data folder, into the
/// vault (D-100), oldest first, each behind those the vault has. Each vault that the app knows
/// gets its own copy when it opens, so a file leaves `old` only once every vault in `vaults`,
/// their ids, has had one, apart from those that the person stopped waiting for. A vault that
/// doesn't open, such as one on a drive that is away, keeps the files in `old`. `copied.json`
/// in `old` says which vaults had their copies, so a database that the person removed from a
/// vault doesn't come back. A copy that the vault has, or had until the person removed it, isn't
/// made twice, also after a stop before `copied.json` was written. Returns the ids of the
/// vaults that still wait for their copies.
pub fn move_into(old: &Path, vault: &Vault, vaults: &[String]) -> Result<Vec<String>> {
    let moving = files(old)?;
    let to = folder(vault);
    let record = old.join(COPIED);
    let mut copied = recall_copied(old);
    let mut sums = Vec::new();
    let mut here: Option<BTreeSet<String>> = None;
    for path in &moving {
        let sum = hash::sha256(path, &())?;
        let had = copied.vaults.get(&sum).is_some_and(|ids| ids.contains(vault.id()));
        if !had {
            if here.is_none() {
                fs::create_dir_all(&to).at(&to)?;
                let mut found = removed(&to);
                for path in files(&to)? {
                    found.insert(hash::sha256(&path, &())?);
                }
                here = Some(found);
            }
            if here.as_mut().is_some_and(|here| here.insert(sum.clone())) {
                let staged = tempfile::Builder::new().prefix(STAGED).tempfile_in(&to).at(&to)?;
                fs::copy(path, staged.path()).at(path)?;
                staged.as_file().sync_all().at(staged.path())?;
                let id = keep_new(staged, &to)?;
                durable::names(&to, [to.join(format!("{id}.sqlite")).as_path()])?;
            }
            copied.vaults.entry(sum.clone()).or_default().insert(vault.id().to_string());
        }
        sums.push(sum);
    }
    if !moving.is_empty() {
        database_sources::copy_memory(old, &to)?;
        write_json(&record, &copied)?;
    }
    let mut waiting: Vec<String> = Vec::new();
    for (path, sum) in moving.iter().zip(&sums) {
        let lacking: Vec<&String> = vaults
            .iter()
            .filter(|id| !copied.vaults[sum].contains(*id) && !copied.not_waited_for.contains(*id))
            .collect();
        if lacking.is_empty() {
            fs::remove_file(path).at(path)?;
        }
        for id in lacking {
            if !waiting.contains(id) {
                waiting.push(id.clone());
            }
        }
    }
    if files(old)?.is_empty() {
        // Unfinished downloads start again in the vault.
        for gone in [old.join("downloads"), database_sources::memory_of(old), record] {
            let removed =
                if gone.is_dir() { fs::remove_dir_all(&gone) } else { fs::remove_file(&gone) };
            match removed {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).at(&gone),
                _ => {}
            }
        }
    }
    Ok(waiting)
}

/// What `copied.json` in the app's data folder says.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Copied {
    /// The vaults that had their copy, by the SHA-256 of each file.
    vaults: BTreeMap<String, BTreeSet<String>>,
    /// The vaults that the person said not to wait for, such as one that was deleted.
    not_waited_for: BTreeSet<String>,
}

fn recall_copied(old: &Path) -> Copied {
    serde_json::from_slice(&fs::read(old.join(COPIED)).unwrap_or_default()).unwrap_or_default()
}

/// The files in `old` no longer wait for this vault. The next [`move_into`] removes those that
/// every other vault has.
pub fn stop_waiting(old: &Path, vault: &str) -> Result<()> {
    let mut copied = recall_copied(old);
    copied.not_waited_for.insert(vault.to_string());
    write_json(&old.join(COPIED), &copied)
}

/// The SHA-256 of the databases that were removed from `folder`, or replaced by a newer file,
/// so that a copy of the app's data folder doesn't bring one back.
fn removed(folder: &Path) -> BTreeSet<String> {
    serde_json::from_slice(&fs::read(folder.join(REMOVED)).unwrap_or_default()).unwrap_or_default()
}

/// Writes down that the file at `path` leaves `folder`, before it does.
fn forget(folder: &Path, path: &Path) -> Result<()> {
    let mut gone = removed(folder);
    if gone.insert(hash::sha256(path, &())?) {
        write_json(&folder.join(REMOVED), &gone)?;
    }
    Ok(())
}

/// Writes a small file whole or not at all.
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let new = path.with_extension("json.new");
    let bytes = serde_json::to_vec(value).map_err(|e| Error::Invalid(e.to_string()))?;
    // Through the file that wrote it: Windows syncs none that is only open for reading.
    let write = |mut file: File| file.write_all(&bytes).and_then(|()| file.sync_all());
    File::create(&new).and_then(write).at(&new)?;
    fs::rename(&new, path).at(path)
}

fn to_json(ids: &[i64]) -> String {
    serde_json::to_string(ids).unwrap_or_default()
}

/// Removes an added file. What it brought into a vault stays.
pub fn remove(folder: &Path, id: &str) -> Result<()> {
    let (_, path) = path_of(folder, id)?;
    forget(folder, &path)?;
    fs::remove_file(&path).at(&path)
}
