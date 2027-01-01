//! Tests that an export harms nothing: links, other people's files, sources and damaged cards.

use super::What;
use super::check::{Problem, problem};
#[cfg(unix)]
use super::manifest::temporary;
use super::report::Report;
use super::testing::{file, on_device, one_file, paths, planned, replace, single, whole, write};
use super::transfer::SETTLED;
#[cfg(unix)]
use super::transfer::keep_old;
use super::write::resume;
use super::{Answer, KEPT, Plan, PlannedFile, Reason, Request, Shown, State};
use crate::catalog::files::FileKind;
use crate::hash::sha256_of;
use crate::progress::Progress;
use crate::testing::{media, put, vault};
use crate::vault::Vault;
use crate::{Error, backup};
use formats::model::{Field, MediaType, SourceEntry, SourceMedia};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::TempDir;

fn card() -> (TempDir, Vault, PathBuf) {
    let (dir, vault) = vault();
    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    (dir, vault, card)
}

fn export(vault: &Vault, request: &Request) -> Report {
    write(vault, planned(vault, request), &()).unwrap().1
}

fn read(card: &Path, path: &str) -> String {
    String::from_utf8_lossy(&fs::read(card.join(path)).unwrap()).into_owned()
}

#[cfg(unix)]
#[test]
fn export_safety_a_planted_link_never_leads_a_copy_outside() {
    use std::os::unix::fs::symlink;
    let (dir, vault, card) = card();
    single(&vault, "gba", "Orbit", "gba");
    let list = "Roms/GBA/miyoogamelist.xml";
    fixtures::write(&card, list, b"<gameList />");
    let outside = dir.path().join("diary.txt");
    fs::write(&outside, b"private").unwrap();
    let kept = format!("{KEPT}/original/{list}");
    fs::create_dir_all(card.join(&kept).parent().unwrap()).unwrap();
    let game = "Roms/GBA/Orbit.gba";
    for link in [
        temporary(&card.join(game), game),
        card.join(".retro-vault-sync/manifest.new"),
        temporary(&card.join(&kept), list),
    ] {
        symlink(&outside, link).unwrap();
    }
    keep_old(&card, &format!("{KEPT}/now"), list, &()).unwrap();
    assert_eq!(read(&card, &kept), "<gameList />");
    let report = export(&vault, &whole("onion", &card, &["gba"]));
    assert_eq!(report.failed, []);
    assert_eq!(read(&card, game), "gba Orbit");
    assert_eq!(fs::read(&outside).unwrap(), b"private");
}

fn shown(card: &Path, path: &str) -> Shown {
    let bytes = fs::read(card.join(path)).unwrap();
    Shown { path: path.into(), size: bytes.len() as u64, sha256: sha256_of(&bytes) }
}

fn yes(card: &Path, path: &str) -> Answer {
    Answer::Replace { shown: shown(card, path) }
}

/// A cover that is a JPEG and is called `.png`, and two pictures of the person for that game.
fn lying_cover() -> (TempDir, Vault, PathBuf) {
    let (dir, vault, card) = card();
    let mut release = one_file(&vault, "snes", "Lie", "sfc");
    let jpeg = fixtures::jpeg(40, 40, [1, 2, 3]);
    let cover = put(&vault, FileKind::Media, "media/snes/covers/Lie.png", &jpeg);
    release.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&release).unwrap();
    fixtures::write(&card, PNG, b"theirs, png");
    fixtures::write(&card, JPG, b"theirs, jpg");
    (dir, vault, card)
}

const PNG: &str = "ES-DE/downloaded_media/snes/covers/Lie.png";
const JPG: &str = "ES-DE/downloaded_media/snes/covers/Lie.jpg";

#[test]
fn export_safety_the_question_is_about_the_picture_that_would_be_replaced() {
    let (_dir, vault, card) = lying_cover();
    let mut request = whole("es-de-linux", &card, &["snes"]);
    request.answers.insert(PNG.into(), yes(&card, PNG));
    let plan = planned(&vault, &request);
    assert_eq!(file(&plan, JPG).state, State::Conflicting);
    assert!(!paths(&plan).contains(&PNG));
    export(&vault, &request);
    assert_eq!((&*read(&card, PNG), &*read(&card, JPG)), ("theirs, png", "theirs, jpg"));

    replace(&vault, &mut request, JPG);
    assert_eq!(export(&vault, &request).failed, []);
    assert_eq!(read(&card, PNG), "theirs, png");
    assert!(fs::read(card.join(JPG)).unwrap() == fixtures::jpeg(40, 40, [1, 2, 3]));
}

/// The plan as it is when only the finished picture shows its type.
fn asked_about_the_png(vault: &Vault, card: &Path) -> Plan {
    let mut request = whole("es-de-linux", card, &["snes"]);
    request.answers.insert(PNG.into(), yes(card, PNG));
    let mut plan = planned(vault, &request);
    let cover = plan.files.iter_mut().find(|file| file.path == JPG).unwrap();
    (cover.path, cover.planned_as) = (PNG.into(), None);
    (cover.state, cover.reason) = (State::Conflicting, Some(Reason::ChangedThere));
    (cover.replaces, cover.shown) = (None, Some(shown(card, PNG)));
    plan
}

#[test]
fn export_safety_a_yes_for_one_picture_never_covers_another() {
    let (_dir, vault, card) = lying_cover();
    let plan = asked_about_the_png(&vault, &card);
    let (_, report) = write(&vault, plan, &()).unwrap();
    assert_eq!((&*read(&card, PNG), &*read(&card, JPG)), ("theirs, png", "theirs, jpg"));
    assert_eq!(report.failed[0].path.as_deref(), Some(JPG));
    assert_eq!(report.failed[0].reason, Reason::ChangedThere);

    // Without a file under the new name, the yes does what it says.
    fs::remove_file(card.join(JPG)).unwrap();
    let plan = asked_about_the_png(&vault, &card);
    assert_eq!(write(&vault, plan, &()).unwrap().1.failed, []);
    assert!(card.join(JPG).is_file() && !card.join(PNG).exists());
}

/// ES-DE in the home folder, with the games and pictures on other drives.
fn imported(vault: &Vault, dir: &Path) -> [PathBuf; 3] {
    let [home, games, art] = ["home", "games", "art"].map(|name| dir.join(name));
    fixtures::write(&home, "ES-DE/gamelists/snes/gamelist.xml", b"<gameList />");
    fixtures::write(&games, "snes/Tide.sfc", b"tide");
    fixtures::write(&art, "snes/covers/Tide.png", b"cover");
    let cover = SourceMedia {
        kind: MediaType::Cover,
        path: art.join("snes/covers/Tide.png"),
        guessed: false,
        smaller: false,
        provided: None,
        region: None,
    };
    let entry = SourceEntry {
        key: "snes/Tide.sfc".into(),
        folder: "snes".into(),
        path: games.join("snes/Tide.sfc"),
        media: vec![cover],
        ..Default::default()
    };
    let source = vault.catalog.add_source("es-de", None, &home.to_string_lossy()).unwrap();
    vault.catalog.keep_record(source, None, &entry).unwrap();
    [home, games, art]
}

#[test]
fn export_safety_the_lists_and_pictures_of_a_source_are_protected_like_its_games() {
    let (dir, vault) = vault();
    let [home, games, art] = imported(&vault, dir.path());
    let lists = home.join("ES-DE/gamelists/snes");
    for place in [&home, &games, &art, &lists] {
        assert_eq!(problem(&vault, place).unwrap(), Some(Problem::InSource), "{place:?}");
    }
    let beside = home.join("Desktop");
    fs::create_dir(&beside).unwrap();
    assert_eq!(problem(&vault, &beside).unwrap(), None);
    // The drives with the games and pictures are away. The lists still are the source's own.
    fs::remove_dir_all(games).unwrap();
    fs::remove_dir_all(art).unwrap();
    assert_eq!(problem(&vault, &home).unwrap(), Some(Problem::InSource));
    fs::remove_dir_all(lists).unwrap();
    assert_eq!(problem(&vault, &home).unwrap(), None);
}

/// Stops once some files have their names.
struct StopAfter(AtomicU32);

impl Progress for StopAfter {
    fn cancelled(&self) -> bool {
        self.0.try_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1)).is_err()
    }
}

#[test]
fn export_safety_another_card_with_the_name_of_an_imported_one_can_be_filled() {
    let (_dir, vault, card) = card();
    for title in ["Kite", "Orbit"] {
        single(&vault, "gba", title, "gba");
        let entry = SourceEntry {
            key: format!("GBA/{title}.gba"),
            folder: "GBA".into(),
            path: card.join(format!("Roms/GBA/{title}.gba")),
            ..Default::default()
        };
        let root = card.to_string_lossy();
        let source = vault.catalog.add_source("onion", None, &root).unwrap();
        vault.catalog.keep_record(source, None, &entry).unwrap();
    }
    // Its handheld made the folders.
    fs::create_dir_all(card.join("Roms/GBA")).unwrap();
    assert_eq!(problem(&vault, &card).unwrap(), None);
    let request = whole("onion", &card, &["gba"]);
    let mut stop = 1;
    while !card.join("Roms/GBA/Kite.gba").exists() {
        let stopping = StopAfter(AtomicU32::new(stop));
        assert!(matches!(
            write(&vault, planned(&vault, &request), &stopping),
            Err(Error::Cancelled)
        ));
        stop += 1;
    }
    assert!(!card.join("Roms/GBA/Orbit.gba").exists());
    // The games there now are the app's own copies.
    let operation = vault.catalog.operations().unwrap()[0].id;
    assert_eq!(resume(&vault, operation, &()).unwrap().games, 2);
    assert_eq!(problem(&vault, &card).unwrap(), None);
    // One that someone else put there makes it the imported card.
    let own = "Roms/GBA/Tin Moon.gba";
    fixtures::write(&card, own, b"theirs");
    let entry = SourceEntry {
        key: "GBA/Tin Moon.gba".into(),
        folder: "GBA".into(),
        path: card.join(own),
        ..Default::default()
    };
    vault.catalog.keep_record(1, None, &entry).unwrap();
    assert_eq!(problem(&vault, &card).unwrap(), Some(Problem::InSource));
}

fn titled(vault: &Vault, name: &str) {
    let mut release = one_file(vault, "gba", name, "gba");
    let title = format!("The {name}");
    release.details = crate::testing::details(None, &[(Field::Title, &title)]);
    vault.catalog.add_release(&release).unwrap();
}

#[test]
fn export_safety_every_replaced_list_is_kept_also_after_an_older_backup_came_back() {
    let (_dir, vault, card) = card();
    let backup = backup::take(&vault).unwrap();
    let list = |name: &str| {
        format!("<gameList><game><path>./{name}.gba</path><name>{name}</name></game></gameList>")
    };
    let path = "Roms/GBA/miyoogamelist.xml";
    let request = whole("onion", &card, &["gba"]);
    titled(&vault, "Orbit");
    fixtures::write(&card, path, list("First").as_bytes());
    export(&vault, &request);

    let root = vault.root().to_path_buf();
    drop(vault);
    let vault = backup::restore(&root, &backup).unwrap();
    titled(&vault, "Kite");
    fixtures::write(&card, path, list("Second").as_bytes());
    export(&vault, &request);
    let kept = fs::read_dir(card.join(KEPT)).unwrap();
    let mut kept: Vec<String> =
        kept.map(|folder| fs::read_to_string(folder.unwrap().path().join(path)).unwrap()).collect();
    kept.sort();
    assert_eq!(kept, [list("First"), list("Second")]);
}

/// How often the drive had to keep what was written, when each list was sent.
#[derive(Default)]
struct Lists(Mutex<Vec<u32>>);

impl Progress for Lists {
    fn report(&self, stage: &str, _: u64, _: u64, current: &str) {
        if stage == "copying" && current.ends_with(".xml") {
            self.0.lock().unwrap().push(SETTLED.get());
        }
    }
}

#[test]
fn export_safety_the_drive_keeps_the_games_before_the_lists_and_all_before_the_end() {
    let (_dir, vault, card) = card();
    (0..20).for_each(|number| titled(&vault, &format!("Orbit {number}")));
    let lists = Lists::default();
    SETTLED.set(0);
    write(&vault, planned(&vault, &whole("onion", &card, &["gba"])), &lists).unwrap();
    assert_eq!(*lists.0.lock().unwrap(), [1]);
    assert_eq!(SETTLED.get(), 2, "once for each batch, not for each file");
}

/// A bad sector looks the same.
#[cfg(unix)]
fn refuse_reading(path: &Path) -> fs::File {
    use std::os::unix::fs::PermissionsExt;
    let file = fs::File::open(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
    file
}

/// Nobody else can open the file until the answer is dropped.
#[cfg(windows)]
fn refuse_reading(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
}

#[cfg(unix)]
#[test]
fn export_safety_a_disc_that_cannot_be_read_there_stops_only_itself() {
    let (_dir, vault, card) = card();
    single(&vault, "gba", "Orbit", "gba");
    single(&vault, "gba", "Kite", "gba");
    let bad = "Roms/GBA/Orbit.gba";
    fixtures::write(&card, bad, b"gba Orbit");
    refuse_reading(&card.join(bad));
    let mut request = whole("onion", &card, &["gba"]);
    let found = file(&planned(&vault, &request), bad).clone();
    assert_eq!((found.state, found.reason), (State::Conflicting, Some(Reason::UnreadableThere)));
    let report = export(&vault, &request);
    assert_eq!(read(&card, "Roms/GBA/Kite.gba"), "gba Kite");
    assert_eq!(report.skipped[0].path.as_deref(), Some(bad));
    assert_eq!(report.skipped[0].reason, Reason::UnreadableThere);
    // The person can have it replaced.
    replace(&vault, &mut request, bad);
    assert_eq!(export(&vault, &request).failed, []);
    assert_eq!(read(&card, bad), "gba Orbit");
}

/// Every target, because each family reads its lists in another way.
#[test]
fn export_safety_a_list_that_cannot_be_read_stays_and_the_other_consoles_go_on() {
    let (dir, vault) = vault();
    titled(&vault, "Orbit");
    let mut salt = one_file(&vault, "nes", "Salt", "nes");
    salt.details = crate::testing::details(None, &[(Field::Title, "The Salt")]);
    vault.catalog.add_release(&salt).unwrap();
    for target in formats::rules::all() {
        let card = dir.path().join(&target.id);
        fs::create_dir(&card).unwrap();
        let request = on_device(&vault, whole(&target.id, &card, &["gba", "nes"]));
        export(&vault, &request);
        let plan = planned(&vault, &request);
        let lists: Vec<String> =
            plan.files.iter().filter(|f| f.what == What::List).map(|f| f.path.clone()).collect();
        let Some(bad) = lists.first() else { continue };
        let before = fs::read(card.join(bad)).unwrap();
        let refused = refuse_reading(&card.join(bad));
        titled(&vault, &format!("Kite {}", target.id));
        let report = export(&vault, &request);
        let skipped: Vec<_> = report.skipped.iter().filter_map(|i| i.path.as_deref()).collect();
        assert_eq!(skipped, [bad], "{}", target.id);
        assert_eq!(report.skipped[0].reason, Reason::UnreadableList, "{}", target.id);
        assert!(report.failed.is_empty() && report.files_written > 0, "{}", target.id);
        let now = planned(&vault, &request);
        let mut there: Vec<String> =
            now.files.iter().filter(|f| f.what == What::List).map(|f| f.path.clone()).collect();
        there.sort();
        let mut lists = lists.clone();
        lists.sort();
        assert_eq!(there, lists, "{}: no other list takes its place", target.id);
        drop(refused);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(card.join(bad), fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(fs::read(card.join(bad)).unwrap() == before, "{}", target.id);
    }
}

/// Two games with covers, where other people's things are in the way.
fn blocked_card() -> (TempDir, Vault, PathBuf) {
    let (dir, vault, card) = card();
    for title in ["Kite", "Orbit"] {
        let mut release = one_file(&vault, "gba", title, "gba");
        release.details = crate::testing::details(None, &[(Field::Title, &format!("The {title}"))]);
        let picture = fixtures::png(30, 40, [title.len() as u8, 3, 3]);
        let cover =
            put(&vault, FileKind::Media, &format!("media/gba/covers/{title}.png"), &picture);
        release.media = vec![media(cover, MediaType::Cover)];
        vault.catalog.add_release(&release).unwrap();
    }
    fixtures::write(&card, "Roms/GBA/Kite.gba/notes.txt", b"theirs");
    fixtures::write(&card, "Roms/GBA/Imgs", b"theirs");
    (dir, vault, card)
}

#[test]
fn export_safety_a_folder_and_a_file_in_the_way_are_conflicts_in_plain_words() {
    let (_dir, vault, card) = blocked_card();
    let mut request = whole("onion", &card, &["gba"]);
    let paths = ["Roms/GBA/Kite.gba", "Roms/GBA/Imgs/Kite.png", "Roms/GBA/Imgs/Orbit.png"];
    // A yes can't help, because neither is replaced.
    let there = |path: &str| Shown { path: path.into(), size: 0, sha256: String::new() };
    let yes = |path: &str| Answer::Replace { shown: there(path) };
    request.answers = paths.map(|path| (path.to_string(), yes(path))).into();
    let plan = planned(&vault, &request);
    let in_folder = Reason::FileThere { name: "Roms/GBA/Imgs".into() };
    for (path, reason) in paths.into_iter().zip([Reason::FolderThere, in_folder.clone(), in_folder])
    {
        let file = file(&plan, path);
        assert_eq!((file.state, file.reason.as_ref()), (State::Conflicting, Some(&reason)));
        assert!(!plan.is_written(file), "{path}");
    }

    let report = export(&vault, &request);
    assert_eq!(report.failed, []);
    let skipped: Vec<_> = report.skipped.iter().filter_map(|item| item.path.as_deref()).collect();
    assert_eq!(skipped, paths);
    assert_eq!(report.games, 1, "a folder is no game");
    let list = read(&card, "Roms/GBA/miyoogamelist.xml");
    assert!(list.contains("The Orbit") && !list.contains("Kite") && !list.contains("Imgs"));
    assert_eq!(read(&card, "Roms/GBA/Kite.gba/notes.txt"), "theirs");
    assert_eq!(read(&card, "Roms/GBA/Imgs"), "theirs");
}

#[test]
fn export_safety_what_gets_in_the_way_after_the_plan_is_told_in_plain_words() {
    let (_dir, vault, card) = blocked_card();
    let theirs = card.with_file_name("theirs");
    fs::rename(card.join("Roms"), &theirs).unwrap();
    let plan = planned(&vault, &whole("onion", &card, &["gba"]));
    fs::rename(theirs, card.join("Roms")).unwrap();
    let (_, report) = write(&vault, plan, &()).unwrap();
    let reasons: Vec<_> = report.failed.into_iter().map(|item| item.reason).collect();
    let in_folder = Reason::FileThere { name: "Roms/GBA/Imgs".into() };
    assert_eq!(reasons, [Reason::FolderThere, in_folder.clone(), in_folder]);
    assert_eq!(report.games, 1);
}

/// A file where a whole console, all lists or everything has to go, for every target.
#[test]
fn export_safety_no_target_answers_a_file_in_the_way_with_an_error_of_the_system() {
    let (dir, vault, _) = blocked_card();
    for target in formats::rules::all() {
        let root = dir.path().join(&target.id);
        fs::create_dir(&root).unwrap();
        let request = on_device(&vault, whole(&target.id, &root, &["gba"]));
        let plan = planned(&vault, &request);
        let folders = plan.files.iter().flat_map(|file| Path::new(&file.path).ancestors().skip(1));
        let folders = folders.filter(|folder| *folder != Path::new(""));
        let folders: BTreeSet<PathBuf> = folders.map(Path::to_path_buf).collect();
        for (number, folder) in folders.iter().enumerate() {
            let root = dir.path().join(format!("{} {number}", target.id));
            fixtures::write(&root, folder.to_str().unwrap(), b"theirs");
            let request = Request { root: root.clone(), ..request.clone() };
            let plan = planned(&vault, &request);
            let is_told =
                |file: &&PlannedFile| matches!(file.reason, Some(Reason::FileThere { .. }));
            assert!(plan.files.iter().any(|file| is_told(&file)), "{}: {folder:?}", target.id);
            // Writing each of them would take too long.
            if number == 0 {
                let (_, report) = write(&vault, plan, &()).unwrap();
                assert_eq!(report.failed, [], "{}: {folder:?}", target.id);
                assert_eq!(fs::read(root.join(folder)).unwrap(), b"theirs");
            }
        }
    }
}
