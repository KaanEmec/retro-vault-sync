//! Tests that a file of the person goes only when the person gave up this very file.

use super::testing::{file, planned, replace, single, whole, write};
use super::write::resume;
use super::{Reason, Request, State};
use crate::Error;
use crate::progress::Progress;
use crate::testing::vault;
use crate::vault::Vault;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const KITE: &str = "Roms/GBA/Kite.gba";

/// Two games to export, and a card with someone's own version of the first.
fn asked() -> (TempDir, Vault, PathBuf, Request) {
    let (dir, vault) = vault();
    let card = dir.path().join("card");
    single(&vault, "gba", "Kite", "gba");
    single(&vault, "gba", "Orbit", "gba");
    unpack(&card, b"bad dump");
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
    for other in [&b"two hundred hours of work"[..], b"own hack"] {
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
    for later in ["two hundred hours of work", "bad dump"] {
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
