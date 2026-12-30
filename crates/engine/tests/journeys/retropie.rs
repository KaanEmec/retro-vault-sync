//! RetroPie shows only `image` and lists every disc it finds, as its EmulationStation does
//! (emulationstation-retropie.md, Media and Multi-disc).

use crate::cards::HIDDEN;
use crate::devices::{ALTERNATE, BLUE, sent, vault};
use crate::support::*;
use engine::export::{Answer, State};
use fixtures::{Snapshot, png};
use formats::model::MediaType;
use sha2::{Digest, Sha256};
use std::fs;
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
        [_, _, _, _, games, path] if path.ends_with("Sea/Voyage.m3u") => {
            format!("{sha256}\t{}\t0\t{sha256}\t{games}\t{path}\n", old.len())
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
