use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::matches::Match;
use crate::import::{Choices, Lists, Request, Source, begin, recognise, run};
use crate::reference::{Fingerprint, Reference};
use crate::testing::vault;
use crate::vault::Vault;
use fixtures::{rom, write, zip};
use formats::model::Field;
use sha1::{Digest, Sha1};
use tempfile::tempdir;

fn sha1(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A Logiqx list. Each game has one file of this content.
fn logiqx(name: &str, description: &str, games: &[(&str, &[u8])]) -> String {
    let games: String = games
        .iter()
        .map(|(game, content)| {
            format!(
                r#"<game name="{game}"><description>{game}</description><rom name="{game}.bin" size="{}" crc="{:08x}" sha1="{}"/></game>"#,
                content.len(),
                crc32fast::hash(content),
                sha1(content)
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE datafile PUBLIC "-//Logiqx//DTD ROM Management Datafile//EN" "http://www.logiqx.com/Dats/datafile.dtd">
<datafile><header><name>{name}</name><description>{description}</description><version>1</version></header>{games}</datafile>"#
    )
}

const CLRMAMEPRO: &str = r#"clrmamepro (
	name "Sega - Mega Drive - Genesis"
	version 20261201
)
game (
	name "Orbit Racer (Europe)"
	description "Orbit Racer (Europe)"
	rom ( name "Orbit Racer (Europe).md" size 4 crc 0000000a sha1 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa )
)
game (
	name "Orbit Racer (USA)"
	description "Orbit Racer (USA)"
	rom ( name "Orbit Racer (USA).md" size 4 crc 0000000b )
)
"#;

const LISTXML: &str = r#"<?xml version="1.0"?>
<mame build="0.289 (invented)">
  <machine name="orbitk"><description>Orbit Kite (World)</description><year>1991</year>
    <rom name="a.bin" size="16" crc="0000000c" sha1="cccccccccccccccccccccccccccccccccccccccc"/></machine>
  <machine name="orbitkj" cloneof="orbitk"><description>Orbit Kite (Japan)</description>
    <rom name="a.bin" size="16" crc="0000000d"/></machine>
  <machine name="orbsnd" isdevice="yes" runnable="no"><description>Orbit sound</description></machine>
</mame>"#;

const SOFTWARE_LIST: &str = r#"<?xml version="1.0"?><!DOCTYPE softwarelist SYSTEM "softwarelist.dtd">
<softwarelist name="megadriv" description="Sega Mega Drive cartridges">
  <software name="hopper"><description>Star Hopper (Europe)</description>
    <part name="cart" interface="megadriv_cart"><dataarea name="rom" size="0x10">
      <rom name="hopper.bin" size="0x10" crc="0000000e" sha1="eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"/>
    </dataarea></part></software>
</softwarelist>"#;

const CATVER: &str = ";; CatVer 0.289 / invented ;;\n\n[FOLDER_SETTINGS]\nRootFolderIcon mame\n\n\
                      [ROOT_FOLDER]\n\n[Category]\norbitk=Shooter / Flying\norbitkj=Shooter / Flying\n\n\
                      [VerAdded]\norbitk=.37b16\n";

const NPLAYERS: &str = ";; NPlayers 0.278 / invented ;;\n[NPlayers]\norbitk=2P alt\n";

/// Each entity holds ten of the one before. Expanded, the last is a billion letters.
fn billion_laughs() -> String {
    let mut entities = String::from("<!ENTITY lol0 \"lol\">");
    for level in 1..10 {
        let refs = format!("&lol{};", level - 1).repeat(10);
        entities += &format!("<!ENTITY lol{level} \"{refs}\">");
    }
    format!(
        "<?xml version=\"1.0\"?><!DOCTYPE datafile [{entities}]>\
         <datafile><header><name>Nintendo - Game Boy</name></header>\
         <game name=\"&lol9;\"><rom name=\"a\" size=\"1\" crc=\"00000001\"/></game></datafile>"
    )
}

fn prepare(folder: &Path, name: &str, content: &[u8]) -> Prepared {
    let file = folder.join("desk").join(name);
    write(&folder.join("desk"), name, content);
    read(&file, &folder.join("databases"), &()).unwrap()
}

fn console(prepared: &Prepared, name: &str) -> Console {
    prepared.consoles.iter().find(|c| c.name == name).unwrap().clone()
}

fn lookup(path: &Path, sha: &str) -> Option<crate::reference::Match> {
    let reference = Reference::open(path).unwrap();
    let form = Fingerprint { sha1: Some(sha.into()), ..Fingerprint::default() };
    reference.file(None, &[form]).unwrap()
}

#[test]
fn each_format_brings_its_games_and_suggests_its_console() {
    let dir = tempdir().unwrap();
    let snes = logiqx(
        "Nintendo - Super Nintendo Entertainment System (Parent-Clone)",
        "",
        &[("Star Hopper (Europe)", b"1"), ("Star Hopper (USA)", b"2"), ("Moon Racer (USA)", b"3")],
    );
    let tosec = logiqx(
        "Commodore Amiga - Games - [ADF]",
        "Commodore Amiga - Games - [ADF] (TOSEC-v2026-01-01_CM)",
        &[("Orbit (1991)(Nobody)(Disk 1 of 2)", b"4"), ("Orbit (1991)(Nobody)(Disk 2 of 2)", b"5")],
    );
    let gizmo = logiqx("Invented - Gizmo", "", &[("Gizmo Game", b"6")]);
    let cases = [
        (
            "snes.dat",
            snes.as_bytes(),
            "Nintendo - Super Nintendo Entertainment System",
            Some("snes"),
            2,
        ),
        ("amiga.dat", tosec.as_bytes(), "Commodore Amiga", Some("amiga"), 1),
        ("md.dat", CLRMAMEPRO.as_bytes(), "Sega - Mega Drive - Genesis", Some("megadrive"), 1),
        ("mame0289.xml", LISTXML.as_bytes(), "MAME", Some("mame"), 2),
        ("megadriv.xml", SOFTWARE_LIST.as_bytes(), "megadriv", Some("megadrive"), 1),
        ("gizmo.dat", gizmo.as_bytes(), "Invented - Gizmo", None, 1),
    ];
    for (file, content, name, system, games) in cases {
        let prepared = prepare(dir.path(), file, content);
        let found = &prepared.consoles;
        assert_eq!(found.len(), 1, "{file}");
        assert_eq!((found[0].name.as_str(), found[0].system.as_deref()), (name, system), "{file}");
        assert_eq!((found[0].lists, found[0].games), (1, games), "{file}");
        assert!(prepared.skipped.is_empty() && prepared.support.is_empty(), "{file}");
    }
    for (file, content, sets) in [("catver.ini", CATVER, 2), ("nplayers.ini", NPLAYERS, 1)] {
        let prepared = prepare(dir.path(), file, content.as_bytes());
        assert!(prepared.consoles.is_empty());
        assert_eq!(prepared.support, [Support { name: file.into(), sets }]);
    }
}

#[test]
fn support_files_keep_their_details_by_set() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    let id = add(
        prepare(dir.path(), "catver.ini", CATVER.as_bytes()),
        &databases,
        &BTreeMap::new(),
        None,
    )
    .unwrap();
    let db = Connection::open(databases.join(format!("{id}.sqlite"))).unwrap();
    let mut query = db.prepare("SELECT field, value FROM details WHERE name = 'orbitk'").unwrap();
    let details: Vec<(String, String)> =
        query.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect();
    let pairs = [("Category", "Shooter / Flying"), ("VerAdded", ".37b16")];
    assert_eq!(details, pairs.map(|(f, v)| (f.to_string(), v.to_string())));
    let version: String = db.query_row("SELECT version FROM lists", [], |r| r.get(0)).unwrap();
    assert_eq!(version, "CatVer 0.289 / invented");
}

#[test]
fn a_pack_is_read_from_its_zip_and_what_is_no_list_is_named_and_skipped() {
    let dir = tempdir().unwrap();
    let snes =
        logiqx("Nintendo - Super Nintendo Entertainment System", "", &[("Star Hopper", b"1")]);
    let bomb = billion_laughs();
    let pack = zip(&[
        ("TOSEC/", b""),
        ("TOSEC/snes.dat", snes.as_bytes()),
        ("TOSEC/md.dat", CLRMAMEPRO.as_bytes()),
        ("TOSEC/bomb.dat", bomb.as_bytes()),
        ("TOSEC/broken.dat", b"<datafile><game name=\"a\">"),
        ("CUEs/Orbit.cue", b"FILE \"Orbit.bin\" BINARY"),
        ("readme.txt", b"hello"),
        ("catver.ini", CATVER.as_bytes()),
    ]);
    let prepared = prepare(dir.path(), "pack.zip", &pack);
    let names: Vec<&str> = prepared.consoles.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["Nintendo - Super Nintendo Entertainment System", "Sega - Mega Drive - Genesis"]
    );
    assert_eq!(prepared.support.len(), 1);
    let skipped: Vec<&str> = prepared.skipped.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(skipped, ["TOSEC/bomb.dat", "TOSEC/broken.dat", "CUEs/Orbit.cue", "readme.txt"]);
    assert!(prepared.skipped[0].reason.contains("entities"), "{:?}", prepared.skipped[0]);
}

#[test]
fn a_list_with_entity_expansion_is_refused() {
    let dir = tempdir().unwrap();
    write(&dir.path().join("desk"), "bomb.dat", billion_laughs().as_bytes());
    let databases = dir.path().join("databases");
    let error = read(&dir.path().join("desk/bomb.dat"), &databases, &()).unwrap_err();
    assert!(matches!(&error, Error::Refused(why) if why.contains("entities")), "{error}");
    assert!(fs::read_dir(&databases).unwrap().next().is_none(), "the staged file is gone");
}

#[test]
fn an_unknown_console_is_asked_and_a_list_without_one_is_left_out() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    let gizmo = logiqx("Invented - Gizmo", "", &[("Gizmo Game", b"6")]);
    let pack = zip(&[("gizmo.dat", gizmo.as_bytes()), ("md.dat", CLRMAMEPRO.as_bytes())]);
    let prepared = prepare(dir.path(), "pack.zip", &pack);
    assert_eq!(console(&prepared, "Invented - Gizmo").system, None);

    // Without an answer the gizmo list is left out, and the person may change a suggestion.
    let answers =
        BTreeMap::from([("Sega - Mega Drive - Genesis".to_string(), Some("sega32x".into()))]);
    let id = add(prepared, &databases, &answers, None).unwrap();
    let added = databases.join(format!("{id}.sqlite"));
    assert_eq!(lookup(&added, &sha1(b"6")), None);
    let found = lookup(&added, &"a".repeat(40)).unwrap();
    assert_eq!((found.title.as_str(), found.system.as_str()), ("Orbit Racer", "sega32x"));
    assert_eq!(
        (found.source.as_str(), found.list.as_str()),
        ("pack.zip", "Sega - Mega Drive - Genesis")
    );

    let prepared = prepare(dir.path(), "pack.zip", &pack);
    let answers = BTreeMap::from([
        ("Invented - Gizmo".to_string(), Some("snes".to_string())),
        ("Sega - Mega Drive - Genesis".to_string(), None),
    ]);
    let id = add(prepared, &databases, &answers, None).unwrap();
    let added = databases.join(format!("{id}.sqlite"));
    assert_eq!(lookup(&added, &sha1(b"6")).unwrap().system, "snes");
    assert_eq!(lookup(&added, &"a".repeat(40)), None);

    let prepared = prepare(dir.path(), "pack.zip", &pack);
    let nothing = BTreeMap::from([("Sega - Mega Drive - Genesis".to_string(), None)]);
    assert!(matches!(add(prepared, &databases, &nothing, None), Err(Error::Refused(_))));
    let prepared = prepare(dir.path(), "pack.zip", &pack);
    let unknown = BTreeMap::from([("Invented - Gizmo".to_string(), Some("gizmo".to_string()))]);
    assert!(add(prepared, &databases, &unknown, None).is_err());
}

#[test]
fn added_files_stay_apart_from_the_project_database_and_each_is_removed_alone() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    let project = dir.path().join("games.sqlite");
    let first = prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes());
    let first = add(first, &databases, &BTreeMap::new(), None).unwrap();
    // A read that is never added leaves nothing behind.
    drop(prepare(dir.path(), "mame.xml", LISTXML.as_bytes()));
    let second = prepare(dir.path(), "megadriv.xml", SOFTWARE_LIST.as_bytes());
    let second = add(second, &databases, &BTreeMap::new(), None).unwrap();
    assert_eq!((first.as_str(), second.as_str()), ("0001", "0002"));
    assert_eq!(files(&databases).unwrap().len(), 2);
    assert_eq!(fs::read_dir(&databases).unwrap().count(), 2);

    let both = open_all(&project, &databases);
    let lists: Vec<String> = both.lists().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(lists, ["Sega - Mega Drive - Genesis", "megadriv"]);
    // Windows removes no file that is open.
    drop(both);
    remove(&databases, &first).unwrap();
    let left = open_all(&project, &databases);
    let lists: Vec<String> = left.lists().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(lists, ["megadriv"]);
    assert!(remove(&databases, "../games").is_err());
    assert!(!project.exists());
}

/// The project's database first, then the added files.
fn open_all(project: &Path, databases: &Path) -> Reference {
    let paths = [vec![project.to_path_buf()], files(databases).unwrap()].concat();
    let (reference, broken) = Reference::open_all(&paths);
    assert!(broken.is_empty(), "{broken:?}");
    reference
}

fn import(vault: &Vault, folder: &Path) {
    let found = formats::detect::detect(folder).remove(0);
    let request = Request { chosen: folder.into(), found, media: None };
    let none = Reference::none();
    let source = Source::read(request, Lists { reference: &none, arcade: &[] }, &()).unwrap();
    let choices = Choices::default();
    run(vault, &source, &choices, &none, begin(vault, &source, &choices).unwrap(), &()).unwrap();
}

fn every_game(vault: &Vault) -> String {
    let catalog = &vault.catalog;
    let ids = catalog.all_releases().unwrap();
    let matches: BTreeMap<_, _> = catalog.matches(&ids).unwrap().into_iter().collect();
    format!("{:?} {matches:?}", catalog.releases(&ids).unwrap())
}

#[test]
fn removing_an_added_file_changes_no_title_and_no_edit() {
    let dir = tempdir().unwrap();
    let (source, databases) = (dir.path().join("source"), dir.path().join("databases"));
    let project = dir.path().join("games.sqlite");
    let content = |seed| rom::snes(seed, false);
    for (seed, name) in [(1, "hopper"), (2, "racer"), (3, "mine")] {
        write(&source, &format!("snes/{name}.sfc"), &content(seed));
    }
    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    let games = vault.catalog.releases(&vault.catalog.all_releases().unwrap()).unwrap();
    let mine = games.iter().find(|game| game.title() == "mine").unwrap().id;
    vault.catalog.edit(&[mine], Field::Title, &Edit::Set("My Own Title".into())).unwrap();

    let list = logiqx(
        "Nintendo - Super Nintendo Entertainment System",
        "",
        &[
            ("Star Hopper (Europe)", &content(1)),
            ("Moon Racer (USA)", &content(2)),
            ("Not Mine (Japan)", &content(3)),
        ],
    );
    let id =
        add(prepare(dir.path(), "snes.dat", list.as_bytes()), &databases, &BTreeMap::new(), None)
            .unwrap();
    // A later file knows one of them by another name. The first file that knows a game decides.
    let other = logiqx(
        "Nintendo - Super Nintendo Entertainment System",
        "",
        &[("Moon Racer Turbo (USA)", &content(2))],
    );
    add(prepare(dir.path(), "other.dat", other.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    let mut titles: Vec<String> = vault
        .catalog
        .releases(&vault.catalog.all_releases().unwrap())
        .unwrap()
        .iter()
        .map(|game| game.title().to_string())
        .collect();
    titles.sort();
    assert_eq!(titles, ["Moon Racer", "My Own Title", "Star Hopper"]);
    let before = every_game(&vault);

    remove(&databases, &id).unwrap();
    let left = open_all(&project, &databases);
    assert_eq!(left.lists().unwrap().len(), 1);
    assert!(vault.catalog.releases_to_look_up(&left.ids().unwrap()).unwrap().is_empty());
    recognise(&vault, &left, &()).unwrap();
    assert_eq!(every_game(&vault), before);
}

/// Loads a real pack, such as TOSEC's, named by `RVS_DATPACK`. Measure it in a release build:
/// `RVS_DATPACK=<zip> cargo test -p engine --release a_real_pack -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_real_pack_loads_with_its_time_and_size() {
    let pack = PathBuf::from(std::env::var("RVS_DATPACK").expect("RVS_DATPACK names a pack"));
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    let start = std::time::Instant::now();
    let prepared = read(&pack, &databases, &()).unwrap();
    let read_in = start.elapsed();
    let staged = fs::metadata(prepared.staged.path()).unwrap().len();
    let known: Vec<&Console> = prepared.consoles.iter().filter(|c| c.system.is_some()).collect();
    let unknown: Vec<&str> =
        prepared.consoles.iter().filter(|c| c.system.is_none()).map(|c| c.name.as_str()).collect();
    let lists: usize = prepared.consoles.iter().map(|c| c.lists).sum();
    let games =
        |consoles: &mut dyn Iterator<Item = &Console>| consoles.map(|c| c.games).sum::<usize>();
    println!(
        "pack {} bytes, {lists} lists, {} skipped",
        fs::metadata(&pack).unwrap().len(),
        prepared.skipped.len()
    );
    println!("read in {read_in:.1?}, staged database {staged} bytes");
    println!(
        "{} consoles with {} games, {} known with {} games",
        prepared.consoles.len(),
        games(&mut prepared.consoles.iter()),
        known.len(),
        games(&mut known.iter().copied())
    );
    println!("asked about: {unknown:?}");
    let reasons: HashSet<&str> = prepared.skipped.iter().map(|s| s.reason.as_str()).collect();
    println!("skipped because: {reasons:?}");
    let start = std::time::Instant::now();
    let id = add(prepared, &databases, &BTreeMap::new(), None).unwrap();
    let added = fs::metadata(databases.join(format!("{id}.sqlite"))).unwrap().len();
    println!("added in {:.1?}, {added} bytes", start.elapsed());
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find(|line| line.starts_with("VmHWM"));
    println!("peak memory: {}", peak.unwrap_or("unknown"));
}

#[test]
fn a_console_named_with_its_maker_or_several_names_is_suggested() {
    let cases = [
        ("Nintendo Famicom & Entertainment System", Some("nes")),
        ("Nintendo Super Famicom & Super Entertainment System", Some("snes")),
        ("Sega Mark III & Master System", Some("mastersystem")),
        ("MSX MSX2", Some("msx2")),
        ("FinalBurn Neo - Arcade Games", Some("fbneo")),
        ("Kaypro II", None),
        ("Invented Gizmo", None),
    ];
    for (name, system) in cases {
        assert_eq!(suggest(name), system, "{name}");
    }
}

fn title(vault: &Vault) -> String {
    let games = vault.catalog.releases(&vault.catalog.all_releases().unwrap()).unwrap();
    games[0].title().to_string()
}

fn snes_list(games: &[(&str, &[u8])]) -> String {
    logiqx("Nintendo - Super Nintendo Entertainment System", "", games)
}

#[test]
fn an_accepted_similar_title_survives_adding_a_file_and_another_title_is_asked() {
    use crate::catalog::questions::QuestionState;
    let dir = tempdir().unwrap();
    let (source, databases) = (dir.path().join("source"), dir.path().join("databases"));
    let project = dir.path().join("games.sqlite");
    let content = |seed| rom::snes(seed, false);
    write(&source, "snes/star hoper.sfc", &content(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    // The first file knows the title only, from another dump.
    let first = snes_list(&[("Star Hopper (Europe)", &content(99))]);
    add(prepare(dir.path(), "a.dat", first.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    let open = |vault: &Vault| vault.catalog.questions(QuestionState::Open).unwrap();
    let asked: Vec<i64> = open(&vault).iter().map(|q| q.id).collect();
    assert_eq!(asked.len(), 1, "a similar title");
    vault.catalog.answer(&asked, QuestionState::Accepted).unwrap();
    assert_eq!(title(&vault), "Star Hopper");

    // The second file knows the very file under another title.
    let second = snes_list(&[("Hopper Deluxe (USA)", &content(1))]);
    add(prepare(dir.path(), "b.dat", second.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    assert_eq!(title(&vault), "Star Hopper", "the person's yes stays");
    // Settings asks, and Needs attention stays empty (D-103). Settings knows the match is the
    // person's choice, and leaves it unticked.
    assert!(open(&vault).is_empty());
    let asked = vault.catalog.database_updates().unwrap();
    assert_eq!((asked.len(), asked[0].group.as_str()), (1, "database-update"));
    assert!(vault.catalog.accepted_title(asked[0].release.unwrap()).unwrap());
    let matched = || {
        let found = vault.catalog.matches(&vault.catalog.all_releases().unwrap()).unwrap();
        found.into_values().next().map(|found| (found.database, found.entry, found.verified))
    };
    let before = matched();
    vault.catalog.answer(&[asked[0].id], QuestionState::Accepted).unwrap();
    assert_eq!(title(&vault), "Hopper Deluxe");
    let deluxe = ("b.dat".to_string(), "Hopper Deluxe (USA)".to_string(), true);
    assert_eq!(matched(), Some(deluxe));

    // Undo takes back the title and the match together.
    let change = vault.catalog.last_change().unwrap().unwrap();
    vault.catalog.undo(change.id).unwrap();
    assert_eq!((title(&vault), matched()), ("Star Hopper".to_string(), before));
}

#[test]
fn a_name_match_of_the_first_database_survives_a_content_match_of_a_later_one() {
    let dir = tempdir().unwrap();
    let (source, databases) = (dir.path().join("source"), dir.path().join("databases"));
    let project = dir.path().join("games.sqlite");
    let content = |seed| rom::snes(seed, false);
    write(&source, "snes/Star Hopper (Europe).sfc", &content(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    let first = snes_list(&[("Star Hopper (Europe)", &content(99))]);
    add(prepare(dir.path(), "a.dat", first.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    let found = || vault.catalog.matches(&vault.catalog.all_releases().unwrap()).unwrap();
    assert_eq!(found().into_values().next().unwrap().database, "a.dat");
    let second = snes_list(&[("Hopper Deluxe (USA)", &content(1))]);
    add(prepare(dir.path(), "b.dat", second.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    let found = found().into_values().next().unwrap();
    assert_eq!((found.database.as_str(), title(&vault).as_str()), ("a.dat", "Star Hopper"));
}

#[test]
fn an_accepted_name_match_stays_the_person_s_when_the_game_is_looked_up_again() {
    let dir = tempdir().unwrap();
    let (source, databases) = (dir.path().join("source"), dir.path().join("databases"));
    let project = dir.path().join("games.sqlite");
    let content = |seed| rom::snes(seed, false);
    write(&source, "snes/Star Hopper (Europe).sfc", &content(1));
    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    let first = snes_list(&[("Star Hopper (Europe)", &content(99))]);
    add(prepare(dir.path(), "a.dat", first.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    let game = vault.catalog.all_releases().unwrap()[0];
    let found = || vault.catalog.matches(&[game]).unwrap().remove(&game).unwrap();
    assert_eq!(found().algo, "name", "found by its name alone");
    // As the person's yes to a database-match question leaves it.
    let answer = Match { algo: crate::catalog::matches::ANSWER.into(), ..found() };
    vault.catalog.set_match(game, &answer).unwrap();

    let second = snes_list(&[("Moon Racer (Europe)", &content(2))]);
    add(prepare(dir.path(), "b.dat", second.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    recognise(&vault, &open_all(&project, &databases), &()).unwrap();
    assert_eq!(found(), answer);
}

#[test]
fn a_vault_used_with_other_files_on_another_computer_is_not_looked_up_again() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("source");
    let project = dir.path().join("games.sqlite");
    write(&source, "snes/Star Hopper (Europe).sfc", &rom::snes(1, false));
    let (_vault_dir, vault) = vault();
    import(&vault, &source);
    let computers = ["here", "there"].map(|name| dir.path().join(name));
    for (computer, game) in computers.iter().zip(["Moon Racer (USA)", "High Tide (USA)"]) {
        let list = snes_list(&[(game, b"another game")]);
        fs::create_dir_all(computer).unwrap();
        let file = format!("{game}.dat");
        add(prepare(dir.path(), &file, list.as_bytes()), computer, &BTreeMap::new(), None).unwrap();
    }
    let [here, there] = computers.map(|computer| open_all(&project, &computer));
    recognise(&vault, &here, &()).unwrap();
    assert_eq!(vault.catalog.releases_to_look_up(&there.ids().unwrap()).unwrap().len(), 1);
    recognise(&vault, &there, &()).unwrap();
    for reference in [&here, &there] {
        let ids = reference.ids().unwrap();
        assert!(vault.catalog.releases_to_look_up(&ids).unwrap().is_empty());
    }
}

#[test]
fn a_database_file_that_cant_be_read_is_left_out_and_the_others_are_used() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    add(prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes()), &databases, &BTreeMap::new(), None)
        .unwrap();
    fs::write(databases.join("0002.sqlite"), b"not a database").unwrap();
    let (reference, broken) = Reference::open_all(&files(&databases).unwrap());
    assert_eq!(broken.len(), 1);
    assert_eq!(reference.lists().unwrap().len(), 1);
}

#[test]
fn added_files_keep_their_order_past_9999() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    fs::create_dir_all(&databases).unwrap();
    let copy = |id: &str| fs::write(databases.join(format!("{id}.sqlite")), b"").unwrap();
    copy("9999");
    copy("0002");
    // Too large for a number: not one that the app gave.
    copy("99999999999999999999999");
    let id = add(
        prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes()),
        &databases,
        &BTreeMap::new(),
        None,
    );
    assert_eq!(id.unwrap(), "10000");
    let names: Vec<String> = files(&databases)
        .unwrap()
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["0002.sqlite", "9999.sqlite", "10000.sqlite"]);
}

/// `megabytes` of tiny games in one deflated member.
fn deflate_bomb(path: &Path, megabytes: usize) {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(true);
    zip.start_file("Nintendo - Game Boy.dat", options).unwrap();
    let header =
        "<?xml version=\"1.0\"?><datafile><header><name>Nintendo - Game Boy</name></header>";
    zip.write_all(header.as_bytes()).unwrap();
    let game =
        b"<game name=\"a\"><rom name=\"a\" size=\"1\" crc=\"00000001\"/></game>".repeat(16 * 1024);
    let mut written = 0;
    while written < megabytes << 20 {
        zip.write_all(&game).unwrap();
        written += game.len();
    }
    zip.write_all(b"</datafile>").unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_zip_member_that_unpacks_to_far_more_than_a_list_is_skipped() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bomb.zip");
    deflate_bomb(&path, 16);
    let error = read(&path, &dir.path().join("databases"), &()).unwrap_err();
    assert!(error.to_string().contains("unpacks to far more"), "{error}");
}

/// Measures a large bomb: `RVS_BOMB_MB=256 cargo test -p engine --release a_deflate_bomb --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn a_deflate_bomb_stays_small_and_quick() {
    let megabytes: usize = std::env::var("RVS_BOMB_MB").unwrap_or("256".into()).parse().unwrap();
    let dir = tempdir().unwrap();
    let path = dir.path().join("bomb.zip");
    deflate_bomb(&path, megabytes);
    println!("zip {} bytes, {megabytes} MB inside", fs::metadata(&path).unwrap().len());
    let start = std::time::Instant::now();
    let read = read(&path, &dir.path().join("databases"), &()).map(drop);
    println!("{read:?} in {:.1?}", start.elapsed());
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    println!("{}", status.lines().find(|l| l.starts_with("VmHWM")).unwrap_or(""));
}

#[test]
fn no_number_is_left_after_the_largest_one() {
    let dir = tempdir().unwrap();
    let databases = dir.path().join("databases");
    fs::create_dir_all(&databases).unwrap();
    fs::write(databases.join(format!("{}.sqlite", u64::MAX)), b"").unwrap();
    let prepared = prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes());
    assert!(add(prepared, &databases, &BTreeMap::new(), None).is_err());
}

/// Reads a list into the vault's folder, as the app does.
fn add_to_vault(vault: &Vault, dir: &Path, name: &str, content: &str) -> String {
    write(&dir.join("desk"), name, content.as_bytes());
    let prepared = read(&dir.join("desk").join(name), &folder(vault), &()).unwrap();
    add(prepared, &folder(vault), &BTreeMap::new(), None).unwrap()
}

fn ids(vault: &Vault, project: &Path) -> Vec<String> {
    in_order(vault, project).unwrap().into_iter().map(|(id, _)| id).collect()
}

#[test]
fn the_vault_keeps_the_order_of_its_databases_and_a_new_one_goes_last() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("games.sqlite");
    let (vault_dir, vault) = vault();
    add_to_vault(&vault, dir.path(), "md.dat", CLRMAMEPRO);
    add_to_vault(&vault, dir.path(), "megadriv.xml", SOFTWARE_LIST);
    assert!(folder(&vault).starts_with(vault.root()));
    assert_eq!(ids(&vault, &project), ["0001", "0002"]);
    fs::write(&project, b"").unwrap();
    assert_eq!(ids(&vault, &project), [PROJECT, "0001", "0002"]);

    let order = ["0002", PROJECT, "0001"].map(String::from);
    set_order(&vault, &project, &order).unwrap();
    add_to_vault(&vault, dir.path(), "mame.xml", LISTXML);
    assert_eq!(ids(&vault, &project), ["0002", PROJECT, "0001", "0003"]);
    // The first one decides.
    let paths: Vec<_> = in_order(&vault, &project).unwrap().into_iter().map(|(_, p)| p).collect();
    let (reference, _) = Reference::open_all(&paths);
    let lists: Vec<String> = reference.lists().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(lists[0], "megadriv");

    // An order that misses one, or names one twice, is refused.
    assert!(set_order(&vault, &project, &order).is_err());
    let twice = ["0002", "0002", "0001", "0003"].map(String::from);
    assert!(set_order(&vault, &project, &twice).is_err());
    // It moves with the vault.
    drop(vault);
    let vault = Vault::open(&vault_dir.path().join("vault")).unwrap();
    assert_eq!(ids(&vault, &project), ["0002", PROJECT, "0001", "0003"]);
}

#[test]
fn a_newer_file_takes_the_place_of_the_one_it_replaces() {
    let dir = tempdir().unwrap();
    let (_vault_dir, vault) = vault();
    add_to_vault(&vault, dir.path(), "md.dat", CLRMAMEPRO);
    add_to_vault(&vault, dir.path(), "megadriv.xml", SOFTWARE_LIST);
    let about_first = || about(&folder(&vault).join("0001.sqlite")).unwrap();
    let before = about_first();
    assert_eq!((before.name.as_str(), before.consoles), ("md.dat", 1));
    assert_eq!(before.games, 1, "two editions of one game");
    assert_eq!(before.version, "20261201");
    assert_eq!(before.notice, "Added by you from md.dat");
    assert!(before.bytes > 0);

    let newer = CLRMAMEPRO.replace("20261201", "20270101");
    write(&dir.path().join("desk"), "md new.dat", newer.as_bytes());
    let read_newer = || read(&dir.path().join("desk/md new.dat"), &folder(&vault), &()).unwrap();
    let none = BTreeMap::new();
    assert!(add(read_newer(), &folder(&vault), &none, Some("0009")).is_err());
    assert_eq!(add(read_newer(), &folder(&vault), &none, Some("0001")).unwrap(), "0001");
    assert_eq!(files(&folder(&vault)).unwrap().len(), 2);
    assert_eq!(
        (about_first().version.as_str(), about_first().name.as_str()),
        ("20270101", "md new.dat")
    );
}

#[test]
fn databases_move_from_the_app_s_folder_into_every_vault_and_a_stopped_move_loses_nothing() {
    let dir = tempdir().unwrap();
    let old = dir.path().join("app data").join(FOLDER);
    fs::create_dir_all(&old).unwrap();
    let to_32x =
        BTreeMap::from([("Sega - Mega Drive - Genesis".to_string(), Some("sega32x".to_string()))]);
    add(prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes()), &old, &to_32x, None).unwrap();
    add(
        prepare(dir.path(), "megadriv.xml", SOFTWARE_LIST.as_bytes()),
        &old,
        &BTreeMap::new(),
        None,
    )
    .unwrap();
    fs::write(
        old.join("downloads.json"),
        r#"{"redump":{"https://x":{"tag":"a","asked":1,"changed":true}}}"#,
    )
    .unwrap();
    fs::create_dir_all(old.join("downloads/0a0b")).unwrap();
    let (_blocked_dir, blocked) = vault();
    let (_a_dir, a) = vault();
    let (_b_dir, b) = vault();
    // The third vault is on a drive that is away.
    let away = "a vault that is away".to_string();
    let all = [a.id().to_string(), b.id().to_string(), away.clone()];
    add_to_vault(&a, dir.path(), "mame.xml", LISTXML);
    // The same lists, for another console.
    add_to_vault(&a, dir.path(), "md.dat", CLRMAMEPRO);

    // The vault's folder can't be made: everything stays where it was.
    fs::write(folder(&blocked), b"a file in the way").unwrap();
    assert!(move_into(&old, &blocked, &all).is_err());
    assert_eq!(files(&old).unwrap().len(), 2);

    // A move that stopped after copying the second one but before writing that down.
    fs::copy(old.join("0002.sqlite"), folder(&a).join("0003.sqlite")).unwrap();
    assert_eq!(move_into(&old, &a, &all).unwrap(), [b.id(), away.as_str()]);
    let in_vault = |vault: &Vault| -> Vec<(String, usize)> {
        let found = files(&folder(vault)).unwrap();
        let about = found.iter().map(|path| about(path).unwrap());
        about.map(|about| (about.name, about.consoles)).collect()
    };
    let with = |names: &[&str]| -> Vec<(String, usize)> {
        names.iter().map(|name| (name.to_string(), 1)).collect()
    };
    let systems_of = |vault: &Vault| -> Vec<String> {
        let found = files(&folder(vault)).unwrap();
        let open = |path: &PathBuf| Connection::open(path).unwrap();
        let system = |db: Connection| db.query_row("SELECT system FROM lists", [], |r| r.get(0));
        found.iter().map(|path| system(open(path)).unwrap()).collect()
    };
    assert_eq!(in_vault(&a), with(&["mame.xml", "md.dat", "megadriv.xml", "md.dat"]));
    assert_eq!(systems_of(&a)[1..], ["megadrive", "megadrive", "sega32x"], "each once");
    assert_eq!(files(&old).unwrap().len(), 2, "until every vault has its copy");
    let memory = fs::read_to_string(folder(&a).join("downloads.json")).unwrap();
    assert!(memory.contains("https://x"), "{memory}");

    // A database that the person removed from a vault doesn't come back.
    remove(&folder(&a), "0004").unwrap();
    assert_eq!(move_into(&old, &a, &all).unwrap(), [b.id(), away.as_str()]);
    assert_eq!(in_vault(&a).len(), 3);

    assert_eq!(move_into(&old, &b, &all).unwrap(), [away.as_str()]);
    assert_eq!(in_vault(&b), with(&["md.dat", "megadriv.xml"]));
    assert!(fs::read_to_string(folder(&b).join("downloads.json")).unwrap().contains("https://x"));
    assert_eq!(files(&old).unwrap().len(), 2);
    assert!(old.join("downloads.json").exists());

    // The person doesn't wait for the vault that is away: every other one has its copies.
    stop_waiting(&old, &away).unwrap();
    assert_eq!(move_into(&old, &b, &all).unwrap(), Vec::<String>::new());
    assert!(files(&old).unwrap().is_empty());
    for gone in ["downloads.json", "downloads", COPIED] {
        assert!(!old.join(gone).exists(), "{gone}");
    }
    assert_eq!(in_vault(&b).len(), 2);
    assert!(move_into(&old, &a, &all).unwrap().is_empty());
    assert!(move_into(&dir.path().join("never there"), &a, &all).unwrap().is_empty());
}

#[test]
fn a_database_removed_after_a_stopped_move_stays_removed() {
    let dir = tempdir().unwrap();
    let old = dir.path().join("app data").join(FOLDER);
    fs::create_dir_all(&old).unwrap();
    add(prepare(dir.path(), "md.dat", CLRMAMEPRO.as_bytes()), &old, &BTreeMap::new(), None)
        .unwrap();
    let (_vault_dir, vault) = vault();
    // The move stopped after the copy and before it was written down.
    fs::create_dir_all(folder(&vault)).unwrap();
    fs::copy(old.join("0001.sqlite"), folder(&vault).join("0001.sqlite")).unwrap();
    remove(&folder(&vault), "0001").unwrap();
    assert!(move_into(&old, &vault, &[vault.id().to_string()]).unwrap().is_empty());
    assert!(files(&folder(&vault)).unwrap().is_empty(), "it doesn't come back");
    assert!(files(&old).unwrap().is_empty());

    // A newer file that took the place of an older one doesn't bring the older one back.
    let list = prepare(dir.path(), "megadriv.xml", SOFTWARE_LIST.as_bytes());
    add(list, &old, &BTreeMap::new(), None).unwrap();
    fs::copy(old.join("0001.sqlite"), folder(&vault).join("0001.sqlite")).unwrap();
    let newer = CLRMAMEPRO.replace("20261201", "20270101");
    let read_newer = prepare(dir.path(), "md new.dat", newer.as_bytes());
    add(read_newer, &folder(&vault), &BTreeMap::new(), Some("0001")).unwrap();
    assert!(move_into(&old, &vault, &[vault.id().to_string()]).unwrap().is_empty());
    assert_eq!(files(&folder(&vault)).unwrap().len(), 1);
}
