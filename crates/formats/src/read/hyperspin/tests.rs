//! A HyperSpin folder as the research card describes it, with invented games.

use super::*;
use crate::detect::detect;
use fixtures::write;
use std::fs;
use tempfile::{TempDir, tempdir};

const SNES: &str = "Super Nintendo Entertainment System";

/// The list of the card, with one bare `&` and one game that is switched off.
const LIST: &str = r#"<menu>
  <header>
    <listname>Super Nintendo Entertainment System</listname>
    <lastlistupdate>12/01/2026</lastlistupdate>
    <listversion>1.0</listversion>
    <exporterversion>1.0</exporterversion>
  </header>
  <game name="Star Otter (USA)" index="true" image="s">
    <description>Star Otter</description>
    <cloneof></cloneof>
    <crc>1A2B3C4D</crc>
    <manufacturer>Fable Soft</manufacturer>
    <year>1993</year>
    <genre>Platform</genre>
    <rating>ESRB - E (Everyone)</rating>
    <enabled>Yes</enabled>
  </game>
  <game name="Tide (Europe)" index="true" image="t">
    <description>Tide & Moss</description>
    <enabled>No</enabled>
  </game>
</menu>
"#;

fn hyperspin(files: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let root = dir.path().join("HyperSpin");
    let menu = "<menu><game name=\"Super Nintendo Entertainment System\"></game></menu>";
    write(&root, "HyperSpin.exe", b"");
    write(&root, "Settings/Settings.ini", b"");
    write(&root, "Media/Main Menu/Images/Wheel/x.png", b"x");
    write(&root, "Databases/Main Menu/Main Menu.xml", menu.as_bytes());
    files.iter().for_each(|(path, text)| write(&root, path, text.as_bytes()));
    (dir, root)
}

fn found(root: &Path) -> Found {
    let found = detect(root).remove(0);
    assert_eq!((&*found.product, &*found.targets), ("hyperspin", &["hyperspin".to_string()][..]));
    found
}

fn read_all(root: &Path) -> SourceLibrary {
    super::super::read(&found(root)).unwrap()
}

fn list(games: &[&str]) -> String {
    let games = games.iter().map(|name| format!("<game name=\"{name}\"/>"));
    format!("<menu>{}</menu>", games.collect::<String>())
}

fn codes(library: &SourceLibrary) -> Vec<&str> {
    library.notes.iter().map(|note| note.code.as_str()).collect()
}

#[test]
fn the_hyperspin_fixture_gives_two_games_one_hidden_and_one_warning() {
    let (_dir, root) = hyperspin(&[
        (&format!("Databases/{SNES}/{SNES}.xml"), LIST),
        (&format!("Databases/{SNES}/favorites.txt"), "tide (europe)\r\n"),
        (&format!("Roms/{SNES}/Star Otter (USA).sfc"), "game"),
        (&format!("Roms/{SNES}/Tide (Europe).zip"), "game"),
        (&format!("Media/{SNES}/Images/Wheel/star otter (usa).PNG"), "logo"),
        (&format!("Media/{SNES}/Images/Artwork1/Star Otter (USA).png"), "box"),
        (&format!("Media/{SNES}/Images/Artwork1/Tide (Europe).png"), "box"),
        (&format!("Media/{SNES}/Video/Star Otter (USA).mp4"), "video"),
    ]);
    let library = read_all(&root);
    assert_eq!(codes(&library), ["repaired-list"]);
    let [system] = &library.systems[..] else { panic!("{:?}", library.systems) };
    assert_eq!((&*system.folder, system.system.as_deref()), (SNES, Some("snes")));
    let [otter, tide] = &library.entries[..] else { panic!("{:?}", library.entries) };
    assert_eq!(otter.key, format!("{SNES}/Star Otter (USA).sfc"));
    assert_eq!(otter.path, root.join(format!("Roms/{SNES}/Star Otter (USA).sfc")));
    assert_eq!(otter.fields[&Field::Title], "Star Otter");
    assert_eq!(otter.fields.get(&Field::Hidden), None);
    let media: Vec<(MediaType, bool)> =
        otter.media.iter().map(|media| (media.kind, media.guessed)).collect();
    let expected = [(MediaType::Logo, false), (MediaType::Other, true), (MediaType::Video, false)];
    assert_eq!(media, expected);
    assert_eq!(tide.fields[&Field::Title], "Tide & Moss");
    assert_eq!(tide.fields[&Field::Hidden], "true");
    assert_eq!(tide.fields[&Field::Favorite], "true");
    // Nothing says what the folder shows, so it is one question for both games.
    let [artwork] = &library.unnamed[..] else { panic!("{:?}", library.unnamed) };
    assert_eq!((&*artwork.folder, &*artwork.name), (SNES, "Artwork1"));
    let is_inside =
        |entry: &SourceEntry| entry.media.iter().any(|media| media.path.starts_with(&artwork.path));
    assert!(library.entries.iter().all(is_inside));
}

#[test]
fn hyperspin_games_lie_where_rocketlauncher_or_the_settings_say() {
    let (dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit", "drift"])),
        ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Moss"])),
        ("Databases/Sony PlayStation/Sony PlayStation.xml", &list(&["Voyage"])),
        ("RocketLauncher/Settings/MAME/Emulators.ini", "[ROMS]\nRom_Path=..\\Sets|..\\More\\\n"),
        (
            "Settings/Sega Genesis.ini",
            "[exe info]\r\nrompath=..\\Games\\MD\\\r\nromextension=bin,zip",
        ),
        ("Sets/orbit.zip", "a"),
        ("More/drift.zip", "b"),
        ("Roms/Sony PlayStation/Voyage.m3u", "Voyage.cue"),
        ("Roms/Sony PlayStation/Voyage.cue", "c"),
    ]);
    write(dir.path(), "Games/MD/Moss.zip", b"d");
    write(dir.path(), "Games/MD/Moss.bin", b"e");
    let library = read_all(&root);
    let keys: Vec<&str> = library.entries.iter().map(|entry| entry.key.as_str()).collect();
    let expected = [
        "MAME/orbit.zip",
        "MAME (2)/drift.zip",
        "Sega Genesis/Moss.bin",
        "Sony PlayStation/Voyage.m3u",
    ];
    assert_eq!(keys.iter().collect::<HashSet<_>>(), expected.iter().collect::<HashSet<_>>());
    let systems: Vec<Option<&str>> =
        library.systems.iter().map(|system| system.system.as_deref()).collect();
    assert_eq!(systems, [Some("mame"), Some("mame"), Some("megadrive"), Some("psx")]);
    assert_eq!(codes(&library), [""; 0]);
}

#[test]
fn hyperspin_asks_once_for_games_on_a_drive_that_is_not_here() {
    let ini = |name: &str| format!("[exe info]\nrompath=Q:\\Arcade\\Games\\{name}\\\n");
    let (dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit"])),
        ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Moss"])),
        ("Settings/MAME.ini", &ini("MAME")),
        ("Settings/Sega Genesis.ini", &ini("MD")),
    ]);
    let mut found = found(&root);
    let Err(ReadError::FolderMissing { holds, configured, .. }) = super::super::read(&found) else {
        panic!("no question")
    };
    assert_eq!((holds, &*configured), ("games", "Q:\\Arcade\\Games\\MAME\\"));
    write(dir.path(), "Copy/Games/MAME/orbit.zip", b"a");
    write(dir.path(), "Copy/Games/MD/Moss.bin", b"b");
    found.moved.insert(configured, dir.path().join("Copy/Games/MAME"));
    let library = super::super::read(&found).unwrap();
    assert_eq!(library.entries.len(), 2, "{:?}", library.notes);

    // One console more or less is no reason to stop.
    fs::remove_dir_all(dir.path().join("Copy/Games/MD")).unwrap();
    let library = super::super::read(&found).unwrap();
    assert_eq!((library.entries.len(), codes(&library)), (1, vec!["list-without-folder"]));
    assert_eq!(library.unfiled.len(), 1);
}

#[test]
fn hyperspin_wheels_of_one_folder_are_one_console_and_a_collection() {
    let (_dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit", "drift", "tide"])),
        ("Databases/Capcom Classics/Capcom Classics.xml", &list(&["drift", "gone"])),
        ("Media/MAME/Images/Wheel/drift.png", "a"),
        ("Media/Capcom Classics/Images/Artwork2/drift.png", "b"),
        ("Settings/Capcom Classics.ini", "[exe info]\nrompath=Roms\\MAME\n"),
        ("Roms/MAME/orbit.zip", "a"),
        ("Roms/MAME/drift.zip", "b"),
        ("Roms/MAME/tide.zip", "c"),
    ]);
    let library = read_all(&root);
    assert_eq!((library.systems.len(), library.entries.len()), (1, 3));
    let [collection] = &library.collections[..] else { panic!("{:?}", library.collections) };
    assert_eq!(collection.name, "Capcom Classics");
    assert_eq!(collection.entries, ["MAME/drift.zip"]);
    assert_eq!(collection.missing, ["gone"]);
    assert_eq!(library.unnamed[0].folder, "Capcom Classics");
    let drift = library.entries.iter().find(|entry| entry.key == "MAME/drift.zip").unwrap();
    assert_eq!(drift.media.len(), 2);
    assert_eq!(codes(&library), ["entry-without-file"]);

    // Both say something about it. The longer list counts.
    let titled = |title: &str| {
        format!("<menu><game name=\"drift\"><description>{title}</description></game></menu>")
    };
    write(
        &root,
        "Databases/MAME/MAME.xml",
        titled("Drift").replace("</menu>", "<game name=\"orbit\"/></menu>").as_bytes(),
    );
    let other = "Databases/Capcom Classics/Capcom Classics.xml";
    write(&root, other, titled("Drift II").as_bytes());
    let library = read_all(&root);
    let drift = library.entries.iter().find(|entry| entry.key == "MAME/drift.zip").unwrap();
    assert_eq!(drift.fields[&Field::Title], "Drift");
    assert_eq!(codes(&library), ["other-values"]);
}

#[test]
fn hyperspin_videos_can_lie_in_a_folder_that_the_settings_name() {
    let (_dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit"])),
        ("Settings/MAME.ini", "[video defaults]\npath=Media\\Clips\\\n"),
        ("Roms/MAME/orbit.zip", "a"),
        ("Media/Clips/orbit.mp4", "a"),
        ("Media/MAME/Video/orbit.mp4", "not used"),
    ]);
    let library = read_all(&root);
    let videos: Vec<&Path> =
        library.entries[0].media.iter().map(|media| media.path.as_path()).collect();
    assert_eq!(videos, [root.join("Media/Clips/orbit.mp4")]);
}

#[test]
fn hyperspin_says_what_it_left_out() {
    let (_dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit", "gone"])),
        ("Databases/MAME/Racing.xml", &list(&["orbit"])),
        ("Databases/Sega Genesis/Sega Genesis.xml", "<menu><game>"),
        ("Roms/MAME/orbit.zip", "a"),
        ("Roms/MAME/unlisted.zip", "b"),
        ("Roms/Sega Genesis/Moss.md", "c"),
        ("Media/MAME/Images/Wheel/unlisted.png", "a"),
        ("Media/MAME/Images/Wheel/nowhere.png", "a"),
        ("Media/MAME/Themes/orbit.zip", "a"),
    ]);
    let library = read_all(&root);
    let mut codes = codes(&library);
    codes.sort();
    let expected = [
        "artwork-without-game",
        "broken-list",
        "entry-without-file",
        "other-list",
        "themes-left-out",
    ];
    assert_eq!(codes, expected);
    let keys: Vec<&str> = library.entries.iter().map(|entry| entry.key.as_str()).collect();
    assert_eq!(keys, ["MAME/orbit.zip", "MAME/unlisted.zip"]);
    assert_eq!(library.unfiled[0].key, "MAME/gone");
}

#[test]
fn hyperspin_2_is_recognised_by_its_folders_and_its_database_is_not_read() {
    let dir = tempdir().unwrap();
    write(dir.path(), "Media/Sega Genesis/Logos - Game/Moss.png", b"a");
    let found = detect(dir.path()).remove(0);
    assert_eq!((&*found.product, found.can_read), ("hyperspin-2", false));
    // Its database lies in the home folder, which would become the library with all that is in it.
    let home = tempdir().unwrap();
    write(home.path(), ".HyperHQ/main.hsdata", b"private");
    write(home.path(), "Roms/snes/Moss.sfc", b"a");
    for chosen in [home.path().to_path_buf(), home.path().join("Roms")] {
        assert!(detect(&chosen).iter().all(|found| found.product != "hyperspin-2"));
    }
}

/// A path that starts like one on a server, which only Windows knows. The disk still finds it. On
/// other systems it is a folder that isn't there.
fn as_network(path: &Path) -> String {
    let path = path.display();
    if cfg!(windows) { format!(r"\\?\{path}") } else { format!("/nowhere{path}") }
}

#[test]
fn hyperspin_settings_lead_to_no_network_folder_drive_or_folder_around_it_without_an_answer() {
    let (dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit"])),
        ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Moss"])),
        ("Roms/Sega Genesis/Moss.md", "a"),
    ]);
    write(dir.path(), "Sets/orbit.zip", b"a");
    write(dir.path(), "Private/letter.zip", b"a");
    let sets = dir.path().join("Sets");
    let drive = dir.path().ancestors().last().unwrap().display().to_string();
    let around = dir.path().display().to_string();
    for written in [as_network(&sets), drive, around, "..".into(), ".".into(), "..\\Gone".into()] {
        let ini = format!("[exe info]\nrompath={written}\n");
        write(&root, "Settings/MAME.ini", ini.as_bytes());
        let library = read_all(&root);
        let games: Vec<&str> = library.systems.iter().map(|one| one.folder.as_str()).collect();
        assert_eq!(codes(&library), ["list-without-folder"], "{written}");
        assert_eq!(games, ["MAME", "Sega Genesis"]);
        assert!(!library.systems[0].path.is_dir(), "{written}");

        // An answer counts for each of them.
        let mut found = found(&root);
        found.moved.insert(written.clone(), sets.clone());
        let library = super::super::read(&found).unwrap();
        assert_eq!((library.entries.len(), codes(&library).len()), (2, 0), "{written}");
    }
}

#[test]
fn a_whole_drive_is_no_hyperspin_games_folder() {
    let (drive, games) = if cfg!(windows) { (r"Q:\", r"Q:\MAME") } else { ("/", "/mnt/MAME") };
    // Another drive than the one with HyperSpin.
    let launcher = Path::new("HyperSpin");
    assert!(holds_more_than_games(Path::new(drive), launcher));
    assert!(!holds_more_than_games(Path::new(games), launcher));
}

#[test]
fn a_folder_comes_in_as_one_hyperspin_game_only_if_it_holds_no_other() {
    const NES: &str = "Nintendo Entertainment System";
    let (_dir, root) = hyperspin(&[
        (&format!("Databases/{NES}/{NES}.xml"), &list(&["Orbit", "Tide", "Moss", "Kite"])),
        // Two editions, the folder of another game, and one that nobody lists.
        (&format!("Roms/{NES}/Orbit/Orbit (USA).nes"), "a"),
        (&format!("Roms/{NES}/Orbit/Orbit (Europe).nes"), "b"),
        (&format!("Roms/{NES}/Tide/Kite.nes"), "c"),
        (&format!("Roms/{NES}/Backup/letters.doc"), "d"),
        (&format!("Media/{NES}/Images/Wheel/Backup.png"), "e"),
        (&format!("Roms/{NES}/Moss/Moss (USA).nes"), "f"),
        ("Databases/PC Games/PC Games.xml", &list(&["Voyage"])),
        ("Roms/PC Games/Voyage/start.exe", "g"),
        ("Roms/PC Games/Voyage/setup.exe", "h"),
    ]);
    let library = read_all(&root);
    let keys: HashSet<&str> = library.entries.iter().map(|entry| entry.key.as_str()).collect();
    let (kite, moss) = (format!("{NES}/Tide/Kite.nes"), format!("{NES}/Moss"));
    assert_eq!(keys, [&*kite, &*moss, "PC Games/Voyage"].into());
    let missing: Vec<&str> = library.unfiled.iter().map(|entry| entry.key.as_str()).collect();
    assert_eq!(missing, [format!("{NES}/Orbit"), format!("{NES}/Tide")]);
}

#[test]
fn a_hyperspin_name_leads_out_of_no_folder_and_videos_elsewhere_are_a_note() {
    let (dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit", "../../../letter", "C:\\letter"])),
        ("Settings/MAME.ini", "[video defaults]\npath=//moss/videos\n"),
        ("Roms/MAME/orbit.zip", "a"),
        ("Media/MAME/Video/orbit.mp4", "a"),
    ]);
    write(dir.path(), "letter", b"private");
    let library = read_all(&root);
    let parent = |entry: &SourceEntry| entry.path.parent().map(Path::to_path_buf);
    let folder = root.join("Roms").join("MAME");
    assert!(library.unfiled.iter().all(|entry| parent(entry).as_deref() == Some(&*folder)));
    assert_eq!(library.unfiled.len(), 2);
    let codes: HashSet<&str> = codes(&library).into_iter().collect();
    assert_eq!(codes, ["entry-without-file", "artwork-elsewhere"].into());
    assert_eq!(library.entries[0].media.len(), 1, "the usual folder counts then");
}

#[test]
fn two_hyperspin_consoles_in_one_folder_of_other_things_get_the_games_of_their_lists() {
    let (dir, root) = hyperspin(&[
        ("Databases/MAME/MAME.xml", &list(&["orbit", "drift", "both"])),
        ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Voyage (Disc 1)", "both"])),
        ("Databases/Shooters/Shooters.xml", &list(&["drift", "Voyage (Disc 1)", "loner"])),
        ("Settings/MAME.ini", "[exe info]\nrompath=..\\Stuff\n"),
        ("Settings/Sega Genesis.ini", "[exe info]\nrompath=..\\Roms\\..\\Stuff\\\n"),
        ("Settings/Shooters.ini", "[exe info]\nrompath=..\\Stuff\n"),
    ]);
    let games = ["orbit", "drift", "both", "loner", "Voyage (Disc 1)", "Voyage (Disc 2)"];
    let games = games.map(|name| format!("{name}.zip"));
    for name in games.iter().map(String::as_str).chain(["letters.zip", "taxes.pdf"]) {
        write(dir.path(), &format!("Stuff/{name}"), name.as_bytes());
    }
    let library = read_all(&root);
    let system = |entry: &SourceEntry| {
        let mut systems = library.systems.iter();
        systems.find(|system| system.folder == entry.folder).unwrap().system.clone()
    };
    let name = |entry: &SourceEntry| stem(&entry.path);
    let games: HashMap<String, Option<String>> =
        library.entries.iter().map(|entry| (name(entry), system(entry))).collect();
    let console = |id: &str| Some(id.to_string());
    let expected = [
        ("orbit", console("mame")),
        ("drift", console("mame")),
        ("both", console("mame")),
        ("Voyage (Disc 1)", console("megadrive")),
        // Its list names only the first.
        ("Voyage (Disc 2)", console("megadrive")),
        // No list says which console it is for.
        ("loner", None),
    ];
    assert_eq!(games, expected.map(|(name, id)| (name.to_string(), id)).into());
    assert_eq!(library.entries.len(), 6);
    let stuff = dir.path().join("Stuff").canonicalize().unwrap();
    let is_stuff = |path: &PathBuf| path.canonicalize().unwrap() == stuff;
    assert!(!library.listed_only.is_empty() && library.listed_only.iter().all(is_stuff));
    // Each wheel still shows all of its games.
    let shown = |name: &str| {
        let collection = library.collections.iter().find(|one| one.name == name).unwrap();
        collection.entries.len()
    };
    assert_eq!((shown("Shooters"), shown("Sega Genesis")), (3, 2));
}

#[cfg(windows)]
#[test]
fn hyperspin_on_a_server_finds_its_games_elsewhere_on_that_share() {
    let (dir, root) = hyperspin(&[("Databases/MAME/MAME.xml", &list(&["orbit"]))]);
    write(dir.path(), "Sets/orbit.zip", b"a");
    let ini = format!("[exe info]\nrompath={}\n", as_network(&dir.path().join("Sets")));
    write(&root, "Settings/MAME.ini", ini.as_bytes());
    let library = read_all(Path::new(&as_network(&root)));
    assert_eq!((library.entries.len(), codes(&library).len()), (1, 0));
}

#[test]
fn a_hyperspin_game_goes_before_its_backup() {
    for (base, written) in [("Sets", "..\\Sets"), ("HyperSpin/Roms/x", "Roms\\x")] {
        let ini = format!("[exe info]\nrompath={written}\nromextension=zip,md\n");
        let (dir, root) = hyperspin(&[
            ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Orbit"])),
            ("Settings/Sega Genesis.ini", &ini),
        ]);
        for file in ["Orbit.md", "Backup/Orbit.md", "Backup/Orbit.zip"] {
            write(&dir.path().join(base), file, b"a");
        }
        let library = read_all(&root);
        let keys: Vec<&str> = library.entries.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(keys, ["Sega Genesis/Orbit.md"], "{base}");
    }
}

#[test]
fn hyperspin_consoles_in_the_folder_of_another_keep_their_games() {
    for (base, written) in [("Sets", "..\\Sets"), ("HyperSpin/Roms", "Roms")] {
        let (dir, root) = hyperspin(&[
            ("Databases/MAME/MAME.xml", &list(&["orbit", "tide", "voyage"])),
            ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Orbit", "Voyage"])),
            ("Databases/Shooters/Shooters.xml", &list(&["tide", "Voyage"])),
            ("Settings/MAME.ini", &format!("[exe info]\nrompath={written}\n")),
            ("Settings/Sega Genesis.ini", &format!("[exe info]\nrompath={written}\\MD\n")),
            ("Settings/Shooters.ini", &format!("[exe info]\nrompath={written}\n")),
        ]);
        for file in ["orbit.zip", "tide.zip", "MD/Orbit.md", "MD/Voyage.md"] {
            write(&dir.path().join(base), file, b"a");
        }
        let library = read_all(&root);
        let mut keys: Vec<&str> = library.entries.iter().map(|entry| &*entry.key).collect();
        keys.sort_unstable();
        let expected =
            ["MAME/orbit.zip", "MAME/tide.zip", "Sega Genesis/Orbit.md", "Sega Genesis/Voyage.md"];
        assert_eq!(keys, expected, "{base}");
        // A list of no console can show games of all of them.
        let [shooters] = &library.collections[..] else { panic!("{:?}", library.collections) };
        assert_eq!(shooters.entries, ["MAME/tide.zip", "Sega Genesis/Voyage.md"], "{base}");
    }
}

#[test]
fn a_hyperspin_folder_that_two_settings_name_is_one_folder() {
    let (dir, root) = hyperspin(&[
        ("Databases/Sega Genesis/Sega Genesis.xml", &list(&["Orbit"])),
        ("Settings/Sega Genesis.ini", "[exe info]\nrompath=..\\Sets\\\n"),
        (
            "RocketLauncher/Settings/Sega Genesis/Emulators.ini",
            "Rom_Path=..\\..\\Sets|..\\..\\Sets",
        ),
    ]);
    write(dir.path(), "Sets/Orbit.md", b"a");
    let library = read_all(&root);
    assert_eq!((library.systems.len(), library.entries.len()), (1, 1));
    assert_eq!(library.collections.len(), 0, "{:?}", library.collections);
}

/// Windows waits about 21 seconds for a server that doesn't answer.
#[cfg(windows)]
#[test]
fn a_rocketlauncher_on_an_unknown_server_is_not_looked_for() {
    for written in [r"\\192.0.2.1\x\RL", "//192.0.2.1/x/RL"] {
        let ini = format!("[Main]\nHyperlaunch_Path={written}\n");
        let (_dir, root) = hyperspin(&[("Settings/Settings.ini", &ini)]);
        let start = std::time::Instant::now();
        assert!(matches!(rocket_launcher(&root, &[]), RocketLauncher::Away(_)), "{written}");
        assert!(start.elapsed().as_secs() < 10, "{written}");
    }
}
