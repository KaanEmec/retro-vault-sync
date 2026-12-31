//! RetroPie shows only `image` and lists every disc it finds, as its EmulationStation does
//! (emulationstation-retropie.md, Media and Multi-disc).

use crate::cards::HIDDEN;
use crate::devices::{ALTERNATE, BLUE, sent, vault};
use crate::stopped::End;
use crate::support::*;
use engine::export::write::resume;
use engine::export::{Answer, State};
use fixtures::{Snapshot, png};
use formats::model::MediaType;
use sha2::{Digest, Sha256};
use std::fs;
use std::sync::atomic::AtomicU32;
use tempfile::tempdir;

#[test]
fn retropie_shows_the_cover_as_the_image_and_it_comes_back_as_one_cover() {
    let (card, _) = sent("retropie", |_| {});
    let gba = card.path().join("RetroPie/roms/gba");
    let list = fs::read_to_string(gba.join("gamelist.xml")).unwrap();
    assert!(list.contains("<image>./images/Orbit (World) (Rev 1)-image.png</image>"), "{list}");
    assert_eq!(colour(&gba.join("images/Orbit (World) (Rev 1)-image.png")), BLUE);
    let psx = card.path().join("RetroPie/roms/psx/images/Sea/Voyage-image.png");
    assert_eq!(colour(&psx), ALTERNATE);

    let (_dir, other) = new_vault();
    import(&other, &read(card.path(), None));
    for game in games(&other) {
        let kinds: Vec<MediaType> = game.media.iter().map(|media| media.kind).collect();
        let covers = kinds.iter().filter(|kind| **kind == MediaType::Cover).count();
        assert!(
            covers <= 1 && !kinds.contains(&MediaType::Screenshot),
            "{}: {kinds:?}",
            game.title()
        );
    }
}

const THEIR_LIST: &str = "<gameList><game><path>./Orbit (World) (Rev 1).gba</path><name>Orbit\
                          </name><image>./images/Orbit (World) (Rev 1)-image.png</image></game>\
                          </gameList>";

/// A card that the person's scraper filled, with discs where RetroPie lists them.
#[test]
fn retropie_replaces_no_picture_or_playlist_of_the_person_without_a_yes() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let (gba, psx) = (card.path().join("RetroPie/roms/gba"), card.path().join("RetroPie/roms/psx"));
    let picture = "images/Orbit (World) (Rev 1)-image.png";
    fixtures::write(&gba, picture, &png(40, 40, [1, 2, 3]));
    fixtures::write(&gba, "gamelist.xml", THEIR_LIST.as_bytes());
    fixtures::write(&psx, "Sea/Voyage.m3u", b"Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n");
    fixtures::write(&psx, "Sea/Voyage/D1/Day.cue", b"theirs");
    let before = Snapshot::take(card.path());
    let mut request = request(&vault, "retropie", card.path());
    let plan = plan_export(&vault, &request);
    let state = |path: &str| plan.files.iter().find(|file| file.path == path).unwrap().state;
    let (image, playlist) =
        (format!("RetroPie/roms/gba/{picture}"), "RetroPie/roms/psx/Sea/Voyage.m3u".to_string());
    assert_eq!((state(&image), state(&playlist)), (State::Conflicting, State::Conflicting));

    export(&vault, &request);
    let changed = before.diff(&Snapshot::take(card.path()));
    let mut theirs = changed.changed.iter().chain(&changed.removed);
    assert!(theirs.all(|path| path.ends_with("gamelist.xml")), "{changed:?}");
    let list = fs::read_to_string(gba.join("gamelist.xml")).unwrap();
    assert!(list.contains(&format!("<image>./{picture}</image>")), "{list}");
    assert_eq!(colour(&gba.join(picture)), [1, 2, 3]);
    assert!(psx.join("Sea/.multi-disc/Voyage/D1/Day.cue").is_file());

    // With a yes, ours takes its place.
    let plan = plan_export(&vault, &request);
    let shown = plan.files.iter().find(|file| file.path == image).unwrap().shown.clone().unwrap();
    request.answers.insert(image.clone(), Answer::Replace { shown });
    export(&vault, &request);
    assert_eq!(colour(&gba.join(picture)), BLUE);
}

const MINE: &str = "<gameList><game><path>./Sea/Voyage.m3u</path><name>Voyage</name>\
                    <image>./images/mine.png</image></game></gameList>";

/// The person's list names a picture of their own for a game that has only a cover in the vault.
#[test]
fn retropie_points_the_image_of_the_person_at_ours_only_with_a_yes() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let psx = card.path().join("RetroPie/roms/psx");
    fixtures::write(&psx, "images/mine.png", &png(40, 40, [1, 2, 3]));
    fixtures::write(&psx, "gamelist.xml", MINE.as_bytes());
    let before = Snapshot::take(card.path());
    let mut request = request(&vault, "retropie", card.path());
    let plan = plan_export(&vault, &request);
    let ours = "RetroPie/roms/psx/images/Sea/Voyage-image.png";
    let file = plan.files.iter().find(|file| file.path == ours).unwrap();
    assert_eq!(file.state, State::Conflicting);
    let shown = file.shown.clone().unwrap();
    assert_eq!(shown.path, "RetroPie/roms/psx/images/mine.png");

    export(&vault, &request);
    let changed = before.diff(&Snapshot::take(card.path()));
    let mut theirs = changed.changed.iter().chain(&changed.removed);
    assert!(theirs.all(|path| path.ends_with("gamelist.xml")), "{changed:?}");
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    assert!(list.contains("<image>./images/mine.png</image>"), "{list}");
    assert!(!psx.join("images/Sea/Voyage-image.png").exists());

    // With a yes, the list names ours, and their picture stays where it is.
    request.answers.insert(ours.into(), Answer::Replace { shown });
    export(&vault, &request);
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    assert!(list.contains("<image>./images/Sea/Voyage-image.png</image>"), "{list}");
    assert_eq!(colour(&psx.join("images/Sea/Voyage-image.png")), ALTERNATE);
    assert_eq!(colour(&psx.join("images/mine.png")), [1, 2, 3]);
}

/// A yes about the person's picture holds until the list names ours, wherever the export stops.
#[test]
fn retropie_keeps_a_yes_about_the_image_of_the_person_until_the_list_names_ours() {
    let (_dir, vault) = vault();
    let ours = "RetroPie/roms/psx/images/Sea/Voyage-image.png";
    let mut at = 0;
    loop {
        let card = tempdir().unwrap();
        let psx = card.path().join("RetroPie/roms/psx");
        fixtures::write(&psx, "images/mine.png", &png(40, 40, [1, 2, 3]));
        fixtures::write(&psx, "gamelist.xml", MINE.as_bytes());
        let mut request = request(&vault, "retropie", card.path());
        request.scope.systems = vec!["psx".into()];
        let plan = plan_export(&vault, &request);
        let shown = plan.files.iter().find(|file| file.path == ours).unwrap().shown.clone();
        request.answers.insert(ours.into(), Answer::Replace { shown: shown.unwrap() });
        let end = End { at, step: AtomicU32::new(0), crash: false };
        let finished = write(&vault, plan_export(&vault, &request), &end).is_ok();
        end.check(finished);
        if !finished {
            let operation = vault.catalog.operations().unwrap()[0].id;
            let report = resume(&vault, operation, &()).unwrap();
            assert_eq!(report.skipped, [], "step {at}");
        }
        let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
        assert!(list.contains("<image>./images/Sea/Voyage-image.png</image>"), "step {at}: {list}");
        assert_eq!(colour(&psx.join("images/mine.png")), [1, 2, 3]);
        if finished {
            break;
        }
        at += 1;
    }
    assert!(at > 3, "only {at} steps");
}

/// RetroPie's own scraper names its pictures from the home folder, which is the export root. A
/// path that leads nowhere on the card is theirs as well.
#[test]
fn retropie_asks_before_it_replaces_a_picture_that_its_scraper_named() {
    let scraped = ".emulationstation/downloaded_images/psx/Voyage-image.png";
    let written = [
        (format!("~/{scraped}"), scraped.to_string()),
        (format!("/home/pi/{scraped}"), scraped.to_string()),
        ("/media/usb0/Voyage.png".into(), "/media/usb0/Voyage.png".into()),
    ];
    for (written, theirs) in written {
        let (_dir, vault) = vault();
        let card = tempdir().unwrap();
        let psx = card.path().join("RetroPie/roms/psx");
        let list = format!(
            "<gameList><game><path>./Sea/Voyage.m3u</path><name>Voyage</name>\
             <image>{written}</image></game></gameList>"
        );
        fixtures::write(card.path(), scraped, &png(40, 40, [1, 2, 3]));
        // A file of the same name at the root is no sign of the one on the device.
        fixtures::write(card.path(), "Voyage.png", &png(40, 40, [4, 5, 6]));
        fixtures::write(&psx, "gamelist.xml", list.as_bytes());
        let mut request = request(&vault, "retropie", card.path());
        let plan = plan_export(&vault, &request);
        let ours = "RetroPie/roms/psx/images/Sea/Voyage-image.png";
        let file = plan.files.iter().find(|file| file.path == ours).unwrap();
        assert_eq!(file.state, State::Conflicting, "{written}");
        let shown = file.shown.clone().unwrap();
        assert_eq!(shown.path, theirs);

        export(&vault, &request);
        let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
        assert!(list.contains(&format!("<image>{written}</image>")), "{list}");

        request.answers.insert(ours.into(), Answer::Replace { shown });
        export(&vault, &request);
        let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
        assert!(list.contains("<image>./images/Sea/Voyage-image.png</image>"), "{list}");
        assert_eq!(colour(&card.path().join(scraped)), [1, 2, 3]);
    }
}

/// After an export, the person points the list at a picture of their own.
#[test]
fn retropie_keeps_an_image_that_the_person_chose_after_an_export() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let request = request(&vault, "retropie", card.path());
    export(&vault, &request);
    let psx = card.path().join("RetroPie/roms/psx");
    fixtures::write(&psx, "images/mine.png", &png(40, 40, [1, 2, 3]));
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    let ours = "<image>./images/Sea/Voyage-image.png</image>";
    assert!(list.contains(ours), "{list}");
    let mine = "<image>./images/mine.png</image>";
    fs::write(psx.join("gamelist.xml"), list.replace(ours, mine)).unwrap();

    let plan = plan_export(&vault, &request);
    let path = "RetroPie/roms/psx/images/Sea/Voyage-image.png";
    let file = plan.files.iter().find(|file| file.path == path).unwrap();
    assert_eq!(file.state, State::Conflicting);
    export(&vault, &request);
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    assert!(list.contains(mine), "{list}");
}

/// A card that a build before 1.0 wrote: discs beside the playlist, with `hidden` entries that
/// RetroPie honours only in kiosk mode. The playlist moves to the new discs, and nothing of the
/// old layout goes: the old discs stay until the person deletes them (a known limit).
#[test]
fn retropie_over_an_older_export_points_the_playlist_at_the_new_discs_and_deletes_nothing() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    let request = request(&vault, "retropie", card.path());
    export(&vault, &request);
    let psx = card.path().join("RetroPie/roms/psx");
    fs::rename(psx.join("Sea/.multi-disc/Voyage"), psx.join("Sea/Voyage")).unwrap();
    fs::remove_dir(psx.join("Sea/.multi-disc")).unwrap();
    let old = "Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n";
    fs::write(psx.join("Sea/Voyage.m3u"), old).unwrap();
    let hidden = |name: &str, path: &str| {
        format!(
            "\t<game>\n\t\t<path>./Sea/Voyage/{path}</path>\n\t\t<name>{name}</name>\n\t\t<hidden>true</hidden>\n\t</game>\n"
        )
    };
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    let entries = hidden("Day", "D1/Day.cue") + &hidden("Night", "D2/Night.cue") + "</gameList>";
    fs::write(psx.join("gamelist.xml"), list.replace("</gameList>", &entries)).unwrap();
    // The record says what that build wrote.
    let record = card.path().join(".retro-vault-sync/manifest.tsv");
    let sha256: String = Sha256::digest(old).iter().map(|byte| format!("{byte:02x}")).collect();
    let text =
        fs::read_to_string(&record).unwrap().replace("Sea/.multi-disc/Voyage/", "Sea/Voyage/");
    let line = |line: &str| match line.split('\t').collect::<Vec<_>>()[..] {
        [_, _, _, _, games, apps, path] if path.ends_with("Sea/Voyage.m3u") => {
            format!("{sha256}\t{}\t0\t{sha256}\t{games}\t{apps}\t{path}\n", old.len())
        }
        _ => format!("{line}\n"),
    };
    fs::write(&record, text.lines().map(line).collect::<String>()).unwrap();
    let before = Snapshot::take(card.path());

    export(&vault, &request);
    let changed = before.diff(&Snapshot::take(card.path()));
    assert_eq!(changed.removed, [] as [String; 0]);
    assert_eq!(fs::read_to_string(psx.join("Sea/Voyage.m3u")).unwrap(), HIDDEN);
    for disc in ["D1/Day.cue", "D2/Night.cue"] {
        assert!(
            psx.join("Sea/Voyage").join(disc).is_file()
                && psx.join("Sea/.multi-disc/Voyage").join(disc).is_file()
        );
    }
    // Every entry names a file that is there.
    let list = fs::read_to_string(psx.join("gamelist.xml")).unwrap();
    for path in list.split("<path>./").skip(1).map(|rest| &rest[..rest.find("</path>").unwrap()]) {
        assert!(psx.join(path).is_file(), "{path}");
    }
}
