//! Exports that write games, pictures and lists into folders of their own.

use crate::support::*;
use engine::Error;
use engine::catalog::edits::Edit;
use engine::export::check::Problem;
use engine::export::place::Part;
use engine::export::places::{parts, usual_folder};
use engine::export::report::Report;
use engine::export::{self, Answer, Plan, Proposal, Request, State};
use engine::vault::Vault;
use fixtures::{Snapshot, bytes, png, rom, tree};
use formats::model::Field;
use formats::rules::{self, Target};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use tempfile::{TempDir, tempdir};

const COVERS: &str = "gba/covers";
pub const ORBIT: &str = "gba/covers/Orbit.png";

pub fn vault() -> (TempDir, Vault) {
    let home = tempdir().unwrap();
    let list = "<gameList><game><path>./Orbit.gba</path><name>Orbit: One</name><desc>Around the \
                moon.</desc></game></gameList>";
    let media = "ES-DE/downloaded_media";
    let files = [
        ("ROMs/gba/Orbit.gba".into(), rom::gba(1)),
        ("ROMs/gba/Kite.gba".into(), rom::gba(2)),
        ("ROMs/psx/Harbour.chd".into(), bytes(3, 4000)),
        ("ES-DE/gamelists/gba/gamelist.xml".into(), list.as_bytes().to_vec()),
        ("ES-DE/settings/es_settings.xml".into(), Vec::new()),
        (format!("{media}/{COVERS}/Orbit.png"), png(30, 40, [200, 0, 0])),
        (format!("{media}/{COVERS}/Kite.png"), png(30, 40, [0, 200, 0])),
        (format!("{media}/gba/videos/Orbit.mp4"), bytes(6, 500)),
        (format!("{media}/psx/screenshots/Harbour.png"), png(70, 90, [0, 0, 200])),
    ];
    let files: Vec<(&str, &[u8])> =
        files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    tree(home.path(), &files);
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    (dir, vault)
}

pub fn folder(above: &Path, name: &str) -> PathBuf {
    let folder = above.join(name);
    fs::create_dir_all(&folder).unwrap();
    folder
}

pub fn apart(request: Request, folders: &[(Part, &Path)]) -> Request {
    let folders = folders.iter().map(|(part, folder)| (*part, folder.to_path_buf())).collect();
    Request { folders, ..request }
}

/// Every file without the app's own ones, by its path and with its bytes.
pub fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn add(root: &Path, folder: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() && !path.ends_with(".retro-vault-sync") {
                add(root, &path, found);
            } else if path.is_file() {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    let mut found = BTreeMap::new();
    add(root, root, &mut found);
    found
}

/// The request with a yes to every file that the plan asks about.
pub fn says_yes(plan: &Plan, request: &Request) -> Request {
    let mut request = request.clone();
    for file in plan.files.iter().filter(|file| file.state == State::Conflicting) {
        let shown = file.shown.clone().unwrap();
        request.answers.insert(file.path.clone(), Answer::Replace { shown });
    }
    request
}

fn propose(vault: &Vault, target: &str, root: &Path, home: Option<&Path>) -> Vec<Proposal> {
    export::propose(vault, rules::get(target).unwrap(), root, home, None).unwrap()
}

/// The request with everything that the window would propose.
fn accepted(request: Request, proposals: &[Proposal]) -> Request {
    let apart = proposals.iter().filter(|one| one.is_apart);
    let folders = apart.map(|one| (one.part, one.folder.clone().unwrap())).collect();
    Request { folders, ..request }
}

/// Without a look for this computer's folders, which the launcher's own settings name.
fn export_beside_settings(vault: &Vault, request: &Request) -> Report {
    let report = write(vault, plan_export(vault, request), &()).unwrap();
    assert_eq!(report.failed, []);
    report
}

/// RetroDECK on a Steam Deck: the games on a card, everything else in the home folder.
fn retrodeck(top: &Path) -> (PathBuf, PathBuf) {
    let (home, card) = (folder(top, "home"), folder(top, "card"));
    let settings = serde_json::json!({ "paths": {
        "rd_home_path": "/home/deck/retrodeck",
        "roms_path": card.join("retrodeck/roms"),
        "bios_path": "/home/deck/retrodeck/bios",
        "downloaded_media_path": "/home/deck/retrodeck/ES-DE/downloaded_media",
    }});
    let file = ".var/app/net.retrodeck.retrodeck/config/retrodeck/retrodeck.json";
    fixtures::write(&home, file, settings.to_string().as_bytes());
    folder(&home, "retrodeck/ES-DE/gamelists");
    folder(&home, "retrodeck/ES-DE/downloaded_media");
    folder(&card, "retrodeck/roms/gba");
    (home, card)
}

#[test]
fn games_of_retrodeck_go_to_the_card_and_its_lists_and_pictures_to_the_home_folder() {
    let (_dir, vault) = vault();
    // The person can point at either of the two. The settings in the home folder say the rest.
    for starts_at_home in [true, false] {
        let top = tempdir().unwrap();
        let (home, card) = retrodeck(top.path());
        let root = if starts_at_home { &home } else { &card };
        let proposals = propose(&vault, "retrodeck", root, Some(&home));
        assert!(proposals.iter().all(|one| one.problem.is_none()), "{proposals:?}");
        let request = accepted(request(&vault, "retrodeck", root), &proposals);
        let named: Vec<Part> = request.folders.keys().copied().collect();
        let expected = [&[Part::Games][..], &[Part::Pictures, Part::Lists]];
        assert_eq!(named, expected[usize::from(!starts_at_home)]);

        assert_eq!(export_beside_settings(&vault, &request).games, 3);
        let on_card: Vec<String> = files(&card).into_keys().collect();
        let games = ["gba/Kite.gba", "gba/Orbit.gba", "psx/Harbour.chd"];
        assert_eq!(on_card, games.map(|game| format!("retrodeck/roms/{game}")));
        let at_home = files(&home);
        let list = &at_home["retrodeck/ES-DE/gamelists/gba/gamelist.xml"];
        assert!(String::from_utf8_lossy(list).contains("<name>Orbit: One</name>"));
        assert!(at_home.contains_key("retrodeck/ES-DE/downloaded_media/gba/covers/Orbit.png"));
        assert!(!home.join("retrodeck/roms").exists());
        assert!(plan_export(&vault, &request).is_up_to_date());
    }
}

#[test]
fn a_card_whose_launcher_is_not_known_here_gets_no_folder_proposed() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let (_, card) = retrodeck(top.path());
    let proposals = propose(&vault, "retrodeck", &card, None);
    let folders: Vec<_> = proposals.iter().map(|one| one.folder.as_deref()).collect();
    assert_eq!(folders, [Some(card.join("retrodeck/roms").as_path()), None, None]);
    // The person says it. Without an answer for the pictures they hear that none are copied.
    let lists = folder(top.path(), "lists");
    let request = apart(request(&vault, "retrodeck", &card), &[(Part::Lists, &lists)]);
    let plan = plan_export(&vault, &request);
    let said: Vec<String> = plan.notices.iter().map(|notice| notice.text()).collect();
    assert!(said[0].starts_with("The pictures and videos are kept in another place"), "{said:?}");
    export(&vault, &request);
    assert!(lists.join("gba/gamelist.xml").is_file());
}

/// RetroDECK moved its games to a card, and the pictures stayed below the old folder of the games.
#[test]
fn every_part_goes_to_the_folder_that_the_window_shows() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let (home, card) = (folder(top.path(), "home"), folder(top.path(), "card/roms"));
    folder(&home, "retrodeck/ES-DE/gamelists");
    let file = ".var/app/net.retrodeck.retrodeck/config/retrodeck/retrodeck.json";
    let shown = |pictures: &Path| {
        let settings = serde_json::json!({ "paths": {
            "rd_home_path": home.join("retrodeck"),
            "roms_path": &card,
            "downloaded_media_path": pictures,
        }});
        fixtures::write(&home, file, settings.to_string().as_bytes());
        let shown = propose(&vault, "retrodeck", &home, None);
        assert_eq!(shown[1].folder.as_deref(), Some(pictures));
        (accepted(request(&vault, "retrodeck", &home), &shown), shown[0].problem)
    };
    let pictures = folder(&home, "retrodeck/roms/media");
    let (request, problem) = shown(&pictures);
    assert_eq!((problem, request.folders.len()), (None, 1));
    export_beside_settings(&vault, &request);
    assert!(pictures.join(ORBIT).is_file() && !card.join("media").exists());
    assert!(plan_export(&vault, &request).is_up_to_date());

    // Nothing tells the pictures there from the games of a console.
    let (request, problem) = shown(&folder(&home, "retrodeck/roms/gba"));
    assert_eq!(problem, Some(Problem::Overlap));
    assert!(matches!(export::plan::plan(&vault, request, &()), Err(Error::Refused(_))));
}

/// The files of the three folders are those of an export into one, so no list and no name
/// depends on where a folder is.
#[test]
fn every_target_writes_the_same_files_into_separate_folders_as_into_one() {
    let targets: Vec<&Target> =
        rules::all().iter().filter(|target| parts(target).next().is_some()).collect();
    // Each group has a vault of its own, and together they take less time.
    thread::scope(|scope| {
        for group in targets.chunks(4) {
            scope.spawn(move || {
                let (_dir, vault) = vault();
                group.iter().for_each(|target| compare_with_one_folder(&vault, target));
            });
        }
    });
    let tried: Vec<&str> = targets.iter().map(|target| target.id.as_str()).collect();
    for id in ["es-de-linux", "retroarch-linux", "retrodeck", "emudeck", "muos", "lakka"] {
        assert!(tried.contains(&id), "{id}");
    }
    assert!(!tried.contains(&"onion"));
}

fn compare_with_one_folder(vault: &Vault, target: &Target) {
    let top = tempdir().unwrap();
    let (one, root) = (folder(top.path(), "one"), folder(top.path(), "root"));
    export(vault, &request(vault, &target.id, &one));
    let folders: Vec<(Part, PathBuf)> =
        parts(target).map(|part| (part, folder(top.path(), &format!("{part:?}")))).collect();
    let chosen: Vec<_> = folders.iter().map(|(part, folder)| (*part, &**folder)).collect();
    let request = apart(request(vault, &target.id, &root), &chosen);
    let report = export(vault, &request);
    assert_eq!(report.folders, request.folders);

    let mut found = files(&root);
    for (part, folder) in &folders {
        let usual = usual_folder(target, *part).unwrap();
        assert!(!root.join(usual).exists(), "{}: {usual}", target.id);
        let own = files(folder);
        assert!(!own.is_empty(), "{}: {part:?}", target.id);
        found.extend(own.into_iter().map(|(path, bytes)| (format!("{usual}/{path}"), bytes)));
    }
    let expected = files(&one);
    assert_eq!(found.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
    assert!(found == expected, "{}", target.id);
    // A path to a picture in a list would lead nowhere now.
    for (path, bytes) in expected.iter().filter(|(path, _)| path.ends_with(".xml")) {
        assert!(!String::from_utf8_lossy(bytes).contains("covers/"), "{}: {path}", target.id);
    }

    let before = Snapshot::take(top.path());
    assert!(plan_export(vault, &request).is_up_to_date(), "{}", target.id);
    let again = export(vault, &request);
    assert_eq!((again.files_written, again.files_updated), (0, 0), "{}", target.id);
    assert!(before.diff(&Snapshot::take(top.path())).is_empty(), "{}", target.id);
}

#[test]
fn a_launcher_with_everything_beside_its_games_asks_for_one_folder() {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    for target in ["onion", "batocera", "retropie", "minui", "trimui"] {
        assert_eq!(propose(&vault, target, card.path(), None), [], "{target}");
        let other = tempdir().unwrap();
        let request =
            apart(request(&vault, target, card.path()), &[(Part::Pictures, other.path())]);
        assert!(export::plan::plan(&vault, request, &()).is_err(), "{target}");
    }
}

#[test]
fn the_settings_of_es_de_fill_in_its_folders_and_the_person_can_pick_others() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let home = folder(top.path(), "home");
    let (games, art) = (folder(top.path(), "big/My Games"), folder(&home, "Art"));
    let settings = format!(
        "<string name=\"ROMDirectory\" value=\"{}\" /><string name=\"MediaDirectory\" \
         value=\"~/Art\" />",
        games.display()
    );
    fixtures::write(&home, "ES-DE/settings/es_settings.xml", settings.as_bytes());
    folder(&home, "ES-DE/gamelists");
    let proposals = propose(&vault, "es-de-linux", &home, None);
    let found: Vec<_> =
        proposals.iter().map(|one| (one.folder.clone().unwrap(), one.is_apart)).collect();
    let lists = home.join("ES-DE/gamelists");
    assert_eq!(found, [(games.clone(), true), (art.clone(), true), (lists, false)]);
    let request = accepted(request(&vault, "es-de-linux", &home), &proposals);
    export_beside_settings(&vault, &request);
    assert!(games.join("gba/Orbit.gba").is_file() && art.join(COVERS).join("Orbit.png").is_file());
    assert!(home.join("ES-DE/gamelists/gba/gamelist.xml").is_file() && !home.join("ROMs").exists());

    // Who picks a home folder or a whole card means the usual folder in it.
    let target = rules::get("retrodeck").unwrap();
    let other = folder(top.path(), "other/retrodeck/ES-DE/gamelists");
    for picked in ["other", "other/retrodeck", "other/retrodeck/ES-DE/gamelists"] {
        assert_eq!(export::choose(target, Part::Lists, &top.path().join(picked)), other);
    }
    let elsewhere = top.path().join("big");
    assert_eq!(export::choose(target, Part::Lists, &elsewhere), elsewhere);
}

#[test]
fn the_lists_that_emudeck_links_to_the_home_folder_are_proposed_there() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let card = folder(top.path(), "card");
    let lists = folder(top.path(), "home/ES-DE/gamelists");
    folder(&card, "Emulation/roms");
    folder(&card, "Emulation/tools");
    folder(&card, "Emulation/bios");
    folder(&card, "Emulation/storage/es-de");
    let link = card.join("Emulation/storage/es-de/gamelists");
    fixtures::link(&lists, &link);
    let proposals = propose(&vault, "emudeck", &card, None);
    assert_eq!(proposals[2].folder, Some(lists.canonicalize().unwrap()));
    assert!(proposals[2].is_apart && !proposals[1].is_apart);
    let report = export(&vault, &accepted(request(&vault, "emudeck", &card), &proposals));
    assert_eq!((report.skipped.len(), report.notices.len()), (0, 0));
    assert!(lists.join("gba/gamelist.xml").is_file());
}

#[test]
fn a_link_in_a_picture_folder_that_leads_out_of_it_is_not_followed() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, pictures, outside] =
        ["card", "pictures", "outside"].map(|name| folder(top.path(), name));
    fixtures::link(&outside, &pictures.join("gba"));
    // One that leads from one place into another leaves its place, too.
    let lists = folder(top.path(), "lists");
    fixtures::link(&card.join("ROMs"), &lists.join("psx"));
    folder(&card, "ROMs");
    let folders = [(Part::Pictures, &*pictures), (Part::Lists, &*lists)];
    let request = apart(request(&vault, "es-de-linux", &card), &folders);
    let report = export(&vault, &request);
    assert_eq!(report.games, 3);
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    assert!(pictures.join("psx/screenshots/Harbour.png").is_file());
    assert!(!card.join("ROMs/gamelist.xml").exists());
    let left: Vec<&str> = report.skipped.iter().filter_map(|item| item.path.as_deref()).collect();
    // The report names the real places.
    for place in [pictures.join(COVERS).join("Orbit.png"), lists.join("psx/gamelist.xml")] {
        let place: PathBuf = place.components().collect();
        assert!(left.contains(&place.to_str().unwrap()), "{left:?}");
    }
}

#[test]
fn an_older_list_is_kept_in_the_folder_of_the_lists() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, lists] = ["card", "lists"].map(|name| folder(top.path(), name));
    let theirs = b"<gameList><game><path>./Mine.gba</path><name>Mine</name></game></gameList>";
    fixtures::write(&lists, "gba/gamelist.xml", theirs);
    let request = apart(request(&vault, "es-de-linux", &card), &[(Part::Lists, &lists)]);
    export(&vault, &request);
    let merged = fs::read_to_string(lists.join("gba/gamelist.xml")).unwrap();
    assert!(merged.contains("<name>Mine</name>") && merged.contains("<name>Orbit: One</name>"));
    let kept = ".retro-vault-sync/kept/original/gba/gamelist.xml";
    assert_eq!(fs::read(lists.join(kept)).unwrap(), theirs);
    assert!(!card.join(".retro-vault-sync/kept").exists());
}

#[test]
fn a_library_in_separate_folders_comes_back_without_news() {
    let (_dir, vault) = vault();
    let orbit = game(&vault, "Orbit: One").id;
    vault.catalog.edit(&[orbit], Field::Rating, &Edit::Set("0.87".into())).unwrap();
    let top = tempdir().unwrap();
    let (home, _) = retrodeck(top.path());
    let proposals = propose(&vault, "retrodeck", &home, None);
    export_beside_settings(&vault, &accepted(request(&vault, "retrodeck", &home), &proposals));
    // An import takes the paths of the settings as they are.
    let file = home.join(".var/app/net.retrodeck.retrodeck/config/retrodeck/retrodeck.json");
    let settings = fs::read_to_string(&file).unwrap();
    let home_in_json = home.to_str().unwrap().replace('\\', "/");
    fs::write(&file, settings.replace("/home/deck", &home_in_json)).unwrap();
    let had: Vec<_> = games(&vault).iter().map(shown).collect();
    let report = import(&vault, &read(&home, None));
    assert_eq!((report.games_added, report.files_written, report.questions), (0, 0, 0));
    assert_eq!(games(&vault).iter().map(shown).collect::<Vec<_>>(), had);
}

/// With all three parts apart nothing is left for the root, so it can be one of them.
#[test]
fn a_root_that_is_also_the_folder_of_a_part_keeps_one_true_record() {
    let (_dir, vault) = vault();
    for same in [Part::Games, Part::Pictures, Part::Lists] {
        let top = tempdir().unwrap();
        let root = folder(top.path(), "root");
        let folders = [Part::Games, Part::Pictures, Part::Lists].map(|part| match part == same {
            true => (part, root.clone()),
            false => (part, folder(top.path(), &format!("{part:?}"))),
        });
        let request = Request { folders: folders.into(), ..request(&vault, "es-de-linux", &root) };
        export(&vault, &request);
        let plan = plan_export(&vault, &request);
        assert!(plan.is_up_to_date() && plan.count(State::Conflicting) == 0, "{same:?}");
    }
}

/// `.nomedia` keeps Android's gallery away. Someone's own file of that name stays.
#[test]
fn a_marker_in_a_separate_folder_is_made_and_never_replaced() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    for theirs in [None, Some(b"mine".as_slice())] {
        let card = folder(top.path(), &format!("card{}", theirs.is_some()));
        let art = folder(top.path(), &format!("art{}", theirs.is_some()));
        if let Some(theirs) = theirs {
            fixtures::write(&art, ".nomedia", theirs);
        }
        let request = apart(request(&vault, "es-de-android", &card), &[(Part::Pictures, &art)]);
        export(&vault, &request);
        assert_eq!(fs::read(art.join(".nomedia")).unwrap(), theirs.unwrap_or_default());
        assert!(!card.join("ES-DE/downloaded_media").exists());
    }
}

/// Two places have a file with the same path below them, and each is somebody's.
#[test]
fn a_question_about_one_of_two_equal_paths_names_the_right_folder() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, art] = ["card", "art"].map(|name| folder(top.path(), name));
    // Below the root and below the pictures lies `gba/covers/Orbit.png`.
    fixtures::write(&card, ORBIT, b"at the root");
    fixtures::write(&art, ORBIT, b"among the pictures");
    let request = apart(request(&vault, "es-de-linux", &card), &[(Part::Pictures, &art)]);
    let plan = plan_export(&vault, &request);
    let asked: Vec<_> = plan.files.iter().filter(|f| f.state == State::Conflicting).collect();
    assert_eq!(asked.len(), 1);
    assert_eq!(plan.places.shown(&asked[0].path), art.join(ORBIT).display().to_string());
    export(&vault, &says_yes(&plan, &request));
    assert_eq!(fs::read(card.join(ORBIT)).unwrap(), b"at the root");
    assert_ne!(fs::read(art.join(ORBIT)).unwrap(), b"among the pictures");
}
