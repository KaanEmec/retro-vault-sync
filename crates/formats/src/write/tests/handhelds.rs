use super::*;
use crate::gamelist::{self, Dialect};

fn names(card: &Card, path: &str) -> Vec<(String, String)> {
    let list = gamelist::read(&card.0[path], Dialect::of("onion")).unwrap();
    let name = |entry: &gamelist::Entry| entry.fields.get(&Field::Title).cloned();
    list.entries.iter().map(|e| (e.file.clone(), name(e).unwrap_or_default())).collect()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

mod onion_write {
    use super::*;

    const LIST: &str = "Roms/GBA/miyoogamelist.xml";
    const CONFIG: &str = r#"{"label":"Game Boy Advance","rompath":"../../Roms/GBA","imgpath":"../../Roms/GBA/Imgs","gamelist":"../../Roms/GBA/miyoogamelist.xml","extlist":"gba|zip|7z","launch":"launch.sh"}"#;

    #[test]
    fn one_changed_title_among_three_makes_a_list_of_all_three() {
        let games = [
            titled("onion", "gba", "Orbit.gba", "Orbit & Moon"),
            titled("onion", "gba", "Drift.gba", "Drift"),
            game("onion", "gba", "Voyage.gba", &[]),
        ];
        let mut card = Card::default();
        assert_eq!(paths(&card.update("onion", None, &games)), [LIST]);
        let expected =
            [("Drift.gba", "Drift"), ("Orbit.gba", "Orbit & Moon"), ("Voyage.gba", "Voyage")];
        assert_eq!(names(&card, LIST), pairs(&expected));
        assert!(card.text(LIST).contains("Orbit &amp; Moon"));
    }

    #[test]
    fn games_that_only_the_card_has_are_in_the_new_list_with_their_pictures() {
        for (id, config) in [("onion", CONFIG), ("onion", ""), ("miyoo-stock", CONFIG)] {
            let mut card = Card::with(&[
                ("Emu/GBA/config.json", config),
                ("Roms/GBA/Mine.gba", ""),
                ("Roms/GBA/Imgs/Mine.png", ""),
                ("Roms/GBA/Other.gba", ""),
                ("Roms/GBA/._Mine.gba", ""),
                ("Roms/GBA/readme.nfo", ""),
                ("Roms/GBA/GBA_cache6.db", ""),
            ]);
            card.update(id, None, &[titled(id, "gba", "Orbit.gba", "Moon")]);
            let expected = [("Orbit.gba", "Moon"), ("Mine.gba", "Mine"), ("Other.gba", "Other")];
            assert_eq!(names(&card, LIST), pairs(&expected), "{id}");
            assert_eq!(card.text(LIST).matches("<image>./Imgs/Mine.png</image>").count(), 1);
            assert_eq!(card.text(LIST).matches("<image>").count(), 1);
        }
    }

    #[test]
    fn no_list_is_written_when_every_title_is_the_file_name() {
        let games =
            [titled("onion", "gba", "Drift.gba", "Drift"), game("onion", "gba", "A.gba", &[])];
        let out = Card::default().update("onion", None, &games);
        assert!(out.files.is_empty() && out.notes.is_empty());
    }

    #[test]
    fn a_title_of_the_card_stays_when_the_vault_has_none() {
        let old = "<gameList>\n<game><path>./Orbit.gba</path><name>Orbit & Moon</name></game>\n<game><path>./Drift.gba</path><name>Fast</name></game></gameList>";
        let mut card =
            Card::with(&[(LIST, old), ("Roms/GBA/Orbit.gba", ""), ("Roms/GBA/Drift.gba", "")]);
        card.update("onion", None, &[titled("onion", "gba", "Drift.gba", "Drift")]);
        let expected = [("Orbit.gba", "Orbit & Moon"), ("Drift.gba", "Drift")];
        assert_eq!(names(&card, LIST), pairs(&expected));
    }

    #[test]
    fn a_game_in_a_subfolder_shows_its_file_name() {
        let games = [titled("onion", "gba", "Hacks/Drift.gba", "Drift: Night Run")];
        assert!(Card::default().update("onion", None, &games).files.is_empty());
        assert!(target("onion").help.iter().any(|help| help.contains("show their file names")));
    }

    #[test]
    fn a_list_on_the_card_stays_when_all_exported_games_are_in_subfolders() {
        let old = "<gameList><game><path>./Lost.gba</path></game></gameList>";
        let mut card = Card::with(&[(LIST, old)]);
        let out = card.update("onion", None, &[titled("onion", "gba", "Hacks/Drift.gba", "Fast")]);
        assert!(out.files.is_empty() && out.unreadable.is_empty());
    }

    #[test]
    fn a_picture_is_named_in_the_list() {
        let game = titled("onion", "psx", "Voyage.m3u", "The Voyage");
        let game = with_media("onion", game, MediaType::Cover, "png");
        let mut card = Card::default();
        card.update("onion", None, &[game]);
        let list = card.text("Roms/PS/miyoogamelist.xml");
        assert!(list.contains("<image>./Imgs/Voyage.png</image>"), "{list}");
    }
}

#[test]
fn trimui_write_has_no_list_and_its_pictures_beside_the_games_folder() {
    for id in ["trimui", "crossmix"] {
        let game = titled(id, "gba", "Hacks/Orbit.gba", "Orbit (My Edit)");
        let game = with_media(id, game, MediaType::Cover, "png");
        assert_eq!(game.media[0].1, "Imgs/GBA/Orbit.png");
        assert!(Card::default().update(id, None, &[game]).files.is_empty());
        assert!(target(id).field(Field::Title).is_none(), "the report calls the title lost");
    }
    let game = with_media("trimui", game("trimui", "pgm", "a.zip", &[]), MediaType::Cover, "png");
    assert_eq!(game.media[0].1, "Imgs/FBNEO/a.png");
}

/// The card's own settings keep the games of the PlayStation somewhere else.
fn moved(id: &str, entry: &str) -> ExportGame {
    let folders = |name: &str| Some(format!("Consoles/{name}"));
    let moved = Moved { games: folders("PSX"), pictures: folders("Art"), ..Moved::default() };
    with_media(
        id,
        ExportGame { moved, ..titled(id, "psx", entry, "The Voyage") },
        MediaType::Cover,
        "png",
    )
}

#[test]
fn a_moved_console_folder_takes_its_list_pictures_and_caches_along() {
    let game = moved("onion", "Voyage.m3u");
    assert_eq!(game.media[0].1, "Consoles/Art/Voyage.png");
    let caches: Vec<String> =
        target("onion").delete.iter().map(|path| place(target("onion"), path, &game)).collect();
    assert_eq!(caches, ["Consoles/PSX/PSX_cache6.db", "Consoles/PSX/PSX_cache2.db"]);
    let mut card = Card::default();
    assert_eq!(paths(&card.update("onion", None, &[game])), ["Consoles/PSX/miyoogamelist.xml"]);
    let list = card.text("Consoles/PSX/miyoogamelist.xml");
    assert!(list.contains("<path>./Voyage.m3u</path>"), "{list}");
    assert!(list.contains("<image>./../../Consoles/Art/Voyage.png</image>"), "{list}");

    let game = moved("trimui", "Voyage.m3u");
    assert_eq!(game.media[0].1, "Consoles/Art/Voyage.png");
}

#[test]
fn a_value_is_kept_as_the_launcher_shows_it() {
    let title = |id: &str, system: &str, title: &str| {
        kept(target(id), &titled(id, system, "Orbit (World).zip", title), Field::Title)
    };
    assert_eq!(title("onion", "gba", "Orbit"), Kept::Same);
    assert_eq!(title("minui", "gba", "Orbit"), Kept::Same);
    let long = "Orbit ".repeat(50);
    assert!(matches!(title("minui", "gba", &long), Kept::As(cut) if long.starts_with(&cut)));
    assert_eq!(title("garlicos", "arcade", "Orbit"), Kept::Same);
    assert_eq!(title("garlicos", "gba", "Orbit"), Kept::Nothing);
    assert_eq!(title("koriki", "gba", "Orbit"), Kept::Perhaps);
    let of = |id: &str, field, value: &str| {
        kept(target(id), &game(id, "gba", "Orbit.gba", &[(field, value)]), field)
    };
    // No stars, and one player, is what they show without a value.
    assert_eq!(of("batocera", Field::Rating, "0"), Kept::Same);
    assert_eq!(of("retropie", Field::Players, "1"), Kept::Same);
    assert_eq!(of("retropie", Field::Players, "1-4"), Kept::As("4".into()));
    assert_eq!(of("es-de-linux", Field::Rating, "0.04"), Kept::As("0".into()));
    assert_eq!(of("batocera", Field::Emulator, "nobody"), Kept::Nothing);
}

mod miyoo_family_write {
    use super::*;

    const SFC: &str = "Roms/SFC/gamelist.xml";
    const CARD: &str = "<gameList>\n  <game><path>./Orbit (World).sfc</path><name>Orbit</name><image>./Imgs/Orbit (World).png</image>\n    <rating>0.8</rating><releasedate>19930401T000000</releasedate><developer>Example Works</developer><genre>Racing, Arcade</genre></game>\n  <game><path>./Hacks/Drift.sfc</path><name>Drift &amp; Run</name></game>\n</gameList>\n";

    #[test]
    fn an_allium_list_with_another_title_of_the_same_length_has_another_size() {
        let mut card = Card::with(&[(SFC, CARD)]);
        card.update("allium", None, &[titled("allium", "snes", "Orbit (World).sfc", "Night")]);
        assert!(card.text(SFC).contains("<name>Night</name>"));
        assert_ne!(card.text(SFC).len(), CARD.len());
    }

    #[test]
    fn every_entry_of_an_allium_list_has_a_name() {
        let old = "<gameList><game><path>./Lost.sfc</path></game></gameList>";
        let mut card = Card::with(&[(SFC, old)]);
        card.update("allium", None, &[game("allium", "snes", "Hacks/Drift.sfc", &[])]);
        assert_eq!(names(&card, SFC), pairs(&[("Lost.sfc", "Lost"), ("Hacks/Drift.sfc", "Drift")]));
    }

    #[test]
    fn allium_gets_the_details_it_can_keep() {
        let fields = [
            (Field::Title, "Orbit"),
            (Field::Genre, "Racing; Arcade"),
            (Field::ReleaseDate, "1993-04"),
            (Field::Description, "A fictional racer."),
        ];
        let mut card = Card::default();
        card.update("allium", None, &[game("allium", "snes", "Orbit.sfc", &fields)]);
        let list = card.text(SFC);
        assert!(list.contains("<genre>Racing, Arcade</genre>"));
        assert!(list.contains("<releasedate>19930401T000000</releasedate>"));
        assert!(!list.contains("fictional"));
    }

    #[test]
    fn spruceos_updates_the_list_it_reads_and_finds_games_in_subfolders() {
        let title = [titled("spruceos", "snes", "Hacks/Drift.sfc", "Drift: Night Run")];
        let own = "Roms/SFC/miyoogamelist.xml";
        for (files, used) in
            [(vec![], own), (vec![(SFC, CARD)], SFC), (vec![(SFC, CARD), (own, CARD)], own)]
        {
            let mut card = Card::with(&files);
            assert_eq!(paths(&card.update("spruceos", None, &title)), [used]);
            assert!(
                names(&card, used).contains(&pairs(&[("Hacks/Drift.sfc", "Drift: Night Run")])[0])
            );
        }
    }

    const SECTIONS: &str = "[CONSOLES]\nconsoleList = MAME,SNES\n\n[SNES]\nromDirs = /mnt/SDCARD/Roms/SFC/\nromExts = .sfc\n\n[MAME]\nromDirs = /mnt/SDCARD/Roms/ARCADE/\nromExts = .zip\naliasFile = /mnt/SDCARD/.simplemenu/alias.txt\n";

    #[test]
    fn koriki_gets_a_title_only_where_the_section_has_an_alias_file() {
        let alias = ".simplemenu/alias.txt";
        let mut card = Card::with(&[
            (".simplemenu/section_groups/arcades.ini", SECTIONS),
            (alias, "other=Kept\ndriftrc=Old\nvoyage=Mine\n"),
        ]);
        let games = [
            titled("koriki", "arcade", "driftrc.zip", "Drift = Racer"),
            titled("koriki", "arcade", "orbit.zip", "orbit"),
            titled("koriki", "arcade", "voyage.zip", ""),
            titled("koriki", "snes", "Moss.sfc", "Moss Kart"),
        ];
        assert_eq!(paths(&card.update("koriki", None, &games)), [alias]);
        assert_eq!(card.text(alias), "other=Kept\ndriftrc=Drift - Racer\nvoyage=voyage\n");
    }

    #[test]
    fn a_koriki_section_cannot_lead_out_of_the_card() {
        for file in ["../alias.txt", ".simplemenu/../../alias.txt"] {
            let sections = SECTIONS.replace(".simplemenu/alias.txt", file);
            let mut card = Card::with(&[(".simplemenu/section_groups/arcades.ini", &sections)]);
            let games = [titled("koriki", "arcade", "driftrc.zip", "Drift Racer")];
            assert!(card.update("koriki", None, &games).files.is_empty(), "{file}");
        }
    }
}

mod anbernic_write {
    use super::*;

    const TITLES: &str = "CFW/config/mame.csv";

    #[test]
    fn garlicos_gets_only_the_arcade_titles_it_lacks() {
        let old = "driftrc,My, Name\r\norbit,Orbit\r\n";
        let mut card = Card::with(&[(TITLES, old)]);
        let games = [
            titled("garlicos", "fbneo", "driftrc.zip", "Drift Racer (World, set 1)"),
            titled("garlicos", "fbneo", "voyage.zip", "Voyage, The"),
            titled("garlicos", "snes", "Moss.sfc", "Moss Kart"),
        ];
        assert_eq!(paths(&card.update("garlicos", None, &games)), [TITLES]);
        assert_eq!(card.text(TITLES), format!("{old}voyage,Voyage, The\r\n"));
    }

    #[test]
    fn a_card_without_the_system_gets_no_title_file() {
        let games = [titled("garlicos", "fbneo", "voyage.zip", "Voyage")];
        assert!(Card::default().update("garlicos", None, &games).files.is_empty());
    }

    #[test]
    fn anbernic_stock_shows_file_names_and_so_has_no_list() {
        let game = titled("anbernic-stock", "mastersystem", "Drift.sms", "Drift Run");
        let game = with_media("anbernic-stock", game, MediaType::Cover, "png");
        assert_eq!(game.media[0].1, "Roms/SMS/Imgs/Drift.png");
        assert!(Card::default().update("anbernic-stock", None, &[game]).files.is_empty());
    }
}

/// other-android.md, "Cannoli", and its source at 7755e37.
mod cannoli_write {
    use super::*;

    const MAP: &str = "Roms/GBA/map.txt";

    fn arcade(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
        game("cannoli", "mame", entry, fields)
    }

    #[test]
    fn cannoli_gets_the_lines_of_the_android_fixture() {
        let moss = titled("cannoli", "gba", "Moss Kart (Europe).gba", "Moss Kart");
        let moss = with_media("cannoli", moss, MediaType::Cover, "png");
        assert_eq!(moss.folder, "GBA");
        assert_eq!(moss.media[0].1, "Art/GBA/Moss Kart (Europe).png");
        let mut card = Card::default();
        card.update("cannoli", None, std::slice::from_ref(&moss));
        assert_eq!(card.text(MAP), "Moss Kart (Europe).gba\tMoss Kart\n");
        let bios = target("cannoli").bios.as_ref().unwrap();
        assert_eq!(place(target("cannoli"), bios, &moss), "BIOS/GBA");
    }

    #[test]
    fn a_hand_written_title_in_cannoli_survives_and_a_cleared_one_goes() {
        let mut card = Card::with(&[(MAP, "Mine.gba\tMy Name\nMoss (EU).gba\tMoss!\n")]);
        for (title, map) in
            [("Moss 2", "Mine.gba\tMy Name\nMoss (EU).gba\tMoss 2\n"), ("", "Mine.gba\tMy Name\n")]
        {
            card.update("cannoli", None, &[titled("cannoli", "gba", "Moss (EU).gba", title)]);
            assert_eq!(card.text(MAP), map);
        }
        // The vault says nothing about the title.
        let mut card = Card::with(&[(MAP, "Moss (EU).gba\tMoss!\n")]);
        card.update("cannoli", None, &[game("cannoli", "gba", "Moss (EU).gba", &[])]);
        assert_eq!(card.text(MAP), "Moss (EU).gba\tMoss!\n");
    }

    #[test]
    fn a_game_with_discs_is_named_by_its_folder_in_cannoli_and_the_report_knows() {
        let voyage = titled("cannoli", "psx", "Dr. Moss (EU)/Dr. Moss (EU).m3u", "The Voyage");
        let voyage = with_media("cannoli", voyage, MediaType::Cover, "png");
        // The picture goes by the playlist, so nothing of the name is cut.
        assert_eq!(voyage.media[0].1, "Art/PS/Dr. Moss (EU).png");
        let there = kept(target("cannoli"), &voyage, Field::Title);
        assert_eq!(there, Kept::As("Dr. Moss".into()));
        assert!(Card::default().update("cannoli", None, &[voyage]).files.is_empty());
    }

    #[test]
    fn a_pico8_cart_in_cannoli_finds_its_picture_without_both_types() {
        let cart = game("cannoli", "pico8", "Orbit.p8.png", &[]);
        let cart = with_media("cannoli", cart, MediaType::Cover, "png");
        assert_eq!(cart.media[0].1, "Art/PICO8/Orbit.png");
    }

    /// Cannoli shows `(EU)` and `(USA)` for two games called Orbit, unless `map.txt` names them.
    #[test]
    fn two_games_with_one_title_stay_different_in_cannoli() {
        let [eu, usa] = ["Orbit (EU).gba", "Orbit (USA).gba"]
            .map(|entry| titled("cannoli", "gba", entry, "Orbit"));
        let out = Card::default().update("cannoli", None, &[eu.clone(), usa]);
        assert!(out.files.is_empty() && out.notes.is_empty());
        let others = ["Drift.gba", "Glide.gba"].map(|e| titled("cannoli", "gba", e, "Orbit"));
        let [drift, glide] = others;
        let out = Card::default().update("cannoli", None, &[eu, drift, glide]);
        assert_eq!(codes(&out), ["shared-title"]);
        assert!(out.notes[0].text.ends_with("Both look the same in the list."));
    }

    /// `ArcadeTitleLookup.kt`: a folder with a `map.txt` gets no name from `arcade_map.txt`.
    #[test]
    fn a_new_map_in_an_arcade_folder_of_cannoli_keeps_the_names_of_the_other_sets() {
        const NAMES: &str = "moss.zip\tMoss Fighter\norbitk.zip\tOrbit Kings\ngone.zip\tGone\n\
                             tide.zip\tTide\n";
        let files = [("Config/arcade_map.txt", NAMES), ("Roms/MAME/moss.zip", "")];
        let mut card = Card::with(&files);
        let silent = arcade("tide.zip", &[]);
        assert!(card.update("cannoli", None, std::slice::from_ref(&silent)).files.is_empty());
        let games = [silent, arcade("orbitk.zip", &[(Field::Title, "Orbit!")])];
        card.update("cannoli", None, &games);
        let map = "orbitk.zip\tOrbit!\nmoss.zip\tMoss Fighter\ntide.zip\tTide\n";
        assert_eq!(card.text("Roms/MAME/map.txt"), map);
        assert_eq!(card.text("Config/arcade_map.txt"), NAMES);
        card.update("cannoli", None, &games);
        assert_eq!(card.text("Roms/MAME/map.txt"), map);
    }

    /// Its own list has a set twice, and then the last line counts. Both parts are trimmed.
    #[test]
    fn arcade_names_that_cannoli_reads_are_the_ones_that_its_map_gets() {
        const NAMES: &str =
            "tide.zip\ttide\ntide.zip\tTide\n kelp.zip \t Kelp \r1943.zip\tMidway\n";
        let files = [
            ("Config/arcade_map.txt", NAMES),
            ("Roms/MAME/tide.zip", ""),
            ("Roms/MAME/kelp.zip", ""),
        ];
        let mut card = Card::with(&files);
        // The title is the file name, but Cannoli has another name for it.
        card.update("cannoli", None, &[arcade("1943.zip", &[(Field::Title, "1943")])]);
        let map = "1943.zip\t1943\nkelp.zip\tKelp\ntide.zip\tTide\n";
        assert_eq!(card.text("Roms/MAME/map.txt"), map);
        // It has no other name for this one.
        let out = Card::default().update(
            "cannoli",
            None,
            &[arcade("1943.zip", &[(Field::Title, "1943")])],
        );
        assert!(out.files.is_empty() && out.notes.is_empty());
        // It shows these titles by itself.
        let same = arcade("kelp.zip", &[(Field::Title, "Kelp")]);
        assert!(Card::with(&files).update("cannoli", None, &[same]).files.is_empty());
    }

    #[test]
    fn an_arcade_map_of_cannoli_without_its_last_title_keeps_cannolis_names() {
        let map = "Roms/MAME/map.txt";
        let mut card = Card::with(&[
            ("Config/arcade_map.txt", "moss.zip\tMoss Fighter\n"),
            (map, "moss.zip\tMossy\n"),
        ]);
        card.update("cannoli", None, &[arcade("moss.zip", &[(Field::Title, "")])]);
        assert_eq!(card.text(map), "moss.zip\tMoss Fighter\n");
    }

    /// `DirectoryLayout.kt` writes the list at the first start.
    #[test]
    fn arcade_games_exported_before_cannoli_ever_started_get_their_names_at_the_next_export() {
        let games = [arcade("moss.zip", &[]), arcade("orbitk.zip", &[(Field::Title, "Orbit!")])];
        let mut card = Card::default();
        let out = card.update("cannoli", None, &games);
        assert_eq!(codes(&out), ["settings-file-missing"]);
        assert!(out.notes[0].text.starts_with("Start Cannoli once and export again."));
        // One note says it for all arcade folders.
        let other = ["a.zip", "b.zip"].map(|entry| game("cannoli", "neogeo", entry, &[]));
        let titled = titled("cannoli", "neogeo", "c.zip", "Glide!");
        let both = [&games[..], &other, &[titled]].concat();
        let out = Card::default().update("cannoli", None, &both);
        assert_eq!(codes(&out), ["settings-file-missing"]);
        assert_eq!(out.files.len(), 2);
        card.0.insert("Config/arcade_map.txt".into(), b"moss.zip\tMoss Fighter\n".into());
        assert!(card.update("cannoli", None, &games).notes.is_empty());
        let map = "orbitk.zip\tOrbit!\nmoss.zip\tMoss Fighter\n";
        assert_eq!(card.text("Roms/MAME/map.txt"), map);
        // With a title for every game, nothing is missing.
        assert!(Card::default().update("cannoli", None, &games[1..]).notes.is_empty());
    }

    /// `RomDirectoryWalker.kt` looks up the name as it is, among names without spaces around them.
    #[test]
    fn a_file_name_with_a_space_at_the_start_gets_no_line_in_cannoli_and_the_report_knows() {
        for file in [" Orbit.gba", "\u{3000}Orbit.gba"] {
            let orbit = titled("cannoli", "gba", file, "Moon");
            assert_eq!(kept(target("cannoli"), &orbit, Field::Title), Kept::Nothing, "{file:?}");
            let same = titled("cannoli", "gba", file, "Orbit");
            assert_eq!(kept(target("cannoli"), &same, Field::Title), Kept::Same, "{file:?}");
            // `update` exports twice.
            let games = [orbit, titled("cannoli", "gba", "Drift.gba", "Fast")];
            let mut card = Card::default();
            card.update("cannoli", None, &games);
            assert_eq!(card.text(MAP), "Drift.gba\tFast\n", "{file:?}");
        }
    }

    #[test]
    fn a_hidden_game_is_shown_in_cannoli_and_its_mark_is_no_part_of_the_title() {
        let hidden = game("cannoli", "gba", "Orbit.gba", &[(Field::Hidden, "true")]);
        assert!(target("cannoli").field(Field::Hidden).is_none());
        assert!(Card::default().update("cannoli", None, &[hidden]).files.is_empty());
    }
}

mod minui_write {
    use super::*;

    const MAP: &str = "Roms/Game Boy Advance (GBA)/map.txt";
    const FAMILY: [&str; 4] = ["minui", "nextui", "myminui", "pakui"];

    #[test]
    fn a_title_that_the_device_shows_anyway_adds_no_line() {
        for id in FAMILY {
            let games = [titled(id, "gba", "Orbit (World) (Rev 1).gba", "Orbit")];
            assert!(Card::default().update(id, None, &games).files.is_empty(), "{id}");
        }
    }

    #[test]
    fn a_hand_written_line_survives_and_a_cleared_title_goes() {
        let mut card = Card::with(&[(MAP, "Mine.gba\tMy Name\nDrift.gba\tDrift: Night Run\n")]);
        for (title, map) in
            [("Drift 2", "Mine.gba\tMy Name\nDrift.gba\tDrift 2\n"), ("", "Mine.gba\tMy Name\n")]
        {
            card.update("nextui", None, &[titled("nextui", "gba", "Drift.gba", title)]);
            assert_eq!(card.text(MAP), map);
        }
    }

    #[test]
    fn a_long_japanese_title_is_cut_at_a_whole_character_and_named() {
        let title = "海".repeat(100);
        let mut card = Card::default();
        let out = card.update("nextui", None, &[titled("nextui", "gba", "Drift.gba", &title)]);
        let line = card.text(MAP).trim_end();
        assert!(line.len() <= 254 && line.ends_with('海'));
        assert_eq!(codes(&out), ["title-shortened"]);
        let path = "Roms/Game Boy Advance (GBA)/Drift.gba";
        assert_eq!(out.notes[0].path.as_deref(), Some(path.as_ref()));
    }

    #[test]
    fn a_game_with_discs_is_named_by_its_folder() {
        let game = titled("nextui", "psx", "Voyage/Voyage.m3u", "The Voyage");
        let game = with_media("nextui", game, MediaType::Cover, "png");
        assert_eq!(game.media[0].1, "Roms/Sony PlayStation (PS)/.media/Voyage.png");
        let mut card = Card::default();
        card.update("nextui", None, &[game]);
        assert_eq!(card.text("Roms/Sony PlayStation (PS)/map.txt"), "Voyage\tThe Voyage\n");
    }

    /// NextUI takes away the text after the last dot of a folder too.
    #[test]
    fn each_version_finds_its_picture() {
        for (id, file, folder) in [
            ("nextui", ".media/Orbit (World).png", ".media/Dr.png"),
            ("myminui", "Imgs/Orbit (World).png", "Imgs/Dr.png"),
            ("pakui", ".res/Orbit (World).gba.png", ".res/Dr. Orbit.png"),
        ] {
            for (entry, picture) in
                [("Orbit (World).gba", file), ("Dr. Orbit/Dr. Orbit.m3u", folder)]
            {
                let game = with_media(id, game(id, "gba", entry, &[]), MediaType::Cover, "png");
                assert_eq!(game.media[0].1, format!("Roms/{}/{picture}", game.folder), "{id}");
            }
        }
    }

    #[test]
    fn a_map_lies_in_the_subfolder_of_its_game() {
        let mut card = Card::default();
        let games = [
            game("minui", "gba", "Hacks/Drift.gba", &[(Field::Title, "Fast")]),
            game("minui", "gba", "Orbit.gba", &[(Field::Hidden, "true")]),
        ];
        card.update("minui", None, &games);
        assert_eq!(card.text("Roms/Game Boy Advance (GBA)/Hacks/map.txt"), "Drift.gba\tFast\n");
        assert_eq!(card.text(MAP), "Orbit.gba\t.Orbit\n");
    }

    #[test]
    fn two_equal_titles_are_named_because_the_device_then_shows_file_names() {
        let games = [
            game("minui", "gba", "Orbit (EU).gba", &[]),
            titled("minui", "gba", "Orbit (USA).gba", "Orbit"),
        ];
        let out = Card::default().update("minui", None, &games);
        assert_eq!(codes(&out), ["shared-title"]);
        assert!(out.notes[0].text.starts_with("Orbit (EU).gba has the same title"));
    }

    #[test]
    fn system_files_go_to_the_folder_of_the_tag() {
        for id in FAMILY {
            let bios = target(id).bios.as_ref().unwrap();
            assert_eq!(place(target(id), bios, &game(id, "gba", "a.gba", &[])), "Bios/GBA", "{id}");
        }
    }
}

mod muos_write {
    use super::*;

    const NAMES: &str = "MUOS/info/name/gba.json";
    const GLOBAL: &str = "MUOS/info/name/global.json";
    const GBA: &str = "MUOS/info/catalogue/Nintendo Game Boy Advance";

    #[test]
    fn the_card_is_unchanged_when_nothing_changed() {
        let text = format!("{GBA}/text/Orbit (World).txt");
        let files = [(NAMES, "{\"orbit (world)\": \"Orbit\"}"), (&text, "A fictional racer.")];
        let mut card = Card::with(&files);
        let before = card.0.clone();
        let fields = [(Field::Title, "Orbit"), (Field::Description, "A fictional racer.")];
        card.update("muos", None, &[game("muos", "gba", "Orbit (World).gba", &fields)]);
        assert_eq!(card.0, before);
    }

    #[test]
    fn a_title_that_was_only_in_the_global_file_is_still_shown() {
        let mut card = Card::with(&[(GLOBAL, "{\"voyage\": \"The Voyage\"}")]);
        let out =
            card.update("muos", None, &[titled("muos", "gba", "Hacks/DRIFT.gba", "Drift Run")]);
        assert_eq!(paths(&out), [NAMES]);
        let names = muos::parse_names(card.text(NAMES).as_bytes()).unwrap();
        assert_eq!(
            names.into_iter().collect::<Vec<_>>(),
            pairs(&[("drift", "Drift Run"), ("voyage", "The Voyage")])
        );
        assert!(card.text(NAMES).contains("\"drift\""), "names are in lower case");
    }

    #[test]
    fn no_names_file_is_written_when_every_title_is_the_file_name() {
        let games = [titled("muos", "gba", "Orbit.gba", "Orbit")];
        assert!(Card::default().update("muos", None, &games).files.is_empty());
    }

    #[test]
    fn pictures_and_descriptions_are_flat_in_the_catalogue() {
        let fields = [(Field::Description, "A fictional racer.")];
        let game = game("muos", "gba", "Hacks/Drift.gba", &fields);
        let game = with_media("muos", game, MediaType::Cover, "png");
        assert_eq!(game.media[0].1, format!("{GBA}/box/Drift.png"));
        let mut card = Card::default();
        card.update("muos", None, &[game]);
        assert_eq!(card.text(&format!("{GBA}/text/Drift.txt")), "A fictional racer.\n");
    }

    #[test]
    fn two_games_with_the_same_file_name_share_their_picture_and_say_so() {
        let games = ["Orbit.gba", "Hacks/Orbit.gba"].map(|file| {
            with_media("muos", titled("muos", "gba", file, file), MediaType::Cover, "png")
        });
        let out = Card::default().update("muos", None, &games);
        assert_eq!(codes(&out), ["shared-picture", "shared-title"]);
    }

    #[test]
    fn a_game_with_discs_is_named_by_its_playlist() {
        let game = titled("muos", "psx", "Dr. Voyage/Dr. Voyage.m3u", "The Voyage");
        let game = with_media("muos", game, MediaType::Cover, "png");
        assert!(game.media[0].1.ends_with("/Sony PlayStation/box/Dr. Voyage.png"));
        let mut card = Card::default();
        card.update("muos", None, &[game]);
        assert!(card.text("MUOS/info/name/psx.json").contains("\"dr. voyage\": \"The Voyage\""));
    }

    #[test]
    fn a_broken_names_file_is_left_alone() {
        for (path, other) in [(NAMES, GLOBAL), (GLOBAL, "x")] {
            let mut card = Card::with(&[(path, "{oops"), (other, "{}")]);
            let out = card.update("muos", None, &[titled("muos", "gba", "a.gba", "Moss")]);
            assert!(out.files.is_empty());
            assert_eq!(out.unreadable, [path]);
        }
    }
}
