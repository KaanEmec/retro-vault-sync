use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::export::Request;
use crate::export::testing::{one_file, planned, restarted, single, whole, write};
use crate::testing::{details, media, part, put, vault, voyage};
use crate::vault::Vault;
use formats::model::SourceEntry;
use formats::rules;
use std::collections::HashSet;

/// 23 games with a title that the person changed, and two without.
fn edited(vault: &Vault) {
    for index in 0..25 {
        let id = single(vault, "gba", &format!("orbit{index}"), "gba");
        if index < 23 {
            let title = Edit::Set(format!("Orbit, Part {index}"));
            vault.catalog.edit(&[id], Field::Title, &title).unwrap();
        }
    }
}

fn report(vault: &Vault, target: &str, card: &std::path::Path, systems: &[&str]) -> Report {
    std::fs::create_dir_all(card).unwrap();
    Report::new(&planned(vault, &whole(target, card, systems)))
}

#[test]
fn export_report_starts_with_edited_titles_that_will_not_show() {
    let (dir, vault) = vault();
    edited(&vault);
    let card = dir.path().join("card");
    let trimui = report(&vault, "trimui", &card, &["gba"]);
    assert_eq!(trimui.losses[0].text(), "23 edited titles won't show.");
    let example = trimui.losses[0].example.as_ref().unwrap();
    assert_eq!((example.vault.as_str(), example.destination.as_str()), ("Orbit, Part 0", "orbit0"));
    let es_de = report(&vault, "es-de-linux", &card, &["gba"]);
    assert!(es_de.losses.iter().all(|loss| loss.kind != LossKind::Edit), "{:?}", es_de.losses);
}

#[test]
fn export_report_accounts_for_every_detail_and_picture() {
    let (dir, vault) = vault();
    // Each is of the kind that a target changes if it changes any.
    let long = "Orbit ".repeat(50);
    let value = |field| match field {
        Field::Title => long.trim(),
        Field::Rating => "0.86",
        Field::ReleaseDate => "1998-10",
        Field::LastPlayed => "2024-05-06T07:08:09",
        Field::Players => "2-4",
        Field::Hidden | Field::Favorite | Field::KidGame | Field::Completed | Field::Broken => {
            "true"
        }
        _ => "1",
    };
    let values: Vec<(Field, &str)> =
        Field::ALL.iter().map(|field| (*field, value(*field))).collect();
    let mut release = one_file(&vault, "gba", "orbit", "gba");
    let source = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    release.details = details(Some(source), &values);
    for kind in MediaType::ALL {
        let kinds = match kind {
            MediaType::Video => "mp4",
            MediaType::Manual => "pdf",
            _ => "png",
        };
        let path = format!("media/gba/{}/orbit.{kinds}", kind.folder());
        release.media.push(media(put(&vault, FileKind::Media, &path, path.as_bytes()), *kind));
    }
    vault.catalog.add_release(&release).unwrap();
    for target in rules::all() {
        let mut request = whole(&target.id, dir.path(), &["gba"]);
        request.root = dir.path().join("card");
        request.without = vec![MediaType::Manual];
        std::fs::create_dir_all(&request.root).unwrap();
        let plan = planned(&vault, &request);
        let report = Report::new(&plan);
        let lost: HashSet<Field> = report.losses.iter().filter_map(|loss| loss.field).collect();
        for &field in Field::ALL {
            // Cannoli changes only the title of a game with a folder of its own, and this has one file.
            let one_file_keeps = target.id == "cannoli" && field == Field::Title;
            let kept = target.field(field).is_some_and(|r| r.changed.is_none() || one_file_keeps);
            assert!(kept != lost.contains(&field), "{}: {field}", target.id);
        }
        let lost: HashSet<MediaType> = report.losses.iter().filter_map(|loss| loss.media).collect();
        for &kind in MediaType::ALL {
            let written =
                plan.files.iter().any(|f| f.what == What::Media(kind) && plan.is_written(f));
            let left_out = kind == MediaType::Manual;
            let ways = [written, left_out, lost.contains(&kind)];
            assert_eq!(ways.iter().filter(|way| **way).count(), 1, "{}: {kind}", target.id);
        }
    }
}

#[test]
fn export_report_shows_what_a_target_makes_of_a_value_and_no_false_alarm() {
    let (dir, vault) = vault();
    let mut exact = one_file(&vault, "gba", "Orbit", "gba");
    exact.details = details(
        None,
        &[
            (Field::ReleaseDate, "1998-10-03"),
            (Field::Rating, "0.8"),
            (Field::Players, "2"),
            (Field::SortTitle, "Orbit"),
        ],
    );
    vault.catalog.add_release(&exact).unwrap();
    let card = dir.path().join("card");
    for target in ["es-de-linux", "batocera", "retropie", "allium"] {
        let losses = report(&vault, target, &card, &["gba"]).losses;
        let changed = losses.iter().find(|loss| loss.kind == LossKind::Changed);
        assert_eq!(changed, None, "{target}");
        assert!(losses.iter().all(|loss| loss.field != Some(Field::SortTitle)), "{target}");
    }

    let mut other = one_file(&vault, "gba", "Drift", "gba");
    other.details = details(None, &[(Field::ReleaseDate, "1998"), (Field::Rating, "0.86")]);
    vault.catalog.add_release(&other).unwrap();
    let losses = report(&vault, "es-de-linux", &card, &["gba"]).losses;
    let shown: Vec<_> = losses.iter().map(|l| l.example.clone().unwrap().destination).collect();
    assert_eq!(shown, ["1998-01-01", "0.9"]);
    assert_eq!(
        losses[0].text(),
        "1 release date changes: a missing month or day becomes the first."
    );
}

#[test]
fn export_report_counts_the_regions_that_an_older_recalbox_does_not_know() {
    let (dir, vault) = vault();
    for (title, region) in [("Orbit", "USA; Hong Kong"), ("Drift", "Taiwan"), ("Tide", "Japan")] {
        let mut release = one_file(&vault, "gba", title, "gba");
        release.details = details(None, &[(Field::Region, region)]);
        vault.catalog.add_release(&release).unwrap();
    }
    let lost = |target| report(&vault, target, &dir.path().join("card"), &["gba"]).losses;
    let texts: Vec<_> = lost("recalbox-9").iter().map(Loss::text).collect();
    let left_out = "1 region changes: a region that Recalbox 9 has no code for is left out.";
    assert_eq!(texts, ["1 region won't show.", left_out]);
    assert_eq!(lost("recalbox-10.0"), []);
}

/// `RomDirectoryWalker.kt` of Cannoli at 7755e37 names a game with discs after its folder.
#[test]
fn export_report_names_a_title_that_cannoli_takes_from_the_folder() {
    let (dir, vault) = vault();
    voyage(&vault);
    let losses = report(&vault, "cannoli", &dir.path().join("card"), &["psx"]).losses;
    let title = losses.iter().find(|loss| loss.field == Some(Field::Title)).unwrap();
    assert_eq!(
        title.text(),
        "1 title changes: a game with a folder of its own shows the name of that folder."
    );
    let example = title.example.as_ref().unwrap();
    assert_eq!((example.vault.as_str(), example.destination.as_str()), ("Voyage & Tide", "Voyage"));
}

#[test]
fn export_report_names_unknown_fields_once_for_all_games() {
    let (dir, vault) = vault();
    let source = vault.catalog.add_source("es-de", None, "/cards/old").unwrap();
    for (title, extra) in [
        ("Orbit", vec![("shelf", "B2"), ("@id", "7"), ("mood", "")]),
        ("Drift", vec![("shelf", "C1")]),
        ("Tide", vec![]),
    ] {
        let id = single(&vault, "gba", title, "gba");
        let extra = extra.into_iter().map(|(name, value)| (name.into(), value.into())).collect();
        let (key, folder) = (format!("gba/{title}.gba"), "gba".into());
        let entry = SourceEntry { key, folder, extra, ..SourceEntry::default() };
        vault.catalog.keep_record(source, Some(id), &entry).unwrap();
    }
    let losses = report(&vault, "es-de-linux", &dir.path().join("card"), &["gba"]).losses;
    let texts: Vec<_> = losses.iter().map(Loss::text).collect();
    let line = "2 games have fields that only the old library knows. They stay in the vault: id, \
                shelf.";
    assert_eq!(texts, [line]);
}

#[test]
fn export_report_calls_a_title_lost_where_only_arcade_games_get_one() {
    let (dir, vault) = vault();
    let id = single(&vault, "gba", "orbit", "gba");
    vault.catalog.edit(&[id], Field::Title, &Edit::Set("Orbit & Moon".into())).unwrap();
    let losses = report(&vault, "garlicos", &dir.path().join("card"), &["gba"]).losses;
    assert_eq!(losses[0].text(), "1 edited title won't show.");
    assert_eq!(losses[0].example.as_ref().unwrap().destination, "orbit");
}

#[test]
fn export_report_names_the_chosen_cover_and_changed_file_names() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    let mut odd = one_file(&vault, "gba", "What", "gba");
    odd.parts = vec![part(
        "What?.gba",
        put(&vault, FileKind::Rom, "roms/gba/What_.gba", b"odd"),
        crate::catalog::releases::Role::Entry,
    )];
    vault.catalog.add_release(&odd).unwrap();
    let report = report(&vault, "onion", &dir.path().join("card"), &["psx", "gba"]);
    let cover = &report.covers[0];
    assert_eq!((cover.release, cover.out_of), (id, 2));
    assert_eq!(cover.cover, "media/psx/covers/Voyage.png");
    assert_eq!(report.renamed, [Renamed { from: "What?.gba".into(), to: "What_.gba".into() }]);
}

#[test]
fn export_report_tells_losses_from_what_was_left_out() {
    let (dir, vault) = vault();
    let mut release = one_file(&vault, "gba", "Orbit", "gba");
    for kind in [MediaType::Cover, MediaType::Video] {
        let path = format!("media/gba/{}/Orbit.mp4", kind.folder());
        release.media.push(media(put(&vault, FileKind::Media, &path, b"x"), kind));
    }
    vault.catalog.add_release(&release).unwrap();
    let onion = report(&vault, "onion", dir.path().join("card").as_path(), &["gba"]);
    assert_eq!(onion.losses[0].text(), "1 game has a video that won't show.");
    let mut request: Request = whole("es-de-linux", &dir.path().join("card"), &["gba"]);
    request.without = vec![MediaType::Video];
    let es_de = Report::new(&planned(&vault, &request));
    assert_eq!(es_de.losses, []);
    assert_eq!(es_de.left_out, [LeftOut { media: MediaType::Video, files: 1 }]);
}

#[test]
fn export_report_can_be_opened_after_a_restart() {
    let (dir, vault) = vault();
    edited(&vault);
    let card = dir.path().join("card");
    std::fs::create_dir(&card).unwrap();
    let plan = planned(&vault, &whole("trimui", &card, &["gba"]));
    let (operation, written) = write(&vault, plan, &()).unwrap();
    let vault = restarted(vault);
    assert_eq!(Report::open(&vault.catalog, operation).unwrap(), Some(written));
}

#[test]
fn export_report_leaves_at_most_three_steps() {
    let (dir, vault) = vault();
    for system in ["ps3", "psvita", "wiiu", "n3ds", "switch", "xbox360", "gba"] {
        single(&vault, system, "Orbit", "iso");
    }
    let systems = ["ps3", "psvita", "wiiu", "n3ds", "switch", "xbox360", "gba"];
    for target in rules::all() {
        let report = report(&vault, &target.id, &dir.path().join("card"), &systems);
        assert!(report.steps.len() <= 3, "{}: {:?}", target.id, report.steps);
        assert!(report.steps.starts_with(&target.steps), "{}", target.id);
    }
}

#[test]
fn export_report_has_a_copy_without_names_and_paths() {
    let (dir, vault) = vault();
    edited(&vault);
    voyage(&vault);
    let card = dir.path().join("ada-lovelace");
    std::fs::create_dir(&card).unwrap();
    fixtures::write(&card, "Roms/GBA/orbit1.gba", b"other");
    let plan = planned(&vault, &whole("trimui", &card, &["gba", "psx"]));
    let (_, mut report) = write(&vault, plan, &()).unwrap();
    report.notes.push(("Roms/GBA/orbit2.gba".into(), "Orbit is shortened".into()));
    assert!(!report.failed.is_empty() && !report.skipped.is_empty());
    let text = report.without_names();
    assert!(text.contains("23 edited titles won't show."), "{text}");
    assert!(text.contains("Skipped: 1 changed at the destination"), "{text}");
    for secret in ["rbit", "oyage", "ada-", "/", ".gba", ".png"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn a_folder_only_launcher_says_first_that_titles_and_artwork_stay() {
    let (dir, vault) = vault();
    edited(&vault);
    let only_games: Vec<_> = rules::all().iter().filter(|t| t.keeps_only_games()).collect();
    assert_eq!(only_games.len(), 8);
    for target in only_games {
        let report = report(&vault, &target.id, &dir.path().join(&target.id), &["gba"]);
        let line = "Titles and artwork stay in your vault.";
        assert_eq!(report.notices[0].text(), line, "{}", target.id);
        assert_eq!(report.first_line().as_deref(), Some(line), "{}", target.id);
        assert_eq!(report.losses[0].text(), "23 edited titles won't show.", "{}", target.id);
    }
    let other = report(&vault, "trimui", &dir.path().join("card"), &["gba"]);
    assert_eq!(other.first_line(), None);
}
