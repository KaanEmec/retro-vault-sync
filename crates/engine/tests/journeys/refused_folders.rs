//! Folders that can't take an export, above all those of a library that was imported.

use crate::separate_folders::{apart, folder, vault};
use crate::support::*;
use engine::Error;
use engine::catalog::edits::Edit;
use engine::export::check::{Problem, problem};
use engine::export::place::Part;
use engine::export::{self, Request};
use engine::vault::Vault;
use fixtures::{Snapshot, rom, tree};
use formats::model::Field;
use formats::rules;
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const LIST: &[u8] =
    b"<gameList><game><path>./Orbit.gba</path><name>Orbit: One</name></game></gameList>";
const RETRODECK: &str = ".var/app/net.retrodeck.retrodeck/config/retrodeck/retrodeck.json";

#[test]
fn a_folder_in_the_vault_or_in_an_import_source_or_in_another_part_is_refused() {
    let (dir, vault) = vault();
    let source = dir.path().join("source");
    tree(&source, &[("ROMs/gba/Drift.gba", &rom::gba(9)), ("ES-DE/settings/es_settings.xml", b"")]);
    import(&vault, &read(&source, None));
    let card = folder(dir.path(), "card");
    let free = folder(dir.path(), "free");
    fs::create_dir_all(card.join("ROMs/deep")).unwrap();
    let now = || [&card, &free, &source].map(|folder| Snapshot::take(folder));
    let before = now();
    for (part, place, problem) in [
        (Part::Pictures, vault.root().join("media"), Problem::InVault),
        (Part::Lists, dir.path().to_path_buf(), Problem::InVault),
        (Part::Pictures, source.join("ROMs/gba"), Problem::InSource),
        (Part::Lists, source.clone(), Problem::InSource),
        (Part::Pictures, card.join("ROMs"), Problem::Overlap),
        (Part::Lists, card.join("ROMs/deep"), Problem::Overlap),
        (Part::Pictures, card.clone(), Problem::Overlap),
        (Part::Lists, free.clone(), Problem::Overlap),
        (Part::Lists, dir.path().join("gone"), Problem::Offline),
    ] {
        // The other part has a good folder, which must stay empty as well.
        let other = if part == Part::Lists { Part::Pictures } else { Part::Lists };
        let folders = [(part, place.as_path()), (other, free.as_path())];
        let request = apart(request(&vault, "es-de-linux", &card), &folders);
        let target = rules::get("es-de-linux").unwrap();
        let found = export::propose(&vault, target, &card, None, Some(&request.folders)).unwrap();
        let found = found.iter().find(|one| one.part == part).unwrap();
        assert_eq!(found.problem, Some(problem), "{}", place.display());
        let refused = export::plan::plan(&vault, request, &()).unwrap_err();
        match problem {
            Problem::Offline => assert!(matches!(refused, Error::DestinationOffline(_))),
            _ => assert!(matches!(refused, Error::Refused(_)), "{refused}"),
        }
    }
    assert!(before.iter().zip(&now()).all(|(before, now)| before.diff(now).is_empty()));
}

#[test]
fn one_folder_under_two_names_is_found() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let card = folder(top.path(), "card");
    let art = folder(top.path(), "Möbel");
    let mut names = vec![art.clone(), art.join("."), top.path().join("card/../Möbel")];
    names.push(top.path().join("Mo\u{308}bel"));
    names.push(top.path().join("MÖBEL"));
    names.push(art.canonicalize().unwrap());
    #[cfg(unix)]
    {
        let link = top.path().join("link");
        std::os::unix::fs::symlink(&art, &link).unwrap();
        names.push(link);
    }
    for name in names.iter().filter(|name| name.is_dir()) {
        for other in [art.clone(), folder(&art, "inside")] {
            let folders = [(Part::Pictures, name.as_path()), (Part::Lists, &*other)];
            let request = apart(request(&vault, "es-de-linux", &card), &folders);
            let refused = export::plan::plan(&vault, request, &()).err();
            assert!(matches!(refused, Some(Error::Refused(_))), "{}", name.display());
        }
    }
    // The same for the vault.
    let upper = vault.root().with_file_name("VAULT").join("media");
    if upper.is_dir() {
        let request = apart(request(&vault, "es-de-linux", &card), &[(Part::Pictures, &upper)]);
        assert!(export::plan::plan(&vault, request, &()).is_err());
    }
}

/// Imports the library with these settings in `home`, and then exports to a new card with the
/// lists of that library.
fn lists_stay(target: &str, home: &Path, lists: &Path) {
    let (_dir, vault) = new_vault();
    let source = read(home, None);
    assert_eq!(source.library.product, rules::get(target).unwrap().product);
    import(&vault, &source);
    // Something for a list to change.
    let orbit = game(&vault, "Orbit: One").id;
    vault.catalog.edit(&[orbit], Field::Title, &Edit::Set("Orbit: Two".into())).unwrap();
    let card = tempdir().unwrap();
    let request = apart(request(&vault, target, card.path()), &[(Part::Lists, lists)]);
    refuses_lists(&vault, &request);
}

fn refuses_lists(vault: &Vault, request: &Request) {
    let target = rules::get(&request.target).unwrap();
    let shown = export::propose(vault, target, &request.root, None, Some(&request.folders));
    let shown = shown.unwrap().into_iter().find(|one| one.part == Part::Lists).unwrap();
    assert_eq!(shown.problem, Some(Problem::InSource));
    let refused = export::plan::plan(vault, request.clone(), &());
    assert!(matches!(refused, Err(Error::Refused(_))));
}

/// EmuDeck on a card links its lists to the home folder.
#[cfg(unix)]
#[test]
fn the_lists_of_an_imported_emudeck_library_are_refused_behind_a_link() {
    let top = tempdir().unwrap();
    let (home, old, new) =
        (folder(top.path(), "home"), folder(top.path(), "old"), folder(top.path(), "new"));
    let lists = folder(&home, "ES-DE/gamelists");
    let settings = |card: &Path| {
        let text = "emulationPath=\"{}/Emulation\"\nromsPath=\"{}/Emulation/roms\"\n";
        text.replace("{}", card.to_str().unwrap())
    };
    let file = ".config/EmuDeck/settings.sh";
    tree(
        &home,
        &[
            (file, settings(&old).as_bytes()),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/gba/gamelist.xml", LIST),
        ],
    );
    for card in [&old, &new] {
        folder(card, "Emulation/roms");
        let link = folder(card, "Emulation/storage/es-de").join("gamelists");
        std::os::unix::fs::symlink(&lists, link).unwrap();
    }
    tree(&old, &[("Emulation/roms/gba/Orbit.gba", &rom::gba(1))]);
    lists_stay("emudeck", &home, &lists);

    // EmuDeck moves to a new card, and its settings lead to the same lists.
    let (_dir, vault) = new_vault();
    import(&vault, &read(&home, None));
    fixtures::write(&home, file, settings(&new).as_bytes());
    let target = rules::get("emudeck").unwrap();
    let shown = export::propose(&vault, target, &new, Some(&home), None).unwrap();
    let shown = shown.into_iter().find(|one| one.part == Part::Lists).unwrap();
    assert_eq!(shown.folder, Some(lists.canonicalize().unwrap()));
    assert_eq!(shown.problem, Some(Problem::InSource));
}

#[test]
fn the_lists_of_an_imported_library_are_refused_wherever_they_were_read() {
    let top = tempdir().unwrap();
    // RetroDECK with its whole folder on another drive.
    let (home, drive) = (folder(top.path(), "home"), folder(top.path(), "drive/retrodeck"));
    let settings = serde_json::json!({ "paths": {
        "rd_home_path": &drive,
        "roms_path": drive.join("roms"),
        "downloaded_media_path": folder(&drive, "ES-DE/downloaded_media"),
    }});
    fixtures::write(&home, RETRODECK, settings.to_string().as_bytes());
    let game = ("roms/gba/Orbit.gba", &*rom::gba(1));
    tree(&drive, &[game, ("ES-DE/gamelists/gba/gamelist.xml", LIST)]);
    lists_stay("retrodeck", &home, &drive.join("ES-DE/gamelists"));

    // ES-DE before version 3 had another folder for its own files.
    let home = folder(top.path(), "older");
    tree(
        &home,
        &[
            ("ROMs/gba/Orbit.gba", &rom::gba(1)),
            (".emulationstation/settings/es_settings.xml", b""),
            (".emulationstation/gamelists/gba/gamelist.xml", LIST),
        ],
    );
    lists_stay("es-de-linux", &home, &home.join(".emulationstation/gamelists"));
}

/// The window asks `problem` about the location before it asks for the folders.
#[test]
fn a_library_that_the_app_split_can_still_be_a_destination_after_it_was_imported() {
    for starts_at_home in [true, false] {
        let (_dir, vault) = vault();
        let top = tempdir().unwrap();
        let (home, card) = (folder(top.path(), "home"), folder(top.path(), "card"));
        let roms = folder(&card, "retrodeck/roms");
        let [pictures, lists] = ["downloaded_media", "gamelists"]
            .map(|name| folder(&home, &format!("retrodeck/ES-DE/{name}")));
        let settings = serde_json::json!({ "paths": {
            "rd_home_path": home.join("retrodeck"),
            "roms_path": &roms,
            "downloaded_media_path": &pictures,
        }});
        fixtures::write(&home, RETRODECK, settings.to_string().as_bytes());
        let root = if starts_at_home { &home } else { &card };
        let folders = match starts_at_home {
            true => vec![(Part::Games, &*roms)],
            false => vec![(Part::Pictures, &*pictures), (Part::Lists, &*lists)],
        };
        let request = apart(request(&vault, "retrodeck", root), &folders);
        write(&vault, plan_export(&vault, &request), &()).unwrap();
        assert_eq!(problem(&vault, root).unwrap(), None);
        import(&vault, &read(&home, None));
        assert!(plan_export(&vault, &request).is_up_to_date());
        assert_eq!(problem(&vault, root).unwrap(), None, "from home: {starts_at_home}");
    }
}
