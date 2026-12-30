//! Databases that the app may fetch from their own sites after a yes, and those whose sites
//! refuse apps, which the person downloads in the browser (J25.1, D-75, D-76). A downloaded
//! database is added exactly like a file from the computer, through
//! [`database_files`](super::database_files).
//!
//! A request names only the app and its version. The app asks a site at most once a day
//! whether a list changed, one request at a time, and stops when a site asks it to wait.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use formats::{arcade, systems};
use serde::{Deserialize, Serialize};

use super::database_download::{agent, failed};
use super::database_files::{self, Prepared};
use super::write::{LISTS, rows};
use crate::error::IoPath;
use crate::progress::Progress;
use crate::{Error, Result};

#[cfg(test)]
mod tests;

/// Sites that refuse apps. The app only opens their pages, and the person brings the file. A
/// test fails when the app would download from one. `github.com` disallows release downloads
/// for robots, so MAME's list comes through `api.github.com`.
pub const BLOCKED: &[&str] =
    &["datomatic.no-intro.org", "tosecdev.org", "progettosnaps.net", "github.com"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// One Redump list per console of the vault: `{}` in the address is Redump's name for it.
    Redump,
    /// Libretro's own detail lists per console of the vault: `{}` stands for
    /// `<folder>/<libretro's name of the console>`.
    Libretro,
    /// One file, when the vault has arcade games.
    Arcade,
    /// The asset of the newest GitHub release whose name ends in `lx.zip`, when the vault has
    /// arcade games. The address is the release on `api.github.com`.
    MameRelease,
    /// Its site refuses apps: the person downloads it in the browser and adds the file.
    Person,
}

/// A database and where it comes from, as checked on 2026-12-30 (identification.md).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    /// What it holds.
    pub content: &'static str,
    /// Where the app fetches it. For a source that the person adds, where they download it.
    pub address: &'static str,
    pub licence: &'static str,
    /// The download, as the site showed it.
    pub size: &'static str,
    /// Written into each of its lists, so that the credits name it.
    pub credit: &'static str,
    pub how: How,
}

pub const SOURCES: &[Source] = &[
    Source {
        id: "redump",
        name: "Redump",
        content: "Disc games: names, serials and checksums, one list per console",
        address: "https://redump.info/datfile/{}",
        licence: "Public domain",
        size: "About 0.1 MB per console",
        credit: "Redump (redump.info), whose site calls the data public domain. Downloaded from \
                 redump.info.",
        how: How::Redump,
    },
    Source {
        id: "mame",
        name: "MAME arcade list",
        content: "Arcade machines: title, year, maker, players and checksums",
        address: "https://api.github.com/repos/mamedev/mame/releases/latest",
        licence: "From MAME, GPL-2.0; no separate grant for the list, so it stays on this \
                  computer",
        size: "19.7 MB, 327 MB unpacked",
        credit: "MAME -listxml from the MAME team's GitHub release. Downloaded from \
                 api.github.com, kept on this computer only.",
        how: How::MameRelease,
    },
    Source {
        id: "fbneo",
        name: "FinalBurn Neo arcade list",
        content: "Arcade sets that MAME lacks: hacks, bootlegs and FinalBurn Neo's own sets",
        address: "https://raw.githubusercontent.com/libretro/FBNeo/master/dats/\
                  FinalBurn%20Neo%20%28ClrMame%20Pro%20XML%2C%20Arcade%20only%29.dat",
        licence: "FinalBurn Neo licence: free to use, no profit; it stays on this computer",
        size: "15.5 MB",
        credit: "FinalBurn Neo (github.com/finalburnneo/FBNeo), under its non-commercial \
                 licence. Downloaded from libretro's copy, kept on this computer only.",
        how: How::Arcade,
    },
    Source {
        id: "nplayers",
        name: "nplayers.ini",
        content: "Players of 48,577 arcade sets, and whether they play together or take turns",
        address: "https://nplayers.arcadebelgium.be/files/nplayers0278.zip",
        licence: "CC BY-SA 3.0",
        size: "0.3 MB",
        credit: "nplayers.ini by Arcade Belgium (nplayers.arcadebelgium.be), CC BY-SA 3.0.",
        how: How::Arcade,
    },
    Source {
        id: "libretro",
        name: "libretro-database",
        content: "Genre, year, players, developer, publisher and series of console games",
        address: "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/{}",
        licence: "CC BY-SA 4.0",
        size: "A few small lists per console",
        credit: "libretro-database (github.com/libretro/libretro-database), CC BY-SA 4.0. Only \
                 libretro's own lists.",
        how: How::Libretro,
    },
    Source {
        id: "no-intro",
        name: "No-Intro",
        content: "Cartridge games of every console, as a daily pack",
        address: "https://datomatic.no-intro.org/index.php?page=download",
        licence: "No-Intro terms: free to use and pass on",
        size: "About 10 MB",
        credit: "No-Intro (datomatic.no-intro.org). Added by you.",
        how: How::Person,
    },
    Source {
        id: "tosec",
        name: "TOSEC",
        content: "Computer and console software, 4,743 lists",
        address: "https://www.tosecdev.org/downloads",
        licence: "None stated; it stays on this computer",
        size: "100.6 MB",
        credit: "TOSEC (tosecdev.org). Added by you, kept on this computer only.",
        how: How::Person,
    },
    Source {
        id: "catver",
        name: "catver.ini",
        content: "The genre of every arcade machine",
        address: "https://www.progettosnaps.net/catver/",
        licence: "None stated; it stays on this computer",
        size: "0.9 MB",
        credit: "catver.ini by AntoPISA (progettosnaps.net). Added by you, kept on this \
                 computer only.",
        how: How::Person,
    },
];

/// Libretro's own folders with details. The others copy lists that libretro can't license.
const LIBRETRO_FOLDERS: &[&str] =
    &["genre", "releaseyear", "maxusers", "developer", "publisher", "franchise"];

/// Far above any real list, low enough to stop a server that never ends.
const MAX_DOWNLOAD: u64 = 1 << 30;

pub fn source(id: &str) -> Result<&'static Source> {
    SOURCES
        .iter()
        .find(|source| source.id == id)
        .ok_or_else(|| Error::Invalid(format!("{id} is no database the app knows")))
}

/// The site of an address, without `www.`.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?']).next().unwrap_or(rest);
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = host.split(':').next().unwrap_or(host);
    host.strip_prefix("www.").unwrap_or(host)
}

pub fn is_blocked(url: &str) -> bool {
    BLOCKED.contains(&host(url))
}

/// One file to fetch.
struct Remote {
    url: String,
    /// The file's name, which says how to read it.
    name: String,
    /// What the site said the file was, when that is known before asking for it.
    tag: Option<String>,
}

/// Whether `source` has anything for these consoles of the vault. Nothing is asked.
pub fn is_offered(source: &Source, systems: &[String]) -> bool {
    match source.how {
        How::Redump | How::Libretro => !per_console(source, systems).is_empty(),
        How::Arcade | How::MameRelease => systems.iter().any(|s| arcade::has_sets(s)),
        How::Person => true,
    }
}

/// The lists of a per-console source for these consoles, each with the file name it gets.
fn per_console(source: &Source, systems: &[String]) -> Vec<Remote> {
    let at = |path: String, name: String| Remote {
        url: source.address.replace("{}", &path),
        name,
        tag: None,
    };
    match source.how {
        How::Redump => rows(LISTS)
            .filter(|row| row[0] == "redump" && systems.iter().any(|s| s == row[2]))
            .map(|row| at(encoded(row[3]), row[3].to_string()))
            .collect(),
        How::Libretro => {
            let names = systems.iter().filter_map(|s| systems::get(s));
            // The arcade lists in libretro-database copy MAME and FinalBurn Neo.
            let names = names.flat_map(|s| &s.libretro_db).filter(|name| {
                !name.contains("MAME") && !name.starts_with("FBNeo") && !name.is_empty()
            });
            let mut names: Vec<&str> = names.copied().collect();
            // Several consoles of the vault can share one list.
            names.sort_unstable();
            names.dedup();
            LIBRETRO_FOLDERS
                .iter()
                .flat_map(|folder| {
                    names.iter().map(move |name| {
                        let path = format!("{folder}/{}.dat", encoded(name));
                        at(path, format!("{name} ({folder}).dat"))
                    })
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A part of a path in an address.
fn encoded(part: &str) -> String {
    part.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What to fetch of `source` for these consoles. Only MAME's release is asked about first.
fn remotes(source: &Source, systems: &[String]) -> Result<Vec<Remote>> {
    if source.how == How::Person {
        return Err(Error::Refused(format!(
            "{} doesn't let apps download. Download it in the browser, then add the file.",
            source.name
        )));
    }
    if is_blocked(source.address) {
        return Err(failed(source.address, "this site doesn't let apps download"));
    }
    if !is_offered(source, systems) {
        return Ok(Vec::new());
    }
    Ok(match source.how {
        How::Arcade => {
            let extension = source.address.rsplit_once('.').map_or("", |(_, e)| e);
            let name = format!("{}.{extension}", source.id);
            vec![Remote { url: source.address.into(), name, tag: None }]
        }
        How::MameRelease => vec![release_asset(source.address)?],
        _ => per_console(source, systems),
    })
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    id: u64,
    name: String,
    url: String,
}

/// MAME's `-listxml` of the newest release, as `mame0289lx.zip`.
fn release_asset(url: &str) -> Result<Remote> {
    let response = agent(url)?
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| failed(url, e))?;
    answered(url, response.status().as_u16())?;
    let mut body = String::new();
    let reader = response.into_body().into_reader();
    reader.take(1 << 20).read_to_string(&mut body).map_err(|e| failed(url, e))?;
    let release: Release = serde_json::from_str(&body).map_err(|e| failed(url, e))?;
    let asset = release.assets.into_iter().find(|asset| asset.name.ends_with("lx.zip"));
    let asset = asset.ok_or_else(|| failed(url, "the newest release has no list"))?;
    Ok(Remote { url: asset.url, name: asset.name, tag: Some(asset.id.to_string()) })
}

/// Fails unless the site answered with the file.
fn answered(url: &str, status: u16) -> Result<()> {
    match status {
        200 | 206 => Ok(()),
        429 | 503 => Err(failed(url, "the site asks to wait. Try again tomorrow")),
        status => Err(failed(url, format!("the site answered {status}"))),
    }
}

/// What the site says a file is: its entity tag, else its date, else its size.
fn tag_of(response: &ureq::http::Response<ureq::Body>) -> String {
    let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
    let tag = header("etag").or(header("last-modified")).map(String::from);
    tag.or(header("content-length").map(|length| format!("{length} {SIZE}"))).unwrap_or_default()
}

/// Ends a tag that is only a size, which can't tell two files apart.
const SIZE: &str = "bytes";

/// What the app remembers per source, in `downloads.json` beside the added files.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Known {
    /// The day it last asked the site, as days since 1970.
    asked: u64,
    changed: bool,
    /// What the site said each file was when it was downloaded, by address.
    files: BTreeMap<String, String>,
}

type Memory = BTreeMap<String, Known>;

fn memory_of(folder: &Path) -> PathBuf {
    folder.join("downloads.json")
}

fn recall(folder: &Path) -> Memory {
    let text = fs::read_to_string(memory_of(folder)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

fn remember(folder: &Path, memory: &Memory) -> Result<()> {
    fs::create_dir_all(folder).at(folder)?;
    let path = memory_of(folder);
    let mut temp = tempfile::NamedTempFile::new_in(folder).at(folder)?;
    let text = serde_json::to_vec_pretty(memory).map_err(|e| Error::Invalid(e.to_string()))?;
    temp.write_all(&text).at(&path)?;
    temp.persist(&path).map_err(|e| e.error).at(&path)?;
    Ok(())
}

/// Days since 1970, in UTC.
pub fn today() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

/// Whether a list of a downloaded source changed on its site since it was downloaded, `None`
/// for a source that was never downloaded. The site is asked at most once a day: the answer of
/// the day's first question stands until the next day.
pub fn check(
    source: &Source,
    systems: &[String],
    folder: &Path,
    today: u64,
) -> Result<Option<bool>> {
    let mut memory = recall(folder);
    let Some(known) = memory.get_mut(source.id) else { return Ok(None) };
    if known.asked == today {
        return Ok(Some(known.changed));
    }
    // Asked, also when the site doesn't answer.
    known.asked = today;
    known.changed = false;
    let files = known.files.clone();
    remember(folder, &memory)?;
    let changed = ask(source, systems, &files)?;
    memory.entry(source.id.into()).or_default().changed = changed;
    remember(folder, &memory)?;
    Ok(Some(changed))
}

/// Whether any file differs from what was downloaded, one request at a time.
fn ask(source: &Source, systems: &[String], files: &BTreeMap<String, String>) -> Result<bool> {
    for remote in remotes(source, systems)? {
        let tag = match remote.tag {
            Some(tag) => tag,
            None => {
                let url = &remote.url;
                let response = agent(url)?
                    .head(url)
                    .config()
                    .http_status_as_error(false)
                    .build()
                    .call()
                    .map_err(|e| failed(url, e))?;
                // A console that the site has no list for has nothing new.
                if response.status() == 404 {
                    continue;
                }
                answered(url, response.status().as_u16())?;
                tag_of(&response)
            }
        };
        if files.get(&remote.url) != Some(&tag) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Downloads `source` for these consoles of the vault into `folder`, the folder of added
/// databases, and reads it as [`database_files::read`] reads a file from the computer. Call it
/// only after the person said yes. Nothing is added before [`database_files::add`]. A stopped
/// download is continued by the next call.
pub fn download(
    source: &Source,
    systems: &[String],
    folder: &Path,
    today: u64,
    progress: &dyn Progress,
) -> Result<Prepared> {
    let remotes = remotes(source, systems)?;
    if remotes.is_empty() {
        return Err(Error::Refused(format!(
            "{} has nothing for the consoles in this vault.",
            source.name
        )));
    }
    let downloads = folder.join("downloads");
    let (mut paths, mut tags) = (Vec::new(), BTreeMap::new());
    for (index, remote) in remotes.iter().enumerate() {
        progress.check()?;
        progress.report("database-file", index as u64, remotes.len() as u64, &remote.name);
        let place = downloads.join(format!("{:08x}", crc32fast::hash(remote.url.as_bytes())));
        let Some((path, tag)) = fetch(remote, &place, progress)? else { continue };
        paths.push(path);
        tags.insert(remote.url.clone(), remote.tag.clone().unwrap_or(tag));
    }
    if paths.is_empty() {
        return Err(Error::Refused(format!(
            "{} has no list for the consoles in this vault.",
            source.name
        )));
    }
    let read = database_files::read_files(source.name, source.credit, &paths, folder, progress);
    // The staged database holds what was read. Only an unfinished download stays.
    for path in &paths {
        fs::remove_file(path).at(path)?;
        let _ = path.parent().map(fs::remove_dir);
    }
    let prepared = read?;
    let mut memory = recall(folder);
    memory.insert(source.id.into(), Known { asked: today, changed: false, files: tags });
    remember(folder, &memory)?;
    Ok(prepared)
}

/// Fetches one file into `place`, continuing an unfinished one when the site still has the
/// same file. Returns the file and what the site said it is, `None` when it has no such file.
fn fetch(
    remote: &Remote,
    place: &Path,
    progress: &dyn Progress,
) -> Result<Option<(PathBuf, String)>> {
    let url = &remote.url;
    fs::create_dir_all(place).at(place)?;
    let (part, said) = (place.join("download.part"), place.join("download.tag"));
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    let before = fs::read_to_string(&said).unwrap_or_default();
    let mut request = agent(url)?.get(url);
    if remote.tag.is_some() {
        request = request.header("Accept", "application/octet-stream");
    }
    // Without a tag the app can't tell whether the rest belongs to the same file.
    if have > 0 && !before.is_empty() && !before.ends_with(SIZE) {
        request = request.header("Range", &format!("bytes={have}-")).header("If-Range", &before);
    }
    let response =
        request.config().http_status_as_error(false).build().call().map_err(|e| failed(url, e))?;
    if response.status() == 404 {
        return Ok(None);
    }
    answered(url, response.status().as_u16())?;
    let header = |name| response.headers().get(name).and_then(|v| v.to_str().ok());
    let range = header("content-range").unwrap_or_default();
    let resumed = response.status() == 206 && range.starts_with(&format!("bytes {have}-"));
    if response.status() == 206 && !resumed {
        return Err(failed(url, "the site sent another part than asked"));
    }
    let length: Option<u64> = header("content-length").and_then(|v| v.parse().ok());
    let total = match resumed {
        true => range.rsplit_once('/').and_then(|(_, total)| total.parse().ok()),
        false => length,
    };
    let tag = if resumed { before } else { tag_of(&response) };
    if !resumed {
        have = 0;
        fs::write(&said, &tag).at(&said)?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!resumed)
        .append(resumed)
        .open(&part)
        .at(&part)?;
    let mut body = response.into_body().into_reader();
    let mut buffer = vec![0; 64 << 10];
    loop {
        progress.check()?;
        let read = match body.read(&mut buffer) {
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(failed(url, format!("{e}. Try again to continue"))),
        };
        if read == 0 {
            break;
        }
        have += read as u64;
        if have > MAX_DOWNLOAD || total.is_some_and(|total| have > total) {
            drop(file);
            fs::remove_file(&part).at(&part)?;
            return Err(failed(url, "the file is larger than announced"));
        }
        file.write_all(&buffer[..read]).at(&part)?;
    }
    if total.is_some_and(|total| have < total) {
        return Err(failed(url, "the download stopped halfway. Try again to continue"));
    }
    file.sync_all().at(&part)?;
    drop(file);
    let path = place.join(named(&remote.name, &part)?);
    fs::rename(&part, &path).at(&path)?;
    fs::remove_file(&said).at(&said)?;
    Ok(Some((path, tag)))
}

/// The name with an extension that says what the file is: Redump's address names a console
/// and sends a zip.
fn named(name: &str, file: &Path) -> Result<String> {
    // A name from a site stays in its folder.
    let name = name.replace(['/', '\\'], "-");
    let name = if name.starts_with('.') { format!("list{name}") } else { name };
    let mut magic = [0; 4];
    let zip = File::open(file).at(file)?.read_exact(&mut magic).is_ok() && magic == *b"PK\x03\x04";
    let lower = name.to_ascii_lowercase();
    Ok(match zip {
        true if !lower.ends_with(".zip") => format!("{name}.zip"),
        false if ![".dat", ".xml", ".ini"].iter().any(|e| lower.ends_with(e)) => {
            format!("{name}.dat")
        }
        _ => name.to_string(),
    })
}
