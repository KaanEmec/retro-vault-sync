use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::Status;
use crate::catalog::matches::Match;
use crate::catalog::releases::ReleaseKind;
use crate::catalog::search::{Filter, Sort};
use crate::testing::vault;
use fixtures::{Snapshot, disc, tree, zip};
use formats::model::Field;
use std::fs;
use tempfile::tempdir;

/// A parent with a disk, a clone that shares two files with it, a BIOS and a device set.
/// Set files hold their own name, and `crc` is worked out from that.
pub(super) fn sets(version: &str) -> SetList {
    let rom = |name: &str, merge: bool| {
        let crc = crc32fast::hash(name.as_bytes());
        let merge = if merge { format!(r#" merge="{name}""#) } else { String::new() };
        format!(r#"<rom name="{name}"{merge} size="{}" crc="{crc:08x}"/>"#, name.len())
    };
    let text = format!(
        r#"<datafile><header><name>Invented</name><version>{version}</version></header>
        <game name="orbitk" romof="orbbios"><description>Orbit Kite (World)</description>
          {}{}{}{}<disk name="orbitk" sha1="aa"/><device_ref name="orbsnd"/></game>
        <game name="orbitkj" cloneof="orbitk" romof="orbitk">
          <description>Orbit Kite (Japan)</description>
          {}{}{}{}<disk name="orbitk" merge="orbitk" sha1="aa"/><device_ref name="orbsnd"/></game>
        <game name="orbbios" isbios="yes"><description>Orbit BIOS</description>{}</game>
        <game name="orbsnd" isdevice="yes" runnable="no">
          <description>Orbit Sound</description>{}</game></datafile>"#,
        rom("shared1", false),
        rom("shared2", false),
        rom("parent.bin", false),
        rom("boot.bin", true),
        rom("shared1", true),
        rom("shared2", true),
        rom("japan.bin", false),
        rom("boot.bin", true),
        rom("boot.bin", false),
        rom("sound.bin", false),
    );
    SetList::read(text.as_bytes()).unwrap()
}

/// An archive as split sets have it: only the files that no other set has.
fn set(files: &[&str]) -> Vec<u8> {
    let members: Vec<(&str, &[u8])> = files.iter().map(|name| (*name, name.as_bytes())).collect();
    zip(&members)
}

pub(super) fn library(root: &Path, with_parent: bool) {
    tree(
        &root.join("arcade"),
        &[
            ("orbitkj.zip", &set(&["japan.bin"])),
            ("orbbios.zip", &set(&["boot.bin"])),
            ("orbsnd.zip", &set(&["sound.bin"])),
            ("mystery.zip", &set(&["who.knows"])),
        ],
    );
    if with_parent {
        tree(
            &root.join("arcade"),
            &[
                ("orbitk.zip", &set(&["shared1", "shared2", "parent.bin"])),
                ("orbitk/orbitk.chd", &disc::chd(1, b"CHT2", None)),
            ],
        );
    }
}

fn by_file(vault: &Vault, name: &str) -> Release {
    let found = releases(vault).into_iter().find(|r| r.entry().is_some_and(|e| e.name == name));
    found.unwrap_or_else(|| panic!("no {name}"))
}

fn match_of(vault: &Vault, release: &Release) -> Option<Match> {
    vault.catalog.matches(&[release.id]).unwrap().remove(&release.id)
}

fn missing(release: &Release) -> Vec<&str> {
    release.parts.iter().filter(|part| part.file.is_none()).map(|p| p.name.as_str()).collect()
}

#[test]
fn a_set_gets_the_title_of_the_list_and_keeps_its_file_name() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let (_vault_dir, vault) = vault();
    import(&vault, &read_with(dir.path(), None, &[sets("2")]));

    let game = by_file(&vault, "orbitk.zip");
    assert_eq!(game.title(), "Orbit Kite (World)");
    let path = &game.entry().unwrap().file.as_ref().unwrap().path;
    assert_eq!(path, "roms/arcade/orbitk.zip");
    assert!(vault.root().join("roms/arcade/orbitk/orbitk.chd").is_file());

    let before = Snapshot::take(&vault.root().join("roms"));
    vault.catalog.edit(&[game.id], Field::Title, &Edit::Set("Kite!".into())).unwrap();
    assert!(before.diff(&Snapshot::take(&vault.root().join("roms"))).is_empty());
    let game = by_file(&vault, "orbitk.zip");
    assert_eq!((game.title(), &game.entry().unwrap().name), ("Kite!", &"orbitk.zip".to_string()));
}

#[test]
fn bios_and_device_sets_are_stored_and_not_listed() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let (_vault_dir, vault) = vault();
    let source = read_with(dir.path(), None, &[sets("2")]);
    assert_eq!(planned(&source, &Choices::default(), None).new_games, 3);
    assert_eq!(import(&vault, &source).games_added, 3);

    for name in ["orbbios.zip", "orbsnd.zip"] {
        assert_eq!(by_file(&vault, name).kind, ReleaseKind::Needed);
        assert!(vault.root().join("roms/arcade").join(name).is_file());
    }
    let listed = vault.catalog.list_ids(&Filter::default(), Sort::Title, false).unwrap();
    assert_eq!(listed.len(), 3);
}

#[test]
fn a_game_knows_the_sets_and_disks_it_needs() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let (_vault_dir, vault) = vault();
    import(&vault, &read_with(dir.path(), None, &[sets("2")]));
    let clone = by_file(&vault, "orbitkj.zip");
    let mut names: Vec<&str> = clone.parts.iter().map(|part| part.name.as_str()).collect();
    names.sort();
    let expected = ["orbbios.zip", "orbitk.zip", "orbitk/orbitk.chd", "orbitkj.zip", "orbsnd.zip"];
    assert_eq!(names, expected);
    assert!(missing(&clone).is_empty(), "each is there as a set of its own");
    assert!(vault.catalog.problems().unwrap().is_empty());
    assert_eq!(vault.catalog.file_count().unwrap(), 6, "nothing is stored twice");
}

#[test]
fn a_clone_without_its_parent_is_incomplete_until_the_parent_comes() {
    let dir = tempdir().unwrap();
    library(dir.path(), false);
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read_with(dir.path(), None, &[sets("2")]));
    assert_eq!(report.games_added, 2);
    let clone = by_file(&vault, "orbitkj.zip");
    assert_eq!(clone.title(), "Orbit Kite (Japan)");
    assert_eq!(missing(&clone), ["orbitk.zip", "orbitk/orbitk.chd"]);
    let problems = vault.catalog.problems().unwrap();
    assert!(problems.iter().all(|problem| problem.status == Status::Missing));
    assert_eq!(problems.len(), 2);

    library(dir.path(), true);
    import(&vault, &read_with(dir.path(), None, &[sets("2")]));
    assert!(missing(&by_file(&vault, "orbitkj.zip")).is_empty());
    assert!(vault.catalog.problems().unwrap().is_empty());
}

#[test]
fn without_a_list_every_archive_is_still_imported() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let (_vault_dir, vault) = vault();
    let report = import(&vault, &read(dir.path()));
    assert_eq!((report.games_added, report.failed.len()), (5, 0));
    let game = by_file(&vault, "orbitk.zip");
    assert_eq!((game.title(), match_of(&vault, &game)), ("orbitk", None));
}

#[test]
fn every_version_that_fits_is_stored_and_strangers_stay_unverified() {
    let dir = tempdir().unwrap();
    library(dir.path(), true);
    let (_vault_dir, vault) = vault();
    import(&vault, &read_with(dir.path(), None, &[sets("2"), sets("3")]));
    let found = match_of(&vault, &by_file(&vault, "orbitkj.zip")).unwrap();
    assert_eq!((found.version.as_str(), found.verified), ("Invented 2; Invented 3", true));
    let stranger = by_file(&vault, "mystery.zip");
    assert_eq!((stranger.title(), match_of(&vault, &stranger)), ("mystery", None));
}

#[test]
fn a_set_of_another_version_with_the_same_name_keeps_its_name_in_a_folder() {
    for system in ["arcade", "taitofx1"] {
        let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
        let file = format!("{system}/orbitk.zip");
        tree(first.path(), &[(&file, &set(&["shared1"]))]);
        tree(second.path(), &[(&file, &set(&["shared1", "newer"]))]);
        let (_vault_dir, vault) = vault();
        import(&vault, &read(first.path()));
        import(&vault, &read(second.path()));
        let path = vault.root().join(format!("roms/{system}/orbitk (2)/orbitk.zip"));
        assert_eq!(fs::read(path).unwrap(), set(&["shared1", "newer"]), "{system}");
    }
}

/// EmulationStation shows the short name of a set that nobody scraped.
#[test]
fn a_short_name_in_a_game_list_is_no_title() {
    let dir = tempdir().unwrap();
    library(&dir.path().join("roms"), true);
    let list = b"<gameList><game><path>./orbitk.zip</path><name>orbitk</name></game>\
        <game><path>./orbitkj.zip</path><name>My Kite</name></game></gameList>";
    tree(
        dir.path(),
        &[("system/batocera.conf", b"system.language=en_US\n"), ("roms/arcade/gamelist.xml", list)],
    );
    let (_vault_dir, vault) = vault();
    let source = read_with(dir.path(), None, &[sets("2")]);
    let systems: Vec<_> = source.groups.iter().map(|group| group.system.as_deref()).collect();
    assert!(systems.iter().all(|system| system.is_some_and(formats::arcade::has_sets)));
    import(&vault, &source);
    assert_eq!(by_file(&vault, "orbitk.zip").title(), "Orbit Kite (World)");
    assert_eq!(by_file(&vault, "orbitkj.zip").title(), "My Kite");
}

/// The file's name alone would give `drift`.
#[test]
fn a_title_with_other_capitals_than_its_file_is_kept() {
    let dir = tempdir().unwrap();
    let list = b"<gameList><game><path>./drift.gba</path><name>Drift</name></game></gameList>";
    tree(
        dir.path(),
        &[
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/gba/gamelist.xml", list),
            ("roms/gba/drift.gba", &fixtures::rom::gba(1)),
        ],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    assert_eq!(by_file(&vault, "drift.gba").title(), "Drift");
}

/// Doom and Quake are consoles of their own in the table, for their engines.
#[test]
fn a_dos_game_named_like_a_console_stays_whole() {
    let dir = tempdir().unwrap();
    let files: [(&str, &[u8]); 5] = [
        ("DOS/Doom/DOOM.EXE", b"x"),
        ("DOS/Doom/DOOM.WAD", b"levels"),
        ("DOS/Quake/QUAKE.EXE", b"y"),
        ("DOS/Quake/ID1/PAK0.PAK", b"more levels"),
        ("quake/Tide.pak", b"for its own console"),
    ];
    tree(dir.path(), &files);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let games = releases(&vault);
    let mut found: Vec<_> =
        games.iter().map(|game| (&*game.system, game.title(), game.parts.len())).collect();
    found.sort();
    assert_eq!(found, [("dos", "Doom", 2), ("dos", "Quake", 2), ("quake", "Tide", 1)]);
}
