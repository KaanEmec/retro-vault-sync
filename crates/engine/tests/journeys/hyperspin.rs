//! HyperSpin 1 with its numbered artwork folders, and the folders prepared for HyperSpin 2.

use crate::support::*;
use engine::export::report::LossKind;
use engine::import::plan::{ArtworkExample, Blocker};
use engine::import::{Choices, remembered};
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{TempDir, tempdir};

const LIST: &str = r#"<menu>
	<game name="Orbit (World)" index="true" image="o">
		<description>Orbit</description>
		<manufacturer>Moss & Co</manufacturer>
		<year>1998</year>
		<enabled>Yes</enabled>
	</game>
	<game name="Tide" index="true" image="t">
		<description>Tide</description>
		<enabled>No</enabled>
	</game>
</menu>
"#;

const RED: Colour = [220, 20, 20];
const GREEN: Colour = [20, 220, 20];

/// Two consoles with an `Artwork1` of their own.
fn cabinet() -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let root = dir.path().join("HyperSpin");
    let gba = "Nintendo Game Boy Advance";
    let snes = "Super Nintendo Entertainment System";
    let moss = "<menu><game name=\"Moss\"><description>Moss</description></game></menu>";
    let picture = |red| png(200, 300, [red, 20, 20]);
    tree(
        &root,
        &[
            ("HyperSpin.exe", b""),
            ("Databases/Main Menu/Main Menu.xml", b"<menu></menu>"),
            (&format!("Databases/{gba}/{gba}.xml"), LIST.as_bytes()),
            (&format!("Databases/{snes}/{snes}.xml"), moss.as_bytes()),
            (&format!("Roms/{gba}/Orbit (World).gba"), &rom::gba(21)),
            (&format!("Roms/{gba}/Tide.gba"), &rom::gba(22)),
            (&format!("Roms/{snes}/Moss.sfc"), &rom::snes(23, false)),
            (&format!("Media/{gba}/Images/Wheel/Tide.png"), &png(200, 80, GREEN)),
            (&format!("Media/{gba}/Images/Artwork1/Orbit (World).png"), &png(200, 300, RED)),
            (&format!("Media/{gba}/Images/Artwork1/Tide.png"), &picture(100)),
            (&format!("Media/{snes}/Images/Artwork1/Moss.png"), &picture(150)),
        ],
    );
    (dir, root)
}

fn kinds(vault: &Vault, title: &str) -> Vec<MediaType> {
    game(vault, title).media.iter().map(|media| media.kind).collect()
}

#[test]
fn an_answer_about_artwork1_counts_for_all_games_of_that_console_and_is_remembered() {
    let (_dir, root) = cabinet();
    let before = Snapshot::take(&root);
    let source = read(&root, None);
    let (_other, vault) = new_vault();
    let plan = plan_import(&vault, &source, &Choices::default());
    assert_eq!(plan.blockers, [Blocker::Question]);
    let [gba, snes] = &plan.artwork[..] else { panic!("{:?}", plan.artwork) };
    assert_eq!((&*gba.id, gba.files), ("Nintendo Game Boy Advance/Artwork1", 2));
    assert_eq!((&*snes.id, snes.files), ("Super Nintendo Entertainment System/Artwork1", 1));
    let pictures: Vec<&Path> = source.pictures().collect();
    let example = |example: &ArtworkExample| {
        let path = pictures[example.picture];
        assert!(path.ends_with(format!("Artwork1/{}", path.file_name().unwrap().display())));
        (example.game.clone(), colour(path))
    };
    let examples: Vec<_> = gba.examples.iter().map(example).collect();
    assert_eq!(examples, [("Orbit".into(), RED), ("Tide".into(), [100, 20, 20])]);

    let mut choices = Choices::default();
    choices.artwork.insert(gba.id.clone(), MediaType::Cover);
    assert_eq!(plan_import(&vault, &source, &choices).blockers, [Blocker::Question]);
    choices.artwork.insert(snes.id.clone(), MediaType::PhysicalMedia);
    let planned = plan_import(&vault, &source, &choices);
    assert_eq!(planned.blockers, []);
    let covers = planned.media.iter().find(|media| media.kind == MediaType::Cover);
    assert_eq!(covers.map(|media| media.files), Some(2));

    import_with(&vault, &source, &choices);
    assert_eq!(kinds(&vault, "Orbit"), [MediaType::Cover]);
    assert_eq!(kinds(&vault, "Tide"), [MediaType::Cover, MediaType::Logo]);
    assert_eq!(kinds(&vault, "Moss"), [MediaType::PhysicalMedia]);
    let tide = game(&vault, "Tide");
    assert_eq!(tide.fields[&Field::Hidden].shown(), Some("true"));
    assert_eq!(remembered(&source, &vault).unwrap().artwork, choices.artwork);
    assert!(before.diff(&Snapshot::take(&root)).is_empty(), "the source changed");
}

#[test]
fn artwork_of_games_that_stay_out_is_no_question() {
    let (_dir, root) = cabinet();
    let source = read(&root, None);
    let (_other, vault) = new_vault();
    let picked = Some(["Super Nintendo Entertainment System/Moss.sfc".to_string()].into());
    let plan = plan_import(&vault, &source, &Choices { picked, ..Choices::default() });
    let asked: Vec<&str> = plan.artwork.iter().map(|folder| folder.id.as_str()).collect();
    assert_eq!(asked, ["Super Nintendo Entertainment System/Artwork1"]);
}

fn files(folder: &Path, below: &str, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder.join(below)).unwrap() {
        let name = entry.as_ref().unwrap().file_name().to_string_lossy().into_owned();
        let path = if below.is_empty() { name } else { format!("{below}/{name}") };
        match entry.unwrap().path().is_dir() {
            // The app's own notes about the export.
            true if path == ".retro-vault-sync" => {}
            true => files(folder, &path, found),
            false => found.push(path),
        }
    }
    found.sort();
}

#[test]
fn a_hyperspin_2_export_has_no_list_and_the_report_says_that_titles_stay_behind() {
    let (_dir, root) = cabinet();
    let source = read(&root, None);
    let (_other, vault) = new_vault();
    let artwork = [
        ("Nintendo Game Boy Advance/Artwork1".to_string(), MediaType::Cover),
        ("Super Nintendo Entertainment System/Artwork1".to_string(), MediaType::Cover),
    ];
    import_with(&vault, &source, &Choices { artwork: artwork.into(), ..Choices::default() });

    let there = tempdir().unwrap();
    fs::create_dir_all(there.path().join(".HyperHQ")).unwrap();
    fs::write(there.path().join(".HyperHQ/main.hsdata"), b"private").unwrap();
    let report = export(&vault, &request(&vault, "hyperspin-2", there.path()));
    let mut found = Vec::new();
    files(there.path(), "", &mut found);
    assert_eq!(
        found,
        [
            ".HyperHQ/main.hsdata",
            "Media/Nintendo Game Boy Advance/Boxes - 2D/Orbit (World).png",
            "Media/Nintendo Game Boy Advance/Boxes - 2D/Tide.png",
            "Media/Nintendo Game Boy Advance/Logos - Game/Tide.png",
            "Media/Super Nintendo Entertainment System/Boxes - 2D/Moss.png",
            "Roms/Nintendo Game Boy Advance/Orbit (World).gba",
            "Roms/Nintendo Game Boy Advance/Tide.gba",
            "Roms/Super Nintendo Entertainment System/Moss.sfc",
        ]
    );
    assert_eq!(fs::read(there.path().join(".HyperHQ/main.hsdata")).unwrap(), b"private");
    // The other two are named like their files.
    let titles = report.losses.iter().find(|loss| loss.field == Some(Field::Title)).unwrap();
    assert_eq!((titles.kind, &*titles.text()), (LossKind::Field, "1 title won't show."));
    assert!(report.steps.iter().any(|step| step.contains("Auto Import")));
}
