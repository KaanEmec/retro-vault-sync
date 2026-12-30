//! Writes DAT lists into a game database. The project's database, built by the `gamedb`
//! crate, and the database files that a person adds are written the same way.

use std::collections::{HashMap, HashSet};

use formats::dat::{Dat, Game, name_key};
use formats::names::{self, FileName};
use rusqlite::{Connection, params};

pub const SCHEMA: &str = include_str!("schema.sql");
/// Which list belongs to which console: `source, list, system, download`.
pub(crate) const LISTS: &str = include_str!("../../../../data/gamedb/lists.tsv");

/// The rows of a table with a header line.
pub fn rows(table: &str) -> impl Iterator<Item = Vec<&str>> {
    table.lines().skip(1).map(|line| line.split('\t').collect())
}

/// The console of a list that the project knows. No-Intro adds notes such as `(Headered)` to
/// some names. `None` for the source takes a list of any source.
pub fn system_of(source: Option<&str>, list: &str) -> Option<&'static str> {
    let mut name = list;
    loop {
        let row = rows(LISTS).find(|r| source.is_none_or(|s| r[0] == s) && r[1] == name);
        if let Some(row) = row {
            return Some(row[2]);
        }
        name = name.strip_suffix(')')?.rsplit_once(" (")?.0;
    }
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

/// MAME names a game by a short code and describes it by its title.
fn title_of(by_description: bool, game: &Game) -> &str {
    if by_description && !game.description.is_empty() { &game.description } else { &game.name }
}

/// Which game an entry is an edition of: what the list says, else what the clone
/// list says, else its title without tags.
fn parent_of(
    name: &str,
    game: &Game,
    titles: &HashMap<&str, &str>,
    clones: Option<&HashMap<String, String>>,
) -> String {
    if let Some(parent) = game.cloneof.as_deref() {
        return read_title(titles.get(parent).copied().unwrap_or(parent)).title_raw;
    }
    let read = read_title(name);
    let grouped = |term: &str| clones?.get(&term.to_lowercase()).map(String::as_str);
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

/// One row of `lists`.
pub struct ListRow<'a> {
    pub source: &'a str,
    pub name: &'a str,
    pub version: &'a str,
    pub date: &'a str,
    pub notice: &'a str,
    pub system: Option<&'a str>,
}

pub fn add_list(db: &Connection, list: &ListRow) -> rusqlite::Result<i64> {
    db.prepare_cached(
        "INSERT INTO lists (source, name, version, date, notice, system) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![list.source, list.name, list.version, list.date, list.notice, list.system])?;
    Ok(db.last_insert_rowid())
}

/// Writes the games of a list. `by_description` takes titles from descriptions, as MAME
/// lists need. `clones` groups titles into games: lower case title to group. Returns the
/// games, each edition counted once.
pub fn add_entries(
    db: &Connection,
    list: i64,
    by_description: bool,
    dat: &Dat,
    clones: Option<&HashMap<String, String>>,
) -> rusqlite::Result<HashSet<String>> {
    // What a parent reference stands for. Ids win: No-Intro points by number.
    let mut titles = HashMap::new();
    for game in &dat.games {
        titles.insert(game.name.as_str(), title_of(by_description, game));
    }
    for game in dat.games.iter().filter(|g| !g.id.is_empty()) {
        titles.insert(&game.id, title_of(by_description, game));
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
        let name = title_of(by_description, game);
        let read = read_title(name);
        let parent = parent_of(name, game, &titles, clones);
        let region = Some(read.regions.join("; ")).filter(|r| !r.is_empty());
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
