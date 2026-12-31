//! A second export that stops half-way, on cards whose lists name every picture.

use crate::support::*;
use engine::export::write::resume;
use engine::media;
use engine::progress::Progress;
use engine::vault::Vault;
use fixtures::{jpeg, png, rom, tree};
use formats::model::MediaType;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tempfile::tempdir;

/// Ends the export at its `at`th step, like the person or like a crash.
pub struct End {
    pub at: u32,
    pub step: AtomicU32,
    pub crash: bool,
}

impl End {
    /// For a test that stops at one step after the other until an export finishes. It would go on
    /// forever with an export that fails by itself, or that has no last step.
    pub fn check(&self, finished: bool) {
        let was_told = self.step.load(Ordering::Relaxed) > self.at;
        assert!(finished || was_told, "the export failed before step {}", self.at);
        assert!(self.at < 200, "the export does not come to an end");
    }
}

impl Progress for End {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        self.cancelled();
    }

    fn cancelled(&self) -> bool {
        let step = self.step.fetch_add(1, Ordering::Relaxed);
        assert!(!(self.crash && step == self.at), "killed");
        step >= self.at
    }
}

/// Everything that the lists of a card name.
fn listed(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with(".retro-vault-sync") {
            found.extend(listed(&path));
        } else if path.to_string_lossy().ends_with("gamelist.xml") {
            let text = fs::read_to_string(&path).unwrap();
            let named = text.split(">./").skip(1).filter_map(|rest| rest.split('<').next());
            found.extend(named.map(|name| folder.join(name)));
        } else if path.ends_with("manifests/retro-vault-sync.json") {
            found.extend(steam_listed(&path));
        }
    }
    found
}

/// Steam ROM Manager's list names the games, and its parser finds a picture by the title.
fn steam_listed(list: &Path) -> Vec<PathBuf> {
    let card = list.ancestors().nth(4).unwrap();
    let mut found = Vec::new();
    for item in formats::steam_srm::read(&fs::read(list).unwrap()).unwrap() {
        let file = item["romFile"].as_str().unwrap().strip_prefix("/home/ada/").unwrap();
        found.push(card.join(file));
        let title = item["title"].as_str().unwrap();
        let picture = |kind| card.join(format!("Emulation/steam-rom-manager/tall/{title}.{kind}"));
        found.push(Some(picture("jpg")).filter(|jpg| jpg.exists()).unwrap_or(picture("png")));
    }
    found
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let place = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &place);
        } else {
            fs::copy(entry.path(), place).unwrap();
        }
    }
}

fn library(home: &Path) {
    let covers = "ES-DE/downloaded_media/gba/covers";
    let entry = |name| format!("<game><path>./{name}.gba</path><name>The {name}</name></game>");
    let list = format!("<gameList>{}{}</gameList>", entry("Orbit"), entry("Kite"));
    let files = [
        ("ROMs/gba/Orbit.gba", rom::gba(1)),
        ("ROMs/gba/Kite.gba", rom::gba(2)),
        (&*format!("{covers}/Orbit.png"), png(30, 30, [200, 0, 0])),
        (&*format!("{covers}/Kite.png"), png(30, 30, [0, 200, 0])),
        ("ES-DE/gamelists/gba/gamelist.xml", list.into_bytes()),
        ("ES-DE/settings/es_settings.xml", Vec::new()),
    ];
    tree(home, &files.each_ref().map(|(path, bytes)| (*path, &bytes[..])));
}

/// The two covers become JPEG files.
fn change_covers(vault: &Vault, folder: &Path) {
    for (title, colour) in [("Orbit", [0, 0, 200]), ("Kite", [200, 200, 0])] {
        let file = folder.join(format!("{title}.jpg"));
        fs::write(&file, jpeg(30, 30, colour)).unwrap();
        let title = format!("The {title}");
        media::add(vault, game(vault, &title).id, MediaType::Cover, &file, &()).unwrap();
        let new = game(vault, &title).media.iter().map(|media| media.id).max().unwrap();
        vault.catalog.choose_main_media(new, MediaType::Cover).unwrap();
    }
}

/// Stops at every step, or every few steps, goes on in one of the two ways, and looks at the
/// lists each time.
fn stops_anywhere(target: &str, every: u32, crash: bool, continues: bool) {
    let home = tempdir().unwrap();
    library(home.path());
    let (dir, mut vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let first = tempdir().unwrap();
    export(&vault, &request(&vault, target, first.path()));
    // RetroPie shows `image`, so the cover is there and in `thumbnail`.
    let pictures = if target == "retropie" { 2 } else { 1 };
    assert_eq!(listed(first.path()).len(), 2 + 2 * pictures);
    let mut types = ("png", "jpg");
    if target == "spruceos" {
        types = ("qoi", "png");
        for title in ["Orbit", "Kite"] {
            let picture = first.path().join(format!("Roms/GBA/Imgs/{title}.png"));
            fs::rename(&picture, picture.with_extension("qoi")).unwrap();
        }
        // The list names what the device made out of the pictures.
        export(&vault, &request(&vault, target, first.path()));
        assert!(listed(first.path()).iter().all(|file| file.is_file()));
    }
    if target == "steam-rom-manager" {
        // The pictures get the canvas of Steam's library, as PNG, and a JPEG beside one would be
        // found too.
        types = ("jpg", "png");
    }
    let (old, new) = types;
    change_covers(&vault, dir.path());

    let place = vault.root().to_path_buf();
    let gone = |card: &Path| listed(card).into_iter().find(|file| !file.is_file());
    let mut finished = false;
    let mut at = 0;
    while !finished {
        let card = dir.path().join(format!("card {at}"));
        copy(first.path(), &card);
        let request = request(&vault, target, &card);
        let plan = plan_export(&vault, &request);
        let end = End { at, step: AtomicU32::new(0), crash };
        let result = catch_unwind(AssertUnwindSafe(|| write(&vault, plan, &end)));
        finished = matches!(result, Ok(Ok(_)));
        end.check(finished);
        assert_eq!(gone(&card), None, "step {at}");

        // The app starts again.
        drop(vault);
        vault = Vault::open(&place).unwrap();
        if continues && !finished {
            let operation = vault.catalog.operations().unwrap()[0].id;
            resume(&vault, operation, &()).unwrap();
        } else {
            export(&vault, &request);
        }
        assert_eq!(gone(&card), None, "step {at}, after going on");
        let is_new = |file: &&PathBuf| file.extension().unwrap() == new;
        let named = listed(&card);
        assert_eq!(named.iter().filter(is_new).count(), 2 * pictures, "step {at}");
        let left = named.iter().map(|file| file.with_extension(old)).find(|file| file.exists());
        assert_eq!(left, None, "step {at}: it would be shown instead of the new one");
        for picture in named.iter().filter(is_new) {
            let before = first.path().join(picture.strip_prefix(&card).unwrap());
            assert_ne!(fs::read(picture).ok(), fs::read(before).ok(), "step {at}: the old picture");
        }
        assert!(plan_export(&vault, &request).is_up_to_date(), "step {at}");
        at += every;
    }
    assert!(at > 10, "only {at} steps");
}

#[test]
fn an_export_to_batocera_that_the_person_stops_leaves_no_list_with_an_absent_file() {
    stops_anywhere("batocera", 1, false, true);
}

#[test]
fn an_export_to_knulli_that_crashes_leaves_no_list_with_an_absent_file() {
    stops_anywhere("knulli", 3, true, true);
}

#[test]
fn a_new_export_to_retropie_ends_what_a_crash_left_and_no_list_names_an_absent_file() {
    // Looking for a running EmulationStation takes its time.
    stops_anywhere("retropie", 6, true, false);
}

#[test]
fn an_export_to_steam_rom_manager_that_the_person_stops_leaves_no_list_with_an_absent_file() {
    stops_anywhere("steam-rom-manager", 1, false, true);
}

#[test]
fn an_export_to_spruceos_that_crashes_leaves_no_list_with_an_absent_file() {
    stops_anywhere("spruceos", 1, true, true);
}
