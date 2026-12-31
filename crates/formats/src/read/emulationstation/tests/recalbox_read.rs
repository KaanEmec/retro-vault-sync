//! The fixture of the Recalbox research, with invented games, and its three versions.

use super::*;
use crate::detect::detect;

/// The card's fixture, on a share.
fn share() -> TempDir {
    let list = games(
        "<game source=\"Recalbox\" timestamp=\"1790000000\">\
         <path>Sea/Voyage (EU).chd</path><name>Voyage</name><players>1-2</players>\
         <hash>0A1B2C3D</hash><box>media/boxes/Voyage 0f0e.png</box><favorite>false</favorite>\
         </game>",
    );
    card(&[
        ("system/recalbox.conf", "wifi.key=wifi-secret\npsx.emulator=libretro\n"),
        ("roms/psx/Sea/Voyage (EU).chd", "x"),
        ("roms/psx/Sea/Voyage (EU).chd.recalbox.conf", "psx.ratio=4/3\nwifi.key=game-secret\n"),
        ("roms/psx/media/boxes/Voyage 0f0e.png", "x"),
        ("roms/psx/images/Voyage (EU)-image.png", "x"),
        (
            "roms/psx/gamelist-userdata.ini",
            "Sea/Voyage (EU).chd:favorite=true,timeplayed=90,emulator=libretro,core=swanstation\n",
        ),
        ("roms/psx/gamelist.xml", &list),
        ("bios/scph5501.bin", "x"),
    ])
}

#[test]
fn the_fixture_of_the_research_comes_in_whole() {
    let card = share();
    let before = Snapshot::take(card.path());
    let found = library("recalbox", card.path());
    assert!(before.diff(&Snapshot::take(card.path())).is_empty(), "reading changes nothing");

    let folders: Vec<_> = found.systems.iter().map(|s| (&*s.folder, s.system.as_deref())).collect();
    assert_eq!(folders, [("psx", Some("psx"))]);
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    assert_eq!(game.key, "psx/Sea/Voyage (EU).chd");
    assert_eq!(field(game, Field::Title), Some("Voyage"));
    assert_eq!(field(game, Field::Players), Some("1-2"), "one to two players");
    assert_eq!(field(game, Field::Favorite), Some("true"), "the INI file wins over the list");
    assert_eq!(field(game, Field::PlayTime), Some("90"));
    assert_eq!(field(game, Field::Emulator), Some("libretro"));
    assert_eq!(field(game, Field::Core), Some("swanstation"));
    assert_eq!(extra(game, "crc32").as_deref(), Some("0a1b2c3d"));
    assert_eq!(extra(game, "ratio").as_deref(), Some("4/3"));
    assert_eq!(extra(game, "@source").as_deref(), Some("Recalbox"));
    let cover = (MediaType::Cover, "roms/psx/media/boxes/Voyage 0f0e.png".into(), false);
    assert_eq!(media(game, card.path()), [cover], "nothing is found by file name");
    assert_eq!(found.system_paths, [card.path().join("bios")]);
    assert_eq!(noted(&found, "system-emulator").len(), 1);

    let kept = serde_json::to_string(&found).unwrap();
    assert!(!kept.contains("secret") && !kept.contains("wifi"), "{kept}");
}

#[test]
fn the_ini_file_wins_both_ways() {
    let list = games(&format!(
        "{}{}{}",
        game("./On.zip", "<favorite>false</favorite><playcount>2</playcount>"),
        game("./Off.zip", "<favorite>true</favorite><playcount>2</playcount>"),
        game("./Old.zip", "<favorite>true</favorite><playcount>2</playcount>"),
    ));
    let ini = "On.zip:favorite=true\nOff.zip:favorite=false,playcount=0\nNone.zip:favorite=true\n";
    let card = card(&[
        ("roms/snes/On.zip", "x"),
        ("roms/snes/Off.zip", "x"),
        ("roms/snes/Old.zip", "x"),
        ("roms/snes/None.zip", "x"),
        ("roms/snes/gamelist.xml", &list),
        ("roms/snes/gamelist-userdata.ini", ini),
    ]);
    let found = library("recalbox", card.path());
    let favourites: Vec<_> = found
        .entries
        .iter()
        .map(|g| (g.key.as_str(), field(g, Field::Favorite), field(g, Field::PlayCount)))
        .collect();
    let expected = [
        ("snes/On.zip", Some("true"), Some("2")),
        ("snes/Off.zip", None, None),
        ("snes/Old.zip", Some("true"), Some("2")),
    ];
    assert_eq!(favourites, expected, "a line for a game without an entry counts for nothing");
}

#[test]
fn deeper_settings_files_win_and_the_console_wins_over_global() {
    let card = card(&[
        (
            "roms/psx/.recalbox.conf",
            "global.ratio=16/9\nglobal.core=pcsx_rearmed\nglobal.smooth=1\n",
        ),
        ("roms/psx/Sea/.recalbox.conf", "psx.core=duckstation\nglobal.ratio=4/3\n"),
        ("roms/psx/Sea/Deep/.recalbox.conf", "psx.smooth=\nsnes.ratio=1/1\n"),
        ("roms/psx/Sea/Deep/Voyage.chd", "x"),
        ("roms/psx/Sea/Deep/Voyage.chd.recalbox.conf", "# psx.ratio=2/1\npsx.emulator=libretro\n"),
        ("roms/psx/gamelist.xml", &games(&game("Sea/Deep/Voyage.chd", "<core>mednafen</core>"))),
    ]);
    let found = library("recalbox", card.path());
    let game = &found.entries[0];
    assert_eq!(field(game, Field::Emulator), Some("libretro"));
    assert_eq!(field(game, Field::Core), Some("duckstation"), "a settings file wins over the list");
    assert_eq!(extra(game, "ratio").as_deref(), Some("4/3"));
    assert_eq!(extra(game, "smooth").as_deref(), Some("1"), "an empty value changes nothing");
}

#[test]
fn files_that_a_cue_sheet_names_are_part_of_its_game_even_when_not_hidden() {
    let list = games(&format!(
        "{}{}",
        game("Voyage.cue", "<name>Voyage</name>"),
        game("Voyage.bin", "<name>Voyage track</name><image>media/images/track.png</image>"),
    ));
    let card = card(&[
        ("roms/psx/Voyage.cue", "FILE \"Voyage.bin\" BINARY\n"),
        ("roms/psx/Voyage.bin", "x"),
        ("roms/psx/media/images/track.png", "x"),
        ("roms/psx/gamelist.xml", &list),
    ]);
    let found = library("recalbox", card.path());
    assert_eq!(keys(&found), ["psx/Voyage.cue"]);
    assert_eq!(found.entries[0].media.len(), 1);
}

#[test]
fn maps_logos_manuals_and_tips_are_artwork_of_10_1() {
    let tags = "<logo>media/wheels/V.png</logo><manual>media/manuals/V.pdf</manual>\
                <maps><map title=\"North\" path=\"media/maps/V.png\"/></maps>\
                <tips>media/tipsandtricks/V.md</tips><thumbnail>media/old/V.png</thumbnail>";
    let card = card(&[
        ("roms/gb/V.gb", "x"),
        ("roms/gb/media/wheels/V.png", "x"),
        ("roms/gb/media/manuals/V.pdf", "x"),
        ("roms/gb/media/maps/V.png", "x"),
        ("roms/gb/media/tipsandtricks/V.md", "x"),
        ("roms/gb/media/old/V.png", "x"),
        ("roms/gb/gamelist.xml", &games(&game("V.gb", tags))),
        ("roms/gb/gamelist-userdata.ini", "\n"),
    ]);
    let found = library("recalbox", card.path());
    let kinds: Vec<_> = media(&found.entries[0], card.path()).into_iter().map(|m| m.0).collect();
    use MediaType::*;
    assert_eq!(kinds, [Logo, Manual, Map, Other, Cover]);
    assert_eq!(found.version.as_deref(), Some("10.1 or later"));
    assert!(noted(&found, "version-unknown").is_empty());
}

/// A share with one game, and what detection makes of it.
fn detected(files: &[(&str, &str)]) -> (TempDir, Found) {
    let mut all = vec![("system/recalbox.conf", ""), ("roms/gb/V.gb", "x")];
    all.extend_from_slice(files);
    let card = card(&all);
    let found = detect(card.path()).remove(0);
    assert_eq!(found.product, "recalbox");
    (card, found)
}

#[test]
fn the_share_names_the_version_and_with_it_the_rules() {
    for (version, target) in [
        ("9.2.3-Pulstar\n", "recalbox-9"),
        ("10.0.7", "recalbox-10.0"),
        ("10.1.2-Patron", "recalbox-10.1"),
        ("11.0", "recalbox-10.1"),
    ] {
        let (_card, found) = detected(&[("system/.share.version", version)]);
        assert_eq!(found.targets, [target], "{version}");
        assert_eq!(found.version.as_deref(), Some(version.trim()));
        let got = read(&found).unwrap();
        assert!(noted(&got, "version-unknown").is_empty(), "{version}");
    }
}

#[test]
fn without_the_version_file_the_person_is_asked() {
    let (_card, found) = detected(&[]);
    assert_eq!(found.targets, ["recalbox-10.0", "recalbox-10.1", "recalbox-9"]);
    let got = read(&found).unwrap();
    assert_eq!((got.version.as_deref(), noted(&got, "version-unknown").len()), (None, 1));

    let ini = [("roms/gb/gamelist.xml", "<gameList/>"), ("roms/gb/gamelist-userdata.ini", "\n")];
    let (_card, found) = detected(&ini);
    assert_eq!(found.targets, ["recalbox-10.0", "recalbox-10.1"], "10.0 began the INI file");
    assert_eq!(found.version.as_deref(), Some("10 or later"));
    assert_eq!(noted(&read(&found).unwrap(), "version-unknown").len(), 1);
}

#[test]
fn a_roms_folder_alone_is_read_too() {
    let list = games(&game("V.gb", "<name>Vale</name>"));
    let card = card(&[
        ("gb/V.gb", "x"),
        ("gb/gamelist.xml", &list),
        ("gb/gamelist-userdata.ini", "V.gb:favorite=true\n"),
    ]);
    let found = detect(card.path()).remove(0);
    assert_eq!((found.product.as_str(), found.root.as_path()), ("recalbox", card.path()));
    let got = read(&found).unwrap();
    assert_eq!(keys(&got), ["gb/V.gb"]);
    assert_eq!(field(&got.entries[0], Field::Favorite), Some("true"));
}

#[test]
fn a_manual_or_logo_from_another_scraper_does_not_settle_the_version() {
    let tags =
        "<manual>V.pdf</manual><logo>V.png</logo><map>V.png</map><thumbnail>V.png</thumbnail>";
    let list = games(&game("V.gb", tags));
    let files = [("roms/gb/gamelist.xml", &*list), ("roms/gb/V.pdf", "x"), ("roms/gb/V.png", "x")];
    let (_card, found) = detected(&files);
    let got = read(&found).unwrap();
    assert_eq!((got.version.as_deref(), noted(&got, "version-unknown").len()), (None, 1));

    for tags in ["<box>V.png</box>", "<maps><map path=\"V.png\"/></maps>", "<tips>V.pdf</tips>"] {
        let list = games(&game("V.gb", tags));
        let (_card, found) = detected(&[("roms/gb/gamelist.xml", &list), files[1], files[2]]);
        let got = read(&found).unwrap();
        assert_eq!(got.version.as_deref(), Some("10.1 or later"), "{tags}");
        assert!(noted(&got, "version-unknown").is_empty(), "{tags}");
    }
}

#[test]
fn options_that_only_recalbox_has_are_kept_and_others_are_named_without_their_values() {
    let own = "psx.shaders=crt\nglobal.hdmode=1\npsx.widescreenmode=1\nglobal.showfps=1\n\
               psx.args=--secret\nglobal.retroachievements.password=secret\nsnes.odd=secret\n";
    let list = games(&format!("{}{}", game("Sea/A.chd", ""), game("Sea/B.chd", "")));
    let card = card(&[
        ("roms/psx/Sea/A.chd", "x"),
        ("roms/psx/Sea/B.chd", "x"),
        ("roms/psx/Sea/.recalbox.conf", own),
        ("roms/psx/gamelist.xml", &list),
    ]);
    let found = library("recalbox", card.path());
    for game in &found.entries {
        let kept: Vec<_> = game.extra.iter().map(|(name, value)| (&**name, &**value)).collect();
        assert_eq!(
            kept,
            [("shaders", "crt"), ("hdmode", "1"), ("widescreenmode", "1"), ("showfps", "1")]
        );
    }
    assert_eq!(
        noted(&found, "settings-left-out"),
        [".recalbox.conf has settings that aren't kept: args, retroachievements.password."],
        "once, not for each game"
    );
    assert!(!serde_json::to_string(&found).unwrap().contains("secret"));
}

#[test]
fn settings_above_the_consoles_count_except_for_the_emulator() {
    let card = card(&[
        ("roms/.recalbox.conf", "global.ratio=16/9\nglobal.smooth=1\nsnes.core=other\n"),
        ("roms/snes/.recalbox.conf", "global.smooth=0\n"),
        ("roms/snes/A.zip", "x"),
        ("roms/snes/gamelist.xml", &games(&game("A.zip", "<core>snes9x</core>"))),
    ]);
    let found = library("recalbox", card.path());
    let game = &found.entries[0];
    assert_eq!(extra(game, "ratio").as_deref(), Some("16/9"));
    assert_eq!(extra(game, "smooth").as_deref(), Some("0"));
    assert_eq!(field(game, Field::Core), Some("snes9x"));
}

#[test]
fn details_of_a_disc_go_to_its_game_and_what_differs_is_noted() {
    let list = games(&format!(
        "{}{}{}",
        game("Voy.m3u", "<name>Voyage</name><rating>0.5</rating>"),
        game(
            "Voy (Disc 1).chd",
            "<name>Voyage D1</name><playcount>9</playcount><desc>mine</desc><rating>0.80</rating>"
        ),
        game("Voy (Disc 2).chd", "<hidden>true</hidden><desc>mine</desc>"),
    ));
    let card = card(&[
        ("roms/psx/Voy.m3u", "Voy (Disc 1).chd\nVoy (Disc 2).chd\n"),
        ("roms/psx/Voy (Disc 1).chd", "x"),
        ("roms/psx/Voy (Disc 2).chd", "x"),
        ("roms/psx/gamelist.xml", &list),
        ("roms/psx/gamelist-userdata.ini", "Voy (Disc 1).chd:favorite=true,timeplayed=500\n"),
    ]);
    let found = library("recalbox", card.path());
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    let fields: Vec<_> = game.fields.iter().map(|(field, value)| (*field, &**value)).collect();
    let expected = [
        (Field::Title, "Voyage"),
        (Field::Description, "mine"),
        (Field::Rating, "0.5"),
        (Field::Favorite, "true"),
        (Field::PlayCount, "9"),
        (Field::PlayTime, "500"),
    ];
    assert_eq!(fields, expected);
    let notes = noted(&found, "disc-details-left-out");
    assert_eq!(notes.len(), 1);
    assert!(notes[0].ends_with("taken over: rating."), "{}", notes[0]);
}

#[test]
fn each_port_has_a_list_of_its_own() {
    let list = games(&game("doom1.wad", "<name>Pit</name><favorite>true</favorite>"));
    let card = card(&[
        ("roms/ports/Pit/doom1.wad", "x"),
        ("roms/ports/Pit/gamelist.xml", &list),
        ("roms/ports/Empty/x.pak", "x"),
        ("roms/ports/readme.txt", "x"),
    ]);
    let found = library("recalbox", card.path());
    let folders: Vec<_> = found.systems.iter().map(|s| (&*s.folder, &s.system)).collect();
    assert_eq!(folders, [("ports", &None)], "one question for all ports");
    assert_eq!(keys(&found), ["ports/Pit/doom1.wad"]);
    assert_eq!(field(&found.entries[0], Field::Favorite), Some("true"));
}

#[test]
fn an_empty_value_in_the_ini_file_takes_back_the_one_in_the_list() {
    let tags = "<favorite>true</favorite><emulator>libretro</emulator><core>snes9x</core>";
    let card = card(&[
        ("roms/snes/A.zip", "x"),
        ("roms/snes/gamelist.xml", &games(&game("A.zip", tags))),
        ("roms/snes/gamelist-userdata.ini", "A.zip:favorite=,emulator=,core=\r\n"),
    ]);
    assert!(library("recalbox", card.path()).entries[0].fields.is_empty());
}

#[test]
fn the_share_on_an_external_drive_is_found_from_the_drive() {
    let card = card(&[
        ("recalbox/system/recalbox.conf", ""),
        ("recalbox/system/.share.version", "10.0.7"),
        ("recalbox/roms/gb/V.gb", "x"),
    ]);
    let found = detect(card.path()).remove(0);
    assert_eq!(
        (found.root, found.targets),
        (card.path().join("recalbox"), vec!["recalbox-10.0".into()])
    );
}

#[test]
fn settings_use_the_name_of_the_console_and_not_of_its_folder() {
    let own = |name: &str| format!("{name}.ratio=4/3\n{name}.emulator=a\n{name}.core=b\n");
    let list = games(&game("a.p6", ""));
    for (folder, name) in [
        ("pc66", "pc6001"),
        ("ports/Doom", "doom"),
        ("ports/Doom 3", "doom3"),
        ("ports/Jazz Jackrabbit 2", "jazz2"),
    ] {
        let path = |file: &str| format!("roms/{folder}/{file}");
        let card = card(&[
            ("system/recalbox.conf", "pc6001.core=y\n"),
            (&path("a.p6"), "x"),
            (&path("gamelist.xml"), &list),
            (&path(".recalbox.conf"), &own(name)),
        ]);
        let found = library("recalbox", card.path());
        let game = &found.entries[0];
        assert_eq!(extra(game, "ratio").as_deref(), Some("4/3"), "{folder}");
        assert_eq!(field(game, Field::Core), Some("b"), "{folder}");
        assert_eq!(noted(&found, "system-emulator").len(), usize::from(folder == "pc66"));
    }
}

/// `GameRunner.cpp` hands the ratio of the game over, and `Emulator.py` prefers that one.
#[test]
fn the_ratio_of_the_game_wins_over_settings_files_unless_it_is_automatic() {
    let list = games(&format!("{}{}{}", game("A.zip", ""), game("B.zip", ""), game("C.zip", "")));
    let card = card(&[
        ("roms/snes/A.zip", "x"),
        ("roms/snes/B.zip", "x"),
        ("roms/snes/C.zip", "x"),
        ("roms/snes/gamelist.xml", &list),
        ("roms/snes/gamelist-userdata.ini", "A.zip:ratio=4/3\nB.zip:ratio=auto\nC.zip:ratio=\n"),
        ("roms/snes/.recalbox.conf", "global.ratio=16/9\n"),
    ]);
    let found = library("recalbox", card.path());
    let ratios: Vec<_> = found.entries.iter().map(|game| extra(game, "ratio").unwrap()).collect();
    assert_eq!(ratios, ["4/3", "16/9", "16/9"]);
}

/// `GuessEmulatorAndCore` completes a half choice, and ignores one that it can't complete.
#[test]
fn half_a_choice_in_a_settings_file_is_never_mixed_with_the_list() {
    for (own, emulator, core, notes) in [
        ("psx.core=swanstation", "libretro", "swanstation", 0),
        ("psx.emulator=duckstation", "duckstation", "duckstation", 0),
        ("psx.emulator=libretro", "one", "two", 1),
        ("psx.core=unheard", "one", "two", 1),
    ] {
        let tags = "<emulator>one</emulator><core>two</core>";
        let card = card(&[
            ("roms/psx/A.chd", "x"),
            ("roms/psx/A.chd.recalbox.conf", own),
            ("roms/psx/gamelist.xml", &games(&game("A.chd", tags))),
        ]);
        let found = library("recalbox", card.path());
        let game = &found.entries[0];
        let chosen = (field(game, Field::Emulator), field(game, Field::Core));
        assert_eq!(chosen, (Some(emulator), Some(core)), "{own}");
        assert_eq!(noted(&found, "settings-left-out").len(), notes, "{own}");
    }
}

#[test]
fn what_a_track_has_goes_to_the_playlist_of_its_cue_sheet_in_any_order() {
    let list = [
        game("Voy.m3u", "<name>Voyage</name><emulator>one</emulator>"),
        game("Voy1.cue", "<name>D1</name><genreid>256</genreid>"),
        game(
            "Voy1.bin",
            "<favorite>true</favorite><playcount>9</playcount><desc>mine</desc><core>two</core>\
             <genreid>9</genreid><aliases>Voy</aliases><hash>0A1B2C3D</hash><image>t.png</image>",
        ),
    ];
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        let card = card(&[
            ("roms/psx/Voy.m3u", "Voy1.cue\n"),
            ("roms/psx/Voy1.cue", "FILE \"Voy1.bin\" BINARY\n"),
            ("roms/psx/Voy1.bin", "x"),
            ("roms/psx/Voy1.bin.recalbox.conf", "psx.smooth=1\n"),
            ("roms/psx/t.png", "x"),
            ("roms/psx/gamelist.xml", &games(&order.map(|at| &*list[at]).concat())),
        ]);
        let found = library("recalbox", card.path());
        let [game] = &found.entries[..] else { panic!("{order:?}: {:?}", found.entries) };
        assert_eq!((game.key.as_str(), game.media.len()), ("psx/Voy.m3u", 1), "{order:?}");
        for (own, value) in
            [(Field::Favorite, "true"), (Field::PlayCount, "9"), (Field::Description, "mine")]
        {
            assert_eq!(field(game, own), Some(value), "{order:?}");
        }
        assert_eq!(field(game, Field::Core), None, "half of another choice");
        assert_eq!(extra(game, "aliases").as_deref(), Some("Voy"));
        assert_eq!(extra(game, "smooth").as_deref(), Some("1"));
        assert_eq!(extra(game, "crc32"), None, "the checksum of the track alone");
        let notes = noted(&found, "disc-details-left-out").concat();
        assert!(notes.contains("core") && notes.contains("genreid"), "{order:?}: {notes}");
    }
}

#[test]
fn a_playlist_that_leads_back_to_itself_keeps_its_game() {
    for lists in [
        &[("A.m3u", "A.m3u\n")][..],
        &[("A.m3u", "B.m3u\nA.m3u\n"), ("B.m3u", "A.m3u\n")],
        &[("A.m3u", "B.m3u\n"), ("C.m3u", "A.m3u\n"), ("B.m3u", "A.m3u\n")],
    ] {
        let mut all = Vec::new();
        let mut entries = String::new();
        for (name, text) in lists {
            all.push((format!("roms/psx/{name}"), text.to_string()));
            entries += &game(name, "<favorite>true</favorite>");
        }
        all.push(("roms/psx/gamelist.xml".into(), games(&entries)));
        let all: Vec<_> = all.iter().map(|(path, text)| (&**path, &**text)).collect();
        let card = card(&all);
        let found = library("recalbox", card.path());
        let [game] = &found.entries[..] else { panic!("{lists:?}: {:?}", found.entries) };
        assert_eq!(field(game, Field::Favorite), Some("true"), "{lists:?}");
    }
}

#[test]
fn user_data_that_is_not_read_is_named() {
    let of = |list: Option<&str>, version: &str, ini: &[u8]| {
        let mut files = vec![("system/.share.version", version), ("roms/gb/V.gb", "x")];
        files.push(("system/recalbox.conf", ""));
        files.extend(list.map(|list| ("roms/gb/gamelist.xml", list)));
        let card = card(&files);
        std::fs::write(card.path().join("roms/gb/gamelist-userdata.ini"), ini).unwrap();
        let mut found = detect(card.path());
        assert_eq!((found.len(), found[0].product.as_str()), (1, "recalbox"));
        let got = read(&found.remove(0)).unwrap();
        assert!(noted(&got, "version-unknown").is_empty(), "the share names it");
        let favorite = got.entries.iter().any(|game| field(game, Field::Favorite).is_some());
        (favorite, noted(&got, "user-data-left-out").concat())
    };
    let list = games(&game("V.gb", "<name>Vale</name>"));
    let whole = b"V.gb:favorite=true\n";
    assert_eq!(of(Some(&list), "10.0.7", whole), (true, String::new()));

    let (favorite, notes) =
        of(Some(&list), "10.0.7", b"P\xe9.gb:favorite=true\nV.gb:favorite=true\n");
    assert!(favorite && notes.ends_with("UTF-8: 1."), "{notes}");
    let (_, notes) = of(Some(&list), "10.0.7", b"W.gb:favorite=true\n");
    assert!(notes.ends_with(": W.gb."), "{notes}");
    let (favorite, notes) = of(None, "10.0.7", whole);
    assert!(!favorite && notes.contains("no gamelist.xml"), "{notes}");
    let (favorite, notes) = of(Some(&list), "9.2.3-Pulstar", whole);
    assert!(!favorite && notes.contains("doesn't use this file"), "{notes}");
}

#[test]
fn user_data_reaches_a_game_that_the_list_names_by_its_absolute_path() {
    let list = games(&game("/recalbox/share/roms/snes/Sea/A.zip", "<region>us,eu</region>"));
    let card = card(&[
        ("roms/snes/Sea/A.zip", "x"),
        ("roms/snes/gamelist.xml", &list),
        ("roms/snes/gamelist-userdata.ini", "Sea/A.zip:favorite=true\n"),
    ]);
    let found = library("recalbox", card.path());
    assert_eq!(field(&found.entries[0], Field::Favorite), Some("true"));
    assert_eq!(field(&found.entries[0], Field::Region), Some("USA; Europe"));
    assert!(noted(&found, "user-data-left-out").is_empty());
}
