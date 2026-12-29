use super::*;

fn references(kind: Kind, text: &str) -> Vec<Reference> {
    parse(kind, "Voyage.x", text.as_bytes()).unwrap()
}

fn names(references: &[Reference]) -> Vec<&str> {
    references.iter().map(|r| r.name.as_str()).collect()
}

/// Puts `new/` before every name.
fn moved(kind: Kind, bytes: &[u8]) -> Vec<u8> {
    rewrite(kind, bytes, |r| Some(format!("new/{}", r.name))).unwrap()
}

const DAY_CUE: &str = "FILE \"Day data.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\n\
FILE \"Day audio.bin\" BINARY\r\n  TRACK 02 AUDIO\r\n    INDEX 00 00:00:00\r\n    INDEX 01 00:02:00\r\n";

#[test]
fn the_descriptor_kind_is_told_by_the_extension() {
    assert_eq!(kind_of("Voyage.M3U8"), Some(Kind::M3u));
    assert_eq!(kind_of("Voyage.cue"), Some(Kind::Cue));
    assert_eq!(kind_of("Voyage.bin"), None);
}

#[test]
fn a_playlist_gives_its_discs_in_order() {
    let found = references(Kind::M3u, "D1/Day.cue\nD2/Night.cue\n");
    assert_eq!(names(&found), ["D1/Day.cue", "D2/Night.cue"]);
    assert!(found.iter().all(|r| r.role == Role::Entry));
}

#[test]
fn comments_blank_lines_options_and_back_slashes_are_understood() {
    let text = "\u{feff}#EXTM3U\r\n#EXTINF:-1,One\r\n\r\n  D1\\Day.chd|Disk one \r\n#SAVEDISK:\r\nNight.chd";
    let found = references(Kind::M3u, text);
    assert_eq!(names(&found), ["D1\\Day.chd", "Night.chd"]);
    assert_eq!(found[0].path(), "D1/Day.chd");
    assert_eq!(found[0].label.as_deref(), Some("Disk one "));
    assert_eq!(
        moved(Kind::M3u, text.as_bytes()),
        "\u{feff}#EXTM3U\r\n#EXTINF:-1,One\r\n\r\n  new\\D1\\Day.chd|Disk one \r\n#SAVEDISK:\r\nnew/Night.chd"
            .as_bytes()
    );
}

#[test]
fn a_playlist_that_names_itself_is_only_read_once() {
    assert_eq!(names(&references(Kind::M3u, "Voyage.x\n")), ["Voyage.x"]);
}

#[test]
fn old_mac_line_ends_are_read_and_kept() {
    assert_eq!(moved(Kind::M3u, b"a.cue\rb.cue\r"), b"new/a.cue\rnew/b.cue\r");
}

#[test]
fn a_utf16_playlist_keeps_its_encoding() {
    let utf16 = |text: &str, unit: fn(u16) -> [u8; 2]| -> Vec<u8> {
        let bom = [0xfeff].into_iter();
        bom.chain(text.encode_utf16()).flat_map(unit).collect()
    };
    for unit in [u16::to_le_bytes as fn(u16) -> [u8; 2], u16::to_be_bytes] {
        let bytes = utf16("# \u{1f4bf}\r\n\u{c9}toile.cue\r\n", unit);
        let found = parse(Kind::M3u, "x.m3u", &bytes).unwrap();
        assert_eq!(names(&found), ["\u{c9}toile.cue"]);
        assert_eq!(moved(Kind::M3u, &bytes), utf16("# \u{1f4bf}\r\nnew/\u{c9}toile.cue\r\n", unit));
    }
}

#[test]
fn a_windows_1252_cue_keeps_every_other_byte() {
    let bytes = b"REM \xa9 \x92\r\nFILE \"\xc9toile\x92s.bin\" BINARY\r\n  TRACK 01 AUDIO\r\n";
    let found = parse(Kind::Cue, "x.cue", bytes).unwrap();
    assert_eq!(names(&found), ["\u{c9}toile\u{2019}s.bin"]);
    assert_eq!(
        moved(Kind::Cue, bytes),
        b"REM \xa9 \x92\r\nFILE \"new/\xc9toile\x92s.bin\" BINARY\r\n  TRACK 01 AUDIO\r\n"
    );
    let unwritable = rewrite(Kind::Cue, bytes, |_| Some("\u{661f}.bin".into()));
    assert_eq!(unwritable, Err(Error::Unwritable("\u{661f}.bin".into())));
}

#[test]
fn a_cue_gives_each_file_with_its_tracks_and_indexes() {
    let found = references(Kind::Cue, DAY_CUE);
    assert_eq!(names(&found), ["Day data.bin", "Day audio.bin"]);
    assert_eq!(found[0].tracks[0].mode, "MODE2/2352");
    assert_eq!(found[1].tracks[0].number, 2);
    assert_eq!(found[1].tracks[0].indexes, [(0, 0), (1, 150)]);
}

#[test]
fn several_tracks_can_share_one_file() {
    let text = "CATALOG 0000000000000\nfile game.bin binary\n track 01 mode1/2352\n  pregap 00:02:00\n  index 01 00:00:00\n track 02 audio\n  index 01 01:00:00\n";
    let found = references(Kind::Cue, text);
    assert_eq!(found[0].tracks.len(), 2);
    assert_eq!(found[0].tracks[1].indexes, [(1, 4500)]);
}

#[test]
fn bare_names_with_spaces_are_read_and_quoted_when_needed() {
    let bytes = b"FILE Day data.bin BINARY\nFILE night.bin\nCDTEXTFILE disc.cdt\n";
    let found = parse(Kind::Cue, "x.cue", bytes).unwrap();
    assert_eq!(names(&found), ["Day data.bin", "night.bin", "disc.cdt"]);
    assert_eq!(found[2].role, Role::CdText);
    let new =
        rewrite(Kind::Cue, bytes, |r| (r.name == "night.bin").then(|| "Night two.bin".into()));
    assert_eq!(
        new.unwrap(),
        b"FILE Day data.bin BINARY\nFILE \"Night two.bin\"\nCDTEXTFILE disc.cdt\n"
    );
}

#[test]
fn a_rewritten_cue_changes_only_the_names() {
    let new = moved(Kind::Cue, DAY_CUE.as_bytes());
    let expected = DAY_CUE.replace("\"Day ", "\"new/Day ");
    assert_eq!(new, expected.as_bytes());
    let unchanged = rewrite(Kind::Cue, DAY_CUE.as_bytes(), |_| None).unwrap();
    assert_eq!(unchanged, DAY_CUE.as_bytes());
}

#[test]
fn a_gdi_gives_its_tracks_in_order() {
    let text = "3\n1 0 4 2352 track01.bin 0\n2 450 0 2352 \"track 02.raw\" 0\n3 45000 4 2048 track 03.bin 0\n";
    let found = references(Kind::Gdi, text);
    assert_eq!(names(&found), ["track01.bin", "track 02.raw", "track 03.bin"]);
    assert_eq!(found[1].tracks[0].mode, "AUDIO/2352");
    assert_eq!(found[2].tracks[0].start, Some(45000));
    let new = String::from_utf8(moved(Kind::Gdi, text.as_bytes())).unwrap();
    assert_eq!(
        new,
        "3\n1 0 4 2352 new/track01.bin 0\n2 450 0 2352 \"new/track 02.raw\" 0\n3 45000 4 2048 \"new/track 03.bin\" 0\n"
    );
}

#[test]
fn a_truncated_or_broken_gdi_is_reported_with_its_place() {
    let gdi = |text: &str| parse(Kind::Gdi, "x.gdi", text.as_bytes());
    assert!(matches!(gdi("3\n1 0 4 2352 a.bin 0\n"), Err(Error::Malformed(_))));
    assert!(matches!(gdi("1\n1 0 four 2352 a.bin 0\n"), Err(Error::Line { line: 2, .. })));
    assert!(matches!(gdi("hello"), Err(Error::Malformed(_))));
}

#[test]
fn a_crlf_counts_as_one_line_end_in_errors() {
    let found = parse(Kind::Gdi, "x.gdi", b"1\r\nbroken\r\n");
    assert!(matches!(found, Err(Error::Line { line: 2, .. })));
}

#[test]
fn a_ccd_needs_the_image_and_subchannel_beside_it() {
    let found = parse(Kind::Ccd, "Voyage.ccd", b"[CloneCD]\r\nVersion=3\r\n").unwrap();
    assert_eq!(names(&found), ["Voyage.img", "Voyage.sub"]);
    assert_eq!(found[1].role, Role::Subchannel);
    let upper = parse(Kind::Ccd, "VOYAGE.CCD", b"[CloneCD]").unwrap();
    assert_eq!(names(&upper), ["VOYAGE.IMG", "VOYAGE.SUB"]);
    assert!(parse(Kind::Ccd, "x.ccd", b"nonsense").is_err());
    let bytes = b"[CloneCD]\r\n";
    assert_eq!(moved(Kind::Ccd, bytes), bytes);
}

/// One session, one lead-in block and `tracks` tracks that share one name.
fn mds(name: &str, wide: bool, tracks: usize) -> Vec<u8> {
    let (session, first_track) = (0x58, 0x70);
    let footer = first_track + (tracks + 1) * 0x50;
    let text = footer + 16;
    let mut bytes = vec![0; text];
    bytes[..16].copy_from_slice(b"MEDIA DESCRIPTOR");
    let mut put = |at: usize, value: u32| bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    put(0x14, 1);
    put(0x50, session);
    put(session as usize + 0x0a, tracks as u32 + 1);
    put(session as usize + 0x14, first_track as u32);
    put(first_track + 4, 0xa0);
    for track in 1..=tracks {
        put(first_track + track * 0x50 + 4, track as u32);
        put(first_track + track * 0x50 + 0x34, footer as u32);
    }
    put(footer, text as u32);
    put(footer + 4, u32::from(wide));
    match wide {
        true => bytes.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)),
        false => bytes.extend(name.bytes().chain([0])),
    }
    bytes
}

#[test]
fn an_mds_wildcard_means_the_mdf_of_the_same_name() {
    for wide in [false, true] {
        let bytes = mds("*.mdf", wide, 2);
        let found = parse(Kind::Mds, "Voyage.mds", &bytes).unwrap();
        assert_eq!(names(&found), ["Voyage.mdf"]);
        assert_eq!(found[0].role, Role::Image);
        assert_eq!(moved(Kind::Mds, &bytes), bytes);
    }
}

#[test]
fn an_mds_with_a_named_mdf_can_be_renamed() {
    for wide in [false, true] {
        let bytes = mds("night.mdf", wide, 1);
        for new in ["a.mdf", "a much longer night.mdf"] {
            let out = rewrite(Kind::Mds, &bytes, |_| Some(new.into())).unwrap();
            let found = parse(Kind::Mds, "x.mds", &out).unwrap();
            assert_eq!(names(&found), [new]);
            // Only the name and, for a longer one, the pointer to it change.
            let changed = bytes.iter().zip(&out).filter(|(a, b)| a != b).count();
            assert!(changed <= 4 + 9 * 2, "{changed}");
        }
    }
}

#[test]
fn garbage_is_refused_without_panicking() {
    let kinds = [Kind::M3u, Kind::Cue, Kind::Gdi, Kind::Ccd, Kind::Mds];
    let valid = mds("night.mdf", true, 2);
    let mut inputs: Vec<Vec<u8>> = [
        &b""[..],
        b"\0\0\0",
        b"\xff\xfe\x00",
        b"FILE \"",
        b"FILE",
        b"INDEX 01 00:00:00",
        b"FILE a BINARY\nTRACK 01 AUDIO\nINDEX 01 99999999:99:99",
        b"4294967295",
        b"|||\n\"\"\"",
        b"MEDIA DESCRIPTOR",
    ]
    .map(<[u8]>::to_vec)
    .to_vec();
    // Every truncation and every offset field blown up.
    inputs.extend((0..valid.len()).map(|n| valid[..n].to_vec()));
    inputs.extend((0..valid.len() - 4).step_by(2).map(|at| {
        let mut broken = valid.clone();
        broken[at..at + 4].fill(0xff);
        broken
    }));
    for input in &inputs {
        for kind in kinds {
            let _ = parse(kind, "x", input);
            let _ = rewrite(kind, input, |_| Some("y".into()));
        }
    }
}

#[test]
fn work_is_bounded() {
    let huge = vec![b'a'; MAX_BYTES + 1];
    assert_eq!(parse(Kind::M3u, "x.m3u", &huge), Err(Error::TooLarge));
    let many = "a\n".repeat(MAX_REFERENCES + 1);
    assert_eq!(parse(Kind::M3u, "x.m3u", many.as_bytes()), Err(Error::TooLarge));
}

#[test]
fn a_name_that_would_change_the_structure_is_refused() {
    for (kind, text, name) in [
        (Kind::M3u, "a.cue", "b|c.cue"),
        (Kind::M3u, "a.cue", "#b.cue"),
        (Kind::Cue, "FILE \"a\" BINARY", "b\"c"),
        (Kind::Cue, "FILE \"a\" BINARY", "b\nc"),
    ] {
        let result = rewrite(kind, text.as_bytes(), |_| Some(name.into()));
        assert!(result.is_err(), "{name:?}");
    }
}

#[test]
fn a_path_from_another_computer_is_recognised() {
    let found = references(Kind::M3u, "C:\\games\\a.cue\n/roms/b.cue\n\\\\nas\\c.cue\nd.cue\n");
    let absolute: Vec<bool> = found.iter().map(Reference::is_absolute).collect();
    assert_eq!(absolute, [true, true, true, false]);
}
