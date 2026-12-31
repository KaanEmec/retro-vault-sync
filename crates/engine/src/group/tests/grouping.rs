use super::*;
use fixtures::{Snapshot, layout_a, layout_b, write};

const CUE: &[u8] = b"FILE \"Voyage.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";

#[test]
fn both_layouts_give_one_game_with_two_discs_and_three_tracks() {
    let expected = [
        "Voyage.m3u playlist",
        "D1/Day.cue descriptor 1",
        "D1/Day data.bin track 1",
        "D1/Day audio.bin track 1",
        "D2/Night.cue descriptor 2",
        "D2/Night.bin track 2",
    ];
    for (layout, folder) in [(layout_a as fn(&Path), "ROMs/psx/Sea"), (layout_b, "Shelf")] {
        let source = Source::made_by(layout, &[]);
        assert_eq!(source.entries(), [format!("{folder}/Voyage.m3u")]);
        let game = &source.grouped.games[0];
        assert_eq!((game.kind, game.folder.as_str()), (ReleaseKind::Game, folder));
        assert_eq!(parts(game), expected);
        assert!(game.missing.is_empty() && game.notes.is_empty());
        // Pictures and lists are left for the reader.
        assert!(source.grouped.unused.iter().any(|path| path.ends_with("Voyage.png")));
    }
}

#[test]
fn grouping_leaves_the_source_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    layout_b(dir.path());
    let before = Snapshot::take(dir.path());
    group(&scan(dir.path(), &()).unwrap(), &Consoles::new(), &[], &()).unwrap();
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

#[test]
fn every_file_of_a_game_leads_to_the_whole_game() {
    let source = Source::made_by(layout_a, &[]);
    for path in ["Voyage.m3u", "D1/Day.cue", "D2/Night.bin"] {
        assert_eq!(source.launched(&format!("ROMs/psx/Sea/{path}")), source.grouped.games[0]);
    }
    assert_eq!(source.grouped.launched(&source.scan, "ROMs/psx/Sea/gone.cue", false), None);
    // Launchers can start types that nobody else calls a game.
    let picture = source.launched("Alternates/Sea/Voyage.png");
    assert_eq!(parts(&picture), ["Voyage.png entry"]);
}

#[test]
fn a_folder_named_like_a_file_is_one_game() {
    let source = Source::new(
        &[
            ("psx/Sea/Voyage.m3u/Voyage.m3u", b"D1/Voyage.cue\nVoyage 2.chd\n"),
            ("psx/Sea/Voyage.m3u/D1/Voyage.cue", CUE),
            ("psx/Sea/Voyage.m3u/D1/Voyage.bin", b"x"),
            ("psx/Sea/Voyage.m3u/Voyage 2.chd", b"x"),
            ("psx/Sea/Voyage.m3u/notes.txt", b"x"),
        ],
        &["psx"],
    );
    assert_eq!(source.entries(), ["psx/Sea/Voyage.m3u"]);
    let game = &source.grouped.games[0];
    assert!(game.is_folder());
    assert_eq!(game.start.as_deref(), Some("psx/Sea/Voyage.m3u/Voyage.m3u"));
    assert_eq!(
        parts(game),
        [
            "Voyage.m3u playlist",
            "D1/Voyage.cue descriptor 1",
            "D1/Voyage.bin track 1",
            "Voyage 2.chd disc 2",
            "notes.txt member",
        ]
    );
    assert_eq!(&source.launched("psx/Sea/Voyage.m3u"), game);
}

#[test]
fn discs_without_a_playlist_are_one_game_in_disc_order() {
    let source = Source::new(
        &[
            ("Voyage (USA) (Disc 10).chd", b"x"),
            ("Voyage (USA) (Disc 2) (Harbour Disc).chd", b"x"),
            ("Voyage (USA) (Disc 1).chd", b"x"),
            ("Voyage (Europe) (Disc 1).chd", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["Voyage (Europe) (Disc 1).chd", "Voyage (USA) (Disc 1).chd"]);
    let game = source.game("Voyage (USA) (Disc 1).chd");
    assert_eq!(
        parts(game),
        [
            "Voyage (USA) (Disc 1).chd disc 1",
            "Voyage (USA) (Disc 2) (Harbour Disc).chd disc 2",
            "Voyage (USA) (Disc 10).chd disc 10",
        ]
    );
    assert_eq!(codes(&game.notes), ["missing-disc"]);
    // A launcher without playlists lists every disc. All lead to the same game.
    assert_eq!(&source.launched("Voyage (USA) (Disc 2) (Harbour Disc).chd"), game);
}

/// What a launcher says about discs goes before their names, and a playlist before both.
#[test]
fn discs_that_a_launcher_lists_are_one_game() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["Sea A.chd", "Sea B.chd", "Sea (Disc 3).chd", "Tide 1.chd", "Tide 2.chd"] {
        fixtures::write(dir.path(), name, b"x");
    }
    fixtures::write(dir.path(), "Tide.m3u", b"Tide 1.chd\nTide 2.chd\n");
    let set = |names: &[&str]| -> DiscSet {
        names.iter().zip(1..).map(|(name, disc)| (disc, name.to_string())).collect()
    };
    let listed = [
        set(&["Sea A.chd", "Sea B.chd", "Sea (Disc 3).chd", "Sea gone.chd"]),
        set(&["Tide 2.chd", "Tide 1.chd"]),
    ];
    let scan = scan(dir.path(), &()).unwrap();
    let grouped = group(&scan, &Consoles::new(), &listed, &()).unwrap();
    let entries: Vec<&str> = grouped.games.iter().map(|game| game.entry.as_str()).collect();
    assert_eq!(entries, ["Sea A.chd", "Tide.m3u"]);
    assert_eq!(
        parts(&grouped.games[0]),
        ["Sea A.chd disc 1", "Sea B.chd disc 2", "Sea (Disc 3).chd disc 3"]
    );
    let missing = &grouped.games[0].missing[0];
    assert_eq!((missing.name.as_str(), missing.disc), ("Sea gone.chd", Some(4)));
    assert_eq!(
        parts(&grouped.games[1]),
        ["Tide.m3u playlist", "Tide 1.chd disc 1", "Tide 2.chd disc 2"]
    );
}

#[test]
fn discs_in_numbered_folders_are_one_game() {
    let folders = [("Voyage (Disc 1)", "Voyage (Disc 2)"), ("Voyage/CD1", "Voyage/CD2")];
    for (one, two) in folders {
        let files = [
            (format!("{one}/Voyage.cue"), CUE),
            (format!("{one}/Voyage.bin"), b"1"),
            (format!("{two}/Voyage.cue"), CUE),
            (format!("{two}/Voyage.bin"), b"2"),
        ];
        let files: Vec<(&str, &[u8])> =
            files.iter().map(|(path, data)| (path.as_str(), *data)).collect();
        let source = Source::new(&files, &[]);
        assert_eq!(source.entries(), [files[0].0]);
        let discs: Vec<_> = source.grouped.games[0].parts.iter().map(|part| part.disc).collect();
        assert_eq!(discs, [Some(1), Some(1), Some(2), Some(2)]);
    }
}

#[test]
fn the_sides_of_a_disk_are_one_game() {
    let source = Source::new(
        &[
            ("Pixel Miner (Disk 1 Side B).adf", b"x"),
            ("Pixel Miner (Disk 1 Side A).adf", b"x"),
            ("Pixel Miner (Disk 2 Side A).adf", b"x"),
        ],
        &[],
    );
    assert_eq!(
        parts(&source.grouped.games[0]),
        [
            "Pixel Miner (Disk 1 Side A).adf disc 1",
            "Pixel Miner (Disk 1 Side B).adf disc 1",
            "Pixel Miner (Disk 2 Side A).adf disc 2",
        ]
    );
}

#[test]
fn unclear_disc_names_are_not_joined() {
    let source = Source::new(
        &[
            // The same disc twice.
            ("a/Voyage (Disc 1).chd", b"x"),
            ("a/Voyage (disc 1).chd ", b"x"),
            // One disc only.
            ("b/Voyage (Disc 1).chd", b"x"),
            // Two formats of one set.
            ("c/Voyage (Disc 1).chd", b"x"),
            ("c/Voyage (Disc 2).iso", b"x"),
            // Episodes on cartridges.
            ("d/Voyage (Part 1).sfc", b"x"),
            ("d/Voyage (Part 2).sfc", b"x"),
        ],
        &[],
    );
    assert!(
        source.grouped.games.iter().all(|game| game.parts.len() == 1),
        "{:?}",
        source.entries()
    );
}

#[test]
fn a_playlist_that_refers_to_itself_is_reported_and_the_rest_goes_on() {
    let source = Source::new(
        &[
            ("Loop.m3u", b"Loop.m3u\n"),
            ("One.m3u", b"Two.m3u\nVoyage.chd\n"),
            ("Two.m3u", b"One.m3u\n"),
            ("Voyage.chd", b"x"),
            ("Orbit.nes", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["One.m3u", "Orbit.nes"]);
    assert_eq!(codes(&source.grouped.notes), ["empty-playlist", "playlist-loop"]);
    assert_eq!(codes(&source.game("One.m3u").notes), ["playlist-loop"]);
}

#[test]
fn a_missing_track_makes_the_game_incomplete_and_no_track_a_game() {
    let source = Source::made_by(
        |root| {
            layout_b(root);
            std::fs::remove_file(root.join("Shelf/D1/Day data.bin")).unwrap();
        },
        &[],
    );
    assert_eq!(source.entries(), ["Shelf/Voyage.m3u"]);
    let game = &source.grouped.games[0];
    assert_eq!(game.parts.len(), 5);
    let missing = Missing { name: "D1/Day data.bin".into(), role: Role::Track, disc: Some(1) };
    assert_eq!(game.missing, [missing]);
    // The note names the file with the broken reference.
    assert_eq!(codes(&game.notes), ["missing-part"]);
    assert!(game.notes[0].path.as_ref().unwrap().ends_with("Shelf/D1/Day.cue"));
}

#[test]
fn tracks_without_their_cue_sheet_are_one_incomplete_game() {
    let source = Source::new(
        &[
            ("Orbit (Track 1).bin", b"x"),
            ("Orbit (Track 2).bin", b"x"),
            ("Orbit (Track 10).bin", b"x"),
        ],
        &[],
    );
    let game = &source.grouped.games[0];
    assert_eq!(source.grouped.games.len(), 1);
    let names: Vec<_> = game.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(names, ["Orbit (Track 1).bin", "Orbit (Track 2).bin", "Orbit (Track 10).bin"]);
    assert_eq!(game.missing[0].name, "Orbit.cue");
}

#[test]
fn games_with_one_name_in_two_folders_stay_two_games() {
    let source = Source::new(
        &[
            ("Sea/Flight.cue", b"FILE \"Flight.bin\" BINARY\n"),
            ("Sea/Flight.bin", b"1"),
            ("Land/Flight.cue", b"FILE \"Flight.bin\" BINARY\n"),
            ("Land/Flight.bin", b"2"),
            ("Land/Orbit.nes", b"1"),
            ("Sea/Orbit.nes", b"2"),
        ],
        &[],
    );
    assert_eq!(
        source.entries(),
        ["Land/Flight.cue", "Land/Orbit.nes", "Sea/Flight.cue", "Sea/Orbit.nes"]
    );
    assert_eq!(source.game("Sea/Flight.cue").parts[1].path, "Sea/Flight.bin");
}

#[test]
fn references_are_found_despite_other_case_and_separators() {
    let source = Source::new(
        &[("Voyage.m3u", b"d1\\voyage.CUE\r\n"), ("D1/Voyage.cue", CUE), ("D1/Voyage.bin", b"x")],
        &[],
    );
    let game = &source.grouped.games[0];
    assert_eq!(
        parts(game),
        ["Voyage.m3u playlist", "D1/Voyage.cue descriptor", "D1/Voyage.bin track"]
    );
    assert_eq!(codes(&game.notes), ["other-case"]);
}

#[test]
fn absolute_references_work_inside_the_source_only() {
    let dir = tempfile::tempdir().unwrap();
    let inside =
        format!("{}/Voyage.chd\nR:\\Games\\Voyage 2.chd\n../../secret.chd\n", dir.path().display());
    write(dir.path(), "Voyage.m3u", inside.as_bytes());
    write(dir.path(), "Voyage.chd", b"x");
    let scan = scan(dir.path(), &()).unwrap();
    let grouped = group(&scan, &Consoles::new(), &[], &()).unwrap();
    let game = &grouped.games[0];
    assert_eq!(parts(game), ["Voyage.m3u playlist", "Voyage.chd disc 1"]);
    let missing: Vec<_> = game.missing.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(missing, ["R:/Games/Voyage 2.chd", "../../secret.chd"]);
    // They can be there, but nobody looked.
    assert_eq!(game.notes.len(), 2);
    assert!(game.notes.iter().all(|note| note.text.contains("outside the folder of these games")));
}

#[test]
fn two_playlists_can_share_a_disc() {
    let source = Source::new(
        &[
            ("Voyage.m3u", b"1.chd\n2.chd\n"),
            ("Voyage Bonus.m3u", b"2.chd\n"),
            ("1.chd", b"x"),
            ("2.chd", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["Voyage Bonus.m3u", "Voyage.m3u"]);
    assert_eq!(source.game("Voyage Bonus.m3u").parts.len(), 2);
    assert_eq!(source.game("Voyage.m3u").parts.len(), 3);
}

#[test]
fn a_disc_that_the_playlist_leaves_out_is_shown() {
    let source = Source::new(
        &[
            ("Voyage.m3u", b"Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n"),
            ("Voyage (Disc 1).chd", b"x"),
            ("Voyage (Disc 2).chd", b"x"),
            ("Voyage (Disc 3).chd", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["Voyage (Disc 3).chd", "Voyage.m3u"]);
    assert_eq!(codes(&source.game("Voyage.m3u").notes), ["playlist-differs"]);
}

#[test]
fn companions_stay_with_their_game() {
    let source = Source::new(
        &[
            ("Orbit.sfc", b"x"),
            ("Orbit.msu", b"x"),
            ("Orbit-1.pcm", b"x"),
            ("Orbit-2.pcm", b"x"),
            ("Orbit.ips", b"x"),
            ("Orbit.ips1", b"x"),
            ("Voyage (Disc 1).chd", b"x"),
            ("Voyage (Disc 2).chd", b"x"),
            ("Voyage (Disc 2).sbi", b"x"),
            ("Miner.ccd", b"[CloneCD]\nVersion=3\n"),
            ("Miner.img", b"x"),
            ("Miner.sub", b"x"),
            ("Harbour.zip.keys", b"x"),
            ("Harbour.zip", &fixtures::zip(&[("Harbour.nes", b"x")])),
            ("Lonely.ips", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["Harbour.zip", "Miner.ccd", "Orbit.sfc", "Voyage (Disc 1).chd"]);
    assert_eq!(
        parts(source.game("Orbit.sfc")),
        [
            "Orbit.sfc entry",
            "Orbit-1.pcm sidecar",
            "Orbit-2.pcm sidecar",
            "Orbit.ips patch",
            "Orbit.ips1 patch",
            "Orbit.msu sidecar",
        ]
    );
    let voyage = parts(source.game("Voyage (Disc 1).chd"));
    assert_eq!(voyage[2], "Voyage (Disc 2).sbi sidecar 2");
    let miner = ["Miner.ccd descriptor", "Miner.img track", "Miner.sub sidecar"];
    assert_eq!(parts(source.game("Miner.ccd")), miner);
    assert_eq!(
        parts(source.game("Harbour.zip")),
        ["Harbour.zip entry", "Harbour.zip.keys sidecar"]
    );
    assert_eq!(source.grouped.unused, ["Lonely.ips"]);
}

#[test]
fn an_arcade_game_keeps_its_disk_folder() {
    let source =
        Source::new(&[("arcade/orbitk.zip", b"x"), ("arcade/orbitk/disk.chd", b"x")], &["arcade"]);
    assert_eq!(
        parts(source.game("arcade/orbitk.zip")),
        ["orbitk.zip entry", "orbitk/disk.chd member"]
    );
}

#[test]
fn a_broken_sheet_is_reported_and_kept() {
    let source = Source::new(&[("Orbit.gdi", b"not a sheet"), ("Voyage.nes", b"x")], &[]);
    assert_eq!(source.entries(), ["Orbit.gdi", "Voyage.nes"]);
    assert_eq!(codes(&source.game("Orbit.gdi").notes), ["broken-descriptor"]);
}

#[cfg(unix)]
#[test]
fn a_linked_console_folder_doesnt_double_its_games() {
    let source = Source::made_by(
        |root| {
            write(root, "megadrive/Orbit.md", b"x");
            std::os::unix::fs::symlink("megadrive", root.join("genesis")).unwrap();
        },
        &[],
    );
    assert_eq!(source.entries(), ["megadrive/Orbit.md"]);
    assert_eq!(source.launched("genesis/Orbit.md").entry, "megadrive/Orbit.md");
}

#[test]
fn a_large_shelf_is_grouped_quickly() {
    let files = |n: u32| {
        let path = |n: u32| format!("snes/{:03}/Orbit {n} (USA).sfc", n / 100);
        crate::scan::FoundFile {
            path: path(n),
            size: 1,
            modified: std::time::UNIX_EPOCH,
            link_to: None,
            members: None,
        }
    };
    let scan = Scan {
        root: "/nowhere".into(),
        files: (0..20_000).map(files).collect(),
        notes: Vec::new(),
        unlisted: None,
    };
    let start = std::time::Instant::now();
    assert_eq!(group(&scan, &Consoles::new(), &[], &()).unwrap().games.len(), 20_000);
    assert!(start.elapsed().as_secs() < 5);
}
