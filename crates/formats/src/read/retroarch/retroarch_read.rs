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

/// The folder that is asked for, what is suggested, and how many games are in it.
fn question(found: &Found) -> (String, Option<PathBuf>, usize) {
    match read(found) {
        Err(ReadError::FolderMissing { holds: "games", configured, suggestion, games }) => {
            (configured, suggestion, games.expect("the others can come in without them"))
        }
        other => panic!("no question: {other:?}"),
    }
}

/// The one question, and the library after its suggestion is taken as the answer.
fn answered(dir: &TempDir, configured: &str, count: usize) -> SourceLibrary {
    let mut found = found(dir);
    let (asked, suggestion, games) = question(&found);
    assert_eq!((asked.as_str(), games), (configured, count));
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
    assert_card_fixture(&answered(&dir, r"C:\Games", 3), &dir);
}

#[test]
fn the_card_fixture_in_the_old_six_line_format() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", old_list);
    assert_card_fixture(&answered(&dir, r"C:\Games", 3), &dir);
}

#[test]
fn the_card_fixture_with_an_android_base_path() {
    let dir = setup();
    write_lists(&dir, "/storage/emulated/0/Games", json_list);
    assert_card_fixture(&answered(&dir, "/storage/emulated/0/Games", 3), &dir);
}

#[test]
fn the_card_fixture_in_compressed_playlists() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", |base, games| rzip(&json_list(base, games)));
    assert_card_fixture(&answered(&dir, r"C:\Games", 3), &dir);
    write_lists(&dir, r"C:\Games", |base, games| rzip(&old_list(base, games)));
    assert_card_fixture(&answered(&dir, r"C:\Games", 3), &dir);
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
    let library = answered(&dir, r"C:\Games", 2);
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
    let library = answered(&dir, r"D:\Games", 3);
    assert_eq!(keys(&library), ["gba/Orbit.gba", "psx/Moon.chd", "snes/Star.sfc"]);
}

#[test]
fn an_answer_for_one_console_folder_is_only_a_suggestion_for_the_folders_beside_it() {
    let dir = setup();
    // The bases differ, so each playlist has a folder of its own.
    let snes = json_list(r"C:\Games\snes", &[("Star Otter & Friends (USA).sfc", "", "", SNES)]);
    let psx = json_list(r"C:\Games\psx", &[("Moon Rail.m3u", "", "", PSX)]);
    write_list(&dir, &format!("{SNES}.lpl"), &snes);
    write_list(&dir, &format!("{PSX}.lpl"), &psx);
    let mut found = found(&dir);
    // Kept far away, where nothing lies near the library.
    let far = tempfile::tempdir().unwrap();
    write(far.path(), "Games/snes/Star Otter & Friends (USA).sfc", b"star");
    write(far.path(), "Games/psx/Other.chd", b"other");
    found.moved.insert(r"C:\Games\snes".into(), far.path().join("Games/snes"));
    std::fs::remove_dir_all(dir.path().join("Games")).unwrap();
    let suggested = Some(far.path().join("Games/psx"));
    assert_eq!(question(&found), (r"C:\Games\psx".into(), suggested, 1));
    // They are somewhere else, and that can still be said.
    write(far.path(), "Discs/Moon Rail.m3u", b"");
    found.moved.insert(r"C:\Games\psx".into(), far.path().join("Discs"));
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["Discs/Moon Rail.m3u", "snes/Star Otter & Friends (USA).sfc"]);
}

#[test]
fn no_folder_is_suggested_when_only_the_file_name_fits() {
    let dir = setup();
    write_lists(&dir, r"C:\Games", json_list);
    // The games lie in one folder here, so none stands for `C:\Games`.
    std::fs::remove_dir_all(dir.path().join("Games")).unwrap();
    write(dir.path(), "Star Otter & Friends (USA).sfc", b"star");
    write(dir.path(), "Moon Rail.m3u", b"");
    assert_eq!(question(&found(&dir)), (r"C:\Games".into(), None, 3));
}

#[test]
fn games_of_a_drive_that_is_gone_can_be_left_out_and_the_others_come_in() {
    let dir = setup();
    let both = |name: &str, here: &str, gone: [&str; 2]| {
        let mut list: Value = serde_json::from_slice(&local(&dir, &[(here, "", "", "")])).unwrap();
        let items = list["items"].as_array_mut().unwrap();
        items.extend(gone.map(|file| json!({"path": format!(r"E:\Old\{file}")})));
        list.as_object_mut().unwrap().remove("base_content_directory");
        write_list(&dir, name, &serde_json::to_vec(&list).unwrap());
    };
    both(&format!("{PSX}.lpl"), "psx/Moon Rail.m3u", [r"psx\A.chd", r"psx\B.chd"]);
    both(&format!("{SNES}.lpl"), "snes/pack.zip", [r"snes\C.sfc", r"snes\D.sfc"]);
    let mut found = here(&dir);
    assert_eq!(question(&found), (r"E:\Old".into(), None, 4));
    found.moved.insert(r"E:\Old".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["psx/Moon Rail.m3u", "snes/pack.zip"]);
    assert_eq!(library.unfiled, []);
    let gone =
        [r"E:\Old\psx\A.chd", r"E:\Old\psx\B.chd", r"E:\Old\snes\C.sfc", r"E:\Old\snes\D.sfc"];
    assert_eq!(noted(&library, "game-left-out"), gone.map(PathBuf::from));
}

#[test]
fn a_folder_of_games_outside_the_chosen_one_is_asked_for_before_it_is_read() {
    let dir = setup();
    write_list(&dir, &format!("{PSX}.lpl"), &local(&dir, &GAMES[2..]));
    let games = dir.path().join("Games");
    let asked = (games.to_string_lossy().into_owned(), Some(games.clone()), 1);
    assert_eq!(question(&found(&dir)), asked);
    assert_eq!(keys(&read(&here(&dir)).unwrap()), ["psx/Moon Rail.m3u"]);
    // The same games inside the library need no answer.
    write(dir.path(), "RetroArch/roms/psx/Moon Rail.m3u", b"");
    let inside = json_list(&dir.path().join("RetroArch/roms").to_string_lossy(), &GAMES[2..]);
    write_list(&dir, &format!("{PSX}.lpl"), &inside);
    assert_eq!(keys(&read(&found(&dir)).unwrap()), ["psx/Moon Rail.m3u"]);
}

#[test]
fn a_path_that_climbs_out_of_the_library_is_a_note() {
    let dir = setup();
    let climbing =
        json_list(&dir.path().join("RetroArch/roms/../../Games").to_string_lossy(), &GAMES[2..]);
    write(dir.path(), "RetroArch/roms/Orbit.gba", b"");
    write_list(&dir, &format!("{PSX}.lpl"), &climbing);
    let library = read(&found(&dir)).unwrap();
    assert_eq!((library.entries.len(), library.systems.len()), (0, 0));
    assert_eq!(library.notes.len(), 1);
}

#[test]
fn each_drive_of_an_android_device_is_asked_for_by_itself() {
    let dir = setup();
    let games =
        [("/storage/emulated/0/ROMs/psx/A.chd", PSX), ("/storage/1A2B-3C4D/snes/B.sfc", SNES)];
    for (path, db) in games {
        let list = json!({"items": [{"path": path}]});
        write_list(&dir, &format!("{db}.lpl"), &serde_json::to_vec(&list).unwrap());
    }
    let mut found = found(&dir);
    assert_eq!(question(&found).0, "/storage/1A2B-3C4D/snes");
    found.moved.insert("/storage/1A2B-3C4D/snes".into(), PathBuf::new());
    assert_eq!(question(&found).0, "/storage/emulated/0/ROMs/psx");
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

/// The setup, with the yes to its games, which lie outside the RetroArch folder.
fn here(dir: &TempDir) -> Found {
    let games = dir.path().join("Games");
    let moved = [(games.to_string_lossy().into_owned(), games)].into();
    Found { moved, ..found(dir) }
}

fn noted(library: &SourceLibrary, code: &str) -> Vec<PathBuf> {
    let notes = library.notes.iter().filter(|note| note.code == code);
    notes.map(|note| note.path.clone().unwrap()).collect()
}

/// Paths of this computer.
fn local(dir: &TempDir, games: &[Line]) -> Vec<u8> {
    json_list(&dir.path().join("Games").to_string_lossy(), games)
}

fn write_list(dir: &TempDir, name: &str, list: &[u8]) {
    write(&dir.path().join("RetroArch/playlists"), name, list);
}

#[test]
fn favourites_history_and_collections_bring_only_games_of_the_folders_of_system_playlists() {
    let dir = setup();
    for file in ["Tide.sfc", "Reef.sfc", "Hacks/Foam.sfc"] {
        write(dir.path(), &format!("Games/snes/{file}"), b"game");
    }
    for file in ["Far.sfc", "Fond.sfc", "Mine.sfc", "Letter.txt"] {
        write(dir.path(), &format!("Games/Downloads/{file}"), b"file");
    }
    let mut snes: Value = serde_json::from_slice(&local(&dir, &GAMES[..1])).unwrap();
    // A bare file name has no folder to ask about.
    snes["items"].as_array_mut().unwrap().push(json!({"path": "Loose.sfc"}));
    write_list(&dir, &format!("{SNES}.lpl"), &serde_json::to_vec(&snes).unwrap());
    let mut history: Value = serde_json::from_slice(&local(
        &dir,
        &[("snes/Tide.sfc", "Tide", "", ""), ("Downloads/Far.sfc", "Far", "", "")],
    ))
    .unwrap();
    history["items"].as_array_mut().unwrap().push(json!({"path": r"E:\Old\Gone.sfc"}));
    write_list(&dir, "builtin/content_history.lpl", &serde_json::to_vec(&history).unwrap());
    let favourites = [("snes/Reef.sfc", "Reef", "", ""), ("Downloads/Fond.sfc", "Fond", "", SNES)];
    write_list(&dir, "builtin/content_favorites.lpl", &local(&dir, &favourites));
    let mine =
        [("snes/Hacks/Foam.sfc", "Foam", "", SNES), ("Downloads/Mine.sfc", "Mine", "", SNES)];
    write_list(&dir, "Mine.lpl", &local(&dir, &mine));

    let library = read(&here(&dir)).unwrap();
    let star = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(keys(&library), ["snes/Hacks/Foam.sfc", "snes/Reef.sfc", star, "snes/Tide.sfc"]);
    assert_eq!(consoles(&library), [("snes", Some("snes"))], "Downloads is no folder to read");
    assert_eq!(field(&library, "snes/Reef.sfc", Field::Favorite), Some("true"));
    let downloads = dir.path().join("Games/Downloads");
    let far = ["Far.sfc", "Fond.sfc", "Mine.sfc"].map(|name| downloads.join(name));
    assert_eq!(noted(&library, "game-elsewhere"), far);
    let gone = noted(&library, "entry-without-file");
    assert_eq!(gone, ["Loose.sfc", r"E:\Old\Gone.sfc"].map(PathBuf::from), "nothing is asked");
}

#[test]
fn a_scanned_playlist_with_a_name_of_ones_own_brings_its_folder() {
    let dir = setup();
    write(dir.path(), "Games/patched/Foam.sfc", b"foam");
    // RetroArch's scan writes the name of the playlist as the database.
    let games = [("patched/Foam.sfc", "Foam", "", "Patched Games")];
    write_list(&dir, "Patched Games.lpl", &local(&dir, &games));
    let library = read(&here(&dir)).unwrap();
    assert_eq!(consoles(&library), [("patched", None)]);
    assert_eq!(library.collections[0].entries, ["patched/Foam.sfc"]);
}

#[test]
fn a_game_without_a_known_database_doesnt_hide_the_console_of_its_folder() {
    let dir = setup();
    write(dir.path(), "Games/cartridges/Tide.sfc", b"tide");
    write(dir.path(), "Games/cartridges/Reef.sfc", b"reef");
    let games = [("cartridges/Tide.sfc", "Tide", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let history = local(&dir, &[("cartridges/Reef.sfc", "Reef", "", "")]);
    write_list(&dir, "builtin/content_history.lpl", &history);
    let library = read(&here(&dir)).unwrap();
    assert_eq!(library.entries.len(), 2);
    assert_eq!(consoles(&library), [("cartridges", Some("snes"))]);
}

#[test]
fn games_of_the_same_name_in_two_folders_of_the_same_name_stay_apart() {
    let dir = setup();
    write(dir.path(), "Games/old/snes/Tide.sfc", b"tide");
    write(dir.path(), "Games/new/snes/Tide.sfc", b"other");
    let games = [("old/snes/Tide.sfc", "", "", SNES), ("new/snes/Tide.sfc", "", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let library = read(&here(&dir)).unwrap();
    assert_eq!(keys(&library), ["snes (new)/Tide.sfc", "snes (old)/Tide.sfc"]);
}

#[test]
fn a_hash_in_a_folder_name_is_no_archive() {
    let dir = setup();
    write(dir.path(), "Games/snes/#1 Hits/Lamp.sfc", b"lamp");
    write(dir.path(), "Games/snes/Hits.7z", b"7z");
    let games =
        [("snes/#1 Hits/Lamp.sfc", "Lamp", "", SNES), ("snes/Hits.7z#Tide.sfc", "Tide", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let library = read(&here(&dir)).unwrap();
    assert_eq!(keys(&library), ["snes/#1 Hits/Lamp.sfc", "snes/Hits.7z"]);
    assert_eq!(library.systems.len(), 1, "a folder in one of the same console belongs to it");
}

#[test]
fn two_games_of_one_archive_are_one_game_and_a_note() {
    let dir = setup();
    let games = [GAMES[1], ("snes/pack.zip#Tide.sfc", "Tide", "", SNES)];
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &games));
    let library = read(&here(&dir)).unwrap();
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
        "Named_Titles/STAR_ OTTER.PNG",
        "Named_Logos/Star Otter _ Friends (USA).webp",
        "Named_Logos/Star_ Otter.jpg",
    ] {
        write(&folder, file, b"picture");
    }
    let library = read(&here(&dir)).unwrap();
    let media: Vec<_> = library.entries[0].media.iter().map(|m| (m.kind, m.path.clone())).collect();
    assert_eq!(
        media,
        [
            (MediaType::Cover, folder.join("Named_Boxarts/Star_ Otter (Rev 1).png")),
            // RetroArch doesn't look at a JPEG by default.
            (MediaType::Screenshot, folder.join("Named_Snaps/Star_ Otter (Rev 1).png")),
            (MediaType::TitleScreen, folder.join("Named_Titles/STAR_ OTTER.PNG")),
            (MediaType::Logo, folder.join("Named_Logos/Star_ Otter.jpg")),
        ]
    );
}

#[test]
fn play_time_is_in_the_log_for_all_cores_or_adds_up_and_a_shared_name_counts_only_its_own_core() {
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
    // With both settings on, RetroArch writes each session to a core's log and to the one for all
    // (`runloop_runtime_log_deinit`): 30 minutes with one core and 10 with another are 40.
    write(&logs, "Beetle PSX HW/Moon Rail.lrtl", &log("0:30:00", "2023-01-01 10:00:00", "2"));
    write(&logs, "SwanStation/Moon Rail.lrtl", &log("0:10:00", "2023-02-01 10:00:00", "1"));
    write(&logs, "Moon Rail.lrtl", &log("0:40:00", "2023-02-01 10:00:00", "3"));
    let library = read(&here(&dir)).unwrap();
    let played = |key: &str| {
        [Field::PlayTime, Field::PlayCount, Field::LastPlayed]
            .map(|f| field(&library, key, f).unwrap_or_default().to_string())
    };
    let snes = "snes/Star Otter & Friends (USA).sfc";
    assert_eq!(played(snes), ["3723", "3", "2024-05-06T07:08:09"]);
    assert_eq!(played("sfc/Star Otter & Friends (USA).sfc"), ["10", "1", "2025-01-01T00:00:00"]);
    let both = ["2400", "3", "2023-02-01T10:00:00"];
    assert_eq!(played("psx/Moon Rail.m3u"), both);

    // Without the log for all cores, or with a broken one, the others say the same.
    write(&logs, "Moon Rail.lrtl", b"{");
    let library = read(&here(&dir)).unwrap();
    assert_eq!(field(&library, "psx/Moon Rail.m3u", Field::PlayTime), Some(both[0]));
    assert_eq!(field(&library, "psx/Moon Rail.m3u", Field::PlayCount), Some(both[1]));

    // The log for all cores doesn't say which of the two stars was played.
    std::fs::remove_dir_all(logs.join("Snes9x")).unwrap();
    std::fs::remove_dir_all(logs.join("bsnes")).unwrap();
    write(&logs, star, &log("1:02:13", "2025-01-01 00:00:00", "4"));
    let library = read(&here(&dir)).unwrap();
    assert_eq!(field(&library, snes, Field::PlayTime), None);
    assert_eq!(noted(&library, "play-time-shared"), [logs.join(star), logs.join(star)]);
}

#[test]
fn a_playlist_that_isnt_named_after_a_console_is_a_collection() {
    let dir = setup();
    let games = [GAMES[0], ("snes/Gone.sfc", "Gone", "", SNES), GAMES[2]];
    write_list(&dir, "Evenings.lpl", &local(&dir, &games));
    write_list(&dir, &format!("{SNES}.lpl"), &local(&dir, &GAMES[..1]));
    write_list(&dir, &format!("{PSX}.lpl"), &local(&dir, &GAMES[2..]));
    let library = read(&here(&dir)).unwrap();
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
    write(dir.path(), &format!("RetroArch/lists/{SNES}.lpl"), &local(&dir, &GAMES[..1]));
    // `~` is the home folder, which is the root of the installs that use it.
    let cover = format!("RetroArch/pictures/{SNES}/Named_Boxarts/Star Otter _ Friends.png");
    write(dir.path(), &cover, b"png");
    let root = dir.path().join("RetroArch");
    let games = dir.path().join("Games");
    let moved = [(games.to_string_lossy().into_owned(), games)].into();
    let chosen = root.clone();
    let found = Found { product: "retroarch".into(), root, chosen, moved, ..Found::default() };
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["snes/Star Otter & Friends (USA).sfc"]);
    assert_eq!(library.entries[0].media[0].path, dir.path().join(cover));
    let elsewhere: Vec<_> = library.notes.iter().filter(|n| n.code == "folder-elsewhere").collect();
    assert_eq!(elsewhere.len(), 1, "the logs: {elsewhere:?}");
    assert!(!format!("{library:?}").contains("secret"));
}

#[test]
fn folders_that_the_settings_name_outside_the_library_arent_read() {
    let dir = setup();
    // The install in use, whose backup is what the person chose.
    let live = dir.path().join("live");
    write(&live, &format!("playlists/{SNES}.lpl"), &local(&dir, &GAMES[..2]));
    write(&live, "system/bios.bin", b"bios");
    write(&live, &format!("thumbnails/{PSX}/Named_Boxarts/Moon Rail.png"), b"png");
    let mut cfg = String::new();
    for (key, folder) in [
        ("playlist_directory", "playlists"),
        ("thumbnails_directory", "thumbnails"),
        ("system_directory", "system"),
    ] {
        cfg.push_str(&format!("{key} = \"{}\"\n", live.join(folder).display()));
    }
    cfg.push_str("runtime_log_directory = \":\\..\\live\"\n");
    write(dir.path(), "RetroArch/retroarch.cfg", cfg.as_bytes());
    write_list(&dir, &format!("{PSX}.lpl"), &local(&dir, &GAMES[2..]));
    let library = read(&here(&dir)).unwrap();
    assert_eq!(keys(&library), ["psx/Moon Rail.m3u"]);
    assert_eq!(library.entries[0].media, []);
    assert_eq!(library.system_paths, Vec::<PathBuf>::new());
    assert_eq!(noted(&library, "folder-elsewhere").len(), 4);
    assert!(!library.lists.iter().any(|list| list.starts_with(&live)));
}

#[test]
fn a_copy_of_a_home_folder_is_read_by_itself_although_its_settings_name_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("copy");
    let cfg = "playlist_directory = \"/home/ada/.config/retroarch/lists\"\n\
               thumbnails_directory = \"/home/ada/.config/retroarch/thumbnails\"\n";
    write(&home, ".config/retroarch/retroarch.cfg", cfg.as_bytes());
    write(&home, "ROMs/psx/Moon Rail.m3u", b"");
    let list = json_list("~/ROMs", &GAMES[2..]);
    write(&home, &format!(".config/retroarch/lists/{PSX}.lpl"), &list);
    let chosen = home.clone();
    let found = Found { product: "retroarch".into(), root: home, chosen, ..Found::default() };
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["psx/Moon Rail.m3u"], "`~` is the home folder that was copied");
    assert_eq!(library.notes, []);
}

#[test]
fn macos_keeps_the_settings_in_application_support() {
    let dir = tempfile::tempdir().unwrap();
    let support = "Library/Application Support/RetroArch";
    let cfg = b"playlist_directory = \"~/Documents/RetroArch/lists\"\n";
    write(dir.path(), &format!("{support}/config/retroarch.cfg"), cfg);
    write(dir.path(), "Documents/RetroArch/playlists/.keep", b"");
    write(dir.path(), "ROMs/psx/Moon Rail.m3u", b"");
    let list = json_list(&dir.path().join("ROMs").to_string_lossy(), &GAMES[2..]);
    write(dir.path(), &format!("Documents/RetroArch/lists/{PSX}.lpl"), &list);
    let found = detect(dir.path()).remove(0);
    assert_eq!(found.product, "retroarch");
    assert_eq!(keys(&read(&found).unwrap()), ["psx/Moon Rail.m3u"]);
}

#[test]
fn a_drive_of_lakka_is_read_without_a_question() {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["savefiles", "savestates", "remappings", "thumbnails"] {
        write(dir.path(), &format!("{folder}/.keep"), b"");
    }
    write(dir.path(), "roms/snes/Star Otter & Friends (USA).sfc", b"star");
    write(dir.path(), "roms/psx/Moon Rail.m3u", b"");
    // Lakka's own settings, which name everything on `/storage`, and one moved folder.
    let cfg = "playlist_directory = \"/storage/playlists\"\nsystem_directory = \"/tmp/system\"\n\
               thumbnails_directory = \"/storage/pictures\"\n";
    write(dir.path(), ".config/retroarch/retroarch.cfg", cfg.as_bytes());
    for (db, games) in [(SNES, &GAMES[..1]), (PSX, &GAMES[2..])] {
        write(dir.path(), &format!("playlists/{db}.lpl"), &json_list("/storage/roms", games));
    }
    let favourites = json_list("/storage/roms", &GAMES[2..]);
    write(dir.path(), ".config/retroarch/content_favorites.lpl", &favourites);
    let snap = format!("pictures/{PSX}/Named_Snaps/Moon Rail.png");
    write(dir.path(), &snap, b"png");
    write(dir.path(), "system/bios.bin", b"bios");
    let found = detect(dir.path()).remove(0);
    assert_eq!(found.product, "lakka");
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["psx/Moon Rail.m3u", "snes/Star Otter & Friends (USA).sfc"]);
    assert_eq!(field(&library, "psx/Moon Rail.m3u", Field::Favorite), Some("true"));
    assert_eq!(entry(&library, "psx/Moon Rail.m3u").media[0].path, dir.path().join(snap));
    assert_eq!(library.system_paths, [dir.path().join("system")]);

    // Games that aren't on the drive are asked for, because they may lie elsewhere.
    std::fs::remove_dir_all(dir.path().join("roms")).unwrap();
    assert_eq!(question(&found), ("/storage/roms".into(), None, 2));
}

#[test]
fn ludo_has_tab_separated_lists_a_history_and_one_picture_for_each_game() {
    let dir = tempfile::tempdir().unwrap();
    let data = ".local/share/ludo";
    let games = "/home/ada/ROMs";
    for file in ["snes/Star.sfc", "snes/Lamp.sfc", "snes/Tide.sfc", "psx/Moon Rail.m3u"] {
        write(dir.path(), &format!("ROMs/{file}"), b"game");
    }
    write(dir.path(), "Downloads/Far.sfc", b"far");
    // Path, name and CRC32 in hex (`playlists.go`). Go drops a leading zero.
    let snes = format!(
        "{games}/snes/Star.sfc\t\"The \"\"Star\"\" & Otter: 1\"\ta2b3c4d\n\
         {games}/snes/Lamp.sfc\tLamp \"Quest\"\t0\n"
    );
    let psx = format!("{games}/psx/Moon Rail.m3u\tMoon Rail\t0\n");
    write(dir.path(), &format!("{data}/playlists/{SNES}.csv"), snes.as_bytes());
    write(dir.path(), &format!("{data}/playlists/{PSX}.csv"), psx.as_bytes());
    write(dir.path(), &format!("{data}/playlists/Broken.csv"), b"no tabs\n");
    // Path, name, system and core, with commas (`history.go`).
    let history = format!(
        "{games}/snes/Tide.sfc,\"Tide, the\",{SNES},/cores/snes9x_libretro.so\n\
         /home/ada/Downloads/Far.sfc,Far,{SNES},/cores/snes9x_libretro.so\n"
    );
    write(dir.path(), &format!("{data}/history.csv"), history.as_bytes());
    // Ludo keeps `"` in the names of its pictures, which Windows can't.
    let snap = |name: &str| format!("{data}/thumbnails/{SNES}/Named_Snaps/{name}.png");
    write(dir.path(), &snap("Tide, the"), b"png");
    write(dir.path(), &format!("{data}/system/bios.bin"), b"bios");
    let settings = "playlists_dir = \"/home/ada/.local/share/ludo/playlists\"\n";
    write(dir.path(), ".config/ludo/settings.toml", settings.as_bytes());

    let mut found = detect(dir.path()).remove(0);
    assert_eq!((found.product.as_str(), found.can_read), ("ludo", true));
    assert_eq!(question(&found), (games.into(), Some(dir.path().join("ROMs")), 3));
    found.moved.insert(games.into(), dir.path().join("ROMs"));
    let library = read(&found).unwrap();
    assert_eq!(
        keys(&library),
        ["psx/Moon Rail.m3u", "snes/Lamp.sfc", "snes/Star.sfc", "snes/Tide.sfc"]
    );
    assert_eq!(consoles(&library), [("psx", Some("psx")), ("snes", Some("snes"))]);
    let title = |key: &str| field(&library, key, Field::Title).unwrap().to_string();
    assert_eq!(title("snes/Star.sfc"), "The \"Star\" & Otter: 1");
    assert_eq!(title("snes/Lamp.sfc"), "Lamp \"Quest\"");
    assert_eq!(title("snes/Tide.sfc"), "Tide, the");
    let crc = [("crc32".to_string(), "0a2b3c4d".to_string())];
    assert_eq!(entry(&library, "snes/Star.sfc").extra, crc);
    assert_eq!(entry(&library, "snes/Lamp.sfc").extra, []);
    let media = &entry(&library, "snes/Tide.sfc").media;
    let media: Vec<_> = media.iter().map(|m| (m.kind, m.path.clone())).collect();
    assert_eq!(media, [(MediaType::Screenshot, dir.path().join(snap("Tide, the")))]);
    assert_eq!(library.system_paths, [dir.path().join(data).join("system")]);
    assert_eq!(noted(&library, "broken-list").len(), 1);
    assert_eq!(noted(&library, "folder-elsewhere").len(), 0);
}
