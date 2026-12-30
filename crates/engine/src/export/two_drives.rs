//! Exports whose folders lie on drives with other rules and other room.

use super::journal::begin;
use super::place::{Look, Part};
use super::plan::build;
use super::testing::{self, file, look, one_file, whole};
use super::write::run;
use super::{Blocker, Plan, Reason, Request, State};
use crate::catalog::files::FileKind;
use crate::catalog::releases::NewRelease;
use crate::testing::{listed_file, media, put, vault};
use crate::vault::Vault;
use formats::model::MediaType;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

const VIDEO: &str = "ES-DE/downloaded_media/gba/videos/Orbit_ One.mp4";

/// One game with a cover and a film of 5 GiB. The games go to one folder, the pictures to another.
fn library() -> (TempDir, Vault, Request, PathBuf) {
    let (dir, vault) = vault();
    let film = listed_file(&vault.catalog, FileKind::Media, "media/gba/Orbit.mp4", 5 << 30);
    let cover = put(&vault, FileKind::Media, "media/gba/Orbit.png", b"a cover");
    let release = NewRelease {
        media: vec![media(film, MediaType::Video), media(cover, MediaType::Cover)],
        ..one_file(&vault, "gba", "Orbit: One", "gba")
    };
    vault.catalog.add_release(&release).unwrap();
    let [card, pictures] = ["card", "pictures"].map(|name| dir.path().join(name));
    fs::create_dir(&card).unwrap();
    fs::create_dir(&pictures).unwrap();
    let mut request = whole("es-de-linux", &card, &["gba"]);
    request.folders.insert(Part::Pictures, pictures.clone());
    (dir, vault, request, pictures)
}

fn planned(vault: &Vault, request: &Request, file_systems: [&str; 2], free: [u64; 2]) -> Plan {
    let mut look: Look = look(request, "ext4");
    for (at, name) in ["one", "two"].into_iter().enumerate() {
        let drive = &mut look.drives[at];
        drive.identity.volume = name.into();
        (drive.file_system, drive.space.free) = (file_systems[at].into(), free[at]);
    }
    build(vault, request.clone(), look, &()).unwrap()
}

#[test]
fn a_file_has_to_fit_the_drive_that_it_goes_to_and_names_suit_both() {
    let (_dir, vault, request, _) = library();
    let room = [64 << 30; 2];
    let plan = planned(&vault, &request, ["ext4", "msdos"], room);
    let film = file(&plan, VIDEO);
    assert_eq!((film.state, &film.reason), (State::Excluded, &Some(Reason::TooLarge)));
    // The picture is found by the name of the game, so the game has the name that both can hold.
    assert_eq!(file(&plan, "ROMs/gba/Orbit_ One.gba").state, State::New);
    assert_eq!(file(&planned(&vault, &request, ["msdos", "ext4"], room), VIDEO).state, State::New);
}

#[test]
fn every_drive_needs_its_own_room_and_two_folders_on_one_drive_share_it() {
    let (_dir, vault, mut request, pictures) = library();
    let on = ["ext4", "ext4"];
    let films = 5 << 30;
    assert_eq!(planned(&vault, &request, on, [1 << 20, 6 << 30]).blockers, []);
    let blockers = planned(&vault, &request, on, [64 << 30, 1 << 30]).blockers;
    let [Blocker::Space { missing, folder }] = &blockers[..] else { panic!("{blockers:?}") };
    // The cover needs a block, too.
    assert_eq!((*missing, folder.as_ref()), (films + (32 << 10) - (1 << 30), Some(&pictures)));
    assert!(blockers[0].text().contains(&format!("more space in {}", pictures.display())));

    let mut look = look(&request, "ext4");
    look.drives.iter_mut().for_each(|drive| drive.space.free = films + (40 << 10));
    // Each part alone would fit.
    let plan = build(&vault, request.clone(), look, &()).unwrap();
    assert_eq!(plan.blockers.len(), 1, "{:?}", plan.blockers);
    request.without = vec![MediaType::Video];
    assert_eq!(super::testing::planned(&vault, &request).blockers, []);
}

#[test]
fn no_folder_is_made_on_another_drive_than_the_one_of_the_plan() {
    let (_dir, vault, request, _pictures) = library();
    let operation = begin(&vault, &testing::planned(&vault, &request)).unwrap();
    let elsewhere = planned(&vault, &request, ["ext4", "ext4"], [64 << 30; 2]);
    let stopped = run(&vault, elsewhere, operation, &()).unwrap_err();
    assert!(stopped.to_string().contains("was changed after the preview"), "{stopped}");
    assert!(!request.root.join("ROMs").exists());
}
