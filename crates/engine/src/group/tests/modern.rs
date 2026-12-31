use super::*;
use fixtures::write;

const BASE: &str = "Copper Lantern [0100ABCD12340000][v0].nsp";
const UPDATE_1: &str = "Copper Lantern [UPD][0100ABCD12340800][v65536].nsp";
const UPDATE_2: &str = "Copper Lantern [UPD][0100ABCD12340800][v131072].nsp";
const ADDON: &str = "Copper Lantern - Night Pack [DLC][0100ABCD12341001][v0].nsp";

/// The plain list of files at the start of a Switch package.
fn pfs0(names: &[&str]) -> Vec<u8> {
    let mut text = Vec::new();
    let mut entries = Vec::new();
    for name in names {
        entries.extend([0; 16]);
        entries.extend((text.len() as u32).to_le_bytes());
        entries.extend([0; 4]);
        text.extend([name.as_bytes(), b"\0"].concat());
    }
    let numbers = [names.len() as u32, text.len() as u32, 0].map(u32::to_le_bytes).concat();
    [b"PFS0".to_vec(), numbers, entries, text].concat()
}

fn tik(title: &str) -> String {
    format!("{title}{}.tik", "0".repeat(16))
}

#[test]
fn switch_updates_and_addons_belong_to_their_game() {
    let update_folder = format!("switch/updates/{UPDATE_1}");
    let game = format!("switch/{BASE}");
    let newest = format!("switch/{UPDATE_2}");
    let addon = format!("switch/{ADDON}");
    let files: [(&str, &[u8]); 4] =
        [(&update_folder, b"x"), (&game, b"x"), (&newest, b"x"), (&addon, b"x")];
    let source = Source::new(&files, &["switch"]);
    assert_eq!(source.entries(), [game.as_str()]);
    let found = &source.grouped.games[0];
    assert_eq!(
        (found.kind, found.system.as_deref(), found.folder.as_str()),
        (ReleaseKind::Game, Some("switch"), "switch")
    );
    // The newest update comes first, the older one is kept.
    assert_eq!(
        parts(found),
        [
            format!("{BASE} entry"),
            format!("{UPDATE_2} update"),
            format!("updates/{UPDATE_1} update"),
            format!("{ADDON} addon"),
        ]
    );
}

#[test]
fn an_update_without_its_game_is_kept_and_reported() {
    let source = Source::new(&[(UPDATE_1, b"x"), (ADDON, b"x")], &[]);
    let orphan = &source.grouped.games[0];
    assert_eq!((source.grouped.games.len(), orphan.kind), (1, ReleaseKind::Orphan));
    assert_eq!(parts(orphan), [format!("{UPDATE_1} update"), format!("{ADDON} addon")]);
    assert_eq!(codes(&orphan.notes), ["update-without-game"]);
}

#[test]
fn a_package_with_two_titles_gets_no_single_id() {
    let package = pfs0(&["1.nca", &tik("0100abcd12340000"), &tik("0100abcd55550000")]);
    let source = Source::new(&[("Set.nsp", &package), (UPDATE_1, b"x")], &[]);
    assert_eq!(codes(&source.game("Set.nsp").notes), ["several-titles"]);
    assert_eq!(source.game(UPDATE_1).kind, ReleaseKind::Orphan);
}

#[test]
fn a_ticket_identifies_a_package_without_tags_and_contradicts_a_wrong_tag() {
    let update = pfs0(&[&tik("0100abcd12340800"), "x.cnmt.nca"]);
    let source = Source::new(&[(BASE, b"x"), ("update.nsp", &update)], &[]);
    assert_eq!(parts(source.game(BASE))[1], "update.nsp update");

    let other = pfs0(&[&tik("0100abcd55550000")]);
    let source = Source::new(&[(BASE, &other)], &[]);
    assert_eq!(codes(&source.game(BASE).notes), ["title-id-differs"]);
}

#[test]
fn a_switch_package_without_any_id_is_a_question() {
    let source = Source::new(&[("game.nsp", b"x")], &[]);
    let game = source.game("game.nsp");
    assert_eq!((game.kind, codes(&game.notes)), (ReleaseKind::Game, vec!["title-id-unknown"]));
}

#[test]
fn two_files_of_one_switch_game_stay_two_entries() {
    let card = "Copper Lantern [0100ABCD12340000].xci";
    let source = Source::new(&[(BASE, b"x"), (card, b"x"), (UPDATE_1, b"x")], &[]);
    assert_eq!(source.grouped.games.len(), 2);
    let notes: usize = source.grouped.games.iter().map(|game| game.notes.len()).sum();
    assert_eq!(notes, 1);
}

#[test]
fn a_small_ps3_file_is_a_pointer_and_a_ps3_folder_is_a_game() {
    let source = Source::new(
        &[
            ("a/Flight.ps3", b"ABCD12345"),
            ("b/Flight.ps3/PS3_DISC.SFB", b"x"),
            ("b/Flight.ps3/PS3_GAME/PARAM.SFO", b"x"),
            ("b/Flight.ps3/PS3_GAME/USRDIR/EBOOT.BIN", b"x"),
            ("b/Flight.ps3/PS3_GAME/USRDIR/data/level.iso", b"x"),
        ],
        &[],
    );
    assert_eq!(source.entries(), ["a/Flight.ps3", "b/Flight.ps3"]);
    let pointer = source.game("a/Flight.ps3");
    assert_eq!(
        (pointer.kind, codes(&pointer.notes)),
        (ReleaseKind::Pointer, vec!["content-elsewhere"])
    );
    let game = source.game("b/Flight.ps3");
    assert_eq!(
        (game.kind, game.system.as_deref(), game.folder.as_str()),
        (ReleaseKind::Game, Some("ps3"), "b/Flight.ps3")
    );
    assert_eq!(game.start.as_deref(), Some("b/Flight.ps3/PS3_GAME/USRDIR/EBOOT.BIN"));
    assert_eq!(game.parts.len(), 4);
    assert!(parts(game).contains(&"PS3_GAME/USRDIR/data/level.iso member".to_string()));
}

#[test]
fn installed_trees_stay_whole() {
    let source = Source::new(
        &[
            ("wiiu/Orbit/code/orbit.rpx", b"x"),
            ("wiiu/Orbit/content/level.bin", b"x"),
            ("wiiu/Orbit/meta/meta.xml", b"x"),
            ("ps3/ABCD12345/PARAM.SFO", b"x"),
            ("ps3/ABCD12345/USRDIR/EBOOT.BIN", b"x"),
            ("xbox360/Voyage/default.xex", b"x"),
            ("xbox360/Voyage/data/a.bin", b"x"),
            ("scummvm/Miner/miner.scummvm", b"x"),
            ("scummvm/Miner/data/1.bin", b"x"),
            ("scummvm/harbour.scummvm", b"x"),
            ("scummvm/harbour/1.bin", b"x"),
        ],
        &["wiiu", "ps3", "xbox360", "scummvm"],
    );
    assert_eq!(
        source.entries(),
        [
            "ps3/ABCD12345",
            "scummvm/Miner",
            "scummvm/harbour.scummvm",
            "wiiu/Orbit",
            "xbox360/Voyage"
        ]
    );
    assert!(source.grouped.unused.is_empty());
    assert_eq!(source.launched("wiiu/Orbit/code/orbit.rpx"), *source.game("wiiu/Orbit"));
    let hook = ["harbour.scummvm entry", "harbour/1.bin member"];
    assert_eq!(parts(source.game("scummvm/harbour.scummvm")), hook);
}

#[test]
fn a_dos_game_folder_stays_whole() {
    let files: &[(&str, &[u8])] = &[
        ("dos/Orbit/BIN/ORBIT.EXE", b"x"),
        ("dos/Orbit/CD/orbit.iso", b"x"),
        ("dos/Orbit/dosbox.conf", b"x"),
        ("dos/Voyage.zip", b"x"),
        ("nes/Miner.nes", b"x"),
    ];
    let source = Source::new(files, &["dos", "nes"]);
    assert_eq!(source.entries(), ["dos/Orbit", "dos/Voyage.zip", "nes/Miner.nes"]);
    let orbit = source.game("dos/Orbit");
    assert_eq!((orbit.start.as_deref(), orbit.parts.len()), (None, 3));
}

#[test]
fn a_program_beside_console_games_doesnt_swallow_them() {
    let source = Source::new(
        &[("Shelf/setup.exe", b"x"), ("Shelf/nes/Orbit.nes", b"x"), ("Miner/MINER.EXE", b"x")],
        &[],
    );
    assert_eq!(source.entries(), ["Miner", "Shelf/nes/Orbit.nes", "Shelf/setup.exe"]);
}

#[test]
fn a_ps4_update_folder_belongs_to_the_folder_beside_it() {
    let title =
        |folder: &str| [format!("{folder}/eboot.bin"), format!("{folder}/sce_sys/param.sfo")];
    let paths =
        [title("Paper Harbor"), title("Paper Harbor-UPDATE"), title("Lost Tide-patch")].concat();
    let files: Vec<(&str, &[u8])> = paths.iter().map(|path| (path.as_str(), &b"x"[..])).collect();
    let source = Source::new(&files, &[]);
    assert_eq!(source.entries(), ["Lost Tide-patch", "Paper Harbor"]);
    assert_eq!(source.game("Lost Tide-patch").kind, ReleaseKind::Orphan);
    assert_eq!(
        parts(source.game("Paper Harbor")),
        [
            "Paper Harbor/eboot.bin entry",
            "Paper Harbor/sce_sys/param.sfo member",
            "Paper Harbor-UPDATE/eboot.bin update",
            "Paper Harbor-UPDATE/sce_sys/param.sfo update",
        ]
    );
}

#[test]
fn an_xbox_360_package_keeps_its_data_folder() {
    let source = Source::new(
        &[("0A1B2C.zar", b"x"), ("ABCD0001", b"x"), ("ABCD0001.data/Data0000", b"x")],
        &[],
    );
    assert_eq!(parts(source.game("ABCD0001")), ["ABCD0001 entry", "ABCD0001.data/Data0000 member"]);
}

#[test]
fn shortcuts_and_ports_are_kept_as_entries_and_never_run() {
    let dir = tempfile::tempdir().unwrap();
    let proof = dir.path().join("proof");
    let script = format!("#!/bin/sh\ntouch '{}'\n", proof.display());
    let root = dir.path().join("source");
    write(&root, "ports/Orbit.sh", script.as_bytes());
    write(&root, "ports/Orbit/data.pak", b"x");
    write(&root, "windows/Voyage.lnk", b"x");
    let scan = scan(&root, &()).unwrap();
    let grouped = group(&scan, &Consoles::new(), &[], &()).unwrap();
    assert!(grouped.games.iter().all(|game| game.kind == ReleaseKind::Shortcut));
    assert_eq!(parts(&grouped.games[0]), ["Orbit.sh entry", "Orbit/data.pak member"]);
    assert_eq!(grouped.games[1].entry, "windows/Voyage.lnk");
    assert!(!proof.exists());
}

#[test]
fn a_key_file_is_in_no_game_and_its_content_in_no_report() {
    let source = Source::new(
        &[("switch/prod.keys", b"master = feedface"), ("switch/game.nsp", b"x")],
        &["switch"],
    );
    assert_eq!(codes(&source.scan.notes), ["key-file"]);
    assert!(source.grouped.unused.is_empty());
    let everything = format!("{:?}{:?}", source.scan, source.grouped);
    assert!(!everything.contains("feedface"));
    drop(source.dir);
}
