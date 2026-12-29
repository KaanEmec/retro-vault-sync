//! Disc images: raw or cooked sectors, the ISO 9660 root folder and the ids inside.

use super::content::{Content, Source, array, read_at, text};

const SECTOR: usize = 2048;
const SYNC: [u8; 12] = [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0];

/// The data of one track. `sector` counts from the start of the track.
struct Track<'a> {
    source: &'a mut dyn Source,
    start: u64,
    stride: u64,
    offset: u64,
}

impl<'a> Track<'a> {
    fn open(source: &'a mut dyn Source, start: u64) -> Track<'a> {
        let head = read_at(source, start, 16);
        let (stride, offset) = match head.starts_with(&SYNC) {
            // Byte 15 is the mode. Mode 2 has a sub-header before the data.
            true if head.get(15) == Some(&2) => (2352, 24),
            true => (2352, 16),
            false => (SECTOR as u64, 0),
        };
        Track { source, start, stride, offset }
    }

    fn sector(&mut self, number: u64) -> Vec<u8> {
        let at =
            number.checked_mul(self.stride).and_then(|at| at.checked_add(self.start + self.offset));
        at.map_or(Vec::new(), |at| read_at(self.source, at, SECTOR))
    }

    /// A small file, cut at `sectors`.
    fn file(&mut self, first: u32, size: u32, sectors: u32) -> Vec<u8> {
        let count = size.div_ceil(SECTOR as u32).min(sectors);
        let mut data: Vec<u8> =
            (0..count).flat_map(|n| self.sector(u64::from(first) + u64::from(n))).collect();
        data.truncate(size as usize);
        data
    }
}

/// Reads the track that starts at byte `start`.
pub fn sniff(source: &mut dyn Source, start: u64) -> Option<Content> {
    let mut track = Track::open(source, start);
    let first = track.sector(0);
    sega(&first)
        .or_else(|| nintendo(&first))
        .or_else(|| {
            first.starts_with(b"\x01ZZZZZ\x01").then(|| Content::sure("3DO disc", &["3do"]))
        })
        .or_else(|| pc_engine(&first))
        .or_else(|| pc_engine(&track.sector(1)))
        .or_else(|| iso9660(&mut track))
        .or_else(|| xbox(track.source))
}

fn sega(first: &[u8]) -> Option<Content> {
    if first.starts_with(b"SEGA SEGASATURN ") {
        return Some(Content::sure("Saturn disc", &["saturn"]).serial(text(first, 0x20, 10)));
    }
    if first.starts_with(b"SEGA SEGAKATANA ") {
        return Some(
            Content::sure("Dreamcast disc", &["dreamcast", "naomigd"])
                .serial(text(first, 0x40, 10)),
        );
    }
    // A few Mega-CD discs have other words after the first four letters.
    let mega_cd = first.starts_with(b"SEGA");
    mega_cd.then(|| Content::sure("Mega-CD disc", &["megacd"]).serial(text(first, 0x180, 14)))
}

/// GameCube and Wii discs, and the copy of their header in other formats.
pub fn nintendo(header: &[u8]) -> Option<Content> {
    let content = if array(header, 0x18) == Some([0x5D, 0x1C, 0x9E, 0xA3]) {
        Content::sure("Wii disc", &["wii"])
    } else if header.get(0x20..0x24) == Some(b"GCAM") {
        Content::sure("Triforce disc", &["triforce"])
    } else if array(header, 0x1C) == Some([0xC2, 0x33, 0x9F, 0x3D]) {
        Content::sure("GameCube disc", &["gc", "triforce"])
    } else {
        return None;
    };
    Some(content.serial(text(header, 0, 6)))
}

/// The makers misspelled their own name, so this is no accident.
fn pc_engine(boot: &[u8]) -> Option<Content> {
    let known = boot.windows(21).any(|part| part == b"NEC Home Electoronics");
    known.then(|| Content::sure("PC Engine CD disc", &["pcenginecd"]))
}

fn iso9660(track: &mut Track) -> Option<Content> {
    let volume = track.sector(16);
    if volume.get(1..6) != Some(b"CD001") {
        return None;
    }
    let root = record(volume.get(156..)?)?;
    let folder = track.file(root.sector, root.size, 32);
    let files = records(&folder);
    let mut read = |name: &str| {
        let file = files.iter().find(|file| file.name.eq_ignore_ascii_case(name))?;
        Some(String::from_utf8_lossy(&track.file(file.sector, file.size, 4)).into_owned())
    };

    if let Some(settings) = read("SYSTEM.CNF") {
        let program = |key: &str| {
            let line = settings.lines().filter_map(|line| line.split_once('='));
            let mut values = line.filter(|(name, _)| name.trim().eq_ignore_ascii_case(key));
            values.next().map(|(_, value)| playstation_serial(value))
        };
        if let Some(serial) = program("BOOT2") {
            return Some(Content::sure("PlayStation 2 disc", &["ps2"]).serial(Some(serial)));
        }
        if let Some(serial) = program("BOOT") {
            return Some(Content::sure("PlayStation disc", &["psx"]).serial(Some(serial)));
        }
    }
    if let Some(umd) = read("UMD_DATA.BIN") {
        let serial = umd.split('|').next().map(str::to_string);
        return Some(Content::sure("PSP disc", &["psp"]).serial(serial));
    }
    if text(&volume, 8, 32).as_deref() == Some("PSP GAME") {
        return Some(Content::sure("PSP disc", &["psp"]));
    }
    let has = |name: &str| files.iter().any(|file| file.name.eq_ignore_ascii_case(name));
    Some(if has("PSX.EXE") {
        Content::sure("PlayStation disc", &["psx"])
    } else if has("PS3_DISC.SFB") || has("PS3_GAME") {
        Content::sure("PlayStation 3 disc", &["ps3"])
    } else {
        Content::maybe("CD or DVD", &[])
    })
}

struct Record {
    name: String,
    sector: u32,
    size: u32,
}

fn record(data: &[u8]) -> Option<Record> {
    let name = data.get(33..33 + usize::from(*data.get(32)?))?;
    let name = String::from_utf8_lossy(name);
    Some(Record {
        name: name.split(';').next().unwrap_or_default().trim_end_matches('.').to_string(),
        sector: u32::from_le_bytes(array(data, 2)?),
        size: u32::from_le_bytes(array(data, 10)?),
    })
}

fn records(folder: &[u8]) -> Vec<Record> {
    let mut found = Vec::new();
    // A record never crosses a sector. The rest of the sector is zero.
    for sector in folder.chunks(SECTOR) {
        let mut at = 0;
        while let Some(&len) = sector.get(at).filter(|&&len| len > 0) {
            found.extend(sector.get(at..at + usize::from(len)).and_then(record));
            at += usize::from(len);
        }
    }
    found
}

/// `cdrom0:\ABCD_123.45;1` is `ABCD-12345`.
pub fn playstation_serial(program: &str) -> String {
    let name = program.trim().rsplit(['\\', '/', ':']).next().unwrap_or_default();
    let name = name.split(';').next().unwrap_or_default().trim_start_matches('_');
    name.replace('.', "").replace('_', "-").to_uppercase()
}

/// Where the game partition may start in full and in trimmed images.
const XBOX_STARTS: [u64; 5] = [0, 0xFB20, 0x20600, 0x0208_0000, 0x0FD9_0000];

fn xbox(source: &mut dyn Source) -> Option<Content> {
    let (start, header) = XBOX_STARTS.into_iter().find_map(|start| {
        let header = read_at(source, start + 0x10000, 0x20);
        header.starts_with(b"MICROSOFT*XBOX*MEDIA").then_some((start, header))
    })?;
    let sector = u64::from(u32::from_le_bytes(array(&header, 0x14)?));
    let size = u32::from_le_bytes(array(&header, 0x18)?).min(1 << 16) as usize;
    let root = read_at(source, start + sector * SECTOR as u64, size).to_ascii_lowercase();
    let has = |name: &[u8]| root.windows(name.len()).any(|part| part == name);
    Some(if has(b"default.xex") {
        Content::sure("Xbox 360 disc", &["xbox360"])
    } else if has(b"default.xbe") {
        Content::sure("Xbox disc", &["xbox"])
    } else {
        Content::maybe("Xbox disc", &["xbox", "xbox360"])
    })
}
