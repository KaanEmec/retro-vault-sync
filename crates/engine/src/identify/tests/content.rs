//! One file at a time: what the bytes say.

use crate::identify::content::{Content, sniff};
use fixtures::rom::{self, N64Order};
use fixtures::{bytes, disc};
use std::io::Cursor;

fn read(name: &str, data: &[u8]) -> Content {
    sniff(&mut Cursor::new(data), data.len() as u64, name).unwrap_or_default()
}

/// Consoles and id found under a name that gives nothing away.
fn seen(data: &[u8]) -> (Vec<&'static str>, Option<String>) {
    let content = read("x", data);
    let systems = if content.sure { vec![content.systems[0]] } else { content.systems };
    (systems, content.serial)
}

fn put(data: &mut Vec<u8>, at: usize, value: &[u8]) {
    data.resize(data.len().max(at + value.len()), 0);
    data[at..at + value.len()].copy_from_slice(value);
}

/// A file with the given bytes at the given places.
fn file(size: usize, parts: &[(usize, &[u8])]) -> Vec<u8> {
    let mut data = vec![0; size];
    parts.iter().for_each(|(at, value)| put(&mut data, *at, value));
    data
}

pub(super) fn sfo(entries: &[(&str, &str)]) -> Vec<u8> {
    let (mut table, mut keys, mut values) = (Vec::new(), Vec::new(), Vec::new());
    for (key, value) in entries {
        let len = value.len() as u32 + 1;
        table.extend((keys.len() as u16).to_le_bytes());
        table.extend(0x0204u16.to_le_bytes());
        table.extend([len, len, values.len() as u32].map(u32::to_le_bytes).concat());
        keys.extend([key.as_bytes(), b"\0"].concat());
        values.extend([value.as_bytes(), b"\0"].concat());
    }
    let keys_at = 0x14 + table.len();
    let numbers =
        [0x0101, keys_at, keys_at + keys.len(), entries.len()].map(|n| (n as u32).to_le_bytes());
    [b"\0PSF".to_vec(), numbers.concat(), table, keys, values].concat()
}

#[test]
fn cartridges_are_known_by_their_header() {
    let id = |id: &str| Some(id.to_string());
    assert_eq!(seen(&rom::nes(1)), (vec!["nes"], None));
    assert_eq!(seen(&rom::snes(1, false)), (vec!["snes"], None));
    assert_eq!(seen(&rom::snes(1, true)), (vec!["snes"], None));
    assert_eq!(seen(&rom::gb(1)), (vec!["gb"], None));
    assert_eq!(seen(&rom::gbc(1)), (vec!["gbc"], None));
    assert_eq!(seen(&rom::gba(1)), (vec!["gba"], id("AORE")));
    assert_eq!(seen(&rom::mega_drive(1)), (vec!["megadrive"], id("GM 00000000-00")));
    for order in [N64Order::Big, N64Order::Swapped, N64Order::Little] {
        assert_eq!(seen(&rom::n64(1, order)), (vec!["n64"], None));
    }
    assert_eq!(seen(&file(4096, &[(0x100, b"SEGA 32X U      ")])).0, ["sega32x"]);
    assert_eq!(seen(&file(4096, &[(0x100, b"SEGA PICO       ")])).0, ["segapico"]);
    assert_eq!(
        seen(&file(0x8000, &[(0x7FF0, b"TMR SEGA"), (0x7FFF, &[0x4C])])).0,
        ["mastersystem"]
    );
    assert_eq!(seen(&file(0x8000, &[(0x7FF0, b"TMR SEGA"), (0x7FFF, &[0x6C])])).0, ["gamegear"]);
}

#[test]
fn noise_zeros_and_short_files_say_nothing() {
    for data in [bytes(1, 0x8000), vec![0; 0x8000], vec![0xFF; 0x20000], Vec::new(), b"CI".to_vec()]
    {
        assert_eq!(read("Orbit.bin", &data), Content::default());
    }
}

#[test]
fn discs_are_known_in_cooked_and_raw_images() {
    let discs: &[(Vec<u8>, &str, &str)] = &[
        (disc::ps1(1, "ABCD_123.45"), "psx", "ABCD-12345"),
        (
            disc::iso9660("X", &[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\ABCD_123.45;1\r\n")]),
            "ps2",
            "ABCD-12345",
        ),
        (disc::iso9660("X", &[("system.cnf", b"boot=cdrom:ABCD_123.45;1")]), "psx", "ABCD-12345"),
        (
            disc::iso9660("PSP GAME", &[("UMD_DATA.BIN", b"ABCD-12345|00|0001|G")]),
            "psp",
            "ABCD-12345",
        ),
        (disc::saturn(1), "saturn", "T-00000"),
        (disc::dreamcast(1), "dreamcast", "T-00000"),
        (disc::sega_cd(1), "segacd", "GM T-00000-00"),
    ];
    for (image, system, serial) in discs {
        let expected = (vec![*system], Some(serial.to_string()));
        assert_eq!(seen(image), expected);
        assert_eq!(seen(&disc::raw(image, 1)), expected);
        assert_eq!(seen(&disc::raw(image, 2)), expected);
    }
    let ps3 = disc::iso9660("X", &[("PS3_DISC.SFB", b"x")]);
    assert_eq!(seen(&ps3).0, ["ps3"]);
    let no_serial = disc::iso9660("X", &[("PSX.EXE", b"x")]);
    assert_eq!(seen(&no_serial), (vec!["psx"], None));
}

#[test]
fn an_unknown_disc_names_no_console() {
    let content = read("x.iso", &disc::iso9660("X", &[("README.TXT", b"x")]));
    assert_eq!((content.format, content.sure), ("CD or DVD", false));
    assert!(content.systems.is_empty());
}

#[test]
fn gamecube_and_wii_ids_are_found_in_every_container() {
    let gc = rom::gamecube(1);
    let wii = rom::wii(1);
    let id = |id: &str| Some(id.to_string());
    assert_eq!(seen(&gc), (vec!["gc"], id("GORE01")));
    assert_eq!(seen(&wii), (vec!["wii"], id("RORE01")));
    let rvz = file(0x200, &[(0, b"RVZ\x01"), (0x58, &gc[..0x80])]);
    assert_eq!(seen(&rvz), (vec!["gc"], id("GORE01")));
    let wbfs = file(0x400, &[(0, b"WBFS"), (8, &[9]), (0x200, &wii[..0x80])]);
    assert_eq!(seen(&wbfs), (vec!["wii"], id("RORE01")));
    let block = 0x0020_0000u32.to_le_bytes();
    let ciso = file(0x9000, &[(0, b"CISO"), (4, &block), (8, &[1]), (0x8000, &gc[..0x80])]);
    assert_eq!(seen(&ciso), (vec!["gc"], id("GORE01")));
}

#[test]
fn the_two_meanings_of_ciso_are_kept_apart() {
    let mut cso =
        file(0x100, &[(0, b"CISO"), (8, &(1u64 << 30).to_le_bytes()), (0x10, &[0, 8, 0, 0])]);
    assert_eq!(seen(&cso).0, ["psp", "ps2"]);
    cso[4] = 0x18;
    assert_eq!(seen(&cso).0, ["psp", "ps2"]);
}

#[test]
fn a_pbp_is_a_playstation_or_a_psp_game() {
    let details = sfo(&[("CATEGORY", "MG"), ("DISC_ID", "ABCD12345")]);
    let data_at = (0x28 + details.len()) as u32;
    let pbp = |data: &[u8]| {
        let offsets: [(usize, &[u8]); 3] =
            [(0, b"\0PBP"), (0x08, &0x28u32.to_le_bytes()), (0x24, &data_at.to_le_bytes())];
        let mut pbp = file(0x28, &offsets);
        pbp.extend(&details);
        pbp.extend(data);
        pbp
    };
    let one_disc = file(0x420, &[(0, b"PSISOIMG0000"), (0x400, b"_ABCD_12345")]);
    assert_eq!(seen(&pbp(&one_disc)), (vec!["psx"], Some("ABCD-12345".into())));
    assert_eq!(seen(&pbp(b"PSTITLEIMG000000")).0, ["psx"]);
    assert_eq!(seen(&pbp(b"homebrew")), (vec!["psp"], Some("ABCD12345".into())));
}

#[test]
fn packages_and_programs_of_newer_consoles_are_known() {
    let magic: &[(usize, &[u8], &str)] = &[
        (0, b"XBEH", "xbox"),
        (0, b"XEX2", "xbox360"),
        (0, b"WUP-P-ABCD", "wiiu"),
        (0, b"PFS0", "switch"),
        (0x100, b"HEAD", "switch"),
        (0x10, b"NRO0", "switch"),
        (0x100, b"NCSD", "n3ds"),
        (0x100, b"NCCH", "n3ds"),
        (0, b"\x20\x20\0\0\0\0\0\0\0\x0A\0\0", "n3ds"),
    ];
    for (at, magic, system) in magic {
        assert_eq!(seen(&file(0x2000, &[(*at, magic)])).0, [*system]);
    }
    let live = file(0xB000, &[(0, b"LIVE"), (0x360, &[0x12, 0x34, 0xAB, 0xCD])]);
    assert_eq!(seen(&live), (vec!["xbox360"], Some("1234ABCD".into())));

    let content_id: (usize, &[u8]) = (0x30, b"UP0001-ABCD12345_00-0000000000000000");
    let blocks = [1u32, 4, 0, 2, 4, 0x15].map(u32::to_be_bytes).concat();
    let numbers = [0x100u32, 2].map(u32::to_be_bytes).concat();
    let vita = file(0x400, &[(0, b"\x7FPKG"), (8, &numbers), content_id, (0x100, &blocks)]);
    assert_eq!(seen(&vita), (vec!["psvita"], Some("ABCD12345".into())));
    let plain = file(0x400, &[(0, b"\x7FPKG"), content_id]);
    assert_eq!(seen(&plain), (vec!["ps3", "psvita", "psp"], Some("ABCD12345".into())));
}

#[test]
fn xbox_discs_are_told_apart_by_their_program() {
    for (start, program, system) in
        [(0, b"default.xbe", "xbox"), (0xFB20, b"Default.xex", "xbox360")]
    {
        let numbers = [33u32, 2048].map(u32::to_le_bytes).concat();
        let magic = start + 0x10000;
        let image = file(
            start + 0x11000,
            &[
                (magic, b"MICROSOFT*XBOX*MEDIA"),
                (magic + 0x14, &numbers),
                (start + 33 * 2048 + 14, program),
            ],
        );
        assert_eq!(seen(&image).0, [system]);
    }
}

#[test]
fn a_chd_gives_its_medium_and_reports_what_is_wrong_with_it() {
    let cd = read("x.chd", &disc::chd(1, b"CHT2", None));
    assert!(!cd.sure && cd.systems.contains(&"psx") && cd.problem.is_none());
    assert_eq!(read("x", &disc::chd(1, b"CHGD", None)).systems, ["dreamcast", "naomi"]);

    let problem = |data: &[u8]| read("x.chd", data).problem.map(|(code, _)| code);
    let whole = disc::chd(1, b"CHT2", None);
    assert_eq!(problem(&whole[..60]), Some("broken-chd"));
    assert_eq!(problem(&disc::chd(1, b"CHT2", Some([7; 20]))), Some("chd-needs-parent"));
    let old = |version: u8| file(0x100, &[(0, b"MComprHD"), (0x0F, &[version])]);
    assert_eq!(problem(&old(4)), Some("old-chd"));
    assert_eq!(problem(&old(3)), Some("broken-chd"));
}

#[test]
fn damaged_headers_are_not_followed() {
    // Every offset and size points far outside the file.
    for magic in
        [&b"\0PBP"[..], b"\x7FPKG", b"WBFS", b"RVZ\x01", b"CISO", b"MComprHD\0\0\0\0\0\0\0\x05"]
    {
        let mut data = vec![0xFF; 0x300];
        data[..magic.len()].copy_from_slice(magic);
        read("x", &data);
    }
    let mut disc = disc::iso9660("X", &[("SYSTEM.CNF", b"BOOT=x")]);
    disc[16 * 2048 + 156 + 2..][..24].fill(0xFF);
    read("x", &disc);
    let mut details = sfo(&[("DISC_ID", "ABCD12345")]);
    details[8..].fill(0xFF);
    assert_eq!(crate::identify::sfo::value(&details, "DISC_ID"), None);
}
