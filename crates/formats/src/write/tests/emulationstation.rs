use super::*;
use crate::gamelist::{self, Dialect};

fn entry(id: &str, card: &Card, path: &str, file: &str) -> gamelist::Entry {
    let list = gamelist::read(&card.0[path], Dialect::of(&target(id).product)).unwrap();
    let mut found = list.entries.into_iter().filter(|entry| entry.file == file);
    let entry = found.next().unwrap_or_else(|| panic!("no {file} in {path}"));
    assert!(found.next().is_none(), "{file} is there twice");
    entry
}

mod batocera_write {
    use super::*;

    const LIST: &str = "roms/psx/gamelist.xml";
    const CARD: &str = r#"<gameList>
	<game id="99001" source="ScreenScraper.fr">
		<path>./Sea/Voyage (EU).cue</path><name>Voyage</name><region>eu</region><lang>en,fr</lang>
		<image>./images/Voyage (EU)-image.png</image><thumbnail>./images/Voyage (EU)-thumb.png</thumbnail>
		<gametime>125</gametime><shelf>B2</shelf>
		<scrap name="ScreenScraper" date="20260504T101500"/>
	</game>
</gameList>
"#;

    fn voyage(fields: &[(Field, &str)]) -> ExportGame {
        game("batocera", "psx", "Sea/Voyage (EU).cue", fields)
    }

    #[test]
    fn the_cards_own_list_keeps_everything_but_the_title() {
        let mut card = Card::with(&[(LIST, CARD)]);
        card.update("batocera", None, &[voyage(&[(Field::Title, "The Voyage")])]);
        assert_eq!(card.text(LIST), CARD.replace("<name>Voyage<", "<name>The Voyage<"));
    }

    #[test]
    fn games_with_the_same_name_in_two_folders_have_two_pictures() {
        let games = ["Sea/Orbit.chd", "Sky/Orbit.chd"].map(|file| {
            let game = titled("batocera", "psx", file, "Orbit");
            with_media("batocera", game, MediaType::Cover, "png")
        });
        let mut card = Card::default();
        let out = card.update("batocera", None, &games);
        assert!(out.notes.is_empty());
        let picture = |file| entry("batocera", &card, LIST, file).media;
        assert_eq!(picture("Sea/Orbit.chd")[0].1, "images/Sea/Orbit-thumb.png");
        assert_eq!(picture("Sky/Orbit.chd")[0].1, "images/Sky/Orbit-thumb.png");
    }

    #[test]
    fn games_that_differ_only_in_their_type_get_the_type_into_the_picture_name() {
        let target = target("batocera");
        let slot = target.media.iter().find(|slot| slot.name == "thumbnail").unwrap();
        let place = |file: &str, shared| {
            media_place(target, slot, &game("batocera", "psx", file, &[]), "png", shared)
        };
        assert_eq!(place("Orbit.chd", false), "roms/psx/images/Orbit-thumb.png");
        assert_eq!(place("Orbit.chd", true), "roms/psx/images/Orbit.chd-thumb.png");
        assert_eq!(place("Orbit.pbp", true), "roms/psx/images/Orbit.pbp-thumb.png");
    }

    #[test]
    fn a_pending_edit_is_in_the_new_list_if_it_belongs_to_this_one() {
        let recovery = "system/configs/emulationstation/recovery/psx/Voyage.xml";
        for (size, play_time) in [(CARD.len(), "300"), (CARD.len() + 1, "125")] {
            let edit = format!(
                "<gameList parentHash=\"{size}\"><game><path>./Sea/Voyage (EU).cue</path><gametime>300</gametime></game></gameList>"
            );
            let mut card = Card::with(&[(LIST, CARD), (recovery, &edit)]);
            card.update("batocera", None, &[voyage(&[(Field::Title, "The Voyage")])]);
            let entry = entry("batocera", &card, LIST, "Sea/Voyage (EU).cue");
            assert_eq!(entry.fields[&Field::PlayTime], play_time);
            assert_eq!(entry.fields[&Field::Title], "The Voyage");
        }
    }

    const CONF: &str = "# My settings\nglobal.retroachievements.password=moss=1\n;psx.core=old\npsx[\"Drift.chd\"].ratio=4/3\nwifi.key=a b";

    #[test]
    fn an_emulator_is_a_new_line_and_every_old_line_stays() {
        let mut card = Card::with(&[("system/batocera.conf", CONF)]);
        let choice = [(Field::Emulator, "libretro"), (Field::Core, "swanstation")];
        let mut game = voyage(&choice);
        game.entry = "Sea/Voyage #1 = EU.cue".into();
        let out = card.update("batocera", None, &[game]);
        assert!(out.notes.is_empty(), "{:?}", out.notes);
        let expected = format!(
            "{CONF}\npsx[\"Voyage 1  EU.cue\"].core=swanstation\npsx[\"Voyage 1  EU.cue\"].emulator=libretro\n"
        );
        assert_eq!(card.text("system/batocera.conf"), expected);
        assert!(!card.text(LIST).contains("<core>"));
    }

    #[test]
    fn a_changed_choice_replaces_its_own_line_and_a_cleared_one_is_automatic() {
        let line = "psx[\"Voyage (EU).cue\"].core=";
        for (core, new) in [("swanstation", "swanstation"), ("", "auto")] {
            let conf = format!("a=1\r\n{line}pcsx_rearmed\r\nb=2\r\n");
            let mut card = Card::with(&[("system/batocera.conf", &conf)]);
            card.update("batocera", None, &[voyage(&[(Field::Core, core)])]);
            let text = card.text("system/batocera.conf");
            assert!(text.starts_with(&format!("a=1\r\n{line}{new}\r\nb=2\r\n")), "{text}");
        }
    }

    #[test]
    fn without_a_settings_file_the_device_has_to_make_its_own_first() {
        let out =
            Card::default().update("batocera", None, &[voyage(&[(Field::Core, "swanstation")])]);
        assert_eq!(paths(&out), [LIST]);
        assert_eq!(codes(&out), ["settings-file-missing"]);
    }

    #[test]
    fn a_list_in_the_settings_folder_stays_the_one_in_use() {
        let old = "system/configs/emulationstation/gamelists/psx/gamelist.xml";
        let mut card = Card::with(&[(old, CARD)]);
        assert_eq!(paths(&card.update("batocera", None, &[voyage(&[(Field::Title, "V")])])), [old]);
    }
}

mod knulli_write {
    use super::*;

    const LIST: &str = "roms/segacd/gamelist.xml";
    const CARD: &str = "<gameList>\n  <game>\n    <path>./Voyage.m3u</path>\n    <name>Voyage: Collector's Cut</name>\n    <image>./images/Voyage-image.png</image>\n    <favorite>true</favorite>\n    <x-shelf>B2</x-shelf>\n  </game>\n</gameList>\n";

    #[test]
    fn the_cards_list_takes_its_pending_edit_and_keeps_its_own_tags() {
        let edit = format!(
            "<gameList parentHash=\"{}\"><game><path>./Voyage.m3u</path><playcount>3</playcount></game></gameList>",
            CARD.len()
        );
        let recovery = "system/configs/emulationstation/recovery/segacd/Voyage.xml";
        let mut card = Card::with(&[(LIST, CARD), (recovery, &edit)]);
        card.update("knulli", None, &[titled("knulli", "segacd", "Voyage.m3u", "Voyage")]);
        let entry = entry("knulli", &card, LIST, "Voyage.m3u");
        assert_eq!(entry.fields[&Field::Title], "Voyage");
        assert_eq!(entry.fields[&Field::PlayCount], "3");
        assert_eq!(entry.fields[&Field::Favorite], "true");
        assert_eq!(entry.extra, [("x-shelf".to_string(), "B2".to_string())]);
    }

    #[test]
    fn a_sega_cd_game_has_another_folder_on_knulli_than_on_batocera() {
        for (id, folder) in [("knulli", "segacd"), ("batocera", "megacd")] {
            let game = titled(id, "segacd", "Voyage.m3u", "Voyage");
            let out = Card::default().update(id, None, &[game]);
            assert_eq!(paths(&out), [format!("roms/{folder}/gamelist.xml")]);
        }
    }

    #[test]
    fn a_cover_still_matches_a_game_one_folder_deep() {
        let game = titled("knulli", "segacd", "Sea/Voyage.chd", "Voyage");
        let game = with_media("knulli", game, MediaType::Cover, "png");
        let mut card = Card::default();
        card.update("knulli", None, &[game]);
        let media = entry("knulli", &card, LIST, "Sea/Voyage.chd").media;
        assert_eq!(media, [("thumbnail".into(), "images/Sea/Voyage-thumb.png".into())]);
        assert!(target("knulli").steps[0].contains("Update gamelists"));
    }

    #[test]
    fn an_emulator_goes_into_knullis_own_settings_file() {
        let choice = [(Field::Emulator, "libretro"), (Field::Core, "swanstation")];
        let mut card = Card::with(&[("system/knulli.conf", "")]);
        card.update("knulli", None, &[game("knulli", "psx", "Voyage.chd", &choice)]);
        assert!(card.text("system/knulli.conf").contains("psx[\"Voyage.chd\"].core=swanstation\n"));
    }
}

mod retrobat_write {
    use super::*;

    const LIST: &str = "roms/psx/gamelist.xml";

    fn choice(entry: &str, emulator: &str, core: &str) -> ExportGame {
        game("retrobat", "psx", entry, &[(Field::Emulator, emulator), (Field::Core, core)])
    }

    #[test]
    fn the_cards_list_is_unchanged_when_nothing_changed() {
        let old = "<gameList><game><path>./Voyage (EU).cue</path><name>Voyage</name>\n<thumbnail>.\\images\\Voyage (EU)-thumb.png</thumbnail><emulator>duckstation</emulator></game></gameList>";
        let mut card = Card::with(&[(LIST, old)]);
        let mut game = choice("Voyage (EU).cue", "duckstation", "");
        game.fields.insert(Field::Title, "Voyage".into());
        let game = with_media("retrobat", game, MediaType::Cover, "png");
        card.update("retrobat", None, &[game]);
        assert_eq!(card.text(LIST), old);
    }

    #[test]
    fn only_pairs_that_retrobat_lists_are_written() {
        let mut card = Card::default();
        let out = card.update(
            "retrobat",
            None,
            &[
                choice("A.chd", "libretro", "swanstation"),
                choice("B.chd", "libretro", "moss"),
                choice("C.chd", "duckstation", "swanstation"),
                choice("D.chd", "", "swanstation"),
                choice("E.chd", "duckstation", "duckstation"),
            ],
        );
        let emulator = |file| {
            let fields = entry("retrobat", &card, LIST, file).fields;
            (fields.get(&Field::Emulator).cloned(), fields.get(&Field::Core).cloned())
        };
        let pair = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
        assert_eq!(emulator("A.chd"), pair("libretro", "swanstation"));
        assert_eq!(emulator("B.chd"), (None, None));
        assert_eq!(emulator("C.chd"), (None, None));
        assert_eq!(emulator("D.chd"), pair("libretro", "swanstation"));
        assert_eq!(emulator("E.chd"), pair("duckstation", "duckstation"));
        assert_eq!(codes(&out), ["emulator-left-out", "emulator-left-out"]);
        assert!(out.notes[0].text.contains("libretro with moss"));
    }

    #[test]
    fn an_emulator_that_refuses_the_file_type_is_left_out() {
        let mut card = Card::default();
        let games = [choice("A.chd", "mednafen", "psx"), choice("B.cue", "mednafen", "psx")];
        let out = card.update("retrobat", None, &games);
        assert!(!entry("retrobat", &card, LIST, "A.chd").fields.contains_key(&Field::Emulator));
        assert_eq!(entry("retrobat", &card, LIST, "B.cue").fields[&Field::Emulator], "mednafen");
        assert_eq!(out.notes[0].text, "mednafen with psx doesn't open .chd files.");
    }

    #[test]
    fn game_and_watch_goes_to_the_folder_that_is_there() {
        for folder in ["gw", "gameandwatch"] {
            let mut game = titled("retrobat", "gameandwatch", "Otter.mgw", "Otter");
            assert_eq!(game.folder, "gameandwatch");
            game.folder = folder.into();
            let out = Card::default().update("retrobat", None, &[game]);
            assert_eq!(paths(&out), [format!("roms/{folder}/gamelist.xml")]);
        }
    }
}

mod retropie_write {
    use super::*;

    const HOME: &str = ".emulationstation/gamelists/psx/gamelist.xml";

    #[test]
    fn a_list_in_the_home_folder_is_updated_and_none_appears_beside_the_games() {
        let old = "<gameList>\n\t<game><path>Voyage (EU).chd</path><name>Voyage</name><players>2</players><favorite>true</favorite></game>\n</gameList>\n";
        let mut card = Card::with(&[(HOME, old)]);
        let fields = [(Field::Title, "The Voyage"), (Field::Players, "1-4")];
        let game = game("retropie", "psx", "Voyage (EU).chd", &fields);
        let out = card.update("retropie", None, &[game]);
        assert_eq!(paths(&out), [HOME]);
        let new = old.replace("<name>Voyage<", "<name>The Voyage<").replace(">2<", ">4<");
        assert_eq!(card.text(HOME), new);
        let rule = target("retropie").field(Field::Players).unwrap();
        assert_eq!(rule.changed.as_deref(), Some("only the highest number"));
    }

    /// The choice is outside the home folder, so it is reported as lost.
    #[test]
    fn an_emulator_is_not_written() {
        let choice = [(Field::Emulator, "lr-beta"), (Field::Core, "moss")];
        let mut card = Card::default();
        let out = card.update("retropie", None, &[game("retropie", "psx", "Voyage.chd", &choice)]);
        assert!(!card.text(paths(&out)[0]).contains("lr-beta"));
        assert_eq!(out.files.len(), 1);
        assert!(target("retropie").field(Field::Emulator).is_none());
    }

    #[test]
    fn a_disc_beside_its_playlist_is_hidden() {
        let games = [
            titled("retropie", "psx", "Voyage.m3u", "Voyage"),
            game("retropie", "psx", "Voyage (Disc 1).chd", &[(Field::Hidden, "true")]),
        ];
        let mut card = Card::default();
        let path = "RetroPie/roms/psx/gamelist.xml";
        card.update("retropie", None, &games);
        let disc = entry("retropie", &card, path, "Voyage (Disc 1).chd");
        assert_eq!(disc.fields[&Field::Hidden], "true");
        assert!(!entry("retropie", &card, path, "Voyage.m3u").fields.contains_key(&Field::Hidden));
    }
}

const ARKOS_CARD: &str = "<gameList>\n  <game><path>./Voyage.m3u</path><name>Voyage</name>\n    <image>./images/Voyage-image.png</image><players>1-2</players><governor>performance</governor></game>\n  <game><path>./Voyage (Disc 1).chd</path><name>Voyage (Disc 1)</name><hidden>true</hidden></game>\n</gameList>\n";

mod arkos_write {
    use super::*;

    #[test]
    fn the_cards_list_keeps_the_governor_and_its_hidden_disc() {
        for id in ["arkos", "darkos"] {
            let mut card =
                Card::with(&[("psx/gamelist.xml", ARKOS_CARD), ("psx/Voyage.srm", "save")]);
            let fields = [(Field::Title, "The Voyage"), (Field::Series, "Sea")];
            let out = card.update(id, None, &[game(id, "psx", "Voyage.m3u", &fields)]);
            assert_eq!(paths(&out), ["psx/gamelist.xml"], "no roms folder and no save");
            let new = ARKOS_CARD.replace("<name>Voyage<", "<name>The Voyage<");
            assert_eq!(card.text("psx/gamelist.xml"), new, "{id}");
        }
    }

    #[test]
    fn only_an_emulator_of_the_firmware_is_written() {
        let choice = |entry, core| {
            game("arkos", "psx", entry, &[(Field::Emulator, "retroarch"), (Field::Core, core)])
        };
        let mut card = Card::default();
        let games = [choice("A.chd", "swanstation"), choice("B.chd", "moss")];
        let out = card.update("arkos", None, &games);
        assert_eq!(card.text("psx/gamelist.xml").matches("<core>swanstation</core>").count(), 1);
        assert_eq!(codes(&out), ["emulator-left-out"]);
    }
}

mod elec_write {
    use super::*;

    #[test]
    fn the_arkos_game_goes_to_each_familys_folder_without_a_governor() {
        for (id, folder) in [("rocknix", "roms/psx"), ("amberelec", "psx"), ("emuelec", "psx")] {
            let fields = [(Field::Title, "Voyage"), (Field::Players, "1-2")];
            let game = game(id, "psx", "Voyage.m3u", &fields);
            let game = with_media(id, game, MediaType::Mix, "png");
            assert_eq!(game.media[0].1, format!("{folder}/images/Voyage-image.png"));
            let mut card = Card::default();
            let path = format!("{folder}/gamelist.xml");
            assert_eq!(paths(&card.update(id, None, &[game])), [path.as_str()], "{id}");
            let list = card.text(&path);
            assert!(list.contains("<image>./images/Voyage-image.png</image>"), "{id}: {list}");
            assert!(!list.contains("governor") && !list.contains("hidden"), "{id}");
        }
    }
}
