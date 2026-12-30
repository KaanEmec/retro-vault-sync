//! What has to go wrong safely. Each known case, and the tests that cover it. The tests in this
//! file follow the cases that no other test takes from the source to the destination.
//!
//! - `Sea/Flight` and `Land/Flight`: `games_with_one_file_name_arrive_side_by_side_with_their_own_titles_and_covers`,
//!   also for the flat folders of muOS and Onion.
//! - The titles `A&B` and `A?B` in RetroArch: `first_conversion_to_retroarch_says_when_two_titles_share_one_picture`.
//! - One title in two regions, a year alone, no stars, an emptied text:
//!   `first_conversion_names_broken_discs_and_keeps_awkward_values`, `a_cleared_description_stays_cleared_after_the_same_library_again`.
//! - A playlist in a circle, a missing track, a foreign path, another case:
//!   `first_conversion_names_broken_discs_and_keeps_awkward_values`, `a_playlist_that_refers_to_itself_is_reported_and_the_rest_goes_on`,
//!   `references_are_found_despite_other_case_and_separators`.
//! - Archives with a way out, two equal names, a huge size or deep folders: `unsafe_and_broken_archives_are_kept_closed`,
//!   `unsafe_archives_come_in_as_they_are_and_nothing_is_unpacked`.
//! - XML with a DTD, shortcuts with commands, web addresses: `an_unknown_entity_stays_as_text_and_opens_nothing`,
//!   `a_declared_entity_is_never_expanded`, `very_deep_nesting_does_no_harm`, `shortcuts_and_ports_are_kept_as_entries_and_never_run`,
//!   `an_address_in_a_list_is_never_visited`.
//! - Windows paths and names, equal spellings, links after the preview, overlap with the vault or a source:
//!   `paths_of_windows_drives_and_shares_are_named_and_never_followed`, `names_that_a_drive_takes_for_one_never_replace_each_other`,
//!   `a_device_name_gets_a_safe_name_on_windows_drives`, `trailing_dots_and_spaces_are_removed_on_windows_drives`,
//!   `a_folder_that_becomes_a_link_after_the_preview_leads_no_file_outside`, `export_safety_a_planted_link_never_leads_a_copy_outside`,
//!   `a_destination_that_is_holds_or_lies_in_a_protected_folder_is_refused`. A junction of Windows is not tried.
//! - 4 GiB on FAT32, a full drive: `fat32_takes_one_byte_less_than_4_gib_and_no_more`, `export_plan_leaves_out_games_that_cannot_go_and_says_why`,
//!   `export_plan_says_when_nothing_is_chosen_or_the_drive_is_full`, `too_little_space_blocks_and_says_how_much_is_missing`.
//! - An arcade clone or a delta CHD without its parent, a list for another version: `a_clone_without_its_parent_is_incomplete_until_the_parent_comes`,
//!   `warnings_name_arcade_clones_without_a_parent_and_sets_of_another_version`, `games_that_need_something_else_are_kept_and_say_so`.
//! - A cartridge and a CD of one core, a BIOS that several need: `a_mega_drive_cartridge_never_asks_for_a_sega_cd_bios`,
//!   `a_system_file_that_several_games_need_is_in_the_vault_and_on_the_card_once`, `a_system_file_goes_to_every_place_where_the_target_looks`.
//! - An installed game that is only named, an update without its game: `games_that_need_something_else_are_kept_and_say_so`.
//!   Whether an update fits its game isn't judged yet. That belongs to a later version.
//! - The second disc after an Android restart: needs a device, so no test here covers it.
//! - A stop at any moment: `a_crash_at_any_point_loses_no_finished_game_and_can_continue`,
//!   `export_write_killed_anywhere_leaves_no_list_that_names_an_absent_file`, `export_write_never_touches_saves_and_files_of_others`.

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
    let request = request(&vault, "es-de-linux", card.path());
    let plan = export::plan::plan(&vault, request, &()).unwrap();
    let [voyage] = &plan.games[..] else { panic!("{:?}", plan.games) };
    assert!(matches!(&voyage.excluded, Some(Reason::MissingFile { .. })), "{voyage:?}");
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
    let there = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "es-de-windows", there.path()));
    assert!(report.renamed.iter().any(|one| one.from == "CON.gba" && one.to == "CON_.gba"));
    assert!(there.path().join("ROMs/gba/CON_.gba").is_file());
}
