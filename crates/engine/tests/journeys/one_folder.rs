//! An export into one folder writes the same files as in the version before folders could lie
//! apart, for every target. `one_folder.tsv` holds a digest for each. After a change that is
//! meant, `UPDATE_DOCS=1 cargo test -p engine --test journeys one_folder` writes it again.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::catalog::releases::Media;
use engine::vault::Vault;
use fixtures::{bytes, png, rom, tree};
use formats::model::{Field, MediaType};
use formats::rules::{self, Target};
use formats::systems;
use sha2::{Digest, Sha256};
use std::fs;
use std::iter;
use std::path::Path;
use std::thread;
use tempfile::{TempDir, tempdir};

const EXPECTED: &str = include_str!("one_folder.tsv");

fn library() -> TempDir {
    let home = tempdir().unwrap();
    let list = "<gameList><game><path>./Orbit.gba</path><name>Orbit: One</name><desc>Around the \
                moon.</desc><favorite>true</favorite></game></gameList>";
    let discs = b"Harbour (Disc 1).chd\nHarbour (Disc 2).chd\n";
    let media = "ES-DE/downloaded_media";
    let files = [
        ("ROMs/gba/Orbit.gba".into(), rom::gba(1)),
        ("ROMs/gba/Hacks/Old/Drift.gba".into(), rom::gba(2)),
        ("ROMs/psx/Harbour.m3u".into(), discs.to_vec()),
        ("ROMs/psx/Harbour (Disc 1).chd".into(), bytes(3, 4000)),
        ("ROMs/psx/Harbour (Disc 2).chd".into(), bytes(4, 4000)),
        ("ROMs/arcade/orbitk.zip".into(), fixtures::zip(&[("a.bin", b"a")])),
        ("ROMs/dreamcast/dc_boot.bin".into(), bytes(5, 2048)),
        ("ES-DE/gamelists/gba/gamelist.xml".into(), list.as_bytes().to_vec()),
        ("ES-DE/settings/es_settings.xml".into(), Vec::new()),
        (format!("{media}/gba/covers/Orbit.png"), png(30, 40, [200, 0, 0])),
        (format!("{media}/gba/screenshots/Orbit.png"), png(900, 600, [0, 200, 0])),
        (format!("{media}/gba/videos/Orbit.mp4"), bytes(6, 500)),
        (format!("{media}/psx/covers/Harbour.png"), png(700, 900, [0, 0, 200])),
    ];
    let files: Vec<(&str, &[u8])> =
        files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    tree(home.path(), &files);
    home
}

/// One line for each file. Times and ids differ each time, and the bytes of a smaller picture
/// depend on the library that makes it.
fn lines(root: &Path, folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            lines(root, &path, found);
            continue;
        }
        let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
        let text = if name.ends_with("manifest.tsv") {
            let text = fs::read_to_string(&path).unwrap();
            let rows = text.lines().skip(1).map(|line| {
                let cells: Vec<&str> = line.split('\t').collect();
                let [sha256, size, _, made_from, games, _, path] = cells[..] else {
                    panic!("{line}")
                };
                let of_picture = path.ends_with(".png");
                let written = if of_picture { String::new() } else { format!("{sha256} {size}") };
                // `<vault>/<game>/<time>`
                let game = games.split('/').nth(1).unwrap_or_default();
                format!("{written} {made_from} {game} {path}\n")
            });
            rows.collect()
        } else if name.ends_with(".png") {
            format!("{:?}", colour(&path))
        } else {
            hex(&fs::read(&path).unwrap())
        };
        let parts = name.split('/').map(|part| if part.len() > 40 { "run" } else { part });
        found.push(format!("{} {text}", parts.collect::<Vec<_>>().join("/")));
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Gives the game a title, and uses its screenshot as this kind.
fn change(vault: &Vault, (game, shot): (i64, i64), title: &str, kind: MediaType) {
    vault.catalog.edit(&[game], Field::Title, &Edit::Set(title.into())).unwrap();
    vault.catalog.choose_main_media(shot, kind).unwrap();
}

/// Exports twice to a card of this target: `(number of files, a line for each)`.
fn exported(vault: &Vault, orbit: (i64, i64), target: &Target, card: &Path) -> (usize, String) {
    fs::create_dir(card).unwrap();
    // What a launcher left there: a list with its own game, and someone's own file.
    if let Some(list) = target.lists.first().filter(|list| list.ends_with("gamelist.xml")) {
        let theirs = b"<gameList><game><path>./Mine.gba</path><name>Mine</name></game></gameList>";
        // The launcher's own spelling: `Roms/GBA` and `Roms/gba` are one folder only on a Mac.
        let set = systems::folders(&target.folders).and_then(|set| set.for_system("gba"));
        let folder = set.map_or("gba", |folder| folder.name);
        fixtures::write(card, &list.replace("{folder}", folder), theirs);
    }
    fixtures::write(card, "notes.txt", b"theirs");
    let request = || request(vault, &target.id, card);
    export(vault, &request());
    // The second time updates a list, and a cover that is another picture now.
    change(vault, orbit, "Orbit: Two", MediaType::Cover);
    export(vault, &request());
    assert!(plan_export(vault, &request()).is_up_to_date());
    change(vault, orbit, "Orbit: One", MediaType::Screenshot);

    let mut found = Vec::new();
    lines(card, card, &mut found);
    found.sort();
    (found.len(), found.join("\n"))
}

#[test]
fn one_folder_gets_exactly_the_files_that_it_always_got() {
    let home = library();
    let source = read(home.path(), None);
    let targets: Vec<&Target> = rules::all().iter().collect();
    // Each group has a vault of its own, because one after the other takes long.
    let some = |targets: &[&Target]| {
        let (dir, vault) = new_vault();
        import(&vault, &source);
        let orbit = game(&vault, "Orbit: One");
        let is_shot = |media: &&Media| media.kind == MediaType::Screenshot;
        let orbit = (orbit.id, orbit.media.iter().find(is_shot).unwrap().id);
        // The first target of a group starts as the others do, with details that were changed.
        change(&vault, orbit, "Orbit: One", MediaType::Cover);
        change(&vault, orbit, "Orbit: One", MediaType::Screenshot);
        let of = |target: &&Target| exported(&vault, orbit, target, &dir.path().join(&target.id));
        targets.iter().map(of).collect::<Vec<_>>()
    };
    let found: Vec<(usize, String)> = thread::scope(|scope| {
        let groups: Vec<_> =
            targets.chunks(3).map(|group| scope.spawn(move || some(group))).collect();
        groups.into_iter().flat_map(|group| group.join().unwrap()).collect()
    });
    let line = |(target, (files, text)): (&&Target, &(usize, String))| {
        format!("{}\t{files}\t{}\n", target.id, hex(text.as_bytes()))
    };
    let result: String = targets.iter().zip(&found).map(line).collect();
    if std::env::var_os("UPDATE_DOCS").is_some() {
        let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/journeys/one_folder.tsv");
        fs::write(place, &result).unwrap();
        return;
    }
    let expected = EXPECTED.lines().chain(iter::repeat(""));
    for ((now, expected), (_, text)) in result.lines().zip(expected).zip(&found) {
        assert_eq!(now, expected, "other files:\n{text}");
    }
}
