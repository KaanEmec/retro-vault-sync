//! Builds the optional game database: one SQLite file from a folder of DAT files
//! and clone lists. The same input always gives the same bytes.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use engine::reference::write::{self, ListRow, SCHEMA, rows, system_of};
use rusqlite::Connection;

mod input;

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

fn notice_of(source: &str) -> String {
    let row = rows(SOURCES).find(|r| r[0] == source);
    let notice = row.map_or(String::new(), |r| format!("{}: {}", r[1], r[2]));
    if source == "retool" { format!("{notice}\n\n{RETOOL_LICENCE}") } else { notice }
}

fn add_list(
    db: &Connection,
    source: &str,
    name: &str,
    version: &str,
    date: &str,
    system: Option<&str>,
) -> Result<i64> {
    let notice = notice_of(source);
    Ok(write::add_list(db, &ListRow { source, name, version, date, notice: &notice, system })?)
}

fn fill(db: &mut Connection, input: &input::Input) -> Result<Summary> {
    let mut summary = Summary::default();
    let mut games: BTreeMap<&str, HashSet<String>> = BTreeMap::new();
    db.execute_batch(SCHEMA)?;
    let tx = db.transaction()?;
    for (source, dat) in &input.dats {
        let Some(system) = system_of(Some(source), &dat.header.name) else {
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
        let clones = clones.map(|c| &c.groups);
        let (header, version) = (&dat.header, &dat.header.version);
        let date = if header.date.is_empty() { version } else { &header.date };
        let list = add_list(&tx, source, &header.name, version, date, Some(system))?;
        let parents = write::add_entries(&tx, list, *source == "mame", dat, clones)?;
        games.entry(system).or_default().extend(parents);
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
