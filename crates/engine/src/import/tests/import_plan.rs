use super::*;
use crate::drive::{Drive, Space};
use crate::import::plan::{Blocker, Reason};
use crate::testing::vault;
use fixtures::{bytes, rom, tree, write};
use formats::model::MediaType;
use tempfile::tempdir;

#[test]
fn an_es_de_library_is_one_game_with_the_size_of_its_files() {
    let dir = tempdir().unwrap();
    let source = layout_a(dir.path());
    let plan = planned(&source, &Choices::default(), None);

    let group = &plan.groups[0];
    assert_eq!((plan.groups.len(), group.folder.as_str()), (1, "psx"));
    assert_eq!((group.system.as_deref(), group.games), (Some("psx"), 1));
    assert_eq!((plan.new_games, plan.existing_games), (1, 0));
    let sizes = source.games[0].files().map(|(_, file)| file.size.div_ceil(4096) * 4096);
    assert_eq!(group.bytes, sizes.sum::<u64>());
    assert_eq!((plan.media[0].kind, plan.media[0].files), (MediaType::Cover, 2));
    assert_eq!(plan.needed_bytes, group.bytes + plan.media[0].bytes);
    assert_eq!(plan.blockers, [Blocker::NoVault]);
}

#[test]
fn saved_games_are_listed_and_copied_apart_from_the_games() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    let card = bytes(5, 131_072);
    let saves: [(&str, &[u8]); 6] = [
        ("Voyage.srm", b"save"),
        ("Voyage.state1", b"state"),
        ("Voyage.state.auto", b"state"),
        ("card.mcr", &card),
        ("memcards/Mcd001.ps2", b"card"),
        ("saves/Voyage.dat", b"save"),
    ];
    tree(&dir.path().join("ROMs/psx"), &saves);

    let source = read_a(dir.path());
    let plan = planned(&source, &Choices::default(), None);
    let found = plan.saves.unwrap();
    assert_eq!((found.files, found.place), (6, dir.path().join("ROMs/psx")));
    assert_eq!(plan.new_games, 1);

    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    // Saves with the same bytes are stored once.
    let files = vault.catalog.file_count().unwrap();
    assert_eq!(files, 12, "six game files, two covers and four saves");
    let voyage = vault.catalog.all_releases().unwrap()[0];
    assert_eq!(vault.catalog.save_copies(voyage).unwrap().len(), 4, "the cards are no one's");
}

#[test]
fn saves_in_a_folder_of_their_own_are_found() {
    let dir = tempdir().unwrap();
    let gamelist = b"<gameList><game><path>./Orbit.sfc</path></game></gameList>";
    tree(
        dir.path(),
        &[
            ("batocera.conf", b"system.language=en_US\n"),
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
            ("roms/snes/gamelist.xml", gamelist),
            ("saves/snes/Orbit.srm", b"save"),
        ],
    );
    let source = read(dir.path());
    assert_eq!(source.request.found.product, "batocera");
    let saves = planned(&source, &Choices::default(), None).saves.unwrap();
    assert_eq!((saves.files, saves.place), (1, dir.path().join("saves/snes")));
}

#[test]
fn saves_of_another_install_in_the_same_home_folder_are_not_looked_at() {
    let dir = tempdir().unwrap();
    let flatpak = ".var/app/org.libretro.RetroArch/config/retroarch";
    for base in [".config/retroarch", flatpak] {
        write(dir.path(), &format!("{base}/retroarch.cfg"), b"");
        write(dir.path(), &format!("{base}/playlists/.keep"), b"");
        write(dir.path(), &format!("{base}/saves/Orbit.srm"), b"save");
    }
    let own = dir.path().join(flatpak);
    let saves = planned(&read(&own), &Choices::default(), None).saves.unwrap();
    assert_eq!((saves.files, saves.place), (1, own.join("saves")));
}

#[test]
fn lists_and_logs_of_a_launcher_are_no_saves() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            (".system/rg35xx/paks/", b""),
            (".userdata/shared/.minui/recent.txt", b"/Roms/Game Boy (GB)/Orbit.gb\n"),
            (".userdata/shared/game_logs.sqlite", b""),
            (".userdata/shared/GB-gambatte/Orbit.gb.st0", b"state"),
            ("Roms/Game Boy (GB)/Orbit.gb", &rom::gb(1)),
        ],
    );
    let source = read(dir.path());
    let saves = planned(&source, &Choices::default(), None).saves.unwrap();
    assert_eq!(saves.files, 1);
    assert!(saves.place.ends_with("GB-gambatte"));
}

#[test]
fn too_little_space_blocks_and_says_how_much_is_missing() {
    let dir = tempdir().unwrap();
    let source = layout_a(dir.path());
    let space = |free| Some(Space { total: 1 << 40, free, block: 4096 });
    let goal = Goal { vault: Some(Path::new("/elsewhere/vault")), ..Goal::default() };
    let choices = Choices::default();
    let enough = plan(&source, &choices, &Goal { space: space(1 << 30), ..goal.clone() }).unwrap();
    assert!(enough.blockers.is_empty());

    let free = enough.needed_bytes - 1000;
    let tight = plan(&source, &choices, &Goal { space: space(free), ..goal }).unwrap();
    assert_eq!((tight.blockers, tight.missing_bytes), (vec![Blocker::Space], 1000));
}

#[test]
fn sizes_follow_the_blocks_of_the_drive() {
    let dir = tempdir().unwrap();
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let source = read(dir.path());
    let space = Some(Space { total: 1 << 40, free: 1 << 40, block: 131_072 });
    let plan = plan(&source, &Choices::default(), &Goal { space, ..Goal::default() }).unwrap();
    assert_eq!(plan.needed_bytes, 131_072);
}

#[test]
fn an_imported_folder_is_in_the_vault_already() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    let source = layout_a(dir.path());
    import(&vault, &source);

    let plan = planned(&read_a(dir.path()), &Choices::default(), Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games, plan.changed_games), (0, 1, 0));
    assert_eq!((plan.needed_bytes, plan.media.len()), (0, 0));
    assert_eq!(plan.blockers, [Blocker::NothingNew]);
}

#[test]
fn videos_are_counted_apart_and_can_stay_out() {
    let dir = tempdir().unwrap();
    let video = bytes(9, 9000);
    tree(dir.path(), &[("gb/Orbit.gb", &rom::gb(1)), ("gb/videos/Orbit.mp4", &video)]);
    let source = read(dir.path());
    let all = planned(&source, &Choices::default(), None);
    let without = Choices { include_videos: false, ..Choices::default() };
    let small = planned(&source, &without, None);
    assert_eq!((all.media[0].kind, all.media[0].bytes), (MediaType::Video, 12_288));
    assert_eq!(small.media, all.media, "the saving stays visible");
    assert_eq!(all.needed_bytes - small.needed_bytes, 12_288);
}

#[test]
fn a_flat_folder_is_split_by_console() {
    let dir = tempdir().unwrap();
    tree(
        &dir.path().join("Mixed"),
        &[("Orbit.gba", &rom::gba(1)), ("Tide.nes", &rom::nes(2)), ("Hopper.nds", &rom::nds(3))],
    );
    let plan = planned(&read(dir.path()), &Choices::default(), None);
    let mut systems: Vec<&str> = plan.groups.iter().flat_map(|g| g.system.as_deref()).collect();
    systems.sort();
    assert_eq!(systems, ["gba", "nds", "nes"]);
    assert!(plan.groups.iter().all(|group| group.games == 1 && group.folder == "Mixed"));
}

#[test]
fn an_unknown_folder_is_one_question_with_three_names() {
    let dir = tempdir().unwrap();
    for name in ["Ant", "Bee", "Cat", "Dog"] {
        write(dir.path(), &format!("psx/{name}.chd"), &fixtures::disc::chd(1, b"CHT2", None));
        write(dir.path(), &format!("Shelf/{name}.bin"), name.as_bytes());
    }
    let source = read(dir.path());
    let plan = planned(&source, &Choices::default(), None);
    let open: Vec<_> = plan.groups.iter().filter(|group| group.system.is_none()).collect();
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].games, open[0].examples.len()), (4, 3));
    assert_eq!(open[0].reason.as_deref(), Some("file type of several consoles"));
    assert!(plan.blockers.contains(&Blocker::Question));

    let answered = planned(&source, &as_console("Shelf", "atari2600"), None);
    assert!(!answered.blockers.contains(&Blocker::Question));
    assert_eq!(answered.new_games, 8);
}

#[test]
fn a_folder_that_is_left_out_loses_only_its_games() {
    let dir = tempdir().unwrap();
    tree(dir.path(), &[("gb/Orbit.gb", &rom::gb(1)), ("nes/Tide.nes", &rom::nes(2))]);
    let source = read(dir.path());
    let group = GroupChoice { id: "nes".into(), system: Some("nes".into()), included: false };
    let choices = Choices { groups: vec![group], ..Choices::default() };
    let plan = planned(&source, &choices, None);
    assert_eq!((plan.new_games, plan.left_out_games), (1, 1));
    let left_out = plan.excluded.iter().find(|e| e.reason == Reason::LeftOut).unwrap();
    assert_eq!(left_out.examples, ["Tide.nes"]);

    let (_vault_dir, vault) = vault();
    start(&vault, &source, &choices, &()).unwrap();
    assert_eq!(titles(&vault), ["Orbit"]);
}

#[test]
fn keys_and_unknown_files_stay_behind_with_a_reason() {
    let dir = tempdir().unwrap();
    tree(
        &dir.path().join("switch"),
        &[("Orbit.nsp", b"game"), ("prod.keys", b"invented"), ("notes.xyz", b"?")],
    );
    let plan = planned(&read(dir.path()), &Choices::default(), None);
    let reasons: Vec<_> = plan.excluded.iter().map(|e| (e.reason, e.examples.clone())).collect();
    let expected =
        [(Reason::UnknownType, vec!["notes.xyz".into()]), (Reason::Key, vec!["prod.keys".into()])];
    assert_eq!(reasons, expected);
}

/// A launcher without a filter lists the discs beside the playlist, so people hide them.
#[test]
fn a_hidden_disc_is_part_of_its_game() {
    let dir = tempdir().unwrap();
    let gamelist = br#"<gameList>
        <game><path>./Voyage.m3u</path><name>Voyage</name></game>
        <game><path>./Voyage (Disc 1).chd</path><name>Voyage 1</name><hidden>true</hidden></game>
        <game><path>./Voyage (Disc 2).chd</path><name>Voyage 2</name><hidden>true</hidden></game>
    </gameList>"#;
    tree(
        dir.path(),
        &[
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/psx/gamelist.xml", gamelist),
            ("roms/psx/Voyage.m3u", b"Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n"),
            ("roms/psx/Voyage (Disc 1).chd", &fixtures::disc::chd(1, b"CHT2", None)),
            ("roms/psx/Voyage (Disc 2).chd", &fixtures::disc::chd(2, b"CHT2", None)),
        ],
    );
    let source = read(dir.path());
    assert_eq!(source.request.found.product, "batocera");
    assert_eq!(source.games(), 1);
    assert_eq!(source.games[0].parts.len(), 3);
    assert_eq!(source.games[0].entries[0].fields[&formats::model::Field::Title], "Voyage");
}

#[test]
fn a_single_file_brings_its_own_artwork_and_no_other() {
    let dir = tempdir().unwrap();
    tree(
        &dir.path().join("gb"),
        &[
            ("Orbit.gb", &rom::gb(1)),
            ("Tide.gb", &rom::gb(2)),
            ("Tide.srm", b"save"),
            ("covers/Orbit.png", &fixtures::cover()),
            ("covers/Tide.png", &fixtures::alternate_cover()),
        ],
    );
    let plan = planned(&read(&dir.path().join("gb/Orbit.gb")), &Choices::default(), None);
    assert_eq!((plan.new_games, plan.groups[0].system.as_deref()), (1, Some("gb")));
    assert_eq!((plan.media[0].files, plan.saves), (1, None));
}

#[test]
fn a_bios_folder_is_counted_apart_from_the_games() {
    let dir = tempdir().unwrap();
    write(dir.path(), "bios/scph5501.bin", &bytes(3, 524_288));
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let plan = planned(&read(dir.path()), &Choices::default(), None);
    assert_eq!((plan.new_games, plan.system_files.len(), plan.groups.len()), (1, 1, 1));
    assert_eq!(plan.blockers, [Blocker::NoVault]);
}

#[test]
fn a_console_that_does_not_exist_is_no_answer() {
    let dir = tempdir().unwrap();
    write(dir.path(), "gb/Orbit.gb", &rom::gb(1));
    let plan = planned(&read(dir.path()), &as_console("gb", "../outside"), None);
    assert!(plan.blockers.contains(&Blocker::Question));
}

#[test]
fn a_vault_inside_the_source_is_refused() {
    let dir = tempdir().unwrap();
    let source = layout_a(dir.path());
    let inside = dir.path().join("vault");
    let goal = Goal { vault: Some(&inside), ..Goal::default() };
    assert!(plan(&source, &Choices::default(), &goal).is_err());
}

#[test]
fn a_first_vault_goes_to_a_fixed_drive_with_room() {
    let drive = |mount: &str, removable, free| Drive {
        name: mount.into(),
        mount: mount.into(),
        file_system: "exfat".into(),
        source: mount.into(),
        removable,
        network: false,
        space: Some(Space { total: 1000, free, block: 1 }),
    };
    let drives = [drive("/", false, 50), drive("/data", false, 500), drive("/cards/a", true, 900)];
    let mount = |needed, source: &str| {
        suggest_drive(needed, &drives, Path::new(source)).map(|drive| drive.mount.clone())
    };
    assert_eq!(mount(100, "/cards/a/roms"), Some("/data".into()));
    assert_eq!(mount(10, "/data/games"), Some("/".into()), "not the drive of the source");
    assert_eq!(mount(800, "/data/games"), Some("/cards/a".into()));
    assert_eq!(mount(5000, "/data/games"), None);
}

#[test]
fn a_shared_folder_of_a_handheld_becomes_a_question() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            (".tmp_update/onionVersion/version.txt", b"4.3.1"),
            ("miyoo/app/MainUI", b"x"),
            ("Roms/NGP/Orbit.zip", &fixtures::zip(&[("Orbit.bin", b"abc")])),
            ("Roms/GB/Tide.gb", &rom::gb(1)),
        ],
    );
    let plan = planned(&read(dir.path()), &Choices::default(), None);
    assert!(plan.notes.iter().any(|note| note.code == "shared-folder"));
    let open: Vec<_> = plan.groups.iter().filter(|group| group.system.is_none()).collect();
    assert_eq!((open.len(), open[0].id.as_str()), (1, "NGP"));
    assert!(plan.blockers.contains(&Blocker::Question));
}

/// The menu of a Miyoo keeps changed titles in a database on the card.
#[test]
fn titles_in_the_menu_cache_of_a_handheld_are_read_without_touching_it() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            (".tmp_update/onionVersion/version.txt", b"4.3.1"),
            ("miyoo/app/MainUI", b"x"),
            ("Roms/GB/orbit.gb", &rom::gb(1)),
        ],
    );
    let cache = dir.path().join("Roms/GB/GB_cache7.db");
    let db = rusqlite::Connection::open(&cache).unwrap();
    db.execute_batch(
        "CREATE TABLE GB_roms (id INTEGER, disp TEXT, path TEXT, type INTEGER);
         INSERT INTO GB_roms VALUES (1, 'Orbit of Tides', '/mnt/SDCARD/Roms/GB/orbit.gb', 0);",
    )
    .unwrap();
    drop(db);
    let before = fixtures::Snapshot::take(dir.path());
    let source = read(dir.path());
    assert!(before.diff(&fixtures::Snapshot::take(dir.path())).is_empty());
    assert_eq!(super::super::plan::title(&source.games[0]), "Orbit of Tides");
    assert!(source.unknown.is_empty(), "{:?}", source.unknown);
}

#[test]
fn saves_count_in_the_space_an_import_needs_and_save_states_can_stay() {
    let dir = tempdir().unwrap();
    fixtures::layout_a(dir.path());
    let saves: [(&str, &[u8]); 2] = [("Voyage.srm", &[1; 1000]), ("Voyage.state1", &[2; 5000])];
    tree(&dir.path().join("ROMs/psx"), &saves);
    let source = read_a(dir.path());
    let all = planned(&source, &Choices::default(), None);
    let found = all.saves.clone().unwrap();
    assert_eq!((found.files, found.states, found.bytes), (2, 1, 6000));
    let leave = Choices { leave_states: true, ..Choices::default() };
    let without = planned(&source, &leave, None);
    assert_eq!(without.saves.unwrap().bytes, 1000);
    assert_eq!(all.needed_bytes - without.needed_bytes, 5000);

    let (_vault_dir, vault) = vault();
    let report = start(&vault, &source, &leave, &()).unwrap();
    assert_eq!(report.saves.unwrap().in_vault, 1);
    let voyage = vault.catalog.all_releases().unwrap()[0];
    let copies = vault.catalog.save_copies(voyage).unwrap();
    let names: Vec<&str> = copies.iter().map(|copy| copy.name.as_str()).collect();
    assert_eq!(names, ["Voyage.srm"]);
}

/// Lemuroid's folder `ngc` holds Neo Geo Pocket Color, and many people keep GameCube there. The
/// app never recognises a library of Lemuroid, so its names are no hint.
#[test]
fn a_folder_name_of_a_launcher_without_a_sign_is_asked_for() {
    let dir = tempdir().unwrap();
    let names = ["gba/Orbit.gba", "nes/Kite.nes", "ngc/Voyage.iso"];
    names.iter().zip(1..).for_each(|(name, seed)| write(dir.path(), name, &bytes(seed, 5000)));
    let plan = planned(&read(dir.path()), &Choices::default(), None);
    let open: Vec<_> = plan.groups.iter().filter(|group| group.system.is_none()).collect();
    assert_eq!((open.len(), open[0].id.as_str()), (1, "ngc"));
    assert!(plan.blockers.contains(&Blocker::Question));
}

/// NeoStation lists music and settings among its file types.
#[test]
fn a_file_type_of_a_launcher_without_a_sign_makes_no_game() {
    let dir = tempdir().unwrap();
    for (name, seed) in [
        ("gb/Moon.gb", 1),
        ("gb/Moon sounds.gbs", 2),
        ("nes/Kite.nes", 3),
        ("nes/Kite music.nsf", 4),
        ("snes/Star.sfc", 5),
        ("snes/settings.yaml", 6),
    ] {
        write(dir.path(), name, &bytes(seed, 5000));
    }
    let games = read(dir.path()).games;
    let mut games: Vec<_> = games.iter().map(super::super::plan::title).collect();
    games.sort();
    assert_eq!(games, ["Kite", "Moon", "Star"]);
}

/// Recalbox lists all of these for one console or another.
#[test]
fn music_drawings_save_states_and_backups_are_no_games() {
    let dir = tempdir().unwrap();
    let beside = ["snes/Star.spc", "snes/Star.svg", "arcade/orbitk.sta", "gba/gamelist.xml.1"];
    write(dir.path(), "snes/Star.sfc", &bytes(1, 5000));
    beside.iter().zip(2..).for_each(|(name, seed)| write(dir.path(), name, &bytes(seed, 5000)));
    let games = read(dir.path()).games;
    let games: Vec<_> = games.iter().map(super::super::plan::title).collect();
    assert_eq!(games, ["Star"]);
}

#[test]
fn files_that_recalbox_keeps_beside_a_game_are_no_unknown_files() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("system/recalbox.conf", b""),
            ("roms/gb/gamelist-userdata.ini", b"\n"),
            ("roms/gb/orbit.gb", &rom::gb(1)),
            ("roms/gb/orbit.gb.recalbox.conf", b"gb.ratio=1/1\n"),
        ],
    );
    let source = read(dir.path());
    assert_eq!(source.games.len(), 1);
    assert!(source.unknown.is_empty(), "{:?}", source.unknown);
}
