use super::*;
use crate::playlist::read as read_playlist;

const SNES: &str = "Nintendo - Super Nintendo Entertainment System";
const PSX: &str = "Sony - PlayStation";

mod es_de_write {
    use super::*;

    #[test]
    fn a_picture_in_a_subfolder_has_the_path_of_its_game() {
        let game = game("es-de-linux", "psx", "Sea/Voyage.chd", &[]);
        let game = with_media("es-de-linux", game, MediaType::Cover, "jpg");
        assert_eq!(game.media[0].1, "ES-DE/downloaded_media/psx/covers/Sea/Voyage.jpg");
    }

    #[test]
    fn a_folder_that_stands_for_a_game_is_the_entry_and_keeps_its_type() {
        let game = titled("es-de-linux", "psx", "Orbit.m3u/Orbit.m3u", "Orbit");
        let game = with_media("es-de-linux", game, MediaType::Cover, "png");
        assert_eq!(game.media[0].1, "ES-DE/downloaded_media/psx/covers/Orbit.m3u.png");
        let mut card = Card::default();
        let out = card.update("es-de-linux", None, &[game]);
        assert_eq!(paths(&out), ["ES-DE/gamelists/psx/gamelist.xml"]);
        assert!(card.text("ES-DE/gamelists/psx/gamelist.xml").contains("<path>./Orbit.m3u</path>"));
    }

    #[test]
    fn what_only_es_de_knows_survives() {
        let path = "ES-DE/gamelists/psx/gamelist.xml";
        let old = "<?xml version=\"1.0\"?>\n<alternativeEmulator>\n\t<label>SwanStation</label>\n</alternativeEmulator>\n<gameList>\n\t<game><path>./Sea/Voyage.chd</path><name>Voyage</name><favorite>true</favorite><shelf>B2</shelf></game>\n</gameList>\n";
        let mut card = Card::with(&[(path, old)]);
        card.update(
            "es-de-linux",
            None,
            &[titled("es-de-linux", "psx", "Sea/Voyage.chd", "The Voyage")],
        );
        assert_eq!(card.text(path), old.replace("<name>Voyage<", "<name>The Voyage<"));
    }

    #[test]
    fn the_same_library_gets_the_same_list_on_each_desktop() {
        let list = |id: &str| {
            let mut card = Card::default();
            card.update(id, None, &[titled(id, "psx", "Voyage.chd", "Voyage")]);
            card.0
        };
        assert_eq!(list("es-de-linux"), list("es-de-windows"));
        assert_eq!(list("es-de-linux"), list("es-de-macos"));
    }

    #[test]
    fn only_an_emulator_from_es_des_own_list_is_written() {
        let fields = |label| [(Field::Emulator, label)];
        let known = game("es-de-linux", "psx", "A.chd", &fields("DuckStation (Standalone)"));
        let unknown = game("es-de-linux", "psx", "B.chd", &fields("Moss Station"));
        let mut card = Card::default();
        let out = card.update("es-de-linux", None, &[known, unknown]);
        let list = card.text("ES-DE/gamelists/psx/gamelist.xml");
        assert_eq!(list.matches("<altemulator>").count(), 1);
        assert!(list.contains("<altemulator>DuckStation (Standalone)</altemulator>"));
        assert_eq!(codes(&out), ["emulator-left-out"]);
        assert_eq!(out.notes[0].path.as_deref(), Some("ROMs/psx/B.chd".as_ref()));
        assert!(out.notes[0].text.contains("Moss Station"));
    }

    #[test]
    fn a_broken_list_is_left_alone_and_named() {
        let path = "ES-DE/gamelists/psx/gamelist.xml";
        let mut card = Card::with(&[(path, "<gameList><game>")]);
        let out = card.update("es-de-linux", None, &[titled("es-de-linux", "psx", "A.chd", "A")]);
        assert!(out.files.is_empty());
        assert_eq!(out.unreadable, [path]);
    }
}

#[test]
fn es_de_android_uses_lower_case_folders_and_names_no_computer() {
    let id = "es-de-android";
    let mut card = Card::default();
    let out = card.update(id, None, &[titled(id, "psx", "Sea/Voyage.chd", "Voyage")]);
    assert_eq!(paths(&out), ["ES-DE/gamelists/psx/gamelist.xml"]);
    assert!(
        card.text("ES-DE/gamelists/psx/gamelist.xml").contains("<path>./Sea/Voyage.chd</path>")
    );
}

mod console_emulator_choice {
    use super::*;

    const LIST: &str = "ES-DE/gamelists/psx/gamelist.xml";

    fn psx(name: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("psx".to_string(), name.to_string())])
    }

    #[test]
    fn an_emulator_choice_for_a_console_replaces_the_label_where_it_is() {
        // EmuDeck writes it after the list.
        let old = "<?xml version=\"1.0\"?>\n<gameList>\n\t<game>\n\t\t<path>./Voyage.chd</path>\n\t\t<name>Voyage</name>\n\t</game>\n</gameList>\n<alternativeEmulator><label>Beetle PSX</label></alternativeEmulator>\n";
        let mut card = Card::with(&[(LIST, old)]);
        let games = [titled("es-de-linux", "psx", "Voyage.chd", "Voyage")];
        card.update_with("es-de-linux", None, &games, &psx("PCSX ReARMed"));
        let new = old.replace("Beetle PSX", "PCSX ReARMed");
        assert_eq!(card.text(LIST), new);
    }

    #[test]
    fn an_emulator_choice_for_a_console_goes_before_a_new_list() {
        let mut card = Card::default();
        let games = [titled("es-de-linux", "psx", "Voyage.chd", "Voyage")];
        card.update_with("es-de-linux", None, &games, &psx("SwanStation"));
        let text = card.text(LIST);
        let label = "<alternativeEmulator>\n\t<label>SwanStation</label>\n</alternativeEmulator>\n";
        assert!(text.starts_with(&format!("<?xml version=\"1.0\"?>\n{label}<gameList>")), "{text}");
    }

    #[test]
    fn an_emulator_choice_that_the_target_does_not_list_is_left_out() {
        let mut card = Card::default();
        let games = [titled("es-de-linux", "psx", "Voyage.chd", "Voyage")];
        let out = card.update_with("es-de-linux", None, &games, &psx("libretro/swanstation"));
        assert!(!card.text(LIST).contains("alternativeEmulator"));
        assert_eq!(codes(&out), ["emulator-left-out"]);
        assert_eq!(
            out.notes[0].text,
            "ES-DE on Linux doesn't list libretro/swanstation for PlayStation."
        );
    }

    #[test]
    fn an_emulator_choice_for_a_console_changes_only_its_core_in_retrobat_settings() {
        let path = "emulationstation/.emulationstation/es_settings.cfg";
        let old = "\u{feff}<?xml version=\"1.0\"?>\n<config>\n\t<string name=\"psx.core\" value=\"swanstation\" />\n\t<string name=\"ScraperPassword\" value=\"in&amp;vented\" />\n</config>\n";
        let mut card = Card::with(&[(path, old)]);
        let games = [titled("retrobat", "psx", "Voyage.chd", "Voyage")];
        card.update_with("retrobat", None, &games, &psx("libretro/pcsx_rearmed"));
        // The card shows no key for the emulator of a whole console.
        assert_eq!(card.text(path), old.replace("\"swanstation\"", "\"pcsx_rearmed\""));
    }

    #[test]
    fn an_emulator_choice_that_its_core_alone_does_not_name_is_for_single_games_in_retrobat() {
        let offer = offer(target("retrobat"), "psx").unwrap();
        let only: Vec<&str> = offer.only_for_games.iter().map(|(name, _)| *name).collect();
        assert_eq!(only, ["duckstation"]);
        assert!(offer.only_for_games[0].1.contains("only a core"), "{offer:?}");

        let path = "emulationstation/.emulationstation/es_settings.cfg";
        let old = "<config>\n</config>\n";
        let mut card = Card::with(&[(path, old)]);
        let games = [titled("retrobat", "psx", "Voyage.chd", "Voyage")];
        let out = card.update_with("retrobat", None, &games, &psx("duckstation"));
        assert_eq!(card.text(path), old);
        assert_eq!(codes(&out), ["emulator-left-out"]);
        assert!(out.notes[0].text.contains("Choose it for single games."));
    }
}

mod deck_write {
    use super::*;

    #[test]
    fn emudeck_keeps_lists_and_pictures_out_of_the_console_folders() {
        for (id, media) in [
            ("emudeck", "Emulation/tools/downloaded_media/psx/covers/Voyage.png"),
            ("emudeck-windows", "Emulation/storage/downloaded_media/psx/covers/Voyage.png"),
        ] {
            let game = titled(id, "psx", "Voyage.chd", "Voyage");
            let game = with_media(id, game, MediaType::Cover, "png");
            assert_eq!(game.media[0].1, media);
            let old = "<gameList><game><path>./Voyage.chd</path><name>Voyage</name></game></gameList>\n<alternativeEmulator><label>DuckStation (Standalone)</label></alternativeEmulator>\n";
            let path = "Emulation/storage/es-de/gamelists/psx/gamelist.xml";
            let mut card = Card::with(&[(path, old)]);
            assert_eq!(paths(&card.update(id, None, &[game])), [path]);
            assert_eq!(card.text(path), old);
        }
    }

    /// Games in `wiiu/roms`, but lists and pictures in `wiiu`.
    #[test]
    fn a_console_with_an_inner_games_folder_keeps_its_plain_name_elsewhere() {
        let game = titled("emudeck", "wiiu", "Voyage.wua", "Voyage");
        let game = with_media("emudeck", game, MediaType::Cover, "png");
        assert_eq!(game.folder, "wiiu/roms");
        assert_eq!(game.media[0].1, "Emulation/tools/downloaded_media/wiiu/covers/Voyage.png");
        let out = Card::default().update("emudeck", None, &[game]);
        assert_eq!(paths(&out), ["Emulation/storage/es-de/gamelists/wiiu/gamelist.xml"]);
    }

    #[test]
    fn the_list_of_the_retrodeck_card_keeps_its_game() {
        let path = "retrodeck/ES-DE/gamelists/psx/gamelist.xml";
        let old = "<gameList>\n\t<game>\n\t\t<path>./Voyage.chd</path>\n\t\t<name>Voyage</name>\n\t</game>\n</gameList>\n";
        let mut card = Card::with(&[(path, old)]);
        let voyage = titled("retrodeck", "psx", "Voyage.chd", "The Voyage");
        let voyage = with_media("retrodeck", voyage, MediaType::Cover, "png");
        assert_eq!(voyage.media[0].1, "retrodeck/ES-DE/downloaded_media/psx/covers/Voyage.png");
        let orbit = titled("retrodeck", "psx", "Orbit.chd", "Orbit");
        assert_eq!(paths(&card.update("retrodeck", None, &[voyage, orbit])), [path]);
        let list = card.text(path);
        assert!(list.starts_with(&old[..old.find("Voyage</name>").unwrap()]), "{list}");
        assert!(list.contains("<name>The Voyage</name>"), "{list}");
        assert_eq!(list.matches("<path>").count(), 2, "{list}");
        assert!(list.lines().any(|line| line.trim() == "<path>./Orbit.chd</path>"), "{list}");
    }

    #[test]
    fn every_element_has_its_own_line_for_retrodecks_starter() {
        let game = titled("retrodeck", "psx", "Voyage.chd", "Voyage");
        let mut card = Card::default();
        card.update("retrodeck", None, &[game]);
        let list = card.text("retrodeck/ES-DE/gamelists/psx/gamelist.xml");
        assert!(list.lines().any(|line| line.trim() == "<path>./Voyage.chd</path>"), "{list}");
    }
}

fn labels(card: &Card, path: &str) -> Vec<String> {
    let list = read_playlist(&card.0[path]).unwrap();
    let items = list["items"].as_array().unwrap();
    items.iter().map(|item| item["label"].as_str().unwrap().to_string()).collect()
}

mod retroarch_write {
    use super::*;

    #[test]
    fn a_picture_is_named_after_the_title_in_the_folder_of_its_console() {
        let game = titled("retroarch-linux", "snes", "otter.sfc", "Star Otter & Friends");
        let game = with_media("retroarch-linux", game, MediaType::Cover, "png");
        let folder = format!(".config/retroarch/thumbnails/{SNES}/Named_Boxarts");
        assert_eq!(game.media[0].1, format!("{folder}/Star Otter _ Friends.png"));
        let mut card = Card::default();
        let out = card.update("retroarch-linux", Some("/home/ada"), &[game]);
        let path = format!(".config/retroarch/playlists/{SNES}.lpl");
        assert_eq!(paths(&out), [path.as_str()]);
        assert_eq!(labels(&card, &path), ["Star Otter & Friends"]);
    }

    #[test]
    fn a_list_for_android_has_no_drive_letter_and_no_backslash() {
        let games = [titled("retroarch-android", "psx", "Sea/Voyage.m3u", "Voyage")];
        let mut card = Card::default();
        card.update("retroarch-android", Some("/storage/1A2B-3C4D"), &games);
        let list = card.text(&format!("RetroArch/playlists/{PSX}.lpl"));
        assert!(list.contains("\"/storage/1A2B-3C4D/ROMs/psx/Sea/Voyage.m3u\""));
        assert!(!list.contains('\\') && !list.contains("C:"));
    }

    #[test]
    fn an_entry_that_only_the_device_has_survives() {
        let path = format!("playlists/{PSX}.lpl");
        let old = r#"{"version": "1.5", "items": [{"path": "D:\\Games\\psx\\Mine.chd", "label": "Mine"}]}"#;
        let mut card = Card::with(&[(&path, old)]);
        let games = [titled("retroarch-windows", "psx", "Voyage.m3u", "Voyage")];
        card.update("retroarch-windows", Some(r"D:\RetroArch"), &games);
        assert_eq!(labels(&card, &path), ["Mine", "Voyage"]);
    }

    /// RetroArch has one database for several consoles, such as both Amiga models.
    #[test]
    fn consoles_with_one_database_share_a_playlist() {
        let id = "retroarch-linux";
        let games = [titled(id, "amiga", "A.adf", "A"), titled(id, "amiga1200", "B.adf", "B")];
        let mut card = Card::default();
        let out = card.update(id, Some("/home/ada"), &games);
        assert_eq!(out.files.len(), 1);
        assert_eq!(labels(&card, paths(&out)[0]), ["A", "B"]);
    }

    #[test]
    fn titles_that_differ_in_a_replaced_character_share_a_picture_and_say_so() {
        let id = "retroarch-linux";
        let games = [("a.sfc", "Otter & Co"), ("b.sfc", "Otter ? Co")].map(|(file, title)| {
            with_media(id, titled(id, "snes", file, title), MediaType::Cover, "png")
        });
        let out = Card::default().update(id, Some("/home/ada"), &games);
        assert_eq!(codes(&out), ["shared-picture"]);
    }
}

mod retroarch_family {
    use super::*;

    fn refused(id: &str, root: Option<&str>) -> String {
        let destination = Destination { read: &|_| None, files: &|_| Vec::new() };
        let games = [titled(id, "snes", "otter.sfc", "Otter")];
        render(target(id), root, None, &games, &BTreeMap::new(), &destination)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_lakka_list_has_only_paths_below_storage_whatever_the_drive_is_called_here() {
        for root in [None, Some("/Volumes/LAKKA"), Some(r"E:\")] {
            let mut card = Card::default();
            card.update("lakka", root, &[titled("lakka", "snes", "otter.sfc", "Otter")]);
            let list = card.text(&format!("playlists/{SNES}.lpl"));
            assert!(list.contains("\"/storage/roms/snes/otter.sfc\""), "{list}");
        }
    }

    #[test]
    fn ludo_gets_a_tab_separated_list_and_its_only_picture() {
        let game = titled("ludo", "snes", "otter.sfc", "The \"Otter\": A & B");
        let game = with_media("ludo", game, MediaType::Cover, "png");
        let folder = format!(".local/share/ludo/thumbnails/{SNES}/Named_Snaps");
        assert_eq!(game.media[0].1, format!("{folder}/The \"Otter\"_ A _ B.png"));
        let mut card = Card::default();
        let out = card.update("ludo", Some("/home/ada"), &[game]);
        assert_eq!(paths(&out), [format!(".local/share/ludo/playlists/{SNES}.csv")]);
        let list = card.text(paths(&out)[0]);
        assert_eq!(list, "/home/ada/ROMs/snes/otter.sfc\t\"The \"\"Otter\"\": A & B\"\t0\n");
    }

    #[test]
    fn an_export_for_android_says_that_it_needs_the_name_of_the_card() {
        for root in [None, Some(""), Some("/Volumes/CARD"), Some(r"E:\")] {
            let error = refused("retroarch-android", root);
            assert!(error.contains("such as /storage/1A2B-3C4D"), "{error}");
        }
    }

    #[test]
    fn a_path_of_the_wrong_system_is_refused() {
        assert!(refused("retroarch-windows", Some("/Volumes/GAMES")).contains(r"D:\Games"));
        assert!(refused("retroarch-linux", Some(r"D:\Games")).contains("/home/ada"));
    }
}
