//! RetroFE folders as its source and the research card describe them, with invented games.

use super::*;
use crate::detect::detect;
use fixtures::write;
use tempfile::{TempDir, tempdir};

const SNES: &str = "Super Nintendo Entertainment System";

const LIST: &str = r#"<menu>
  <game name="Star Otter (USA)">
    <description>Star Otter</description>
    <manufacturer>Fable Soft</manufacturer>
    <developer>Otter Works</developer>
    <year>1993</year>
    <players>2</players>
    <enabled>No</enabled>
  </game>
  <game name="Lost Tide"><description>Lost & Tide</description></game>
</menu>
"#;

fn retrofe(name: &str, files: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let root = dir.path().join(name);
    write(&root, "settings.conf", b"layout = Moss\n");
    write(&root, "layouts/Moss/layout.xml", b"<layout/>");
    write(&root, "collections/Main/menu.txt", SNES.as_bytes());
    files.iter().for_each(|(path, text)| write(&root, path, text.as_bytes()));
    (dir, root)
}

/// Paths and texts below the collection of the Super Nintendo.
fn snes(files: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let files: Vec<(String, &str)> = files
        .iter()
        .map(|(path, text)| match path.strip_prefix('/') {
            Some(path) => (path.to_string(), *text),
            None => (format!("collections/{SNES}/{path}"), *text),
        })
        .collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (&**path, *text)).collect();
    retrofe("RetroFE", &files)
}

fn read_all(root: &Path) -> SourceLibrary {
    super::super::read(&detect(root).remove(0)).unwrap()
}

fn codes(library: &SourceLibrary) -> Vec<&str> {
    let mut codes: Vec<&str> = library.notes.iter().map(|note| note.code.as_str()).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    library.entries.iter().map(|entry| entry.key.as_str()).collect()
}

fn game<'a>(library: &'a SourceLibrary, name: &str) -> &'a SourceEntry {
    let found = library.entries.iter().find(|entry| entry.key.ends_with(name));
    found.unwrap_or_else(|| panic!("{name}: {:?}", keys(library)))
}

fn field(entry: &SourceEntry, field: Field) -> Option<&str> {
    entry.fields.get(&field).map(String::as_str)
}

#[test]
fn retrofe_names_the_game_of_an_include_list_that_has_no_file() {
    let (_dir, root) = snes(&[
        ("settings.conf", "list.extensions = sfc,zip\nlist.menuSort = yes"),
        ("include.txt", "# mine\nStar Otter (USA)\nLost Tide # soon\n"),
        ("roms/Star Otter (USA).sfc", "game"),
        ("/meta/hyperlist/Super Nintendo Entertainment System.xml", LIST),
    ]);
    let library = read_all(&root);
    let system = &library.systems[0];
    assert_eq!((library.systems.len(), system.system.as_deref()), (1, Some("snes")));
    assert_eq!(keys(&library), [format!("{SNES}/Star Otter (USA).sfc")]);
    let missing: Vec<_> =
        library.notes.iter().filter(|note| note.code == "entry-without-file").collect();
    let [missing] = missing.as_slice() else { panic!("{:?}", library.notes) };
    assert!(missing.path.as_ref().unwrap().ends_with("roms/Lost Tide"));
    // Its details can still go to a game of the vault.
    assert_eq!(field(&library.unfiled[0], Field::Title), Some("Lost & Tide"));
    assert_eq!(codes(&library), ["entry-without-file", "repaired-list", "themes-left-out"]);
}

#[test]
fn retrofe_brings_details_lists_and_every_kind_of_artwork() {
    let art = |name: &str| format!("medium_artwork/{name}");
    let (_dir, root) = snes(&[
        ("settings.conf", "list.extensions = sfc"),
        ("roms/Star Otter (USA).sfc", "game"),
        ("roms/Moss.sfc", "game"),
        ("roms/Moss.srm", "save"),
        ("exclude.txt", "Moss\n"),
        ("playlists/favorites.txt", "star otter (usa)\nGone\n"),
        ("playlists/Sea.txt", "Star Otter (USA)\n_Arcade:Buoy\nGone\n"),
        ("playlists/lastplayed.txt", "Moss\n"),
        ("playlists/year.txt", "*\n"),
        ("medium_artwork/story/Star Otter (USA).txt", "An otter finds a star.\r\n"),
        (&art("artwork_front/Star Otter (USA).png"), "front"),
        (&art("artwork_back/Star Otter (USA).jpg"), "back"),
        (&art("medium_front/Star Otter (USA).png"), "cartridge"),
        (&art("logo/Star Otter (USA).png"), "logo"),
        (&art("screentitle/Star Otter (USA).png"), "title"),
        (&art("video/Star Otter (USA).mp4"), "video"),
        (&art("logo/Nobody.png"), "logo"),
        (&art("cabinet/Star Otter (USA).png"), "cabinet"),
        ("/collections/Arcade/settings.conf", "list.extensions = zip"),
        ("/collections/Arcade/roms/Buoy.zip", "game"),
        ("/collections/Arcade/playlists/Sea.txt", "Buoy\n"),
        ("/collections/_Old/roms/Old.zip", "game"),
        ("/meta/hyperlist/Super Nintendo Entertainment System.extra.xml", LIST),
        (
            "/collections/playCount.txt",
            "_Super Nintendo Entertainment System:Star Otter (USA);7;1798000000\n",
        ),
        (
            "/collections/timeSpent.txt",
            "_Super Nintendo Entertainment System:Star Otter (USA);90.6\n",
        ),
    ]);
    let library = read_all(&root);
    let otter = game(&library, "Star Otter (USA).sfc");
    for (name, value) in [
        (Field::Title, "Star Otter"),
        (Field::Publisher, "Fable Soft"),
        (Field::Developer, "Otter Works"),
        (Field::ReleaseDate, "1993"),
        (Field::Players, "2"),
        (Field::Description, "An otter finds a star."),
        (Field::Favorite, "true"),
        (Field::PlayCount, "7"),
        (Field::PlayTime, "90"),
    ] {
        assert_eq!(field(otter, name), Some(value), "{name}");
    }
    // RetroFE doesn't look at `enabled`.
    assert_eq!(field(otter, Field::Hidden), None);
    let kinds: Vec<MediaType> = otter.media.iter().map(|media| media.kind).collect();
    use MediaType::*;
    assert_eq!(kinds, [Cover, BackCover, PhysicalMedia, Logo, TitleScreen, Video]);
    let moss = game(&library, "Moss.sfc");
    assert_eq!((field(moss, Field::Hidden), field(moss, Field::Favorite)), (Some("true"), None));
    assert_eq!(library.entries.len(), 3);

    let [sea] = library.collections.as_slice() else { panic!("{:?}", library.collections) };
    let expected = ["Arcade/Buoy.zip", "Super Nintendo Entertainment System/Star Otter (USA).sfc"];
    assert_eq!(
        (&*sea.name, &*sea.entries, &*sea.missing),
        ("Sea", &expected.map(String::from)[..], &["Gone".to_string()][..])
    );
    assert_eq!(
        codes(&library),
        ["artwork-left-out", "artwork-without-game", "repaired-list", "themes-left-out"]
    );
}

#[test]
fn retrofe_games_and_artwork_can_lie_elsewhere_and_a_lost_folder_is_asked_for() {
    let dir = tempdir().unwrap();
    let elsewhere = dir.path().join("Drive");
    write(&elsewhere, "Games/Deep/Star Otter (USA).sfc", b"game");
    write(&elsewhere, "Wheels/Star Otter (USA).png", b"logo");
    let drive = elsewhere.display().to_string();
    let settings = format!(
        "list.path = {drive}/Games\nlist.romHierarchy = true\nlist.extensions = sfc\n\
         media.logo = {drive}/Wheels\nmetadata.type = Nintendo\n"
    );
    let (_root_dir, root) = snes(&[
        ("settings.conf", "list.extensions = zip"),
        ("settings1.conf", &settings),
        ("/meta/hyperlist/Nintendo.xml", LIST),
    ]);
    let library = read_all(&root);
    let otter = game(&library, "Deep/Star Otter (USA).sfc");
    assert_eq!(field(otter, Field::Title), Some("Star Otter"));
    assert_eq!(otter.media.len(), 1);

    let (_dir, root) =
        snes(&[("settings.conf", "list.path = Q:/lost/Games\nlist.extensions = sfc")]);
    let mut found = detect(&root).remove(0);
    let Err(ReadError::FolderMissing { configured, .. }) = super::super::read(&found) else {
        panic!("the folder is not asked for")
    };
    assert_eq!(configured, "Q:/lost/Games");
    found.moved.insert(configured, elsewhere.join("Games/Deep"));
    assert_eq!(keys(&super::super::read(&found).unwrap()).len(), 1);
}

#[test]
fn retrofe_collections_that_share_a_folder_bring_each_game_once() {
    let (_dir, root) = snes(&[
        ("settings.conf", "list.extensions = sfc"),
        ("roms/Moss.sfc", "game"),
        ("roms/Buoy.sfc", "game"),
        (
            "/collections/Sea Games/settings.conf",
            "list.path = collections/Super Nintendo Entertainment System/roms\nlist.extensions = sfc",
        ),
        ("/collections/Sea Games/include.txt", "Buoy"),
        ("/collections/Mix/Super Nintendo Entertainment System.sub", "Moss\n"),
    ]);
    let library = read_all(&root);
    assert_eq!((library.systems.len(), library.entries.len()), (1, 2));
    let lists: Vec<(&str, usize)> =
        library.collections.iter().map(|list| (&*list.name, list.entries.len())).collect();
    assert_eq!(lists, [("Sea Games", 1), ("Mix", 1)]);
}

#[test]
fn retrofe_details_that_are_only_in_its_database_are_named() {
    let (_dir, root) = snes(&[
        ("settings.conf", "list.extensions = sfc"),
        ("roms/Moss.sfc", "game"),
        ("/meta.db", "SQLite format 3"),
    ]);
    assert_eq!(codes(&read_all(&root)), ["details-in-database", "themes-left-out"]);
}

#[test]
fn a_retrofe_pack_of_coinops_is_recognised_and_read() {
    let game = "collections/Arcade/roms/Buoy.zip";
    let settings = ("collections/Arcade/settings.conf", "list.extensions = zip");
    for (name, more) in [("CoinOPS Deluxe", "readme.txt"), ("Arcade", "Start CoinOPS.exe")] {
        let (_dir, root) = retrofe(name, &[(game, "game"), settings, (more, "")]);
        let found = detect(&root);
        assert_eq!((found.len(), &*found[0].product), (1, "coinops"), "{name}");
        assert!(found[0].targets.is_empty() && found[0].can_read);
        assert_eq!(found[0].inside.as_ref().unwrap().product, "retrofe");
        let library = read_all(&root);
        assert_eq!((&*library.product, library.entries.len()), ("coinops", 1));
        assert_eq!(library.systems[0].system.as_deref(), Some("arcade"));
    }
    let (_dir, root) = retrofe("Arcade", &[(game, "game"), ("start.bat", ""), ("exit.bat", "")]);
    assert_eq!(detect(&root)[0].product, "coinops");
    let (_dir, root) = retrofe("Arcade", &[(game, "game"), ("start.bat", "")]);
    assert_eq!((&*detect(&root)[0].product, detect(&root)[0].targets.len()), ("retrofe", 1));
}

#[test]
fn retrofe_settings_lead_to_no_network_folder_or_folder_around_it_without_an_answer() {
    let network = if cfg!(windows) { r"\\?\" } else { "/nowhere" };
    let dir = tempdir().unwrap();
    let root = dir.path().join("RetroFE");
    write(dir.path(), "Sets/orbit.zip", b"a");
    write(&root, "layouts/Moss/layout.xml", b"a");
    let sets = dir.path().join("Sets");
    let far = format!("{network}{}", sets.display());
    for written in [far.as_str(), "..", &dir.path().display().to_string()] {
        let settings = format!("list.path = {written}\nlist.extensions = zip\n");
        write(&root, "settings.conf", b"");
        write(&root, "collections/Arcade/settings.conf", settings.as_bytes());
        let mut found = detect(&root).remove(0);
        let Err(ReadError::FolderMissing { configured, .. }) = super::super::read(&found) else {
            panic!("no question about {written}")
        };
        assert_eq!(configured, written);
        found.moved.insert(configured, sets.clone());
        assert_eq!(super::super::read(&found).unwrap().entries.len(), 1);
    }

    // Pictures that nobody may look at are a note, and a name stays in its folder.
    let settings = format!("media.logo = {far}\nlist.extensions = zip\n");
    write(&root, "collections/Arcade/settings.conf", settings.as_bytes());
    write(&root, "collections/Arcade/roms/orbit.zip", b"a");
    write(&root, "collections/Arcade/include.txt", b"orbit\n../../../letter\n");
    let library = super::super::read(&detect(&root).remove(0)).unwrap();
    let codes: Vec<&str> = library.notes.iter().map(|note| note.code.as_str()).collect();
    assert!(codes.contains(&"artwork-elsewhere"), "{codes:?}");
    assert!(library.unfiled[0].path.parent().unwrap().ends_with("collections/Arcade/roms"));
}

#[test]
fn two_retrofe_collections_with_one_folder_of_other_things_keep_their_consoles() {
    let settings = |types: &str| format!("list.path = ../Stuff\nlist.extensions = {types}\n");
    let (dir, root) = retrofe(
        "RetroFE",
        &[
            ("collections/Arcade/settings.conf", &settings("zip")),
            (&format!("collections/{SNES}/settings.conf"), &settings("sfc,zip")),
            ("collections/Sega Genesis/settings.conf", "list.path = ../Other"),
            ("collections/Sega Genesis/include.txt", "Moss"),
        ],
    );
    for name in ["Orbit.sfc", "Tide.sfc", "drift.zip", "taxes.pdf"] {
        write(dir.path(), &format!("Stuff/{name}"), name.as_bytes());
    }
    // No file types say what a game is there.
    write(dir.path(), "Other/Moss.zip", b"a");
    write(dir.path(), "Other/letters.zip", b"b");
    let library = read_all(&root);
    let games: BTreeMap<String, Option<&str>> = library
        .entries
        .iter()
        .map(|entry| {
            let mut systems = library.systems.iter();
            let system = systems.find(|system| system.folder == entry.folder).unwrap();
            (stem(&entry.path), system.system.as_deref())
        })
        .collect();
    let expected = [
        ("Orbit", Some("snes")),
        ("Tide", Some("snes")),
        ("drift", Some("snes")),
        ("Moss", Some("megadrive")),
    ];
    assert_eq!(games, expected.map(|(name, id)| (name.to_string(), id)).into());
    assert_eq!(library.entries.len(), 4);
    let folders: BTreeSet<_> = library.listed_only.iter().map(|one| one.file_name()).collect();
    assert_eq!(folders.len(), 2, "{:?}", library.listed_only);
    let arcade = library.collections.iter().find(|one| one.name == "Arcade").unwrap();
    assert_eq!(arcade.entries, [format!("{SNES}/drift.zip")]);
}

#[test]
fn only_included_retrofe_games_come_out_of_a_folder_of_other_things() {
    let (dir, root) = snes(&[
        ("settings.conf", "list.path = ../Stuff;../Stuff/\nlist.extensions = zip,sfc\n"),
        ("include.txt", "Orbit\n"),
    ]);
    write(dir.path(), "Stuff/Orbit.zip", b"a");
    write(dir.path(), "Stuff/Taxes.zip", b"b");
    let library = read_all(&root);
    assert_eq!(keys(&library), [format!("{SNES}/Orbit.zip")]);
    // The folder is there twice, which makes no collection of the console.
    assert_eq!((library.systems.len(), library.collections.len()), (1, 0));
}
