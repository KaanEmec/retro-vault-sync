//! Which system files a game needs on a target, and whether a file is one of them.
//! The data holds names, sizes and hashes only.

use crate::arcade::SetList;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const DATA: &str = include_str!("../../../data/bios.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Required,
    Optional,
    /// The source does not say. It never turns into "missing".
    Unstated,
}

/// A game and the way it will be started.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<'a> {
    /// Vault system id.
    pub system: &'a str,
    /// Product of the target, such as `es-de`, `retroarch` or `batocera`.
    pub target: &'a str,
    /// `libretro/<core>` or a program such as `duckstation`. `None` when not known.
    pub emulator: Option<&'a str>,
    /// The game's region as the vault has it, such as `Europe` or `USA, Europe`.
    pub region: &'a str,
    /// `dsi`, `addon`, `sgb` or `one-game`, for files that only that machine or game needs.
    pub mode: &'a str,
}

/// One thing the game needs. Any one of `files` satisfies it.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub level: Level,
    pub files: Vec<BiosFile>,
    /// The files differ by region and the game's region does not choose one.
    pub ask_region: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BiosFile {
    /// Where the target wants it, with its exact name, relative to its BIOS folder.
    /// A leading `/` means relative to the target's root.
    pub path: String,
    pub md5: Vec<String>,
    pub sha1: String,
    pub crc32: Option<u32>,
    pub size: Option<u64>,
    /// For an arcade BIOS archive. All of them must be inside, the archive itself may
    /// be packed in any way. [`add_members`] fills them where the data has none.
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Member {
    pub name: String,
    pub crc32: Option<u32>,
    pub md5: String,
}

/// A file the collector has, with whatever was computed for it.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub name: String,
    pub size: Option<u64>,
    pub md5: String,
    pub sha1: String,
    pub crc32: Option<u32>,
    /// Members of an archive, empty for other files.
    pub members: Vec<Member>,
}

/// Indexes are into the files of the need and into the files that were offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Satisfied {
        file: usize,
        found: usize,
    },
    /// The name is right and there is nothing to compare the content with.
    Unverified {
        file: usize,
        found: usize,
    },
    /// Right name, other bytes. Not proof of a bad file.
    DifferentBytes {
        file: usize,
        found: usize,
    },
    AskRegion,
    Missing,
    OptionalAbsent,
    /// Absent, and no source says whether that matters.
    NotKnown,
}

/// A file the data knows by content.
#[derive(Debug, Clone, PartialEq)]
pub struct Known {
    pub system: &'static str,
    /// `emulator` for what emulators declare, else the distribution's product.
    pub list: &'static str,
    pub path: &'static str,
}

struct Row {
    list: &'static str,
    system: &'static str,
    emulators: &'static str,
    level: Level,
    group: &'static str,
    mode: &'static str,
    region: &'static str,
    path: &'static str,
    member: &'static str,
    md5: &'static str,
    sha1: &'static str,
    crc32: &'static str,
    size: &'static str,
}

fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| DATA.lines().skip(1).filter_map(row).collect())
}

/// Every emulator the lists name.
pub(crate) fn emulators() -> impl Iterator<Item = &'static str> {
    rows().iter().flat_map(|row| row.emulators.split_whitespace())
}

fn row(line: &'static str) -> Option<Row> {
    let mut cells = line.split('\t');
    let mut cell = || cells.next();
    Some(Row {
        list: cell()?,
        system: system_id(cell()?),
        emulators: cell()?,
        level: match cell()? {
            "required" => Level::Required,
            "optional" => Level::Optional,
            _ => Level::Unstated,
        },
        group: cell()?,
        mode: cell()?,
        region: cell()?,
        path: cell()?,
        member: cell()?,
        md5: cell()?,
        sha1: cell()?,
        crc32: cell()?,
        size: cell()?,
    })
}

/// The lists name consoles in their own way.
fn system_id(system: &str) -> &str {
    crate::systems::find(system).map_or(system, |s| s.id)
}

fn regions(region: &str) -> Vec<&'static str> {
    let words = region.to_ascii_lowercase();
    let mut found = Vec::new();
    for word in words.split([',', ';', '/']).map(str::trim) {
        found.extend(match word {
            "japan" | "jp" | "j" => &["jp"][..],
            "usa" | "us" | "u" | "canada" => &["us"],
            "europe" | "eu" | "e" | "australia" | "united kingdom" | "france" | "germany"
            | "spain" | "italy" => &["eu"],
            "world" => &["jp", "us", "eu"],
            _ => &[],
        });
    }
    found
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.parse().ok()
}

/// Rows of one path are one file: several hashes, or several members of an archive.
fn files(rows: &[&'static Row]) -> Vec<(&'static Row, BiosFile)> {
    let mut files: Vec<(&'static Row, BiosFile)> = Vec::new();
    for &row in rows {
        let index = files.iter().position(|(_, f)| f.path == row.path).unwrap_or_else(|| {
            files.push((row, BiosFile { path: row.path.into(), ..BiosFile::default() }));
            files.len() - 1
        });
        let file = &mut files[index].1;
        if !row.member.is_empty() {
            let member =
                Member { name: row.member.into(), md5: row.md5.into(), ..Member::default() };
            if !file.members.contains(&member) {
                file.members.push(member);
            }
            continue;
        }
        for md5 in row.md5.split_whitespace() {
            if !file.md5.iter().any(|m| m == md5) {
                file.md5.push(md5.into());
            }
        }
        if !row.sha1.is_empty() {
            file.sha1 = row.sha1.into();
            file.crc32 = u32::from_str_radix(row.crc32, 16).ok();
            file.size = number(row.size);
        }
    }
    files
}

/// Gives the file the distribution's exact path, found by content or else by name, and
/// accepts the distribution's hashes too: another hash is not proof of a bad file.
fn use_distro_name(file: &mut BiosFile, distro: &[(&Row, BiosFile)]) {
    let same_content = distro.iter().find(|(_, d)| d.md5.iter().any(|m| file.md5.contains(m)));
    let same_name = || distro.iter().find(|(_, d)| name_of(&d.path) == name_of(&file.path));
    let Some((_, theirs)) = same_content.or_else(same_name) else { return };
    file.path.clone_from(&theirs.path);
    for md5 in &theirs.md5 {
        if !file.md5.contains(md5) {
            file.md5.push(md5.clone());
        }
    }
}

/// What the game needs. An empty answer means that nothing is known, not that
/// nothing is needed.
pub fn needs(query: &Query) -> Vec<Need> {
    let system = system_id(query.system);
    let relevant =
        |row: &&Row| row.system == system && (row.mode.is_empty() || row.mode == query.mode);
    let uses = |row: &Row| {
        query.emulator.is_some_and(|e| row.emulators.split_whitespace().any(|r| r == e))
    };
    let knowledge: Vec<&Row> =
        rows().iter().filter(relevant).filter(|r| r.list == "emulator" && uses(r)).collect();
    // A distribution's list often names no emulator, then it counts for every one.
    // With the emulator unknown every row is shown, and none of them is certain.
    let distro: Vec<&Row> = rows()
        .iter()
        .filter(relevant)
        .filter(|r| r.list == query.target)
        .filter(|r| r.emulators.is_empty() || query.emulator.is_none() || uses(r))
        .collect();
    let distro_files = files(&distro);
    let mut listed = if knowledge.is_empty() { files(&distro) } else { files(&knowledge) };
    if !knowledge.is_empty() {
        listed.iter_mut().for_each(|(_, file)| use_distro_name(file, &distro_files));
    }
    let mut needs = group(listed, &regions(query.region));
    if query.emulator.is_none() {
        needs.iter_mut().for_each(|need| need.level = Level::Unstated);
    }
    needs
}

/// Adds what the arcade BIOS archives hold, from the arcade list the person chose. No list may be
/// shipped with the app. Without it a repacked archive is only [`State::Unverified`].
pub fn add_members(needs: &mut [Need], list: &SetList) {
    let files = needs.iter_mut().flat_map(|need| &mut need.files);
    for file in files.filter(|file| file.members.is_empty()) {
        let Some(set) = name_of(&file.path).strip_suffix(".zip") else { continue };
        let members = list.roms(set).filter(|rom| rom.crc32.is_some());
        file.members = members
            .map(|rom| Member { name: rom.name.clone(), crc32: rom.crc32, md5: rom.md5.clone() })
            .collect();
    }
}

fn group(listed: Vec<(&Row, BiosFile)>, wanted: &[&str]) -> Vec<Need> {
    let mut groups: Vec<(&str, Vec<(&Row, BiosFile)>)> = Vec::new();
    for (row, file) in listed {
        match groups.iter_mut().find(|(name, _)| *name == row.group) {
            Some((_, members)) => members.push((row, file)),
            None => groups.push((row.group, vec![(row, file)])),
        }
    }
    let fits = |row: &Row| row.region.split(' ').any(|r| wanted.contains(&r));
    let mut needs = Vec::new();
    for (_, members) in groups {
        let regional = members.iter().any(|(row, _)| !row.region.is_empty());
        let chosen = members.iter().any(|(row, _)| fits(row));
        // A file of one region, asked for another, is simply not needed.
        if regional && !wanted.is_empty() && !chosen && members.len() == 1 {
            continue;
        }
        let level = members.iter().map(|(row, _)| row.level).min().unwrap_or(Level::Unstated);
        let files = members
            .into_iter()
            .filter(|(row, _)| !chosen || row.region.is_empty() || fits(row))
            .map(|(_, file)| file)
            .collect();
        needs.push(Need { level, files, ask_region: regional && !chosen });
    }
    needs
}

#[derive(PartialEq)]
enum Content {
    Same,
    Other,
    Unknown,
}

fn compare(file: &BiosFile, found: &Found) -> Content {
    if !file.members.is_empty() && !found.members.is_empty() {
        let inside = |wanted: &Member| {
            found.members.iter().any(|m| {
                (wanted.crc32.is_some() && m.crc32 == wanted.crc32)
                    || (!wanted.md5.is_empty() && m.md5 == wanted.md5)
            })
        };
        if file.members.iter().all(inside) {
            return Content::Same;
        }
    }
    let md5 = !found.md5.is_empty() && file.md5.iter().any(|m| m.eq_ignore_ascii_case(&found.md5));
    let sha1 = !file.sha1.is_empty() && file.sha1.eq_ignore_ascii_case(&found.sha1);
    let crc = file.crc32.is_some() && file.crc32 == found.crc32 && file.size == found.size;
    if md5 || sha1 || crc {
        return Content::Same;
    }
    // A ZIP's own hash depends on how it was packed, so it cannot say "other".
    let comparable = (!file.md5.is_empty() && !found.md5.is_empty())
        || (!file.sha1.is_empty() && !found.sha1.is_empty())
        || (file.crc32.is_some() && found.crc32.is_some());
    let archive = file.path.ends_with(".zip") || !file.members.is_empty();
    if comparable && !archive { Content::Other } else { Content::Unknown }
}

/// Whether the collector's files satisfy the need. A renamed file with the right
/// content counts.
pub fn check(need: &Need, have: &[Found]) -> State {
    if need.ask_region {
        return State::AskRegion;
    }
    let pairs = || {
        let files = need.files.iter().enumerate();
        files.flat_map(|(f, file)| {
            have.iter().enumerate().map(move |(h, found)| (f, file, h, found))
        })
    };
    let right = pairs().find(|(_, file, _, found)| compare(file, found) == Content::Same);
    if let Some((file, _, found, _)) = right {
        return State::Satisfied { file, found };
    }
    let named =
        pairs().filter(|(_, file, _, found)| name_of(&file.path).eq_ignore_ascii_case(&found.name));
    let mut other = None;
    for (file, wanted, found, has) in named {
        if compare(wanted, has) == Content::Unknown {
            return State::Unverified { file, found };
        }
        other = Some(State::DifferentBytes { file, found });
    }
    other.unwrap_or(match need.level {
        Level::Required => State::Missing,
        Level::Optional => State::OptionalAbsent,
        Level::Unstated => State::NotKnown,
    })
}

/// Whether a file could be a system file, by its name or its size. Saves hashing the others.
pub fn could_be(name: &str, size: u64) -> bool {
    static KNOWN: OnceLock<(HashSet<String>, HashSet<u64>)> = OnceLock::new();
    let (names, sizes) = KNOWN.get_or_init(|| {
        let names = rows().iter().map(|row| name_of(row.path).to_ascii_lowercase());
        (names.collect(), rows().iter().filter_map(|row| number(row.size)).collect())
    });
    sizes.contains(&size) || names.contains(&name.to_ascii_lowercase())
}

/// The system files with this name. A path in a BIOS folder, such as `dc/dc_boot.bin`, counts
/// more than the bare name. The content may still be something else.
pub fn named(path: &str) -> Vec<Known> {
    let place = |row: &Row| row.path.trim_start_matches('/').eq_ignore_ascii_case(path);
    let name = |row: &Row| name_of(row.path).eq_ignore_ascii_case(name_of(path));
    let by_place = distinct(rows().iter().filter(|row| place(row)));
    if by_place.is_empty() { distinct(rows().iter().filter(|row| name(row))) } else { by_place }
}

fn distinct(rows: impl Iterator<Item = &'static Row>) -> Vec<Known> {
    let mut known: Vec<Known> = Vec::new();
    for row in rows {
        let one = Known { system: row.system, list: row.list, path: row.path };
        if !known.contains(&one) {
            known.push(one);
        }
    }
    known
}

/// Which system files this is, whatever it is called.
pub fn recognise(found: &Found) -> Vec<Known> {
    static BY_MD5: OnceLock<HashMap<&str, Vec<&Row>>> = OnceLock::new();
    let index = BY_MD5.get_or_init(|| {
        let mut index: HashMap<&str, Vec<&Row>> = HashMap::new();
        for row in rows().iter().filter(|r| r.member.is_empty()) {
            for md5 in row.md5.split_whitespace() {
                index.entry(md5).or_default().push(row);
            }
        }
        index
    });
    let md5 = found.md5.to_ascii_lowercase();
    distinct(index.get(md5.as_str()).into_iter().flatten().copied())
}

#[cfg(test)]
#[path = "bios_tests.rs"]
mod tests;
