use super::*;
use fixtures::{tree, write};
use tempfile::TempDir;

fn card(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_bytes())).collect();
    tree(dir.path(), &files);
    dir
}

fn open(dir: &TempDir, product: &str) -> SourceLibrary {
    let found =
        Found { product: product.into(), root: dir.path().to_path_buf(), ..Found::default() };
    read(&found).unwrap()
}

/// Folder and console of every system.
fn consoles_of(library: &SourceLibrary) -> Vec<(&str, Option<&str>)> {
    library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect()
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    library.entries.iter().map(|e| e.key.as_str()).collect()
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    library.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no entry {key}"))
}

fn field<'a>(library: &'a SourceLibrary, key: &str, field: Field) -> Option<&'a str> {
    entry(library, key).fields.get(&field).map(String::as_str)
}

/// Kind and path on the card of every picture of a game.
fn media(library: &SourceLibrary, dir: &TempDir, key: &str) -> Vec<(MediaType, String)> {
    let found = &entry(library, key).media;
    found.iter().map(|m| (m.kind, card::relative(dir.path(), &m.path))).collect()
}

fn cover(path: &str) -> Vec<(MediaType, String)> {
    vec![(MediaType::Cover, path.to_string())]
}

const ONION_GBA: &str = r#"{"label":"Game Boy Advance","rompath":"../../Roms/GBA","imgpath":"../../Roms/GBA/Imgs","gamelist":"../../Roms/GBA/miyoogamelist.xml","extlist":"gba|zip|7z","launch":"launch.sh"}"#;

fn onion() -> TempDir {
    card(&[
        ("Emu/GBA/config.json", ONION_GBA),
        ("Roms/GBA/Orbit.gba", "1"),
        ("Roms/GBA/Drift.gba", "2"),
        (
            "Roms/GBA/miyoogamelist.xml",
            "<?xml version=\"1.0\"?>\n<gameList>\n<game><path>./Orbit.gba</path>\
             <name>Orbit & Moon</name><image>./Imgs/Orbit.png</image></game>\n\
             <game><path>./Drift.gba</path><name>Drift</name></game>\n</gameList>\n",
        ),
        ("Roms/GBA/Imgs/Orbit.png", "png"),
        ("Roms/GBA/GBA_cache6.db", "db"),
        (
            "Roms/PS/Voyage.m3u",
            ".multi-disc/Voyage (Disc 1).chd\n.multi-disc/Voyage (Disc 2).chd\n",
        ),
        ("Roms/PS/.multi-disc/Voyage (Disc 1).chd", "1"),
        ("Roms/PS/.multi-disc/Voyage (Disc 2).chd", "2"),
        (
            "Roms/favourite.json",
            concat!(
                r#"{"label":"Orbit","launch":"/mnt/SDCARD/Emu/GBA/../../Emu/GBA/launch.sh","type":5,"#,
                r#""rompath":"/mnt/SDCARD/Emu/GBA/../../Roms/GBA/Orbit.gba"}"#,
                "\n"
            ),
        ),
    ])
}

#[test]
fn an_onion_card_brings_titles_pictures_and_favourites() {
    let dir = onion();
    let before = fixtures::Snapshot::take(dir.path());
    let library = open(&dir, "onion");

    assert_eq!(consoles_of(&library), [("GBA", Some("gba")), ("PS", Some("psx"))]);
    // The bare `&` of Onion's generator is read.
    assert_eq!(field(&library, "GBA/Orbit.gba", Field::Title), Some("Orbit & Moon"));
    assert_eq!(field(&library, "GBA/Orbit.gba", Field::Favorite), Some("true"));
    assert_eq!(media(&library, &dir, "GBA/Orbit.gba"), cover("Roms/GBA/Imgs/Orbit.png"));
    assert_eq!(field(&library, "GBA/Drift.gba", Field::Title), Some("Drift"));
    assert_eq!(media(&library, &dir, "GBA/Drift.gba"), []);
    // The discs are hidden and belong to their playlist.
    assert_eq!(keys(&library), ["GBA/Drift.gba", "GBA/Orbit.gba"]);
    assert_eq!(library.notes, []);
    assert!(before.diff(&fixtures::Snapshot::take(dir.path())).is_empty());
}

fn trimui_config(rompath: &str, imgpath: &str) -> String {
    format!(r#"{{"label":"x","rompath":"{rompath}","imgpath":"{imgpath}","launch":"launch.sh",}}"#)
}

fn trimui() -> TempDir {
    let gba = format!("\u{feff}{}", trimui_config("../../Roms/GBA", "../../Imgs/GBA"));
    let ps = trimui_config("../../Roms/PS", "../../Imgs/PS");
    card(&[
        ("Emus/GBA/config.json", &gba),
        ("Emus/PS/config.json", &ps),
        ("Roms/GBA/Orbit.gba", "1"),
        ("Roms/GBA/GBA_cache7.db", "db"),
        ("Imgs/GBA/Orbit.png", "png"),
        ("Roms/PS/Voyage.m3u", "./.Voyage/Voyage (Disc 1).chd\n./.Voyage/Voyage (Disc 2).chd\n"),
        ("Roms/PS/.Voyage/Voyage (Disc 1).chd", "1"),
        ("Roms/PS/.Voyage/Voyage (Disc 2).chd", "2"),
        ("Imgs/PS/Voyage.png", "png"),
    ])
}

fn row(title: &str, path: &str) -> CacheRow {
    CacheRow { title: title.into(), path: path.into(), folder: false }
}

#[test]
fn a_trimui_card_brings_games_pictures_and_the_titles_of_its_cache() {
    let dir = trimui();
    let mut library = open(&dir, "trimui");
    assert_eq!(consoles_of(&library), [("GBA", Some("gba")), ("PS", Some("psx"))]);
    assert_eq!(title_caches(&library), [dir.path().join("Roms/GBA/GBA_cache7.db")]);
    assert_eq!(library.notes, []);

    add_cache_titles(
        &mut library,
        dir.path(),
        &[row("Orbit (My Edit)", "/mnt/SDCARD/Roms/GBA/Orbit.gba")],
    );
    assert_eq!(keys(&library), ["GBA/Orbit.gba", "PS/Voyage.m3u"]);
    assert_eq!(field(&library, "GBA/Orbit.gba", Field::Title), Some("Orbit (My Edit)"));
    assert_eq!(media(&library, &dir, "GBA/Orbit.gba"), cover("Imgs/GBA/Orbit.png"));
    assert_eq!(media(&library, &dir, "PS/Voyage.m3u"), cover("Imgs/PS/Voyage.png"));
}

#[test]
fn a_cache_that_only_repeats_file_names_adds_nothing() {
    let dir = card(&[("Roms/GBA/Orbit.gba", "1"), ("Roms/GBA/Sub/Drift.gba", "2")]);
    let mut library = open(&dir, "trimui");
    let folder = CacheRow { folder: true, ..row("A folder", "/mnt/SDCARD/Roms/GBA/Sub") };
    add_cache_titles(
        &mut library,
        dir.path(),
        &[
            row("Orbit", "/mnt/SDCARD/Roms/GBA/Orbit.gba"),
            row("Drift.gba", "/mnt/SDCARD/Roms/GBA/Sub/Drift.gba"),
            row("Gone", "/mnt/SDCARD/Roms/GBA/Gone.gba"),
            row("Outside", "/mnt/SDCARD/../../secret"),
            folder,
        ],
    );
    assert_eq!(library.entries, []);
}

#[test]
fn a_config_that_moves_folders_is_followed() {
    let pgm = trimui_config("../../Roms/PGM", "../../Imgs/FBNEO");
    let daphne = trimui_config("../../Roms/DAPHNE/roms", "../../Imgs/DAPHNE");
    let carts = trimui_config("../../Roms/PICO", "../../Roms/PICO");
    let dir = card(&[
        ("Emus/PGM/config.json", &pgm),
        ("Emus/DAPHNE/config.json", &daphne),
        ("Emus/PICO/config.json", &carts),
        ("Emus/_Scraper/config.json", &pgm),
        ("Emus/BAD/config.json", "{"),
        ("Roms/PGM/drift.zip", "1"),
        ("Imgs/FBNEO/drift.png", "png"),
        ("Roms/DAPHNE/roms/orbit.zip", "1"),
        ("Roms/PICO/Orbit.p8.png", "cart"),
        ("Imgs/PICO/Orbit.p8.png", "png"),
        ("Roms/APPS/Clock.sh", "no"),
        ("Roms/FFMPEG/clip.mp4", "no"),
    ]);
    let library = open(&dir, "crossmix");
    assert_eq!(
        consoles_of(&library),
        [("DAPHNE/roms", Some("daphne")), ("PGM", Some("pgm")), ("PICO", Some("pico8"))]
    );
    assert_eq!(media(&library, &dir, "PGM/drift.zip"), cover("Imgs/FBNEO/drift.png"));
    // A cart that is a PNG is a game, and the picture in the art folder is its cover.
    assert_eq!(media(&library, &dir, "PICO/Orbit.p8.png"), cover("Imgs/PICO/Orbit.p8.png"));
    assert_eq!(
        library.notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(),
        ["broken-config"]
    );
}

#[test]
fn a_spruce_card_brings_details_and_nested_games() {
    let dir = card(&[
        ("spruce/version", "4.7.0"),
        ("Emu/SFC/config.json", r#"{"extlist":"sfc|zip"}"#),
        ("Roms/SFC/Orbit (World).sfc", "1"),
        ("Roms/SFC/Hacks/Drift.sfc", "2"),
        (
            "Roms/SFC/gamelist.xml",
            "<gameList>\n<game><path>./Orbit (World).sfc</path><name>Orbit</name>\
             <image>./Imgs/Orbit (World).png</image><rating>0.8</rating>\
             <releasedate>19930401T000000</releasedate><developer>Example Works</developer>\
             <genre>Racing, Arcade</genre></game>\n\
             <game><path>./Hacks/Drift.sfc</path><name>Drift &amp; Run</name></game>\n</gameList>\n",
        ),
        ("Roms/SFC/Imgs/Orbit (World).png", "png"),
        ("Roms/SFC/Imgs/Hacks/Drift.qoi", "qoi"),
        ("Roms/SFC/Imgs_small/Orbit (World).png", "small"),
        (
            "Saves/pyui-favorites.json",
            r#"[{"rom_file_path":"/mnt/SDCARD/Roms/SFC/Hacks/Drift.sfc"}]"#,
        ),
    ]);
    let library = open(&dir, "spruceos");
    assert_eq!(consoles_of(&library), [("SFC", Some("snes"))]);

    let orbit = "SFC/Orbit (World).sfc";
    assert_eq!(field(&library, orbit, Field::Title), Some("Orbit"));
    assert_eq!(field(&library, orbit, Field::Rating), Some("0.8"));
    assert_eq!(field(&library, orbit, Field::ReleaseDate), Some("1993-04-01"));
    assert_eq!(field(&library, orbit, Field::Developer), Some("Example Works"));
    assert_eq!(field(&library, orbit, Field::Genre), Some("Racing; Arcade"));
    assert_eq!(media(&library, &dir, orbit), cover("Roms/SFC/Imgs/Orbit (World).png"));

    let drift = "SFC/Hacks/Drift.sfc";
    assert_eq!(field(&library, drift, Field::Title), Some("Drift & Run"));
    assert_eq!(field(&library, drift, Field::Favorite), Some("true"));
    assert_eq!(media(&library, &dir, drift), cover("Roms/SFC/Imgs/Hacks/Drift.qoi"));
}

#[test]
fn allium_reads_a_list_in_every_folder_and_prefers_gamelist_xml() {
    let list = |title: &str| {
        format!("<gameList><game><path>./Drift.gba</path><name>{title}</name></game></gameList>")
    };
    let dir = card(&[
        ("Roms/GBA/Sea/Drift.gba", "1"),
        ("Roms/GBA/Sea/gamelist.xml", &list("From gamelist")),
        ("Roms/GBA/Sea/miyoogamelist.xml", &list("From miyoogamelist")),
    ]);
    let library = open(&dir, "allium");
    assert_eq!(field(&library, "GBA/Sea/Drift.gba", Field::Title), Some("From gamelist"));
    let library = open(&dir, "spruceos");
    assert_eq!(field(&library, "GBA/Sea/Drift.gba", Field::Title), Some("From miyoogamelist"));
}

#[test]
fn a_list_cannot_name_files_outside_the_card() {
    let dir = card(&[
        ("card/Roms/GBA/Orbit.gba", "1"),
        ("secret.gba", "x"),
        (
            "card/Roms/GBA/miyoogamelist.xml",
            "<gameList><game><path>../../../secret.gba</path><name>No</name></game>\
             <game><path>./Gone.gba</path><name>Gone</name></game>\
             <game><path>./Orbit.gba</path><name>Orbit</name>\
             <image>../../../secret.gba</image></game></gameList>",
        ),
    ]);
    let found =
        Found { product: "onion".into(), root: dir.path().join("card"), ..Found::default() };
    let library = read(&found).unwrap();
    assert_eq!(keys(&library), ["GBA/Orbit.gba"]);
    assert_eq!(library.entries[0].media, []);
    let codes: Vec<&str> = library.notes.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["entry-outside", "entry-without-file"]);
}

fn anbernic_cards() -> (TempDir, TempDir) {
    let first = card(&[
        ("Roms/SFC/Orbit.sfc", "1"),
        ("Roms/SFC/Imgs/Orbit.png", "png"),
        ("Roms/SMS/Drift.sms", "2"),
        ("Roms/APPS/Clock.sh", "no"),
        ("saves_RA/x", "s"),
    ]);
    let second = card(&[("Roms/SFC/Voyage.zip", "3"), ("Roms/SFC/Imgs/Imgs/Voyage.png", "png")]);
    (first, second)
}

#[test]
fn both_anbernic_cards_are_read_as_separate_sources() {
    let (first, second) = anbernic_cards();
    let library = open(&first, "anbernic-stock");
    assert_eq!(consoles_of(&library), [("SFC", Some("snes")), ("SMS", Some("mastersystem"))]);
    assert_eq!(keys(&library), ["SFC/Orbit.sfc"]);
    assert_eq!(media(&library, &first, "SFC/Orbit.sfc"), cover("Roms/SFC/Imgs/Orbit.png"));

    let library = open(&second, "anbernic-stock");
    assert_eq!(media(&library, &second, "SFC/Voyage.zip"), cover("Roms/SFC/Imgs/Imgs/Voyage.png"));
}

#[test]
fn garlic_arcade_titles_come_from_mame_csv() {
    let dir = card(&[
        ("CFW/skin/settings.json", "{}"),
        ("CFW/config/mame.csv", "driftrc,Drift Racer (World, set 1)\ngone,Gone\n"),
        ("Roms/FBNEO/driftrc.zip", "1"),
        ("Roms/SFC/driftrc.zip", "2"),
        ("BIOS/neogeo.zip", "b"),
    ]);
    let library = open(&dir, "garlicos");
    assert_eq!(
        field(&library, "FBNEO/driftrc.zip", Field::Title),
        Some("Drift Racer (World, set 1)")
    );
    assert_eq!(keys(&library), ["FBNEO/driftrc.zip"]);
    assert_eq!(library.system_paths, [dir.path().join("BIOS")]);
}

#[test]
fn a_second_garlic_card_may_hold_console_folders_in_its_root() {
    let dir = card(&[("GBA/Orbit.gba", "1"), ("GBA/Imgs/Orbit.png", "png"), ("Saves/a.srm", "s")]);
    let library = open(&dir, "garlicos");
    assert_eq!(consoles_of(&library), [("GBA", Some("gba"))]);
    assert_eq!(media(&library, &dir, "GBA/Orbit.gba"), cover("GBA/Imgs/Orbit.png"));
}

#[test]
fn koriki_titles_come_from_alias_files() {
    let ini = "[CONSOLES]\nconsoleList = ARCADE\n[ARCADE]\nromDirs = /mnt/SDCARD/Roms/ARCADE/\n\
               aliasFile = /mnt/SDCARD/.simplemenu/alias.txt\n[GBA]\nromDirs = /mnt/SDCARD/Roms/GBA\n";
    let dir = card(&[
        (".simplemenu/section_groups/a.ini", ini),
        (".simplemenu/alias.txt", "driftrc=Drift Racer\nOrbit=Wrong folder\n"),
        ("Roms/ARCADE/driftrc.zip", "1"),
        ("Roms/GBA/Orbit.gba", "2"),
        ("Roms/SFC/Voyage.sfc", "3"),
        ("Roms/SFC/alias.txt", "Voyage=The Voyage\n"),
    ]);
    let library = open(&dir, "koriki");
    assert_eq!(field(&library, "ARCADE/driftrc.zip", Field::Title), Some("Drift Racer"));
    assert_eq!(field(&library, "SFC/Voyage.sfc", Field::Title), Some("The Voyage"));
    assert_eq!(keys(&library), ["ARCADE/driftrc.zip", "SFC/Voyage.sfc"]);
}

#[test]
fn a_shared_folder_is_asked_about_unless_the_file_types_decide() {
    let dir = card(&[("Roms/WS/a.ws", "1"), ("Roms/NGP/b.zip", "2")]);
    let library = open(&dir, "onion");
    assert_eq!(consoles_of(&library), [("NGP", None), ("WS", Some("wonderswan"))]);
    let asked = library.notes.iter().find(|n| n.code == "shared-folder").unwrap();
    assert_eq!(asked.text, "Holds games of one of these consoles: ngp, ngpc.");

    write(dir.path(), "Roms/WS/c.wsc", b"3");
    let library = open(&dir, "onion");
    assert_eq!(consoles_of(&library)[1], ("WS", None));
}

#[test]
fn saves_beside_games_are_not_games() {
    let dir = card(&[
        ("Roms/GBA/Orbit.gba", "1"),
        ("Roms/GBA/Orbit.srm", "s"),
        ("Roms/GBA/Orbit.state1", "s"),
        ("Roms/GBA/Imgs/Orbit.png", "png"),
    ]);
    assert_eq!(keys(&open(&dir, "anbernic-stock")), ["GBA/Orbit.gba"]);
}

#[test]
fn an_unknown_handheld_card_still_brings_its_folders() {
    let dir = card(&[("Roms/GBA/Orbit.gba", "1"), ("Roms/Mystery/thing.bin", "2")]);
    let library = open(&dir, "a-new-firmware");
    assert_eq!(consoles_of(&library), [("GBA", Some("gba")), ("Mystery", None)]);
}

/// onion.md: the stock firmware has Onion's `Emu`, `Roms/<SYS>/Imgs` and `miyoogamelist.xml`.
#[test]
fn a_miyoo_stock_card_brings_the_titles_and_pictures_of_its_list() {
    let dir = card(&[
        ("Emu/GBA/config.json", ONION_GBA),
        ("Roms/GBA/Orbit.gba", "1"),
        ("Roms/GBA/Drift.gba", "2"),
        (
            "Roms/GBA/miyoogamelist.xml",
            "<?xml version=\"1.0\"?>\n<gameList>\n<game><path>./Orbit.gba</path>\
             <name>Orbit &amp; Moon</name><image>./Imgs/Orbit.png</image></game>\n</gameList>\n",
        ),
        ("Roms/GBA/Imgs/Orbit.png", "png"),
        ("Roms/GBA/Imgs/Drift.png", "png"),
    ]);
    let library = open(&dir, "miyoo-stock");
    assert_eq!(consoles_of(&library), [("GBA", Some("gba"))]);
    assert_eq!(field(&library, "GBA/Orbit.gba", Field::Title), Some("Orbit & Moon"));
    assert_eq!(media(&library, &dir, "GBA/Orbit.gba"), cover("Roms/GBA/Imgs/Orbit.png"));
    // A game that the list doesn't name keeps its file name and finds its picture by it.
    assert_eq!(field(&library, "GBA/Drift.gba", Field::Title), None);
    assert_eq!(media(&library, &dir, "GBA/Drift.gba"), cover("Roms/GBA/Imgs/Drift.png"));
}
