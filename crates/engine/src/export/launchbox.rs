//! An export into a LaunchBox folder that a person uses. `formats` has the tests of the lists.

use super::journal::unfinished;
use super::place::{Notice, Part};
use super::testing::{one_file, paths, planned, restarted, single, whole, write};
use super::write::resume;
use super::{KEPT, Plan, State, What};
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::operations::OperationState;
use crate::drive::check_closed;
use crate::progress::Progress;
use crate::testing::{details, media, put, vault};
use crate::vault::Vault;
use crate::{Error, Result};
use fixtures::{Snapshot, png};
use formats::model::{Field, MediaType};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

const LIST: &str = "Data/Platforms/Nintendo Game Boy Advance.xml";
const FILES: [&str; 3] = ["Data/Parents.xml", "Data/Platforms.xml", LIST];

/// Kite is a game that the person added in LaunchBox, with an element that the app doesn't know.
fn games(system: &str) -> String {
    format!(
        "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  <Game>\r\n    \
         <ApplicationPath>Games\\{system}\\Kite.gba</ApplicationPath>\r\n    \
         <ID>33333333-3333-4333-8333-333333333333</ID>\r\n    <Shelf>B2</Shelf>\r\n    \
         <Title>Kite</Title>\r\n  </Game>\r\n</LaunchBox>"
    )
}

fn library() -> (TempDir, Vault, PathBuf) {
    let (dir, vault) = vault();
    let mut orbit = one_file(&vault, "gba", "Orbit", "gba");
    orbit.details = details(None, &[(Field::Title, "Orbit: Two"), (Field::Developer, "Moss")]);
    let cover = put(&vault, FileKind::Media, "media/gba/covers/Orbit.png", &png(30, 40, [9, 2, 3]));
    orbit.media = vec![media(cover, MediaType::Cover)];
    vault.catalog.add_release(&orbit).unwrap();
    let root = dir.path().join("LaunchBox");
    fs::create_dir(&root).unwrap();
    (dir, vault, root)
}

fn with_platform(root: &Path, rows: &str) {
    let platform = "<Platform><Name>Nintendo Game Boy Advance</Name></Platform>";
    let platforms = format!("<LaunchBox>{platform}{rows}</LaunchBox>");
    fixtures::write(root, "Data/Platforms.xml", platforms.as_bytes());
    fixtures::write(root, LIST, games("Nintendo Game Boy Advance").as_bytes());
}

/// A program of this name that runs for half a minute.
fn start(folder: &Path, name: &str) -> Child {
    #[cfg(unix)]
    let (program, wait) = (folder.join(name), &["30"]);
    #[cfg(unix)]
    std::os::unix::fs::symlink("/bin/sleep", &program).unwrap();
    // Windows has no `sleep`, but `ping` waits a second between two calls.
    #[cfg(windows)]
    let (program, wait) = (folder.join(name), &["-n", "30", "127.0.0.1"]);
    #[cfg(windows)]
    fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
    Command::new(&program).args(wait).stdout(Stdio::null()).spawn().unwrap()
}

/// The plan with another program than `LaunchBox.exe` to close. Every other test that exports to
/// LaunchBox would stop while that one runs.
fn closing(plan: Plan, name: &str) -> Plan {
    assert_eq!(plan.target.close, ["LaunchBox.exe", "BigBox.exe"]);
    let mut target = plan.target.clone().into_owned();
    target.close = vec![name.into()];
    Plan { target: Cow::Owned(target), ..plan }
}

/// Starts the program when everything but the lists is written, or when these are made too.
struct Opens<'a> {
    folder: &'a Path,
    name: &'a str,
    after_lists_are_made: bool,
    is_at_lists: AtomicBool,
    running: Mutex<Option<Child>>,
}

impl Opens<'_> {
    fn start(&self) {
        self.running.lock().unwrap().get_or_insert_with(|| start(self.folder, self.name));
    }
}

impl Progress for Opens<'_> {
    fn report(&self, step: &str, _: u64, _: u64, _: &str) {
        if step == "lists" {
            self.is_at_lists.store(true, Ordering::Relaxed);
            if !self.after_lists_are_made {
                self.start();
            }
        }
    }

    fn check(&self) -> Result<()> {
        if self.is_at_lists.load(Ordering::Relaxed) {
            self.start();
        }
        Ok(())
    }
}

#[test]
fn launchbox_that_runs_stops_the_export_until_it_is_closed() {
    let (dir, mut vault, root) = library();
    with_platform(&root, "");
    let request = whole("launchbox", &root, &["gba"]);
    let name = format!("LaunchBox-{}.exe", std::process::id());
    let name = name.as_str();
    let before = Snapshot::take(&root);
    let lists = || FILES.map(|file| fs::read(root.join(file)).ok());
    let old = lists();

    let mut open = start(dir.path(), name);
    let refused = write(&vault, closing(planned(&vault, &request), name), &());
    open.kill().unwrap();
    open.wait().unwrap();
    assert_eq!(refused.unwrap_err().to_string(), format!("close {name} first"));
    assert!(before.diff(&Snapshot::take(&root)).is_empty());

    // It was closed at the start, and somebody opens it while the games are copied, or later.
    for after_lists_are_made in [false, true] {
        fs::remove_file(dir.path().join(name)).unwrap();
        let (is_at_lists, running) = Default::default();
        let folder = dir.path();
        let opens = Opens { folder, name, after_lists_are_made, is_at_lists, running };
        let stopped = write(&vault, closing(planned(&vault, &request), name), &opens);
        let mut open = opens.running.into_inner().unwrap().expect("the export came to the lists");
        let is_seen = check_closed(&[name.to_string()]);
        open.kill().unwrap();
        open.wait().unwrap();
        assert!(matches!(is_seen, Err(Error::Refused(_))));
        assert_eq!(stopped.unwrap_err().to_string(), format!("close {name} first"));
        assert_eq!(lists(), old);
        assert!(!root.join(KEPT).exists());
        vault = restarted(vault);
    }

    let operation = vault.catalog.operations().unwrap()[0].clone();
    assert_eq!(operation.state, OperationState::Interrupted);
    assert!(unfinished(&vault, operation.id).unwrap().copies.is_empty());
    resume(&vault, operation.id, &()).unwrap();
    assert!(fs::read_to_string(root.join(LIST)).unwrap().contains("Orbit: Two"));
}

#[test]
fn a_copy_of_every_changed_file_stays_and_a_second_export_writes_nothing() {
    let (_dir, vault, root) = library();
    single(&vault, "nes", "Salt", "nes");
    with_platform(&root, "");
    fixtures::write(&root, "Data/Parents.xml", b"<LaunchBox></LaunchBox>");
    let request = whole("launchbox", &root, &["gba", "nes"]);
    let before: Vec<Vec<u8>> = FILES.map(|file| fs::read(root.join(file)).unwrap()).into();
    let (_, report) = write(&vault, planned(&vault, &request), &()).unwrap();
    assert_eq!((report.failed.len(), report.games_added), (0, 2));
    let kept = fs::read_dir(root.join(KEPT)).unwrap().next().unwrap().unwrap().path();
    for (file, old) in FILES.iter().zip(before) {
        assert_ne!(fs::read(root.join(file)).unwrap(), old, "{file}");
        assert_eq!(fs::read(kept.join(file)).unwrap(), old, "{file}");
    }
    let list = fs::read_to_string(root.join(LIST)).unwrap();
    let old = games("Nintendo Game Boy Advance");
    assert!(list.starts_with(old.strip_suffix("\r\n</LaunchBox>").unwrap()), "{list}");
    let cover = "Images/Nintendo Game Boy Advance/Box - Front/Orbit_ Two-01.png";
    assert!(root.join(cover).is_file());

    let after = Snapshot::take(&root);
    let plan = planned(&vault, &request);
    assert!(plan.is_up_to_date(), "{:#?}", plan.files);
    write(&vault, plan, &()).unwrap();
    assert!(after.diff(&Snapshot::take(&root)).is_empty());
}

#[test]
fn a_platform_goes_where_the_person_keeps_it() {
    let (_dir, vault, root) = library();
    let named = "Handhelds: GBA";
    let rows = format!(
        "<LaunchBox><Platform><Name>{named}</Name><ScrapeAs>Nintendo Game Boy Advance</ScrapeAs>\
         <Folder>Roms\\Advance</Folder><VideosFolder>D:\\Clips</VideosFolder></Platform>\
         <PlatformFolder><MediaType>Box - Front</MediaType><FolderPath>Art\\Front</FolderPath>\
         <Platform>{named}</Platform></PlatformFolder></LaunchBox>"
    );
    fixtures::write(&root, "Data/Platforms.xml", rows.as_bytes());
    let clip = put(&vault, FileKind::Media, "media/gba/videos/Kite.mp4", b"moving pictures");
    let mut kite = one_file(&vault, "gba", "Kite", "gba");
    kite.media = vec![media(clip, MediaType::Video)];
    vault.catalog.add_release(&kite).unwrap();
    let request = whole("launchbox", &root, &["gba"]);
    let plan = planned(&vault, &request);
    let list = "Data/Platforms/Handhelds_ GBA.xml";
    let mut files = paths(&plan);
    files.sort();
    let games = ["Roms/Advance/Kite.gba", "Roms/Advance/Orbit.gba"];
    assert_eq!(
        files,
        [&["Art/Front/Orbit_ Two-01.png", "Data/Platforms.xml", list], &games[..]].concat()
    );
    assert_eq!(
        plan.notices,
        [Notice::Elsewhere {
            what: Part::Pictures,
            folders: vec!["Handhelds_ GBA".into()],
            place: r"D:\Clips".into(),
            choose: None,
        }]
    );
    write(&vault, plan, &()).unwrap();
    let list = fs::read_to_string(root.join(list)).unwrap();
    assert!(list.contains(r"<ApplicationPath>Roms\Advance\Orbit.gba</ApplicationPath>"), "{list}");
    assert!(list.contains("<Platform>Handhelds: GBA</Platform>"), "{list}");
    let plan = planned(&vault, &request);
    let lists = plan.files.iter().filter(|file| file.what == What::List);
    assert!(lists.clone().count() > 0 && lists.clone().all(|file| file.state == State::Identical));
}

/// The person's games are often outside LaunchBox.
#[test]
fn a_game_that_launchbox_starts_from_another_folder_is_not_copied() {
    let (dir, vault, root) = library();
    single(&vault, "gba", "Kite", "gba");
    with_platform(&root, "");
    let list = games("Nintendo Game Boy Advance")
        .replace(r"Games\Nintendo Game Boy Advance\Kite.gba", r"..\Roms\Kite.gba");
    fixtures::write(&root, LIST, list.as_bytes());
    fixtures::write(dir.path(), "Roms/Kite.gba", b"the person's own");
    let request = whole("launchbox", &root, &["gba"]);
    let plan = planned(&vault, &request);
    let is_kite = |path: &&str| path.ends_with("Kite.gba");
    assert_eq!(paths(&plan).into_iter().filter(is_kite).count(), 0, "{:?}", paths(&plan));
    let notes: Vec<&str> = plan.notes.iter().map(|(_, text)| text.as_str()).collect();
    assert!(notes.iter().any(|text| text.contains("isn't copied a second time")), "{notes:?}");
    write(&vault, plan, &()).unwrap();
    let written = fs::read_to_string(root.join(LIST)).unwrap();
    assert_eq!(written.matches("<Game>").count(), 2);
    assert!(written.contains(r"..\Roms\Kite.gba"));
    assert!(!root.join("Games/Nintendo Game Boy Advance/Kite.gba").exists());
    assert!(planned(&vault, &request).is_up_to_date());

    // The drive with the games is away.
    fs::remove_dir_all(dir.path().join("Roms")).unwrap();
    let plan = planned(&vault, &request);
    assert_eq!(paths(&plan).into_iter().filter(is_kite).count(), 1);
}

/// Two games get one title, so their pictures get the ID into the name.
#[test]
fn a_picture_that_gets_another_name_takes_its_old_one_away() {
    let (_dir, vault, root) = library();
    let mut kite = one_file(&vault, "gba", "Kite", "gba");
    let cover = put(&vault, FileKind::Media, "media/gba/covers/Kite.png", &png(30, 40, [1, 2, 3]));
    kite.media = vec![media(cover, MediaType::Cover)];
    kite.details = details(None, &[(Field::Title, "Kite")]);
    let kite = vault.catalog.add_release(&kite).unwrap();
    let request = whole("launchbox", &root, &["gba"]);
    write(&vault, planned(&vault, &request), &()).unwrap();
    let folder = root.join("Images/Nintendo Game Boy Advance/Box - Front");
    let pictures = || {
        let files = fs::read_dir(&folder).unwrap().map(|file| file.unwrap().file_name());
        let mut names: Vec<String> = files.map(|name| name.into_string().unwrap()).collect();
        names.sort();
        names
    };
    assert_eq!(pictures(), ["Kite-01.png", "Orbit_ Two-01.png"]);
    // One of the person, which has nothing to do with it.
    fs::write(folder.join("Kite-02.png"), png(5, 5, [7, 7, 7])).unwrap();

    vault.catalog.edit(&[kite], Field::Title, &Edit::Set("Orbit: Two".into())).unwrap();
    let (_, report) = write(&vault, planned(&vault, &request), &()).unwrap();
    assert_eq!(report.failed.len(), 0);
    let names = pictures();
    assert_eq!((names.len(), names[0].as_str()), (3, "Kite-02.png"), "{names:?}");
    assert!(names[1..].iter().all(|name| name.starts_with("Orbit_ Two.")), "{names:?}");
    assert!(planned(&vault, &request).is_up_to_date());
}
