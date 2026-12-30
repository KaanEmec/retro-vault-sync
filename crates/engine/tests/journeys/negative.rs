//! What has to go wrong safely. A list of the known cases and of the tests that cover them, and
//! the journeys for those that no other test follows from the source to the destination.

use crate::support::*;
use engine::catalog::releases::ReleaseKind;
use engine::export::{self, Reason};
use fixtures::{Snapshot, disc, png, rom, tree, zip};
use formats::model::MediaType;
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use tempfile::tempdir;

const GAMELIST: &str = "ES-DE/gamelists/gba/gamelist.xml";

/// Neither the archive with a way out nor the one with two members of one name is opened. Both
/// are games all the same, kept as they are.
#[test]
fn unsafe_archives_come_in_as_they_are_and_nothing_is_unpacked() {
    let outer = tempdir().unwrap();
    let home = outer.path().join("home");
    let up = zip(&[("../../../Orbit.gba", b"out")]);
    let twice = zip(&[("Kite.gba", b"1"), ("Kite.gba", b"2")]);
    tree(
        &home,
        &[
            ("ROMs/gba/Orbit.zip", &up),
            ("ROMs/gba/Kite.zip", &twice),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/", b""),
        ],
    );
    let before = Snapshot::take(outer.path());
    let (dir, vault) = new_vault();
    let report = import(&vault, &read(&home, None));
    let refused = report.notes.iter().filter(|note| note.code == "unsafe-archive").count();
    assert_eq!((report.games_added, refused), (2, 2), "{:?}", report.notes);
    let card = tempdir().unwrap();
    export(&vault, &request(&vault, "es-de-linux", card.path()));
    assert!(fs::read(card.path().join("ROMs/gba/Orbit.zip")).unwrap() == up);
    assert!(fs::read(card.path().join("ROMs/gba/Kite.zip")).unwrap() == twice);
    assert!(before.diff(&Snapshot::take(outer.path())).is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "only the vault");
}

/// Scrapers leave web addresses in lists. Nobody asked for a download.
#[test]
fn an_address_in_a_list_is_never_visited() {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let web = format!("http://{}", server.local_addr().unwrap());
    let list = format!(
        "<!DOCTYPE gameList SYSTEM \"{web}/list.dtd\" [<!ENTITY name SYSTEM \"{web}/name\">]>
<gameList><game><path>./Orbit.gba</path><name>Orbit</name><image>{web}/cover.png</image></game>
<game><path>./Kite.gba</path><name>&name;</name></game></gameList>"
    );
    let home = tempdir().unwrap();
    tree(
        home.path(),
        &[
            ("roms/gba/gamelist.xml", list.as_bytes()),
            ("roms/gba/Orbit.gba", &rom::gba(1)),
            ("roms/gba/Kite.gba", &rom::gba(2)),
            ("system/batocera.conf", format!("cover.url={web}/x.png\n").as_bytes()),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    assert_eq!(game(&vault, "Orbit").media, []);
    assert_eq!(game(&vault, "&name;").parts.len(), 1, "the entity stays as it was written");
    let card = tempdir().unwrap();
    export(&vault, &request(&vault, "batocera", card.path()));
    assert_eq!(server.accept().unwrap_err().kind(), ErrorKind::WouldBlock, "nobody called");
}

/// The link appears after the person has seen the plan.
#[test]
#[cfg(unix)]
fn a_folder_that_becomes_a_link_after_the_preview_leads_no_file_outside() {
    let home = tempdir().unwrap();
    fixtures::layout_a(home.path());
    fixtures::write(home.path(), "ROMs/gba/Orbit.gba", &rom::gba(1));
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let outer = tempdir().unwrap();
    let (card, outside) = (outer.path().join("card"), outer.path().join("outside"));
    tree(outer.path(), &[("card/", b""), ("outside/diary.txt", b"private")]);
    let plan = plan_export(&vault, &request(&vault, "es-de-linux", &card));
    fs::create_dir(card.join("ROMs")).unwrap();
    std::os::unix::fs::symlink(&outside, card.join("ROMs/gba")).unwrap();

    let written = export::write::write(&vault, plan, &());
    let names: Vec<_> = fs::read_dir(&outside).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["diary.txt"]);
    let (_, report) = written.unwrap();
    let failed: Vec<_> = report.failed.iter().filter_map(|item| item.path.as_deref()).collect();
    assert_eq!(failed, ["ROMs/gba/Orbit.gba"]);
    assert!(card.join("ROMs/psx/Sea/Voyage.m3u/Voyage.m3u").is_file(), "the others arrive");
}

/// A drive without its root, a drive and a network share. The names look like files beside the
/// playlist, or like folders of this computer, and are neither.
#[test]
fn paths_of_windows_drives_and_shares_are_named_and_never_followed() {
    let home = tempdir().unwrap();
    let list = b"C:Voyage (Disc 1).chd\r\nR:\\Games\\Voyage (Disc 2).chd\r\n\\\\nas\\Voyage (Disc 3).chd\r\n";
    tree(
        home.path(),
        &[
            ("ROMs/psx/Voyage.m3u", list),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/", b""),
        ],
    );
    let (_dir, vault) = new_vault();
    let report = import(&vault, &read(home.path(), None));
    let notes: Vec<_> = report.notes.iter().map(|note| note.text.as_str()).collect();
    for path in ["C:Voyage (Disc 1).chd", "R:/Games/Voyage (Disc 2).chd", "nas/Voyage (Disc 3).chd"]
    {
        let named = |note: &&str| note.starts_with("Voyage.m3u names ") && note.contains(path);
        assert!(notes.iter().any(named), "{path}: {notes:?}");
    }
    let card = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "es-de-linux", card.path()));
    assert_eq!(report.games, 0);
    let [skipped] = &report.skipped[..] else { panic!("{:?}", report.skipped) };
    assert!(matches!(&skipped.reason, Reason::MissingFile { .. }), "{skipped:?}");
}

/// The difference to a disc that isn't there, a small file that only names an installed game, and
/// an update without its game.
#[test]
fn games_that_need_something_else_are_kept_and_say_so() {
    let home = tempdir().unwrap();
    let update = "Moth [0100ABCD00010800][v65536].nsp";
    tree(
        home.path(),
        &[
            ("ROMs/psx/Tide.chd", &disc::chd(1, b"CHT2", Some([7; 20]))),
            ("ROMs/ps3/Flight.ps3", b"ABCD12345"),
            (&format!("ROMs/switch/{update}"), b"an update"),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/", b""),
        ],
    );
    let (_dir, vault) = new_vault();
    let report = import(&vault, &read(home.path(), None));
    let codes: Vec<_> = report.notes.iter().map(|note| note.code.as_str()).collect();
    for code in ["chd-needs-parent", "content-elsewhere", "update-without-game"] {
        assert!(codes.contains(&code), "{code}: {codes:?}");
    }
    let kinds: Vec<_> = games(&vault).iter().map(|game| (game.system.clone(), game.kind)).collect();
    assert!(kinds.contains(&("ps3".into(), ReleaseKind::Pointer)), "{kinds:?}");
    assert!(kinds.contains(&("switch".into(), ReleaseKind::Orphan)), "{kinds:?}");

    let card = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "es-de-linux", card.path()));
    assert!(!card.path().join("ROMs/switch").exists(), "an update alone is no game");
    let step = "Updates, add-ons and downloaded games are installed from PKG files in RPCS3.";
    assert!(report.steps.iter().any(|one| one == step), "{:?}", report.steps);
}

/// Two names of one letter in two spellings, and names that Windows keeps for itself.
#[test]
fn names_that_a_drive_takes_for_one_never_replace_each_other() {
    let home = tempdir().unwrap();
    let list = "<gameList>
        <game><path>./a/Océan.gba</path><name>One</name></game>
        <game><path>./b/Oce\u{301}an.gba</path><name>Two</name></game>
        <game><path>./CON.gba</path><name>Three</name></game>
    </gameList>";
    tree(
        home.path(),
        &[
            ("ROMs/gba/a/Océan.gba", &rom::gba(1)),
            ("ROMs/gba/b/Oce\u{301}an.gba", &rom::gba(2)),
            ("ROMs/gba/CON.gba", &rom::gba(3)),
            ("ES-DE/settings/es_settings.xml", b""),
            (GAMELIST, list.as_bytes()),
            ("ES-DE/downloaded_media/gba/covers/a/Océan.png", &png(10, 10, [1, 2, 3])),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    assert_eq!(game(&vault, "One").media[0].kind, MediaType::Cover);
    let card = tempdir().unwrap();
    // Onion has one flat folder for a console.
    let report = export(&vault, &request(&vault, "onion", card.path()));
    assert_eq!((report.games, &report.skipped[..]), (3, &[][..]));
    let folder = card.path().join("Roms/GBA");
    let files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "gba"))
        .collect();
    let mut found: Vec<_> = files.iter().map(|path| fs::read(path).unwrap()).collect();
    found.sort();
    let mut games: Vec<_> = (1..4).map(rom::gba).collect();
    games.sort();
    assert!(found == games, "{files:?}");
    let reserved = files.iter().any(|path| path.file_stem().unwrap() == "CON");
    assert!(!reserved, "{files:?}");
}
