//! Reads the folder of lists: one sub-folder per source, because the source
//! decides whether a list may be passed on.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use formats::dat::{self, Dat};

use crate::{Error, Result, at};

/// Far above the largest real list. Stops a crafted zip from filling memory.
const MAX_LIST_BYTES: u64 = 512 << 20;

const SOURCES: [&str; 4] = ["mame", "no-intro", "redump", "retool"];

/// A Retool clone list: which titles are editions of one game.
pub struct CloneList {
    /// `Vendor - Console (Redump)`.
    pub name: String,
    pub version: String,
    /// Lower case title to group.
    pub groups: HashMap<String, String>,
}

#[derive(Default)]
pub struct Input {
    pub dats: Vec<(&'static str, Dat)>,
    pub clone_lists: Vec<CloneList>,
}

fn sorted(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(folder).map_err(at(folder))?;
    let mut paths = entries
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(at(folder))?;
    paths.retain(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')));
    paths.sort();
    Ok(paths)
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

fn read_limited(reader: impl Read, path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(MAX_LIST_BYTES + 1).read_to_end(&mut bytes).map_err(at(path))?;
    if bytes.len() as u64 > MAX_LIST_BYTES {
        return Err(Error::List(path.into(), "larger than any game list".into()));
    }
    Ok(bytes)
}

fn is_list(name: &str) -> bool {
    matches!(extension(name).as_str(), "dat" | "xml")
}

/// A list that declares entities is refused, whatever a parser would make of it.
fn defines_entities(bytes: &[u8]) -> bool {
    bytes.windows(8).any(|w| w == b"<!ENTITY")
}

/// The lists of one file: the file itself, or the members of a zip.
fn lists_in(path: &Path) -> Result<Vec<Dat>> {
    let parse = |bytes: Vec<u8>| {
        if defines_entities(&bytes) {
            return Err(Error::List(path.into(), "it defines its own XML entities".into()));
        }
        dat::parse(&bytes[..]).map_err(|e| Error::List(path.into(), e.to_string()))
    };
    let name = path.to_string_lossy();
    let file = || fs::File::open(path).map_err(at(path));
    if is_list(&name) {
        return Ok(vec![parse(read_limited(file()?, path)?)?]);
    }
    if extension(&name) != "zip" {
        return Ok(Vec::new());
    }
    let broken = |e: zip::result::ZipError| Error::List(path.into(), e.to_string());
    let mut archive = zip::ZipArchive::new(file()?).map_err(broken)?;
    let mut members: Vec<String> =
        archive.file_names().filter(|n| is_list(n)).map(Into::into).collect();
    members.sort();
    members
        .iter()
        .map(|member| parse(read_limited(archive.by_name(member).map_err(broken)?, path)?))
        .collect()
}

fn clone_list(path: &Path) -> Result<CloneList> {
    #[derive(serde::Deserialize)]
    struct File {
        description: Description,
        #[serde(default)]
        variants: Vec<Variant>,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Description {
        name: String,
        #[serde(default)]
        last_updated: String,
    }
    #[derive(serde::Deserialize)]
    struct Variant {
        group: String,
        #[serde(default)]
        titles: Vec<Term>,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Term {
        search_term: String,
        /// Set when the term is a pattern or a tag rather than a title.
        name_type: Option<String>,
    }
    let bytes = read_limited(fs::File::open(path).map_err(at(path))?, path)?;
    let file: File =
        serde_json::from_slice(&bytes).map_err(|e| Error::List(path.into(), e.to_string()))?;
    let mut groups = HashMap::new();
    for variant in file.variants {
        for term in variant.titles.into_iter().filter(|t| t.name_type.is_none()) {
            groups.insert(term.search_term.to_lowercase(), variant.group.clone());
        }
    }
    Ok(CloneList { name: file.description.name, version: file.description.last_updated, groups })
}

pub fn read(folder: &Path) -> Result<Input> {
    let mut input = Input::default();
    for sub in sorted(folder)? {
        let name = sub.file_name().unwrap_or_default().to_string_lossy();
        let Some(source) = SOURCES.into_iter().find(|s| *s == name && sub.is_dir()) else {
            return Err(Error::NoTerms(sub));
        };
        // MAME software lists carry no version of their own.
        let release = fs::read_to_string(sub.join("version.txt")).unwrap_or_default();
        for path in sorted(&sub)? {
            if source == "retool" {
                // Clone lists are named `Vendor - Console (Family).json`. The repository
                // also holds a `hash.json` of checksums.
                if path.to_string_lossy().ends_with(").json") {
                    input.clone_lists.push(clone_list(&path)?);
                }
                continue;
            }
            for mut dat in lists_in(&path)? {
                // A software list is known by its file name, its title is prose.
                if source == "mame" {
                    dat.header.name =
                        path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                }
                if dat.header.version.is_empty() {
                    dat.header.version = release.trim().to_string();
                }
                input.dats.push((source, dat));
            }
        }
    }
    let key = |d: &(&'static str, Dat)| (d.0, d.1.header.name.clone(), d.1.header.version.clone());
    input.dats.sort_by_cached_key(key);
    input.clone_lists.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(input)
}
