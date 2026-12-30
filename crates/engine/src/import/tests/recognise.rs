use super::*;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::testing::vault;
use fixtures::{disc, rom, tree, write};
use formats::model::Field;
use sha1::{Digest, Sha1};
use tempfile::tempdir;

/// A database with one entry per `(file in a list, entry, serial, content)`.
fn database(folder: &Path, games: &[(&str, &str, &str, &[u8])]) -> Reference {
    for (list, name, serial, content) in games {
        let sha1: String = Sha1::digest(content).iter().map(|b| format!("{b:02x}")).collect();
        let crc = crc32fast::hash(content);
        let system = match *list {
            "redump/psx.dat" => "Sony - PlayStation",
            _ => "Nintendo - Super Nintendo Entertainment System",
        };
        let text = format!(
            r#"<datafile><header><name>{system}</name><version>v1</version></header>
            <game name="{name}"><serial>{serial}</serial>
            <rom name="x (Track 1).bin" size="{}" crc="{crc:08x}" sha1="{sha1}"/></game></datafile>"#,
            content.len()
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
fn an_unknown_game_is_looked_up_once_in_each_database() {
    let (dir, old, new) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
    let content = rom::snes(1, false);
    write(dir.path(), "snes/bad name.sfc", &content);
    let other = ("no-intro/snes.dat", "Moon Garden (Japan)", "", &b"another dump"[..]);
    let old = database(old.path(), &[other]);
    // Databases are told apart by their lists, so this one has one more.
    let games = [
        ("no-intro/snes.dat", "Star Hopper (Europe)", "", &content[..]),
        ("redump/psx.dat", "Sea Trip (Japan)", "", &b"a disc"[..]),
    ];
    let new = database(new.path(), &games);
    let (_vault_dir, vault) = vault();
    import(&vault, &read(dir.path()));
    assert_eq!((look_ups(&vault, &old), look_ups(&vault, &old)), (1, 0));
    assert_eq!(titles(&vault), ["bad name"]);
    assert_eq!((look_ups(&vault, &new), look_ups(&vault, &new)), (1, 0));
    assert_eq!(titles(&vault), ["Star Hopper"]);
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
