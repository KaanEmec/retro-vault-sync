//! Cards whose own settings keep the games and pictures of a console in another place.

use crate::support::*;
use engine::catalog::edits::Edit;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

/// Only settings, as on a card that has no games yet.
fn onion(card: &Path) {
    let ps = br#"{"label":"PlayStation","launch":"launch.sh",
        "rompath":"../../Roms/Sony/PSX","imgpath":"/mnt/SDCARD/Art/PlayStation",
        "gamelist":"../../Roms/Sony/PSX/miyoogamelist.xml"}"#;
    tree(card, &[(".tmp_update/onionVersion/version.txt", b"4.3.1-1"), ("Emu/PS/config.json", ps)]);
}

fn trimui(card: &Path) {
    let ps = "\u{feff}{\"rompath\":\"../../Consoles/PSX\",\"imgpath\":\"../../Art/PSX\",}";
    let folders: [(&str, &[u8]); 3] = [("Roms/", b""), ("Imgs/", b""), ("Emus/GBA/", b"")];
    tree(card, &folders);
    tree(card, &[("Emus/PS/config.json", ps.as_bytes())]);
}

const RED: Colour = [200, 0, 0];

#[test]
fn an_onion_card_with_moved_folders_comes_in_goes_out_and_comes_back() {
    let first = tempdir().unwrap();
    onion(first.path());
    tree(
        first.path(),
        &[
            ("Roms/Sony/PSX/Voyage.m3u", b".multi-disc/Voyage (Disc 1).chd\n"),
            ("Roms/Sony/PSX/.multi-disc/Voyage (Disc 1).chd", &fixtures::disc::chd(1, b"CHT2", None)),
            ("Roms/Sony/PSX/miyoogamelist.xml", b"<gameList><game><path>./Voyage.m3u</path><name>The Voyage</name></game></gameList>"),
            ("Art/PlayStation/Voyage.png", &png(250, 360, RED)),
            ("Roms/GBA/Orbit.gba", &rom::gba(2)),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(first.path(), None));
    let voyage = game(&vault, "The Voyage");
    vault.catalog.edit(&[voyage.id], Field::Title, &Edit::Set("Voyage & Tide".into())).unwrap();

    // Another card with the same settings. Its pictures and the cache are in the moved folders.
    let second = tempdir().unwrap();
    onion(second.path());
    tree(
        second.path(),
        &[
            ("Roms/Sony/PSX/PSX_cache6.db", b"old"),
            ("Roms/Sony/PSX/Someone.pbp", b"theirs"),
            ("Art/PlayStation/Someone.png", &png(10, 10, [1, 2, 3])),
        ],
    );
    let theirs = Snapshot::take(second.path());
    let report = export(&vault, &request(&vault, "onion", second.path()));
    assert_eq!(report.notices, []);

    let there = |path: &str| second.path().join(path);
    assert_eq!(
        fs::read(there("Roms/Sony/PSX/Voyage.m3u")).unwrap(),
        b".multi-disc/Voyage (Disc 1).chd\n"
    );
    assert!(there("Roms/Sony/PSX/.multi-disc/Voyage (Disc 1).chd").is_file());
    assert_eq!(colour(&there("Art/PlayStation/Voyage.png")), RED);
    assert!(there("Roms/GBA/Orbit.gba").is_file(), "no settings, so the usual folder");
    assert!(!there("Roms/PS").exists() && !there("Roms/Sony/PSX/Imgs").exists());
    let list = fs::read_to_string(there("Roms/Sony/PSX/miyoogamelist.xml")).unwrap();
    for line in [
        "<path>./Voyage.m3u</path>",
        "<name>Voyage &amp; Tide</name>",
        "<image>./../../../Art/PlayStation/Voyage.png</image>",
        "<path>./Someone.pbp</path>",
        "<image>./../../../Art/PlayStation/Someone.png</image>",
    ] {
        assert!(list.contains(line), "{line} isn't in {list}");
    }
    let changes = theirs.diff(&Snapshot::take(second.path()));
    assert_eq!(changes.removed, ["Roms/Sony/PSX/PSX_cache6.db"]);
    assert_eq!(changes.changed, [] as [String; 0]);

    assert!(plan_export(&vault, &request(&vault, "onion", second.path())).is_up_to_date());
    let (_dir, other) = new_vault();
    import(&other, &read(second.path(), None));
    let back = game(&other, "Voyage & Tide");
    assert_eq!(content(&back), content(&voyage));
    assert_eq!(pictures(&other, &back)[&MediaType::Cover], [RED]);
}

#[test]
fn a_trimui_card_with_moved_folders_gets_its_games_where_it_looks() {
    let home = tempdir().unwrap();
    tree(
        home.path(),
        &[
            ("psx/Voyage.chd", &fixtures::disc::chd(1, b"CHT2", None)),
            ("psx/images/Voyage.png", &png(300, 300, RED)),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempdir().unwrap();
    trimui(card.path());
    fixtures::write(card.path(), "Consoles/PSX/PSX_cache7.db", b"old");
    let report = export(&vault, &request(&vault, "trimui", card.path()));
    assert_eq!(report.notices, []);
    let there = |path: &str| card.path().join(path);
    assert!(there("Consoles/PSX/Voyage.chd").is_file());
    assert_eq!(colour(&there("Art/PSX/Voyage.png")), RED);
    assert!(!there("Consoles/PSX/PSX_cache7.db").exists());
    assert!(!there("Roms/PS").exists() && !there("Imgs/PS").exists());

    let (_dir, other) = new_vault();
    import(&other, &read(card.path(), None));
    let back = game(&other, "Voyage");
    assert_eq!(content(&back), content(&game(&vault, "Voyage")));
    assert_eq!(pictures(&other, &back)[&MediaType::Cover], [RED]);
}

#[test]
fn a_card_whose_settings_lead_off_it_gets_its_games_in_the_usual_folder() {
    let home = tempdir().unwrap();
    tree(home.path(), &[("psx/Voyage.chd", &fixtures::disc::chd(1, b"CHT2", None))]);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let outside = tempdir().unwrap();
    let card = outside.path().join("card");
    tree(
        &card,
        &[
            (".tmp_update/onionVersion/version.txt", b"4.3.1-1"),
            ("Emu/PS/config.json", br#"{"rompath":"../../../Roms/PS"}"#),
        ],
    );
    let report = export(&vault, &request(&vault, "onion", &card));
    assert_eq!(report.notices.len(), 1);
    assert!(report.notices[0].text().contains("can't be followed"));
    assert!(card.join("Roms/PS/Voyage.chd").is_file());
    let beside: Vec<_> = fs::read_dir(outside.path()).unwrap().collect();
    assert_eq!(beside.len(), 1);
}

/// The C64 of Onion has no file for titles, and PICO-8 carts are pictures themselves.
#[test]
fn onion_consoles_without_titles_or_covers_are_named_in_the_report() {
    let card = tempdir().unwrap();
    onion(card.path());
    let c64 = br#"{"rompath":"../../Roms/COMMODORE","imgpath":"../../Roms/COMMODORE/Imgs"}"#;
    let pico = br#"{"rompath":"../../Roms/PICO","imgpath":"../../Roms/PICO",
        "gamelist":"../../Roms/PICO/miyoogamelist.xml"}"#;
    tree(card.path(), &[("Emu/COMMODORE/config.json", c64), ("Emu/PICO/config.json", pico)]);
    let home = tempdir().unwrap();
    let covers = "ES-DE/downloaded_media";
    tree(
        home.path(),
        &[
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/", b""),
            ("ROMs/c64/Lantern.d64", b"a disk"),
            ("ROMs/pico8/Moth.p8", b"a cart"),
            (&format!("{covers}/c64/covers/Lantern.png"), &png(20, 20, RED)),
            (&format!("{covers}/pico8/covers/Moth.png"), &png(20, 20, RED)),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let report = export(&vault, &request(&vault, "onion", card.path()));
    let own = "The games in PICO are their own pictures on this card, so their covers aren't \
               copied.";
    let texts = |report: &engine::export::report::Report| -> Vec<String> {
        report.notices.iter().map(|notice| notice.text()).collect()
    };
    assert_eq!(texts(&report), [own], "the title of the C64 game is its file name");
    assert!(card.path().join("Roms/COMMODORE/Imgs/Lantern.png").is_file());
    let inside = fs::read_dir(card.path().join("Roms/PICO")).unwrap();
    assert_eq!(inside.count(), 1, "only the cart");

    let lantern = game(&vault, "Lantern").id;
    vault.catalog.edit(&[lantern], Field::Title, &Edit::Set("The Lantern".into())).unwrap();
    let report = export(&vault, &request(&vault, "onion", card.path()));
    let titles = "The card's settings for COMMODORE name no file for titles, so its games show \
                  their file names.";
    assert_eq!(texts(&report), [titles, own]);
}
