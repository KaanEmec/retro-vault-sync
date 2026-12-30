//! Arcade sets: which version an emulator expects, and which files a game needs.
//! A set is identified by its short name and the CRC32 of its members, never by the
//! hash of the ZIP, because repacking changes that.

use crate::dat::{Dat, DatError, Game, Rom};
use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::sync::OnceLock;

const VERSIONS: &str = include_str!("../../../data/arcade.tsv");
const DEPENDENCIES: &str = include_str!("../../../data/arcade-dependencies.tsv");

/// Longest chain of parents followed, so that a DAT with a loop ends.
const DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Game,
    /// BIOS and device sets are needed files. They are never listed as games.
    Bios,
    Device,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// One ZIP with everything, BIOS included.
    FullNonMerged,
    /// One ZIP with everything but the BIOS set.
    NonMerged,
    /// A clone ZIP holds only what differs from its parent.
    Split,
    /// Clones live in the parent's ZIP.
    Merged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Game,
    Parent,
    Bios,
    Device,
}

/// The files of one game in one set style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Needed {
    /// The game's own archive first.
    pub archives: Vec<Archive>,
    pub disks: Vec<ChdFile>,
    /// Parent or BIOS sets the list refers to but does not hold.
    pub unknown_sets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Archive {
    /// Short name. The file is `<set>.zip` or `<set>.7z`.
    pub set: String,
    pub why: Why,
    pub roms: Vec<Rom>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChdFile {
    /// `<set>/<disk>.chd`, relative to the folder of the archives.
    pub path: String,
    pub sha1: String,
}

/// A member of an archive, as its ZIP directory describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub crc32: u32,
}

/// One list that knows an archive.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// Index into the lists that were asked.
    pub list: usize,
    pub title: String,
    pub kind: Kind,
    /// `None` when files are missing for every style.
    pub style: Option<Style>,
    /// Members found, out of those the game has without its BIOS and device sets.
    pub present: usize,
    pub expected: usize,
}

/// The sets of one DAT file.
pub struct SetList {
    pub name: String,
    pub version: String,
    games: HashMap<String, Game>,
    bios: HashSet<String>,
    clones: HashMap<String, Vec<String>>,
}

/// Whether games of this console are sets, whose file names are part of how they work.
pub fn has_sets(system: &str) -> bool {
    #[rustfmt::skip]
    const SYSTEMS: &[&str] = &[
        "arcade", "atomiswave", "cave3rd", "cps1", "cps2", "cps3", "fbneo", "gaelco", "hbmame",
        "hikaru", "hng64", "konami573", "konamigq", "konamigv", "konamitwinkle", "mame", "model1",
        "model2", "model3", "namco10", "namco11", "namco12", "namco22", "namco2x6", "naomi",
        "naomi2", "neogeo", "pgm", "pgm2", "psxarcade", "stv", "system32", "systemsp", "taitofx1",
        "taitognet", "tecmotps", "triforce", "zn1", "zn2",
    ];
    SYSTEMS.contains(&system)
}

/// BIOS or device by name, from ES-DE's lists. Works without any DAT.
pub fn known_dependency(name: &str) -> Option<Kind> {
    static KNOWN: OnceLock<HashMap<&str, Kind>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| {
        let rows = DEPENDENCIES.lines().skip(1).filter_map(|line| line.split_once('\t'));
        rows.map(|(name, kind)| (name, if kind == "bios" { Kind::Bios } else { Kind::Device }))
            .collect()
    });
    known.get(name).copied()
}

/// What one emulator expects. No DAT is shipped, `dat` only says where its project has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetVersion {
    pub version: &'static str,
    /// `mame`, `fbneo`, `fba` or `hbmame`. Sets of different families are not interchangeable.
    pub family: &'static str,
    /// The set version follows the emulator's builds.
    pub moving: bool,
    pub dat: &'static str,
}

/// `product` is the target's product, `emulator` is `libretro/<core>` or a program.
/// `None` means that the version is not known.
pub fn set_version(product: &str, emulator: &str) -> Option<SetVersion> {
    // Other names that RetroBat, Batocera and KNULLI use for two cores.
    let emulator = match emulator {
        "libretro/mame078plus" => "libretro/mame2003_plus",
        "libretro/mame0139" => "libretro/mame2010",
        other => other,
    };
    let row = |list: &str| {
        VERSIONS.lines().skip(1).find_map(|line| {
            let mut cells = line.split('\t');
            let found = cells.next()? == list && cells.next()? == emulator;
            let cells: Vec<&str> = cells.collect();
            found.then(|| SetVersion {
                version: cells.first().copied().unwrap_or_default(),
                family: cells.get(1).copied().unwrap_or_default(),
                moving: cells.get(2) == Some(&"moving"),
                dat: cells.get(3).copied().unwrap_or_default(),
            })
        })
    };
    let general = row("any");
    match row(product) {
        Some(shipped) => Some(SetVersion { dat: general.map_or("", |g| g.dat), ..shipped }),
        None => general,
    }
}

/// Set names become file names, so a DAT must not be able to name another folder.
fn safe(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\0'])
}

fn holds(entries: &[Entry], rom: &Rom) -> bool {
    entries.iter().any(|e| Some(e.crc32) == rom.crc32 && rom.size.is_none_or(|size| size == e.size))
}

impl SetList {
    pub fn read(reader: impl BufRead) -> Result<SetList, DatError> {
        crate::dat::parse(reader).map(SetList::new)
    }

    pub fn new(dat: Dat) -> SetList {
        let games: HashMap<String, Game> = dat
            .games
            .into_iter()
            .filter(|game| safe(&game.name))
            .map(|game| (game.name.clone(), game))
            .collect();
        // Old DATs mark no BIOS set. It is what `romof` names when that is not the parent.
        let used = games.values().filter(|g| g.romof != g.cloneof);
        let mut bios: HashSet<String> = used.filter_map(|g| g.romof.clone()).collect();
        let marked = |g: &&Game| g.isbios || known_dependency(&g.name) == Some(Kind::Bios);
        bios.extend(games.values().filter(marked).map(|g| g.name.clone()));
        let mut clones: HashMap<String, Vec<String>> = HashMap::new();
        for game in games.values() {
            if let Some(parent) = &game.cloneof {
                clones.entry(parent.clone()).or_default().push(game.name.clone());
            }
        }
        SetList { name: dat.header.name, version: dat.header.version, games, bios, clones }
    }

    pub fn kind(&self, set: &str) -> Option<Kind> {
        let game = self.games.get(set)?;
        Some(if self.bios.contains(set) {
            Kind::Bios
        } else if game.isdevice || known_dependency(set) == Some(Kind::Device) || !game.runnable {
            Kind::Device
        } else {
            Kind::Game
        })
    }

    pub fn title(&self, set: &str) -> Option<&str> {
        self.games.get(set).map(|game| game.description.as_str())
    }

    /// The files a complete archive of this one set holds, if it doesn't borrow any.
    pub(crate) fn roms(&self, set: &str) -> impl Iterator<Item = &Rom> {
        let roms = self.games.get(set).into_iter().flat_map(|game| &game.roms);
        roms.filter(|rom| !rom.nodump && !rom.optional)
    }

    pub fn parent(&self, set: &str) -> Option<&str> {
        self.games.get(set)?.cloneof.as_deref()
    }

    fn above(&self, set: &str) -> Option<&str> {
        let game = self.games.get(set)?;
        game.romof.as_deref().or(game.cloneof.as_deref()).filter(|name| safe(name))
    }

    /// The set that a rom really belongs to: itself, a parent or a BIOS set.
    fn owner(&self, set: &str, rom: &Rom) -> String {
        let (mut owner, mut name) = (set, rom.merge.as_deref());
        for _ in 0..DEPTH {
            let Some(above) = self.above(owner) else { break };
            let Some(parent) = self.games.get(above) else {
                return if name.is_some() { above.into() } else { owner.into() };
            };
            let wanted = name.unwrap_or(&rom.name);
            let same = parent
                .roms
                .iter()
                .find(|r| r.name == wanted && (name.is_some() || r.crc32 == rom.crc32));
            match same {
                Some(found) => (owner, name) = (above, found.merge.as_deref()),
                None if name.is_some() => return above.into(),
                None => break,
            }
        }
        owner.into()
    }

    /// Every file the game needs, each with the set it belongs to.
    fn closure(&self, set: &str, game: &Game) -> Vec<(String, Rom)> {
        let mut roms: Vec<(String, Rom)> =
            game.roms.iter().map(|rom| (self.owner(set, rom), rom.clone())).collect();
        // Some DATs leave the BIOS files out of the game's own entry.
        let mut at = set;
        for _ in 0..DEPTH {
            let Some(above) = self.above(at) else { break };
            if self.bios.contains(above) {
                for rom in self.games.get(above).into_iter().flat_map(|g| &g.roms) {
                    if !roms.iter().any(|(_, r)| r.name == rom.name || r.crc32 == rom.crc32) {
                        roms.push((above.into(), rom.clone()));
                    }
                }
            }
            at = above;
        }
        let mut seen: HashSet<&str> = HashSet::from([set]);
        let mut queue: Vec<&str> = game.device_refs.iter().map(String::as_str).collect();
        while let Some(device) = queue.pop() {
            let Some(found) = self.games.get(device).filter(|_| seen.insert(device)) else {
                continue;
            };
            roms.extend(found.roms.iter().map(|rom| (device.to_string(), rom.clone())));
            queue.extend(found.device_refs.iter().map(String::as_str));
        }
        roms.retain(|(_, rom)| !rom.nodump);
        roms
    }

    fn disks(&self, set: &str, game: &Game) -> Vec<ChdFile> {
        let disks = game.disks.iter().filter(|d| !d.nodump && safe(&d.name));
        disks
            .map(|disk| {
                let (mut owner, mut name) = (set, disk.name.as_str());
                let mut merge = disk.merge.as_deref();
                for _ in 0..DEPTH {
                    let above = self.above(owner);
                    let held = above.and_then(|a| Some((a, self.games.get(a)?)));
                    let Some((above, parent)) = held else { break };
                    let wanted = merge.unwrap_or(name);
                    let same = parent.disks.iter().find(|d| {
                        d.name == wanted
                            && safe(&d.name)
                            && (merge.is_some() || d.sha1 == disk.sha1)
                    });
                    let Some(found) = same else { break };
                    (owner, name, merge) = (above, &found.name, found.merge.as_deref());
                }
                ChdFile { path: format!("{owner}/{name}.chd"), sha1: disk.sha1.clone() }
            })
            .collect()
    }

    fn top_parent<'a>(&'a self, mut set: &'a str) -> &'a str {
        for _ in 0..DEPTH {
            match self.parent(set).filter(|p| self.games.contains_key(*p)) {
                Some(parent) => set = parent,
                None => break,
            }
        }
        set
    }

    fn why(&self, owner: &str, game: &str) -> Why {
        match self.kind(owner) {
            _ if owner == game => Why::Game,
            Some(Kind::Bios) => Why::Bios,
            Some(Kind::Device) => Why::Device,
            _ => Why::Parent,
        }
    }

    /// The archives and CHDs that `set` needs when the collection is in `style`.
    /// The files are the same in every style, only the archive that holds them differs.
    pub fn needed_files(&self, set: &str, style: Style) -> Option<Needed> {
        let game = self.games.get(set)?;
        let home = if style == Style::Merged { self.top_parent(set) } else { set };
        let mut needed = Needed {
            archives: vec![Archive { set: home.into(), why: Why::Game, roms: Vec::new() }],
            disks: self.disks(set, game),
            unknown_sets: Vec::new(),
        };
        for (owner, rom) in self.closure(set, game) {
            let why = self.why(&owner, set);
            let place = match style {
                Style::FullNonMerged => home,
                Style::NonMerged if why != Why::Bios => home,
                Style::Merged if matches!(why, Why::Game | Why::Parent) => home,
                _ => &owner,
            };
            match needed.archives.iter_mut().find(|a| a.set == place) {
                Some(archive) => archive.roms.push(rom),
                None => needed.archives.push(Archive { set: place.into(), why, roms: vec![rom] }),
            }
        }
        let mut at = set;
        for _ in 0..DEPTH {
            let Some(above) = self.above(at) else { break };
            if !self.games.contains_key(above) {
                needed.unknown_sets.push(above.into());
                break;
            }
            at = above;
        }
        Some(needed)
    }

    /// What this list says about `<short_name>.zip` with these members.
    fn inspect(&self, short_name: &str, entries: &[Entry]) -> Option<Match> {
        let game = self.games.get(short_name)?;
        let (mut own, mut parent, mut bios) = (Vec::new(), Vec::new(), Vec::new());
        for (owner, rom) in self.closure(short_name, game) {
            if rom.crc32.is_none() {
                continue;
            }
            match self.why(&owner, short_name) {
                Why::Game => own.push(rom),
                Why::Parent => parent.push(rom),
                Why::Bios => bios.push(rom),
                Why::Device => {}
            }
        }
        let all = |roms: &[Rom]| roms.iter().all(|rom| holds(entries, rom));
        let expected = own.len() + parent.len();
        let present = own.iter().chain(&parent).filter(|rom| holds(entries, rom)).count();
        let style = if all(&own) && all(&parent) && self.holds_clones(short_name, entries) {
            Some(Style::Merged)
        } else if all(&own) && all(&parent) && all(&bios) && !(bios.is_empty()) {
            Some(Style::FullNonMerged)
        } else if all(&own) && all(&parent) {
            Some(Style::NonMerged)
        } else if all(&own) && !own.is_empty() {
            Some(Style::Split)
        } else {
            None
        };
        // The same name with entirely other content is not a match.
        (present > 0 || expected == 0).then(|| Match {
            list: 0,
            title: game.description.clone(),
            kind: self.kind(short_name).unwrap_or(Kind::Game),
            style,
            present,
            expected,
        })
    }

    fn holds_clones(&self, set: &str, entries: &[Entry]) -> bool {
        let mut any = false;
        for clone in self.clones.get(set).into_iter().flatten() {
            let game = &self.games[clone];
            for rom in &game.roms {
                if rom.crc32.is_some() && self.owner(clone, rom) == *clone {
                    if !holds(entries, rom) {
                        return false;
                    }
                    any = true;
                }
            }
        }
        any
    }
}

/// Every list that knows the archive, complete sets first. An archive is often valid
/// for several versions, because many sets never change. Empty means unverified.
pub fn identify(lists: &[SetList], short_name: &str, entries: &[Entry]) -> Vec<Match> {
    let found = lists.iter().enumerate().filter_map(|(index, list)| {
        list.inspect(short_name, entries).map(|m| Match { list: index, ..m })
    });
    let mut matches: Vec<Match> = found.collect();
    matches.sort_by_key(|m| (m.style.is_none(), m.expected - m.present));
    matches
}

#[cfg(test)]
#[path = "arcade_tests.rs"]
mod tests;
