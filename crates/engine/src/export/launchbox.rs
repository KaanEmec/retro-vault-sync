//! An export into a LaunchBox folder that a person uses. `formats` has the tests of the lists.

use super::journal::unfinished;
use super::place::{Notice, Part};
use super::testing::{one_file, paths, planned, restarted, single, whole, write};
use super::write::resume;
use super::{KEPT, Plan, State, What};
use crate::Error;
use crate::catalog::files::FileKind;
use crate::catalog::operations::OperationState;
use crate::drive::check_closed;
use crate::progress::Progress;
use crate::testing::{details, media, put, vault};
use crate::vault::Vault;
use fixtures::{Snapshot, png};
use formats::model::{Field, MediaType};
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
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

/// Starts the program when everything but the lists is written.
struct Opens<'a> {
    folder: &'a Path,
    name: &'a str,
    running: Mutex<Option<Child>>,
}

impl Progress for Opens<'_> {
    fn report(&self, step: &str, _: u64, _: u64, _: &str) {
        if step == "lists" && self.running.lock().unwrap().is_none() {
            *self.running.lock().unwrap() = Some(start(self.folder, self.name));
        }
    }
}

#[test]
fn launchbox_that_runs_stops_the_export_until_it_is_closed() {
    let (dir, vault, root) = library();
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

    // It was closed at the start, and somebody opens it while the games are copied.
    fs::remove_file(dir.path().join(name)).unwrap();
    let opens = Opens { folder: dir.path(), name, running: Mutex::new(None) };
    let stopped = write(&vault, closing(planned(&vault, &request), name), &opens);
    let mut open = opens.running.into_inner().unwrap().expect("the export came to the lists");
    let is_seen = check_closed(&[name.to_string()]);
    open.kill().unwrap();
    open.wait().unwrap();
    assert!(matches!(is_seen, Err(Error::Refused(_))));
    assert_eq!(stopped.unwrap_err().to_string(), format!("close {name} first"));
    assert_eq!(lists(), old);
    assert!(!root.join(KEPT).exists());

    let vault = restarted(vault);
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
