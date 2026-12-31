use super::*;
use crate::detect::detect;
use crate::model::SourceEntry;
use fixtures::{CachedGame, Snapshot, skyscraper_cache};
use tempfile::TempDir;

/// The SHA-1 of invented bytes, as Skyscraper names a game by them.
fn sha1(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

/// An invented cache of two games in `cache/snes`: one named by its bytes, one by its name.
fn cache() -> (TempDir, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let (orbit, drift) = (sha1(b"orbit"), sha1(b"Drift (Europe).zip"));
    let games = [
        CachedGame {
            id: &orbit,
            rom: "/home/pi/RetroPie/roms/snes/Orbit (USA).sfc",
            title: "Orbit",
        },
        CachedGame { id: &drift, rom: "C:\\Games\\snes\\Drift (Europe).zip", title: "Drift" },
    ];
    skyscraper_cache(&dir.path().join("cache/snes"), &games);
    (dir, orbit, drift)
}

fn open(root: &Path) -> SourceLibrary {
    let found = detect(root).remove(0);
    assert_eq!((found.product.as_str(), found.can_read), (PRODUCT, true));
    crate::read::read(&found).unwrap()
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    library.unfiled.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no entry {key}"))
}

fn provided(by: &str, at: &str) -> Provided {
    Provided { by: by.into(), at: Some(at.into()), ..Provided::default() }
}

/// A platform folder with this `db.xml` and, if given, `priorities.xml`.
fn platform(db: &str, priorities: Option<&str>) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let text = format!("<?xml version=\"1.0\"?>\n<resources>\n{db}</resources>\n");
    fixtures::write(dir.path(), "snes/db.xml", text.as_bytes());
    fixtures::write(dir.path(), "snes/quickid.xml", b"<quickids/>");
    if let Some(order) = priorities {
        let text = format!("<priorities>{order}</priorities>");
        fixtures::write(dir.path(), "snes/priorities.xml", text.as_bytes());
    }
    dir
}

#[test]
fn a_skyscraper_cache_brings_each_value_with_its_site_and_time() {
    let (dir, orbit, _) = cache();
    let library = open(&dir.path().join("cache"));
    assert!(library.entries.is_empty(), "a cache has no game files");
    let system = &library.systems[0];
    assert_eq!((system.folder.as_str(), system.system.as_deref()), ("snes", Some("snes")));

    let game = entry(&library, &format!("snes/{orbit}"));
    assert_eq!(game.path, dir.path().join("cache/snes/Orbit (USA).sfc"));
    assert_eq!(game.fields[&Field::Title], "Orbit");
    // `priorities.xml` puts the older description first. Entities are read.
    assert_eq!(game.fields[&Field::Description], "Invented story of Orbit & friends.");
    assert_eq!(game.fields[&Field::ReleaseDate], "1994-03-01");
    assert_eq!(game.fields[&Field::Genre], "Action; Platform");
    assert_eq!(game.raw[&Field::Genre], "Action, Platform");
    assert_eq!(game.fields[&Field::Players], "1-2");
    assert_eq!(game.fields[&Field::Rating], "0.8");
    assert_eq!(game.fields.len(), 6, "the site's name of the console isn't a detail");
    let january = "2026-01-01T00:00:00Z";
    assert_eq!(game.provided[&Field::Description], provided("screenscraper", january));
    let february = "2026-02-01T00:00:00Z";
    assert_eq!(game.provided[&Field::ReleaseDate], provided("thegamesdb", february));
    assert_eq!(game.provided.len(), game.fields.len(), "every value says where it is from");
}

#[test]
fn skyscraper_cache_pictures_that_may_be_smaller_are_marked() {
    let (dir, orbit, _) = cache();
    let library = open(&dir.path().join("cache"));
    let game = entry(&library, &format!("snes/{orbit}"));
    let media: Vec<(MediaType, String, bool)> = game
        .media
        .iter()
        .map(|m| {
            (
                m.kind,
                crate::paths::slashed(m.path.strip_prefix(dir.path()).unwrap()).unwrap(),
                m.smaller,
            )
        })
        .collect();
    let at = |kind: &str| format!("cache/snes/{kind}s/screenscraper/{orbit}");
    // The wheel's file is gone, so Skyscraper itself leaves it out.
    assert_eq!(
        media,
        [
            (MediaType::Cover, at("cover"), true),
            (MediaType::Fanart, at("fanart"), false),
            (MediaType::Screenshot, at("screenshot"), true),
        ]
    );
    let from = game.media.iter().map(|m| m.provided.clone().unwrap());
    assert!(from.into_iter().all(|from| from == provided("screenscraper", "2026-01-01T00:00:00Z")));
}

#[test]
fn other_sites_values_of_a_skyscraper_cache_come_beside_its_own_choice() {
    let (dir, orbit, _) = cache();
    let library = open(&dir.path().join("cache"));
    let game = entry(&library, &format!("snes/{orbit}"));
    assert_eq!(game.fields[&Field::Description], "Invented story of Orbit & friends.");
    let newer = OtherValue {
        field: Field::Description,
        value: "A newer invented story.".into(),
        provided: provided("thegamesdb", "2026-02-01T00:00:00Z"),
    };
    assert_eq!(game.alternatives.fields, [newer]);
    let [older] = &game.alternatives.media[..] else { panic!("{:?}", game.alternatives.media) };
    assert_eq!(older.kind, MediaType::Fanart);
    assert!(older.path.ends_with(format!("fanarts/thegamesdb/{orbit}")));
    assert!(!older.smaller, "Skyscraper leaves fanart as it is");
    assert_eq!(older.provided.as_ref().unwrap().by, "thegamesdb");
    assert!(game.media.iter().all(|media| !media.path.starts_with(&older.path)));
}

#[test]
fn a_skyscraper_cache_value_that_says_the_same_is_no_alternative() {
    let db = "<resource id=\"a\" type=\"title\" source=\"screenscraper\" timestamp=\"2\">Orbit</resource>
        <resource id=\"a\" type=\"title\" source=\"thegamesdb\" timestamp=\"1\">Orbit</resource>
        <resource id=\"a\" type=\"title\" source=\"igdb\" timestamp=\"1\">Orbit II</resource>
        <resource id=\"a\" type=\"title\" source=\"arcadedb\" timestamp=\"1\">Orbit II</resource>
        <resource id=\"a\" type=\"platform\" source=\"igdb\" timestamp=\"1\">SNES</resource>\n";
    let dir = platform(db, None);
    let library = open(&dir.path().join("snes"));
    let others = &library.unfiled[0].alternatives.fields;
    let values: Vec<(&str, &str)> =
        others.iter().map(|o| (o.value.as_str(), o.provided.by.as_str())).collect();
    assert_eq!(values, [("Orbit II", "igdb")]);
}

#[test]
fn a_skyscraper_cache_id_of_a_name_is_no_checksum() {
    let (dir, orbit, drift) = cache();
    let library = open(&dir.path().join("cache"));
    assert_eq!(entry(&library, &format!("snes/{orbit}")).sha1, Some(orbit));
    let drift = entry(&library, &format!("snes/{drift}"));
    assert_eq!(drift.sha1, None, "Skyscraper took the SHA-1 of the archive's name");
    assert_eq!(drift.path.file_name().unwrap(), "Drift (Europe).zip");
}

#[test]
fn a_skyscraper_cache_is_found_from_a_platform_and_from_the_folder_above() {
    let (dir, _, _) = cache();
    for chosen in ["cache", "cache/snes"] {
        let found = detect(&dir.path().join(chosen)).remove(0);
        assert_eq!(found.product, PRODUCT, "{chosen}");
        assert_eq!(found.root, dir.path().join("cache"), "{chosen}");
    }
    // A platform folder chosen alone reads only itself.
    let found =
        Found { product: PRODUCT.into(), root: dir.path().join("cache/snes"), ..Found::default() };
    assert_eq!(read(&found).unwrap().unfiled.len(), 2);
}

#[test]
fn without_priorities_the_newest_skyscraper_cache_value_wins() {
    let id = "a".repeat(40);
    let db = format!(
        "<resource id=\"{id}\" type=\"title\" source=\"screenscraper\" timestamp=\"2\">New</resource>\n\
         <resource id=\"{id}\" type=\"title\" source=\"thegamesdb\" timestamp=\"1\">Old</resource>\n\
         <resource id=\"{id}\" type=\"developer\" source=\"a\" timestamp=\"5\">First</resource>\n\
         <resource id=\"{id}\" type=\"developer\" source=\"b\" timestamp=\"5\">Second</resource>\n"
    );
    let dir = platform(&db, None);
    let library = read(&Found { root: dir.path().join("snes"), ..Found::default() }).unwrap();
    let game = &library.unfiled[0];
    assert_eq!(game.fields[&Field::Title], "New");
    assert_eq!(game.fields[&Field::Developer], "Second", "the later of two at the same time");
    assert_eq!(game.path.file_name().unwrap(), "New", "without a quick id, the title names it");
}

#[test]
fn a_skyscraper_cache_edit_in_skyscraper_goes_before_the_priorities() {
    let id = "b".repeat(40);
    let db = format!(
        "<resource id=\"{id}\" type=\"title\" source=\"thegamesdb\" timestamp=\"1\">Listed</resource>\n\
         <resource id=\"{id}\" type=\"title\" source=\"user\" timestamp=\"1\">Own</resource>\n\
         <resource id=\"{id}\" type=\"publisher\" source=\"mobygames\" timestamp=\"9\">Newest</resource>\n\
         <resource id=\"{id}\" type=\"publisher\" source=\"thegamesdb\" timestamp=\"1\">Older</resource>\n"
    );
    let order = "<order type=\"title\"><source>thegamesdb</source></order>\
                 <order type=\"publisher\"><source>screenscraper</source></order>";
    let dir = platform(&db, Some(order));
    let library = read(&Found { root: dir.path().join("snes"), ..Found::default() }).unwrap();
    let game = &library.unfiled[0];
    assert_eq!(game.fields[&Field::Title], "Own");
    assert_eq!(game.provided[&Field::Title].by, "user");
    // No listed source has one, so the newest counts.
    assert_eq!(game.fields[&Field::Publisher], "Newest");
}

#[test]
fn a_skyscraper_cache_resource_without_its_parts_is_left_out() {
    let (old, odd) = ("c".repeat(40), "d".repeat(40));
    let db = format!(
        "<resource sha1=\"{old}\" type=\"title\" source=\"screenscraper\" timestamp=\"1\">Kept</resource>\n\
         <resource id=\"{odd}\" type=\"title\" timestamp=\"1\">No source</resource>\n\
         <resource id=\"{odd}\" source=\"a\" timestamp=\"1\">No type</resource>\n\
         <resource id=\"{odd}\" type=\"publisher\" source=\"a\">No time</resource>\n\
         <resource type=\"title\" source=\"a\" timestamp=\"1\">No id</resource>\n\
         <resource id=\"{odd}\" type=\"releasedate\" source=\"a\" timestamp=\"1\">soon</resource>\n"
    );
    let dir = platform(&db, None);
    let library = read(&Found { root: dir.path().join("snes"), ..Found::default() }).unwrap();
    let titles: Vec<(&str, &str)> = library
        .unfiled
        .iter()
        .map(|e| (e.fields[&Field::Title].as_str(), e.provided[&Field::Title].by.as_str()))
        .collect();
    // An old cache calls the id `sha1`, and a value without a source is `generic`.
    assert_eq!(titles, [("Kept", "screenscraper"), ("No source", "generic")]);
    assert!(!library.unfiled[1].fields.contains_key(&Field::ReleaseDate), "no date");
}

#[test]
fn a_skyscraper_cache_picture_outside_its_folder_is_left_out() {
    let id = "e".repeat(40);
    let dir = tempfile::tempdir().unwrap();
    fixtures::write(dir.path(), "outside.png", &fixtures::png(8, 8, [1, 2, 3]));
    let outside = dir.path().join("outside.png");
    let db = format!(
        "<resource id=\"{id}\" type=\"title\" source=\"a\" timestamp=\"1\">Orbit</resource>\n\
         <resource id=\"{id}\" type=\"cover\" source=\"a\" timestamp=\"1\">{}</resource>\n\
         <resource id=\"{id}\" type=\"screenshot\" source=\"a\" timestamp=\"1\">../outside.png</resource>\n\
         <resource id=\"{id}\" type=\"fanart\" source=\"a\" timestamp=\"1\">covers/../../outside.png</resource>\n",
        outside.display()
    );
    let text = format!("<resources>\n{db}</resources>\n");
    fixtures::write(dir.path(), "snes/db.xml", text.as_bytes());
    let library = read(&Found { root: dir.path().join("snes"), ..Found::default() }).unwrap();
    assert_eq!(library.unfiled.len(), 1);
    assert!(library.unfiled[0].media.is_empty(), "{:?}", library.unfiled[0].media);
}

#[test]
fn a_skyscraper_cache_value_is_read_only_as_far_as_it_is_clear() {
    let id = "f".repeat(40);
    let resource = |kind: &str, time: &str, value: &str| {
        format!(
            "<resource id=\"{id}\" type=\"{kind}\" source=\"a\" timestamp=\"{time}\">{value}</resource>\n"
        )
    };
    let db = [
        resource("title", "1", "AC/DC Rocks"),
        resource("developer", "soon", "Invented Works"),
        resource("releasedate", "1", "1994-3-1"),
    ]
    .concat();
    // Without `quickid.xml` the id may be the SHA-1 of a name.
    let dir = platform(&db, None);
    let library = read(&Found { root: dir.path().join("snes"), ..Found::default() }).unwrap();
    let game = &library.unfiled[0];
    assert_eq!(game.path.file_name().unwrap(), "AC-DC Rocks", "the whole title");
    assert_eq!(game.sha1, None);
    assert_eq!(
        game.provided[&Field::Developer],
        Provided { by: "a".into(), ..Provided::default() }
    );
    assert!(!game.fields.contains_key(&Field::ReleaseDate), "1994-3-1 could be March or January");
    for (raw, date) in [("1994", "1994"), ("1994-03", "1994-03"), ("19940301", "1994-03-01")] {
        assert_eq!(super::date(raw).as_deref(), Some(date));
    }
    assert_eq!(super::date("1994-031"), None);
}

#[test]
fn reading_a_skyscraper_cache_changes_no_file_in_it() {
    let (dir, _, _) = cache();
    let before = Snapshot::take(dir.path());
    open(&dir.path().join("cache"));
    open(&dir.path().join("cache/snes"));
    assert!(before.diff(&Snapshot::take(dir.path())).is_empty());
}

#[test]
fn skyscraper_cache_times_are_dates_in_utc() {
    assert_eq!(utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(utc(951_825_600_000), "2000-02-29T12:00:00Z");
    assert_eq!(utc(fixtures::FEBRUARY + 61_000), "2026-02-01T00:01:01Z");
}

#[test]
fn reading_a_skyscraper_cache_opens_no_connection() {
    // The reader and all it uses are in this crate, which links no library for the network.
    let manifest = include_str!("../../../Cargo.toml");
    let linked = manifest.split("[dependencies]").nth(1).unwrap().split("\n[").next().unwrap();
    for network in ["ureq", "rustls", "reqwest", "hyper", "curl", "socket"] {
        assert!(!linked.contains(network), "{network}");
    }
}
