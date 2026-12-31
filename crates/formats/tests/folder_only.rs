//! Launchers that take games and nothing else. What they do is from the card `other-android.md`
//! and from their own sources.

use formats::rules::{self, DiscLayout, Target, Writer};
use formats::systems::folders;

const LAUNCHERS: [&str; 7] = [
    "beacon",
    "console-launcher",
    "lemuroid",
    "maker-launcher",
    "neostation",
    "reset-collection",
    "retroframe",
];

fn target(id: &str) -> &'static Target {
    rules::get(id).unwrap_or_else(|| panic!("no rules for {id}"))
}

#[test]
fn folder_only_launchers_get_games_and_nothing_else() {
    let only_games = rules::all().iter().filter(|target| target.keeps_only_games());
    assert_eq!(only_games.map(|target| target.id.as_str()).collect::<Vec<_>>(), LAUNCHERS);
    for target in LAUNCHERS.map(target) {
        assert_eq!(target.writer, Writer::Folders, "{}", target.id);
        assert!(target.lists.is_empty() && target.delete.is_empty(), "{}", target.id);
        assert!(target.runs_on.iter().any(|system| system == "android"), "{}", target.id);
        assert!(!target.steps.is_empty() && !target.help.is_empty(), "{}", target.id);
        assert!(!target.not_established.is_empty(), "{}", target.id);
    }
}

/// RESET Collection finds pictures through Android's list of media, which leaves out every folder
/// with such a file.
#[test]
fn folder_only_exports_hide_no_folder_from_reset_collection() {
    assert!(target("reset-collection").create.is_empty());
}

#[test]
fn folder_only_launchers_that_find_artwork_are_offered_better_names() {
    let offered = LAUNCHERS.into_iter().filter(|id| target(id).roms.name_from_database);
    let offered: Vec<&str> = offered.collect();
    assert_eq!(offered, ["beacon", "console-launcher", "lemuroid", "neostation", "retroframe"]);
    let others = rules::all().iter().filter(|target| !target.keeps_only_games());
    assert_eq!(others.filter(|target| target.roms.name_from_database).count(), 0);
}

/// `SystemID.kt` and `GameSystem.kt`.
#[test]
fn folder_only_lemuroid_gets_its_own_console_names() {
    let table = folders(&target("lemuroid").folders).unwrap();
    for (system, folder) in [
        ("megadrive", "md"),
        ("mastersystem", "sms"),
        ("segacd", "scd"),
        ("gc", "gcn"),
        ("n3ds", "3ds"),
        ("ngpc", "ngc"),
        ("psx", "psx"),
        ("fbneo", "fbneo"),
    ] {
        assert_eq!(table.for_system(system).map(|f| f.name), Some(folder), "{system}");
    }
    let psx = table.for_system("psx").unwrap();
    assert!(psx.accepts("chd") && psx.accepts("m3u") && psx.accepts("zip"));
    assert!(!psx.accepts("bin") && !psx.accepts("7z"));
    assert!(!table.for_system("segacd").unwrap().accepts("m3u"));
    for system in ["saturn", "dreamcast", "neogeo"] {
        assert!(table.for_system(system).is_none(), "{system}");
    }
}

/// `StorageFilesMerger.kt` compares a line of a playlist with bare file names.
#[test]
fn folder_only_lemuroid_gets_discs_beside_their_playlist() {
    assert_eq!(target("lemuroid").roms.discs, DiscLayout::OwnFolder);
}

/// `assets/systems/*.json` and `platforms/index.json`.
#[test]
fn folder_only_launchers_with_a_list_get_its_names() {
    for (id, system, folder) in [
        ("neostation", "psx", "psx"),
        ("neostation", "megadrive", "megadrive"),
        ("neostation", "n3ds", "n3ds"),
        ("console-launcher", "megadrive", "genesis"),
        ("console-launcher", "mastersystem", "master"),
        ("console-launcher", "pcengine", "tg16"),
        ("console-launcher", "segapico", "pico"),
    ] {
        let table = folders(&target(id).folders).unwrap();
        assert_eq!(table.for_system(system).map(|f| f.name), Some(folder), "{id} {system}");
    }
}
