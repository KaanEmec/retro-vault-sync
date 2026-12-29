use super::*;
use crate::model::SourceEntry;
use fixtures::tree;
use tempfile::TempDir;

fn card(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_bytes())).collect();
    tree(dir.path(), &files);
    dir
}

fn open(dir: &TempDir) -> SourceLibrary {
    let found =
        Found { product: "muos".into(), root: dir.path().to_path_buf(), ..Found::default() };
    read(&found).unwrap()
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    library.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no entry {key}"))
}

fn media(library: &SourceLibrary, dir: &TempDir, key: &str) -> Vec<(MediaType, String)> {
    let found = &entry(library, key).media;
    found.iter().map(|m| (m.kind, card::relative(dir.path(), &m.path))).collect()
}

const GBA: &str = "MUOS/info/catalogue/Nintendo Game Boy Advance";

#[test]
fn a_muos_card_brings_titles_pictures_descriptions_and_collections() {
    let at = |path: &str| format!("{GBA}/{path}");
    let (orbit_box, drift_box, text) =
        (at("box/Orbit (World).png"), at("box/drift.png"), at("text/Orbit (World).txt"));
    let dir = card(&[
        ("ROMS/gba/Orbit (World).gba", "1"),
        ("ROMS/gba/Hacks/Drift.gba", "2"),
        ("ROMS/psx/Voyage.m3u", "Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n"),
        ("ROMS/psx/Voyage (Disc 1).chd", "1"),
        ("ROMS/psx/Voyage (Disc 2).chd", "2"),
        ("MUOS/info/name/gba.json", r#"{"orbit (world)": "Orbit"}"#),
        (&orbit_box, "png"),
        (&drift_box, "png"),
        (&text, "A fictional racer."),
        (
            "MUOS/info/collection/Best/Orbit (World)-0A1B2C3D.cfg",
            "/mnt/mmc/ROMS/gba/Orbit (World).gba\ngba\nOrbit (World)",
        ),
        ("MUOS/info/collection/Best/Zed-0A1B2C3E.cfg", "/mnt/sdcard/ROMS/gba/Zed.gba\ngba\nZed"),
    ]);
    let before = fixtures::Snapshot::take(dir.path());
    let library = open(&dir);

    let consoles: Vec<_> =
        library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect();
    assert_eq!(consoles, [("gba", Some("gba")), ("psx", Some("psx"))]);

    let orbit = entry(&library, "gba/Orbit (World).gba");
    assert_eq!(orbit.fields[&Field::Title], "Orbit");
    assert_eq!(orbit.fields[&Field::Description], "A fictional racer.");
    assert_eq!(media(&library, &dir, "gba/Orbit (World).gba"), [(MediaType::Cover, orbit_box)]);
    // The art is flat, and matched without regard to case.
    assert_eq!(media(&library, &dir, "gba/Hacks/Drift.gba"), [(MediaType::Cover, drift_box)]);
    assert_eq!(entry(&library, "gba/Hacks/Drift.gba").fields.get(&Field::Title), None);
    assert_eq!(library.entries.len(), 2);

    assert_eq!(library.collections.len(), 1);
    assert_eq!(library.collections[0].name, "Best");
    assert_eq!(library.collections[0].entries, ["gba/Orbit (World).gba"]);
    assert_eq!(library.collections[0].missing, ["/mnt/sdcard/ROMS/gba/Zed.gba"]);
    let codes: Vec<_> = library.notes.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["entry-without-file", "system-guessed"]);
    assert!(before.diff(&fixtures::Snapshot::take(dir.path())).is_empty());
}

#[test]
fn a_title_only_in_the_global_file_arrives_until_the_folder_has_its_own() {
    let dir = card(&[
        ("ROMS/gba/Drift.gba", "1"),
        ("ROMS/GB/Voyage.gb", "2"),
        ("MUOS/info/name/global.json", r#"{"drift": "Global Drift", "voyage": "Global Voyage"}"#),
        ("MUOS/info/name/GB.json", r#"{"other": "x"}"#),
    ]);
    let library = open(&dir);
    assert_eq!(entry(&library, "gba/Drift.gba").fields[&Field::Title], "Global Drift");
    assert_eq!(library.entries.len(), 1);
}

#[test]
fn folder_games_ports_and_video_previews() {
    let dir = card(&[
        ("ROMS/Sony-PlayStation/Voyage/Voyage.cue", "1"),
        ("ROMS/Sony-PlayStation/Voyage/Voyage.bin", "1"),
        ("ROMS/ports/game.sh", "no"),
        ("MUOS/info/catalogue/Sony PlayStation/preview/Voyage.mp4", "v"),
        ("MUOS/info/catalogue/Sony PlayStation/box/640x480/nothing.png", "png"),
    ]);
    let library = open(&dir);
    assert_eq!(library.systems.len(), 1);
    assert_eq!(library.systems[0].system.as_deref(), Some("psx"));
    assert_eq!(
        media(&library, &dir, "Sony-PlayStation/Voyage/Voyage.cue"),
        [(MediaType::Video, "MUOS/info/catalogue/Sony PlayStation/preview/Voyage.mp4".into())]
    );
}
