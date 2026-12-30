//! The fixtures of the Batocera, KNULLI and RetroBat research, with invented games.

use super::*;

const CONF: &str = "system.hostname=BATOCERA\n\
    wifi.key=wifi-secret\n\
    global.retroachievements.username=collector\n\
    global.retroachievements.password=conf-secret\n\
    # psx[\"Voyage (EU).cue\"].core=commented\n\
    psx[\"Voyage (EU).cue\"].core=swanstation\n\
    psx[\"Voyage (EU).cue\"].ratio=4/3\n\
    psx[\"Voyage (EU).cue\"].netplay.password=game-secret\n\
    psx.emulator=libretro\n\
    psx.core=auto\n";

fn batocera() -> TempDir {
    let list = games(
        "<game id=\"99001\" source=\"ScreenScraper.fr\">\
         <path>./Sea/Voyage (EU).cue</path><name>Voyage</name><region>eu</region><lang>en,fr</lang>\
         <image>./images/Voyage (EU)-image.png</image><thumbnail>./images/Voyage (EU)-thumb.png</thumbnail>\
         <gametime>125</gametime><shelf>B2</shelf><emulator>duckstation</emulator>\
         <scrap name=\"ScreenScraper\" date=\"20260504T101500\"/></game>",
    );
    card(&[
        ("system/batocera.conf", CONF),
        (
            "system/configs/emulationstation/es_settings.cfg",
            "<string name=\"ScraperPass\" value=\"es-secret\" />",
        ),
        (
            "system/configs/emulationstation/collections/custom-harbour.cfg",
            "./roms/psx/Sea/Voyage (EU).cue\n# note\n./roms/psx/Gone.chd\n",
        ),
        ("system/configs/emulationstation/collections/Recent.xcc", "<filter name=\"\"/>"),
        ("roms/psx/Sea/Voyage (EU).cue", "FILE \"Voyage (EU).bin\" BINARY\n"),
        ("roms/psx/Sea/Voyage (EU).bin", "x"),
        ("roms/psx/images/Voyage (EU)-image.png", "x"),
        ("roms/psx/images/Voyage (EU)-thumb.png", "x"),
        ("roms/psx/gamelist.xml", &list),
        ("roms/snes/_info.txt", "about this folder"),
        ("bios/scph.bin", "x"),
    ])
}

#[test]
fn a_game_keeps_its_details_media_choice_and_collection() {
    let card = batocera();
    let found = library("batocera", card.path());

    let folders: Vec<_> = found.systems.iter().map(|s| (&*s.folder, s.system.as_deref())).collect();
    assert_eq!(folders, [("psx", Some("psx"))], "a folder with only _info.txt holds no games");
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    assert_eq!(game.key, "psx/Sea/Voyage (EU).cue");
    assert_eq!(field(game, Field::Title), Some("Voyage"));
    assert_eq!(field(game, Field::Region), Some("Europe"));
    assert_eq!(field(game, Field::Language), Some("En; Fr"));
    assert_eq!(field(game, Field::PlayTime), Some("125"));
    assert_eq!(field(game, Field::Core), Some("swanstation"));
    assert_eq!(field(game, Field::Emulator), Some("duckstation"));
    assert_eq!(extra(game, "ratio").as_deref(), Some("4/3"));
    assert_eq!(extra(game, "@id").as_deref(), Some("99001"));
    assert_eq!(extra(game, "shelf").as_deref(), Some("B2"));
    assert_eq!(extra(game, "@source").as_deref(), Some("ScreenScraper.fr"));
    assert!(extra(game, "scrap").unwrap().contains("20260504T101500"));
    assert_eq!(
        media(game, card.path()),
        [
            (MediaType::Screenshot, "roms/psx/images/Voyage (EU)-image.png".into(), true),
            (MediaType::Cover, "roms/psx/images/Voyage (EU)-thumb.png".into(), true),
        ]
    );
    assert_eq!(found.collections[0].name, "harbour");
    assert_eq!(found.collections[0].entries, ["psx/Sea/Voyage (EU).cue"]);
    assert_eq!(found.collections[0].missing, ["./roms/psx/Gone.chd"]);
    assert_eq!(noted(&found, "dynamic-collection").len(), 1);
    assert_eq!(noted(&found, "system-emulator").len(), 1, "`auto` means no choice");
    assert_eq!(found.system_paths, [card.path().join("bios")]);
}

#[test]
fn no_password_or_network_setting_is_kept() {
    let card = batocera();
    let found = library("batocera", card.path());
    let kept = serde_json::to_string(&found).unwrap();
    for secret in ["secret", "collector", "hostname", "batocera.conf", "es_settings"] {
        assert!(!kept.contains(secret), "{secret} is in {kept}");
    }
    assert!(found.settings.is_empty());
}

#[test]
fn the_choice_in_the_conf_file_wins_over_the_tag() {
    let card = card(&[
        ("system/batocera.conf", "psx[\"a.chd\"].emulator=libretro\n"),
        ("roms/psx/a.chd", "x"),
        ("roms/psx/gamelist.xml", &games(&game("./a.chd", "<emulator>duckstation</emulator>"))),
    ]);
    let found = library("batocera", card.path());
    assert_eq!(field(&found.entries[0], Field::Emulator), Some("libretro"));
}

fn knulli(parent_hash_off_by: usize) -> (TempDir, SourceLibrary) {
    let list = games(&game(
        "./Voyage.m3u",
        "<name>Voyage: Collector's Cut</name><image>./images/Voyage-image.png</image>\
         <favorite>true</favorite><x-shelf>B2</x-shelf>",
    ));
    let recovery = format!(
        "<gameList parentHash=\"{}\">{}</gameList>",
        list.len() + parent_hash_off_by,
        game("./Voyage.m3u", "<playcount>3</playcount>")
    );
    let card = card(&[
        ("system/knulli.conf", "segacd[\"Voyage.m3u\"].core=picodrive\n"),
        ("roms/segacd/Voyage.m3u", "Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n"),
        ("roms/segacd/Voyage (Disc 1).chd", "x"),
        ("roms/segacd/Voyage (Disc 2).chd", "x"),
        ("roms/segacd/images/Voyage-image.png", "x"),
        ("roms/segacd/gamelist.xml", &list),
        ("system/configs/emulationstation/recovery/segacd/Voyage.xml", &recovery),
    ]);
    let found = library("knulli", card.path());
    (card, found)
}

#[test]
fn an_edit_in_recovery_wins_over_the_older_list() {
    let (_card, found) = knulli(0);
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    assert_eq!(found.systems[0].system.as_deref(), Some("segacd"));
    assert_eq!(field(game, Field::PlayCount), Some("3"));
    assert_eq!(field(game, Field::Favorite), Some("true"));
    assert_eq!(field(game, Field::Core), Some("picodrive"));
    assert_eq!(extra(game, "x-shelf").as_deref(), Some("B2"));
    assert_eq!(game.media.len(), 1);
}

#[test]
fn an_edit_for_a_list_of_another_size_is_ignored() {
    let (_card, found) = knulli(1);
    assert_eq!(field(&found.entries[0], Field::PlayCount), None);
}

#[test]
fn a_list_in_the_frontend_folder_is_used_only_without_one_beside_the_games() {
    let beside = games(&game("./a.chd", "<name>Beside</name>"));
    let other = games(&game("./a.chd", "<name>Other</name>"));
    let card = card(&[
        ("roms/psx/a.chd", "x"),
        ("system/configs/emulationstation/gamelists/psx/gamelist.xml", &other),
    ]);
    let found = library("batocera", card.path());
    assert_eq!(field(&found.entries[0], Field::Title), Some("Other"));

    write(card.path(), "roms/psx/gamelist.xml", beside.as_bytes());
    let found = library("batocera", card.path());
    assert_eq!(field(&found.entries[0], Field::Title), Some("Beside"));
    assert_eq!(noted(&found, "other-list").len(), 1);
}

#[test]
fn artwork_without_a_tag_is_found_by_file_name_and_by_shown_name() {
    let list = games(&game("./vg.sfc", "<name>Voyage</name><image>./images/gone.png</image>"));
    let card = card(&[
        ("roms/snes/vg.sfc", "x"),
        ("roms/snes/images/vg-image.png", "x"),
        ("roms/snes/images/VG-thumb.jpg", "x"),
        ("roms/snes/images/Voyage-marquee.png", "x"),
        ("roms/snes/videos/vg-video.mp4", "x"),
        ("roms/snes/manuals/vg-manual.pdf", "x"),
        ("roms/snes/gamelist.xml", &list),
    ]);
    let found = library("knulli", card.path());
    let kinds: Vec<_> = found.entries[0].media.iter().map(|m| m.kind).collect();
    assert_eq!(
        kinds,
        [
            MediaType::Screenshot,
            MediaType::Cover,
            MediaType::Logo,
            MediaType::Video,
            MediaType::Manual
        ]
    );
    assert_eq!(noted(&found, "media-without-file").len(), 1);
}

#[test]
fn retrobat_keeps_the_tag_choice_and_the_allowed_options() {
    let list = games(&game(
        "./Voyage (EU).cue",
        "<name>Voyage</name><thumbnail>.\\images\\Voyage (EU)-thumb.png</thumbnail>\
         <emulator>duckstation</emulator>",
    ));
    let settings = "<config>\n\
        <string name=\"psx[&quot;Voyage (EU).cue&quot;].ratio\" value=\"4/3\" />\n\
        <string name=\"psx[&quot;Voyage (EU).cue&quot;].emulator\" value=\"libretro\" />\n\
        <string name=\"global.retroachievements.password\" value=\"SECRET\" />\n\
        </config>";
    let card = card(&[
        ("retrobat.ini", "[RetroBat]\n"),
        ("RetroBat.exe", "x"),
        ("roms/psx/Voyage (EU).cue", "FILE \"Voyage (EU).bin\" BINARY\n"),
        ("roms/psx/Voyage (EU).bin", "x"),
        ("roms/psx/images/Voyage (EU)-thumb.png", "x"),
        ("roms/psx/gamelist.xml", &list),
        ("emulationstation/.emulationstation/es_settings.cfg", settings),
        (
            "emulationstation/.emulationstation/collections/custom-harbour.cfg",
            "./roms/psx/Voyage (EU).cue\r\n",
        ),
    ]);
    let found = library("retrobat", card.path());
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    assert_eq!(field(game, Field::Title), Some("Voyage"));
    assert_eq!(field(game, Field::Emulator), Some("duckstation"));
    assert_eq!(extra(game, "ratio").as_deref(), Some("4/3"));
    assert_eq!(
        media(game, card.path()),
        [(MediaType::Cover, "roms/psx/images/Voyage (EU)-thumb.png".into(), true)]
    );
    assert_eq!(found.collections[0].entries, ["psx/Voyage (EU).cue"]);
    assert!(!serde_json::to_string(&found).unwrap().contains("SECRET"));
}

/// One entry with tags of three programs, read as Batocera does.
#[test]
fn a_bare_path_is_imported_and_reported() {
    let list = games(
        "<game id=\"99001\"><path>Voyage.chd</path><name>Voyage</name><players>1-4</players>\
         <image>./images/Voyage-image.png</image><gametime>90</gametime>\
         <completed>true</completed><shelf>B2</shelf></game>",
    );
    let card = card(&[
        ("roms/psx/Voyage.chd", "x"),
        ("roms/psx/images/Voyage-image.png", "x"),
        ("roms/psx/gamelist.xml", &list),
    ]);
    let found = library("batocera", card.path());
    let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
    assert_eq!(field(game, Field::Players), Some("1-4"));
    assert_eq!(field(game, Field::PlayTime), Some("90"));
    assert_eq!(extra(game, "@id").as_deref(), Some("99001"));
    assert_eq!(extra(game, "completed").as_deref(), Some("true"));
    assert_eq!(extra(game, "shelf").as_deref(), Some("B2"));
    assert_eq!(noted(&found, "ignored-entry").len(), 1);
}

#[test]
fn a_device_path_counts_only_below_its_own_console_folder() {
    let list = games(&format!(
        "{}{}",
        game("/userdata/roms/psx/a.chd", ""),
        game("/userdata/roms/saturn/b.chd", "")
    ));
    let card =
        card(&[("roms/psx/a.chd", "x"), ("roms/psx/b.chd", "x"), ("roms/psx/gamelist.xml", &list)]);
    assert_eq!(keys(&library("batocera", card.path())), ["psx/a.chd"]);
}
