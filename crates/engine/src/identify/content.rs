//! What the bytes of one file say about its console. Reads only small ranges.

use super::{chd, disc, sfo};
use formats::paths::extension;
use std::io::{Read, Seek, SeekFrom};

/// Something that can be read at any place: a file, or the unpacked start of an archive member.
pub trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Content {
    /// What the file is, such as `PlayStation disc`.
    pub format: &'static str,
    /// Consoles that use it, the usual one first. Empty when the bytes don't tell.
    pub systems: Vec<&'static str>,
    /// The bytes belong to the first console, unless a folder name picks one of the others.
    pub sure: bool,
    /// Game id on the disc or in the header, such as `ABCD-12345`.
    pub serial: Option<String>,
    /// Code and text for the report.
    pub problem: Option<(&'static str, String)>,
}

impl Content {
    pub(super) fn sure(format: &'static str, systems: &[&'static str]) -> Content {
        Content { format, systems: systems.to_vec(), sure: true, ..Content::default() }
    }

    pub(super) fn maybe(format: &'static str, systems: &[&'static str]) -> Content {
        Content { sure: false, ..Content::sure(format, systems) }
    }

    pub(super) fn serial(mut self, serial: Option<String>) -> Content {
        self.serial = serial.filter(|serial| !serial.is_empty());
        self
    }
}

/// `(offset, bytes, format, consoles)`. One console means that the bytes settle it.
#[rustfmt::skip]
const MAGIC: &[(usize, &[u8], &str, &[&str])] = &[
    (0x00, b"ZISO", "compressed disc", &["psp", "ps2"]),
    (0x00, b"\x01\xC0\x0B\xB1", "GCZ disc", &["gc", "wii"]),
    (0x00, b"\xAE\x0F\x38\xA2", "GameCube disc", &["gc"]),
    (0x00, b"EGGS", "Wii U image", &["wiiu"]),
    (0x00, b"WUX0\x2E\xD0\x99\x10", "Wii U disc", &["wiiu"]),
    (0x00, b"WUP-P-", "Wii U disc", &["wiiu"]),
    (0x00, b"Z3DS", "3DS game", &["n3ds"]),
    (0x00, b"3DSX", "3DS homebrew", &["n3ds"]),
    (0x00, b"PFS0", "Switch package", &["switch"]),
    (0x00, b"NSO0", "Switch program", &["switch"]),
    (0x00, b"XEX0", "Xbox 360 program", &["xbox360"]),
    (0x00, b"XEX1", "Xbox 360 program", &["xbox360"]),
    (0x00, b"XEX2", "Xbox 360 program", &["xbox360"]),
    (0x00, b"XBEH", "Xbox program", &["xbox"]),
    (0x00, b"NES\x1A", "NES game", &["nes"]),
    (0x00, b"UNIF", "NES game", &["nes"]),
    (0x00, b"FDS\x1A", "Famicom Disk System disk", &["fds"]),
    (0x00, b"\x01*NINTENDO-HVC*", "Famicom Disk System disk", &["fds"]),
    (0x00, b"\x80\x37\x12\x40", "Nintendo 64 game", &["n64"]),
    (0x00, b"\x37\x80\x40\x12", "Nintendo 64 game", &["n64"]),
    (0x00, b"\x40\x12\x37\x80", "Nintendo 64 game", &["n64"]),
    (0x00, b"LYNX", "Atari Lynx game", &["atarilynx"]),
    (0x00, b"CART", "Atari 8-bit cartridge", &["atari800", "atari5200"]),
    (0x00, b"NEO\x01", "Neo Geo game", &["neogeo"]),
    (0x00, b"ECM\0", "packed disc track", &[]),
    (0x01, b"ATARI7800", "Atari 7800 game", &["atari7800"]),
    (0x10, b"NRO0", "Switch homebrew", &["switch"]),
    (0x100, b"NCSD", "3DS game", &["n3ds"]),
    (0x100, b"NCCH", "3DS game", &["n3ds"]),
    (0x100, b"HEAD", "Switch game card", &["switch"]),
    (0x1100, b"HEAD", "Switch game card", &["switch"]),
];

/// `None` when the bytes say nothing. `name` is only used where the type decides how to read.
pub fn sniff(source: &mut dyn Source, size: u64, name: &str) -> Option<Content> {
    let head = read_at(source, 0, 0x10200);
    if head.starts_with(b"MComprHD") {
        return Some(of_chd(source));
    }
    special(source, &head, size)
        .or_else(|| disc::sniff(source, 0))
        .or_else(|| fixed(&head))
        .or_else(|| cartridge(&head, size, name))
}

fn fixed(head: &[u8]) -> Option<Content> {
    let (_, _, format, systems) = MAGIC
        .iter()
        .find(|(at, magic, ..)| head.get(*at..).is_some_and(|rest| rest.starts_with(magic)))?;
    Some(Content { sure: systems.len() == 1, ..Content::maybe(format, systems) })
}

/// Formats that keep an id, or that need more than one look.
fn special(source: &mut dyn Source, head: &[u8], size: u64) -> Option<Content> {
    let magic = head.get(..4)?;
    match magic {
        b"\0PBP" => Some(pbp(source, head)),
        b"CISO" => {
            // One name for two formats. The map of the Nintendo one holds only 0 and 1.
            let block = u32::from_le_bytes(array(head, 4)?);
            let nintendo = block >= 0x8000 && block.is_power_of_two();
            match nintendo {
                true => disc::nintendo(&read_at(source, 0x8000, 0x20)),
                false => Some(Content::maybe("compressed disc", &["psp", "ps2"])),
            }
        }
        b"RVZ\x01" | b"WIA\x01" => Some(
            disc::nintendo(head.get(0x58..)?).unwrap_or(Content::maybe("RVZ disc", &["gc", "wii"])),
        ),
        b"WBFS" => {
            let sector = 1u64.checked_shl(u32::from(*head.get(8)?))?;
            let serial =
                disc::nintendo(&read_at(source, sector, 0x20)).and_then(|disc| disc.serial);
            Some(Content::sure("Wii disc", &["wii"]).serial(serial))
        }
        b"CON " | b"LIVE" | b"PIRS" if size > 0xA000 => {
            let title = array(head, 0x360).map(|id| format!("{:08X}", u32::from_be_bytes(id)));
            Some(Content::sure("Xbox 360 package", &["xbox360"]).serial(title))
        }
        b"\x7FPKG" => {
            let serial = text(head, 0x37, 9);
            let systems: &[_] = match package_kind(source, head) {
                Some(0x05) => &["ps3"],
                Some(0x15) => &["psvita"],
                _ => &["ps3", "psvita", "psp"],
            };
            let content = Content::maybe("PlayStation package", systems).serial(serial);
            Some(Content { sure: systems.len() == 1, ..content })
        }
        b"\x7FCNT" => {
            Some(Content::sure("PlayStation 4 package", &["ps4"]).serial(text(head, 0x47, 9)))
        }
        // The certificate size keeps ordinary text apart, which may start with two spaces.
        b"\x20\x20\0\0" if array(head, 8) == Some([0, 0x0A, 0, 0]) => {
            Some(Content::sure("3DS installer", &["n3ds"]))
        }
        _ => None,
    }
}

/// Content type of a PS3, PSP or Vita package, from its second block of information.
fn package_kind(source: &mut dyn Source, head: &[u8]) -> Option<u32> {
    let mut at = u64::from(u32::from_be_bytes(array(head, 0x08)?));
    let count = u32::from_be_bytes(array(head, 0x0C)?).min(32);
    for _ in 0..count {
        let block = read_at(source, at, 12);
        let kind = u32::from_be_bytes(array(&block, 0)?);
        let size = u32::from_be_bytes(array(&block, 4)?);
        if kind == 2 {
            return array(&block, 8).map(u32::from_be_bytes);
        }
        at += 8 + u64::from(size);
    }
    None
}

/// One type for PSP programs and for PlayStation games sold for the PSP.
fn pbp(source: &mut dyn Source, head: &[u8]) -> Content {
    let offset = |at| array(head, at).map(|bytes| u64::from(u32::from_le_bytes(bytes)));
    let data = offset(0x24).map(|at| read_at(source, at, 0x420)).unwrap_or_default();
    if data.starts_with(b"PSISOIMG0000") {
        let serial = text(&data, 0x400, 16).map(|serial| disc::playstation_serial(&serial));
        return Content::sure("PlayStation game for PSP", &["psx"]).serial(serial);
    }
    if data.starts_with(b"PSTITLEIMG000000") {
        return Content::sure("PlayStation game for PSP", &["psx"]);
    }
    let sfo = offset(0x08).map(|at| read_at(source, at, sfo::MAX_SIZE)).unwrap_or_default();
    Content::sure("PSP program", &["psp"]).serial(sfo::value(&sfo, "DISC_ID"))
}

fn of_chd(source: &mut dyn Source) -> Content {
    let header = match chd::read(source) {
        Ok(header) => header,
        Err(error) => {
            let problem = Some(("broken-chd", error.to_string()));
            return Content { problem, ..Content::maybe("CHD", &[]) };
        }
    };
    let (format, systems): (_, &[_]) = match header.media {
        chd::Media::Cd => (
            "CD in a CHD",
            &[
                "psx",
                "saturn",
                "segacd",
                "pcenginecd",
                "ps2",
                "neogeocd",
                "3do",
                "amigacd32",
                "pcfx",
            ],
        ),
        chd::Media::GdRom => ("GD-ROM in a CHD", &["dreamcast", "naomi"]),
        chd::Media::Dvd => ("DVD in a CHD", &["ps2", "psp"]),
        chd::Media::HardDisk | chd::Media::LaserDisc => ("arcade disk in a CHD", &["arcade"]),
        chd::Media::Unknown => ("CHD", &[]),
    };
    let problem = if header.parent.is_some() {
        Some(("chd-needs-parent", "This CHD only works together with another CHD.".to_string()))
    } else if header.version < 5 {
        let text = format!(
            "This CHD has the old version {}, which some emulators refuse.",
            header.version
        );
        Some(("old-chd", text))
    } else {
        None
    };
    Content { problem, ..Content::maybe(format, systems) }
}

/// ROMs without a magic number, whose headers can be checked.
fn cartridge(head: &[u8], size: u64, name: &str) -> Option<Content> {
    mega_drive(head, size)
        .or_else(|| master_system(head))
        .or_else(|| game_boy_advance(head))
        .or_else(|| game_boy(head, size))
        .or_else(|| super_nintendo(head, size))
        .or_else(|| (extension(name) == "wua").then(|| Content::sure("Wii U archive", &["wiiu"])))
}

fn mega_drive(head: &[u8], size: u64) -> Option<Content> {
    if crate::hash::is_interleaved(head, size) {
        return Some(Content::sure("Mega Drive game", &["megadrive"]));
    }
    let console = text(head, 0x100, 16)?;
    let system = match console.as_str() {
        name if !name.starts_with("SEGA") => return None,
        name if name.contains("32X") => "sega32x",
        name if name.contains("PICO") => "segapico",
        _ => "megadrive",
    };
    Some(Content::sure("Mega Drive game", &[system]).serial(text(head, 0x180, 14)))
}

fn master_system(head: &[u8]) -> Option<Content> {
    let at = [0x7FF0, 0x3FF0, 0x1FF0]
        .into_iter()
        .find(|&at| head.get(at..).is_some_and(|rest| rest.starts_with(b"TMR SEGA")))?;
    // The upper half of the last byte is the region: 3 and 4 Master System, 5 to 7 Game Gear.
    Some(match head.get(at + 0x0F)? >> 4 {
        5..=7 => Content::sure("Game Gear game", &["gamegear"]),
        _ => Content::sure("Master System game", &["mastersystem"]),
    })
}

fn game_boy_advance(head: &[u8]) -> Option<Content> {
    let header = head.get(0xA0..0xBE)?;
    let sum =
        header[..0x1D].iter().fold(0u8, |sum, &byte| sum.wrapping_sub(byte)).wrapping_sub(0x19);
    let fits = header[0x12] == 0x96 && header[0x1D] == sum;
    fits.then(|| Content::sure("Game Boy Advance game", &["gba"]).serial(text(head, 0xAC, 4)))
}

fn game_boy(head: &[u8], size: u64) -> Option<Content> {
    let header = head.get(0x134..0x14E)?;
    let sum = header[..0x19].iter().fold(0u8, |sum, &byte| sum.wrapping_sub(byte).wrapping_sub(1));
    let title = header[..11].iter().all(|&byte| byte == 0 || (0x20..0x7F).contains(&byte));
    if header[0x19] != sum || !title || size < 0x8000 || !size.is_multiple_of(0x4000) {
        return None;
    }
    // Only the byte tells the two apart, file types are often wrong.
    Some(match header[0x0F] {
        0x80 | 0xC0 => Content::sure("Game Boy Color game", &["gbc"]),
        _ => Content::sure("Game Boy game", &["gb", "sgb"]),
    })
}

fn super_nintendo(head: &[u8], size: u64) -> Option<Content> {
    let copier = if size % 0x2000 == 512 { 512 } else { 0 };
    let header = |base: usize| {
        let header = head.get(base + copier..base + copier + 0x30)?;
        let complement = u16::from_le_bytes([header[0x2C], header[0x2D]]);
        let checksum = u16::from_le_bytes([header[0x2E], header[0x2F]]);
        let title = header[0x10..0x25].iter().all(|&byte| byte >= 0x20);
        (checksum ^ complement == 0xFFFF && title && header[0x25] & 0xE0 == 0x20).then_some(())
    };
    header(0x7FB0).or_else(|| header(0xFFB0))?;
    Some(Content::sure("Super Nintendo game", &["snes", "satellaview", "sufami"]))
}

/// Up to `len` bytes. A shorter result means the end of the file or a read error.
pub(crate) fn read_at(source: &mut dyn Source, at: u64, len: usize) -> Vec<u8> {
    let mut data = Vec::new();
    if source.seek(SeekFrom::Start(at)).is_ok() {
        let _ = source.take(len as u64).read_to_end(&mut data);
    }
    data
}

pub(crate) fn array<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at + N)?.try_into().ok()
}

/// Printable text up to the first other byte, without spaces around it.
pub(super) fn text(data: &[u8], at: usize, len: usize) -> Option<String> {
    let field = data.get(at..at + len)?;
    let end = field.iter().position(|byte| !(0x20..0x7F).contains(byte)).unwrap_or(len);
    let text = std::str::from_utf8(&field[..end]).ok()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}
