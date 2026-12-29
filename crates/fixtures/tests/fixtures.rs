use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use fixtures::{Diff, Snapshot, alternate_cover, bytes, cover, disc, layout_a, layout_b, rom};
use sha2::{Digest, Sha256};

fn read(root: &Path, path: &str) -> Vec<u8> {
    fs::read(root.join(path)).unwrap()
}

fn digest(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn both_layouts_hold_the_same_tracks_and_covers() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    layout_a(a.path());
    layout_b(b.path());
    for file in [
        "Voyage.m3u",
        "D1/Day.cue",
        "D1/Day data.bin",
        "D1/Day audio.bin",
        "D2/Night.cue",
        "D2/Night.bin",
    ] {
        assert_eq!(
            read(a.path(), &format!("ROMs/psx/Sea/{file}")),
            read(b.path(), &format!("Shelf/{file}")),
            "{file}"
        );
    }
    let primary = "ES-DE/downloaded_media/psx/covers/Sea/Voyage.png";
    assert_eq!(read(a.path(), primary), read(b.path(), "Prints/Voyage.png"));
    assert_eq!(read(a.path(), "Alternates/Sea/Voyage.png"), read(b.path(), "Spare/Voyage.png"));
    assert_ne!(cover(), alternate_cover());
    let xml = read(a.path(), "ES-DE/gamelists/psx/gamelist.xml");
    let xml = String::from_utf8(xml).unwrap();
    assert!(xml.contains("Voyage &amp; Tide") && xml.contains("<x-fixture>"));
}

/// The digests are written down here, so a run on any system proves that it
/// makes the same bytes as every other.
#[test]
fn the_same_seed_gives_the_same_digests_everywhere() {
    assert_eq!(bytes(7, 100), bytes(7, 100));
    assert_ne!(bytes(7, 100), bytes(8, 100));

    let mut all = Vec::new();
    for _ in 0..2 {
        let root = tempfile::tempdir().unwrap();
        layout_a(&root.path().join("a"));
        layout_b(&root.path().join("b"));
        let mut hash = Sha256::new();
        for file in [
            "a/ROMs/psx/Sea/D1/Day data.bin",
            "a/ROMs/psx/Sea/D1/Day audio.bin",
            "a/ROMs/psx/Sea/D2/Night.bin",
            "a/ES-DE/gamelists/psx/gamelist.xml",
            "b/Prints/Voyage.png",
            "b/Spare/Voyage.png",
        ] {
            hash.update(read(root.path(), file));
        }
        hash.update(fixtures::jpeg(8, 8, [1, 2, 3]));
        hash.update(fixtures::zip(&[("a.nes", &rom::nes(1))]));
        hash.update(rom::snes(1, true));
        hash.update(disc::chd(1, b"CHT2", None));
        all.push(digest(&hash.finalize()));
    }
    assert_eq!(all[0], all[1]);
    assert_eq!(all[0], "a28c1e2a12f27dfebe8e721bef0d3700337fc2c553c1c388478b762e2ef657b2");
}

#[test]
fn headers_sit_where_the_magic_table_says() {
    assert_eq!(&rom::nes(1)[..4], b"NES\x1A");
    let copied = rom::snes(1, true);
    assert_eq!(copied.len() % 0x8000, 512);
    let snes = rom::snes(1, false);
    assert_eq!(&copied[512..], snes);
    let pair = |at: usize| u16::from_le_bytes([snes[at], snes[at + 1]]);
    assert_eq!(pair(0x7FDC) ^ pair(0x7FDE), 0xFFFF);
    assert_eq!((rom::gb(1)[0x143], rom::gbc(1)[0x143]), (0, 0xC0));
    assert_eq!(rom::gba(1)[0xB2], 0x96);
    assert_eq!(&rom::mega_drive(1)[0x100..0x104], b"SEGA");
    let n64 = |order| rom::n64(1, order)[..4].to_vec();
    assert_eq!(n64(rom::N64Order::Big), [0x80, 0x37, 0x12, 0x40]);
    assert_eq!(n64(rom::N64Order::Swapped), [0x37, 0x80, 0x40, 0x12]);
    assert_eq!(n64(rom::N64Order::Little), [0x40, 0x12, 0x37, 0x80]);
    assert_eq!(&rom::gamecube(1)[0x1C..0x20], [0xC2, 0x33, 0x9F, 0x3D]);
    assert_eq!(&rom::wii(1)[0x18..0x1C], [0x5D, 0x1C, 0x9E, 0xA3]);

    let ps1 = disc::ps1(1, "ABCD_123.45");
    assert_eq!(&ps1[0x8001..0x8006], b"CD001");
    let raw = disc::raw(&ps1, 2);
    assert_eq!(raw.len() % 2352, 0);
    assert_eq!(raw[..12], [0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0]);
    assert_eq!(&raw[0x9319..0x931E], b"CD001");
    for (image, magic) in [
        (disc::saturn(1), b"SEGA SEGASATURN "),
        (disc::dreamcast(1), b"SEGA SEGAKATANA "),
        (disc::sega_cd(1), b"SEGADISCSYSTEM  "),
    ] {
        assert_eq!(&image[..16], magic);
        assert_eq!(&disc::raw(&image, 1)[16..32], magic);
    }
    let chd = disc::chd(1, b"CHT2", None);
    assert_eq!(&chd[..16], b"MComprHD\0\0\0\x7C\0\0\0\x05");
    assert_eq!(chd[0x54..0x68], bytes(1, 20));
}

#[test]
fn images_and_zips_are_real() {
    for data in [fixtures::png(4, 6, [9, 8, 7]), fixtures::jpeg(4, 6, [9, 8, 7])] {
        let image = image::load_from_memory(&data).unwrap();
        assert_eq!((image.width(), image.height()), (4, 6));
    }
    let data = fixtures::zip(&[("one.bin", b"abc"), ("in/two.bin", b"")]);
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
    assert_eq!(archive.len(), 2);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("one.bin").unwrap(), &mut text).unwrap();
    assert_eq!(text, "abc");
}

#[test]
fn a_snapshot_reports_every_kind_of_change() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    fixtures::tree(path, &[("keep", b"k"), ("edit", b"abc"), ("in/touch", b"t"), ("gone", b"g")]);
    let before = Snapshot::take(path);
    assert!(before.diff(&Snapshot::take(path)).is_empty());

    // One changed byte with the old time put back, so only the content differs.
    let time = fs::metadata(path.join("edit")).unwrap().modified().unwrap();
    fs::write(path.join("edit"), b"abd").unwrap();
    set_time(&path.join("edit"), time);
    set_time(&path.join("in/touch"), SystemTime::UNIX_EPOCH + Duration::from_secs(1));
    fs::remove_file(path.join("gone")).unwrap();
    fixtures::write(path, "new/file", b"n");

    let expected = Diff {
        added: vec!["new/".into(), "new/file".into()],
        removed: vec!["gone".into()],
        changed: vec!["edit".into()],
        touched: vec!["in/touch".into()],
    };
    assert_eq!(before.diff(&Snapshot::take(path)), expected);
}

fn set_time(path: &Path, time: SystemTime) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}
