//! Libraries whose launcher keeps a part of its folders under another name or in another place.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::export::place::{Notice, Part};
use engine::export::{Blocker, Plan, Reason};
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

const RED: Colour = [200, 0, 0];
const GREEN: Colour = [0, 200, 0];

/// A cartridge game with a title and a cover, one deep in folders, and one for another console.
fn vault() -> (TempDir, Vault) {
    let home = tempdir().unwrap();
    let list =
        b"<gameList><game><path>./Orbit.gba</path><name>Orbit &amp; Moon</name></game></gameList>";
    tree(
        home.path(),
        &[
            ("ROMs/gba/Orbit.gba", &rom::gba(21)),
            ("ROMs/gba/Hacks/Racing/Old/Drift.gba", &rom::gba(22)),
            ("ROMs/gameandwatch/Otter.mgw", b"otter game"),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/gba/gamelist.xml", list),
            ("ES-DE/downloaded_media/gba/covers/Orbit.png", &png(300, 200, RED)),
            ("ES-DE/downloaded_media/gba/screenshots/Orbit.png", &png(300, 200, GREEN)),
            ("ES-DE/downloaded_media/gba/covers/Hacks/Racing/Old/Drift.png", &png(300, 200, RED)),
        ],
    );
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    (dir, vault)
}

fn folders(root: &Path, folders: &[&str]) {
    folders.iter().for_each(|folder| fs::create_dir_all(root.join(folder)).unwrap());
}

fn text(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn elsewhere(what: Part, consoles: &[&str], place: &Path, choose: Option<&Path>) -> Notice {
    let shown = |path: &Path| path.canonicalize().unwrap().display().to_string();
    let folders = consoles.iter().map(|folder| folder.to_string()).collect();
    Notice::Elsewhere { what, folders, place: shown(place), choose: choose.map(shown) }
}

/// Also a plan that can't be carried out.
fn planned(vault: &Vault, target: &str, root: &Path) -> Plan {
    engine::export::plan::plan(vault, request(vault, target, root), &()).unwrap()
}

/// Why nothing can be exported, if the reason is the folder.
fn other_folder(plan: &Plan) -> Option<&str> {
    plan.blockers.iter().find_map(|blocker| match blocker {
        Blocker::OtherFolder { text } => Some(text.as_str()),
        _ => None,
    })
}

#[test]
fn a_list_behind_a_link_to_another_place_is_merged_into_one_beside_the_games() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    // RetroPie links its settings folder to `/opt/retropie/configs/all/emulationstation`.
    let (home, opt) = (top.path().join("home/pi"), top.path().join("opt/es"));
    folders(&home, &["RetroPie/roms/gba", "RetroPie/BIOS"]);
    let theirs = b"<gameList><game><path>./Someone.gba</path><name>Someone</name><playcount>4</playcount></game></gameList>";
    tree(&opt, &[("gamelists/gba/gamelist.xml", theirs)]);
    fixtures::link(&opt, &home.join(".emulationstation"));
    let before = Snapshot::take(&opt);

    let request = request(&vault, "retropie", &home);
    let [notice] = &plan_export(&vault, &request).notices[..] else { panic!("one notice") };
    assert!(notice.text().starts_with("The launcher takes the games of gba from a new list"));
    let place = opt.canonicalize().unwrap().join("gamelists");
    assert!(notice.text().contains(&format!("stays in {} and", place.display())));

    export(&vault, &request);
    let list = text(&home, "RetroPie/roms/gba/gamelist.xml");
    for line in
        ["<name>Orbit &amp; Moon</name>", "<name>Someone</name>", "<playcount>4</playcount>"]
    {
        assert!(list.contains(line), "{line} isn't in {list}");
    }
    assert!(before.diff(&Snapshot::take(&opt)).is_empty());
    let again = plan_export(&vault, &request);
    assert!(again.is_up_to_date() && again.notices.is_empty());
}

#[test]
fn the_list_of_the_device_itself_goes_into_the_new_one_beside_the_games() {
    let (_dir, vault) = vault();
    let device = tempdir().unwrap();
    let theirs =
        b"<gameList><game><path>./Someone.gba</path><name>Someone</name></game></gameList>";
    let lists = "etc/emulationstation/gamelists";
    tree(device.path(), &[(&format!("{lists}/gba/gamelist.xml"), theirs)]);
    let home = device.path().join("home/pi");
    folders(&home, &["RetroPie/roms/gba", "RetroPie/BIOS"]);
    let request = request(&vault, "retropie", &home);
    let place = device.path().canonicalize().unwrap().join(lists).display().to_string();
    let notice = Notice::HiddenLists { folders: vec!["gba".into()], place };
    assert_eq!(plan_export(&vault, &request).notices, [notice]);
    export(&vault, &request);
    assert!(text(&home, "RetroPie/roms/gba/gamelist.xml").contains("<name>Someone</name>"));

    // A list in the home folder comes before it, and is the one that changes.
    fs::remove_file(home.join("RetroPie/roms/gba/gamelist.xml")).unwrap();
    let in_home = ".emulationstation/gamelists/gba/gamelist.xml";
    tree(&home, &[(in_home, b"<gameList/>")]);
    assert_eq!(plan_export(&vault, &request).notices, []);
    export(&vault, &request);
    assert!(text(&home, in_home).contains("Orbit"));
    assert!(!home.join("RetroPie/roms/gba/gamelist.xml").exists());
}

#[test]
fn lists_outside_the_chosen_folder_stay_and_the_person_hears_where_they_are() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    // EmuDeck on a memory card links its lists to the home folder.
    let (card, home) = (top.path().join("card"), top.path().join("home"));
    let lists = home.join("ES-DE/gamelists");
    tree(&home, &[("ES-DE/gamelists/gba/gamelist.xml", b"<gameList/>")]);
    let own = ["Emulation/roms", "Emulation/storage/es-de", "Emulation/tools", "Emulation/bios"];
    folders(&card, &own);
    fixtures::link(&lists, &card.join("Emulation/storage/es-de/gamelists"));
    let before = Snapshot::take(&home);

    let request = request(&vault, "emudeck", &card);
    let notice = elsewhere(Part::Lists, &["gameandwatch", "gba"], &lists, None);
    assert_eq!(plan_export(&vault, &request).notices, std::slice::from_ref(&notice));
    let said = notice.text();
    assert!(said.starts_with("The game lists for gameandwatch, gba are kept in "), "{said}");
    assert!(said.contains("the lists stay as they are"), "{said}");
    let report = export(&vault, &request);
    assert_eq!((report.failed.len(), report.games), (0, 3));
    assert!(card.join("Emulation/roms/gba/Orbit.gba").is_file());
    assert!(card.join("Emulation/tools/downloaded_media/gba/covers/Orbit.png").is_file());
    let left =
        |item: &&engine::export::report::Item| matches!(item.reason, Reason::Elsewhere { .. });
    assert_eq!(report.skipped.iter().filter(left).count(), 2);
    assert!(before.diff(&Snapshot::take(&home)).is_empty());

    // The home folder holds both when EmuDeck's settings there lead to these games.
    let inner = home.join("Games");
    folders(&inner, &own);
    fixtures::link(&lists, &inner.join("Emulation/storage/es-de/gamelists"));
    let roms = format!("romsPath=\"{}\"\n", inner.join("Emulation/roms").display());
    tree(&home, &[(".config/EmuDeck/settings.sh", roms.as_bytes())]);
    let plan = plan_export(&vault, &self::request(&vault, "emudeck", &inner));
    let consoles = ["gameandwatch", "gba"];
    assert_eq!(plan.notices, [elsewhere(Part::Lists, &consoles, &lists, Some(&home))]);
}

#[test]
fn only_the_console_behind_a_link_is_left_out() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let (share, usb) = (top.path().join("share"), top.path().join("usb"));
    folders(&share, &["roms", "system"]);
    folders(&usb, &["roms/gba"]);
    fixtures::link(&usb.join("roms/gba"), &share.join("roms/gba"));
    let request = request(&vault, "batocera", &share);
    let notice = elsewhere(Part::Games, &["gba"], &usb.join("roms/gba"), Some(&usb));
    assert_eq!(plan_export(&vault, &request).notices, [notice]);
    let report = export(&vault, &request);
    assert_eq!((report.failed.len(), report.games), (0, 1));
    assert!(share.join("roms/gameandwatch/Otter.mgw").is_file());
    assert_eq!(fs::read_dir(usb.join("roms/gba")).unwrap().count(), 0);

    // A card of another computer, whose link leads nowhere here.
    fs::remove_dir_all(&usb).unwrap();
    assert_eq!(plan_export(&vault, &request).included().count(), 1);
}

#[test]
fn a_console_folder_with_its_former_name_is_used_as_long_as_the_new_one_is_missing() {
    let (_dir, vault) = vault();
    let pc = tempdir().unwrap();
    tree(pc.path(), &[("retrobat.ini", b""), ("roms/gw/Old.mgw", b"old")]);
    let request = request(&vault, "retrobat", pc.path());
    export(&vault, &request);
    assert!(pc.path().join("roms/gw/Otter.mgw").is_file());
    assert!(text(pc.path(), "roms/gw/gamelist.xml").contains("./Otter.mgw"));
    assert!(!pc.path().join("roms/gameandwatch").exists());
    assert!(pc.path().join("roms/gba/Orbit.gba").is_file());

    // Where neither is there, the version says which one its launcher knows.
    for (version, folder) in [("8.3.0.0-stable-win64", "gw"), ("8.4.1", "gameandwatch")] {
        let pc = tempdir().unwrap();
        tree(
            pc.path(),
            &[
                ("retrobat.ini", b""),
                ("RetroBat.exe", b""),
                ("roms/snes/", b""),
                ("system/version.info", version.as_bytes()),
            ],
        );
        let plan = planned(&vault, "retrobat", pc.path());
        let path = format!("roms/{folder}/Otter.mgw");
        assert!(plan.files.iter().any(|file| file.path == path), "{version}");
    }

    folders(pc.path(), &["roms/gameandwatch"]);
    let plan = plan_export(&vault, &request);
    assert!(plan.files.iter().any(|file| file.path == "roms/gameandwatch/Otter.mgw"));
}

#[test]
fn a_folder_with_the_same_tag_takes_the_games_of_its_console() {
    let (_dir, vault) = vault();
    let title = Edit::Set("Orbit: The Moon".into());
    vault.catalog.edit(&[game(&vault, "Orbit & Moon").id], Field::Title, &title).unwrap();
    for target in ["minui", "nextui", "myminui", "pakui"] {
        let card = tempdir().unwrap();
        tree(card.path(), &[("Roms/Advance Games (GBA)/Old.gba", b"old")]);
        export(&vault, &request(&vault, target, card.path()));
        let folder = "Roms/Advance Games (GBA)";
        assert!(card.path().join(folder).join("Orbit.gba").is_file(), "{target}");
        assert!(
            text(card.path(), &format!("{folder}/map.txt")).contains("Orbit.gba\t"),
            "{target}"
        );
        let consoles = fs::read_dir(card.path().join("Roms")).unwrap();
        let tagged = consoles.filter(|entry| {
            entry.as_ref().unwrap().file_name().to_string_lossy().contains("(GBA)")
        });
        assert_eq!(tagged.count(), 1, "{target}");
    }
}

#[test]
fn a_console_without_an_entry_on_the_card_gets_no_folder_and_the_check_says_so() {
    let (_dir, vault) = vault();
    let config = br#"{"rompath":"../../Roms/GBA","imgpath":"../../Imgs/GBA"}"#;
    for target in ["trimui", "crossmix"] {
        // AnotherStockMix gives the entries other names.
        for entry in ["Emus/GBA/config.json", "Emus/Nintendo_GBA/config.json"] {
            let card = tempdir().unwrap();
            tree(card.path(), &[(entry, config), ("Roms/", b"")]);
            let request = request(&vault, target, card.path());
            let plan = plan_export(&vault, &request);
            assert_eq!(plan.included().count(), 2, "{target} {entry}");
            let texts: Vec<_> = plan.checks.warnings.iter().map(|w| w.text.as_str()).collect();
            let expected =
                "The device isn't set up for Nintendo Game & Watch and wouldn't show its games.";
            assert_eq!(texts, [expected], "{target} {entry}");
            export(&vault, &request);
            assert_eq!(fs::read_dir(card.path().join("Roms")).unwrap().count(), 1);
        }
        // A folder that is copied to a card later says nothing about its consoles.
        let empty = tempdir().unwrap();
        assert_eq!(
            plan_export(&vault, &request(&vault, target, empty.path())).included().count(),
            3
        );
    }
}

#[test]
fn pictures_that_the_device_turned_into_qoi_files_are_not_copied_again() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let request = request(&vault, "spruceos", card.path());
    export(&vault, &request);
    let picture = card.path().join("Roms/GBA/Imgs/Orbit");
    fs::write(picture.with_extension("qoi"), b"qoif made by the device").unwrap();
    fs::remove_file(picture.with_extension("png")).unwrap();

    export(&vault, &request);
    assert!(!picture.with_extension("png").exists());
    let list = text(card.path(), "Roms/GBA/miyoogamelist.xml");
    assert!(list.contains("Imgs/Orbit.qoi") && !list.contains("Orbit.png"), "{list}");
    assert!(plan_export(&vault, &request).is_up_to_date());

    // The device makes no new ones while these are there, and it would show them.
    let copies = ["Imgs", "Imgs_med", "Imgs_small"].map(|f| format!("Roms/GBA/{f}/Orbit.qoi"));
    copies.iter().for_each(|copy| fixtures::write(card.path(), copy, b"qoif of the old cover"));
    fixtures::write(card.path(), "Roms/GBA/Imgs_small/Someone.qoi", b"qoif");
    let orbit = game(&vault, "Orbit & Moon");
    let other = orbit.media.iter().find(|media| media.kind == MediaType::Screenshot).unwrap();
    vault.catalog.choose_main_media(other.id, MediaType::Cover).unwrap();
    let plan = plan_export(&vault, &request);
    let named = plan.files.iter().find_map(|file| file.moved()).unwrap();
    assert!(copies.iter().all(|copy| named.contains(copy)), "{named}");
    let all = plan.moved().unwrap();
    assert!(all.starts_with("Roms/GBA/Imgs/Orbit.qoi and 2 more will move to"), "{all}");
    let report = export(&vault, &request);
    assert_eq!(colour(&picture.with_extension("png")), GREEN);
    // Nobody can tell them from pictures that the person made, so none is deleted.
    for copy in &copies {
        assert!(!card.path().join(copy).exists());
        let kept = card.path().join(".retro-vault-sync/kept/original").join(copy);
        assert_eq!(fs::read(kept).unwrap(), b"qoif of the old cover");
    }
    let (moved, note) = report.notes.last().unwrap();
    assert_eq!(moved, "Roms/GBA/Imgs/Orbit.qoi and 2 more");
    assert!(note.contains(".retro-vault-sync/kept"), "{note}");
    assert!(card.path().join("Roms/GBA/Imgs_small/Someone.qoi").exists());
    let list = text(card.path(), "Roms/GBA/miyoogamelist.xml");
    assert!(list.contains("Imgs/Orbit.png") && !list.contains("Orbit.qoi"), "{list}");
    assert!(plan_export(&vault, &request).is_up_to_date());

    // One at the same place later is kept as well, where nothing is ever deleted.
    fixtures::write(card.path(), &copies[0], b"qoif made by the person");
    let first = orbit.media.iter().find(|media| media.kind == MediaType::Cover).unwrap();
    vault.catalog.choose_main_media(first.id, MediaType::Cover).unwrap();
    export(&vault, &request);
    let kept = fs::read_dir(card.path().join(".retro-vault-sync/kept/original")).unwrap();
    let mut kept = kept.filter_map(|run| fs::read(run.unwrap().path().join(&copies[0])).ok());
    assert_eq!(kept.next().unwrap(), b"qoif made by the person");
}

#[test]
fn a_restart_is_asked_for_only_after_titles_changed() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let request = request(&vault, "muos", card.path());
    let restart = ["Restart the device to see changed titles."];
    assert_eq!(export(&vault, &request).steps, restart);
    assert_eq!(export(&vault, &request).steps, [""; 0]);
    let title = Edit::Set("Orbit Again".into());
    vault.catalog.edit(&[game(&vault, "Orbit & Moon").id], Field::Title, &title).unwrap();
    assert_eq!(export(&vault, &request).steps, restart);
}

#[test]
fn an_export_follows_the_folders_in_the_settings_of_emudeck_and_retrodeck() {
    let (_dir, vault) = vault();
    let home = tempdir().unwrap();
    // The home folder as the Steam Deck names it, which isn't its name on this computer.
    let settings = b"romsPath=\"/home/deck/Games/Emulation/roms\"\ntoolsPath=\"$HOME/Games/Emulation/tools\"\n";
    let of_es_de = b"<string name=\"MediaDirectory\" value=\"/home/deck/Art\" />";
    tree(
        home.path(),
        &[
            (".config/EmuDeck/settings.sh", settings),
            ("ES-DE/settings/es_settings.xml", of_es_de),
            ("Emulation/roms/gba/Leftover.gba", b"old"),
        ],
    );
    let report = export(&vault, &request(&vault, "emudeck", home.path()));
    assert_eq!((report.notices.as_slice(), report.failed.len()), (&[][..], 0));
    let there = |path: &str| home.path().join(path).is_file();
    assert!(there("Games/Emulation/roms/gba/Orbit.gba") && there("Art/gba/covers/Orbit.png"));
    assert!(there("Emulation/storage/es-de/gamelists/gba/gamelist.xml"));
    assert_eq!(fs::read_dir(home.path().join("Emulation/roms/gba")).unwrap().count(), 1);

    let json =
        br#"{"paths":{"rd_home_path":"/home/deck/Deck","roms_path":"/home/deck/Card/roms"}}"#;
    let cfg = b"[paths]\nrdhome=/home/deck/Deck\nroms_folder=/home/deck/Card/roms\n";
    for (name, settings) in [("retrodeck.json", &json[..]), ("retrodeck.cfg", &cfg[..])] {
        let home = tempdir().unwrap();
        let folder = ".var/app/net.retrodeck.retrodeck/config/retrodeck";
        tree(home.path(), &[(&format!("{folder}/{name}"), settings)]);
        export(&vault, &request(&vault, "retrodeck", home.path()));
        for path in [
            "Card/roms/gba/Orbit.gba",
            "Deck/ES-DE/gamelists/gba/gamelist.xml",
            "Deck/ES-DE/downloaded_media/gba/covers/Orbit.png",
        ] {
            assert!(home.path().join(path).is_file(), "{name}: {path}");
        }
        assert!(!home.path().join("retrodeck").exists(), "{name}");
    }
}

#[test]
fn games_that_the_settings_keep_outside_the_chosen_folder_stop_the_export() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let (home, card) = (top.path().join("home"), top.path().join("card"));
    folders(&card, &["Emulation/roms"]);
    let settings = format!("romsPath=\"{}\"\n", card.join("Emulation/roms").display());
    tree(&home, &[(".config/EmuDeck/settings.sh", settings.as_bytes()), ("Emulation/roms/", b"")]);
    let plan = planned(&vault, "emudeck", &home);
    let expected = format!(
        "EmuDeck on Linux and Steam Deck keeps its games in {}, outside the chosen folder. \
         Choose {} instead. New games get no titles and no pictures there, because EmuDeck on \
         Linux and Steam Deck keeps those in another place.",
        card.join("Emulation/roms").display(),
        card.display()
    );
    assert_eq!(other_folder(&plan), Some(expected.as_str()));
    assert_eq!(other_folder(&planned(&vault, "emudeck", &card)), None);

    // Only the artwork is somewhere else.
    let art = format!("<string name=\"MediaDirectory\" value=\"{}\" />", card.display());
    tree(&home, &[("ES-DE/settings/es_settings.xml", art.as_bytes())]);
    fs::remove_file(home.join(".config/EmuDeck/settings.sh")).unwrap();
    let plan = planned(&vault, "emudeck", &home);
    let place = card.display().to_string();
    let notice = Notice::Elsewhere { what: Part::Pictures, folders: vec![], place, choose: None };
    assert_eq!((plan.notices.as_slice(), other_folder(&plan)), (&[notice][..], None));
    assert!(plan.files.iter().all(|file| !file.path.ends_with(".png")));
}

/// Cannoli's `rom_directory` (`SettingsRepository.kt` at 7755e37). The database stays as it is.
#[test]
fn games_go_where_the_settings_of_cannoli_say_or_nowhere() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let home = top.path().join("Cannoli");
    let settings = |folder: &str| format!(r#"{{"rom_directory":"{folder}"}}"#).into_bytes();
    tree(
        &home,
        &[
            ("Config/settings.json", &settings("/storage/1A2B-3C4D/Cannoli/Games")),
            ("Config/cannoli.db", b"theirs"),
            ("Roms/GBA/", b""),
            ("Games/GBA/map.txt", b"Mine.gba\tMy Name\n"),
        ],
    );
    let mut request = request(&vault, "cannoli", &home);
    request.scope.removed = vec![game(&vault, "Drift").id];
    let report = export(&vault, &request);
    // The internal storage can have a folder of the same name, and nothing here tells them apart.
    let notice = Notice::TakenByName {
        settings: "/storage/1A2B-3C4D/Cannoli/Games".into(),
        folder: home.join("Games").display().to_string(),
    };
    assert_eq!(report.notices, [notice]);
    let map = "Mine.gba\tMy Name\nOrbit.gba\tOrbit & Moon\n";
    assert_eq!(text(&home, "Games/GBA/map.txt"), map);
    assert!(home.join("Games/GBA/Orbit.gba").is_file() && home.join("Art/GBA/Orbit.png").is_file());
    assert_eq!(fs::read_dir(home.join("Roms/GBA")).unwrap().count(), 0);
    assert_eq!(text(&home, "Config/cannoli.db"), "theirs");
    assert_eq!(fs::read_dir(home.join("Config")).unwrap().count(), 2);

    fs::write(home.join("Config/settings.json"), settings("/storage/1A2B-3C4D/Other")).unwrap();
    let plan = planned(&vault, "cannoli", &home);
    assert!(other_folder(&plan).unwrap().starts_with("Cannoli keeps its games in "));
}

/// Cannoli knows only the bare tag, so a folder of MinUI on the same card isn't its own.
#[test]
fn cannoli_gets_its_own_folder_beside_one_of_minui() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    folders(card.path(), &["Roms/Game Boy Advance (GBA)"]);
    export(&vault, &request(&vault, "cannoli", card.path()));
    assert!(card.path().join("Roms/GBA/Orbit.gba").is_file());
}

#[test]
fn games_of_retrodeck_on_a_memory_card_go_there_without_lists_and_pictures_nobody_reads() {
    let (_dir, vault) = vault();
    let (home, card) = (tempdir().unwrap(), tempdir().unwrap());
    let roms = card.path().join("retrodeck/roms");
    folders(card.path(), &["retrodeck/roms/gba"]);
    let settings = serde_json::json!({ "paths": {
        "rd_home_path": "/home/deck/retrodeck",
        "roms_path": roms,
        "bios_path": "/home/deck/retrodeck/bios",
        "downloaded_media_path": "/home/deck/retrodeck/ES-DE/downloaded_media",
    }});
    let file = ".var/app/net.retrodeck.retrodeck/config/retrodeck/retrodeck.json";
    tree(home.path(), &[(file, settings.to_string().as_bytes()), ("retrodeck/ES-DE/", b"")]);

    let plan = planned(&vault, "retrodeck", home.path());
    let text = other_folder(&plan).unwrap();
    assert!(text.contains(&format!("Choose {} instead.", card.path().display())), "{text}");
    assert!(text.contains("New games get no titles and no pictures there"), "{text}");

    let request = request(&vault, "retrodeck", card.path());
    let notices = plan_export(&vault, &request).notices;
    let said: Vec<String> = notices.iter().map(Notice::text).collect();
    assert!(said[0].starts_with("The game lists are kept in another place, usually the home"));
    assert!(said[0].ends_with("new games show file names."), "{said:?}");
    assert!(said[1].starts_with("The pictures and videos are kept in another place"));
    assert_eq!(export(&vault, &request).games, 3);
    assert!(roms.join("gba/Orbit.gba").is_file());
    let there = fs::read_dir(card.path().join("retrodeck")).unwrap();
    assert_eq!(there.count(), 1, "only the games");
}

#[test]
fn knulli_gets_games_from_deep_folders_one_folder_deep_and_the_person_hears_it() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let request = request(&vault, "knulli", card.path());
    let report = export(&vault, &request);
    assert_eq!(report.notices, [Notice::Flattened { games: 1, depth: 1 }]);
    let said = report.notices[0].text();
    assert_eq!(
        said,
        "The device finds games only 1 folder deep. 1 game from a deeper folder goes higher up."
    );
    assert!(card.path().join("roms/gba/Hacks/Drift.gba").is_file());
    let list = text(card.path(), "roms/gba/gamelist.xml");
    let image = list.lines().find(|line| line.contains("Drift") && line.contains("<thumbnail>"));
    let image =
        image.unwrap().trim().trim_start_matches("<thumbnail>./").trim_end_matches("</thumbnail>");
    assert_eq!(colour(&card.path().join("roms/gba").join(image)), RED);
}

#[test]
fn the_partition_a_device_starts_from_is_no_place_for_games() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    tree(card.path(), &[("knulli-boot.conf", b"sharedevice=INTERNAL\n")]);
    let plan = planned(&vault, "knulli", card.path());
    let text = other_folder(&plan).unwrap();
    assert!(text.contains("The games are on another one"), "{text}");
    assert!(text.contains("export to the device over the network"), "{text}");
}

/// Batocera and its relatives leave out what a playlist or cue sheet names. The others list
/// every file whose type fits the console, also in subfolders, but never a folder whose name
/// starts with a dot. So the discs go there, and nothing is left to hide.
#[test]
fn a_launcher_without_a_filter_gets_the_discs_and_tracks_of_a_game_where_it_doesnt_look() {
    let home = tempdir().unwrap();
    fixtures::layout_a(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    // The console folder, and where the discs are.
    for (target, folder, discs) in [
        ("retropie", "RetroPie/roms/psx", "Sea/.multi-disc/Voyage"),
        ("arkos", "psx", "Sea/.multi-disc/Voyage"),
        ("darkos", "psx", "Sea/.multi-disc/Voyage"),
        ("amberelec", "psx", "Sea/.multi-disc/Voyage"),
        ("rocknix", "roms/psx", "Sea/Voyage"),
        ("batocera", "roms/psx", "Sea/Voyage"),
        ("knulli", "roms/psx", "Sea/Voyage"),
        ("retrobat", "roms/psx", "Sea/Voyage"),
    ] {
        let (cues, tracks) = (
            [format!("{discs}/D1/Day.cue"), format!("{discs}/D2/Night.cue")],
            format!("{discs}/D1/Day data.bin"),
        );
        let there = tempdir().unwrap();
        export(&vault, &request(&vault, target, there.path()));
        assert!(there.path().join(folder).join("Sea/Voyage.m3u").is_file(), "{target}");
        let list = text(there.path(), &format!("{folder}/gamelist.xml"));
        let is_hidden = |path: &str| {
            let entry =
                list.split("<game>").find(|e| e.contains(&format!("<path>./{path}</path>")));
            entry.is_some_and(|entry| entry.contains("<hidden>true</hidden>"))
        };
        assert!(there.path().join(folder).join(&cues[0]).is_file(), "{target}");
        assert!(cues.iter().all(|cue| !is_hidden(cue)), "{target}: {list}");
        assert!(!is_hidden(&tracks) && !list.contains("<hidden>"), "{target}: {list}");
        assert!(!is_hidden("Sea/Voyage.m3u"), "{target}: {list}");
    }
}

#[test]
fn both_cards_of_a_garlicos_device_get_the_games_where_they_keep_them() {
    let (_dir, vault) = vault();
    // The first card holds the system, the second one only console folders.
    for (existing, games) in [("Roms/GBA/", "Roms/GBA"), ("GBA/", "GBA"), ("CFW/", "Roms/GBA")] {
        let card = tempdir().unwrap();
        folders(card.path(), &[existing]);
        export(&vault, &request(&vault, "garlicos", card.path()));
        let there = card.path().join(games);
        assert!(there.join("Orbit.gba").is_file(), "{existing}");
        let cover = image::open(there.join("Imgs/Orbit.png")).unwrap();
        assert_eq!((cover.width(), cover.height()), (640, 480), "{existing}");
        assert_eq!(card.path().join("Roms").exists(), games.starts_with("Roms"), "{existing}");
    }
}
