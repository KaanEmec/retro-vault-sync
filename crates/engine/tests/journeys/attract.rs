//! Attract-Mode beside things that aren't its own: private files, other consoles and other games
//! of the same name.

use crate::again::filled;
use crate::support::*;
use fixtures::{Snapshot, png, rom, tree, write};
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

/// A library beside a folder that holds games and private files.
fn beside_stuff(emulator: &str, list: &str, stuff: &[(&str, &[u8])]) -> TempDir {
    let dir = tempdir().unwrap();
    write(dir.path(), "Attract/attract.cfg", b"");
    write(dir.path(), "Attract/romlists/snes.txt", list.as_bytes());
    write(dir.path(), "Attract/emulators/snes.cfg", emulator.as_bytes());
    tree(&dir.path().join("Stuff"), stuff);
    dir
}

/// The files in the vault, without the catalog.
fn brought(vault: &engine::vault::Vault) -> Vec<String> {
    fn add(folder: &Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => add(&path, names),
                false => names.push(path.file_name().unwrap().to_str().unwrap().to_string()),
            }
        }
    }
    let mut names = Vec::new();
    add(vault.root(), &mut names);
    names.retain(|name| !name.contains("sqlite") && !name.ends_with(".lock"));
    names.sort();
    names
}

#[test]
fn private_files_beside_the_games_stay_where_they_are() {
    let (orbit, moss) = (rom::snes(5, false), rom::snes(6, false));
    let (track, photo) = (vec![7; 2352 * 8], png(10, 10, [1, 2, 3]));
    let sheet = b"FILE \"Tide.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
    let deep = rom::gba(9);
    let dir = beside_stuff(
        "rompath ../Stuff\nromext .sfc;.cue\nsystem snes\n",
        "orbit;Orbit Two;snes\n",
        &[
            ("orbit.sfc", &orbit[..]),
            ("orbit.srm", b"saved game"),
            ("moss.sfc", &moss),
            ("Tide.cue", sheet),
            ("Tide.bin", &track),
            ("taxes.pdf", b"%PDF"),
            ("notes.txt", b"private"),
            ("backup.zip", &fixtures::zip(&[("holiday.txt", b"private")])),
            ("photo.png", &photo),
            ("sub/deep.gba", &deep),
            ("sub/film.mp4", b"private"),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(&dir.path().join("Attract"), None));
    let mut titles: Vec<_> =
        games(&vault).iter().map(|game| (game.title().to_string(), game.system.clone())).collect();
    titles.sort();
    let expected = [("Orbit Two", "snes"), ("Tide", "snes"), ("moss", "snes")];
    assert_eq!(titles, expected.map(|(title, system)| (title.to_string(), system.to_string())));
    let files = brought(&vault);
    for name in ["orbit.sfc", "moss.sfc", "Tide.cue", "Tide.bin"] {
        assert!(files.iter().any(|file| file == name), "{name}: {files:?}");
    }
    for name in ["taxes", "notes", "backup", "photo", "deep", "film"] {
        assert!(!files.iter().any(|file| file.contains(name)), "{name}: {files:?}");
    }
}

#[test]
fn a_playlist_that_no_list_names_takes_no_title_away() {
    let disc = |number: u8| vec![number; 2048 * 8];
    let dir = beside_stuff(
        "rompath ../Stuff\nromext .iso;.m3u\nsystem Sony PlayStation 2\n",
        "Voyage (Disc 1);Voyage Two;snes\n",
        &[
            ("Voyage (Disc 1).iso", &disc(1)[..]),
            ("Voyage (Disc 2).iso", &disc(2)),
            ("Voyage.m3u", b"Voyage (Disc 1).iso\nVoyage (Disc 2).iso\n"),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(&dir.path().join("Attract"), None));
    let games = games(&vault);
    assert_eq!(games.iter().map(|game| game.title()).collect::<Vec<_>>(), ["Voyage Two"]);
}

#[test]
fn consoles_that_share_a_folder_keep_their_games_apart() {
    let dir = tempdir().unwrap();
    let (orbit, drift) = (rom::snes(5, false), rom::gba(9));
    tree(
        dir.path(),
        &[
            ("attract.cfg", b""),
            ("romlists/All.txt", b"orbit;Orbit Two;snes\ndrift;Drift Two;gba\n"),
            ("emulators/gba.cfg", b"rompath roms\nromext .gba\n"),
            ("emulators/snes.cfg", b"rompath roms\nromext .sfc\n"),
            ("roms/orbit.sfc", &orbit),
            ("roms/drift.gba", &drift),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(dir.path(), None));
    let mut found: Vec<_> =
        games(&vault).iter().map(|game| (game.title().to_string(), game.system.clone())).collect();
    found.sort();
    let expected = [("Drift Two", "gba"), ("Orbit Two", "snes")];
    assert_eq!(found, expected.map(|(title, system)| (title.to_string(), system.to_string())));
}

const ORBIT: &str = "Orbit (World) (Rev 1)";

/// The person has a game of the same name in a folder of their own.
fn with_own_orbit(folder: &str, rompath: &str, bytes: &[u8]) -> TempDir {
    let dir = tempdir().unwrap();
    write(dir.path(), &format!("{folder}/{ORBIT}.gba"), bytes);
    let emulator = format!("executable mgba\nrompath {rompath}\nromext .gba\n");
    let text = format!("{ORBIT};My Own Hack;gba;;2020;Me;Puzzle\n");
    let card = dir.path().join("Attract");
    write(&card, "attract.cfg", b"display GBA\n\tlayout Moss\n\tromlist gba\n");
    write(&card, "romlists/gba.txt", text.as_bytes());
    write(&card, "emulators/gba.cfg", emulator.as_bytes());
    write(&card, &format!("scraper/gba/overview/{ORBIT}.txt"), b"My own text");
    dir
}

#[test]
fn an_export_leaves_the_line_and_description_of_another_game_with_the_same_name() {
    let (_dir, vault) = filled();
    let same = fs::read(find(vault.root(), &format!("{ORBIT}.gba"))).unwrap();
    for (folder, rompath, bytes, stays) in [
        ("Attract/mygames", "mygames", &rom::gba(77), true),
        ("Attract/mygames", "mygames", &same, false),
        // Nobody opens a file outside the destination, even if it is the same.
        ("Outside", "../Outside", &same, true),
    ] {
        let dir = with_own_orbit(folder, rompath, bytes);
        let card = dir.path().join("Attract");
        let theirs = Snapshot::take(&dir.path().join(folder));
        let mut request = request(&vault, "attract-mode", &card);
        request.scope.systems = vec!["gba".into()];
        for _ in 0..2 {
            let planned = plan_export(&vault, &request).notes;
            let is_said = planned.iter().any(|(_, text)| text.contains("stay as they are"));
            assert_eq!(is_said, stays, "{rompath}: {planned:?}");
            export(&vault, &request);
            let text = |path: &str| fs::read_to_string(card.join(path)).unwrap();
            let list = text("romlists/gba.txt");
            assert_eq!(list.contains(&format!("{ORBIT};My Own Hack;")), stays, "{list}");
            assert_eq!(list.matches(ORBIT).count(), 1, "{list}");
            assert!(list.contains("\nDrift;"), "{list}");
            let overview = text(&format!("scraper/gba/overview/{ORBIT}.txt"));
            assert_eq!(overview == "My own text", stays, "{overview}");
        }
        assert!(theirs.diff(&Snapshot::take(&dir.path().join(folder))).is_empty());
    }
}

fn find(folder: &Path, name: &str) -> std::path::PathBuf {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_name().is_some_and(|known| known == name) {
                return path;
            }
        }
    }
    panic!("no {name}")
}
