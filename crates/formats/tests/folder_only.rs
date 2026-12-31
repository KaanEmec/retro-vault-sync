//! Launchers that take games and nothing else. What they do is from the card `other-android.md`
//! and from their own sources.

use formats::rules::{self, DiscLayout, Target, Writer};
use formats::systems::folders;

const LAUNCHERS: [&str; 7] = [
    "beacon",
    "console-launcher",
    "lemuroid",
    "neostation",
    "reset-collection",
    "retroframe",
    "rglauncher",
];

fn target(id: &str) -> &'static Target {
    rules::get(id).unwrap_or_else(|| panic!("no rules for {id}"))
}

#[test]
fn folder_only_launchers_get_games_and_nothing_else() {
    // OpenEmu gets a plain folder as well, but it runs on a Mac and has a card of its own.
    let only_games = rules::all().iter().filter(|target| target.id != "openemu");
    let only_games = only_games.filter(|target| target.keeps_only_games());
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

/// Lemuroid knows a game by its content first and shows the title of its own database, as
/// `LibretroDBMetadataProvider.kt` says.
#[test]
fn folder_only_launchers_that_find_artwork_by_name_are_offered_better_names() {
    let offered = LAUNCHERS.into_iter().filter(|id| target(id).roms.name_from_database);
    let offered: Vec<&str> = offered.collect();
    assert_eq!(offered, ["beacon", "console-launcher", "neostation", "retroframe"]);
    let others = rules::all().iter().filter(|target| !target.keeps_only_games());
    assert_eq!(others.filter(|target| target.roms.name_from_database).count(), 0);
}

/// The guide is about Anbernic's launcher alone, and by a user.
#[test]
fn folder_only_rglauncher_promises_nothing_for_other_makers() {
    let target = target("rglauncher");
    assert_eq!(target.name, "RGLauncher (Anbernic)");
    assert!(target.help[0].contains("not tested on a device"));
    let texts = target.steps.iter().chain(&target.help).chain(&target.not_established);
    for text in texts {
        for maker in ["AYN", "Retroid", "AYANEO"] {
            assert!(!text.contains(maker), "{text}");
        }
    }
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
