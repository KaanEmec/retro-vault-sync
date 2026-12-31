//! RetroFE, and the CoinOPS packs that are built on it.

use crate::support::*;
use engine::Error;
use engine::export as exporting;
use engine::vault::Vault;
use fixtures::{Snapshot, rom, tree};
use formats::model::Field;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

/// Two consoles. HyperSpin's name for the second one has a dot.
fn pack(name: &str) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let root = dir.path().join(name);
    let list = "<menu><game name=\"Orbit\"><description>Orbit & Moon</description></game></menu>";
    let gba = "collections/Nintendo Game Boy Advance";
    tree(
        &root,
        &[
            ("settings.conf", b"layout = Moss"),
            ("layouts/Moss/layout.xml", b"<layout/>"),
            ("meta/hyperlist/Nintendo Game Boy Advance.xml", list.as_bytes()),
            (&format!("{gba}/settings.conf"), b"list.extensions = gba"),
            (&format!("{gba}/roms/Orbit.gba"), &rom::gba(31)),
            ("collections/VTech VSmile/settings.conf", b"list.extensions = bin"),
            ("collections/VTech VSmile/roms/Tide.bin", b"a game of its own"),
        ],
    );
    (dir, root)
}

fn imported(root: &Path) -> (TempDir, Vault) {
    let before = Snapshot::take(root);
    let (dir, vault) = new_vault();
    import(&vault, &read(root, None));
    assert!(before.diff(&Snapshot::take(root)).is_empty(), "the source changed");
    (dir, vault)
}

#[test]
fn a_retrofe_report_names_the_changed_collection_and_the_step_for_the_database() {
    let (_dir, root) = pack("RetroFE");
    let (_other, vault) = imported(&root);
    let there = tempdir().unwrap();
    let report = export(&vault, &request(&vault, "retrofe", there.path()));
    let note = report.notes.iter().find(|(path, _)| path == "collections/VTech VSmile");
    let (_, text) = note.unwrap_or_else(|| panic!("{:?}", report.notes));
    assert!(text.contains("VTech V.Smile is called VTech VSmile"), "{text}");
    assert!(there.path().join("collections/VTech VSmile/roms/Tide.bin").is_file());
    assert!(there.path().join("meta/hyperlist/VTech VSmile.xml").is_file());
    let database = |step: &String| step.contains("-rebuilddatabase");
    assert!(report.steps.iter().any(database), "{:?}", report.steps);
    // Nothing is left to do when no list changed.
    let again = export(&vault, &request(&vault, "retrofe", there.path()));
    assert!(!again.steps.iter().any(database), "{:?}", again.steps);
}

#[test]
fn a_retrofe_pack_of_coinops_can_be_read_and_is_refused_as_a_destination() {
    let (_dir, root) = pack("CoinOPS Deluxe");
    let (_other, vault) = imported(&root);
    assert_eq!(game(&vault, "Orbit & Moon").fields[&Field::Title].shown(), Some("Orbit & Moon"));

    // Another pack than the source, which is refused for itself.
    let (_dir, other) = pack("My CoinOPS");
    let before = Snapshot::take(&other);
    for folder in [other.clone(), other.join("collections")] {
        let request = request(&vault, "retrofe", &folder);
        let Err(Error::Refused(why)) = exporting::plan::plan(&vault, request, &()) else {
            panic!("{} is not refused", folder.display())
        };
        assert!(why.contains("ready-made pack"), "{why}");
    }
    assert!(before.diff(&Snapshot::take(&other)).is_empty());
    let (_dir, own) = pack("RetroFE");
    fs::remove_dir_all(own.join("collections/VTech VSmile")).unwrap();
    let request = request(&vault, "retrofe", &own);
    assert!(exporting::plan::plan(&vault, request, &()).is_ok());
}
