use super::parse::{Mount, is_program, mounts, without_login};
use super::*;
use std::fs;
use std::process::Stdio;
use tempfile::tempdir;

#[test]
fn fat32_takes_one_byte_less_than_4_gib_and_no_more() {
    for name in ["msdos", "vfat", "FAT32"] {
        assert!(file_fits(name, 4_294_967_295), "{name}");
        assert!(!file_fits(name, 4_294_967_296), "{name}");
    }
    assert!(file_fits("exfat", 4_294_967_296));
}

#[test]
fn many_small_images_on_large_blocks_take_about_12_gb() {
    let total: u64 = (0..100_000).map(|_| size_on_drive(20_000, 128 * 1024)).sum();
    assert_eq!(total, 13_107_200_000);
    assert_eq!(size_on_drive(0, 4096), 0);
    assert_eq!(size_on_drive(4097, 4096), 8192);
}

#[test]
fn a_block_size_that_cannot_be_read_is_taken_from_the_format() {
    const GIB: u64 = 1 << 30;
    assert_eq!(space("exfat", 64 * GIB, 0, 0).block, 128 * 1024);
    assert_eq!(space("vfat", 32 * GIB, 0, 1000).block, 16 * 1024);
    assert_eq!(space("smbfs", 900 * GIB, 0, 1 << 30).block, 128 * 1024);
    assert_eq!(space("exfat", 64 * GIB, 0, 32 * 1024).block, 32 * 1024);
}

#[test]
fn this_computer_lists_its_drives_and_knows_the_one_holding_a_folder() {
    let folder = tempdir().unwrap();
    assert!(!drives().unwrap().is_empty());
    let drive = drive_of(folder.path()).unwrap();
    let space = drive.space.unwrap();
    assert!(space.free <= space.total && space.block >= 512);
    assert!(!drive.file_system.is_empty());
    let identity = identity(folder.path()).unwrap();
    assert!(!identity.volume.is_empty());
    check_same(&identity).unwrap();
}

#[test]
fn a_zero_serial_number_and_a_device_name_say_nothing_about_the_drive() {
    let same =
        |one: &str, other: &str| Volume { id: one.into(), mount: PathBuf::new() }.is_drive(other);
    assert_eq!(same("1A2B-3C4D", "1A2B-3C4D"), Some(true));
    assert_eq!(same("1A2B-3C4D", "0000-3C4D"), Some(false));
    assert_eq!(same("//nas/games", "//nas/games"), Some(true));
    for unknown in ["", "0000-0000", "/dev/sdb1", r"E:\"] {
        assert_eq!(same(unknown, unknown), None, "{unknown}");
        assert_eq!(same("1A2B-3C4D", unknown), None, "{unknown}");
    }
}

#[test]
fn a_share_that_is_gone_is_offline_never_empty_or_full() {
    let parent = tempdir().unwrap();
    let share = parent.path().join("share");
    fs::create_dir(&share).unwrap();
    let previewed = identity(&share).unwrap();
    fs::remove_dir(&share).unwrap();
    for result in [drive_of(&share).map(drop), check_same(&previewed)] {
        assert!(matches!(result, Err(Error::DestinationOffline(_))), "{result:?}");
    }
    fs::write(&share, b"").unwrap();
    assert!(matches!(drive_of(&share), Err(Error::Io { .. })));
}

#[test]
fn a_share_that_stops_answering_is_offline() {
    let patience = Duration::from_millis(20);
    let hung = reachable(Path::new("share"), patience, move || {
        std::thread::sleep(patience * 10);
        Ok(())
    });
    assert!(matches!(hung, Err(Error::DestinationOffline(_))));
    let dropped =
        reachable(Path::new("share"), PATIENCE, || Err::<(), _>(ErrorKind::NotConnected.into()));
    assert!(matches!(dropped, Err(Error::DestinationOffline(_))));
}

fn card(volume: &str, network: bool) -> Identity {
    Identity { path: "card".into(), volume: volume.into(), total: 64 << 30, network }
}

#[test]
fn a_drive_swapped_after_the_preview_is_noticed() {
    let previewed = card("719F-3A7F", false);
    compare(&previewed, previewed.clone()).unwrap();
    let error = compare(&previewed, card("1A2B-3C4D", false)).unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error}");
    // Unmounted, the share's folder is just an empty local one.
    let error = compare(&card("//nas/games", true), card("disk", false)).unwrap_err();
    assert!(matches!(error, Error::DestinationOffline(_)), "{error}");
}

#[test]
fn a_destination_that_is_holds_or_lies_in_a_protected_folder_is_refused() {
    let folder = tempdir().unwrap();
    let vault = folder.path().join("vault");
    let card = folder.path().join("card");
    fs::create_dir_all(vault.join("roms")).unwrap();
    fs::create_dir(&card).unwrap();
    let protected = [vault.clone()];
    check_apart(&card, &protected).unwrap();
    check_apart(&folder.path().join("not-yet-made"), &protected).unwrap();
    for bad in [&vault, &vault.join("roms"), &vault.join("new/deeper"), &folder.path().into()] {
        assert!(check_apart(bad, &protected).is_err(), "{bad:?}");
    }
}

#[test]
fn a_destination_that_links_into_the_vault_is_refused() {
    let folder = tempdir().unwrap();
    let vault = folder.path().join("vault");
    let card = folder.path().join("card");
    fs::create_dir_all(vault.join("roms")).unwrap();
    fs::create_dir(&card).unwrap();
    fixtures::link(&vault.join("roms"), &folder.path().join("shortcut"));
    let protected = [vault.clone()];
    assert!(check_apart(&folder.path().join("shortcut"), &protected).is_err());
    assert!(check_apart(&folder.path().join("shortcut/gba"), &protected).is_err());

    // A link inside the destination is caught right before writing, even when new.
    assert_eq!(within(&card, "roms/a.gb").unwrap(), card.join("roms/a.gb"));
    fixtures::link(&vault, &card.join("roms"));
    assert!(within(&card, "roms/a.gb").is_err());
    fixtures::link(&folder.path().join("nowhere"), &card.join("dangling"));
    assert!(within(&card, "dangling").is_err());
    fs::create_dir(card.join("real")).unwrap();
    fixtures::link(&card.join("real"), &card.join("alias"));
    within(&card, "alias/a.gb").unwrap();
}

#[test]
fn a_path_that_climbs_out_of_the_destination_is_refused() {
    let card = tempdir().unwrap();
    for bad in ["", "/etc/passwd", "../a", "roms/../../a", "roms//a", "roms/.", "./a", "roms/"] {
        assert!(within(card.path(), bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_running_launcher_must_be_closed_first() {
    let folder = tempdir().unwrap();
    let name = format!("frontend-{}", std::process::id());
    #[cfg(unix)]
    let (program, wait) = (folder.path().join(&name), &["30"]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("/bin/sleep", &program).unwrap();
    // Windows has no `sleep`, but `ping` waits a second between two calls.
    #[cfg(windows)]
    let (program, wait) = (folder.path().join(format!("{name}.exe")), &["-n", "30", "127.0.0.1"]);
    #[cfg(windows)]
    fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
    let mut child =
        std::process::Command::new(&program).args(wait).stdout(Stdio::null()).spawn().unwrap();
    let running = check_closed(std::slice::from_ref(&name));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(running.unwrap_err().to_string(), format!("close {name} first"));
    check_closed(&[name]).unwrap();
}

#[test]
fn a_program_is_found_by_its_name_on_every_system() {
    assert!(is_program(r"C:\Games\LaunchBox\LaunchBox.exe", "LaunchBox.exe"));
    assert!(is_program("BigBox.exe", "bigbox"));
    assert!(is_program("/Applications/ES-DE.app/Contents/MacOS/es-de", "ES-DE"));
    assert!(is_program("/Applications/RetroArch.app/Contents/MacOS/bin", "retroarch"));
    assert!(!is_program("retroarch-assets", "retroarch"));
}

#[test]
fn a_share_login_is_never_kept() {
    assert_eq!(without_login("//kim:secret@nas/games"), "//nas/games");
    assert_eq!(without_login("//kim@nas/games"), "//nas/games");
    assert_eq!(without_login("kim@nas:/games"), "nas:/games");
    assert_eq!(without_login("https://kim:pw@nas/dav"), "https://nas/dav");
    assert_eq!(without_login("//nas/kim@home"), "//nas/kim@home");
    assert_eq!(without_login("/dev/disk4s1"), "/dev/disk4s1");
}

#[test]
fn linux_mount_tables_are_read_with_spaces_in_names() {
    let table = "# comment\n/dev/sdb1 /media/kim/GAME\\040CARD vfat rw 0 0\nbroken\n\
                 //nas/games /mnt/nas cifs rw 0 0\n";
    let found = mounts(table);
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0],
        Mount {
            source: "/dev/sdb1".into(),
            point: "/media/kim/GAME CARD".into(),
            file_system: "vfat".into()
        }
    );
    assert!(parse::is_network(&found[1].file_system));
}
