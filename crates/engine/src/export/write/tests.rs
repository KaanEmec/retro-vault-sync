use super::*;
use crate::catalog::files::FileKind;
use crate::catalog::operations::OperationKind;
use crate::catalog::releases::Role;
use crate::export::Request;
use crate::export::journal::{Leftover, Stored, discard, unfinished};
use crate::export::testing::{
    on_device, one_file, planned, replace, restarted, single, whole, write,
};
use crate::testing::{game, media, part, put, vault, voyage};
use fixtures::{Snapshot, png};
use formats::model::MediaType;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::TempDir;

/// Three consoles, a game on two discs, real pictures and a changed title.
fn library() -> (TempDir, Vault, PathBuf) {
    let (dir, vault) = vault();
    voyage(&vault);
    for (system, title, kind) in
        [("gba", "Orbit", "gba"), ("gba", "Kite", "gba"), ("nes", "Salt", "nes")]
    {
        let mut release = one_file(&vault, system, title, kind);
        release.details = crate::testing::details(
            None,
            &[(formats::model::Field::Title, &format!("The {title}"))],
        );
        let cover = format!("media/{system}/covers/{title}.png");
        let cover = put(&vault, FileKind::Media, &cover, &png(300, 400, [title.len() as u8, 2, 3]));
        release.media = vec![media(cover, MediaType::Cover)];
        vault.catalog.add_release(&release).unwrap();
    }
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    (dir, vault, card)
}

const SYSTEMS: [&str; 3] = ["gba", "nes", "psx"];

fn export(vault: &Vault, request: &Request) -> Report {
    write(vault, planned(vault, request), &()).unwrap().1
}

/// Every path that a `miyoogamelist.xml` on the card names, below its console folder.
fn listed(card: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for console in ["GBA", "FC", "PS"] {
        let folder = card.join("Roms").join(console);
        let Ok(text) = fs::read_to_string(folder.join("miyoogamelist.xml")) else { continue };
        for tag in ["path", "image"] {
            let start = format!("<{tag}>");
            let values = text.split(&start).skip(1).filter_map(|rest| rest.split('<').next());
            found.extend(values.map(|path| folder.join(path.trim_start_matches("./"))));
        }
    }
    found
}

/// Ends the program at its `n`th step.
struct Kill {
    after: u32,
    steps: AtomicU32,
}

impl Progress for Kill {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        if self.steps.fetch_add(1, Ordering::Relaxed) == self.after {
            panic!("killed");
        }
    }
}

#[test]
fn export_write_brings_everything_and_the_second_time_nothing() {
    let (_dir, vault, card) = library();
    let request = whole("onion", &card, &SYSTEMS);
    let before = Snapshot::take(&vault.root().join("roms"));
    let report = export(&vault, &request);
    // The covers of the two-disc game aren't pictures.
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert_eq!((report.games, report.games_added), (4, 4));
    assert!(listed(&card).len() >= 6);
    assert!(listed(&card).iter().all(|path| path.is_file()), "{:?}", listed(&card));
    assert!(before.diff(&Snapshot::take(&vault.root().join("roms"))).is_empty());

    let request = Request { without: Vec::new(), ..whole("onion", &card, &["gba", "nes"]) };
    let after = Snapshot::take(&card);
    let plan = planned(&vault, &request);
    assert!(plan.is_up_to_date(), "{:#?}", plan.files);
    let (_, report) = write(&vault, plan, &()).unwrap();
    assert_eq!((report.files_written, report.files_updated, report.games_added), (0, 0, 0));
    assert!(after.diff(&Snapshot::take(&card)).is_empty());
}

#[test]
fn export_write_killed_anywhere_leaves_no_list_that_names_an_absent_file() {
    let mut finished = false;
    for step in [0, 1, 2, 5, 9, 13, 14, 15, 17, 19, 21, 23, 24, 25, 26, 27, 200] {
        let (_dir, vault, card) = library();
        let request = whole("onion", &card, &SYSTEMS);
        let plan = planned(&vault, &request);
        let kill = Kill { after: step, steps: AtomicU32::new(0) };
        let ended = catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &kill)));
        finished |= ended.is_ok();
        let absent = listed(&card).into_iter().find(|path| !path.is_file());
        assert_eq!(absent, None, "step {step}");
        // Every file with its own name is whole.
        for game in ["Orbit", "Kite"] {
            if let Ok(bytes) = fs::read(card.join(format!("Roms/GBA/{game}.gba"))) {
                assert_eq!(bytes, format!("gba {game}").as_bytes(), "step {step}");
            }
        }

        // The app starts again and goes on.
        let vault = restarted(vault);
        let operation = vault.catalog.operations().unwrap()[0].clone();
        if ended.is_err() {
            assert_eq!(operation.state, OperationState::Interrupted);
            resume(&vault, operation.id, &()).unwrap();
        }
        assert_eq!(listed(&card).iter().filter(|path| !path.is_file()).count(), 0);
        assert!(!paths_below(&card).iter().any(|path| path.ends_with(".part")), "step {step}");
        assert!(planned(&vault, &whole("onion", &card, &["gba", "nes"])).is_up_to_date());
    }
    assert!(finished, "the last step has to be behind the end");
}

#[test]
fn export_write_never_touches_saves_and_files_of_others() {
    let (_dir, vault, card) = library();
    let own: [(&str, &[u8]); 4] = [
        ("Roms/GBA/Orbit.sav", b"forty hours"),
        ("Roms/GBA/notes.txt", b"unrelated"),
        ("Saves/CurrentProfile/saves/gpSP/Kite.srm", b"more hours"),
        ("Roms/GBA/Imgs/Kite.png", b"drawn by hand"),
    ];
    fixtures::tree(&card, &own);
    let request = whole("onion", &card, &["gba"]);
    let report = export(&vault, &request);
    for (path, bytes) in own {
        assert_eq!(fs::read(card.join(path)).unwrap(), bytes, "{path}");
    }
    let skipped = &report.skipped[0];
    assert_eq!(skipped.path.as_deref(), Some("Roms/GBA/Imgs/Kite.png"));
    assert_eq!(skipped.reason, Reason::ChangedThere);
}

#[test]
fn export_write_replaces_a_changed_cover_only_after_a_yes() {
    let (_dir, vault, card) = library();
    let mut request = whole("onion", &card, &["gba"]);
    export(&vault, &request);
    let cover = "Roms/GBA/Imgs/Orbit.png";
    let ours = fs::read(card.join(cover)).unwrap();
    fs::write(card.join(cover), b"changed on the card").unwrap();

    assert_eq!(export(&vault, &request).skipped[0].path.as_deref(), Some(cover));
    assert_eq!(fs::read(card.join(cover)).unwrap(), b"changed on the card");
    replace(&vault, &mut request, cover);
    assert_eq!(export(&vault, &request).files_updated, 1);
    assert!(fs::read(card.join(cover)).unwrap() == ours);
}

#[test]
fn export_write_notices_a_file_that_appeared_after_the_plan() {
    let (_dir, vault, card) = library();
    let plan = planned(&vault, &whole("onion", &card, &["gba"]));
    fixtures::write(&card, "Roms/GBA/Orbit.gba", b"put there in the meantime");
    let (_, report) = write(&vault, plan, &()).unwrap();
    assert_eq!(report.failed[0].reason, Reason::ChangedThere);
    assert_eq!(fs::read(card.join("Roms/GBA/Orbit.gba")).unwrap(), b"put there in the meantime");
}

#[test]
fn export_write_keeps_the_old_list_and_the_games_only_it_knows() {
    let (_dir, vault, card) = library();
    let old = b"<?xml version=\"1.0\"?>\n<gameList>\n\t<game>\n\t\t<path>./Mine.gba</path>\n\t\t<name>Only Here</name>\n\t</game>\n</gameList>\n";
    fixtures::write(&card, "Roms/GBA/miyoogamelist.xml", old);
    fixtures::write(&card, "Roms/FC/miyoogamelist.xml", b"<gameList><game><path>./cut");
    let report = export(&vault, &whole("onion", &card, &["gba", "nes"]));

    let list = fs::read_to_string(card.join("Roms/GBA/miyoogamelist.xml")).unwrap();
    assert!(list.contains("Only Here") && list.contains("The Orbit"), "{list}");
    let kept = fs::read_dir(card.join(KEPT)).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read(kept.join("Roms/GBA/miyoogamelist.xml")).unwrap(), old);
    // The broken one stays, and the report names it.
    let broken = fs::read(card.join("Roms/FC/miyoogamelist.xml")).unwrap();
    assert_eq!(broken, b"<gameList><game><path>./cut");
    let named = report.skipped.iter().find(|item| item.reason == Reason::UnreadableList).unwrap();
    assert_eq!(named.path.as_deref(), Some("Roms/FC/miyoogamelist.xml"));
}

#[test]
fn export_write_removes_the_caches_that_would_hide_new_games() {
    let (_dir, vault, card) = library();
    fixtures::write(&card, "Roms/GBA/GBA_cache6.db", b"stale");
    fixtures::write(&card, "Roms/MD/MD_cache6.db", b"not part of this export");
    fixtures::write(&card, "Roms/GBA/GBA_cache2.db", b"older");
    let request = whole("onion", &card, &["gba"]);
    let notes = export(&vault, &request).notes;
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].0, "Roms/GBA/GBA_cache2.db and 1 more");
    assert!(notes[0].1.starts_with("Removed"), "{notes:?}");
    assert!(!card.join("Roms/GBA/GBA_cache6.db").exists());
    assert!(card.join("Roms/MD/MD_cache6.db").exists());
}

#[test]
fn export_write_merges_edits_the_launcher_had_not_saved() {
    for target in ["batocera", "knulli"] {
        unsaved_edits_go_into_the_list_of(target);
    }
}

fn unsaved_edits_go_into_the_list_of(target: &str) {
    let (_dir, vault, card) = library();
    let list = |name: &str, favorite: &str| {
        format!(
            "<?xml version=\"1.0\"?>\n<gameList>\n\t<game>\n\t\t<path>./Mine.gba</path>\n\t\t<name>{name}</name>\n{favorite}\t</game>\n</gameList>\n"
        )
    };
    let recovery = "system/configs/emulationstation/recovery";
    let [pending, outdated, other] =
        ["gba/1.xml", "gba/2.xml", "snes/3.xml"].map(|name| format!("{recovery}/{name}"));
    let (pending, outdated, other) = (&pending, &outdated, &other);
    let old = list("Mine", "");
    let root = format!("<gameList parentHash=\"{}\">", old.len());
    let edit = list("Renamed On The Device", "\t\t<favorite>true</favorite>\n")
        .replace("<gameList>", &root);
    fixtures::write(&card, "roms/gba/gamelist.xml", old.as_bytes());
    fixtures::write(&card, pending, edit.as_bytes());
    // Of a list with another size. A new list could happen to have it.
    let older = "<gameList parentHash=\"9\"><game><path>./Mine.gba</path><name>Old</name></game></gameList>";
    fixtures::write(&card, outdated, older.as_bytes());
    fixtures::write(&card, other, older.as_bytes());
    let request = whole(target, &card, &["gba"]);
    let plan = planned(&vault, &request);
    assert_eq!(plan.notices, [place::Notice::UnsavedEdits { files: 1 }]);
    // It must not advise an import first, as the app never exports to what it imported.
    assert!(!plan.notices[0].text().contains("import"));
    write(&vault, plan, &()).unwrap();
    let merged = fs::read_to_string(card.join("roms/gba/gamelist.xml")).unwrap();
    assert!(merged.contains("Renamed On The Device") && merged.contains("<favorite>true"));
    assert!(!card.join(pending).exists() && !card.join(outdated).exists());
    assert!(card.join(other).exists(), "its list didn't change");
    let kept = fs::read_dir(card.join(KEPT)).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read_to_string(kept.join(pending)).unwrap(), edit);
    assert_eq!(fs::read_to_string(kept.join(outdated)).unwrap(), older);
}

#[test]
fn export_write_stops_when_the_vault_file_is_not_what_was_imported() {
    let (_dir, vault, card) = library();
    fs::write(vault.root().join("roms/gba/Orbit.gba"), b"rotten").unwrap();
    let report = export(&vault, &whole("onion", &card, &["gba"]));
    assert!(!card.join("Roms/GBA/Orbit.gba").exists());
    assert!(matches!(report.failed[0].reason, Reason::Failed { .. }));
    let list = fs::read_to_string(card.join("Roms/GBA/miyoogamelist.xml")).unwrap();
    assert!(!list.contains("Orbit") && list.contains("Kite"));
    assert_eq!(report.games, 1);
}

#[test]
fn export_write_keeps_an_older_picture_and_its_entry_when_the_new_one_fails() {
    let (_dir, vault, card) = library();
    let request = whole("onion", &card, &["gba"]);
    export(&vault, &request);
    let new = put(&vault, FileKind::Media, "media/gba/covers/New.png", b"no picture at all");
    let orbit =
        planned(&vault, &request).games.iter().find(|g| g.title == "The Orbit").unwrap().release;
    let media = vault.catalog.add_media(orbit, &media(new, MediaType::Cover)).unwrap();
    vault.catalog.choose_main_media(media, MediaType::Cover).unwrap();
    let old = fs::read(card.join("Roms/GBA/Imgs/Orbit.png")).unwrap();
    let report = export(&vault, &request);
    assert_eq!(report.failed[0].path.as_deref(), Some("Roms/GBA/Imgs/Orbit.png"));
    assert!(fs::read(card.join("Roms/GBA/Imgs/Orbit.png")).unwrap() == old);
    assert!(listed(&card).contains(&card.join("Roms/GBA/Imgs/Orbit.png")));
}

#[test]
fn export_write_discard_takes_only_the_unfinished_copy() {
    let (_dir, vault, card) = library();
    fixtures::write(&card, "Roms/GBA/.rvs-someone.part", b"not ours");
    let plan = planned(&vault, &whole("onion", &card, &["gba"]));
    // The second step of a file is after its copy and before its name.
    let kill = Kill { after: 1, steps: AtomicU32::new(0) };
    assert!(catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &kill))).is_err());
    let vault = restarted(vault);
    let id = vault.catalog.operations().unwrap()[0].id;
    let left = unfinished(&vault, id).unwrap();
    let [(copy, size)] = &left.copies[..] else { panic!("{left:?}") };
    assert!(copy.is_file() && *size > 0);
    discard(&vault, id).unwrap();
    assert!(!copy.exists());
    assert!(card.join("Roms/GBA/.rvs-someone.part").is_file());
    assert_eq!(vault.catalog.operations().unwrap()[0].state, OperationState::Discarded);
    assert!(matches!(resume(&vault, id, &()), Err(Error::Refused(_))));
}

#[test]
fn export_write_that_goes_on_without_enough_room_says_how_much_is_missing() {
    let (_dir, vault, card) = library();
    let plan = planned(&vault, &whole("onion", &card, &["gba"]));
    let kill = Kill { after: 1, steps: AtomicU32::new(0) };
    assert!(catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &kill))).is_err());
    let vault = restarted(vault);
    // A game that no drive has room for is in the vault since.
    let large = "roms/gba/Large.gba";
    let file = crate::testing::listed_file(&vault.catalog, FileKind::Rom, large, 5 << 50);
    let mut release = game("gba", "Large");
    release.parts = vec![part("Large.gba", file, Role::Entry)];
    vault.catalog.add_release(&release).unwrap();
    let id = vault.catalog.operations().unwrap()[0].id;
    let Err(Error::Refused(why)) = resume(&vault, id, &()) else { panic!("it went on") };
    let missing = why
        .strip_prefix("You need ")
        .and_then(|why| why.strip_suffix(" more space at the destination."));
    let (number, unit) = missing.unwrap_or_else(|| panic!("{why}")).split_once(' ').unwrap();
    let number: f64 = number.parse().unwrap();
    assert!(unit == "TB" && (4900.0..5121.0).contains(&number), "{why}");
}

#[test]
fn export_write_continues_without_an_arcade_list_that_is_gone() {
    let (dir, vault, card) = library();
    let list = dir.path().join("sets.dat");
    fs::write(&list, "<datafile></datafile>").unwrap();
    let request = Request { arcade_list: Some(list.clone()), ..whole("onion", &card, &["gba"]) };
    let kill = Kill { after: 1, steps: AtomicU32::new(0) };
    let plan = planned(&vault, &request);
    assert!(catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &kill))).is_err());
    fs::remove_file(list).unwrap();
    let vault = restarted(vault);
    let id = vault.catalog.operations().unwrap()[0].id;
    resume(&vault, id, &()).unwrap();
    assert!(card.join("Roms/GBA/Orbit.gba").is_file());
}

#[test]
fn export_write_continues_only_on_the_same_drive() {
    let (_dir, vault, card) = library();
    let mut plan = planned(&vault, &whole("onion", &card, &["gba"]));
    plan.drives[0].identity.volume = "another card".into();
    let stored = Stored::new(&vault, &plan);
    let catalog = &vault.catalog;
    let id = catalog.start_operation(OperationKind::Export, "/card", "Onion", &stored).unwrap();
    catalog.set_operation(id, OperationState::Interrupted, &()).unwrap();
    assert!(matches!(resume(&vault, id, &()), Err(Error::Refused(_))));
    assert!(matches!(write(&vault, plan, &()), Err(Error::Refused(_))));
    assert!(!card.join("Roms").exists());
}

#[test]
fn export_write_is_discarded_without_its_destination_and_leaves_another_one_alone() {
    let (_dir, vault, card) = library();
    let mut plan = planned(&vault, &whole("onion", &card, &["gba"]));
    plan.drives[0].identity.volume = "another card".into();
    let kill = Kill { after: 1, steps: AtomicU32::new(0) };
    let theirs = planned(&vault, &whole("onion", &card, &["gba"]));
    assert!(catch_unwind(AssertUnwindSafe(|| write(&vault, theirs, &kill))).is_err());
    let before = Snapshot::take(&card);

    let vault = restarted(vault);
    let stored = Stored::new(&vault, &plan);
    let catalog = &vault.catalog;
    let id = catalog.start_operation(OperationKind::Export, "/card", "Onion", &stored).unwrap();
    catalog.set_operation(id, OperationState::Interrupted, &()).unwrap();
    assert_eq!(
        unfinished(&vault, id).unwrap(),
        Leftover { away: vec![card.clone()], ..Leftover::default() }
    );
    discard(&vault, id).unwrap();
    assert_eq!(catalog.operation(id).unwrap().0.state, OperationState::Discarded);
    assert!(before.diff(&Snapshot::take(&card)).is_empty());
}

#[test]
fn export_write_finds_its_picture_again_when_the_name_lied_about_the_type() {
    let (_dir, vault, card) = library();
    let mut release = one_file(&vault, "snes", "Tide", "sfc");
    let cover = put(
        &vault,
        FileKind::Media,
        "media/snes/covers/Tide.png",
        &fixtures::jpeg(40, 40, [1, 2, 3]),
    );
    release.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&release).unwrap();
    let request = whole("es-de-linux", &card, &["snes"]);
    export(&vault, &request);
    let covers = card.join("ES-DE/downloaded_media/snes/covers");
    assert!(covers.join("Tide.jpg").is_file() && !covers.join("Tide.png").exists());
    assert!(planned(&vault, &request).is_up_to_date());
}

/// Puts such files where macOS puts them on FAT32, while a copy has its temporary name.
#[cfg(target_os = "macos")]
struct Companions(PathBuf);

/// Everything below a folder.
fn paths_below(folder: &Path) -> Vec<String> {
    let nothing = Snapshot::take(tempfile::tempdir().unwrap().path());
    nothing.diff(&Snapshot::take(folder)).added
}

#[cfg(target_os = "macos")]
impl Progress for Companions {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        for copy in paths_below(&self.0).iter().filter(|path| path.ends_with(".part")) {
            let copy = self.0.join(copy);
            let name = copy.file_name().unwrap().to_string_lossy();
            fs::write(copy.with_file_name(format!("._{name}")), "from macOS").unwrap();
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn export_write_leaves_no_second_file_of_macos_beside_its_own_and_every_other_one() {
    let (_dir, vault, card) = library();
    let theirs = ["Roms/GBA/._Orbit.gba", "Roms/GBA/._notes.txt", "Roms/._GBA", "Roms/._FC"];
    for path in theirs {
        fixtures::write(&card, path, b"theirs");
    }
    let plan = planned(&vault, &whole("onion", &card, &["gba", "nes"]));
    let (_, report) = write(&vault, plan, &Companions(card.clone())).unwrap();
    assert!(report.files_written > 4);
    let mut left = paths_below(&card);
    left.retain(|path| path.contains("._"));
    assert_eq!(left, ["Roms/._FC", "Roms/._GBA", "Roms/GBA/._Orbit.gba", "Roms/GBA/._notes.txt"]);
    assert!(theirs.iter().all(|path| fs::read(card.join(path)).unwrap() == b"theirs"));
}

/// The engine's half of what every target promises. The formats crate checks the lists.
#[test]
fn export_write_works_for_every_target_and_changes_nothing_the_second_time() {
    let (dir, vault, _) = library();
    let mut set = one_file(&vault, "arcade", "orbitk", "zip");
    let disk = put(&vault, FileKind::Rom, "roms/arcade/orbitk/disk.chd", b"disk");
    set.parts.push(part("orbitk/disk.chd", disk, Role::Member));
    vault.catalog.add_release(&set).unwrap();
    for kind in MediaType::ALL {
        let name = match kind {
            MediaType::Video => "Many.mp4",
            MediaType::Manual => "Many.pdf",
            _ => "Many.png",
        };
        let path = format!("media/megadrive/{}/{name}", kind.folder());
        let file = put(&vault, FileKind::Media, &path, &png(30, 20, [*kind as u8, 0, 0]));
        let mut release = one_file(&vault, "megadrive", &format!("Many {kind}"), "md");
        release.media = vec![media(file, *kind)];
        vault.catalog.add_release(&release).unwrap();
    }
    let mut expected = vec!["card".to_string(), "vault".to_string()];
    let roms = Snapshot::take(&vault.root().join("roms"));
    for target in formats::rules::all() {
        let card = dir.path().join(&target.id);
        fs::create_dir(&card).unwrap();
        expected.push(target.id.clone());
        let request = whole(&target.id, &card, &["gba", "nes", "megadrive", "arcade"]);
        let request = on_device(&vault, request);
        let report = export(&vault, &request);
        assert_eq!(report.failed, [], "{}", target.id);
        assert!(report.games >= 15 && report.games_added == report.games, "{}", target.id);
        assert!(report.steps.len() <= 3, "{}", target.id);

        let after = Snapshot::take(&card);
        let plan = planned(&vault, &request);
        let changed: Vec<_> = plan.files.iter().filter(|file| plan.is_written(file)).collect();
        assert!(changed.is_empty(), "{}: {changed:#?}", target.id);
        assert_eq!(plan.count(State::Conflicting), 0, "{}", target.id);
        write(&vault, plan, &()).unwrap();
        assert!(after.diff(&Snapshot::take(&card)).is_empty(), "{}", target.id);
    }
    assert!(roms.diff(&Snapshot::take(&vault.root().join("roms"))).is_empty());
    let there = fs::read_dir(dir.path()).unwrap();
    let mut there: Vec<_> =
        there.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    there.sort();
    expected.sort();
    assert_eq!(there, expected, "nothing is written beside the card");
}

#[test]
fn export_write_refuses_while_something_blocks_it() {
    let (_dir, vault, card) = library();
    single(&vault, "snes", "Tide", "sfc");
    let plan = planned(&vault, &whole("onion", &card, &["atarist"]));
    assert!(matches!(write(&vault, plan, &()), Err(Error::Refused(_))));
    assert_eq!(vault.catalog.operations().unwrap(), []);
}

/// Flips a byte of the copy of `path` when it is complete and has no name yet, as a bad card or
/// cable would.
struct Damage<'a> {
    card: &'a Path,
    path: &'static str,
}

impl Progress for Damage<'_> {
    fn report(&self, stage: &str, _: u64, _: u64, current: &str) {
        if stage == "checking" && current == self.path {
            let copy = super::super::manifest::temporary(&self.card.join(self.path), self.path);
            let mut bytes = fs::read(&copy).unwrap();
            bytes[0] ^= 1;
            fs::write(&copy, bytes).unwrap();
        }
    }
}

#[test]
fn export_write_never_names_a_copy_that_differs_from_the_vault() {
    let (_dir, vault, card) = library();
    let request = whole("onion", &card, &["gba"]);
    let game = "Roms/GBA/Orbit.gba";
    let (_, report) =
        write(&vault, planned(&vault, &request), &Damage { card: &card, path: game }).unwrap();
    assert!(!card.join(game).exists());
    assert_eq!(report.failed[0].path.as_deref(), Some(game));
    let Reason::Failed { why } = &report.failed[0].reason else { panic!("{report:?}") };
    assert!(why.contains("has other bytes"), "{why}");
    assert!(!listed(&card).contains(&card.join(game)));
    assert!(!paths_below(&card).iter().any(|path| path.ends_with(".part")));
    assert_eq!(fs::read(card.join("Roms/GBA/Kite.gba")).unwrap(), b"gba Kite");
    // The next export brings it.
    assert!(!planned(&vault, &request).is_up_to_date());
    assert_eq!(export(&vault, &request).failed, []);
    assert_eq!(fs::read(card.join(game)).unwrap(), b"gba Orbit");
}

#[test]
fn export_write_keeps_the_older_picture_when_the_copy_of_the_new_one_differs() {
    let (_dir, vault, card) = library();
    let request = whole("onion", &card, &["gba"]);
    export(&vault, &request);
    let picture = "Roms/GBA/Imgs/Orbit.png";
    let old = fs::read(card.join(picture)).unwrap();
    let new = put(&vault, FileKind::Media, "media/gba/covers/New.png", &png(300, 400, [9, 9, 9]));
    let orbit =
        planned(&vault, &request).games.iter().find(|g| g.title == "The Orbit").unwrap().release;
    let media = vault.catalog.add_media(orbit, &media(new, MediaType::Cover)).unwrap();
    vault.catalog.choose_main_media(media, MediaType::Cover).unwrap();
    let damage = Damage { card: &card, path: picture };
    let (_, report) = write(&vault, planned(&vault, &request), &damage).unwrap();
    assert_eq!(report.failed[0].path.as_deref(), Some(picture));
    assert!(
        matches!(&report.failed[0].reason, Reason::Failed { why } if why.contains("other bytes"))
    );
    assert!(fs::read(card.join(picture)).unwrap() == old);
    assert!(listed(&card).contains(&card.join(picture)));
    assert!(!paths_below(&card).iter().any(|path| path.ends_with(".part")));
}

#[test]
fn export_write_refuses_a_card_without_room_and_writes_nothing() {
    let (_dir, vault, card) = library();
    let request = whole("onion", &card, &["gba"]);
    let mut look = crate::export::testing::look(&request, "msdos");
    look.drives[0].space.free = 10_000;
    let plan = crate::export::plan::build(&vault, request, look, &()).unwrap();
    let Err(Error::Refused(why)) = write(&vault, plan, &()) else { panic!("it wrote") };
    assert!(why.ends_with("more space at the destination."), "{why}");
    assert_eq!(fs::read_dir(&card).unwrap().count(), 0);
    assert_eq!(vault.catalog.operations().unwrap(), []);
}

/// Takes the card away at the `at`th step, as a pulled card leaves no folder behind.
struct Pull<'a> {
    at: u32,
    steps: AtomicU32,
    card: &'a Path,
    away: &'a Path,
}

impl Progress for Pull<'_> {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        if self.steps.fetch_add(1, Ordering::Relaxed) == self.at {
            fs::rename(self.card, self.away).unwrap();
        }
    }
}

#[test]
fn export_write_on_a_card_pulled_at_any_step_goes_on_once_it_is_back() {
    let (mut finished, mut pulled) = (false, 0);
    for at in [0, 1, 2, 5, 9, 13, 17, 21, 25, 200] {
        let (dir, vault, card) = library();
        fs::remove_dir(&card).unwrap();
        fixtures::drive(&card);
        let vault_roms = Snapshot::take(&vault.root().join("roms"));
        let away = dir.path().join("in a pocket");
        let request = whole("onion", &card, &SYSTEMS);
        let pull = Pull { at, steps: AtomicU32::new(0), card: &card, away: &away };
        let result = write(&vault, planned(&vault, &request), &pull);
        finished |= result.is_ok();
        if away.exists() {
            assert!(result.is_err() && !card.exists(), "step {at}: the folder came back");
            fs::rename(&away, &card).unwrap();
            pulled += 1;
        }
        let absent = listed(&card).into_iter().find(|path| !path.is_file());
        assert_eq!(absent, None, "step {at}");
        for game in ["Orbit", "Kite"] {
            if let Ok(bytes) = fs::read(card.join(format!("Roms/GBA/{game}.gba"))) {
                assert_eq!(bytes, format!("gba {game}").as_bytes(), "step {at}");
            }
        }
        if result.is_err() {
            let id = vault.catalog.operations().unwrap()[0].id;
            resume(&vault, id, &()).unwrap_or_else(|error| panic!("step {at}: {error}"));
        }
        assert!(!paths_below(&card).iter().any(|path| path.ends_with(".part")), "step {at}");
        assert!(planned(&vault, &whole("onion", &card, &["gba", "nes"])).is_up_to_date());
        assert!(vault_roms.diff(&Snapshot::take(&vault.root().join("roms"))).is_empty());
    }
    assert!(finished && pulled == 9, "pulled {pulled} times");
}
