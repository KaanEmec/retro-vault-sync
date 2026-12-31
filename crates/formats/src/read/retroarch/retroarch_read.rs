use super::*;
use crate::detect::detect;
use fixtures::{tree, write};
use serde_json::json;
use std::io::Write as _;
use tempfile::TempDir;

const SNES: &str = "Nintendo - Super Nintendo Entertainment System";
const PSX: &str = "Sony - PlayStation";

type Line<'a> = (&'a str, &'a str, &'a str, &'a str);

/// The games of the card's fixture, as path below the base, label, checksum and database.
const GAMES: [Line; 3] = [
    ("snes/Star Otter & Friends (USA).sfc", "Star Otter & Friends (USA)", "00000000|crc", SNES),
    ("snes/pack.zip#Lamp Quest.sfc", "Lamp Quest", "1A2B3C4D|crc", SNES),
    ("psx/Moon Rail.m3u", "Moon Rail", "DETECT", PSX),
];

/// A RetroArch folder with its games in `Games`, beside it.
fn setup() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    tree(
        dir.path(),
        &[
            ("RetroArch/retroarch.cfg", b"playlist_directory = \"default\"\n"),
            ("Games/snes/Star Otter & Friends (USA).sfc", b"star"),
            ("Games/snes/pack.zip", b"zip"),
            ("Games/psx/Moon Rail.m3u", b"Moon Rail (Disc 1).cue\nMoon Rail (Disc 2).cue\n"),
            ("Games/psx/Moon Rail (Disc 1).cue", b"cue"),
            ("Games/psx/Moon Rail (Disc 2).cue", b"cue"),
        ],
    );
    let thumbnails = format!("RetroArch/thumbnails/{SNES}/Named_Boxarts/Star Otter _ Friends.png");
    write(dir.path(), &thumbnails, b"png");
    dir
}

fn path_on(base: &str, below: &str) -> String {
    match base.contains('\\') {
        true => format!("{base}\\{}", below.replace('/', "\\")),
        false => format!("{base}/{below}"),
    }
}

fn database(name: &str) -> String {
    if name.is_empty() { String::new() } else { format!("{name}.lpl") }
}

/// A playlist in the format of version 1.5, with RetroArch's own keys.
fn json_list(base: &str, games: &[Line]) -> Vec<u8> {
    let items: Vec<Value> = games
        .iter()
        .map(|(below, label, crc, db)| {
            json!({"path": path_on(base, below), "label": label, "core_path": "DETECT",
                "core_name": "DETECT", "crc32": crc, "db_name": database(db)})
        })
        .collect();
    let list = json!({"version": "1.5", "default_core_path": "", "default_core_name": "",
        "base_content_directory": base, "label_display_mode": 0, "right_thumbnail_mode": 0,
        "left_thumbnail_mode": 0, "thumbnail_match_mode": 0, "sort_mode": 0, "items": items});
    serde_json::to_vec_pretty(&list).unwrap()
}

/// Six lines per game, then the playlist's settings, with Windows line ends.
fn old_list(base: &str, games: &[Line]) -> Vec<u8> {
    let mut text = String::new();
    for (below, label, crc, db) in games {
        let path = path_on(base, below);
        let db = database(db);
        for line in [path.as_str(), label, "DETECT", "DETECT", crc, &db] {
            text.push_str(&format!("{line}\r\n"));
        }
    }
    text.push_str("default_core_path = \"\"\r\nlabel_display_mode = \"0\"\r\n");
    text.into_bytes()
}

/// Packed as RetroArch does with `playlist_compression`, in chunks of 64 bytes.
fn rzip(bytes: &[u8]) -> Vec<u8> {
    let mut packed = b"#RZIPv\x01#".to_vec();
    packed.extend(64u32.to_le_bytes());
    packed.extend((bytes.len() as u64).to_le_bytes());
    for chunk in bytes.chunks(64) {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
        encoder.write_all(chunk).unwrap();
        let data = encoder.finish().unwrap();
        packed.extend((data.len() as u32).to_le_bytes());
        packed.extend(data);
    }
    packed
}

type Format = fn(&str, &[Line]) -> Vec<u8>;

fn write_lists(dir: &TempDir, base: &str, format: Format) {
    let playlists = dir.path().join("RetroArch/playlists");
    for db in [SNES, PSX] {
        let games: Vec<Line> = GAMES.iter().copied().filter(|game| game.3 == db).collect();
        write(&playlists, &format!("{db}.lpl"), &format(base, &games));
    }
    write(&playlists, "builtin/content_favorites.lpl", &format(base, &GAMES[..1]));
}

fn found(dir: &TempDir) -> Found {
    let found = detect(&dir.path().join("RetroArch")).remove(0);
    assert_eq!((found.product.as_str(), found.can_read), ("retroarch", true));
    found
}

/// The one question, and the library after its suggestion is taken as the answer.
fn answered(dir: &TempDir, configured: &str) -> SourceLibrary {
    let mut found = found(dir);
    let Err(ReadError::FolderMissing { holds, configured: asked, suggestion }) = read(&found)
    else {
        panic!("no question")
    };
    assert_eq!((holds, asked.as_str()), ("games", configured));
    assert_eq!(suggestion.as_deref(), Some(dir.path().join("Games").as_path()));
    found.moved.insert(asked, suggestion.unwrap());
    read(&found).unwrap()
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    library.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no entry {key}"))
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    let mut keys: Vec<&str> = library.entries.iter().map(|e| e.key.as_str()).collect();
    keys.sort();
    keys
}

fn consoles(library: &SourceLibrary) -> Vec<(&str, Option<&str>)> {
    library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect()
}

fn field<'a>(library: &'a SourceLibrary, key: &str, field: Field) -> Option<&'a str> {
    entry(library, key).fields.get(&field).map(String::as_str)
}

/// Three games of two systems. The first is a favourite with a cover found by its short name,
/// the second is in an archive and has a checksum, and the third is a playlist of discs.
fn assert_card_fixture(library: &SourceLibrary, dir: &TempDir) {
    let star = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(keys(library), ["psx/Moon Rail.m3u", star, "snes/pack.zip"]);
    assert_eq!(consoles(library), [("psx", Some("psx")), ("snes", Some("snes"))]);
    assert_eq!(library.systems[1].path, dir.path().join("Games/snes"));

    assert_eq!(field(library, star, Field::Title), Some("Star Otter & Friends (USA)"));
    assert_eq!(field(library, star, Field::Favorite), Some("true"));
    let cover = format!("RetroArch/thumbnails/{SNES}/Named_Boxarts/Star Otter _ Friends.png");
    let media = &entry(library, star).media;
    let media: Vec<_> = media.iter().map(|m| (m.kind, m.path.clone(), m.guessed)).collect();
    assert_eq!(media, [(MediaType::Cover, dir.path().join(cover), false)]);
    assert_eq!(entry(library, star).extra, []);

    let lamp = entry(library, "snes/pack.zip");
    assert_eq!(lamp.path, dir.path().join("Games/snes/pack.zip"));
    assert_eq!(field(library, "snes/pack.zip", Field::Title), Some("Lamp Quest"));
    assert_eq!(field(library, "snes/pack.zip", Field::Favorite), None);
    assert_eq!(lamp.extra, [("crc32".to_string(), "1A2B3C4D".to_string())]);

    let moon = entry(library, "psx/Moon Rail.m3u");
    assert_eq!(moon.path, dir.path().join("Games/psx/Moon Rail.m3u"));
    assert_eq!(library.unfiled, []);
    assert_eq!(library.lists.len(), 3);
}

#[test]
fn the_card_fixture_in_the_format_of_version_1_5() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    assert_card_fixture(&answered(&dir, r"C:\Games"), &dir);
}

#[test]
fn the_card_fixture_in_the_old_six_line_format() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", old_list);
    assert_card_fixture(&answered(&dir, r"C:\Games"), &dir);
}

#[test]
fn the_card_fixture_with_an_android_base_path() {
    let dir = setup();
    write_lists(&dir, "/storage/emulated/0/Games", json_list);
    assert_card_fixture(&answered(&dir, "/storage/emulated/0/Games"), &dir);
}

#[test]
fn the_card_fixture_in_compressed_playlists() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", |base, games| rzip(&json_list(base, games)));
    assert_card_fixture(&answered(&dir, r"C:\Games"), &dir);
    write_lists(&dir, r"C:\Games", |base, games| rzip(&old_list(base, games)));
    assert_card_fixture(&answered(&dir, r"C:\Games"), &dir);
}

#[test]
fn a_damaged_or_newer_compressed_playlist_is_a_note_and_the_others_still_count() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    let playlists = dir.path().join("RetroArch/playlists");
    let mut damaged = rzip(&json_list(r"C:\Games", &GAMES[2..]));
    damaged.truncate(damaged.len() - 3);
    write(&playlists, &format!("{PSX}.lpl"), &damaged);
    write(&playlists, "Zstd.lpl", b"#RZIPv\x02#\x00\x00\x02\x00\x10\x00\x00\x00\x00\x00\x00\x00");
    let library = answered(&dir, r"C:\Games");
    assert_eq!(keys(&library), ["snes/Star Otter & Friends (USA).sfc", "snes/pack.zip"]);
    let broken = library.notes.iter().filter(|n| n.code == "broken-list");
    assert_eq!(
        broken.map(|n| n.text.as_str()).collect::<Vec<_>>(),
        [
            "the compressed playlist is damaged",
            "the playlist is compressed in a newer way (version 2)"
        ]
    );
}

#[test]
fn three_playlists_from_windows_need_one_answer() {
    let dir = tempfile::tempdir().unwrap();
    let mut files = vec![("RetroArch/retroarch.cfg".to_string(), Vec::new())];
    let gba = "Nintendo - Game Boy Advance";
    for (folder, db, file) in
        [("snes", SNES, "Star.sfc"), ("psx", PSX, "Moon.chd"), ("gba", gba, "Orbit.gba")]
    {
        files.push((format!("Games/{folder}/{file}"), b"game".to_vec()));
        // No base in these playlists: the folder that their games share is asked for.
        let path = format!(r"D:\Games\{folder}\{file}");
        let item = json!({"path": path, "label": file, "db_name": format!("{db}.lpl")});
        let list = serde_json::to_vec(&json!({"version": "1.5", "items": [item]})).unwrap();
        files.push((format!("RetroArch/playlists/{db}.lpl"), list));
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect();
    tree(dir.path(), &files);
    let library = answered(&dir, r"D:\Games");
    assert_eq!(keys(&library), ["gba/Orbit.gba", "psx/Moon.chd", "snes/Star.sfc"]);
}

#[test]
fn an_answer_for_one_console_folder_also_moves_the_folders_beside_it() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    let mut found = found(&dir);
    found.moved.insert(r"C:\Games\snes".into(), dir.path().join("Games/snes"));
    assert_card_fixture(&read(&found).unwrap(), &dir);
}

#[test]
fn a_wrong_answer_isnt_asked_again_and_its_games_are_notes() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    let mut found = found(&dir);
    found.moved.insert(r"C:\Games".into(), dir.path().join("RetroArch"));
    let library = read(&found).unwrap();
    assert_eq!((library.entries.len(), library.unfiled.len()), (0, 0));
    let notes = library.notes.iter().filter(|n| n.code == "entry-without-file");
    assert_eq!(notes.count(), 4, "three games and one favourite");
}

#[test]
fn a_game_in_a_playlist_and_the_favourites_is_one_game_whatever_the_case_on_windows() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    let upper = [(r"SNES/STAR OTTER & FRIENDS (USA).SFC", "Star", "DETECT", "")];
    let favourites = json_list(r"c:\games", &upper);
    write(dir.path(), "RetroArch/playlists/builtin/content_favorites.lpl", &favourites);
    let mut found = found(&dir);
    found.moved.insert(r"C:\Games".into(), dir.path().join("Games"));
    let library = read(&found).unwrap();
    assert_eq!(library.entries.len(), 3);
    let star = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(field(&library, star, Field::Favorite), Some("true"));
    assert_eq!(field(&library, star, Field::Title), Some("Star Otter & Friends (USA)"));
}

/// Paths of this computer need no answer.
fn local(dir: &TempDir, games: &[Line]) -> Vec<u8> {
    json_list(&dir.path().join("Games").to_string_lossy(), games)
}

fn write_list(dir: &TempDir, name: &str, list: &[u8]) {
    write(&dir.path().join("RetroArch/playlists"), name, list);
}

#[test]
fn history_brings_games_of_playlist_folders_and_a_favourite_without_database_its_folder() {
    let dir = setup();
    write(dir.path(), "Games/snes/Tide.sfc", b"tide");
    write(dir.path(), "Downloads/Far.sfc", b"far");
    let mut snes: Value = serde_json::from_slice(&local(&dir, &GAMES[..1])).unwrap();
    // A bare file name has no folder to ask about.
    snes["items"].as_array_mut().unwrap().push(json!({"path": "Loose.sfc"}));
    write_list(&dir, &format!("{SNES}.lpl"), &serde_json::to_vec(&snes).unwrap());
    let far = dir.path().join("Downloads/Far.sfc").to_string_lossy().into_owned();
    let mut history: Value =
        serde_json::from_slice(&local(&dir, &[("snes/Tide.sfc", "Tide", "", "")])).unwrap();
    history["items"].as_array_mut().unwrap().push(json!({"path": far, "label": "Far"}));
    history["items"].as_array_mut().unwrap().push(json!({"path": r"E:\Old\Gone.sfc"}));
    write_list(&dir, "builtin/content_history.lpl", &serde_json::to_vec(&history).unwrap());
    let favourite = local(&dir, &[("psx/Moon Rail.m3u", "Moon Rail", "", "")]);
    write_list(&dir, "builtin/content_favorites.lpl", &favourite);
    write(dir.path(), "RetroArch/thumbnails/psx/Named_Snaps/Moon Rail.png", b"png");
    let library = read(&found(&dir)).unwrap();
    let star = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(keys(&library), ["psx/Moon Rail.m3u", star, "snes/Tide.sfc"]);
    assert_eq!(consoles(&library), [("psx", Some("psx")), ("snes", Some("snes"))]);
    assert_eq!(field(&library, "psx/Moon Rail.m3u", Field::Favorite), Some("true"));
    let snap = dir.path().join("RetroArch/thumbnails/psx/Named_Snaps/Moon Rail.png");
    assert_eq!(entry(&library, "psx/Moon Rail.m3u").media[0].path, snap);
    let away = library.notes.iter().filter(|n| n.code == "history-elsewhere");
    assert_eq!(away.map(|n| n.path.clone().unwrap()).collect::<Vec<_>>(), [dir.path().join(&far)]);
    let gone = library.notes.iter().filter(|n| n.code == "entry-without-file");
    assert_eq!(gone.count(), 2, "nothing is asked");
}

#[test]
fn a_hash_in_a_folder_name_is_no_archive() {
    let dir = setup();
    write(dir.path(), "Games/snes/#1 Hits/Lamp.sfc", b"lamp");
    write(dir.path(), "Games/snes/Hits.7z", b"7z");
    let games =
        [("snes/#1 Hits/Lamp.sfc", "Lamp", "", SNES), ("snes/Hits.7z#Tide.sfc", "Tide", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let library = read(&found(&dir)).unwrap();
    assert_eq!(keys(&library), ["snes/#1 Hits/Lamp.sfc", "snes/Hits.7z"]);
    assert_eq!(library.systems.len(), 1, "a folder in one of the same console belongs to it");
}

#[test]
fn two_games_of_one_archive_are_one_game_and_a_note() {
    let dir = setup();
    let games = [GAMES[1], ("snes/pack.zip#Tide.sfc", "Tide", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let library = read(&found(&dir)).unwrap();
    assert_eq!(keys(&library), ["snes/pack.zip"]);
    assert!(library.notes.iter().any(|n| n.code == "archive-with-several-games"));
}

#[test]
fn thumbnails_are_found_by_file_name_then_label_then_short_label() {
    let dir = setup();
    let games = [("snes/Star Otter & Friends (USA).sfc", "Star: Otter (Rev 1)", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let folder = dir.path().join(format!("RetroArch/thumbnails/{SNES}"));
    for file in [
        "Named_Boxarts/Star_ Otter (Rev 1).png",
        "Named_Boxarts/Star_ Otter.png",
        "Named_Snaps/Star Otter _ Friends (USA).jpg",
        "Named_Snaps/Star_ Otter (Rev 1).png",
        "Named_Titles/Star_ Otter.png",
        "Named_Logos/Star_ Otter.webp",
    ] {
        write(&folder, file, b"picture");
    }
    let library = read(&found(&dir)).unwrap();
    let media: Vec<_> = library.entries[0].media.iter().map(|m| (m.kind, m.path.clone())).collect();
    assert_eq!(
        media,
        [
            (MediaType::Cover, folder.join("Named_Boxarts/Star_ Otter (Rev 1).png")),
            (MediaType::Screenshot, folder.join("Named_Snaps/Star Otter _ Friends (USA).jpg")),
            (MediaType::TitleScreen, folder.join("Named_Titles/Star_ Otter.png")),
        ]
    );
}

#[test]
fn play_time_adds_up_the_logs_of_every_core_and_a_shared_name_counts_only_its_own_core() {
    let dir = setup();
    write(dir.path(), "Games/sfc/Star Otter & Friends (USA).sfc", b"other star");
    let games = [GAMES[0], GAMES[2], ("sfc/Star Otter & Friends (USA).sfc", "Star", "", SNES)];
    let mut list: Value = serde_json::from_slice(&local(&dir, &games)).unwrap();
    list["items"][0]["core_name"] = json!("Nintendo - SNES / SFC (Snes9x - Current)");
    list["items"][2]["core_name"] = json!("Nintendo - SNES / SFC (bsnes)");
    write_list(&dir, &format!("{SNES}.lpl"), &serde_json::to_vec(&list).unwrap());
    let log = |runtime: &str, last: &str, count: &str| {
        let log = json!({"version": "1.0", "runtime": runtime, "last_played": last,
            "play_count": count});
        serde_json::to_vec(&log).unwrap()
    };
    let logs = dir.path().join("RetroArch/playlists/logs");
    let star = "Star Otter & Friends (USA).lrtl";
    write(&logs, &format!("Snes9x/{star}"), &log("1:02:03", "2024-05-06 07:08:09", "3"));
    write(&logs, &format!("bsnes/{star}"), &log("0:00:10", "2025-01-01 00:00:00", "1"));
    write(&logs, "Beetle PSX HW/Moon Rail.lrtl", &log("0:30:00", "2023-01-01 10:00:00", "2"));
    write(&logs, "Moon Rail.lrtl", &log("0:00:30", "0000-00-00 00:00:00", ""));
    let library = read(&found(&dir)).unwrap();
    let played = |key: &str| {
        [Field::PlayTime, Field::PlayCount, Field::LastPlayed]
            .map(|f| field(&library, key, f).unwrap_or_default().to_string())
    };
    let snes = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(played(snes), ["3723", "3", "2024-05-06T07:08:09"]);
    assert_eq!(played("sfc/Star Otter & Friends (USA).sfc"), ["10", "1", "2025-01-01T00:00:00"]);
    assert_eq!(played("psx/Moon Rail.m3u"), ["1830", "2", "2023-01-01T10:00:00"]);
}

#[test]
fn a_playlist_that_isnt_named_after_a_console_is_a_collection() {
    let dir = setup();
    let games = [GAMES[0], ("snes/Gone.sfc", "Gone", "", SNES), GAMES[2]];
    write_list(&dir, "Evenings.lpl", &local(&dir, &games));
    let library = read(&found(&dir)).unwrap();
    assert_eq!(library.collections.len(), 1);
    let evenings = &library.collections[0];
    assert_eq!(evenings.name, "Evenings");
    let star = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(evenings.entries, [star, "snes/Gone.sfc", "psx/Moon Rail.m3u"]);
    assert_eq!(
        library.unfiled[0].key, "snes/Gone.sfc",
        "its folder is here, so it can bring details"
    );
}

#[test]
fn folders_moved_in_the_settings_are_followed_and_logins_never_leave() {
    let dir = setup();
    let cfg = "playlist_directory = \":\\lists\"\nthumbnails_directory = \"~/pictures\"\n\
               cheevos_password = \"secret\"\nruntime_log_directory = \"/nowhere/logs\"\n";
    write(dir.path(), "RetroArch/retroarch.cfg", cfg.as_bytes());
    write(dir.path(), "RetroArch/lists/Mine.lpl", &local(&dir, &GAMES[..1]));
    // `~` is the home folder, which is the root of the installs that use it.
    let cover = format!("RetroArch/pictures/{SNES}/Named_Boxarts/Star Otter _ Friends.png");
    write(dir.path(), &cover, b"png");
    let root = dir.path().join("RetroArch");
    let found = Found { product: "retroarch".into(), root, ..Found::default() };
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["snes/Star Otter & Friends (USA).sfc"]);
    assert_eq!(library.entries[0].media[0].path, dir.path().join(cover));
    let elsewhere: Vec<_> = library.notes.iter().filter(|n| n.code == "folder-elsewhere").collect();
    assert_eq!(elsewhere.len(), 1, "the logs: {elsewhere:?}");
    assert!(!format!("{library:?}").contains("secret"));
}
