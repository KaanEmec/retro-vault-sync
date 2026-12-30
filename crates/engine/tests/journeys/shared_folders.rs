//! Several cards, vaults or exports that write into one folder.

use crate::separate_folders::{ORBIT, apart, files, folder, says_yes, vault};
use crate::support::*;
use engine::backup;
use engine::catalog::edits::Edit;
use engine::catalog::releases::Release;
use engine::export::place::Part;
use engine::export::{Plan, Reason, Request, Scope, State};
use engine::vault::Vault;
use fixtures::{bytes, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

/// `Orbit.gba` and `Orbit.agb`, two games of one console from two libraries. On one card their
/// covers would get two names. The second cover has the file type `kind`.
fn same_names(kind: &str) -> (TempDir, Vault, [Release; 2]) {
    let (dir, vault) = new_vault();
    let covers = [
        png(30, 40, [200, 0, 0]),
        match kind {
            "png" => png(30, 40, [0, 0, 200]),
            _ => fixtures::jpeg(30, 40, [0, 0, 200]),
        },
    ];
    let titles = ["Orbit: One", "Orbit of Mars"];
    for (at, (name, kind)) in [("Orbit.gba", "png"), ("Orbit.agb", kind)].into_iter().enumerate() {
        let home = tempdir().unwrap();
        let title = titles[at];
        let list =
            format!("<gameList><game><path>./{name}</path><name>{title}</name></game></gameList>");
        tree(
            home.path(),
            &[
                (&format!("ROMs/gba/{name}"), &rom::gba(20 + at as u64)),
                ("ES-DE/settings/es_settings.xml", b""),
                ("ES-DE/gamelists/gba/gamelist.xml", list.as_bytes()),
                (&format!("ES-DE/downloaded_media/gba/covers/Orbit.{kind}"), &covers[at]),
            ],
        );
        import(&vault, &read(home.path(), None));
    }
    let both = titles.map(|title| game(&vault, title));
    (dir, vault, both)
}

/// Only this game, to a card of its own with one part in a shared folder.
fn only(vault: &Vault, game: &Release, card: &Path, part: Part, shared: &Path) -> Request {
    let scope = Scope { added: vec![game.id], ..Scope::default() };
    Request { scope, ..apart(request(vault, "es-de-linux", card), &[(part, shared)]) }
}

fn asked(plan: &Plan) -> Vec<(&str, &Option<Reason>)> {
    let files = plan.files.iter().filter(|file| file.state == State::Conflicting);
    files.map(|file| (file.path.rsplit('/').next().unwrap(), &file.reason)).collect()
}

/// Gives these games another cover.
fn change_cover(vault: &Vault, games: &[&Release], colour: [u8; 3]) {
    let file = vault.root().with_file_name("new.png");
    fs::write(&file, png(30, 40, colour)).unwrap();
    for game in games {
        engine::media::add(vault, game.id, MediaType::Cover, &file, &()).unwrap();
        let now = vault.catalog.releases(&[game.id]).unwrap();
        let new = now[0].media.iter().map(|media| media.id).max().unwrap();
        vault.catalog.choose_main_media(new, MediaType::Cover).unwrap();
    }
}

#[test]
fn a_picture_of_another_cards_game_goes_only_after_a_yes() {
    for kind in ["png", "jpg"] {
        let (_dir, vault, [one, two]) = same_names(kind);
        let top = tempdir().unwrap();
        let [first, second, shared] = ["first", "second", "shared"].map(|n| folder(top.path(), n));
        let first = only(&vault, &one, &first, Part::Pictures, &shared);
        let second = only(&vault, &two, &second, Part::Pictures, &shared);
        export(&vault, &first);
        let theirs = files(&shared);
        let plan = plan_export(&vault, &second);
        let name = format!("Orbit.{kind}");
        assert_eq!(asked(&plan), [(name.as_str(), &Some(Reason::OtherGame))]);
        export(&vault, &second);
        assert_eq!(files(&shared), theirs);

        export(&vault, &says_yes(&plan, &second));
        assert_eq!(files(&shared).into_keys().collect::<Vec<_>>(), [format!("gba/covers/{name}")]);
        // It belongs to the second game from now on.
        assert!(plan_export(&vault, &second).is_up_to_date());
        assert_eq!(asked(&plan_export(&vault, &first)).len(), 1);
        change_cover(&vault, &[&two], [9, 9, 9]);
        assert_eq!(asked(&plan_export(&vault, &second)), []);
    }
}

/// The libraries of two people, with a hack of the same name in each.
#[test]
fn a_game_from_another_vault_goes_only_after_a_yes() {
    let vaults = [1, 2].map(|seed| {
        let source = tempdir().unwrap();
        folder(source.path(), "ES-DE/gamelists");
        let settings = ("ES-DE/settings/es_settings.xml", &b""[..]);
        let both = ("ROMs/gba/Kite.gba", &*rom::gba(3));
        tree(source.path(), &[("ROMs/gba/Orbit.gba", &rom::gba(seed)), both, settings]);
        let (dir, vault) = new_vault();
        import(&vault, &read(source.path(), None));
        (dir, vault)
    });
    let [(_, one), (_, two)] = &vaults;
    let top = tempdir().unwrap();
    let [first, second, games] = ["first", "second", "games"].map(|n| folder(top.path(), n));
    for (cards, folders) in
        [([&first, &first], vec![]), ([&first, &second], vec![(Part::Games, &*games)])]
    {
        let of = |vault, card| apart(request(vault, "es-de-linux", card), &folders);
        let (from_one, from_two) = (of(one, cards[0]), of(two, cards[1]));
        // This plan is older than the files there.
        let old_plan = plan_export(two, &from_two);
        export(one, &from_one);
        let there = match folders.is_empty() {
            true => first.join("ROMs/gba"),
            false => games.join("gba"),
        };
        let bytes = |name: &str| fs::read(there.join(name)).unwrap();
        let report = write(two, old_plan, &()).unwrap();
        assert_eq!((report.failed.len(), &report.failed[0].reason), (1, &Reason::OtherGame));
        assert_eq!(bytes("Orbit.gba"), rom::gba(1));

        // `Kite` has the same content in both.
        let plan = plan_export(two, &from_two);
        assert_eq!(asked(&plan), [("Orbit.gba", &Some(Reason::OtherGame))]);
        export(two, &says_yes(&plan, &from_two));
        assert_eq!((bytes("Orbit.gba"), bytes("Kite.gba")), (rom::gba(2), rom::gba(3)));
        assert_eq!(asked(&plan_export(one, &from_one)).len(), 1);
    }
}

/// Two games with one name share a cover, and another one has two discs.
#[test]
fn changes_in_the_vault_ask_nothing_at_the_next_export() {
    let (dir, mut vault, [one, two]) = same_names("png");
    change_cover(&vault, &[&one, &two], [1, 2, 3]);
    let source = tempdir().unwrap();
    let discs = b"Harbour (Disc 1).chd\nHarbour (Disc 2).chd\n";
    tree(
        source.path(),
        &[
            ("ROMs/psx/Harbour.m3u", discs),
            ("ROMs/psx/Harbour (Disc 1).chd", &bytes(3, 4000)),
            ("ROMs/psx/Harbour (Disc 2).chd", &bytes(4, 4000)),
            ("ES-DE/gamelists/", b""),
            ("ES-DE/settings/es_settings.xml", b""),
        ],
    );
    import(&vault, &read(source.path(), None));
    let card = folder(dir.path(), "card");
    let shared = folder(dir.path(), "shared");
    let both = |vault: &Vault| {
        let mut request = request(vault, "es-de-linux", &card);
        request.folders.insert(Part::Pictures, shared.clone());
        request
    };
    let asks_nothing = |vault: &Vault, request: &Request, what: &str| {
        let plan = plan_export(vault, request);
        assert!(asked(&plan).is_empty() && !plan.is_up_to_date(), "{what}: {:?}", asked(&plan));
        export(vault, request);
        assert!(plan_export(vault, request).is_up_to_date(), "{what}");
    };
    let backup = backup::take(&vault).unwrap();
    asks_nothing(&vault, &both(&vault), "the first export");
    change_cover(&vault, &[&one, &two], [4, 5, 6]);
    asks_nothing(&vault, &both(&vault), "another cover for both");
    change_cover(&vault, &[&one, &two], [7, 8, 9]);
    asks_nothing(&vault, &only(&vault, &two, &card, Part::Pictures, &shared), "one of the two");
    change_cover(&vault, &[&one, &two], [10, 11, 12]);
    asks_nothing(&vault, &both(&vault), "both again");
    let title = Edit::Set("Another Name".into());
    vault.catalog.edit(&[one.id], Field::Title, &title).unwrap();
    change_cover(&vault, &[&one, &two], [13, 14, 15]);
    asks_nothing(&vault, &both(&vault), "a new title");

    let old = vault.root().to_path_buf();
    drop(vault);
    let moved = dir.path().join("moved");
    fs::rename(&old, &moved).unwrap();
    vault = Vault::open(&moved).unwrap();
    change_cover(&vault, &[&one, &two], [16, 17, 18]);
    asks_nothing(&vault, &both(&vault), "a moved vault");

    drop(vault);
    let path = moved.join(backup.path.strip_prefix(&old).unwrap());
    vault = backup::restore(&moved, &backup::Backup { path, ..backup }).unwrap();
    vault.bin = fixtures::bin;
    asks_nothing(&vault, &both(&vault), "a restored vault");
}

#[test]
fn two_cards_that_share_a_picture_folder_leave_each_others_files_alone() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let home = folder(top.path(), "home");
    let pictures = folder(&home, "ES-DE/downloaded_media");
    let covers = pictures.join("gba/covers");
    let [first, second] = ["first", "second"].map(|name| folder(top.path(), name));
    let of = |systems: &[&str], card: &Path| {
        let mut request =
            apart(request(&vault, "es-de-linux", card), &[(Part::Pictures, &pictures)]);
        request.scope.systems = systems.iter().map(|system| system.to_string()).collect();
        request
    };
    let (one, two) = (of(&["gba"], &first), of(&["gba", "psx"], &second));
    export(&vault, &one);
    let theirs = files(&pictures);
    // The pictures that the first card brought are known as the app's own.
    let plan = plan_export(&vault, &two);
    assert_eq!(plan.count(State::Conflicting), 0);
    let shared = plan.files.iter().filter(|file| file.state == State::Identical).count();
    assert_eq!(shared, theirs.len());
    export(&vault, &two);
    assert!(theirs.iter().all(|(path, bytes)| files(&pictures).get(path) == Some(bytes)));

    // A new cover through one of them is an update for the other, not a stranger's file.
    let orbit = game(&vault, "Orbit: One");
    let file = top.path().join("new.jpg");
    fs::write(&file, fixtures::jpeg(30, 30, [9, 9, 9])).unwrap();
    engine::media::add(&vault, orbit.id, MediaType::Cover, &file, &()).unwrap();
    let new = game(&vault, "Orbit: One").media.iter().map(|media| media.id).max().unwrap();
    vault.catalog.choose_main_media(new, MediaType::Cover).unwrap();
    export(&vault, &one);
    assert!(covers.join("Orbit.jpg").is_file());
    assert!(!covers.join("Orbit.png").exists());
    assert!(pictures.join("psx/screenshots/Harbour.png").is_file());
    assert!(plan_export(&vault, &two).is_up_to_date());

    // An export into the home folder itself has another record, and knows them as well.
    let whole = request(&vault, "es-de-linux", &home);
    let plan = plan_export(&vault, &whole);
    assert_eq!(plan.count(State::Conflicting), 0);
    export(&vault, &whole);
    assert!(plan_export(&vault, &one).is_up_to_date());

    // What a person put there stays theirs for every card.
    fs::write(covers.join("Kite.png"), b"a picture of the person").unwrap();
    for request in [&one, &two, &whole] {
        assert_eq!(plan_export(&vault, request).count(State::Conflicting), 1);
        export(&vault, request);
    }
    let kept = fs::read(covers.join("Kite.png")).unwrap();
    assert_eq!(kept, b"a picture of the person");
}

#[test]
fn a_shared_list_keeps_the_games_of_the_other_card() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [first, second, lists] = ["first", "second", "lists"].map(|n| folder(top.path(), n));
    for (title, card) in [("Orbit: One", &first), ("Kite", &second), ("Orbit: One", &first)] {
        let game = game(&vault, title);
        export(&vault, &only(&vault, &game, card, Part::Lists, &lists));
    }
    let list = fs::read_to_string(lists.join("gba/gamelist.xml")).unwrap();
    assert!(list.contains("Orbit.gba") && list.contains("Kite.gba"));
}

#[test]
fn from_one_folder_to_separate_ones_and_back_loses_nothing() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, one, two] = ["card", "one", "two"].map(|name| folder(top.path(), name));
    let base = request(&vault, "es-de-linux", &card);
    let usual = card.join("ES-DE/downloaded_media");
    export(&vault, &base);
    let mine = b"a picture of the person";
    fs::write(usual.join(ORBIT), mine).unwrap();
    for pictures in [Some(&one), Some(&two), None, Some(&one), Some(&usual), None] {
        let request = match pictures {
            Some(folder) => apart(base.clone(), &[(Part::Pictures, folder)]),
            None => base.clone(),
        };
        export(&vault, &request);
        let plan = plan_export(&vault, &request);
        assert!(plan.is_up_to_date());
        let conflicts = usize::from(pictures.is_none_or(|folder| *folder == usual));
        assert_eq!(plan.count(State::Conflicting), conflicts, "{pictures:?}");
        assert_eq!(fs::read(usual.join(ORBIT)).unwrap(), mine);
    }
    assert!(files(&one).contains_key(ORBIT) && files(&two).contains_key(ORBIT));
}

#[test]
fn a_record_that_was_copied_along_does_not_give_away_changed_files() {
    let (_dir, vault) = vault();
    let top = tempdir().unwrap();
    let [card, one] = ["card", "one"].map(|name| folder(top.path(), name));
    let base = request(&vault, "es-de-linux", &card);
    export(&vault, &apart(base.clone(), &[(Part::Pictures, &one)]));
    let two = folder(top.path(), "two");
    for (path, bytes) in files(&one) {
        fixtures::write(&two, &path, &bytes);
    }
    let record = ".retro-vault-sync/manifest.tsv";
    fixtures::write(&two, record, &fs::read(one.join(record)).unwrap());
    let size = fs::read(two.join(ORBIT)).unwrap().len();
    let mine = vec![7; size];
    fs::write(two.join(ORBIT), &mine).unwrap();
    fs::write(two.join("gba/covers/unknown.png"), &mine).unwrap();
    let request = apart(base, &[(Part::Pictures, &two)]);
    assert_eq!(plan_export(&vault, &request).count(State::Conflicting), 1);
    export(&vault, &request);
    assert_eq!(fs::read(two.join(ORBIT)).unwrap(), mine);
    assert_eq!(fs::read(two.join("gba/covers/unknown.png")).unwrap(), mine);
}
