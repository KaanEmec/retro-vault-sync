//! An invented vault of any size. The same seed gives the same games, files and problems.

use engine::catalog::Catalog;
use engine::catalog::edits::Imported;
use engine::catalog::files::{FileHash, FileKind, NewFile, Status, StoredFile};
use engine::catalog::questions::{NewQuestion, Proposal};
use engine::catalog::releases::{NewMedia, NewPart, NewRelease, ReleaseKind, Role};
use engine::catalog::system::{SettingsUse, SystemGroup, SystemUse};
use engine::vault::{Vault, media_folder};
use engine::{Error, Result};
use formats::model::{Field, Fields, MediaType, SourceEntry};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::ops::Range;
use std::path::Path;
use std::thread;
use std::time::UNIX_EPOCH;

/// Every fourth one has its games on discs.
pub const SYSTEMS: [&str; 48] = [
    "nes",
    "snes",
    "n64",
    "psx",
    "gb",
    "gbc",
    "gba",
    "ps2",
    "nds",
    "megadrive",
    "gamegear",
    "saturn",
    "mastersystem",
    "sega32x",
    "sg-1000",
    "dreamcast",
    "atari2600",
    "atari5200",
    "atari7800",
    "segacd",
    "atarilynx",
    "atarijaguar",
    "colecovision",
    "3do",
    "intellivision",
    "vectrex",
    "pcengine",
    "pcenginecd",
    "supergrafx",
    "ngp",
    "ngpc",
    "neogeocd",
    "wonderswan",
    "wonderswancolor",
    "virtualboy",
    "pcfx",
    "pokemini",
    "c64",
    "msx",
    "gc",
    "msx2",
    "zxspectrum",
    "amstradcpc",
    "wii",
    "x68000",
    "channelf",
    "odyssey2",
    "psp",
];
const PICTURES: [MediaType; 6] = [
    MediaType::Screenshot,
    MediaType::TitleScreen,
    MediaType::Marquee,
    MediaType::Fanart,
    MediaType::Box3d,
    MediaType::Video,
];
const FIRST: [&str; 24] = [
    "Amber", "Brave", "Cobalt", "Distant", "Electric", "Frozen", "Golden", "Hidden", "Iron",
    "Jade", "Kind", "Lunar", "Misty", "Neon", "Orbit", "Paper", "Quiet", "Rapid", "Silver", "Tiny",
    "Umbra", "Velvet", "Wild", "Zenith",
];
const SECOND: [&str; 24] = [
    "Archer",
    "Beacon",
    "Canyon",
    "Drifter",
    "Engine",
    "Falcon",
    "Garden",
    "Harbor",
    "Island",
    "Juggler",
    "Kingdom",
    "Lantern",
    "Meadow",
    "Navigator",
    "Oasis",
    "Pilot",
    "Quarry",
    "Racer",
    "Signal",
    "Tower",
    "Uplink",
    "Voyage",
    "Workshop",
    "Zeppelin",
];
const SYLLABLES: [&str; 20] = [
    "ba", "ce", "di", "fo", "gu", "ha", "ke", "li", "mo", "nu", "pa", "re", "si", "to", "vu", "wa",
    "ye", "zi", "cho", "shu",
];
const GENRES: [&str; 6] = ["Action", "Platform", "Puzzle", "Racing", "Role-playing", "Shooter"];
const REGIONS: [&str; 5] = ["USA", "Europe", "Japan", "World", "USA; Europe"];
const TAGS: [&str; 3] = ["Finished", "For the trip", "Two players"];

/// What the vault holds, counted while it was made.
#[derive(Default)]
pub struct Contents {
    seed: u64,
    source: i64,
    pub games: Vec<i64>,
    pub files: u64,
    pub without_cover: u64,
    pub questions: usize,
    /// Every missing or changed file and every part that was never found, with each game
    /// that uses it.
    pub problems: BTreeSet<(String, i64)>,
    pub missing: Vec<i64>,
    pub changed: Vec<i64>,
    /// Games that lack a file they need to start.
    pub incomplete: BTreeSet<i64>,
    /// The fan art of the game before, which some games share.
    fanart: Option<(i64, String)>,
}

/// SplitMix64: small, and the same everywhere.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % end
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len() as u64) as usize]
    }
}

struct Part {
    name: String,
    role: Role,
    disc: Option<u32>,
    size: u64,
}

impl Contents {
    pub fn new(catalog: &Catalog, seed: u64) -> Result<Contents> {
        let source = catalog.add_source("es-de", None, "/shelf/library")?;
        Ok(Contents { seed, source, ..Contents::default() })
    }

    /// Adds the games with these numbers in one transaction.
    pub fn add_games(&mut self, catalog: &Catalog, numbers: Range<usize>) -> Result<()> {
        catalog.batch(|| {
            for number in numbers {
                self.add_game(catalog, number)?;
            }
            Ok(())
        })
    }

    fn add_game(&mut self, catalog: &Catalog, number: usize) -> Result<()> {
        let mut dice = Dice(self.seed.wrapping_add(number as u64));
        let system = SYSTEMS[number % SYSTEMS.len()];
        let title = title(number, &mut dice);
        // What goes wrong with this game, each with the name that a report must show.
        let mut wrong = Vec::new();
        let mut is_incomplete = false;

        let mut parts = Vec::new();
        for part in parts_of(number, &title, &mut dice) {
            let Part { name, role, disc, size } = part;
            let is_entry = parts.is_empty();
            let path = format!("roms/{system}/{name}");
            let file = self.add_file(catalog, FileKind::Rom, &path, size)?;
            catalog.set_hashes(file, &hashes(file, size))?;
            if is_entry && number % 201 == 10 {
                is_incomplete = true;
                self.missing.push(file);
                wrong.push(path);
            } else if is_entry && number % 401 == 20 {
                self.changed.push(file);
                wrong.push(path);
            }
            parts.push(NewPart { name, file: Some(file), role, is_entry, disc });
        }
        if number % 1000 == 3 {
            let name = format!("{title}/{title} (Disc 3).bin");
            is_incomplete = true;
            wrong.push(name.clone());
            let role = Role::Track;
            parts.push(NewPart { name, file: None, role, is_entry: false, disc: Some(3) });
        }

        let mut media = Vec::new();
        if let Some((file, path)) = self.fanart.take().filter(|_| number % 50 == 1) {
            if self.missing.contains(&file) {
                wrong.push(path);
            }
            media.push(self.link(file, MediaType::Fanart));
        }
        // Two covers from two regions, or none and two pictures of the back.
        let has_cover = number % 20 != 7;
        self.without_cover += u64::from(!has_cover);
        let front = if has_cover { MediaType::Cover } else { MediaType::BackCover };
        for (at, kind) in [front, front].into_iter().chain(PICTURES).enumerate() {
            let path = format!("{}/{title} {at}.png", media_folder(system, kind));
            let file =
                self.add_file(catalog, FileKind::Media, &path, 40_000 + dice.below(400_000))?;
            media.push(self.link(file, kind));
            if kind == MediaType::Fanart {
                if number.is_multiple_of(500) {
                    self.missing.push(file);
                    wrong.push(path.clone());
                }
                self.fanart = Some((file, path));
            }
        }

        let fields = fields(&title, &mut dice);
        let record = SourceEntry {
            key: format!("{system}/{title}"),
            folder: system.into(),
            path: format!("/shelf/library/ROMs/{system}/{title}").into(),
            fields: fields.clone(),
            ..SourceEntry::default()
        };
        let source = Some(self.source);
        let release = catalog.add_release(&NewRelease {
            system: system.into(),
            kind: ReleaseKind::Game,
            game: None,
            details: Imported { source, values: fields, raw: Fields::new() },
            parts,
            media,
        })?;
        catalog.keep_record(self.source, Some(release), &record)?;
        self.games.push(release);
        self.incomplete.extend(is_incomplete.then_some(release));
        self.problems.extend(wrong.into_iter().map(|name| (name, release)));
        Ok(())
    }

    fn add_file(
        &mut self,
        catalog: &Catalog,
        kind: FileKind,
        path: &str,
        size: u64,
    ) -> Result<i64> {
        self.files += 1;
        // As scattered as real ones, because an index cares.
        let sha256 = Dice(self.files).below(u64::MAX);
        let sha256 = Some(format!("{sha256:016x}").repeat(4));
        catalog.add_file(&NewFile { path: path.into(), kind, size, mtime: 0, sha256 })
    }

    fn link(&self, file: i64, kind: MediaType) -> NewMedia {
        let source = Some(self.source);
        NewMedia { file, kind, region: None, language: None, disc: None, source, smaller: false }
    }

    /// Adds BIOS files, tags, questions and the conditions of the files, and fills up to
    /// `files` files with settings of single games.
    pub fn finish(&mut self, catalog: &Catalog, files: u64) -> Result<()> {
        for system in SYSTEMS {
            for name in ["bios.bin", "font.rom"] {
                let path = format!("bios/{system}/{name}");
                let file = self.add_file(catalog, FileKind::Bios, &path, 65_536)?;
                let (system, name) = (system.to_string(), name.to_string());
                let group = SystemGroup::Bios;
                let used = SystemUse { system, emulator: String::new(), group, name };
                catalog.add_system_use(file, &used)?;
            }
        }
        for game in self.games.clone() {
            if self.files == files {
                break;
            }
            let path = format!("configs/retroarch/default/{game}.cfg");
            let file = self.add_file(catalog, FileKind::Settings, &path, 300)?;
            let used = SettingsUse {
                emulator: "retroarch".into(),
                preset: "default".into(),
                kind: "override".into(),
                system: None,
                release: Some(game),
            };
            catalog.add_settings_use(file, &used)?;
        }
        for (at, tag) in TAGS.into_iter().enumerate() {
            let tagged: Vec<i64> = self.games.iter().copied().skip(at).step_by(10).collect();
            catalog.tag(&tagged, tag, true)?;
        }
        for game in self.games.iter().step_by(50) {
            let proposal = Proposal::Field {
                field: Field::Title,
                value: format!("Another name {game}"),
                raw: None,
                source: Some(self.source),
                matched: None,
            };
            let (group, subject) = ("field:title".into(), format!("field:{game}:title"));
            catalog.ask(&NewQuestion { group, subject, release: Some(*game), proposal })?;
            self.questions += 1;
        }
        catalog.set_status(&self.missing, Status::Missing)?;
        catalog.set_status(&self.changed, Status::Changed)?;
        Ok(())
    }
}

/// Another one for every number, but many are much alike.
pub fn title(number: usize, dice: &mut Dice) -> String {
    let mut word = String::new();
    let mut rest = number;
    while word.is_empty() || rest > 0 {
        word.push_str(SYLLABLES[rest % SYLLABLES.len()]);
        rest /= SYLLABLES.len();
    }
    format!("{} {} {word}", dice.pick(&FIRST), dice.pick(&SECOND))
}

/// Three in four games are one archive. The others have a playlist, two discs, or one.
fn parts_of(number: usize, title: &str, dice: &mut Dice) -> Vec<Part> {
    if number % 4 != 3 {
        let size = 32_768 << dice.below(8);
        return vec![Part { name: format!("{title}.zip"), role: Role::Entry, disc: None, size }];
    }
    let discs = if number.is_multiple_of(3) { 2 } else { 1 };
    let mut parts = Vec::new();
    if discs > 1 {
        let name = format!("{title}/{title}.m3u");
        let size = text_of(&name).map_or(0, |text| text.len() as u64);
        parts.push(Part { name, role: Role::Playlist, disc: None, size });
    }
    for disc in 1..=discs {
        let name = format!("{title}/{title} (Disc {disc})");
        let size = 2352 * (100_000 + dice.below(200_000));
        let disc = Some(disc);
        let cue = format!("{name}.cue");
        let cue_size = text_of(&cue).map_or(0, |text| text.len() as u64);
        parts.push(Part { name: cue, role: Role::Descriptor, disc, size: cue_size });
        parts.push(Part { name: format!("{name}.bin"), role: Role::Track, disc, size });
    }
    parts
}

fn hashes(file: i64, size: u64) -> [FileHash; 3] {
    [("crc32", 8), ("md5", 32), ("sha1", 40)].map(|(algo, digits)| FileHash {
        scope: "raw".into(),
        algo: algo.into(),
        value: format!("{file:0digits$x}"),
        size: Some(size),
    })
}

fn fields(title: &str, dice: &mut Dice) -> Fields {
    let studio = format!("{} {}", dice.pick(&FIRST), dice.pick(&SECOND));
    let day =
        format!("{}-{:02}-{:02}", 1980 + dice.below(30), 1 + dice.below(12), 1 + dice.below(28));
    let favorite = dice.below(20) == 0;
    Fields::from([
        (Field::Title, title.into()),
        (Field::Description, format!("{title} is a game that nobody ever made. ").repeat(5)),
        (Field::Developer, studio.clone()),
        (Field::Publisher, studio),
        (Field::Genre, dice.pick(&GENRES).into()),
        (Field::Players, "1-2".into()),
        (Field::ReleaseDate, day),
        (Field::Rating, format!("0.{}", 1 + dice.below(9))),
        (Field::Region, dice.pick(&REGIONS).into()),
        (Field::Favorite, favorite.to_string()),
    ])
}

/// The content of a playlist or cue sheet. An export reads and rewrites these.
fn text_of(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    if let Some(disc) = name.strip_suffix(".cue") {
        let track = "TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
        return Some(format!("FILE \"{disc}.bin\" BINARY\n  {track}"));
    }
    let title = name.strip_suffix(".m3u")?;
    Some(format!("{title} (Disc 1).cue\n{title} (Disc 2).cue\n"))
}

/// Creates the files that the catalog doesn't call missing, or only the playlists and cue
/// sheets. The others have their size and take no room. Changed ones are a byte longer.
pub fn write_files(vault: &Vault, only_texts: bool) -> Result<()> {
    let files = vault.catalog.files_after(0, vault.catalog.file_count()? as usize)?;
    let is_wanted = |file: &&StoredFile| {
        file.status != Status::Missing && (!only_texts || text_of(&file.path).is_some())
    };
    let files: Vec<_> = files.iter().filter(is_wanted).collect();
    let root = vault.root();
    let write_all =
        |files: &[&StoredFile]| files.iter().try_for_each(|file| write_file(root, file));
    thread::scope(|scope| {
        let chunks = files.chunks(files.len().div_ceil(8).max(1));
        let workers: Vec<_> = chunks.map(|files| scope.spawn(move || write_all(files))).collect();
        workers.into_iter().try_for_each(|worker| worker.join().expect("a worker ends"))
    })
}

fn write_file(root: &Path, file: &StoredFile) -> Result<()> {
    let path = root.join(&file.path);
    let write = || {
        fs::create_dir_all(path.parent().unwrap_or(root))?;
        let mut new = File::create(&path)?;
        new.write_all(text_of(&file.path).unwrap_or_default().as_bytes())?;
        #[cfg(windows)]
        make_sparse(&new)?;
        new.set_len(file.size + u64::from(file.status == Status::Changed))?;
        new.set_modified(UNIX_EPOCH)
    };
    write().map_err(|source| Error::Io { path: path.clone(), source })
}

/// Windows gives a file room for all of its size, unless it is marked first. Without this the small
/// vault takes over 700 GB.
#[cfg(windows)]
fn make_sparse(file: &File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;
    let (handle, mut bytes) = (file.as_raw_handle(), 0);
    // Safety: the handle is open as long as `file` is, and the call takes and gives no data.
    let done = unsafe {
        DeviceIoControl(handle, FSCTL_SET_SPARSE, null(), 0, null_mut(), 0, &mut bytes, null_mut())
    };
    match done {
        0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}
