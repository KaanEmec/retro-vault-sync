//! Builds the optional game database: one SQLite file from a folder of DAT files
//! and clone lists. The same input always gives the same bytes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use formats::dat::{Dat, Game, name_key};
use formats::names::{self, FileName};
use rusqlite::{Connection, params};

mod input;

use input::CloneList;

const SCHEMA: &str = include_str!("schema.sql");
/// Which list belongs to which console: `source, list, system, download`.
const LISTS: &str = include_str!("../../../data/gamedb/lists.tsv");
/// What allows passing each source on: `source, licence, notice`.
const SOURCES: &str = include_str!("../../../data/gamedb/sources.tsv");
const RETOOL_LICENCE: &str = include_str!("../../../data/gamedb/retool-LICENSE.txt");

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: {1}")]
    List(PathBuf, String),
    #[error(
        "{0}: no terms are recorded for this, only mame, no-intro, redump and retool are taken"
    )]
    NoTerms(PathBuf),
    #[error("the database could not be written: {0}")]
    Database(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

fn at(path: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |e| Error::Io(path.into(), e)
}

#[derive(Debug, Default)]
pub struct Summary {
    pub lists: usize,
    /// Lists left out because no console is known for them.
    pub skipped: Vec<String>,
    /// Games per console. Editions and discs of one game count once per list family.
    pub games: BTreeMap<String, usize>,
}

fn rows(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table.lines().skip(1).map(|line| line.split('\t').collect())
}

/// The console of a list. No-Intro adds notes such as `(Headered)` to some names.
fn system_of(source: &str, list: &str) -> Option<&'static str> {
    let mut name = list;
    loop {
        let row = rows(LISTS).find(|r| r[0] == source && r[1] == name);
        if let Some(row) = row {
            return Some(row[2]);
        }
        name = name.strip_suffix(')')?.rsplit_once(" (")?.0;
    }
}

fn notice_of(source: &str) -> String {
    let row = rows(SOURCES).find(|r| r[0] == source);
    let notice = row.map_or(String::new(), |r| format!("{}: {}", r[1], r[2]));
    if source == "retool" { format!("{notice}\n\n{RETOOL_LICENCE}") } else { notice }
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
}

/// Letters and digits in upper case, so that `SLPM 80238` equals `SLPM-80238`.
fn serials_of(serial: &str) -> impl Iterator<Item = String> + '_ {
    let clean = |s: &str| {
        s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase()
    };
    serial.split(',').map(clean).filter(|s| !s.is_empty())
}

/// The tags of a list title. The extension keeps `Vol.1` from reading as one.
fn read_title(name: &str) -> FileName {
    names::parse(&format!("{name}.rom"), false)
}

/// Software lists name a game by a short code and describe it by its title.
fn title_of<'a>(source: &str, game: &'a Game) -> &'a str {
    if source == "mame" && !game.description.is_empty() { &game.description } else { &game.name }
}

/// Which game an entry is an edition of: what the list says, else what the clone
/// list says, else its title without tags.
fn parent_of(
    name: &str,
    game: &Game,
    titles: &HashMap<&str, &str>,
    clones: Option<&CloneList>,
) -> String {
    if let Some(parent) = game.cloneof.as_deref() {
        return read_title(titles.get(parent).copied().unwrap_or(parent)).title_raw;
    }
    let read = read_title(name);
    let grouped = |term: &str| clones?.groups.get(&term.to_lowercase()).map(String::as_str);
    grouped(name)
        .or_else(|| grouped(&format!("{} (Disc {})", read.title_raw, read.disc?)))
        .or_else(|| grouped(&read.title_raw))
        .map_or_else(|| read.title_raw.clone(), Into::into)
}

/// The fingerprints of one dumped file or disk image of a game.
struct Dumped<'a> {
    name: &'a str,
    size: Option<u64>,
    crc32: Option<u32>,
    md5: Option<Vec<u8>>,
    sha1: Option<Vec<u8>>,
    bad: bool,
}

/// What a game can be recognised by. What was never dumped is left out.
fn dumped(game: &Game) -> impl Iterator<Item = Dumped<'_>> {
    let digest = |hex: &str, length: usize| bytes_of(hex).filter(|b| b.len() == length);
    let roms = game.roms.iter().filter(|r| !r.nodump).map(move |r| Dumped {
        name: &r.name,
        size: r.size,
        crc32: r.crc32,
        md5: digest(&r.md5, 16),
        sha1: digest(&r.sha1, 20),
        bad: r.baddump,
    });
    let disks = game.disks.iter().filter(|d| !d.nodump).map(move |d| Dumped {
        name: &d.name,
        size: None,
        crc32: None,
        md5: None,
        sha1: digest(&d.sha1, 20),
        bad: false,
    });
    roms.chain(disks).filter(|f| f.crc32.is_some() || f.md5.is_some() || f.sha1.is_some())
}

fn add_list(
    db: &Connection,
    source: &str,
    name: &str,
    version: &str,
    date: &str,
    system: Option<&str>,
) -> Result<i64> {
    db.execute(
        "INSERT INTO lists (source, name, version, date, notice, system) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![source, name, version, date, notice_of(source), system],
    )?;
    Ok(db.last_insert_rowid())
}

fn add_entries(
    db: &Connection,
    list: i64,
    source: &str,
    dat: &Dat,
    clones: Option<&CloneList>,
) -> Result<HashSet<String>> {
    // What a parent reference stands for. Ids win: No-Intro points by number.
    let mut titles = HashMap::new();
    for game in &dat.games {
        titles.insert(game.name.as_str(), title_of(source, game));
    }
    for game in dat.games.iter().filter(|g| !g.id.is_empty()) {
        titles.insert(&game.id, title_of(source, game));
    }
    let mut entry = db.prepare_cached(
        "INSERT INTO entries (list_id, name, title, region, revision, serial, parent, name_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    let mut file = db.prepare_cached(
        "INSERT INTO files (entry_id, size, crc32, md5, sha1, sheet, bad) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let mut serial =
        db.prepare_cached("INSERT OR IGNORE INTO serials (serial, entry_id) VALUES (?1, ?2)")?;
    let mut parents = HashSet::new();
    for game in dat.games.iter().filter(|g| !g.name.is_empty()) {
        let name = title_of(source, game);
        let read = read_title(name);
        let parent = parent_of(name, game, &titles, clones);
        let region = Some(read.regions.join(", ")).filter(|r| !r.is_empty());
        let of_rom = game.roms.iter().map(|r| &r.serial).find(|s| !s.is_empty());
        let serials = Some(&game.serial).filter(|s| !s.is_empty()).or(of_rom);
        entry.execute(params![
            list,
            name,
            read.title,
            region,
            read.revision,
            serials,
            parent,
            name_key(name)
        ])?;
        let id = db.last_insert_rowid();
        parents.insert(parent);
        for rom in dumped(game) {
            let lower = rom.name.to_ascii_lowercase();
            file.execute(params![
                id,
                rom.size.and_then(|s| i64::try_from(s).ok()),
                rom.crc32,
                rom.md5,
                rom.sha1,
                lower.ends_with(".cue") || lower.ends_with(".gdi"),
                rom.bad,
            ])?;
        }
        for s in serials.into_iter().flat_map(|s| serials_of(s)) {
            serial.execute(params![s, id])?;
        }
    }
    Ok(parents)
}

fn fill(db: &mut Connection, input: &input::Input) -> Result<Summary> {
    let mut summary = Summary::default();
    let mut games: BTreeMap<&str, HashSet<String>> = BTreeMap::new();
    db.execute_batch(SCHEMA)?;
    let tx = db.transaction()?;
    for (source, dat) in &input.dats {
        let Some(system) = system_of(source, &dat.header.name) else {
            summary.skipped.push(format!("{source}: {}", dat.header.name));
            continue;
        };
        // Retool names its lists after the DAT and the source.
        let clones = match *source {
            "redump" => Some("Redump"),
            "no-intro" => Some("No-Intro"),
            _ => None,
        }
        .map(|family| format!("{} ({family})", dat.header.name));
        let clones = input.clone_lists.iter().find(|c| Some(&c.name) == clones.as_ref());
        let (header, version) = (&dat.header, &dat.header.version);
        let date = if header.date.is_empty() { version } else { &header.date };
        let list = add_list(&tx, source, &header.name, version, date, Some(system))?;
        games.entry(system).or_default().extend(add_entries(&tx, list, source, dat, clones)?);
        summary.lists += 1;
    }
    for clones in &input.clone_lists {
        add_list(&tx, "retool", &clones.name, &clones.version, &clones.version, None)?;
    }
    tx.commit()?;
    db.execute_batch("VACUUM")?;
    summary.games = games.into_iter().map(|(s, g)| (s.to_string(), g.len())).collect();
    Ok(summary)
}

/// Writes the database from the lists in `folder`. `output` is replaced only
/// when the whole build worked.
pub fn build(folder: &Path, output: &Path) -> Result<Summary> {
    let input = input::read(folder)?;
    let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let temp = tempfile::NamedTempFile::new_in(parent).map_err(at(parent))?;
    let mut db = Connection::open(temp.path())?;
    let summary = fill(&mut db, &input)?;
    db.close().map_err(|(_, e)| e)?;
    temp.persist(output).map_err(|e| Error::Io(output.into(), e.error))?;
    Ok(summary)
}

/// The gzip form that is downloaded. It carries no time or name, so equal
/// databases give equal files.
pub fn compress(database: &Path, output: &Path) -> Result<()> {
    let mut source = fs::File::open(database).map_err(at(database))?;
    let target = fs::File::create(output).map_err(at(output))?;
    let mut encoder = flate2::write::GzEncoder::new(target, flate2::Compression::best());
    std::io::copy(&mut source, &mut encoder).map_err(at(output))?;
    encoder.finish().and_then(|mut f| f.flush()).map_err(at(output))
}

/// The SHA-256 of a file, as the download manifest states it.
pub fn sha256(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    std::io::copy(&mut fs::File::open(path).map_err(at(path))?, &mut hasher).map_err(at(path))?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
