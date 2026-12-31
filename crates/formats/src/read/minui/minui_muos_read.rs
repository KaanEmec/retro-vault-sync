use super::*;
use crate::model::SourceEntry;
use crate::read::es_de::taken_by_name;
use fixtures::tree;
use tempfile::TempDir;

fn card(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_bytes())).collect();
    tree(dir.path(), &files);
    dir
}

fn open(dir: &TempDir, product: &str) -> SourceLibrary {
    let found =
        Found { product: product.into(), root: dir.path().to_path_buf(), ..Found::default() };
    read(&found).unwrap()
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    library.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no entry {key}"))
}

fn pictures(library: &SourceLibrary, dir: &TempDir, key: &str) -> Vec<String> {
    entry(library, key).media.iter().map(|m| card::relative(dir.path(), &m.path)).collect()
}

const GBA: &str = "Game Boy Advance (GBA)";
const PS: &str = "Sony PlayStation (PS)";

fn fixture() -> TempDir {
    card(&[
        ("Roms/Game Boy Advance (GBA)/Orbit (World) (Rev 1).gba", "1"),
        ("Roms/Game Boy Advance (GBA)/Drift.gba", "2"),
        ("Roms/Game Boy Advance (GBA)/map.txt", "Drift.gba\tDrift: Night Run\n"),
        ("Roms/Game Boy Advance (GBA)/.media/Drift.png", "png"),
        (
            "Roms/Sony PlayStation (PS)/Voyage/Voyage.m3u",
            "Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n",
        ),
        ("Roms/Sony PlayStation (PS)/Voyage/Voyage (Disc 1).chd", "1"),
        ("Roms/Sony PlayStation (PS)/Voyage/Voyage (Disc 2).chd", "2"),
        ("Roms/Sony PlayStation (PS)/.media/Voyage.png", "png"),
        (
            "Collections/Best Of.txt",
            "/Roms/Sony PlayStation (PS)/Voyage/Voyage.m3u\n/Roms/Game Boy Advance (GBA)/Drift.gba\n\
             /Roms/Game Boy Advance (GBA)/Gone.gba\n",
        ),
    ])
}

#[test]
fn a_nextui_card_brings_titles_pictures_and_collections() {
    let dir = fixture();
    let before = fixtures::Snapshot::take(dir.path());
    let library = open(&dir, "nextui");

    let consoles: Vec<_> =
        library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect();
    assert_eq!(consoles, [(GBA, Some("gba")), (PS, Some("psx"))]);
    // The game without a title or picture of its own is left for the scan.
    let drift = format!("{GBA}/Drift.gba");
    let voyage = format!("{PS}/Voyage/Voyage.m3u");
    let keys: Vec<_> = library.entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, [drift.as_str(), voyage.as_str()]);

    assert_eq!(entry(&library, &drift).fields[&Field::Title], "Drift: Night Run");
    assert_eq!(pictures(&library, &dir, &drift), [format!("Roms/{GBA}/.media/Drift.png")]);
    assert_eq!(pictures(&library, &dir, &voyage), [format!("Roms/{PS}/.media/Voyage.png")]);

    let best = &library.collections[0];
    assert_eq!(best.name, "Best Of");
    assert_eq!(best.entries, [voyage, drift]);
    assert_eq!(best.missing, ["/Roms/Game Boy Advance (GBA)/Gone.gba"]);
    assert_eq!(library.notes.iter().filter(|n| n.code == "entry-without-file").count(), 1);
    assert!(before.diff(&fixtures::Snapshot::take(dir.path())).is_empty());
}

#[test]
fn a_pico8_cart_png_is_a_game_and_the_art_folder_png_is_its_cover() {
    let dir = card(&[
        ("Roms/PICO-8 (P8)/Orbit.p8.png", "cart"),
        ("Roms/PICO-8 (P8)/.media/Orbit.p8.png", "art"),
    ]);
    let library = open(&dir, "nextui");
    assert_eq!(library.entries.len(), 1);
    assert_eq!(
        pictures(&library, &dir, "PICO-8 (P8)/Orbit.p8.png"),
        ["Roms/PICO-8 (P8)/.media/Orbit.p8.png"]
    );
}

#[test]
fn each_fork_keeps_its_pictures_in_its_own_place() {
    let dir = card(&[
        ("Roms/GB (GB)/Orbit.gb", "1"),
        ("Roms/GB (GB)/Imgs/Orbit.png", "png"),
        ("Roms/GBC (GBC)/Drift.gbc", "2"),
        ("Roms/GBC (GBC)/.res/Drift.gbc.png", "png"),
    ]);
    let library = open(&dir, "myminui");
    assert_eq!(pictures(&library, &dir, "GB (GB)/Orbit.gb"), ["Roms/GB (GB)/Imgs/Orbit.png"]);
    assert_eq!(
        pictures(&library, &dir, "GBC (GBC)/Drift.gbc"),
        ["Roms/GBC (GBC)/.res/Drift.gbc.png"]
    );
}

#[test]
fn hidden_lines_favourites_and_renamed_collections_are_read() {
    let dir = card(&[
        ("Roms/Game Boy (GB)/Orbit.gb", "1"),
        ("Roms/Game Boy (GB)/Old.gb.disabled", "1"),
        (
            "Roms/Game Boy (GB)/map.txt",
            "Orbit.gb\t.hidden\nDrift.gb\t.Drift & Run\nGone.gb\tGone\n",
        ),
        ("Roms/Game Boy (GB)/Drift.gb", "2"),
        ("Collections/a.txt", "/Roms/Game Boy (GB)/Orbit.gb\r\n/Roms/../../x\r\n"),
        ("Collections/map.txt", "a.txt\tShort Ones\n"),
        (".userdata/shared/.minui/favorite.txt", "/Roms/Game Boy (GB)/Orbit.gb\tAlias\n"),
    ]);
    let library = open(&dir, "myminui");
    let orbit = entry(&library, "Game Boy (GB)/Orbit.gb");
    assert_eq!(orbit.fields.get(&Field::Hidden).map(String::as_str), Some("true"));
    assert_eq!(orbit.fields.get(&Field::Favorite).map(String::as_str), Some("true"));
    assert_eq!(orbit.fields.get(&Field::Title), None);
    let drift = entry(&library, "Game Boy (GB)/Drift.gb");
    assert_eq!(drift.fields.get(&Field::Hidden).map(String::as_str), Some("true"));
    assert_eq!(drift.fields.get(&Field::Title).map(String::as_str), Some("Drift & Run"));
    assert_eq!(library.entries.len(), 2);
    assert_eq!(library.collections[0].name, "Short Ones");
    assert_eq!(library.collections[0].missing, ["/Roms/../../x"]);
}

#[test]
fn a_shared_tag_is_decided_by_the_file_types() {
    let dir = card(&[
        ("Roms/Sega Genesis (MD)/Orbit.md", "1"),
        ("Roms/Nintendo (FC)/Drift.zip", "2"),
        ("Roms/TurboGrafx-16 (PCE)/Voyage/Voyage.cue", "3"),
    ]);
    let library = open(&dir, "minui");
    let consoles: Vec<_> = library.systems.iter().map(|s| s.system.as_deref()).collect();
    assert_eq!(consoles, [None, Some("megadrive"), Some("pcenginecd")]);
    assert!(library.notes.iter().any(|n| n.text.ends_with("nes, fds.")));
}

/// minui-nextui.md: PakUI finds a picture by the whole file name, and titles in `map.txt`.
#[test]
fn a_pakui_card_finds_pictures_by_the_whole_file_name() {
    let dir = card(&[
        ("Roms/Game Boy Advance (GBA)/Orbit (World) (Rev 1).gba", "1"),
        ("Roms/Game Boy Advance (GBA)/Drift.gba", "2"),
        ("Roms/Game Boy Advance (GBA)/map.txt", "Orbit (World) (Rev 1).gba\tOrbit & Moon\n"),
        ("Roms/Game Boy Advance (GBA)/.res/Orbit (World) (Rev 1).gba.png", "png"),
        ("Roms/Game Boy Advance (GBA)/.res/Drift.png", "not this one"),
    ]);
    let library = open(&dir, "pakui");
    let orbit = format!("{GBA}/Orbit (World) (Rev 1).gba");
    let title = entry(&library, &orbit).fields.get(&Field::Title).map(String::as_str);
    assert_eq!(title, Some("Orbit & Moon"));
    let picture = format!("Roms/{GBA}/.res/Orbit (World) (Rev 1).gba.png");
    assert_eq!(pictures(&library, &dir, &orbit), [picture]);
    // `Drift.png` is no picture of `Drift.gba` there, so the reader has nothing to add to it.
    assert_eq!(library.entries.len(), 1);
}

/// other-android.md, "Cannoli": the fixture, `Art/<TAG>/` and a game with discs.
#[test]
fn a_cannoli_folder_brings_titles_and_pictures() {
    let dir = card(&[
        ("Roms/GBA/Moss Kart (Europe).gba", "1"),
        ("Roms/GBA/map.txt", "Moss Kart (Europe).gba \t Moss Kart \n"),
        ("Art/GBA/Moss Kart (Europe).png", "png"),
        ("Roms/GBA/Hacks/Drift.gba", "2"),
        ("Roms/GBA/Hacks/map.txt", "Drift.gba\t.Drift\n"),
        ("Art/GBA/Drift.jpg", "jpg"),
        ("Roms/PS/Dr. Moss/Dr. Moss.m3u", "Dr. Moss (Disc 1).chd\nDr. Moss (Disc 2).chd\n"),
        ("Roms/PS/Dr. Moss/Dr. Moss (Disc 1).chd", "1"),
        ("Roms/PS/Dr. Moss/Dr. Moss (Disc 2).chd", "2"),
        ("Art/PS/Dr. Moss.png", "png"),
        ("Roms/PICO8/Orbit.p8.png", "cart"),
        ("Art/PICO8/Orbit.png", "png"),
        ("Roms/PC/Glide.steam", "1"),
        ("BIOS/PS/bios.bin", "bios"),
        ("Collections/Old.txt", "/storage/emulated/0/Cannoli/Roms/GBA/Moss Kart (Europe).gba\n"),
        ("Config/cannoli.db", "database"),
    ]);
    let before = fixtures::Snapshot::take(dir.path());
    let library = open(&dir, "cannoli");
    let consoles: Vec<_> =
        library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect();
    assert_eq!(
        consoles,
        [
            ("GBA", Some("gba")),
            ("PC", Some("windows")),
            ("PICO8", Some("pico8")),
            ("PS", Some("psx"))
        ]
    );
    for (key, title, picture) in [
        ("GBA/Moss Kart (Europe).gba", Some("Moss Kart"), "Art/GBA/Moss Kart (Europe).png"),
        ("GBA/Hacks/Drift.gba", Some(".Drift"), "Art/GBA/Drift.jpg"),
        ("PS/Dr. Moss/Dr. Moss.m3u", None, "Art/PS/Dr. Moss.png"),
        ("PICO8/Orbit.p8.png", None, "Art/PICO8/Orbit.png"),
    ] {
        let entry = entry(&library, key);
        assert_eq!(entry.fields.get(&Field::Title).map(String::as_str), title, "{key}");
        assert_eq!(entry.fields.get(&Field::Hidden), None, "{key}");
        assert_eq!(pictures(&library, &dir, key), [picture]);
    }
    assert_eq!(library.entries.len(), 4);
    assert_eq!(library.system_paths.len(), 1);
    // Nobody reads the collections, and the person is told.
    assert!(library.collections.is_empty());
    let codes: Vec<_> = library.notes.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(codes, ["not-read"]);
    assert!(before.diff(&fixtures::Snapshot::take(dir.path())).is_empty());
}

/// `ArcadeTitleLookup.kt` at 7755e37.
#[test]
fn an_arcade_folder_of_cannoli_takes_names_from_the_config_only_without_a_map() {
    let dir = card(&[
        ("Roms/MAME/moss.zip", "1"),
        ("Roms/FBN/moss.zip", "1"),
        ("Roms/FBN/orbitk.zip", "1"),
        ("Roms/FBN/map.txt", "orbitk.zip\tOrbit Kings\n"),
        ("Roms/GBA/moss.zip", "1"),
        ("Config/arcade_map.txt", "moss.zip\tMoss Fighter\ngone.zip\tGone\n"),
    ]);
    let library = open(&dir, "cannoli");
    let titles: Vec<_> = library
        .entries
        .iter()
        .map(|e| (e.key.as_str(), e.fields[&Field::Title].as_str()))
        .collect();
    assert_eq!(titles, [("FBN/orbitk.zip", "Orbit Kings"), ("MAME/moss.zip", "Moss Fighter")]);
    // The names of sets that aren't there are no loss.
    assert!(library.notes.is_empty());
}

/// `SettingsRepository.kt` at 7755e37: `rom_directory` in the settings.
#[test]
fn cannoli_games_in_another_folder_are_read_there_or_asked_for() {
    let elsewhere = card(&[("GBA/Orbit.gba", "1"), ("GBA/map.txt", "Orbit.gba\tThe Orbit\n")]);
    let settings = |folder: &str| serde_json::json!({ "rom_directory": folder }).to_string();
    let device = "/storage/1A2B-3C4D/Games";
    let dir = card(&[("Config/settings.json", &settings(device)), ("Roms/GBA/Old.gba", "1")]);
    let mut found =
        Found { product: "cannoli".into(), root: dir.path().into(), ..Found::default() };
    let asked = read(&found).unwrap_err();
    let is_asked = |e: &ReadError| matches!(e, ReadError::FolderMissing { holds: "games", configured, .. } if configured == device);
    assert!(is_asked(&asked), "{asked}");
    found.moved.insert(device.into(), elsewhere.path().into());
    assert_eq!(read(&found).unwrap().entries[0].fields[&Field::Title], "The Orbit");

    // The device calls the chosen folder by the same name.
    let home = dir.path().join("Cannoli");
    let inside = settings("/storage/emulated/0/Cannoli/Games");
    tree(
        &home,
        &[
            ("Config/settings.json", inside.as_bytes()),
            ("Games/GBA/Orbit.gba", b"1"),
            ("Games/GBA/map.txt", b"Orbit.gba\tInside\n"),
        ],
    );
    let found = Found { product: "cannoli".into(), root: home.clone(), ..Found::default() };
    let library = read(&found).unwrap();
    assert_eq!(library.entries[0].fields[&Field::Title], "Inside");
    // It may as well be on the internal storage, so the person hears which folder was read.
    let [note] = &library.notes[..] else { panic!("{:?}", library.notes) };
    assert_eq!((note.code.as_str(), &note.path), ("assumed-folders", &Some(home.join("Games"))));
    assert!(note.text.contains("/storage/emulated/0/Cannoli/Games"));
}

#[test]
fn a_games_folder_is_assumed_only_for_cannoli_and_only_if_the_named_one_is_not_here() {
    let top = card(&[("Chosen/Cannoli/Games/Retro/GBA/", ""), ("Other/Cannoli/Games/Retro/", "")]);
    let home = top.path().join("Chosen/Cannoli");
    let set = |folder: &str| {
        let settings = serde_json::json!({ "rom_directory": folder }).to_string();
        tree(&home, &[("Config/settings.json", settings.as_bytes())]);
    };
    let device = "/storage/1A2B-3C4D/Cannoli/Games/Retro";
    set(device);
    let (named, folder) = taken_by_name(&home, "cannoli").unwrap();
    assert_eq!(named, device);
    // The person sees it, so it has one kind of slash.
    assert_eq!(folder.as_os_str(), home.join("Games").join("Retro").as_os_str());
    assert_eq!(taken_by_name(&home, "minui"), None);

    let other = top.path().join("Other/Cannoli/Games/Retro");
    set(&other.to_string_lossy().replace('\\', "/"));
    assert_eq!(taken_by_name(&home, "cannoli"), None);
}

/// The MinUI family compares the exact file name.
#[test]
fn a_space_after_the_file_name_makes_a_line_for_no_game_of_minui() {
    let folder = "Roms/Game Boy Advance (GBA)";
    for product in ["minui", "nextui"] {
        let dir = card(&[
            (&format!("{folder}/Orbit.gba"), "1"),
            (&format!("{folder}/map.txt"), "Orbit.gba\tFirst\nOrbit.gba \tSpace\n"),
        ]);
        let title = open(&dir, product).entries[0].fields[&Field::Title].clone();
        assert_eq!(title, "First", "{product}");
    }
}
