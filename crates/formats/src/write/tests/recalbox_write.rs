//! Recalbox's three ways to keep a library, by its card and `MetadataDescriptor.cpp`.

use super::*;

const LIST: &str = "roms/psx/gamelist.xml";
const INI: &str = "roms/psx/gamelist-userdata.ini";
const VERSIONS: [&str; 3] = ["recalbox-9", "recalbox-10.0", "recalbox-10.1"];
const VOYAGE: &str = "Sea/Voyage (EU).chd";

fn voyage(id: &str, fields: &[(Field, &str)]) -> ExportGame {
    game(id, "psx", VOYAGE, fields)
}

/// The game of the card's fixture, with artwork, and one without user data.
fn games(id: &str) -> [ExportGame; 2] {
    let mut voyage = voyage(
        id,
        &[
            (Field::Title, "Voyage"),
            (Field::Players, "1-2"),
            (Field::Favorite, "true"),
            (Field::PlayCount, "4"),
            (Field::PlayTime, "90"),
            (Field::LastPlayed, "2026-05-04T10:15:00"),
            (Field::Emulator, "libretro"),
            (Field::Core, "swanstation"),
        ],
    );
    for (kind, ext) in
        [(MediaType::Cover, "png"), (MediaType::Logo, "png"), (MediaType::Manual, "pdf")]
    {
        // Up to 10.0 there is no slot for the last two.
        if target(id).media.iter().any(|slot| slot.from.contains(&kind)) {
            voyage = with_media(id, voyage, kind, ext);
        }
    }
    [voyage, titled(id, "psx", "Orbit.chd", "Orbit")]
}

fn list(rest: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<gameList>\n\t<game>\n\t\t<path>Orbit.chd</path>\n\
         \t\t<name>Orbit</name>\n\t</game>\n\t<game>\n\t\t<path>Sea/Voyage (EU).chd</path>\n\
         \t\t<name>Voyage</name>\n\t\t<players>1-2</players>\n{rest}\t</game>\n</gameList>\n"
    )
}

#[test]
fn each_version_gets_its_own_files() {
    let user_data = "\t\t<favorite>true</favorite>\n\t\t<playcount>4</playcount>\n\
                     \t\t<timeplayed>90</timeplayed>\n\t\t<lastplayed>20260504T101500</lastplayed>\n\
                     \t\t<emulator>libretro</emulator>\n\t\t<core>swanstation</core>\n";
    let ini = "Sea/Voyage (EU).chd:favorite=true,playcount=4,timeplayed=90,\
               lastplayed=20260504T101500,emulator=libretro,core=swanstation\n";
    let thumbnail = "\t\t<thumbnail>media/boxes/Sea/Voyage (EU).png</thumbnail>\n";
    let since_10_1 = "\t\t<box>media/boxes/Sea/Voyage (EU).png</box>\n\
                      \t\t<logo>media/wheels/Sea/Voyage (EU).png</logo>\n\
                      \t\t<manual>media/manuals/Sea/Voyage (EU).pdf</manual>\n";
    let expected = [
        vec![(LIST, list(&format!("{user_data}{thumbnail}")))],
        vec![(INI, ini.to_string()), (LIST, list(thumbnail))],
        vec![(INI, ini.to_string()), (LIST, list(since_10_1))],
    ];
    for (id, expected) in VERSIONS.into_iter().zip(expected) {
        let mut card = Card::default();
        let out = card.update(id, None, &games(id));
        assert!(out.notes.is_empty(), "{id}: {:?}", out.notes);
        let written: Vec<_> =
            card.0.keys().map(|path| (path.as_str(), card.text(path).to_string())).collect();
        assert_eq!(written, expected, "{id}");
    }
}

#[test]
fn without_user_data_there_is_no_file_for_it() {
    for id in VERSIONS {
        let mut card = Card::default();
        card.update(id, None, &[titled(id, "psx", "Orbit.chd", "Orbit")]);
        assert_eq!(card.0.keys().collect::<Vec<_>>(), [LIST], "{id}");
    }
}

/// Another program's line ends, order, spacing and an unknown key.
const THEIRS: &str = "Mine.chd:favorite=true,ratio=4/3\r\n\r\nno colon\r\n\
                      Sea/Voyage (EU).chd:rotation=None,playcount=7,odd,core=pcsx_rearmed,x=1\r\n\
                      Other.chd:hidden=true";

#[test]
fn everything_of_the_person_stays_in_both_files() {
    let mine = "<?xml version=\"1.0\"?>\n<gameList>\n\t<!-- mine -->\n\t<game source=\"Recalbox\" \
                timestamp=\"9\">\n\t\t<path>./Mine.chd</path>\n\t\t<shelf>B2</shelf>\n\t</game>\n\
                \t<game source=\"Recalbox\" timestamp=\"8\">\n\t\t<path>Sea/Voyage (EU).chd</path>\n\
                \t\t<name>Old</name>\n\t\t<genreid>256</genreid>\n\t</game>\n</gameList>\n";
    for id in ["recalbox-10.0", "recalbox-10.1"] {
        let mut card = Card::with(&[(LIST, mine), (INI, THEIRS)]);
        let news = [
            (Field::Title, "Voyage"),
            (Field::Favorite, "true"),
            (Field::PlayCount, "4"),
            (Field::Emulator, "libretro"),
            (Field::Core, "swanstation"),
        ];
        let orbit = game(id, "psx", "Orbit.chd", &[(Field::Favorite, "true")]);
        card.update(id, None, &[voyage(id, &news), orbit]);
        let orbit = "\n\t<game>\n\t\t<path>Orbit.chd</path>\n\t\t<name>Orbit</name>\n\t</game>\n</gameList>";
        let list = mine.replace("Old", "Voyage").replace("\n</gameList>", orbit);
        assert_eq!(card.text(LIST), list, "{id}");
        let line = "Sea/Voyage (EU).chd:rotation=None,playcount=7,odd,core=swanstation,x=1,\
                    favorite=true,emulator=libretro\r\n";
        let start = THEIRS.split("Sea/").next().unwrap();
        let ini = format!("{start}{line}Other.chd:hidden=true\nOrbit.chd:favorite=true\n");
        assert_eq!(card.text(INI), ini, "{id}: the device's own play count stays");
    }
}

#[test]
fn files_without_news_keep_every_byte() {
    let id = "recalbox-10.1";
    let mut card = Card::with(&[(INI, THEIRS)]);
    card.update(id, None, &[voyage(id, &[(Field::Title, "Voyage"), (Field::PlayCount, "3")])]);
    assert_eq!(card.text(INI), THEIRS);
}

/// Lists of version 9 count until Recalbox saves them again.
#[test]
fn a_value_that_only_the_old_list_has_counts_as_the_devices() {
    let old = "<gameList><game><path>Sea/Voyage (EU).chd</path><name>Voyage</name>\
               <playcount>9</playcount><hidden>true</hidden></game></gameList>";
    let id = "recalbox-10.0";
    let mut card = Card::with(&[(LIST, old)]);
    card.update(id, None, &[voyage(id, &[(Field::PlayCount, "4"), (Field::Hidden, "true")])]);
    assert_eq!(card.0.len(), 1, "both files say the same already");
    card.update(id, None, &[voyage(id, &[(Field::PlayCount, "4"), (Field::Hidden, "false")])]);
    assert_eq!(card.text(LIST), old);
    assert_eq!(card.text(INI), "Sea/Voyage (EU).chd:hidden=false\n", "the INI file wins");
}

#[test]
fn a_choice_that_was_taken_back_leaves_the_file() {
    let id = "recalbox-10.1";
    let line = "Sea/Voyage (EU).chd:emulator=libretro,core=swanstation,ratio=4/3\n";
    let mut card = Card::with(&[(INI, line)]);
    let none = [(Field::Emulator, ""), (Field::Core, "")];
    card.update(id, None, &[voyage(id, &none)]);
    assert_eq!(card.text(INI), "Sea/Voyage (EU).chd:ratio=4/3\n");

    let mut card = Card::with(&[(INI, "Sea/Voyage (EU).chd:emulator=libretro\n")]);
    card.update(id, None, &[voyage(id, &none)]);
    assert_eq!(card.text(INI), "\n", "Recalbox takes an empty file for a broken one");
}

#[test]
fn what_the_file_has_no_form_for_is_reported_and_harms_no_other_value() {
    let id = "recalbox-10.1";
    let fields =
        [(Field::Title, "Voyage"), (Field::Favorite, "true"), (Field::LastPlayed, "4 May, 2026")];
    for (file, left, ini) in [
        (VOYAGE, "last played", Some("Sea/Voyage (EU).chd:favorite=true\n")),
        ("Voyage: Home.chd", "favorite, last played", None),
        (" Voyage.chd", "favorite, last played", None),
    ] {
        let mut card = Card::default();
        let game = game(id, "psx", file, &fields);
        let out = card.update(id, None, std::slice::from_ref(&game));
        assert_eq!(codes(&out), ["value-left-out"], "{file}");
        let text = format!("gamelist-userdata.ini can't hold its {left}.");
        assert_eq!(out.notes[0].text, text);
        assert_eq!(card.0.get(INI).map(|bytes| std::str::from_utf8(bytes).unwrap()), ini);
        assert_eq!(kept(target(id), &game, Field::LastPlayed), Kept::Nothing);
    }
    // Version 9 keeps it in the list, where a colon is a letter like any other.
    let old = game("recalbox-9", "psx", "Voyage: Home.chd", &[(Field::Favorite, "true")]);
    assert_eq!(kept(target("recalbox-9"), &old, Field::Favorite), Kept::Same);
}

#[test]
fn a_file_that_is_no_text_stays_and_is_named() {
    let id = "recalbox-10.0";
    let mut card = Card::default();
    let utf16 = b"\xff\xfea\0:\0\n\0".to_vec();
    card.0.insert(INI.into(), utf16.clone());
    let out = card.update(id, None, &games(id));
    assert_eq!(out.unreadable, [INI]);
    assert_eq!(card.0[INI], utf16);
}

#[test]
fn a_line_with_a_file_name_in_another_encoding_keeps_its_bytes() {
    let id = "recalbox-10.1";
    let theirs = b"P\xe9.chd:favorite=true\nSea/Voyage (EU).chd:ratio=4/3\n";
    let mut card = Card::default();
    card.0.insert(INI.into(), theirs.to_vec());
    let out = card.update(id, None, &[voyage(id, &[(Field::Favorite, "true")])]);
    assert!(out.unreadable.is_empty());
    let expected = [&theirs[..theirs.len() - 1], b",favorite=true\n"].concat();
    assert_eq!(card.0[INI], expected);
}

/// Recalbox uses an emulator only together with a core of its own.
#[test]
fn an_emulator_alone_gets_its_only_core_or_leaves_the_pair_of_the_device() {
    let pair = "Sea/Voyage (EU).chd:emulator=libretro,core=pcsx_rearmed\n";
    for id in ["recalbox-10.0", "recalbox-10.1"] {
        for core in [None, Some((Field::Core, ""))] {
            let chosen = |emulator| {
                let fields: Vec<_> =
                    [(Field::Emulator, emulator)].into_iter().chain(core).collect();
                voyage(id, &fields)
            };
            let mut card = Card::with(&[(INI, pair)]);
            let out = card.update(id, None, &[chosen("duckstation")]);
            let both = "Sea/Voyage (EU).chd:emulator=duckstation,core=duckstation\n";
            assert_eq!((card.text(INI), out.notes.len()), (both, 0), "{id}");

            let mut card = Card::with(&[(INI, pair)]);
            let game = chosen("libretro");
            let out = card.update(id, None, std::slice::from_ref(&game));
            assert_eq!((card.text(INI), codes(&out)), (pair, vec!["emulator-left-out"]), "{id}");
            assert_eq!(kept(target(id), &game, Field::Emulator), Kept::Nothing);
        }
    }
}

/// 10.0 keeps the choice in the file for user data, in each console folder.
#[test]
fn an_emulator_choice_that_someone_changed_in_the_user_data_stays_until_a_yes() {
    const KEY: &str = "psx/Sea/Voyage (EU).chd";
    for id in ["recalbox-10.0", "recalbox-10.1"] {
        let mut card = Card::default();
        let games = [voyage(id, &[(Field::Emulator, "duckstation")])];
        card.update(id, None, &games);
        let theirs = "Sea/Voyage (EU).chd:emulator=libretro,core=pcsx_rearmed\n";
        card.0.insert(INI.into(), theirs.into());
        let written = [(KEY.to_string(), "duckstation/duckstation".to_string())];
        let mut choices = Choices { written: written.into(), ..Choices::default() };
        let out = card.update_with(id, None, &games, &choices);
        assert_eq!((card.text(INI), &out.changed_there[0].path[..]), (theirs, INI), "{id}");
        assert_eq!(out.changed_there[0].there, "libretro/pcsx_rearmed", "{id}");

        choices.replace.insert(KEY.into());
        card.update_with(id, None, &games, &choices);
        let ours = "Sea/Voyage (EU).chd:emulator=duckstation,core=duckstation\n";
        assert_eq!(card.text(INI), ours, "{id}");

        // Not chosen any more.
        choices.replace.clear();
        let out = card.update_with(id, None, &[voyage(id, &[])], &choices);
        assert!(!card.text(INI).contains("duckstation"), "{id}: {}", card.text(INI));
        assert!(out.changed_there.is_empty(), "{id}");
    }
}

#[test]
fn several_regions_are_written_in_the_form_that_recalbox_reads() {
    for id in VERSIONS {
        let mut card = Card::default();
        card.update(id, None, &[voyage(id, &[(Field::Region, "USA; Europe")])]);
        assert!(card.text(LIST).contains("<region>us,eu</region>"), "{id}: {}", card.text(LIST));
    }
}

/// `Regions.cpp` of 9.2.3 lacks codes that 10.0 has.
#[test]
fn version_9_leaves_out_and_reports_the_regions_that_it_does_not_know() {
    let newer = [
        ("Argentina", "ar"),
        ("Austria", "at"),
        ("Belgium", "be"),
        ("Hong Kong", "hk"),
        ("Ireland", "ie"),
        ("Mexico", "mx"),
        ("Singapore", "sg"),
        ("South Africa", "za"),
        ("Switzerland", "ch"),
        ("Taiwan", "tw"),
        ("Ukraine", "ua"),
    ];
    for id in VERSIONS {
        let check = |region: &str, written: Option<&str>, expected: Kept| {
            let game = voyage(id, &[(Field::Region, region)]);
            assert_eq!(kept(target(id), &game, Field::Region), expected, "{id} {region}");
            let mut card = Card::default();
            card.update(id, None, &[game]);
            let tag = written.map(|codes| format!("<region>{codes}</region>"));
            let list = card.text(LIST);
            assert!(list.contains(tag.as_deref().unwrap_or("<name>")), "{id} {region}: {list}");
            assert_eq!(list.contains("<region>"), tag.is_some(), "{id} {region}: {list}");
        };
        let is_9 = id == "recalbox-9";
        for (name, code) in newer {
            let (codes, both) = (format!("us,{code}"), format!("USA; {name}"));
            if is_9 {
                check(name, None, Kept::Nothing);
                check(&both, Some("us"), Kept::As("USA".into()));
            } else {
                check(name, Some(code), Kept::Same);
                check(&both, Some(&codes), Kept::Same);
            }
        }
        check("Scandinavia", None, Kept::Nothing);
        check("USA; Europe", Some("us,eu"), Kept::Same);
    }
}

#[test]
fn a_game_that_the_list_names_by_its_absolute_path_keeps_what_the_device_counted() {
    let old = "<gameList><game><path>/recalbox/share/roms/psx/Sea/Voyage (EU).chd</path>\
               <name>Voyage</name><playcount>9</playcount></game></gameList>";
    let id = "recalbox-10.1";
    let mut card = Card::with(&[(LIST, old)]);
    card.update(id, None, &[voyage(id, &[(Field::PlayCount, "4")])]);
    assert_eq!((card.0.len(), card.text(LIST)), (1, old));
}

#[test]
fn version_9_says_that_the_user_data_of_a_newer_one_stays() {
    let game = voyage("recalbox-9", &[(Field::Favorite, "true")]);
    for (ini, expected) in [(THEIRS, vec!["unused-user-data"]), ("\n", vec![])] {
        let mut card = Card::with(&[(INI, ini)]);
        let out = card.update("recalbox-9", None, std::slice::from_ref(&game));
        assert_eq!((codes(&out), card.text(INI)), (expected, ini));
    }
}
