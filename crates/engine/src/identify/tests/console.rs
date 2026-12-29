//! Whole games: which evidence settles the console.

use crate::group::{Consoles, group};
use crate::identify::{
    Evidence, Identity, console_folders, identify, same_content, suggest_folder, types,
};
use crate::scan::{Scan, scan};
use fixtures::{bytes, disc, layout_b, rom, tree, zip};
use formats::systems;
use std::path::Path;

fn identities(make: impl FnOnce(&Path)) -> Vec<(String, Identity)> {
    let dir = tempfile::tempdir().unwrap();
    make(dir.path());
    let scan = scan(dir.path(), &()).unwrap();
    let consoles = console_folders(&scan);
    let games = group(&scan, &consoles, &()).unwrap().games;
    games.iter().map(|game| (game.entry.clone(), identify(&scan, game, &consoles))).collect()
}

fn one(path: &str, data: &[u8]) -> Identity {
    let mut found = identities(|root| tree(root, &[(path, data)]));
    assert_eq!(found.len(), 1);
    found.remove(0).1
}

#[test]
fn a_folder_without_a_console_name_is_known_by_its_discs() {
    let cue = |name: &str| {
        format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n")
    };
    let games = identities(|root| {
        for (seed, name) in (1..).zip(["Orbit", "Miner", "Harbour"]) {
            let image = disc::raw(&disc::ps1(seed, &format!("ABCD_000.0{seed}")), 2);
            let sheet = cue(name);
            let files = [
                (format!("Shelf 32-bit/{name}.cue"), sheet.as_bytes()),
                (format!("Shelf 32-bit/{name}.bin"), &image[..]),
            ];
            files.iter().for_each(|(path, data)| fixtures::write(root, path, data));
        }
    });
    let games: Vec<Identity> = games.into_iter().map(|(_, identity)| identity).collect();
    assert_eq!(games.len(), 3);
    assert!(games.iter().all(|game| game.evidence == Evidence::Content));
    let (system, reason) = suggest_folder(&games).unwrap();
    assert_eq!(system, "psx");
    assert_eq!(
        reason,
        "3 of 3 games: PlayStation disc ABCD-00003, PlayStation disc ABCD-00002, PlayStation disc ABCD-00001"
    );
}

#[test]
fn every_disc_of_a_game_gives_its_id() {
    let games = identities(layout_b);
    let (_, voyage) = &games[0];
    assert_eq!(voyage.system.as_deref(), Some("psx"));
    let serials = [(Some(1), "ABCD-00001".to_string()), (Some(2), "ABCD-00002".to_string())];
    assert_eq!(voyage.serials, serials);
}

#[test]
fn a_lone_bin_gives_candidates_and_no_answer() {
    let unknown = one("Orbit.bin", &bytes(1, 4096));
    assert_eq!((unknown.system, unknown.evidence), (None, Evidence::FileType));
    for system in ["megadrive", "psx", "atari2600"] {
        assert!(unknown.candidates.iter().any(|candidate| candidate == system));
    }
    // Its folder settles it, and its content even more so.
    let by_folder = one("Mega Drive/Orbit.bin", &bytes(1, 4096));
    assert_eq!(
        (by_folder.system.as_deref(), by_folder.evidence),
        (Some("megadrive"), Evidence::Folder)
    );
    let by_content = one("Orbit.bin", &rom::mega_drive(1));
    assert_eq!(
        (by_content.system.as_deref(), by_content.evidence),
        (Some("megadrive"), Evidence::Content)
    );
}

#[test]
fn content_wins_over_the_folder_and_the_folder_over_the_type() {
    let misplaced =
        one("snes/Orbit.zip", &zip(&[("readme.txt", b"hi"), ("Orbit.bin", &rom::nes(1))]));
    assert_eq!((misplaced.system.as_deref(), misplaced.evidence), (Some("nes"), Evidence::Content));

    // Launchers accept both types there.
    let accepted = one("GBC/Orbit.gb", b"no header");
    assert_eq!(accepted.system.as_deref(), Some("gbc"));

    let contradiction = one("snes/Orbit.gba", b"no header");
    assert_eq!(contradiction.system, None);
    assert_eq!(contradiction.candidates, ["snes", "gba"]);

    let by_type = one("Shelf/Orbit.gba", b"no header");
    assert_eq!((by_type.system.as_deref(), by_type.evidence), (Some("gba"), Evidence::FileType));
}

#[test]
fn a_folder_picks_between_consoles_that_share_a_format() {
    let chd = disc::chd(1, b"CHT2", None);
    assert_eq!(one("saturn/Orbit.chd", &chd).system.as_deref(), Some("saturn"));
    let alone = one("Orbit.chd", &chd);
    assert_eq!((alone.system, alone.evidence), (None, Evidence::Content));
    assert!(alone.candidates.len() > 3);
    let rom = rom::snes(1, false);
    assert_eq!(one("satellaview/Orbit.sfc", &rom).system.as_deref(), Some("satellaview"));
}

#[test]
fn a_chd_that_needs_another_file_is_reported() {
    let game = one("psx/Orbit.chd", &disc::chd(1, b"CHT2", Some([7; 20])));
    assert_eq!(game.system.as_deref(), Some("psx"));
    assert_eq!(game.notes[0].code, "chd-needs-parent");
}

#[test]
fn the_data_track_is_found_behind_a_sound_track() {
    let boot = [vec![0; 2048 + 0x264], b"NEC Home Electoronics".to_vec(), vec![0; 2048]].concat();
    let image = [bytes(1, 300 * 2352), disc::raw(&boot, 1)].concat();
    let sheet = b"FILE \"Orbit.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 MODE1/2352\n    INDEX 00 00:03:00\n    INDEX 01 00:04:00\n";
    let games = identities(|root| tree(root, &[("Orbit.cue", sheet), ("Orbit.bin", &image)]));
    assert_eq!(games[0].1.system.as_deref(), Some("pcenginecd"));
}

#[test]
fn a_dreamcast_disc_is_known_by_its_third_track() {
    let sheet =
        b"3\n1 0 4 2048 track01.iso 0\n2 756 0 2352 track02.raw 0\n3 45000 4 2048 track03.iso 0\n";
    let first = disc::iso9660("X", &[("README.TXT", b"x")]);
    let files: [(&str, &[u8]); 4] = [
        ("Orbit.gdi", sheet),
        ("track01.iso", &first),
        ("track02.raw", b"sound"),
        ("track03.iso", &disc::dreamcast(1)),
    ];
    let games = identities(|root| tree(root, &files));
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].1.system.as_deref(), Some("dreamcast"));
    assert_eq!(games[0].1.serials, [(None, "T-00000".to_string())]);
}

#[test]
fn an_unpacked_game_is_known_by_its_title_id() {
    let details =
        ["CUSA00001", "PCSA00001", "ABCD00001"].map(|id| super::content::sfo(&[("TITLE_ID", id)]));
    let games = identities(|root| {
        for (folder, details) in ["a", "b", "c"].iter().zip(&details) {
            fixtures::write(root, &format!("{folder}/eboot.bin"), b"x");
            fixtures::write(root, &format!("{folder}/sce_sys/param.sfo"), details);
        }
    });
    let found: Vec<_> = games.iter().map(|(_, game)| game.system.as_deref()).collect();
    assert_eq!(found, [Some("ps4"), Some("psvita"), None]);
    assert_eq!(games[0].1.serials, [(None, "CUSA00001".to_string())]);
    assert_eq!(games[2].1.candidates, ["ps4", "psvita"]);
}

#[test]
fn names_below_a_console_folder_are_no_consoles() {
    let games = identities(|root| {
        tree(
            root,
            &[
                ("dos/Doom/DOOM.EXE", b"x"),
                ("Roms/SFC/Arcade/Orbit.zip", b"x"),
                ("Roms/PS/Voyage.pbp", b"x"),
            ],
        );
    });
    let found: Vec<_> =
        games.iter().map(|(entry, game)| (entry.as_str(), game.system.as_deref())).collect();
    let expected = [
        ("Roms/PS/Voyage.pbp", Some("psx")),
        ("Roms/SFC/Arcade/Orbit.zip", Some("snes")),
        ("dos/Doom", Some("dos")),
    ];
    assert_eq!(found, expected);
}

fn games_of(dir: &Path) -> (Scan, Vec<crate::group::Game>) {
    let scan = scan(dir, &()).unwrap();
    let games = group(&scan, &Consoles::new(), &()).unwrap().games;
    (scan, games)
}

#[test]
fn one_game_in_two_differently_packed_zips_is_recognised() {
    let dir = tempfile::tempdir().unwrap();
    let (game, notes) = (rom::nes(1), b"notes");
    tree(
        dir.path(),
        &[
            ("a/Orbit.zip", &zip(&[("Orbit.nes", &game), ("notes.txt", notes)])),
            ("b/xk-0042.zip", &zip(&[("NOTES.TXT", notes), ("xk-0042.nes", &game)])),
            ("c/Orbit.zip", &zip(&[("Orbit.nes", &rom::nes(2)), ("notes.txt", notes)])),
        ],
    );
    let (scan, games) = games_of(dir.path());
    assert_eq!(same_content(&scan, &games), [[0, 1]]);
}

#[test]
fn a_mixed_folder_gets_no_single_suggestion() {
    let games = identities(|root| {
        tree(
            root,
            &[
                ("Orbit.nes", &rom::nes(1)),
                ("Voyage.gba", &rom::gba(1)),
                ("Miner.bin", &rom::mega_drive(1)),
            ],
        );
    });
    let found: Vec<_> = games.iter().filter_map(|(_, game)| game.system.as_deref()).collect();
    assert_eq!(found, ["megadrive", "nes", "gba"]);
    let games: Vec<Identity> = games.into_iter().map(|(_, game)| game).collect();
    assert_eq!(suggest_folder(&games), None);
}

#[test]
fn every_console_named_here_exists() {
    for folder in systems::every_folder() {
        for extension in &folder.extensions {
            for id in types::consoles(&extension.trim_start_matches('.').to_lowercase()) {
                assert!(systems::get(id).is_some(), "{id}");
            }
        }
    }
    let source = include_str!("../content.rs").to_string() + include_str!("../disc.rs");
    let lists = source.split("&[\"").skip(1).filter_map(|rest| rest.split(']').next());
    let ids: Vec<&str> =
        lists.flat_map(|list| list.split(['"', ',', ' '])).filter(|id| !id.is_empty()).collect();
    assert!(ids.len() > 50);
    for id in ids {
        assert!(systems::get(id).is_some(), "{id}");
    }
}
