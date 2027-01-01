//! HyperSpin 1 with its numbered artwork folders, and the folders prepared for HyperSpin 2.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::export::report::LossKind;
use engine::import::enrich::{Kind, Overwrite, Rule, differences};
use engine::import::match_certainty::candidates;
use engine::import::plan::{ArtworkExample, Blocker};
use engine::import::{Choices, compare, remembered};
use engine::reference::Reference;
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree, zip};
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

/// A vault with a Mega Drive and a Game Boy Advance game.
fn two_consoles() -> (TempDir, Vault) {
    let plain = tempdir().unwrap();
    tree(
        plain.path(),
        &[("megadrive/Tide.md", &rom::mega_drive(32)), ("gba/Orbit.gba", &rom::gba(33))],
    );
    let (dir, vault) = new_vault();
    import(&vault, &read(plain.path(), None));
    (dir, vault)
}

#[test]
fn an_export_follows_the_consoles_that_a_person_has_named() {
    let (_dir, vault) = two_consoles();
    let theirs = "Sega Mega Drive";
    let there = |files: &[(&str, &[u8])]| {
        let dir = tempdir().unwrap();
        tree(dir.path(), files);
        dir
    };
    // A wheel whose games are somewhere else, so there is no folder for them.
    let list = b"<menu><game name=\"Moss\"><description>My Moss</description></game></menu>";
    let root = there(&[(&format!("Databases/{theirs}/{theirs}.xml"), list)]);
    let report = export(&vault, &request(&vault, "hyperspin", root.path()));
    assert_eq!(report.notices, []);
    let written = root.path().join(format!("Databases/{theirs}/{theirs}.xml"));
    let written = fs::read_to_string(written).unwrap();
    assert!(written.contains("My Moss") && written.contains("name=\"Tide\""), "{written}");
    assert!(root.path().join(format!("Roms/{theirs}/Tide.md")).is_file());
    assert!(!root.path().join("Databases/Sega Genesis").exists());

    // HyperSpin 2 has no list, only its folders of pictures.
    let root = there(&[(&format!("Media/{theirs}/Logos - Game/Moss.png"), b"mine")]);
    export(&vault, &request(&vault, "hyperspin-2", root.path()));
    assert!(root.path().join(format!("Roms/{theirs}/Tide.md")).is_file());

    let settings = format!("collections/{theirs}/settings.conf");
    let root = there(&[(&settings, b"list.extensions = md\n")]);
    export(&vault, &request(&vault, "retrofe", root.path()));
    assert!(root.path().join(format!("collections/{theirs}/roms/Tide.md")).is_file());
    assert!(!root.path().join("collections/Sega Genesis").exists());
}

#[test]
fn a_games_folder_that_the_settings_move_away_is_said_before_the_export() {
    let (_dir, vault) = two_consoles();
    let ini = b"[exe info]\nrompath=D:\\Sets\n";
    let conf = b"list.path = D:/Sets\nlist.extensions = md\n";
    for (target, path, text) in [
        ("hyperspin", "Settings/Sega Genesis.ini", &ini[..]),
        ("retrofe", "collections/Sega Genesis/settings.conf", conf),
    ] {
        let root = tempdir().unwrap();
        tree(root.path(), &[(path, text)]);
        let plan = plan_export(&vault, &request(&vault, target, root.path()));
        let said: Vec<String> = plan.notices.iter().map(|notice| notice.text()).collect();
        let [said] = &said[..] else { panic!("{target}: {said:?}") };
        assert!(said.contains("Sega Genesis") && said.contains("Sets"), "{said}");
    }
}

#[test]
fn a_list_alone_brings_titles_and_pictures_to_games_of_the_vault() {
    let (_dir, root) = cabinet();
    let (_other, vault) = new_vault();
    let plain = tempdir().unwrap();
    tree(plain.path(), &[("gba/Tide.gba", &rom::gba(22))]);
    import(&vault, &read(plain.path(), None));
    fs::remove_dir_all(root.join("Roms/Nintendo Game Boy Advance")).unwrap();
    let source = read(&root, None);
    assert!(source.notes.iter().any(|note| note.code == "list-without-folder"));

    let matches = |choices: &Choices| {
        let compared = compare(&source, &vault, &()).unwrap();
        candidates(&vault, &source, &compared, choices, &Reference::none(), &()).unwrap()
    };
    let found = matches(&Choices::default());
    let [tide] = &found[..] else { panic!("{} candidates", found.len()) };
    let mut choices = Choices { no_new_games: true, ..Choices::default() };
    choices.matched.insert(tide.key.clone(), tide.suggestions[0].release);
    choices.artwork.insert("Nintendo Game Boy Advance/Artwork1".into(), MediaType::Cover);
    import_with(&vault, &source, &choices);
    assert_eq!(kinds(&vault, "Tide"), [MediaType::Cover, MediaType::Logo]);
}

#[test]
fn an_answer_about_artwork_counts_wherever_covers_are_compared() {
    let (_dir, root) = cabinet();
    let id = "Nintendo Game Boy Advance/Artwork1";
    let as_cover = |choices: Choices| Choices {
        artwork: [(id.to_string(), MediaType::Cover)].into(),
        ..choices
    };
    let ask = Overwrite { all: Rule::Ask, ..Overwrite::default() };
    // The vault has Tide in another file, and Orbit as it is here, both with another cover.
    let old = tempdir().unwrap();
    tree(
        old.path(),
        &[
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/", b""),
            ("ROMs/gba/Orbit (World).gba", &rom::gba(21)),
            ("ROMs/gba/Tide.gba", &rom::gba(99)),
            ("ES-DE/downloaded_media/gba/covers/Orbit (World).png", &png(200, 300, GREEN)),
            ("ES-DE/downloaded_media/gba/covers/Tide.png", &png(200, 300, GREEN)),
        ],
    );
    let (_other, vault) = new_vault();
    import(&vault, &read(old.path(), None));
    let source = read(&root, None);
    let compared = compare(&source, &vault, &()).unwrap();

    let covers = |choices: &Choices| {
        let found = differences(&vault, &source, &compared, choices, &[]).unwrap();
        found.iter().filter(|one| one.kind == Kind::Media(MediaType::Cover)).count()
    };
    let asked = Choices { overwrite: ask, ..Choices::default() };
    assert_eq!(covers(&asked), 0, "nobody has said yet what it is");
    assert_eq!(covers(&as_cover(asked)), 1, "the cover of Orbit");

    let cover = |choices: &Choices| {
        let found = candidates(&vault, &source, &compared, choices, &Reference::none(), &());
        let found = found.unwrap();
        let tide = found.iter().find(|one| one.key.ends_with("/Tide.gba")).unwrap();
        tide.cover.as_deref().map(colour)
    };
    assert_eq!(cover(&Choices::default()), None);
    assert_eq!(cover(&as_cover(Choices::default())), Some([100, 20, 20]));
}

#[test]
fn an_answer_stays_for_an_import_that_did_not_need_it() {
    let (_dir, root) = cabinet();
    let source = read(&root, None);
    let (_other, vault) = new_vault();
    let gba = ("Nintendo Game Boy Advance/Artwork1".to_string(), MediaType::Cover);
    let snes = ("Super Nintendo Entertainment System/Artwork1".to_string(), MediaType::Box3d);
    for (game, answer) in [
        ("Nintendo Game Boy Advance/Tide.gba", &gba),
        ("Super Nintendo Entertainment System/Moss.sfc", &snes),
    ] {
        let picked = Some([game.to_string()].into());
        let artwork = [answer.clone()].into();
        import_with(&vault, &source, &Choices { picked, artwork, ..Choices::default() });
    }
    assert_eq!(remembered(&source, &vault).unwrap().artwork, [gba, snes].into());
}

#[test]
fn artwork_is_no_question_when_every_picture_is_skipped() {
    let (_dir, root) = cabinet();
    let source = read(&root, None);
    let (_other, vault) = new_vault();
    let overwrite = Overwrite { all: Rule::Skip, ..Overwrite::default() };
    let plan = plan_import(&vault, &source, &Choices { overwrite, ..Choices::default() });
    assert_eq!((plan.artwork.len(), plan.blockers), (0, vec![]));
}

/// Only what the lists name comes out of a folder that isn't the launcher's own.
#[test]
fn a_games_folder_beside_the_launcher_brings_no_private_files() {
    let dir = tempdir().unwrap();
    let stuff = dir.path().join("Stuff");
    let cue =
        b"FILE \"Voyage (Track 1).bin\" BINARY\n  TRACK 01 MODE1/2048\n    INDEX 01 00:00:00\n";
    tree(
        &stuff,
        &[
            ("Orbit.gba", &rom::gba(31)),
            ("Moss.sfc", &rom::snes(32, false)),
            ("Voyage.cue", cue),
            ("Voyage (Track 1).bin", &[7; 4096]),
            ("Taxes.zip", &zip(&[("taxes.txt", b"private")])),
            ("Taxes.pdf", b"private"),
            ("Photos/Me.png", &png(20, 20, RED)),
        ],
    );
    let (gba, snes) = ("Nintendo Game Boy Advance", "Super Nintendo Entertainment System");
    let menu = |name: &str| format!("<menu><game name=\"{name}\"/></menu>");
    let hyperspin = dir.path().join("HyperSpin");
    let ini = b"[exe info]\nrompath=..\\Stuff\n";
    let psx = "Sony PlayStation";
    tree(
        &hyperspin,
        &[
            ("HyperSpin.exe", b""),
            ("Media/Main Menu/x.txt", b""),
            ("Databases/Main Menu/Main Menu.xml", b"<menu></menu>"),
            (&format!("Databases/{gba}/{gba}.xml"), menu("Orbit").as_bytes()),
            (&format!("Databases/{snes}/{snes}.xml"), menu("Moss").as_bytes()),
            (&format!("Databases/{psx}/{psx}.xml"), menu("Voyage").as_bytes()),
            (&format!("Settings/{gba}.ini"), ini),
            (&format!("Settings/{snes}.ini"), ini),
            (&format!("Settings/{psx}.ini"), ini),
        ],
    );
    let retrofe = dir.path().join("RetroFE");
    let conf = |kind: &str| format!("list.path = ../Stuff\nlist.extensions = {kind}\n");
    tree(
        &retrofe,
        &[
            ("settings.conf", b"layout = Moss\n"),
            ("layouts/Moss/layout.xml", b"<layout/>"),
            (&format!("collections/{gba}/settings.conf"), conf("gba").as_bytes()),
            (&format!("collections/{snes}/settings.conf"), conf("sfc").as_bytes()),
            (&format!("collections/{psx}/settings.conf"), conf("cue").as_bytes()),
        ],
    );
    for root in [hyperspin, retrofe] {
        let (_other, vault) = new_vault();
        import(&vault, &read(&root, None));
        let mut found = Vec::new();
        files(vault.root(), "", &mut found);
        let names: Vec<&str> = found.iter().map(|path| path.rsplit('/').next().unwrap()).collect();
        assert!(
            !names.iter().any(|name| name.contains("Taxes") || name.contains("Me")),
            "{names:?}"
        );
        for (title, console) in [("Orbit", "gba"), ("Moss", "snes"), ("Voyage", "psx")] {
            let game = game(&vault, title);
            assert_eq!(game.system, console, "{title} from {}", root.display());
        }
        assert!(names.contains(&"Voyage (Track 1).bin"), "{names:?}");
    }
}

/// A list, favourites and a game of the person that has the name of ours.
fn with_their_orbit(root: &Path, more: &[(&str, &[u8])]) -> [(String, Vec<u8>); 2] {
    let line = "<game name=\"Orbit\"><description>Theirs</description></game>";
    let list = format!("<menu>{line}</menu>").into_bytes();
    let kept = [
        ("Databases/Sega Genesis/Sega Genesis.xml".to_string(), list),
        ("Databases/Sega Genesis/favorites.txt".to_string(), b"Moss\r\n".to_vec()),
    ];
    tree(root, more);
    kept.iter().for_each(|(path, bytes)| tree(root, &[(path, bytes)]));
    kept
}

/// A vault with a favourite Mega Drive game.
fn favourite_orbit() -> (TempDir, Vault) {
    let plain = tempdir().unwrap();
    let list = b"<gameList><game><path>./Orbit.md</path><name>Ours</name>\
        <favorite>true</favorite></game></gameList>";
    tree(
        plain.path(),
        &[
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/megadrive/gamelist.xml", list),
            ("ROMs/megadrive/Orbit.md", &rom::mega_drive(41)),
        ],
    );
    let (dir, vault) = new_vault();
    import(&vault, &read(plain.path(), None));
    (dir, vault)
}

#[test]
fn an_entry_for_another_file_with_the_name_of_ours_stays() {
    let (_dir, vault) = favourite_orbit();
    let lists = |root: &Path, files: &[(String, Vec<u8>)]| {
        files.iter().all(|(path, bytes)| fs::read(root.join(path)).unwrap() == *bytes)
    };
    let there = tempdir().unwrap();
    let kept = with_their_orbit(there.path(), &[("Roms/Sega Genesis/Orbit.zip", b"another")]);
    let request = request(&vault, "hyperspin", there.path());
    let report = export(&vault, &request);
    assert!(lists(there.path(), &kept));
    let is_said = |note: &(String, String)| note.1.contains("Orbit.zip");
    assert!(report.notes.iter().any(is_said), "{:?}", report.notes);

    // The entry is about our game when no other file has the name, also in the next export.
    fs::remove_file(there.path().join("Roms/Sega Genesis/Orbit.zip")).unwrap();
    for _ in 0..2 {
        let report = export(&vault, &request);
        assert!(!report.notes.iter().any(is_said));
        let list = fs::read_to_string(there.path().join(&kept[0].0)).unwrap();
        assert!(list.contains("<description>Ours</description>"), "{list}");
    }

    let there = tempdir().unwrap();
    let list = "meta/hyperlist/Sega Genesis.xml";
    let theirs = b"<menu><game name=\"Orbit\"><description>Theirs</description></game></menu>";
    let story = "collections/Sega Genesis/medium_artwork/story/Orbit.txt";
    tree(
        there.path(),
        &[(list, theirs), (story, b"x"), ("collections/Sega Genesis/roms/Orbit.zip", b"another")],
    );
    export(&vault, &self::request(&vault, "retrofe", there.path()));
    assert_eq!(fs::read(there.path().join(list)).unwrap(), theirs);
    assert!(!there.path().join("collections/Sega Genesis/playlists/favorites.txt").exists());
}

/// RocketLauncher can lie in HyperSpin, beside it, or where HyperSpin's settings say.
#[test]
fn the_games_folder_of_a_rocketlauncher_anywhere_counts() {
    let (_dir, vault) = favourite_orbit();
    let emulators = "Settings/Sega Genesis/Emulators.ini";
    let main = |path: &str| format!("[Main]\r\nHyperlaunch_Path={path}\r\n");
    for (place, setting, games, is_ours) in [
        ("HyperSpin/RocketLauncher", None, "D:\\Games\\MD", false),
        // Their folder on another drive can end like ours.
        ("HyperSpin/RocketLauncher", None, "D:\\Roms\\Sega Genesis", false),
        ("HyperSpin/RocketLauncher", None, "D:\\HyperSpin\\Roms\\Sega Genesis\\", true),
        ("HyperSpin/RocketLauncher", None, "..\\Roms\\Sega Genesis", true),
        ("RocketLauncher", None, "D:\\Games\\MD|E:\\More", false),
        ("RocketLauncher", None, "..\\Roms\\Sega Genesis", false),
        ("RocketLauncher", None, "E:\\More|..\\HyperSpin\\Roms\\Sega Genesis\\", true),
        ("Tools/RL", Some("..\\Tools\\RL\\"), "D:\\Games\\MD", false),
        ("Tools/RL", Some("..\\Tools\\RL"), "..\\..\\HyperSpin\\Roms\\Sega Genesis", true),
        // Nobody can read these settings.
        ("Tools/RL", Some("..\\Gone"), "..\\..\\HyperSpin\\Roms\\Sega Genesis", false),
        // An old setting that nothing uses.
        (
            "RocketLauncher",
            Some("C:\\Gone\\HyperLaunch"),
            "..\\HyperSpin\\Roms\\Sega Genesis",
            true,
        ),
    ] {
        let label = format!("{place} {setting:?} {games}");
        let dir = tempdir().unwrap();
        let root = dir.path().join("HyperSpin");
        let kept = with_their_orbit(&root, &[]);
        let ini = format!("[ROMS]\r\nRom_Path={games}\r\n");
        tree(&dir.path().join(place), &[(emulators, ini.as_bytes())]);
        if let Some(setting) = setting {
            tree(&root, &[("Settings/Settings.ini", main(setting).as_bytes())]);
        }
        let request = request(&vault, "hyperspin", &root);
        let notices = plan_export(&vault, &request).notices.len();
        assert_eq!(notices, usize::from(!is_ours), "{label}");
        export(&vault, &request);
        let is_kept = fs::read(root.join(&kept[0].0)).unwrap() == kept[0].1;
        assert_eq!(is_kept, !is_ours, "{label}");
        let favorites = fs::read_to_string(root.join(&kept[1].0)).unwrap();
        assert_eq!(favorites.contains("Orbit"), is_ours, "{label}");
    }
}

#[test]
fn the_tracks_of_our_disc_are_no_other_game() {
    let plain = tempdir().unwrap();
    let cue = b"FILE \"Orbit.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
    tree(plain.path(), &[("psx/Orbit.cue", cue), ("psx/Orbit.bin", &[5; 4704])]);
    let (_dir, vault) = new_vault();
    import(&vault, &read(plain.path(), None));
    let there = tempdir().unwrap();
    for _ in 0..2 {
        let report = export(&vault, &request(&vault, "hyperspin", there.path()));
        assert!(report.notes.is_empty(), "{:?}", report.notes);
    }
}

#[test]
fn an_entry_for_a_game_in_a_folder_of_its_own_stays() {
    let (_dir, vault) = favourite_orbit();
    for file in ["Orbit/Orbit.zip", "Orbit/Orbit.md"] {
        let there = tempdir().unwrap();
        let path = format!("Roms/Sega Genesis/{file}");
        let kept = with_their_orbit(there.path(), &[(&path, b"another")]);
        for _ in 0..2 {
            let report = export(&vault, &request(&vault, "hyperspin", there.path()));
            assert!(report.notes.iter().any(|(_, text)| text.contains(file)), "{:?}", report.notes);
            for (path, bytes) in &kept {
                assert_eq!(fs::read(there.path().join(path)).unwrap(), *bytes, "{file}: {path}");
            }
        }
    }
}

/// A library goes back to a copy of itself, such as on another drive.
#[test]
fn a_disc_game_in_a_folder_of_its_own_is_the_same_game_there_and_back() {
    let cue = |name: &str| format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n");
    let disc = |name: &str, content: u8| {
        [(format!("{name}.cue"), cue(name).into()), (format!("{name}.bin"), vec![content; 4704])]
    };
    let playlist = b"Orbit (Disc 1).cue\nOrbit (Disc 2).cue\n".to_vec();
    let mut two_discs = vec![("Orbit.m3u".to_string(), playlist)];
    two_discs.extend(disc("Orbit (Disc 1)", 6));
    two_discs.extend(disc("Orbit (Disc 2)", 7));
    let list = "Databases/Sony PlayStation/Sony PlayStation.xml";
    let entry = b"<menu><game name=\"Orbit\"><description>Orbit</description></game></menu>";
    for files in [disc("Orbit", 5).to_vec(), two_discs] {
        let (source, copy) = (tempdir().unwrap(), tempdir().unwrap());
        for root in [source.path(), copy.path()] {
            let menu = ("Databases/Main Menu/Main Menu.xml", &b"<menu></menu>"[..]);
            tree(
                root,
                &[("HyperSpin.exe", b""), menu, ("Media/Main Menu/x.txt", b""), (list, entry)],
            );
            for (name, bytes) in &files {
                tree(root, &[(&format!("Roms/Sony PlayStation/Orbit/{name}"), bytes)]);
            }
        }
        let (_dir, vault) = new_vault();
        import(&vault, &read(source.path(), None));
        let [game] = &games(&vault)[..] else { panic!("one game") };
        for title in ["Orbit Two", "Orbit Three"] {
            let title = Edit::Set(title.into());
            vault.catalog.edit(&[game.id], Field::Title, &title).unwrap();
            let report = export(&vault, &request(&vault, "hyperspin", copy.path()));
            let list = fs::read_to_string(copy.path().join(list)).unwrap();
            let Edit::Set(title) = &title else { unreachable!() };
            assert!(list.contains(title.as_str()), "{list} {:?}", report.notes);
        }
    }
}
