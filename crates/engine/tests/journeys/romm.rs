//! Exports to the library of a RomM server, whose `config.yml` decides where the games go. The
//! library is the one of the research card (romm.md).

use crate::support::*;
use engine::export::{Blocker, Reason};
use engine::vault::Vault;
use fixtures::{Snapshot, bytes, png, rom, tree};
use std::path::Path;
use tempfile::{TempDir, tempdir};

/// Moon Couriers on two discs with a cover and a manual, and Star Otter.
fn vault() -> (TempDir, Vault) {
    let home = tempdir().unwrap();
    let discs = b"Moon Couriers (Disc 1).chd\nMoon Couriers (Disc 2).chd\n";
    let list = b"<gameList><game><path>./Moon Couriers v1.1.m3u</path><name>Moon Couriers</name>\
                 </game></gameList>";
    let media = "ES-DE/downloaded_media/psx";
    tree(
        home.path(),
        &[
            ("ROMs/psx/Moon Couriers v1.1.m3u", discs),
            ("ROMs/psx/Moon Couriers (Disc 1).chd", &bytes(3, 4000)),
            ("ROMs/psx/Moon Couriers (Disc 2).chd", &bytes(4, 4000)),
            ("ROMs/snes/Star Otter (USA).sfc", &rom::snes(5, false)),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/psx/gamelist.xml", list),
            (&format!("{media}/covers/Moon Couriers v1.1.png"), &png(300, 200, [200, 0, 0])),
            (&format!("{media}/manuals/Moon Couriers v1.1.pdf"), b"%PDF-1.4 guide"),
        ],
    );
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    (dir, vault)
}

fn server(config: &str, files: &[&str]) -> TempDir {
    let root = tempdir().unwrap();
    tree(root.path(), &[("config/config.yml", config.as_bytes())]);
    files.iter().for_each(|file| tree(root.path(), &[(file, b"theirs")]));
    root
}

fn exists(root: &Path, files: &[&str]) {
    for file in files {
        assert!(root.join(file).is_file(), "{file}");
    }
}

#[test]
fn the_games_follow_the_folders_that_config_yml_names() {
    let (_dir, vault) = vault();
    let config = "filesystem:\n  structure:\n    default: \"games/{platform}/{game}\"\n\
                  system:\n  platforms:\n    super_nes: \"snes\"\n";
    let server = server(config, &["games/super_nes/Theirs.sfc"]);
    let request = request(&vault, "romm", server.path());
    export(&vault, &request);
    exists(
        server.path(),
        &[
            "games/super_nes/Star Otter (USA).sfc",
            "games/super_nes/gamelist.xml",
            "games/psx/Moon Couriers v1.1/Moon Couriers v1.1.m3u",
            "games/psx/Moon Couriers v1.1/Moon Couriers (Disc 1).chd",
            "games/psx/Moon Couriers v1.1/Moon Couriers (Disc 2).chd",
            "games/psx/covers/Moon Couriers v1.1.png",
            "games/psx/manuals/Moon Couriers v1.1.pdf",
        ],
    );
    assert!(!server.path().join("roms").exists() && !server.path().join("games/snes").exists());
    let list = std::fs::read_to_string(server.path().join("games/psx/gamelist.xml")).unwrap();
    assert_eq!(list.matches("<game>").count(), 1, "two discs are one game");
    for line in ["<path>./Moon Couriers v1.1</path>", "<name>Moon Couriers</name>"] {
        assert!(list.contains(line), "{line} isn't in {list}");
    }
    assert!(plan_export(&vault, &request).is_up_to_date());
}

#[test]
fn structure_b_stops_the_export_with_the_reason_and_nothing_is_written() {
    let (_dir, vault) = vault();
    let config = "filesystem:\n  structure:\n    default: \"{platform}/roms/{game}\"\n";
    let server = server(config, &["snes/roms/Theirs.sfc"]);
    let before = Snapshot::take(server.path());
    let request = request(&vault, "romm", server.path());
    let plan = engine::export::plan::plan(&vault, request, &()).unwrap();
    let [Blocker::OtherFolder { text }] = &plan.blockers[..] else { panic!("one reason") };
    assert!(text.starts_with("The export can't start yet.") && text.contains("structure B"));
    assert!(engine::export::journal::begin(&vault, &plan).is_err());
    assert!(before.diff(&Snapshot::take(server.path())).is_empty());
}

#[test]
fn games_stay_behind_where_the_server_looks_in_other_folders() {
    let (_dir, vault) = vault();
    let config = "filesystem:\n  structure:\n    default: \"roms/{platform}/{game}\"\n    \
                  snes: \"roms/{platform}/{region}/{game}\"\n";
    let server = server(config, &["roms/snes/USA/Theirs.sfc"]);
    let plan = plan_export(&vault, &request(&vault, "romm", server.path()));
    let left = |system: &str| {
        plan.games.iter().find(|game| game.system == system).unwrap().excluded.clone()
    };
    let why = "RomM's config.yml expects the games of snes in folders below that one.";
    assert_eq!((left("snes"), left("psx")), (Some(Reason::Hidden { why: why.into() }), None));
    assert!(plan.checks.warnings.iter().any(|warning| warning.text == why));
}
