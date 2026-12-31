//! A RetroArch setup of another computer comes into the vault: playlists with Windows paths,
//! favourites, play time and thumbnails found by name (retroarch.md, Read and Media).

use crate::support::*;
use engine::catalog::releases::Role;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use serde_json::json;
use tempfile::tempdir;

const SNES: &str = "Nintendo - Super Nintendo Entertainment System";
const PSX: &str = "Sony - PlayStation";

/// One playlist as RetroArch writes it, with paths on `D:`.
fn playlist(items: &[(&str, &str, &str)]) -> Vec<u8> {
    let items: Vec<_> = items
        .iter()
        .map(|(path, label, db)| {
            json!({"path": format!(r"D:\Games\{path}"), "label": label, "core_path": "DETECT",
                "core_name": "DETECT", "crc32": "00000000|crc", "db_name": format!("{db}.lpl")})
        })
        .collect();
    serde_json::to_vec_pretty(&json!({"version": "1.5", "items": items})).unwrap()
}

#[test]
fn a_retroarch_setup_from_windows_comes_in_with_its_discs_archive_favourites_and_play_time() {
    let dir = tempdir().unwrap();
    let disc = |seed| fixtures::disc::chd(seed, b"CHT2", None);
    // RetroArch's scan lists the playlist of the discs and every disc.
    let psx = playlist(&[
        (r"psx\Moon Rail.m3u", "Moon Rail", PSX),
        (r"psx\Moon Rail (Disc 1).chd", "Moon Rail (Disc 1)", PSX),
        (r"psx\Moon Rail (Disc 2).chd", "Moon Rail (Disc 2)", PSX),
    ]);
    let snes = playlist(&[
        (r"snes\Star Otter & Friends (USA).sfc", "Star Otter & Friends (USA)", SNES),
        (r"snes\pack.zip#Lamp Quest.sfc", "Lamp Quest", SNES),
    ]);
    let favourites = playlist(&[(r"SNES\Star Otter & Friends (USA).sfc", "Star", "")]);
    let log = br#"{"version": "1.0", "runtime": "2:00:00", "last_played": "2024-05-06 07:08:09", "play_count": "4"}"#;
    let cover = png(200, 300, [250, 130, 0]);
    tree(
        dir.path(),
        &[
            ("RetroArch/retroarch.exe", b""),
            ("RetroArch/retroarch.cfg", b"playlist_directory = \"default\"\n"),
            (&format!("RetroArch/playlists/{SNES}.lpl"), &snes),
            (&format!("RetroArch/playlists/{PSX}.lpl"), &psx),
            ("RetroArch/playlists/builtin/content_favorites.lpl", &favourites),
            ("RetroArch/playlists/logs/Snes9x/Star Otter & Friends (USA).lrtl", log),
            (
                &format!("RetroArch/thumbnails/{SNES}/Named_Boxarts/Star Otter _ Friends.png"),
                &cover,
            ),
            ("Games/snes/Star Otter & Friends (USA).sfc", &rom::snes(1, false)),
            ("Games/snes/pack.zip", &fixtures::zip(&[("Lamp Quest.sfc", &rom::snes(2, false))])),
            ("Games/psx/Moon Rail.m3u", b"Moon Rail (Disc 1).chd\nMoon Rail (Disc 2).chd\n"),
            ("Games/psx/Moon Rail (Disc 1).chd", &disc(11)),
            ("Games/psx/Moon Rail (Disc 2).chd", &disc(12)),
        ],
    );
    let before = Snapshot::take(dir.path());
    let (_vault_dir, vault) = new_vault();
    let report = import(&vault, &read_answering(&dir.path().join("RetroArch")));
    assert_eq!(report.questions, 0);
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty(), "the source changed");

    let mut titles: Vec<String> = games(&vault).iter().map(|g| g.title().to_string()).collect();
    titles.sort();
    assert_eq!(titles, ["Lamp Quest", "Moon Rail", "Star Otter & Friends"]);

    let moon = game(&vault, "Moon Rail");
    assert_eq!(moon.system, "psx");
    let parts: Vec<(&str, Role)> = moon.parts.iter().map(|p| (p.name.as_str(), p.role)).collect();
    assert_eq!(
        parts,
        [
            ("Moon Rail.m3u", Role::Playlist),
            ("Moon Rail (Disc 1).chd", Role::Disc),
            ("Moon Rail (Disc 2).chd", Role::Disc)
        ]
    );

    let star = game(&vault, "Star Otter & Friends");
    let shown = shown(&star);
    assert_eq!(shown.get(&Field::Favorite).map(String::as_str), Some("true"));
    assert_eq!(shown.get(&Field::PlayTime).map(String::as_str), Some("7200"));
    assert_eq!(shown.get(&Field::PlayCount).map(String::as_str), Some("4"));
    assert_eq!(pictures(&vault, &star)[&MediaType::Cover], [[250, 130, 0]]);

    let lamp = game(&vault, "Lamp Quest");
    assert_eq!((lamp.system.as_str(), lamp.parts.len()), ("snes", 1));
    assert_eq!(lamp.parts[0].name, "pack.zip");
}
