use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::reference::database_download;
use crate::testing::vault;
use fixtures::{disc, rom, tree, write, zip};
use formats::model::Field;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use tempfile::{TempDir, tempdir};

/// A database with one entry per `(file in a list, entry, serial, content)`.
fn database(folder: &Path, games: &[(&str, &str, &str, &[u8])]) -> Reference {
    let mut lists: BTreeMap<&str, String> = BTreeMap::new();
    for (list, name, serial, content) in games {
        let sha1: String = Sha1::digest(content).iter().map(|b| format!("{b:02x}")).collect();
        let crc = crc32fast::hash(content);
        *lists.entry(list).or_default() += &format!(
            r#"<game name="{name}"><serial>{serial}</serial>
            <rom name="x (Track 1).bin" size="{}" crc="{crc:08x}" sha1="{sha1}"/></game>"#,
            content.len()
        );
    }
    for (list, games) in lists {
        let system = match list {
            "redump/psx.dat" => "Sony - PlayStation",
            _ => "Nintendo - Super Nintendo Entertainment System",
        };
        // A longer list is another version.
        let text = format!(
            "<datafile><header><name>{system}</name><version>v{}</version></header>{games}\
             </datafile>",
            games.len()
        );
        write(&folder.join("lists"), list, text.as_bytes());
    }
    let output = folder.join("games.sqlite");
    gamedb::build(&folder.join("lists"), &output).unwrap();
    Reference::open(&output).unwrap()
}

/// The dump in the database has no copier header, the file has one.
#[test]
fn a_game_with_a_wrong_name_is_recognised_by_its_content() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "snes/bad name.sfc", &rom::snes(1, true));
    let content = rom::snes(1, false);
    let games = [("no-intro/snes.dat", "Star Hopper (Europe)", "", &content[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    assert_eq!(titles(&vault), ["bad name"]);

    recognise(&vault, &reference, &()).unwrap();
    let game = &releases(&vault)[0];
    assert_eq!((game.title(), game.shown(Field::Region)), ("Star Hopper", Some("Europe")));
    let found = &vault.catalog.matches(&[game.id]).unwrap()[&game.id];
    assert_eq!((found.verified, found.database.as_str()), (true, "no-intro"));
}

#[test]
fn a_title_from_the_source_stays_when_the_content_is_recognised() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    fixtures::layout_a(dir.path());
    let day = std::fs::read(dir.path().join("ROMs/psx/Sea/D1/Day data.bin")).unwrap();
    let games = [("redump/psx.dat", "Sea Trip (Japan)", "SLPS-00001", &day[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read_a(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    let game = &releases(&vault)[0];
    assert_eq!((game.title(), game.shown(Field::Region)), ("Voyage & Tide", Some("Japan")));
    assert!(vault.catalog.questions(QuestionState::Open).unwrap().is_empty());
}

#[test]
fn a_disc_is_recognised_by_its_serial_without_being_verified() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "psx/unknown.iso", &disc::ps1(1, "ABCD_000.01"));
    let games = [("redump/psx.dat", "Sea Trip (Japan)", "ABCD-00001", &b"another dump"[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    let game = &releases(&vault)[0];
    let found = &vault.catalog.matches(&[game.id]).unwrap()[&game.id];
    assert_eq!((game.title(), found.algo.as_str(), found.verified), ("Sea Trip", "serial", false));
}

#[test]
fn a_similar_name_is_only_a_question() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "snes/Star Hoper.sfc", &rom::snes(1, false));
    let games = [("no-intro/snes.dat", "Star Hopper (Europe)", "", &b"another dump"[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    recognise(&vault, &reference, &()).unwrap();
    assert_eq!(titles(&vault), ["Star Hoper"]);
    let questions = vault.catalog.questions(QuestionState::Open).unwrap();
    assert_eq!((questions.len(), questions[0].group.as_str()), (1, "file-name-match"));
    let Proposal::Field { value, .. } = &questions[0].proposal else { panic!() };
    assert_eq!(value, "Star Hopper");
}

#[test]
fn it_goes_on_where_it_stopped_and_reads_nothing_twice() {
    let dir = tempdir().unwrap();
    tree(
        dir.path(),
        &[("gb/a.gb", &rom::gb(1)), ("gb/b.gb", &rom::gb(2)), ("gb/c.gb", &rom::gb(3))],
    );
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let open = || vault.catalog.files_without_hashes(0, 10).unwrap().len();
    assert_eq!(open(), 3);
    let none = Reference::none();
    let stopped = recognise(&vault, &none, &StopAt::new(1, false));
    assert!(matches!(stopped, Err(crate::Error::Cancelled)));
    assert_eq!(open(), 2);
    recognise(&vault, &none, &()).unwrap();
    assert_eq!(open(), 0);
}

/// Counts how often games are looked up in the database.
#[derive(Default)]
struct LookUps(std::sync::atomic::AtomicUsize);

impl Progress for LookUps {
    fn report(&self, stage: &str, _: u64, _: u64, _: &str) {
        self.0.fetch_add(usize::from(stage == "recognise"), std::sync::atomic::Ordering::Relaxed);
    }
}

fn look_ups(vault: &Vault, reference: &Reference) -> usize {
    let count = LookUps::default();
    recognise(vault, reference, &count).unwrap();
    count.0.into_inner()
}

#[test]
fn an_archive_is_recognised_only_when_all_its_games_are_one() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    let (hopper, tide) = (rom::snes(1, false), rom::snes(2, false));
    tree(
        dir.path(),
        &[
            ("snes/one.zip", &zip(&[("a.sfc", &hopper), ("notes.txt", b"notes")])),
            ("snes/two.zip", &zip(&[("a.sfc", &hopper), ("b.sfc", &tide)])),
            ("snes/half.zip", &zip(&[("a.sfc", &hopper), ("b.sfc", &rom::snes(3, false))])),
        ],
    );
    let games = [
        ("no-intro/snes.dat", "Star Hopper (Europe)", "", &hopper[..]),
        ("no-intro/snes.dat", "High Tide (Europe)", "", &tide[..]),
    ];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    assert_eq!(titles(&vault), ["Star Hopper", "half", "two"]);
    let ids = vault.catalog.all_releases().unwrap();
    let matches = vault.catalog.matches(&ids).unwrap();
    assert_eq!(matches.len(), 1);
    assert!(matches.values().all(|found| found.verified));
}

#[test]
fn a_game_is_looked_up_once_in_each_database() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "snes/Star Hoper.sfc", &rom::snes(1, false));
    let games = [("no-intro/snes.dat", "High Tide (Europe)", "", &b"another dump"[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    let open = |reference: &Reference| {
        vault.catalog.releases_to_look_up(&reference.ids().unwrap()).unwrap()
    };
    assert_eq!(open(&reference).len(), 1);
    recognise(&vault, &reference, &()).unwrap();
    assert!(open(&reference).is_empty());

    // Another file, new hashes or another console make it another question.
    let game = &releases(&vault)[0];
    let file = game.parts[0].file.as_ref().unwrap().id;
    let hashes = vault.catalog.hashes(&[file]).unwrap().remove(&file).unwrap();
    vault.catalog.set_hashes(file, &hashes).unwrap();
    assert_eq!(open(&reference), [game.id]);
    recognise(&vault, &reference, &()).unwrap();
    vault.catalog.set_part_file(game.id, &game.parts[0].name, file).unwrap();
    assert_eq!(open(&reference), [game.id]);
    recognise(&vault, &reference, &()).unwrap();
    crate::manage::change_system(&vault, &[game.id], "satellaview").unwrap();
    assert_eq!(open(&reference), [game.id]);
    crate::manage::change_system(&vault, &[game.id], "snes").unwrap();
    recognise(&vault, &reference, &()).unwrap();

    // A newer database knows it.
    let newer = tempdir().unwrap();
    let games = [
        ("no-intro/snes.dat", "High Tide (Europe)", "", &b"another dump"[..]),
        ("no-intro/snes.dat", "Star Hopper (Europe)", "", &rom::snes(1, false)[..]),
    ];
    let newer = database(newer.path(), &games);
    assert_eq!(open(&newer), [game.id]);
    recognise(&vault, &newer, &()).unwrap();
    assert!(open(&newer).is_empty());
    // Nothing changes before the person's yes.
    assert_eq!(titles(&vault), ["Star Hoper"]);
    let asked = vault.catalog.database_updates().unwrap();
    assert_eq!(asked.len(), 1);
    vault.catalog.answer(&[asked[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(titles(&vault), ["Star Hopper"]);
}

#[test]
fn without_its_game_database_a_vault_keeps_every_title_and_match() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    let hopper = rom::snes(1, false);
    write(dir.path(), "snes/bad name.sfc", &hopper);
    write(dir.path(), "snes/High Tide (Europe).sfc", &rom::snes(2, false));
    let games = [
        ("no-intro/snes.dat", "Star Hopper (Europe)", "", &hopper[..]),
        ("no-intro/snes.dat", "High Tide (Europe)", "", &b"another dump"[..]),
    ];
    drop(database(lists.path(), &games));
    let path = lists.path().join("games.sqlite");
    let (vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &Reference::open(&path).unwrap(), &()).unwrap();
    let ids = vault.catalog.all_releases().unwrap();
    let (games, matches) = (releases(&vault), vault.catalog.matches(&ids).unwrap());
    assert_eq!(titles(&vault), ["High Tide", "Star Hopper"]);
    assert_eq!(matches.len(), 2);

    database_download::remove(&path).unwrap();
    assert!(!path.exists());
    recognise(&vault, &Reference::open(&path).unwrap(), &()).unwrap();
    drop(vault);
    let vault = Vault::open(&vault_dir.path().join("vault")).unwrap();
    import(&vault, &read(dir.path()));
    assert_eq!(releases(&vault), games);
    assert_eq!(vault.catalog.matches(&ids).unwrap(), matches);
}

#[test]
fn a_game_that_changed_its_console_is_looked_up_again() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "gb/Star Hoper.gb", &rom::gb(1));
    let games = [("no-intro/snes.dat", "Star Hopper (Europe)", "", &b"another dump"[..])];
    let reference = database(lists.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    let asked = || vault.catalog.questions(QuestionState::Open).unwrap().len();
    assert_eq!(asked(), 0);
    crate::manage::change_system(&vault, &[releases(&vault)[0].id], "snes").unwrap();
    recognise(&vault, &reference, &()).unwrap();
    assert_eq!(asked(), 1);
}

#[test]
fn a_change_back_to_the_old_console_is_looked_up_again() {
    let (dir, lists) = (tempdir().unwrap(), tempdir().unwrap());
    write(dir.path(), "gb/Star Hoper.gb", &rom::gb(1));
    let reference =
        database(lists.path(), &[("no-intro/snes.dat", "Moon Garden (Japan)", "", &b"other"[..])]);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    recognise(&vault, &reference, &()).unwrap();
    crate::manage::change_system(&vault, &[releases(&vault)[0].id], "snes").unwrap();
    assert_eq!((look_ups(&vault, &reference), look_ups(&vault, &reference)), (1, 0));
    let change = vault.catalog.last_change().unwrap().unwrap().id;
    crate::manage::undo(&vault, change).unwrap();
    assert_eq!((look_ups(&vault, &reference), look_ups(&vault, &reference)), (1, 0));
}

/// `Star Hopper` is known by its name only, `moon` not at all, until the newer database.
fn before_and_after_an_update(dir: &Path) -> (Vault, TempDir, Reference) {
    let (source, lists) = (dir.join("source"), dir.join("lists"));
    write(&source, "snes/Star Hopper (Europe).sfc", &rom::snes(1, false));
    write(&source, "snes/moon.sfc", &rom::snes(2, false));
    let older = [("no-intro/snes.dat", "Star Hopper (Europe)", "", &b"another dump"[..])];
    let reference = database(&lists.join("older"), &older);
    let (vault_dir, vault) = vault();
    import(&vault, &read(&source));
    recognise(&vault, &reference, &()).unwrap();
    assert_eq!(titles(&vault), ["Star Hopper", "moon"]);
    let newer = [
        ("no-intro/snes.dat", "Star Hopper Turbo (Europe) (Rev 1)", "", &rom::snes(1, false)[..]),
        ("no-intro/snes.dat", "Moon Garden (Japan)", "", &rom::snes(2, false)[..]),
    ];
    (vault, vault_dir, database(&lists.join("newer"), &newer))
}

/// The entry of each game, by its id.
fn entries(vault: &Vault) -> BTreeMap<i64, Option<String>> {
    let ids = vault.catalog.all_releases().unwrap();
    let mut found = vault.catalog.matches(&ids).unwrap();
    ids.iter().map(|id| (*id, found.remove(id).map(|found| found.entry))).collect()
}

fn game_titled(vault: &Vault, title: &str) -> Release {
    releases(vault).into_iter().find(|game| game.title() == title).unwrap()
}

#[test]
fn an_update_changes_no_title_and_no_match_before_a_yes_and_an_edited_title_stays() {
    let dir = tempdir().unwrap();
    let (vault, _vault_dir, newer) = before_and_after_an_update(dir.path());
    let hopper = game_titled(&vault, "Star Hopper").id;
    vault.catalog.edit(&[hopper], Field::Title, &Edit::Set("My Hopper".into())).unwrap();
    let before = entries(&vault);
    assert_eq!(before[&hopper].as_deref(), Some("Star Hopper (Europe)"));
    assert_eq!(before.values().flatten().count(), 1);

    recognise(&vault, &newer, &()).unwrap();
    assert_eq!(
        (titles(&vault), entries(&vault)),
        (vec!["My Hopper".into(), "moon".into()], before.clone())
    );
    // Settings asks, and Needs attention stays empty.
    assert!(vault.catalog.questions(QuestionState::Open).unwrap().is_empty());
    let asked: Vec<i64> = vault.catalog.database_updates().unwrap().iter().map(|q| q.id).collect();
    assert_eq!(asked.len(), 2);

    vault.catalog.answer(&asked, QuestionState::Accepted).unwrap();
    assert_eq!(titles(&vault), ["Moon Garden", "My Hopper"]);
    assert_eq!(game_titled(&vault, "Moon Garden").shown(Field::Region), Some("Japan"));
    let turbo = game_titled(&vault, "My Hopper");
    assert!(turbo.shown(Field::Revision).is_some(), "a guess follows the match");
    assert_eq!(entries(&vault)[&hopper].as_deref(), Some("Star Hopper Turbo (Europe) (Rev 1)"));

    // Undo puts back both matches and titles, and asks again.
    let change = vault.catalog.last_change().unwrap().unwrap();
    vault.catalog.undo(change.id).unwrap();
    assert_eq!(
        (titles(&vault), entries(&vault)),
        (vec!["My Hopper".into(), "moon".into()], before)
    );
    assert_eq!(vault.catalog.database_updates().unwrap().len(), 2);
}

#[test]
fn kept_matches_are_not_asked_about_again_and_never_wait_in_needs_attention() {
    let dir = tempdir().unwrap();
    let (vault, _vault_dir, newer) = before_and_after_an_update(dir.path());
    recognise(&vault, &newer, &()).unwrap();
    let asked: Vec<i64> = vault.catalog.database_updates().unwrap().iter().map(|q| q.id).collect();
    vault.catalog.answer(&asked, QuestionState::Rejected).unwrap();
    assert_eq!(titles(&vault), ["Star Hopper", "moon"]);
    assert!(vault.catalog.database_updates().unwrap().is_empty());
    assert!(vault.catalog.questions(QuestionState::Rejected).unwrap().is_empty());

    // A still newer version with the same entries asks nothing.
    let newest = [
        ("no-intro/snes.dat", "Star Hopper Turbo (Europe) (Rev 1)", "", &rom::snes(1, false)[..]),
        ("no-intro/snes.dat", "Moon Garden (Japan)", "", &rom::snes(2, false)[..]),
        ("no-intro/snes.dat", "High Tide (Europe)", "", &rom::snes(3, false)[..]),
    ];
    recognise(&vault, &database(&dir.path().join("newest"), &newest), &()).unwrap();
    assert!(vault.catalog.database_updates().unwrap().is_empty());
    assert_eq!(titles(&vault), ["Star Hopper", "moon"]);
}

#[test]
fn a_newer_look_up_replaces_what_nobody_answered() {
    let dir = tempdir().unwrap();
    let (vault, _vault_dir, newer) = before_and_after_an_update(dir.path());
    recognise(&vault, &newer, &()).unwrap();
    assert_eq!(vault.catalog.database_updates().unwrap().len(), 2);
    // The newest version knows only what the vault has already.
    let newest = [("no-intro/snes.dat", "Star Hopper (Europe)", "", &b"another dump"[..])];
    let newest = [newest[0], ("no-intro/snes.dat", "High Tide (Europe)", "", &b"other"[..])];
    recognise(&vault, &database(&dir.path().join("newest"), &newest), &()).unwrap();
    assert!(vault.catalog.database_updates().unwrap().is_empty());
}
