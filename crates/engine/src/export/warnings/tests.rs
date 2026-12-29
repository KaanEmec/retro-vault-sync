use super::*;
use crate::catalog::files::{FileKind, HashState};
use crate::catalog::system::{SystemGroup, SystemUse};
use crate::export::testing::{paths, planned, single, whole};
use crate::export::{Plan, Request};
use crate::testing::{put, vault};
use crate::vault::Vault;
use std::path::PathBuf;
use tempfile::TempDir;

fn card(dir: &TempDir) -> PathBuf {
    let card = dir.path().join("card");
    std::fs::create_dir_all(&card).unwrap();
    card
}

fn of(plan: &Plan, cause: Cause) -> Vec<&Warning> {
    plan.checks.warnings.iter().filter(|warning| warning.cause == cause).collect()
}

#[test]
fn warnings_about_a_missing_bios_name_its_games_once_and_go_when_it_is_added() {
    let (dir, vault) = vault();
    for index in 0..14 {
        single(&vault, "psx", &format!("Voyage {index}"), "chd");
    }
    // Its usual PlayStation emulator doesn't start without a BIOS.
    let request = whole("es-de-linux", &card(&dir), &["psx"]);
    let plan = planned(&vault, &request);
    let [warning] = of(&plan, Cause::SystemFile)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!(warning.games.len(), 14);
    let wanted = warning.file.clone().unwrap();
    assert!(warning.text.contains(&wanted));

    let name = wanted.split(" or ").next().unwrap();
    let file = put(&vault, FileKind::Bios, &format!("bios/psx/{name}"), b"bios");
    let use_ = SystemUse {
        system: "psx".into(),
        emulator: String::new(),
        group: SystemGroup::Bios,
        name: name.into(),
    };
    vault.catalog.add_system_use(file, &use_).unwrap();
    assert_eq!(of(&planned(&vault, &request), Cause::SystemFile), Vec::<&Warning>::new());
}

#[test]
fn warnings_about_a_format_come_only_when_it_is_known_to_be_refused() {
    let (dir, vault) = vault();
    single(&vault, "psx", "Tide", "ecm");
    single(&vault, "psx", "Voyage", "chd");
    single(&vault, "snes", "Orbit", "zip");
    let plan = planned(&vault, &whole("es-de-linux", &card(&dir), &["psx", "snes"]));
    let [warning] = of(&plan, Cause::FileFormat)[..] else {
        panic!("{:#?}", plan.checks.warnings);
    };
    assert_eq!((warning.system.as_str(), warning.games.len()), ("psx", 1));
    assert!(warning.text.contains(".ecm"), "{}", warning.text);
    let unknown = plan.checks.not_known.iter().find(|w| w.cause == Cause::FileFormat).unwrap();
    assert!(unknown.system == "snes" && unknown.text.contains(".zip"));
}

#[test]
fn warnings_name_a_console_that_the_target_does_not_have() {
    let (dir, vault) = vault();
    let ids = ["Orbit", "Kite"].map(|title| single(&vault, "ps3", title, "iso"));
    let plan = planned(&vault, &whole("onion", &card(&dir), &["ps3"]));
    let [warning] = of(&plan, Cause::Console)[..] else { panic!() };
    let mut games = warning.games.clone();
    games.sort();
    assert_eq!(games, ids);
    assert!(warning.text.starts_with("Onion has no folder for "), "{}", warning.text);
}

/// A parent and its clone, as the emulator's project publishes them.
const SETS: &str = r#"<datafile><header><name>Invented</name><version>2</version></header>
<game name="orbitk"><description>Orbit Kite</description>
  <rom name="shared" size="1" crc="00000001"/><rom name="parent" size="3" crc="00000003"/></game>
<game name="orbitkj" cloneof="orbitk" romof="orbitk"><description>Orbit Kite (J)</description>
  <rom name="shared" merge="shared" size="1" crc="00000001"/>
  <rom name="japan" size="4" crc="00000004"/></game>
<game name="tidal"><description>Tidal</description><rom name="t" size="7" crc="00000007"/></game>
</datafile>"#;

/// An arcade archive with one member of this checksum, which is its size as well.
fn set(vault: &Vault, name: &str, crc: u32) -> i64 {
    let id = single(vault, "arcade", name, "zip");
    let file = vault.catalog.releases(&[id]).unwrap()[0].entry().unwrap().file.clone().unwrap();
    let hash = FileHash {
        scope: "member:rom".into(),
        algo: "crc32".into(),
        state: HashState::Done,
        value: Some(format!("{crc:08x}")),
        size: Some(crc.into()),
    };
    vault.catalog.set_hashes(file.id, &[hash]).unwrap();
    id
}

#[test]
fn warnings_name_arcade_clones_without_a_parent_and_sets_of_another_version() {
    let (dir, vault) = vault();
    let clone = set(&vault, "orbitkj", 4);
    let other = set(&vault, "tidal", 8);
    let absent = set(&vault, "nobody", 1);
    let dat = dir.path().join("sets.dat");
    std::fs::write(&dat, SETS).unwrap();
    let mut request =
        Request { arcade_list: Some(dat), ..whole("onion", &card(&dir), &["arcade"]) };
    let plan = planned(&vault, &request);
    let mut found: Vec<(i64, &str)> =
        of(&plan, Cause::ArcadeSet).iter().map(|w| (w.games[0], w.text.as_str())).collect();
    found.sort();
    assert_eq!(
        found,
        [
            (clone, "The parent set orbitk.zip is missing."),
            (other, "Files of the set differ from Invented 2. It is for another version."),
            (absent, "The set isn't in Invented 2."),
        ]
    );
    assert_eq!(plan.included().count(), 3, "a warning keeps no game back");
    // Without a list nobody knows, so nobody is warned.
    request.arcade_list = None;
    assert_eq!(of(&planned(&vault, &request), Cause::ArcadeSet), Vec::<&Warning>::new());
}

#[test]
fn warnings_name_a_playlist_with_a_disc_that_is_not_there() {
    let (dir, vault) = vault();
    let mut game = crate::export::testing::one_file(&vault, "psx", "Tide", "m3u");
    let list = put(&vault, FileKind::Rom, "roms/psx/T/Tide.m3u", b"Tide 1.chd\nTide 2.chd\n");
    let disc = put(&vault, FileKind::Rom, "roms/psx/T/Tide 1.chd", b"disc");
    use crate::catalog::releases::Role;
    game.parts = vec![
        crate::testing::part("Tide.m3u", list, Role::Playlist),
        crate::testing::part("Tide 1.chd", disc, Role::Disc),
    ];
    vault.catalog.add_release(&game).unwrap();
    let plan = planned(&vault, &whole("onion", &card(&dir), &["psx"]));
    assert_eq!(of(&plan, Cause::Playlist)[0].file.as_deref(), Some("Tide 2.chd"));
    assert_eq!(paths(&plan).len(), 2);
}
