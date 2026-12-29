//! The rule files of the small handheld firmwares.

use formats::model::{Field, MediaType};
use formats::rules::{DiscLayout, Target, Writer};
use std::collections::BTreeSet;

const IDS: [&str; 14] = [
    "onion",
    "miyoo-stock",
    "trimui",
    "crossmix",
    "spruceos",
    "allium",
    "koriki",
    "anbernic-stock",
    "garlicos",
    "minui",
    "nextui",
    "myminui",
    "pakui",
    "muos",
];

fn load(id: &str) -> Target {
    let path = format!("{}/../../data/rules/{id}.toml", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    Target::parse(id, &text).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_handheld_rule_file_parses_and_is_untried() {
    for id in IDS {
        let target = load(id);
        assert_eq!(target.folders, id);
        assert_eq!(target.runs_on, ["card"], "{id}");
        assert!(target.tried.is_none(), "{id}");
        assert!(!target.detect.is_empty(), "{id}");
        assert!(target.sources.iter().all(|link| link.starts_with("https://")), "{id}");
    }
}

#[test]
fn onion_gives_the_folders_art_and_refresh_of_its_card() {
    let onion = load("onion");
    assert_eq!(onion.writer, Writer::ImgsFolder);
    assert_eq!(onion.roms.path, "Roms/{folder}");
    assert_eq!(onion.roms.discs, DiscLayout::Hidden);
    assert!(!onion.roms.subfolders);
    assert_eq!(onion.bios.as_deref(), Some("BIOS"));
    assert_eq!(onion.saves, ["Saves"]);
    assert_eq!(onion.file_systems, ["FAT32"]);
    assert_eq!(onion.media.len(), 1);
    assert_eq!(onion.media[0].path, "Roms/{folder}/Imgs/{stem}.png");
    assert_eq!(onion.media[0].max, Some([250, 360]));
    assert_eq!(onion.media[0].formats, ["png"]);
    assert_eq!(
        onion.delete,
        ["Roms/{folder}/{folder}_cache6.db", "Roms/{folder}/{folder}_cache2.db"]
    );
    assert!(onion.steps.is_empty());
    assert!(onion.help[0].contains("Refresh all roms"));
    assert_eq!(onion.options["list"], "miyoogamelist.xml");
    assert_eq!(onion.options["list-when"], "title-differs");
    assert_eq!(onion.options["list-holds"], "every-game");
}

#[test]
fn trimui_and_crossmix_give_the_folders_art_and_refresh_of_their_card() {
    for (id, bios) in [("trimui", "RetroArch/.retroarch/system"), ("crossmix", "BIOS")] {
        let target = load(id);
        assert_eq!(target.roms.path, "Roms/{folder}");
        assert_eq!(target.media[0].path, "Imgs/{folder}/{stem}.png");
        assert_eq!(target.media[0].max, Some([400, 580]));
        assert_eq!(target.delete, ["Roms/{folder}/{folder}_cache7.db"]);
        assert_eq!(target.bios.as_deref(), Some(bios));
        assert_eq!(target.options["console-config"], "Emus/{folder}/config.json");
        assert!(!target.options.contains_key("list"));
    }
    assert!(load("trimui").steps.is_empty());
    assert!(load("crossmix").steps[0].contains("EmuCleaner"));
}

#[test]
fn each_firmware_gets_its_own_art_place_and_size() {
    let art = |id: &str| {
        let slot = load(id).media.remove(0);
        (slot.path, slot.max, slot.canvas)
    };
    let imgs = |max, canvas| ("Roms/{folder}/Imgs/{stem}.png".to_string(), max, canvas);
    assert_eq!(art("anbernic-stock"), imgs(None, Some([320, 240])));
    assert_eq!(art("garlicos"), imgs(Some([340, 480]), Some([640, 480])));
    assert_eq!(art("nextui").0, "Roms/{folder}/{dir}.media/{stem}.png");
    assert_eq!(art("myminui").0, "Roms/{folder}/{dir}Imgs/{stem}.png");
    assert_eq!(art("pakui").0, "Roms/{folder}/{dir}.res/{file}.png");
    assert_eq!(art("muos").0, "MUOS/info/catalogue/{catalogue}/box/{stem}.png");
    assert!(load("minui").media.is_empty());
}

#[test]
fn allium_wants_a_list_of_a_new_size_and_keeps_its_database() {
    let allium = load("allium");
    assert_eq!(allium.options["list"], "gamelist.xml");
    assert_eq!(allium.options["list-size"], "must-differ");
    assert!(allium.delete.is_empty());
}

/// "Fields that survive" from the research, as far as the vault has a field for a
/// column. Players, play counts and collections are never named below.
fn research(id: &str) -> Vec<Field> {
    use Field::*;
    match id {
        "onion" | "spruceos" | "nextui" => vec![Title, Favorite],
        "allium" => vec![Title, ReleaseDate, Genre, Rating],
        "minui" => vec![Title],
        "muos" => vec![Title, Description],
        // "File name only": the title is not carried.
        "trimui" | "crossmix" => vec![Favorite],
        "anbernic-stock" | "garlicos" => vec![],
        // Not in the table. Taken from the firmware's own research page.
        "miyoo-stock" | "koriki" | "myminui" | "pakui" => vec![Title],
        _ => unreachable!("{id}"),
    }
}

/// Where the rules differ from that table, and why.
fn corrections(id: &str) -> (Vec<Field>, Vec<Field>) {
    use Field::*;
    match id {
        // The device owns its favourites list, which is only read. NextUI would need
        // a collection, which is not written.
        "onion" | "spruceos" | "nextui" | "trimui" | "crossmix" => {
            let hidden = if id == "nextui" { vec![Hidden] } else { vec![] };
            (hidden, vec![Favorite])
        }
        // Allium's list reader also takes developer and publisher.
        "allium" => (vec![Developer, Publisher], vec![]),
        // `map.txt` hides an entry whose title starts with a dot.
        "minui" | "myminui" | "pakui" => (vec![Hidden], vec![]),
        // GarlicOS names arcade sets in `mame.csv`.
        "garlicos" => (vec![Title], vec![]),
        _ => (vec![], vec![]),
    }
}

#[test]
fn the_fields_are_those_of_the_research_table_with_listed_corrections() {
    for id in IDS {
        let (added, removed) = corrections(id);
        let mut expected: BTreeSet<Field> = research(id).into_iter().chain(added).collect();
        expected.retain(|field| !removed.contains(field));
        let actual: BTreeSet<Field> = load(id).fields.into_keys().collect();
        assert_eq!(actual, expected, "{id}");
    }
}

#[test]
fn allium_says_how_it_changes_ratings_and_dates() {
    let allium = load("allium");
    let changed = |field| allium.field(field).and_then(|rule| rule.changed.as_deref());
    assert_eq!(changed(Field::Rating), Some("rating in tenths"));
    assert!(changed(Field::ReleaseDate).is_some());
}

#[test]
fn a_target_with_one_picture_has_one_slot_filled_by_the_cover_first() {
    for id in IDS.iter().filter(|id| !["muos", "minui"].contains(id)) {
        let media = load(id).media;
        assert_eq!(media.len(), 1, "{id}");
        assert_eq!(media[0].from[0], MediaType::Cover, "{id}");
    }
}

/// muOS has box and preview, plays MP4, and since release 2612 reads PDF manuals,
/// which the research table still marks as not kept.
#[test]
fn muos_keeps_box_preview_video_and_manual() {
    let kept: BTreeSet<MediaType> =
        load("muos").media.iter().flat_map(|slot| slot.from.iter().copied()).collect();
    use MediaType::*;
    let expected = [Cover, Box3d, Mix, Screenshot, TitleScreen, Video, Manual];
    assert_eq!(kept, expected.into_iter().collect());
}
