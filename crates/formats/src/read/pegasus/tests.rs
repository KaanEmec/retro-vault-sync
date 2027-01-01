use crate::detect::{Found, detect};
use crate::model::{Field, MediaType, SourceEntry, SourceLibrary};
use fixtures::{Snapshot, tree};
use std::path::Path;
use tempfile::TempDir;

/// The fixture of the research card.
const OTTER: &str = "collection: Super Nintendo
shortname: snes
extensions: sfc, smc, zip
launch: retroarch -L snes9x_libretro \"{file.path}\"

game: Star Otter
file: Star Otter (USA).sfc
sort-by: Star Otter 01
developer: Example Works
genre: Platform
genre: Action
genre: Puzzle, Action
players: 1-2
release: 1994-6
rating: 86%
summary: An otter goes to space.
description:
  First paragraph.
  .
  Second paragraph.

  Lost paragraph.
assets.boxFront: media/Star Otter (USA)/boxFront.png
assets.video: media/Star Otter (USA)/video.mp4
x-vault-id: 01JABCDEF
x-shelf:
  left
  top

game: Lamp: Quest
file: sub/Lamp Quest.zip
";

fn library(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, text)| (*p, text.as_bytes())).collect();
    tree(dir.path(), &files);
    dir
}

/// Reads a folder, and checks that nothing in it changed.
fn read(folder: &Path) -> SourceLibrary {
    let found: Found = detect(folder).remove(0);
    assert_eq!(found.product, "pegasus");
    let before = Snapshot::take(folder);
    let library = super::read(&found).unwrap();
    assert!(before.diff(&Snapshot::take(folder)).is_empty());
    library
}

fn entry<'a>(library: &'a SourceLibrary, key: &str) -> &'a SourceEntry {
    let all: Vec<&str> = library.entries.iter().map(|entry| entry.key.as_str()).collect();
    library.entries.iter().find(|e| e.key == key).unwrap_or_else(|| panic!("no {key} in {all:?}"))
}

fn field(entry: &SourceEntry, field: Field) -> &str {
    entry.fields.get(&field).map_or("", String::as_str)
}

fn keys(library: &SourceLibrary) -> Vec<&str> {
    library.entries.iter().map(|entry| entry.key.as_str()).collect()
}

fn media(entry: &SourceEntry) -> Vec<(MediaType, String)> {
    let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_string();
    entry.media.iter().map(|media| (media.kind, name(&media.path))).collect()
}

fn notes<'a>(library: &'a SourceLibrary, code: &str) -> Vec<&'a str> {
    library.notes.iter().filter(|n| n.code == code).map(|n| n.text.as_str()).collect()
}

fn systems(library: &SourceLibrary) -> Vec<(&str, Option<&str>)> {
    library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect()
}

#[test]
fn the_pegasus_library_of_the_research_card() {
    let dir = library(&[
        ("roms/snes/metadata.pegasus.txt", OTTER),
        ("roms/snes/Star Otter (USA).sfc", "1"),
        ("roms/snes/sub/Lamp Quest.zip", "2"),
        ("roms/snes/Loose Game.sfc", "3"),
        ("roms/snes/media/Star Otter (USA)/boxFront.png", "p"),
        ("roms/snes/media/Star Otter (USA)/video.mp4", "v"),
        ("roms/snes/media/sub/Lamp Quest/screenshot1.png", "p"),
        ("roms/snes/media/sub/Lamp Quest/screenshot2.PNG", "p"),
    ]);
    let library = read(&dir.path().join("roms"));
    assert_eq!(systems(&library), [("snes", Some("snes"))]);
    // The engine finds the loose game itself, as in every folder of games.
    assert_eq!(keys(&library), ["snes/Star Otter (USA).sfc", "snes/sub/Lamp Quest.zip"]);

    let otter = entry(&library, "snes/Star Otter (USA).sfc");
    for (name, value) in [
        (Field::Title, "Star Otter"),
        (Field::SortTitle, "Star Otter 01"),
        (Field::Developer, "Example Works"),
        (Field::Genre, "Platform; Action; Puzzle, Action"),
        (Field::Players, "1-2"),
        (Field::ReleaseDate, "1994-06"),
        (Field::Rating, "0.86"),
        (Field::Description, "First paragraph.\n\nSecond paragraph."),
    ] {
        assert_eq!(field(otter, name), value, "{name}");
    }
    assert_eq!(otter.raw[&Field::Rating], "86%");
    assert_eq!(otter.raw[&Field::ReleaseDate], "1994-6");
    let extra: Vec<_> = otter.extra.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(
        extra,
        [
            ("summary", "An otter goes to space."),
            ("x-vault-id", "01JABCDEF"),
            ("x-shelf", "left; top"),
        ]
    );
    assert_eq!(
        media(otter),
        [(MediaType::Cover, "boxFront.png".into()), (MediaType::Video, "video.mp4".into())]
    );

    let lamp = entry(&library, "snes/sub/Lamp Quest.zip");
    assert_eq!(field(lamp, Field::Title), "Lamp: Quest");
    assert_eq!(media(lamp), [(MediaType::Screenshot, "screenshot1.png".into())]);

    assert_eq!(notes(&library, "media-in-capitals").len(), 1);
    let genres = notes(&library, "genre-with-comma");
    assert!(genres.len() == 1 && genres[0].starts_with("\"Puzzle, Action\""), "{genres:?}");
    let skipped = notes(&library, "skipped-lines");
    assert!(skipped.len() == 1 && skipped[0].contains("line 22"), "{skipped:?}");
    assert!(skipped[0].ends_with(": Lost paragraph."), "{skipped:?}");
    let lines = notes(&library, "collection-lines");
    assert!(lines.len() == 1 && lines[0].ends_with("Super Nintendo: launch."), "{lines:?}");
}

#[test]
fn a_description_of_pegasus_falls_back_to_the_summary_and_odd_values_stay_as_text() {
    let dir = library(&[
        (
            "snes/metadata.txt",
            "collection: SNES\ngame: Orbit\nfile: Orbit.sfc\nsummary: Short.\nrating: 4/5\n\
             launch: run\n  this\ntag: a\ntag: b\n",
        ),
        ("snes/Orbit.sfc", "1"),
    ]);
    let library = read(dir.path());
    let orbit = entry(&library, "snes/Orbit.sfc");
    assert_eq!(field(orbit, Field::Description), "Short.");
    assert!(!orbit.fields.contains_key(&Field::Rating));
    let extra: Vec<_> = orbit.extra.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(extra, [("rating", "4/5"), ("launch", "run this"), ("tag", "a"), ("tag", "b")]);
}

#[test]
fn pegasus_finds_artwork_by_file_name_and_title_also_for_games_without_an_entry() {
    let dir = library(&[
        (
            "snes/metadata.pegasus.txt",
            "game: Orbit\nfile: a/Orbit (USA).sfc\nassets.logo: art/o.gif\nassets.poster: \
             https://example.org/p.png\nassets.tile: gone.png\nx-manual: o.pdf\nx-box3d: b.png\n",
        ),
        ("snes/a/Orbit (USA).sfc", "1"),
        ("snes/a/Loose.sfc", "2"),
        ("snes/art/o.gif", "p"),
        ("snes/o.pdf", "p"),
        ("snes/b.png", "p"),
        ("snes/media/a/Orbit (USA)/screenshot.png", "p"),
        ("snes/.media/a/Orbit/wheel.png", "p"),
        ("snes/media/Orbit/background.jpg", "p"),
        ("snes/media/a/Loose/boxFront.png", "p"),
        ("snes/media/a/Nobody/boxFront.png", "p"),
    ]);
    let library = read(dir.path());
    assert_eq!(keys(&library), ["snes/a/Loose.sfc", "snes/a/Orbit (USA).sfc"]);
    let loose = entry(&library, "snes/a/Loose.sfc");
    assert_eq!((media(loose).len(), loose.fields.len()), (1, 0));
    let orbit = entry(&library, "snes/a/Orbit (USA).sfc");
    let expected = [
        (MediaType::Logo, "o.gif"),
        (MediaType::Manual, "o.pdf"),
        (MediaType::Box3d, "b.png"),
        (MediaType::Screenshot, "screenshot.png"),
        (MediaType::Logo, "wheel.png"),
        (MediaType::Fanart, "background.jpg"),
    ];
    assert_eq!(media(orbit), expected.map(|(kind, name)| (kind, name.to_string())));
    assert_eq!(orbit.extra, [("assets.poster".into(), "https://example.org/p.png".into())]);
    assert_eq!(notes(&library, "media-without-file").len(), 2);
}

#[test]
fn a_pegasus_game_with_several_files_and_one_without_any() {
    let dir = library(&[
        (
            "snes/metadata.pegasus.txt",
            "game: Orbit\nfiles:\n  Orbit 1.sfc\n  ./Orbit 2.sfc\n\n\
             game: Gone\nfile: Gone.sfc\nrating: 50%\n\n\
             game: Again\nfile: Orbit 1.sfc\n\n\
             game: Shop\nfile: steam:123\n\n\
             game: Else\nfile: ../Else.sfc\n",
        ),
        ("snes/Orbit 1.sfc", "1"),
        ("snes/Orbit 2.sfc", "2"),
        ("Else.sfc", "3"),
    ]);
    let library = read(&dir.path().join("snes"));
    assert_eq!(keys(&library), ["snes/Orbit 1.sfc", "snes/Orbit 2.sfc"]);
    assert!(library.entries.iter().all(|entry| field(entry, Field::Title) == "Orbit"));
    let unfiled: Vec<&str> = library.unfiled.iter().map(|entry| entry.key.as_str()).collect();
    assert_eq!(unfiled, ["snes/Gone.sfc"]);
    assert_eq!(field(&library.unfiled[0], Field::Rating), "0.5");
    assert_eq!(notes(&library, "several-files").len(), 1);
    assert_eq!(notes(&library, "entry-twice").len(), 1);
    // The file of Else is outside the chosen folder.
    let missing = notes(&library, "entry-without-file");
    assert!(
        missing.len() == 3 && missing.iter().any(|text| text.contains("../Else.sfc")),
        "{missing:?}"
    );
    // In the library, but not in this console.
    let library = read(dir.path());
    assert_eq!(notes(&library, "entry-outside").len(), 1);
}

/// Windows and most cards don't tell capitals apart, and a key is the name on the disk.
#[test]
fn a_pegasus_entry_in_other_capitals_keeps_its_details_and_artwork() {
    let list = "game: Tide\nfile: SUB/tide.SFC\nrating: 50%\nassets.logo: ART/Logo.png\n";
    let dir = library(&[
        ("snes/metadata.pegasus.txt", list),
        ("snes/sub/Tide.sfc", "1"),
        ("snes/art/logo.png", "p"),
        ("snes/media/sub/Tide/boxFront.png", "p"),
    ]);
    let library = read(dir.path());
    assert_eq!(keys(&library), ["snes/sub/Tide.sfc"]);
    let tide = entry(&library, "snes/sub/Tide.sfc");
    assert_eq!(tide.path, dir.path().join("snes/sub/Tide.sfc"));
    assert_eq!(field(tide, Field::Rating), "0.5");
    let expected = [(MediaType::Logo, "logo.png"), (MediaType::Cover, "boxFront.png")];
    assert_eq!(media(tide), expected.map(|(kind, name)| (kind, name.to_string())));
}

#[test]
fn the_exact_name_wins_where_the_disk_tells_capitals_apart() {
    let list = "game: Low\nfile: tide.sfc\n\ngame: High\nfile: Tide.sfc\n";
    let dir = library(&[
        ("snes/metadata.pegasus.txt", list),
        ("snes/Tide.sfc", "1"),
        ("snes/tide.sfc", "2"),
    ]);
    let library = read(dir.path());
    if std::fs::read_dir(dir.path().join("snes")).unwrap().count() == 2 {
        // One file here, which the first entry has.
        assert_eq!((keys(&library).len(), notes(&library, "entry-twice").len()), (1, 1));
        return;
    }
    assert_eq!(field(entry(&library, "snes/tide.sfc"), Field::Title), "Low");
    assert_eq!(field(entry(&library, "snes/Tide.sfc"), Field::Title), "High");
}

#[test]
fn a_portable_pegasus_names_its_favourites_as_seen_from_its_settings() {
    let dir = library(&[
        ("p/config/game_dirs.txt", "\u{feff}../roms/snes\n"),
        ("p/config/favorites.txt", "# x\n../roms/snes/Orbit.sfc\n../../secret/Other.sfc\n"),
        ("p/roms/snes/metadata.pegasus.txt", "game: Orbit\nfile: Orbit.sfc\n"),
        ("p/roms/snes/Orbit.sfc", "1"),
        ("secret/Other.sfc", "2"),
    ]);
    let library = read(&dir.path().join("p"));
    assert_eq!(keys(&library), ["snes/Orbit.sfc"]);
    assert_eq!(field(entry(&library, "snes/Orbit.sfc"), Field::Favorite), "true");
    assert_eq!(notes(&library, "folder-missing"), [""; 0]);
    let outside = notes(&library, "favourite-without-file");
    assert!(outside.len() == 1 && outside[0].contains("secret"), "{outside:?}");
}

/// Its games lie beside its folder, which is the chosen one.
#[test]
fn a_portable_pegasus_leads_to_games_outside_its_folder() {
    let dir = library(&[
        ("Pegasus/config/game_dirs.txt", "../../Games/snes\n../../Games/gone\n"),
        ("Pegasus/config/favorites.txt", "../../Games/snes/Tide.sfc\n"),
        ("Games/snes/metadata.pegasus.txt", "game: Tide\nfile: Tide.sfc\n"),
        ("Games/snes/Tide.sfc", "1"),
    ]);
    let library = read(&dir.path().join("Pegasus"));
    assert_eq!(keys(&library), ["snes/Tide.sfc"]);
    let tide = entry(&library, "snes/Tide.sfc");
    assert_eq!(tide.path, dir.path().join("Games/snes/Tide.sfc"));
    assert_eq!(field(tide, Field::Favorite), "true");
    let missing = notes(&library, "folder-missing");
    assert!(missing.len() == 1 && missing[0].contains("Games/gone"), "{missing:?}");
}

/// Where a whole path starts on its device isn't known, so it is only a guess.
#[test]
fn a_whole_path_takes_no_game_from_the_entry_that_leads_to_it() {
    let list = "game: Old drive\nfile: E:/Backup/snes/Tide.sfc\nrating: 10%\n\n\
                game: Tide\nfile: Tide.sfc\nrating: 50%\n\n\
                game: Hack\nfile: /storage/1A2B/roms/snes/hacks/snes/Orbit.sfc\n\n\
                game: Orbit\nfile: /storage/1A2B/roms/snes/Orbit.sfc\n";
    let dir = library(&[
        ("roms/snes/metadata.pegasus.txt", list),
        ("roms/snes/Tide.sfc", "1"),
        ("roms/snes/Orbit.sfc", "2"),
        ("roms/snes/hacks/snes/Orbit.sfc", "3"),
    ]);
    let library = read(dir.path());
    let titles = ["snes/Tide.sfc", "snes/hacks/snes/Orbit.sfc", "snes/Orbit.sfc"]
        .map(|key| field(entry(&library, key), Field::Title));
    assert_eq!(titles, ["Tide", "Hack", "Orbit"]);
    assert_eq!(field(entry(&library, "snes/Tide.sfc"), Field::Rating), "0.5");
    let twice = notes(&library, "entry-twice");
    assert!(twice.len() == 1 && twice[0].starts_with("Old drive"), "{twice:?}");
}

/// The other one is there on this computer, but nobody chose its folder.
#[test]
fn a_backup_on_this_computer_takes_no_game_either() {
    let backup = library(&[("snes/Tide.sfc", "old")]);
    let old = backup.path().join("snes/Tide.sfc");
    let list = format!(
        "game: Backup\nfile: {}\n\ngame: Tide\nfile: Tide.sfc\n\n\
         game: Orbit\nfile: /storage/1/roms//./snes/Orbit.sfc\n",
        old.display()
    );
    let dir = library(&[
        ("roms/snes/metadata.pegasus.txt", &list),
        ("roms/snes/Tide.sfc", "1"),
        ("roms/snes/Orbit.sfc", "2"),
    ]);
    let library = read(dir.path());
    assert_eq!(keys(&library), ["snes/Orbit.sfc", "snes/Tide.sfc"]);
    let tide = entry(&library, "snes/Tide.sfc");
    assert_eq!(field(tide, Field::Title), "Tide");
    assert_eq!(tide.path, dir.path().join("roms/snes/Tide.sfc"));
    let twice = notes(&library, "entry-twice");
    assert!(twice.len() == 1 && twice[0].starts_with("Backup"), "{twice:?}");
}

/// Pegasus takes the name from the list, so this is what it shows.
#[test]
fn artwork_below_the_name_in_the_list_belongs_to_the_game() {
    let dir = library(&[
        ("snes/metadata.pegasus.txt", "game: Waves\nfile: SUB/TIDE.sfc\n"),
        ("snes/sub/Tide.sfc", "1"),
        ("snes/media/SUB/TIDE/boxFront.png", "p"),
        ("snes/media/sub/Orbit/boxFront.png", "p"),
    ]);
    let library = read(dir.path());
    let expected = [(MediaType::Cover, "boxFront.png".to_string())];
    assert_eq!(media(entry(&library, "snes/sub/Tide.sfc")), expected);
}

#[test]
fn pegasus_lines_above_the_first_collection_get_a_note() {
    let dir = library(&[
        (
            "snes/metadata.pegasus.txt",
            "launch: lost\nx-theme: mine\ngame: Orbit\nfile: Orbit.sfc\n",
        ),
        ("snes/Orbit.sfc", "1"),
    ]);
    let library = read(dir.path());
    let skipped = notes(&library, "skipped-lines");
    assert!(skipped.len() == 1 && skipped[0].ends_with(": launch, x-theme."), "{skipped:?}");
}

#[test]
fn a_collection_that_is_no_console_becomes_a_list() {
    let dir = library(&[
        (
            "snes/metadata.pegasus.txt",
            "collection: Super Nintendo\n\ngame: Orbit\nfile: Orbit.sfc\n\n\
             collection: Rainy Days\nfiles: Drift.sfc\n\ngame: Tide\nfile: Tide.sfc\n",
        ),
        ("snes/Orbit.sfc", "1"),
        ("snes/Tide.sfc", "2"),
        ("snes/Drift.sfc", "3"),
    ]);
    let library = read(dir.path());
    let lists: Vec<_> = library.collections.iter().map(|c| (&*c.name, c.entries.clone())).collect();
    assert_eq!(
        lists,
        [("Rainy Days", vec!["snes/Drift.sfc".to_string(), "snes/Tide.sfc".to_string()])]
    );
}

#[test]
fn one_pegasus_file_above_several_consoles_names_each_of_them() {
    let dir = library(&[
        (
            "roms/metadata.pegasus.txt",
            "collection: Super Nintendo\n\ngame: Orbit\nfile: old/Orbit.zip\n\n\
             collection: Mega Drive\nshortname: genesis\n\ngame: Tide\nfile: more/Tide.zip\n",
        ),
        ("roms/old/Orbit.zip", "1"),
        ("roms/more/Tide.zip", "2"),
        ("roms/gba/Loose.gba", "3"),
        ("roms/media/old/Orbit/boxFront.png", "p"),
    ]);
    let library = read(&dir.path().join("roms"));
    assert_eq!(
        systems(&library),
        [("gba", Some("gba")), ("more", Some("megadrive")), ("old", Some("snes"))]
    );
    assert_eq!(keys(&library), ["more/Tide.zip", "old/Orbit.zip"]);
    assert_eq!(media(entry(&library, "old/Orbit.zip")).len(), 1);
}

#[test]
fn a_folder_with_a_name_of_its_own_takes_the_console_of_its_collection() {
    let dir = library(&[
        (
            "Shelf/metadata.pegasus.txt",
            "collection: Super Nintendo\ndirectory: ../Box\ngame: Orbit\nfile: Orbit.zip\n\n\
             game: Tide\nfile: ../Box/Tide.zip\n",
        ),
        ("Shelf/Orbit.zip", "1"),
        ("Box/Tide.zip", "2"),
        ("Box/media/Tide/boxFront.png", "p"),
        // A console without a metadata file.
        ("gba/Loose.gba", "3"),
    ]);
    let library = read(dir.path());
    let expected = [("Shelf", Some("snes")), ("Box", Some("snes")), ("gba", Some("gba"))];
    assert_eq!(systems(&library), expected);
    assert_eq!(keys(&library), ["Box/Tide.zip", "Shelf/Orbit.zip"]);
    assert_eq!(media(entry(&library, "Box/Tide.zip")).len(), 1);
}

#[test]
fn the_settings_of_pegasus_lead_to_its_folders_and_favourites() {
    let dir = library(&[
        (
            "home/.config/pegasus-frontend/game_dirs.txt",
            "# mine\n/home/ada/Games/snes\n/home/ada/Games/gba/\n/mnt/gone\n",
        ),
        (
            "home/.config/pegasus-frontend/favorites.txt",
            "# Favorites\n/home/ada/Games/snes/Orbit.sfc\n/home/ada/Games/gba/Loose.gba\n/x.gba\n",
        ),
        ("home/.config/pegasus-frontend/stats.db", "db"),
        ("home/Games/snes/metadata.pegasus.txt", "game: Orbit\nfile: Orbit.sfc\n"),
        ("home/Games/snes/Orbit.sfc", "1"),
        ("home/Games/gba/Loose.gba", "2"),
        ("home/Games/nes/Other.nes", "3"),
    ]);
    let library = read(&dir.path().join("home"));
    assert_eq!(systems(&library), [("snes", Some("snes")), ("gba", Some("gba"))]);
    assert_eq!(keys(&library), ["gba/Loose.gba", "snes/Orbit.sfc"]);
    assert!(library.entries.iter().all(|entry| field(entry, Field::Favorite) == "true"));
    assert_eq!(notes(&library, "folder-missing").len(), 1);
    assert_eq!(notes(&library, "favourite-without-file").len(), 1);
    assert_eq!(notes(&library, "play-times-not-read").len(), 1);
}

#[test]
fn files_of_duolauncher_are_read_as_those_of_pegasus() {
    let text = "game: Orbit\nfile: Orbit.sfc\nname.fr: Orbite\ntitleid: 12\n";
    let dir = library(&[("DuoLauncher/snes/metadata.txt", text)]);
    let library = read(&dir.path().join("DuoLauncher"));
    assert_eq!(systems(&library), [("snes", Some("snes"))]);
    assert_eq!(field(&library.unfiled[0], Field::Title), "Orbit");
    let extra = [("name.fr".into(), "Orbite".into()), ("titleid".into(), "12".into())];
    assert_eq!(library.unfiled[0].extra, extra);
}

/// Batocera and others have their own lists, and EmuDeck only puts a template into each folder.
#[test]
fn a_metadata_txt_alone_does_not_hide_another_launcher() {
    let game = "game: Orbit\nfile: Orbit.gba\n";
    for files in [
        [("gba/metadata.txt", "collection: GBA\nlaunch: x\n"), ("gba/Orbit.gba", "1")],
        [("gba/metadata.txt", game), ("gba/gamelist.xml", "<gameList></gameList>")],
    ] {
        let dir = library(&files);
        assert_ne!(detect(dir.path())[0].product, "pegasus", "{files:?}");
    }
}

/// Asking about a folder on a server that isn't there takes 20 seconds.
#[test]
fn no_server_that_only_the_settings_name_is_contacted() {
    let dir = library(&[
        ("Pegasus/config/game_dirs.txt", "//192.0.2.8/games/snes\n../../Games/snes\n"),
        ("Games/snes/metadata.pegasus.txt", "game: Tide\nfile: Tide.sfc\n"),
        ("Games/snes/Tide.sfc", "1"),
    ]);
    let start = std::time::Instant::now();
    let library = read(&dir.path().join("Pegasus"));
    assert_eq!(keys(&library), ["snes/Tide.sfc"]);
    let left = notes(&library, "folder-missing");
    // Only Windows takes the name for a server. Elsewhere it is a folder that isn't there.
    let why = if cfg!(windows) { "on a server" } else { "isn't on this computer" };
    assert!(left.len() == 1 && left[0].contains(why), "{left:?}");
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}
