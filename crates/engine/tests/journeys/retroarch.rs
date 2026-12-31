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

#[test]
fn favourites_and_play_time_of_single_discs_count_for_the_game() {
    let dir = tempdir().unwrap();
    let disc = |seed| fixtures::disc::chd(seed, b"CHT2", None);
    let discs = [
        (r"psx\Moon Rail.m3u", "Moon Rail", PSX),
        (r"psx\Moon Rail (Disc 1).chd", "Moon Rail (Disc 1)", PSX),
        (r"psx\Moon Rail (Disc 2).chd", "Moon Rail (Disc 2)", PSX),
    ];
    let log = |time: &str, day: &str, count: u32| {
        format!(
            r#"{{"runtime": "{time}", "last_played": "{day} 10:00:00", "play_count": "{count}"}}"#
        )
    };
    tree(
        dir.path(),
        &[
            ("RetroArch/retroarch.exe", b""),
            ("RetroArch/retroarch.cfg", b""),
            (&format!("RetroArch/playlists/{PSX}.lpl"), &playlist(&discs)),
            ("RetroArch/playlists/builtin/content_favorites.lpl", &playlist(&discs[2..])),
            (
                "RetroArch/playlists/logs/SwanStation/Moon Rail.lrtl",
                log("0:30:00", "2024-01-03", 2).as_bytes(),
            ),
            (
                "RetroArch/playlists/logs/SwanStation/Moon Rail (Disc 2).lrtl",
                log("1:00:00", "2024-05-06", 1).as_bytes(),
            ),
            ("Games/psx/Moon Rail.m3u", b"Moon Rail (Disc 1).chd\nMoon Rail (Disc 2).chd\n"),
            ("Games/psx/Moon Rail (Disc 1).chd", &disc(11)),
            ("Games/psx/Moon Rail (Disc 2).chd", &disc(12)),
        ],
    );
    let before = Snapshot::take(dir.path());
    let (_vault_dir, vault) = new_vault();
    import(&vault, &read_answering(&dir.path().join("RetroArch")));
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty(), "the source changed");
    assert_eq!(games(&vault).len(), 1);
    let shown = shown(&game(&vault, "Moon Rail"));
    let value = |field| shown.get(&field).map(String::as_str);
    assert_eq!(value(Field::Favorite), Some("true"));
    // The discs were played longer than the game's own entry, but not more often.
    assert_eq!(value(Field::PlayTime), Some("3600"));
    assert_eq!(value(Field::PlayCount), Some("2"));
    assert_eq!(value(Field::LastPlayed), Some("2024-05-06T10:00:00"));

    // Nothing is new the second time.
    let again = import(&vault, &read_answering(&dir.path().join("RetroArch")));
    assert_eq!((games(&vault).len(), again.questions), (1, 0));
}

#[test]
fn play_time_of_single_discs_adds_up_once_also_after_an_export_and_a_new_import() {
    let dir = tempdir().unwrap();
    let card = dir.path().join("card");
    let disc = |seed| fixtures::disc::chd(seed, b"CHT2", None);
    let played = "<playcount>1</playcount><gametime>1800</gametime>";
    let list = format!(
        "<?xml version=\"1.0\"?>\n<gameList>\n\
         <game><path>./Moon Rail.m3u</path><name>Moon Rail</name></game>\n\
         <game><path>./Moon Rail (Disc 1).chd</path><name>One</name>{played}</game>\n\
         <game><path>./Moon Rail (Disc 2).chd</path><name>Two</name>{played}</game>\n</gameList>\n"
    );
    let files: [(&str, &[u8]); 5] = [
        ("system/batocera.conf", b""),
        ("roms/psx/Moon Rail.m3u", b"Moon Rail (Disc 1).chd\nMoon Rail (Disc 2).chd\n"),
        ("roms/psx/Moon Rail (Disc 1).chd", &disc(11)),
        ("roms/psx/Moon Rail (Disc 2).chd", &disc(12)),
        ("roms/psx/gamelist.xml", list.as_bytes()),
    ];
    tree(&card, &files);
    let time = |card: &std::path::Path| {
        let (vault_dir, vault) = new_vault();
        import(&vault, &read(card, None));
        let shown = shown(&game(&vault, "Moon Rail"));
        let value = |field| shown.get(&field).cloned().unwrap_or_default();
        ((value(Field::PlayTime), value(Field::PlayCount)), vault_dir, vault)
    };
    let expected = ("3600".to_string(), "2".to_string());
    let (first, _vault_dir, vault) = time(&card);
    assert_eq!(first, expected);
    // The discs keep their entries on a card that had them.
    let other = dir.path().join("other");
    tree(&other, &files);
    export(&vault, &request(&vault, "batocera", &other));
    assert_eq!(time(&other).0, expected);
}

#[test]
fn the_larger_of_the_games_own_play_time_and_that_of_its_discs_counts() {
    let disc = |seed| fixtures::disc::chd(seed, b"CHT2", None);
    // Times played and seconds, of the playlist and of the two discs.
    for (has_playlist, own, discs, expected) in [
        (true, Some((0, 0)), [(1, 3600), (1, 3600)], ("2", "7200")),
        (true, Some((1, 60)), [(1, 3600), (2, 7200)], ("3", "10800")),
        (true, None, [(1, 3600), (2, 7200)], ("3", "10800")),
        (false, None, [(1, 3600), (2, 7200)], ("3", "10800")),
        (true, Some((1, 0)), [(1, 3600), (2, 7200)], ("3", "10800")),
        // Each value by itself.
        (true, Some((9, 60)), [(1, 3600), (2, 7200)], ("9", "10800")),
        (true, Some((1, 20000)), [(1, 3600), (2, 7200)], ("3", "20000")),
    ] {
        let game = |name: &str, (count, time): (u32, u32)| {
            format!(
                "<game><path>./{name}</path><name>Moon Rail</name><playcount>{count}</playcount>\
                 <gametime>{time}</gametime></game>\n"
            )
        };
        let own = own.map(|own| game("Moon Rail.m3u", own)).unwrap_or_default();
        let one = game("Moon Rail (Disc 1).chd", discs[0]);
        let two = game("Moon Rail (Disc 2).chd", discs[1]);
        let list = format!("<gameList>\n{own}{one}{two}</gameList>\n");
        let card = || {
            let card = tempdir().unwrap();
            let files: [(&str, &[u8]); 4] = [
                ("system/batocera.conf", b""),
                ("roms/psx/Moon Rail (Disc 1).chd", &disc(11)),
                ("roms/psx/Moon Rail (Disc 2).chd", &disc(12)),
                ("roms/psx/gamelist.xml", list.as_bytes()),
            ];
            tree(card.path(), &files);
            if has_playlist {
                let lines = b"Moon Rail (Disc 1).chd\nMoon Rail (Disc 2).chd\n";
                fixtures::write(card.path(), "roms/psx/Moon Rail.m3u", lines);
            }
            card
        };
        let played = |card: &std::path::Path| {
            let (vault_dir, vault) = new_vault();
            import(&vault, &read(card, None));
            let shown = shown(&games(&vault)[0]);
            let value = |field| shown.get(&field).cloned().unwrap_or_default();
            ((value(Field::PlayCount), value(Field::PlayTime)), vault_dir, vault)
        };
        let (first, _vault_dir, vault) = played(card().path());
        assert_eq!((&*first.0, &*first.1), expected, "{list}");
        // The export makes a playlist, and the discs keep their entries on a card that had them.
        if !has_playlist {
            let other = card();
            export(&vault, &request(&vault, "batocera", other.path()));
            assert_eq!(played(other.path()).0, first, "{list}");
        }
    }
}

#[test]
fn a_ludo_setup_comes_in_and_stays_as_it_is() {
    let dir = tempdir().unwrap();
    let data = ".local/share/ludo";
    let list = "/home/ada/ROMs/snes/Lamp Quest.sfc\tLamp Quest\t0\n";
    let snap = png(256, 224, [10, 200, 10]);
    tree(
        dir.path(),
        &[
            ("ROMs/snes/Lamp Quest.sfc", &rom::snes(2, false)),
            (&format!("{data}/playlists/{SNES}.csv"), list.as_bytes()),
            (&format!("{data}/thumbnails/{SNES}/Named_Snaps/Lamp Quest.png"), &snap),
            (&format!("{data}/savefiles/Lamp Quest.srm"), &[7; 64]),
        ],
    );
    let before = Snapshot::take(dir.path());
    let (_vault_dir, vault) = new_vault();
    let report = import(&vault, &read_answering(dir.path()));
    assert_eq!(report.questions, 0);
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty(), "the source changed");
    let lamp = game(&vault, "Lamp Quest");
    assert_eq!(lamp.system, "snes");
    assert_eq!(pictures(&vault, &lamp)[&MediaType::Screenshot], [[10, 200, 10]]);
}
