//! CD images. Every builder returns a cooked image (2048 bytes a sector).
//! `raw` turns it into the 2352-byte layout of a `.bin` track.

use crate::{bytes, put};

const SECTOR: usize = 2048;

/// Wraps a cooked image in raw sectors. Mode 1 holds data at byte 16, mode 2
/// (form 1) at byte 24. Error correction is left zero.
pub fn raw(cooked: &[u8], mode: u8) -> Vec<u8> {
    let bcd = |n: usize| (n / 10 * 16 + n % 10) as u8;
    let mut out = Vec::new();
    for (lba, data) in cooked.chunks(SECTOR).enumerate() {
        let mut sector = [0u8; 2352];
        put(&mut sector, 1, &[0xFF; 10]);
        let frame = lba + 150;
        let address = [bcd(frame / 75 / 60), bcd(frame / 75 % 60), bcd(frame % 75)];
        put(&mut sector, 12, &address);
        sector[15] = mode;
        let start = if mode == 2 {
            // Sub-header, stored twice: data, form 1.
            put(&mut sector, 16, &[0, 0, 8, 0, 0, 0, 8, 0]);
            24
        } else {
            16
        };
        put(&mut sector, start, data);
        out.extend(sector);
    }
    out
}

/// A number stored little endian then big endian, as ISO 9660 does.
fn both(value: u32) -> [u8; 8] {
    let mut out = [0; 8];
    put(&mut out, 0, &value.to_le_bytes());
    put(&mut out, 4, &value.to_be_bytes());
    out
}

fn record(name: &[u8], sector: u32, size: u32, flags: u8) -> Vec<u8> {
    let mut entry = vec![0; (33 + name.len()).next_multiple_of(2)];
    entry[0] = entry.len() as u8;
    put(&mut entry, 2, &both(sector));
    put(&mut entry, 10, &both(size));
    entry[25] = flags;
    put(&mut entry, 28, &[1, 0, 0, 1]);
    entry[32] = name.len() as u8;
    put(&mut entry, 33, name);
    entry
}

/// An ISO 9660 volume: PVD in sector 16 and a root folder with `files`.
/// The root folder is one sector, so keep it to a handful of files.
pub fn iso9660(system_id: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    const ROOT: u32 = 18;
    let folder = |name: u8| record(&[name], ROOT, SECTOR as u32, 2);
    let mut root = [folder(0), folder(1)].concat();
    let mut content = Vec::new();
    let mut next = ROOT + 1;
    for (name, data) in files {
        let name = format!("{name};1");
        root.extend(record(name.as_bytes(), next, data.len() as u32, 0));
        let sectors = data.len().div_ceil(SECTOR);
        content.extend_from_slice(data);
        content.resize(content.len().next_multiple_of(SECTOR), 0);
        next += sectors as u32;
    }
    assert!(root.len() <= SECTOR, "too many files for a fixture disc");

    let mut image = vec![0; next as usize * SECTOR];
    let pvd = &mut image[16 * SECTOR..17 * SECTOR];
    put(pvd, 0, b"\x01CD001\x01");
    put(pvd, 8, &[b' '; 64]);
    put(pvd, 8, system_id.as_bytes());
    put(pvd, 40, b"ORBIT");
    put(pvd, 80, &both(next));
    // Block size.
    put(pvd, 128, &[0, 8, 8, 0]);
    put(pvd, 156, &folder(0));
    put(&mut image, 17 * SECTOR, b"\xFFCD001\x01");
    put(&mut image, ROOT as usize * SECTOR, &root);
    put(&mut image, (ROOT as usize + 1) * SECTOR, &content);
    image
}

/// PlayStation data track. `serial` is written as on disc, such as `ABCD_123.45`.
pub fn ps1(seed: u64, serial: &str) -> Vec<u8> {
    let cnf = format!("BOOT = cdrom:\\{serial};1\r\n");
    let program = bytes(seed, 3 * SECTOR);
    let mut image = iso9660("PLAYSTATION", &[("SYSTEM.CNF", cnf.as_bytes()), (serial, &program)]);
    // The licence text in sector 4 gives the region.
    put(&mut image, 4 * SECTOR, b"Sony Computer Entertainment Amer");
    image
}

fn sega(seed: u64, header: &[(usize, &str)]) -> Vec<u8> {
    let mut image = iso9660("SEGA", &[("0.BIN", &bytes(seed, SECTOR))]);
    put(&mut image, 0, &[b' '; 512]);
    for (offset, text) in header {
        put(&mut image, *offset, text.as_bytes());
    }
    image
}

/// Saturn, product number `T-00000`.
pub fn saturn(seed: u64) -> Vec<u8> {
    sega(
        seed,
        &[
            (0x00, "SEGA SEGASATURN "),
            (0x10, "SEGA TP T-000"),
            (0x20, "T-00000"),
            (0x2A, "V1.000"),
            (0x30, "19990101"),
            (0x38, "CD-1/1"),
            (0x40, "JTUE"),
            (0x60, "ORBIT"),
        ],
    )
}

/// Dreamcast, product number `T-00000`. In a GDI set this is track 3.
pub fn dreamcast(seed: u64) -> Vec<u8> {
    sega(
        seed,
        &[
            (0x00, "SEGA SEGAKATANA "),
            (0x10, "SEGA ENTERPRISES"),
            (0x25, "GD-ROM1/1"),
            (0x30, "JUE"),
            (0x40, "T-00000"),
            (0x4A, "V1.000"),
            (0x50, "19990101"),
            (0x80, "ORBIT"),
        ],
    )
}

/// Sega CD, serial `GM T-00000-00`.
pub fn sega_cd(seed: u64) -> Vec<u8> {
    sega(
        seed,
        &[
            (0x00, "SEGADISCSYSTEM  "),
            (0x100, "SEGA MEGA DRIVE "),
            (0x120, "ORBIT"),
            (0x150, "ORBIT"),
            (0x180, "GM T-00000-00"),
        ],
    )
}

/// A CHD v5 header and one metadata entry, without any hunks. `tag` gives the
/// media kind (`CHT2` CD, `CHGD` GD-ROM, `DVD `). A `parent` digest marks a
/// delta CHD. The combined SHA-1 at 0x54 is `bytes(seed, 20)`.
pub fn chd(seed: u64, tag: &[u8; 4], parent: Option<[u8; 20]>) -> Vec<u8> {
    let mut chd = vec![0; 0x7C];
    put(&mut chd, 0, b"MComprHD");
    put(&mut chd, 0x08, &0x7Cu32.to_be_bytes());
    put(&mut chd, 0x0C, &5u32.to_be_bytes());
    put(&mut chd, 0x20, &(8 * 2448u64).to_be_bytes());
    put(&mut chd, 0x30, &0x7Cu64.to_be_bytes());
    put(&mut chd, 0x38, &(8 * 2448u32).to_be_bytes());
    put(&mut chd, 0x3C, &2448u32.to_be_bytes());
    put(&mut chd, 0x40, &bytes(!seed, 20));
    put(&mut chd, 0x54, &bytes(seed, 20));
    put(&mut chd, 0x68, &parent.unwrap_or_default());
    // Metadata entry: tag, flags and 24-bit length, next entry, text.
    let text = b"TRACK:1\0";
    chd.extend(tag);
    chd.extend((0x0100_0000 | text.len() as u32).to_be_bytes());
    chd.extend(0u64.to_be_bytes());
    chd.extend(text);
    chd
}
