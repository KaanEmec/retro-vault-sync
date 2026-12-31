//! Tests that a file of the person goes only when the person gave up this very file.

use super::testing::{file, one_file, planned, replace, single, whole, write};
use super::write::resume;
use super::{KEPT, Reason, Request, State};
use crate::Error;
use crate::progress::Progress;
use crate::testing::{details, vault};
use crate::vault::Vault;
use formats::model::Field;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const KITE: &str = "Roms/GBA/Kite.gba";
const DUMP: &str = "an old bad dump";

/// Two games to export, and a card with someone's own version of the first.
fn asked() -> (TempDir, Vault, PathBuf, Request) {
    let (dir, vault) = vault();
    let card = dir.path().join("card");
    single(&vault, "gba", "Kite", "gba");
    single(&vault, "gba", "Orbit", "gba");
    unpack(&card, DUMP.as_bytes());
    let mut request = whole("onion", &card, &["gba"]);
    replace(&vault, &mut request, KITE);
    (dir, vault, card, request)
}

/// Some archives give every file the same time.
fn unpack(card: &Path, bytes: &[u8]) {
    fixtures::write(card, KITE, bytes);
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(851_468_520);
    File::options().write(true).open(card.join(KITE)).unwrap().set_modified(time).unwrap();
}

fn kite(card: &Path) -> String {
    fs::read_to_string(card.join(KITE)).unwrap()
}

/// Stops the export once the first game is there.
struct UntilKite<'a>(&'a Path);

impl Progress for UntilKite<'_> {
    fn cancelled(&self) -> bool {
        kite(self.0) == "gba Kite"
    }
}

#[test]
fn export_given_up_another_file_at_that_path_stays_and_is_reported() {
    // Of another size, and of the same size and time.
    for other in [&b"two hundred hours of work"[..], b"two years' work"] {
        let (_dir, vault, card, request) = asked();
        let plan = planned(&vault, &request);
        unpack(&card, other);
        let (_, report) = write(&vault, plan, &()).unwrap();
        assert_eq!(kite(&card).as_bytes(), other);
        assert_eq!(report.failed[0].path.as_deref(), Some(KITE));
        assert_eq!(report.failed[0].reason, Reason::ChangedThere);
    }
}

#[test]
fn export_given_up_a_yes_counts_only_for_the_file_that_was_shown() {
    let (_dir, vault, card, request) = asked();
    let is_written = || {
        let plan = planned(&vault, &request);
        assert_eq!(file(&plan, KITE).state, State::Conflicting);
        plan.is_written(file(&plan, KITE))
    };
    assert!(is_written());
    fixtures::write(&card, KITE, b"from another card");
    assert!(!is_written());
}

#[test]
fn export_given_up_a_yes_is_used_up_when_an_export_continues() {
    // Also the replaced file itself, which someone must have put back.
    for later in ["two hundred hours of work", DUMP] {
        let (_dir, vault, card, request) = asked();
        let stopped = write(&vault, planned(&vault, &request), &UntilKite(&card));
        assert!(matches!(stopped, Err(Error::Cancelled)));
        assert_eq!(kite(&card), "gba Kite");
        unpack(&card, later.as_bytes());
        let operation = vault.catalog.operations().unwrap()[0].id;
        let report = resume(&vault, operation, &()).unwrap();
        assert_eq!(kite(&card), later);
        assert_eq!(report.skipped[0].path.as_deref(), Some(KITE));
        assert_eq!(report.skipped[0].reason, Reason::ChangedThere);
        assert_eq!(report.games, 2, "a game is there under that name");
    }
}

/// Exports one game after the other, so that the list changes `count` times. Calls `before`
/// ahead of each export and returns the lists that were kept.
fn lists_kept(count: u32, before: impl Fn(&Path)) -> Vec<String> {
    let (dir, vault) = vault();
    let card = dir.path().join("card");
    fixtures::write(&card, LIST, MINE.as_bytes());
    for number in 0..count {
        let mut release = one_file(&vault, "gba", &format!("Orbit {number}"), "gba");
        release.details = details(None, &[(Field::Title, &format!("The Orbit {number}"))]);
        vault.catalog.add_release(&release).unwrap();
        before(&card);
        let plan = planned(&vault, &whole("onion", &card, &["gba"]));
        assert_eq!(write(&vault, plan, &()).unwrap().1.failed, []);
    }
    let kept = fs::read_dir(card.join(KEPT)).unwrap();
    kept.filter_map(|folder| fs::read_to_string(folder.unwrap().path().join(LIST)).ok()).collect()
}

const LIST: &str = "Roms/GBA/miyoogamelist.xml";
const MINE: &str = "<gameList><game><path>./Mine.gba</path><name>Mine</name></game></gameList>";

#[test]
fn export_given_up_the_first_list_of_the_person_is_kept_for_good() {
    let kept = lists_kept(9, |_| ());
    assert!(kept.iter().any(|list| list == MINE));
    assert!(kept.len() < 8, "{}", kept.len());
}

#[test]
fn export_given_up_a_clock_that_was_set_back_never_costs_the_newest_copy() {
    let kept = lists_kept(9, |card| {
        for folder in fs::read_dir(card.join(KEPT)).into_iter().flatten() {
            let tomorrow = SystemTime::now() + Duration::from_secs(86_400);
            #[cfg(unix)]
            let folder = File::open(folder.unwrap().path());
            // Windows opens a folder only when asked to, and changes its time only through
            // one that is open for writing.
            #[cfg(windows)]
            let folder = {
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
                let mut options = File::options();
                options.write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
                options.open(folder.unwrap().path())
            };
            folder.unwrap().set_modified(tomorrow).unwrap();
        }
    });
    // What the ninth export replaced.
    assert!(kept.iter().any(|list| list.contains("Orbit 7") && !list.contains("Orbit 8")));
}
