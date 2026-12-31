use super::sources::uses_of;
use super::*;
use crate::catalog::files::{FileHash, FileKind};
use crate::catalog::releases::{NewRelease, Role};
use crate::scan::scan;
use crate::testing::{details as fields, game, part, put, vault};
use fixtures::write;
use formats::model::{Field, SettingsFile, SourceEntry};
use formats::rules;
use std::fs;
use std::path::Path;

/// The published MD5 of the European PlayStation BIOS. The bytes in these tests are invented.
const EU_BIOS: &str = "32736f17079d0b2b7024407c39bd3050";
const PASSWORD: &str = "invented-password-7291";

fn es_de() -> &'static Target {
    rules::get("es-de-linux").unwrap()
}

fn add_game(vault: &Vault, system: &str, title: &str, region: &str) -> i64 {
    let values = [(Field::Title, title), (Field::Region, region)];
    let new = NewRelease { details: fields(None, &values), ..game(system, title) };
    vault.catalog.add_release(&new).unwrap()
}

fn with_md5(md5: &str) -> Vec<FileHash> {
    vec![FileHash { scope: "raw".into(), algo: "md5".into(), value: md5.into(), size: Some(8) }]
}

/// A BIOS in the vault with the given digest, which the bytes don't really have.
fn put_bios(vault: &Vault, name: &str, md5: &str) -> i64 {
    let file = put(vault, FileKind::Bios, &format!("bios/psx/{name}"), name.as_bytes());
    vault.catalog.set_hashes(file, &with_md5(md5)).unwrap();
    vault.catalog.add_system_use(file, &sources::use_for("psx", name)).unwrap();
    file
}

fn find_in(folder: &Path) -> Found {
    find(&[folder.to_path_buf()], &[], &[], &()).unwrap()
}

/// Copies everything into the vault, as an import does.
fn add(vault: &Vault, found: &Found) -> Vec<Kept> {
    let sources = vault.catalog.sources().unwrap();
    let games = sources.iter().flat_map(|source| vault.catalog.known_entries(source.id).unwrap());
    let games = games.filter_map(|(key, game)| Some((key, game?))).collect();
    let files = found.files.iter().map(|file| add_file(vault, file, &()));
    let settings = found.settings.iter().map(|one| add_settings(vault, one, &games, &()));
    files.chain(settings).collect::<Result<_>>().unwrap()
}

fn row<'a>(rows: &'a [Row], name: &str) -> &'a Row {
    rows.iter().find(|row| row.name == name).unwrap_or_else(|| panic!("no {name} in {rows:#?}"))
}

#[test]
fn two_files_with_one_name_are_both_kept_and_equal_ones_once() {
    let (dir, vault) = vault();
    let source = dir.path().join("card/BIOS");
    write(&source, "scph5501.bin", b"one");
    write(&source, "old/SCPH5501.bin", b"two");
    write(&source, "copy/scph5501.bin", b"one");
    let kept = add(&vault, &find_in(&source));
    let mut paths: Vec<_> = kept.into_iter().map(|kept| kept.path).collect();
    paths.sort();
    assert_eq!(paths, ["bios/psx/scph5501 (2).bin", "bios/psx/scph5501.bin"]);
    let rows = rows(&vault, None).unwrap();
    assert_eq!(rows.iter().filter(|row| row.name == "scph5501.bin").count(), 2);
    // Adding the same folder again changes nothing.
    add(&vault, &find_in(&source));
    assert_eq!(vault.catalog.file_count().unwrap(), 2);
}

#[test]
fn a_file_of_several_consoles_is_stored_once() {
    let (dir, vault) = vault();
    let source = dir.path().join("system");
    write(&source, "dsp1b.program.rom", b"invented chip");
    add(&vault, &find_in(&source));
    assert_eq!(vault.catalog.file_count().unwrap(), 1);
    let uses = vault.catalog.system_files().unwrap();
    assert!(uses.len() > 1);
    assert!(uses.iter().all(|(file, _)| *file == uses[0].0));
    assert_eq!(rows(&vault, None).unwrap().len(), 1);
}

#[test]
fn a_renamed_file_is_known_by_its_content_and_a_name_counts_only_in_a_bios_folder() {
    let uses = uses_of("my boot file.bin", &with_md5(EU_BIOS), false);
    assert_eq!((uses[0].system.as_str(), uses[0].name.as_str()), ("psx", "scph5502.bin"));

    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "psx/scph5502.bin", b"a game with a misleading name");
    let games = scan(dir.path(), &()).unwrap();
    assert!(find(&[], &[], &[&games], &()).unwrap().files.is_empty());
    assert_eq!(find_in(dir.path()).files.len(), 1);
}

#[test]
fn unknown_and_personal_files_stay_in_the_source_and_are_named() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "notes.txt", b"hello");
    write(dir.path(), "dsi_nand.bin", b"one person's device");
    let found = find_in(dir.path());
    assert!(found.files.is_empty());
    let codes: Vec<_> = found.left_out.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(codes, ["personal-file", "unknown-system-file"]);
    assert!(found.left_out[1].text.contains("notes.txt"));
}

/// A RetroArch folder with every kind of settings, and logins in two places.
fn retroarch(root: &Path) -> SettingsFile {
    let login = format!("video_smooth = \"true\"\ncheevos_password = \"{PASSWORD}\"\n");
    for (path, text) in [
        ("retroarch.cfg", login.as_str()),
        ("config/Snes9x/Snes9x.cfg", "video_smooth = \"true\""),
        ("config/Snes9x/Orbit.cfg", "video_smooth = \"false\""),
        ("config/Snes9x/Orbit.opt", "snes9x_region = \"pal\""),
        ("config/Snes9x/Glide.cfg", login.as_str()),
        ("config/Snes9x/snes.cfg", "video_scale = \"3\""),
        ("config/remaps/Snes9x/Orbit.rmp", "input_player1_a = \"1\""),
        ("saves/Orbit.srm", "a saved game"),
    ] {
        write(root, path, text.as_bytes());
    }
    SettingsFile {
        path: root.to_path_buf(),
        emulator: "retroarch".into(),
        kind: "settings".into(),
        system: None,
        entry_key: None,
    }
}

fn import_orbit(vault: &Vault) -> (i64, i64) {
    let source = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    let record = SourceEntry {
        key: "snes/Orbit.sfc".into(),
        folder: "snes".into(),
        path: "/cards/old/snes/Orbit.sfc".into(),
        ..SourceEntry::default()
    };
    let values = fields(Some(source), &[(Field::Title, "Orbit")]);
    let new = NewRelease { details: values, ..game("snes", "") };
    let id = vault.catalog.add_release(&new).unwrap();
    vault.catalog.keep_record(source, Some(id), &record).unwrap();
    (source, id)
}

#[test]
fn settings_with_a_personal_folder_are_kept_as_they_are_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let hint = retroarch(dir.path());
    let text = b"savefile_directory = \"/Users/ada/Saves\"";
    write(dir.path(), "config/Snes9x/Orbit.cfg", text);
    let found = find(&[], &[hint], &[], &()).unwrap();
    assert!(found.settings.iter().any(|kept| kept.path.ends_with("Orbit.cfg")));
    let notes = found.left_out.iter().filter(|note| note.code == "personal-path");
    let notes: Vec<_> = notes.map(|note| note.text.as_str()).collect();
    assert!(matches!(notes[..], [text] if text.contains("such as Orbit.cfg")), "{notes:?}");
}

#[test]
fn settings_are_linked_to_their_game_console_and_core() {
    let (dir, vault) = vault();
    let (_, orbit) = import_orbit(&vault);
    let hint = retroarch(&dir.path().join("card/RetroArch"));
    let found = find(&[], &[hint], &[], &()).unwrap();
    let kept = add(&vault, &found);

    let base = "configs/retroarch/default/config";
    let override_ = kept.iter().find(|kept| kept.path.ends_with("Orbit.cfg")).unwrap();
    assert_eq!(
        (override_.owner.as_str(), override_.kind.as_str()),
        ("retroarch/Snes9x", "override")
    );
    let uses: Vec<_> = vault.catalog.settings_files().unwrap();
    let use_of = |name: &str| {
        let path = format!("{base}/{name}");
        let (_, use_) = uses.iter().find(|(file, _)| file.path == path).unwrap();
        (use_.kind.as_str(), use_.release, use_.system.as_deref())
    };
    assert_eq!(uses.len(), 5);
    assert_eq!(use_of("Snes9x/Snes9x.cfg"), ("override", None, None));
    assert_eq!(use_of("Snes9x/Orbit.cfg"), ("override", Some(orbit), None));
    assert_eq!(use_of("Snes9x/Orbit.opt"), ("core-options", Some(orbit), None));
    assert_eq!(use_of("remaps/Snes9x/Orbit.rmp"), ("remap", Some(orbit), None));
    assert_eq!(use_of("Snes9x/snes.cfg"), ("override", None, Some("snes")));
}

#[test]
fn a_settings_file_that_two_cores_share_is_one_row() {
    let (_dir, vault) = vault();
    add_game(&vault, "snes", "Orbit", "Europe");
    add_game(&vault, "gba", "Kite", "Europe");
    let file = put(&vault, FileKind::Settings, "configs/shared/keys.cfg", b"a = b");
    for (core, system) in [("Snes9x", "snes"), ("bsnes", "snes"), ("mGBA", "gba")] {
        let use_ = SettingsUse {
            emulator: format!("retroarch/{core}"),
            preset: "default".into(),
            kind: "override".into(),
            system: Some(system.into()),
            release: None,
        };
        vault.catalog.add_settings_use(file, &use_).unwrap();
    }
    let rows = rows(&vault, None).unwrap();
    let shared: Vec<_> = rows.iter().filter(|row| row.name == "keys.cfg").collect();
    assert!(matches!(shared[..], [row] if row.games == 2), "{rows:#?}");
    let owner = &shared[0].used_by;
    assert!(owner.contains("Snes9x") && owner.contains("bsnes") && owner.contains("mGBA"));
}

#[test]
fn a_password_is_found_nowhere_in_the_vault() {
    let (dir, vault) = vault();
    let hint = retroarch(&dir.path().join("card/RetroArch"));
    let found = find(&[], &[hint], &[], &()).unwrap();
    add(&vault, &found);
    let left_out: Vec<_> = found.left_out.iter().filter(|note| note.code == "login").collect();
    let names = left_out.iter().map(|note| note.path.as_ref().unwrap().file_name().unwrap());
    assert_eq!(names.collect::<Vec<_>>(), ["Glide.cfg", "retroarch.cfg"]);
    assert!(!format!("{found:?}").contains(PASSWORD));

    let mut folders = vec![vault.root().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
                continue;
            }
            // Windows lets nobody read these two while the vault is open. SQLite's index of its
            // log holds only page numbers, and the other file is empty.
            let locked = ["library.sqlite-shm", ".vault.lock"];
            if cfg!(windows) && locked.iter().any(|name| entry.file_name() == *name) {
                continue;
            }
            let bytes = fs::read(entry.path()).unwrap();
            let found = bytes.windows(PASSWORD.len()).any(|part| part == PASSWORD.as_bytes());
            assert!(!found, "{}", entry.path().display());
        }
    }
}

#[test]
fn one_missing_bios_is_one_row_with_all_its_games() {
    let (_dir, vault) = vault();
    for i in 0..14 {
        add_game(&vault, "psx", &format!("Voyage {i}"), "Europe");
    }
    add_game(&vault, "psx", "Harbour", "Japan");
    let all = rows(&vault, Some(es_de())).unwrap();
    let missing = row(&all, "scph5502.bin");
    assert_eq!((missing.condition, missing.games), (Condition::Missing, 14));
    assert_eq!(missing.used_by, "Beetle PSX · Europe");
    let names: Vec<_> = all.iter().filter(|r| r.condition == Condition::Missing).collect();
    assert_eq!(names.len(), 2, "one for each region that occurs");

    let problems = problems(&vault, es_de()).unwrap();
    assert_eq!(problems.iter().map(|p| p.releases.len()).collect::<Vec<_>>(), [1, 14]);
    vault.catalog.ignore(&missing.id, true).unwrap();
    let ignored = super::problems(&vault, es_de()).unwrap();
    assert_eq!(ignored.iter().map(|p| p.ignored).collect::<Vec<_>>(), [false, true]);

    let details = details(&vault, Some(es_de()), &missing.id).unwrap();
    assert_eq!((details.path, details.examples.len()), (None, EXAMPLES));
    assert_eq!(games(&vault, Some(es_de()), &missing.id).unwrap().len(), 14);
    assert_eq!(details.uses[0].required, Some(true));
}

#[test]
fn a_missing_optional_boot_rom_is_no_problem() {
    let (_dir, vault) = vault();
    add_game(&vault, "gba", "Flight", "Europe");
    let all = rows(&vault, Some(es_de())).unwrap();
    assert_eq!(row(&all, "gba_bios.bin").condition, Condition::Optional);
    assert_eq!(problems(&vault, es_de()).unwrap(), []);
}

#[test]
fn games_without_a_region_leave_it_open_which_file_is_missing() {
    let (_dir, vault) = vault();
    add_game(&vault, "psx", "Voyage", "");
    let rows = rows(&vault, Some(es_de())).unwrap();
    assert!(rows.iter().all(|row| row.condition != Condition::Missing), "{rows:#?}");
    assert!(rows.iter().any(|row| row.condition == Condition::Unknown));
}

#[test]
fn one_file_that_meets_two_requirements_is_one_row_with_two_uses() {
    let (_dir, vault) = vault();
    add_game(&vault, "psx", "Voyage", "Europe");
    add_game(&vault, "psx", "Harbour", "World");
    let file = put_bios(&vault, "renamed.bin", EU_BIOS);
    let all = rows(&vault, Some(es_de())).unwrap();
    let id = format!("file:{file}");
    let found = all.iter().find(|row| row.id == id).unwrap();
    assert_eq!((found.condition, found.games), (Condition::Verified, 2));
    assert!(all.iter().all(|row| row.condition != Condition::Missing));
    let details = details(&vault, Some(es_de()), &id).unwrap();
    assert_eq!(details.uses.len(), 2);
    assert_eq!(details.path.as_deref(), Some("bios/psx/renamed.bin"));
}

#[test]
fn a_file_that_several_consoles_need_is_one_row_under_each_of_them() {
    let (_dir, vault) = vault();
    add_game(&vault, "amiga", "Meadow", "Europe");
    add_game(&vault, "amigacd32", "Flight", "Europe");
    let kickstart = || {
        let rows = rows(&vault, Some(es_de())).unwrap();
        let named: Vec<Row> =
            rows.into_iter().filter(|row| row.name == "kick40068.A1200").collect();
        assert_eq!(named.len(), 1, "{named:#?}");
        (named[0].systems.clone(), named[0].condition, named[0].games)
    };
    let both = vec!["amiga".to_string(), "amigacd32".to_string()];
    assert_eq!(kickstart(), (both.clone(), Condition::Missing, 2));
    let names = |problems: Vec<Problem>| problems.into_iter().map(|p| p.name).collect::<Vec<_>>();
    let missing = names(problems(&vault, es_de()).unwrap());
    assert_eq!(missing.iter().filter(|name| *name == "kick40068.A1200").count(), 1);

    // It arrives for one of them.
    let file = put(&vault, FileKind::Bios, "bios/amiga/kick40068.A1200", b"invented");
    vault.catalog.add_system_use(file, &sources::use_for("amiga", "kick40068.A1200")).unwrap();
    assert_eq!(kickstart(), (both, Condition::Unknown, 2));
}

#[test]
fn a_missing_file_is_a_problem_only_for_the_console_that_needs_it() {
    let (_dir, vault) = vault();
    add_game(&vault, "amiga", "Meadow", "Europe");
    add_game(&vault, "amigacd32", "Flight", "Europe");
    let all = rows(&vault, rules::get("onion")).unwrap();
    // The Amiga's emulator there starts without this one.
    let shared = row(&all, "kick34005.CDTV");
    assert_eq!(shared.systems, ["amiga", "amigacd32"]);
    assert_eq!((shared.condition, shared.games), (Condition::Missing, 1));
    assert_eq!(shared.used_by, "uae4arm");
}

#[test]
fn a_file_that_is_gone_or_changed_says_so_once() {
    let (_dir, vault) = vault();
    add_game(&vault, "psx", "Voyage", "Europe");
    let file = put_bios(&vault, "scph5502.bin", EU_BIOS);
    for (status, condition) in
        [(Status::Missing, Condition::Missing), (Status::Changed, Condition::Changed)]
    {
        vault.catalog.set_status(&[file], status).unwrap();
        let all = rows(&vault, Some(es_de())).unwrap();
        let named: Vec<_> = all.iter().filter(|row| row.name == "scph5502.bin").collect();
        assert_eq!(named.iter().map(|row| row.condition).collect::<Vec<_>>(), [condition]);
        // `Catalog::problems` has it already.
        assert_eq!(problems(&vault, es_de()).unwrap(), []);
    }
}

#[test]
fn a_right_name_with_other_content_is_not_called_verified() {
    let (_dir, vault) = vault();
    add_game(&vault, "psx", "Voyage", "Europe");
    put_bios(&vault, "scph5502.bin", "00000000000000000000000000000000");
    let all = rows(&vault, Some(es_de())).unwrap();
    assert_eq!(row(&all, "scph5502.bin").condition, Condition::Unknown);
}

#[test]
fn an_update_file_waits_for_its_installation() {
    let (dir, vault) = vault();
    let source = dir.path().join("bios");
    write(&source, "PS3UPDAT.PUP", b"invented update");
    add(&vault, &find_in(&source));
    let rows = rows(&vault, None).unwrap();
    let update = row(&rows, "PS3UPDAT.PUP");
    assert_eq!((update.group, update.condition), (Group::Firmware, Condition::InstallationNeeded));
}

#[test]
fn patches_and_settings_of_a_game_are_listed_with_it() {
    let (_dir, vault) = vault();
    let patch = put(&vault, FileKind::Rom, "roms/snes/Orbit.ips", b"patch");
    let parts = vec![part("Orbit.ips", patch, Role::Patch)];
    vault.catalog.add_release(&NewRelease { parts, ..game("snes", "Orbit") }).unwrap();
    let rows = rows(&vault, Some(es_de())).unwrap();
    let patch = row(&rows, "Orbit.ips");
    assert_eq!((patch.group, patch.games), (Group::Support, 1));
    assert_eq!(patch.condition, Condition::Verified);
}

#[test]
fn every_target_can_be_asked_about_every_console() {
    let (_dir, vault) = vault();
    for system in systems::all() {
        add_game(&vault, system.id, system.name, "Europe");
    }
    for target in rules::all() {
        let rows = rows(&vault, Some(target)).unwrap();
        let ids: BTreeSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(ids.len(), rows.len(), "{}", target.id);
    }
}
