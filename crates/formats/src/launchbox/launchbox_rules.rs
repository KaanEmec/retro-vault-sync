use super::*;
use crate::{names, rules};
use std::collections::HashSet;

/// `es_de` and `launchbox_platform` of the platform ID table in the research notes, whose
/// LaunchBox names come from RomM's list.
const ID_TABLE: &str = include_str!("../../tests/data/launchbox-platform-ids.tsv");

/// The constants of `ImageTypes` in LaunchBox's plugin API, as folder names.
#[rustfmt::skip]
const API_IMAGE_TYPES: [&str; 50] = [
    "Box - Front", "Box - Front - Reconstructed", "Box - Back", "Box - Back - Reconstructed",
    "Box - 3D", "Box - Spine", "Box - Full", "Advertisement Flyer - Front",
    "Advertisement Flyer - Back", "Arcade - Cabinet", "Arcade - Circuit Board",
    "Arcade - Control Panel", "Arcade - Controls Information", "Arcade - Marquee", "Banner",
    "Cart - Front", "Cart - Back", "Cart - 3D", "Clear Logo", "Disc", "Fanart - Box - Front",
    "Fanart - Box - Back", "Fanart - Cart - Front", "Fanart - Cart - Back", "Fanart - Background",
    "Fanart - Disc", "Screenshot - Gameplay", "Screenshot - Game Title",
    "Screenshot - Game Select", "Screenshot - Game Over", "Screenshot - High Scores",
    "Steam Banner", "Steam Poster", "Steam Screenshot", "GOG Screenshot", "GOG Poster",
    "Epic Games Poster", "Epic Games Background", "Epic Games Screenshot", "Origin Poster",
    "Origin Background", "Origin Screenshot", "Uplay Background", "Uplay Thumbnail",
    "Amazon Background", "Amazon Screenshot", "Amazon Poster", "Icon", "Square", "Poster",
];

fn id(system: Option<&System>) -> Option<&str> {
    system.map(|s| s.id)
}

#[test]
fn every_platform_of_the_id_table_leads_to_one_console_or_a_reason() {
    let pairs = ID_TABLE.lines().skip(1).map(|line| line.split_once('\t').unwrap());
    let mut count = 0;
    for (es_de, name) in pairs {
        count += 1;
        let row = platform(name).unwrap_or_else(|| panic!("{name} ({es_de}) is not in the table"));
        let Some(system) = row.system else {
            assert!(!row.note.is_empty(), "{name} has neither a console nor a reason");
            assert_eq!(super::system(name, None), None, "{name}");
            continue;
        };
        assert_eq!(id(super::system(name, None)), Some(system), "{name}");
        // The vault's own console for the ES-DE name. Where LaunchBox's platform means another
        // one, the note names it.
        if let Some(own) = systems::find(es_de).filter(|own| own.id != system) {
            assert!(
                row.note.contains(own.id),
                "{name}: {es_de} is {}, the note must say so",
                own.id
            );
        }
    }
    assert_eq!(count, 154);
}

#[test]
fn every_row_names_a_vault_console_or_says_why() {
    let mut seen = HashSet::new();
    for row in platforms() {
        assert!(seen.insert(row.name.to_lowercase()), "{} twice", row.name);
        assert_eq!(row.name, row.name.trim());
        match row.system {
            Some(id) => assert!(systems::get(id).is_some(), "{}: no console {id}", row.name),
            None => assert!(!row.note.is_empty(), "{} gives no reason", row.name),
        }
    }
    assert_eq!(platforms().len(), 164);
}

#[test]
fn a_renamed_platform_is_found_by_its_scrape_as_then_by_its_name() {
    let snes = Some("Super Nintendo Entertainment System");
    assert_eq!(id(system("My SNES Hacks", snes)), Some("snes"));
    assert_eq!(id(system("My SNES Hacks", None)), None);
    assert_eq!(id(system("Sega Genesis", Some(""))), Some("megadrive"));
    // Another case, spaces, an `&` escaped twice, and names the vault knows as folder names.
    assert_eq!(id(system("sony  PlayStation ", None)), Some("psx"));
    assert_eq!(id(system("Nintendo Game &amp; Watch", None)), Some("gameandwatch"));
    assert_eq!(id(system("Sega Mega Drive", None)), Some("megadrive"));
    assert_eq!(id(system("Super Famicom", None)), Some("snes"));
    // A row without a console is asked, also where a folder name would mean another console.
    assert_eq!(id(system("Magnavox Odyssey", None)), None);
    assert_eq!(id(system("Pinball", None)), None);
    assert_eq!(id(system("Pinball", Some("Pinball"))), None);
    assert_eq!(id(system("Arcade", Some("Pinball"))), Some("arcade"));
}

#[test]
fn launchbox_s_alternate_names_are_found_without_asking() {
    assert_eq!(ALTERNATES.len(), 431);
    assert!(ALTERNATES.iter().all(|[platform, name, _]| !platform.is_empty() && !name.is_empty()));
    assert_eq!(alternate("ms xbox").unwrap()[0], "Microsoft Xbox");
    assert_eq!(id(system("MS Xbox", None)), Some("xbox"));
    assert_eq!(id(system("Studio II", None)), Some("studio2"));
    assert_eq!(id(system("NEC PC Engine", None)), Some("pcengine"));
    assert_eq!(id(system("My Games", Some("PSX"))), Some("psx"));
    // LaunchBox's own name comes before an alternate of another platform.
    assert_eq!(id(system("Nintendo 64", None)), Some("n64"));
    // An alternate of two platforms is no answer.
    assert_eq!(alternate("NES/Famicom"), None);
    // For a loose alternate the table has the right console.
    assert_eq!(alternate("MSX 2").unwrap()[0], "Microsoft MSX");
    let loose = [("MSX 2", "msx2"), ("MSX 2+", "msx2"), ("Videopac+", "videopacplus")];
    for (name, console) in loose {
        assert_eq!(id(system(name, None)), Some(console), "{name}");
    }
}

/// LaunchBox lists these under a platform that is another console in the vault, or under one of
/// several that they could mean.
#[test]
fn an_alternate_name_of_another_console_leads_to_that_one_or_is_asked() {
    for name in ["Tandy TRS-80 Color Computer", "Tandy TRS-80 Color", "TRS-80 Color Computer"] {
        assert_eq!(id(system(name, None)), Some("coco"), "{name}");
    }
    assert_eq!(id(system("TRS-80", None)), Some("trs-80"));
    for name in ["Windows 3.1", "Microsoft Windows 3.11", "win16", "Windows 3.X"] {
        assert_eq!(id(system(name, None)), Some("windows3x"), "{name}");
    }
    for name in ["95", "98", "ME"] {
        assert_eq!(id(system(&format!("Windows {name}"), None)), Some("windows9x"), "{name}");
        let long = format!("Microsoft Windows {name}");
        assert_eq!(id(system(&long, None)), Some("windows9x"), "{name}");
    }
    assert_eq!(id(system("Windows XP", None)), Some("windows"));
    for name in ["Super Game Boy", "Nintendo Super Game Boy", "Nintendo Super Gameboy"] {
        assert_eq!(id(system(name, None)), Some("sgb"), "{name}");
    }
    for name in ["ArcadePC", "CD", "Nintendo", "Atari", "Commodore", "Philips", "Tandy", "Amstrad"]
    {
        assert_eq!(id(system(name, None)), None, "{name}");
    }
    for [_, name, console] in ALTERNATES.iter().filter(|row| !row[2].is_empty()) {
        assert!(*console == "ask" || systems::get(console).is_some(), "{name}: {console}");
    }
}

/// The folder table is built from `platforms.tsv` by a script.
#[test]
fn an_export_uses_launchbox_s_own_name() {
    let set = systems::folders("launchbox").unwrap();
    let folder = |system: &str| set.for_system(system).unwrap().name;
    assert_eq!(folder("psx"), "Sony Playstation");
    assert_eq!(folder("neogeo"), "SNK Neo Geo AES");
    assert_eq!(folder("msx2"), "Microsoft MSX2");
    assert_eq!(folder("megadrive"), "Sega Genesis");
    assert_eq!(folder("dragon32"), "Dragon 32_64");
    assert_eq!(folder("cps2"), "Arcade");
    assert_eq!(folder("sgb"), "Nintendo Game Boy");
    for console in systems::all() {
        let known = platforms().iter().find(|platform| platform.system == Some(console.id));
        let own = set.for_system(console.id).unwrap();
        match known {
            Some(platform) => assert_eq!(own.name, file_name(platform.name)),
            // LaunchBox takes a platform of any name, and an import finds the console again.
            None if own.note.is_empty() => {
                assert_eq!(own.name, file_name(console.name));
                let found = system(console.name, None).map(|found| found.id);
                assert_eq!(found, Some(console.id));
            }
            None => {}
        }
    }
}

#[test]
fn no_image_type_is_without_a_vault_kind_or_other() {
    let table: HashSet<&str> = IMAGES.iter().map(|(name, _)| *name).collect();
    let api: HashSet<&str> = API_IMAGE_TYPES.into_iter().collect();
    assert_eq!(table, api);
    assert_eq!(IMAGES.len(), API_IMAGE_TYPES.len());
    assert_eq!(image_kind("Box - Front"), MediaType::Cover);
    assert_eq!(image_kind("box - front - reconstructed"), MediaType::Cover);
    assert_eq!(image_kind("Screenshot - Game Title"), MediaType::TitleScreen);
    assert_eq!(image_kind("Screenshot - High Scores"), MediaType::Screenshot);
    assert_eq!(image_kind("Disc"), MediaType::PhysicalMedia);
    assert_eq!(image_kind("Clear Logo"), MediaType::Logo);
    assert_eq!(image_kind("Arcade - Marquee"), MediaType::Marquee);
    assert_eq!(image_kind("Fanart - Background"), MediaType::Fanart);
    assert_eq!(image_kind("Box - Spine"), MediaType::Other);
    assert_eq!(image_kind("A type from a later version"), MediaType::Other);
}

#[test]
fn an_export_puts_each_kind_into_launchbox_s_main_type() {
    let target = rules::get("launchbox").unwrap();
    for kind in MediaType::ALL {
        let slot = target.media.iter().find(|slot| slot.from == [*kind]);
        let image = IMAGES.iter().find(|(_, of_type)| of_type == kind).map(|(name, _)| *name);
        match kind {
            MediaType::Video => assert_eq!(slot.unwrap().name, "Videos"),
            MediaType::Manual => assert_eq!(slot.unwrap().name, "Manuals"),
            // Only what LaunchBox doesn't show is among the others.
            MediaType::Other => assert!(slot.is_none()),
            _ => {
                assert_eq!(slot.map(|slot| slot.name.as_str()), image, "{kind}");
                let folder =
                    image.map(|image| format!("Images/{{folder}}/{image}/{{title}}-01.{{ext}}"));
                assert_eq!(slot.map(|slot| slot.path.clone()), folder, "{kind}");
            }
        }
    }
}

#[test]
fn videos_are_kept_by_their_folder() {
    assert_eq!(video_kind(""), MediaType::Video);
    assert_eq!(video_kind("Trailer"), MediaType::Video);
    assert_eq!(video_kind("recordings"), MediaType::Video);
    assert_eq!(video_kind("Marquee"), MediaType::Other);
}

#[test]
fn every_region_folder_has_a_vault_region() {
    assert_eq!(REGIONS.len(), 27);
    for [folder, region] in REGIONS.iter() {
        let parsed = names::parse(&format!("Voyage ({region})"), false).fields();
        let known = parsed.get(&Field::Region).map(String::as_str) == Some(*region);
        assert!(known || folder == region, "{folder} gives {region}, which the vault doesn't know");
        assert_eq!(super::region(&folder.to_uppercase()), Some(*region));
    }
    assert_eq!(region("North America"), Some("USA"));
    assert_eq!(region("United Kingdom"), Some("UK"));
    assert_eq!(region("The Netherlands"), Some("Netherlands"));
    assert_eq!(region("Thailand"), Some("Thailand"));
    assert_eq!(region("Old"), None);
    assert_eq!(region_folder("USA"), Some("North America"));
    assert_eq!(region_folder("Netherlands"), Some("Holland"));
    assert_eq!(region_folder("Taiwan"), None);
}

#[test]
fn a_title_becomes_a_file_name_with_a_number() {
    assert_eq!(file_name("Ultima V: Rise"), "Ultima V_ Rise");
    assert_eq!(file_name("Who? / What*"), "Who_ _ What_");
    assert_eq!(file_name("A<>B\"C|D\\E\u{7}"), "A_B_C_D_E_");
    assert_eq!(file_name("  Rock 'n' Roll  "), "Rock _n_ Roll");
    assert_eq!(file_name("Café & Co."), "Café & Co.");
}

#[test]
fn a_media_file_name_gives_its_number() {
    assert_eq!(split_number("Vampire_s Voyage_ Dawn-01"), ("Vampire_s Voyage_ Dawn", Some(1)));
    assert_eq!(split_number("Orbit-123"), ("Orbit", Some(123)));
    assert_eq!(split_number("Orbit"), ("Orbit", None));
    assert_eq!(split_number("Orbit-"), ("Orbit-", None));
    assert_eq!(split_number("-01"), ("-01", None));
    assert_eq!(split_number("Half-Life"), ("Half-Life", None));
}

#[test]
fn each_record_names_its_game_with_its_own_spelling() {
    let find = |name| RECORDS.iter().find(|r| r.name == name).unwrap();
    assert_eq!(find("Game").id, Some("ID"));
    assert_eq!(find("AdditionalApplication").id, Some("Id"));
    assert_eq!(find("AdditionalApplication").game, Some("GameID"));
    assert_eq!(find("AdditionalApplication").emulator, Some("EmulatorId"));
    assert_eq!(find("AlternateName").game, Some("GameID"));
    assert_eq!(find("GameControllerSupport").game, Some("GameId"));
    assert_eq!(find("PlaylistGame").game, Some("GameId"));
    assert_eq!(find("Game").emulator, Some("Emulator"));
    let fields: HashSet<Field> = GAME_FIELDS.iter().map(|(_, field, _)| *field).collect();
    for field in [Field::Title, Field::Rating, Field::AgeRating, Field::PlayTime, Field::Hidden] {
        assert!(fields.contains(&field), "{field}");
    }
    assert!(
        GAME_FIELDS.iter().any(|(name, field, _)| *name == "Rating" && *field == Field::AgeRating)
    );
}
