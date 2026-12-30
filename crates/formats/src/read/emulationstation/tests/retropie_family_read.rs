//! The fixtures of the RetroPie, ArkOS and dialect research, with invented games.

use super::*;

const PI_LISTS: &str = "opt/retropie/configs/all/emulationstation/gamelists";

fn pi() -> TempDir {
    let list = games(&game(
        "Voyage (EU).chd",
        "<name>Voyage</name><players>2</players><favorite>true</favorite>",
    ));
    card(&[
        ("home/ada/RetroPie/roms/psx/Voyage (EU).chd", "x"),
        ("home/ada/RetroPie/roms/psx/images/Voyage (EU)-image.png", "x"),
        ("home/ada/RetroPie/roms/retropie/raspiconfig.rp", "x"),
        ("home/ada/RetroPie/BIOS/scph.bin", "x"),
        (&format!("{PI_LISTS}/psx/gamelist.xml"), &list),
        (
            "opt/retropie/configs/psx/emulators.cfg",
            "lr-alpha = \"a\"\nlr-beta = \"b\"\ndefault = \"lr-alpha\"\n",
        ),
        ("opt/retropie/configs/all/emulators.cfg", "psx_VoyageEU = \"lr-beta\"\n"),
        ("opt/retropie/configs/all/retroarch.cfg", "cheevos_password = \"cfg-secret\"\n"),
    ])
}

#[test]
fn the_retropie_fixture_comes_in() {
    let card = pi();
    let home = card.path().join("home/ada");
    for root in [home.as_path(), card.path()] {
        let found = library("retropie", root);
        let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
        assert_eq!(found.systems.len(), 1, "RetroPie's own menu is not a console");
        assert_eq!(game.key, "psx/Voyage (EU).chd");
        assert_eq!(field(game, Field::Title), Some("Voyage"));
        assert_eq!(field(game, Field::Players), Some("2"));
        assert_eq!(field(game, Field::Favorite), Some("true"));
        assert_eq!(field(game, Field::Emulator), Some("lr-beta"));
        assert_eq!(
            media(game, &home),
            [(
                MediaType::Screenshot,
                "RetroPie/roms/psx/images/Voyage (EU)-image.png".into(),
                true
            )]
        );
        assert!(noted(&found, "system-emulator")[0].contains("lr-alpha"));
        assert_eq!(found.system_paths, [home.join("RetroPie/BIOS")]);
        assert!(!serde_json::to_string(&found).unwrap().contains("secret"));
    }
}

#[test]
fn the_first_existing_list_is_used_and_the_others_are_named() {
    let card = pi();
    let named = |title: &str| games(&game("./Voyage (EU).chd", &format!("<name>{title}</name>")));
    let beside = "home/ada/RetroPie/roms/psx/gamelist.xml";
    write(card.path(), beside, named("Beside").as_bytes());
    let in_home = "home/ada/.emulationstation/gamelists/psx/gamelist.xml";
    write(card.path(), in_home, named("Home").as_bytes());

    let found = library("retropie", card.path());
    assert_eq!(found.entries.len(), 1);
    assert_eq!(field(&found.entries[0], Field::Title), Some("Beside"));
    let others: Vec<_> = found.notes.iter().filter(|n| n.code == "other-list").collect();
    let paths: Vec<_> = others.iter().map(|n| n.path.clone().unwrap()).collect();
    assert_eq!(
        paths,
        [card.path().join(in_home), card.path().join(format!("{PI_LISTS}/psx/gamelist.xml"))]
    );
}

#[test]
fn a_second_user_is_reported() {
    let card = pi();
    write(card.path(), "home/bo/RetroPie/roms/nes/a.nes", b"x");
    assert_eq!(noted(&library("retropie", card.path()), "several-users").len(), 1);
}

#[test]
fn a_linked_console_folder_is_read_once() {
    let card = pi();
    let roms = card.path().join("home/ada/RetroPie/roms");
    write(&roms, "megadrive/a.md", b"x");
    #[cfg(unix)]
    std::os::unix::fs::symlink("megadrive", roms.join("genesis")).unwrap();
    let found = library("retropie", card.path());
    let folders: Vec<_> = found.systems.iter().map(|s| s.folder.as_str()).collect();
    assert_eq!(folders, ["megadrive", "psx"]);
}

#[test]
fn classic_emulationstation_takes_its_folders_from_its_config() {
    let systems =
        "<systemList><system><name>nes</name><path>~/games/famicom</path></system></systemList>";
    let list = games(&format!(
        "{}{}",
        game("./a.nes", "<name>A</name><image>~/art/a.png</image><players>1</players>"),
        game("b.nes", "<name>B</name>")
    ));
    let card = card(&[
        (".emulationstation/es_systems.cfg", systems),
        (".emulationstation/gamelists/nes/gamelist.xml", &list),
        ("games/famicom/a.nes", "x"),
        ("games/famicom/b.nes", "x"),
        ("art/a.png", "x"),
    ]);
    let found = library("emulationstation", card.path());
    assert_eq!(found.systems[0].system.as_deref(), Some("nes"));
    assert_eq!(keys(&found), ["nes/a.nes", "nes/b.nes"]);
    assert_eq!(field(&found.entries[0], Field::Players), None, "1 is the default");
    assert_eq!(found.entries[0].media.len(), 1);
    assert_eq!(noted(&found, "ignored-entry").len(), 1, "a bare path is not found there");
}

fn arkos() -> TempDir {
    let list = games(&format!(
        "{}{}",
        game(
            "./Voyage.m3u",
            "<name>Voyage</name><image>./images/Voyage-image.png</image><players>1-2</players><governor>performance</governor>"
        ),
        game("./Voyage (Disc 1).chd", "<name>Voyage (Disc 1)</name><hidden>true</hidden>")
    ));
    card(&[
        ("psx/Voyage.m3u", "Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n"),
        ("psx/Voyage (Disc 1).chd", "x"),
        ("psx/Voyage (Disc 2).chd", "x"),
        ("psx/Voyage.srm", "x"),
        ("psx/Voyage.state.auto", "x"),
        ("psx/images/Voyage-image.png", "x"),
        ("psx/gamelist.xml", &list),
        ("bios/scph.bin", "x"),
        ("themes/plain/theme.xml", "x"),
        ("tools/a.sh", "x"),
    ])
}

#[test]
fn a_hidden_disc_belongs_to_its_game_and_saves_are_not_games() {
    for product in ["arkos", "darkos"] {
        let card = arkos();
        let found = library(product, card.path());
        assert_eq!(found.systems.len(), 1);
        let [game] = &found.entries[..] else { panic!("{:?}", found.entries) };
        assert_eq!(game.key, "psx/Voyage.m3u");
        assert_eq!(field(game, Field::Players), Some("1-2"));
        assert_eq!(extra(game, "governor").as_deref(), Some("performance"));
        assert_eq!(game.media.len(), 1);
        let saves: Vec<_> = found.notes.iter().filter(|n| n.code == "save-beside-game").collect();
        let saves: Vec<_> = saves.iter().map(|n| n.path.clone().unwrap()).collect();
        let psx = card.path().join("psx");
        assert_eq!(saves, [psx.join("Voyage.srm"), psx.join("Voyage.state.auto")]);
    }
}

#[test]
fn a_disc_that_is_shown_stays_an_entry() {
    let list = games(&format!(
        "{}{}",
        game("./V.m3u", "<name>V</name>"),
        game("./V1.chd", "<name>V disc 1</name>")
    ));
    let card = card(&[("psx/V.m3u", "V1.chd\n"), ("psx/V1.chd", "x"), ("psx/gamelist.xml", &list)]);
    assert_eq!(library("arkos", card.path()).entries.len(), 2);
}

#[test]
fn the_emulator_tags_of_the_family_are_kept() {
    for (product, root) in [("arkos", ""), ("amberelec", ""), ("emuelec", ""), ("rocknix", "roms/")]
    {
        let list = games(&game("./a.gba", "<emulator>retroarch</emulator><core>mgba</core>"));
        let card = tempfile::tempdir().unwrap();
        write(card.path(), &format!("{root}gba/a.gba"), b"x");
        write(card.path(), &format!("{root}gba/gamelist.xml"), list.as_bytes());
        let found = library(product, card.path());
        assert_eq!(field(&found.entries[0], Field::Emulator), Some("retroarch"), "{product}");
        assert_eq!(field(&found.entries[0], Field::Core), Some("mgba"), "{product}");
    }
}

#[test]
fn two_folders_with_games_are_both_read_and_asked_about() {
    let cases = [
        ("arkos", "roms/", "roms2/"),
        ("emuelec", "", "roms/"),
        ("rocknix", "roms/", "games-internal/roms/"),
    ];
    for (product, first, second) in cases {
        let card = tempfile::tempdir().unwrap();
        write(card.path(), &format!("{first}gba/a.gba"), b"x");
        write(card.path(), &format!("{second}gba/b.gba"), b"x");
        for root in [first, second] {
            let name = if root == first { "a" } else { "b" };
            let list = games(&game(&format!("./{name}.gba"), ""));
            write(card.path(), &format!("{root}gba/gamelist.xml"), list.as_bytes());
        }
        let found = library(product, card.path());
        assert_eq!(found.entries.len(), 2, "{product}: {:?}", found.systems);
        assert_eq!(noted(&found, "two-game-folders").len(), 1, "{product}");
    }
}

/// RetroPie shows only `image`, so our export puts the cover there as well when a game has no
/// screenshot (emulationstation-retropie.md, Media). A copy of the cover stays the cover.
#[test]
fn a_cover_that_retropie_shows_as_its_image_comes_back_as_a_cover() {
    let tags = |stem: &str| {
        format!(
            "<name>{stem}</name><image>./images/{stem}-image.png</image>\
             <thumbnail>./images/{stem}-thumb.png</thumbnail>"
        )
    };
    let list =
        games(&[game("./Orbit.chd", &tags("Orbit")), game("./Kite.chd", &tags("Kite"))].concat());
    let card = card(&[
        ("RetroPie/roms/psx/Orbit.chd", "x"),
        ("RetroPie/roms/psx/images/Orbit-image.png", "the cover"),
        ("RetroPie/roms/psx/images/Orbit-thumb.png", "the cover"),
        ("RetroPie/roms/psx/Kite.chd", "x"),
        ("RetroPie/roms/psx/images/Kite-image.png", "a screenshot"),
        ("RetroPie/roms/psx/images/Kite-thumb.png", "the cover"),
        ("RetroPie/roms/psx/gamelist.xml", &list),
    ]);
    let found = library("retropie", card.path());
    let kinds = |key: &str| {
        let game = found.entries.iter().find(|game| game.key == key).unwrap();
        game.media.iter().map(|media| media.kind).collect::<Vec<_>>()
    };
    assert_eq!(kinds("psx/Orbit.chd"), [MediaType::Cover, MediaType::Cover]);
    assert_eq!(kinds("psx/Kite.chd"), [MediaType::Screenshot, MediaType::Cover]);
}
