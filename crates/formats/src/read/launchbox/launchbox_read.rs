use crate::detect::{Found, detect};
use crate::model::{Field, MediaType, SourceLibrary};
use crate::read::{ReadError, read};
use fixtures::{Snapshot, png};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const GAME: &str = "22222222-2222-4222-8222-222222222222";

/// The fixture of the research card: LaunchBox in `D:\LaunchBox`, the games in `D:\Roms\psx`.
const PLAYSTATION: &str = r#"<?xml version="1.0" standalone="yes"?>
<LaunchBox>
  <Game>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <Emulator>11111111-1111-4111-8111-111111111111</Emulator>
    <ID>22222222-2222-4222-8222-222222222222</ID>
    <Platform>Sony Playstation</Platform>
    <ReleaseDate>1998-03-05T00:00:00-05:00</ReleaseDate>
    <StarRatingFloat>4.5</StarRatingFloat>
    <StarRating>4</StarRating>
    <Title>Vampire's Voyage: Dawn</Title>
    <Version>(USA) (Disc 1)</Version>
    <Region>North America</Region>
    <Genre>Role-Playing; Adventure</Genre>
    <PlayTime>3600</PlayTime>
  </Game>
  <AdditionalApplication>
    <Id>33333333-3333-4333-8333-333333333331</Id>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <Name>Play (USA) (Disc 1) Version...</Name>
    <UseEmulator>true</UseEmulator>
    <Disc>1</Disc>
    <Priority>1</Priority>
  </AdditionalApplication>
  <AdditionalApplication>
    <Id>33333333-3333-4333-8333-333333333332</Id>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 2).cue</ApplicationPath>
    <Name>Play (USA) (Disc 2) Version...</Name>
    <UseEmulator>true</UseEmulator>
    <Disc>2</Disc>
    <Priority>2</Priority>
  </AdditionalApplication>
</LaunchBox>"#;

const PLATFORMS: &str = r#"<?xml version="1.0" standalone="yes"?>
<LaunchBox>
  <Platform>
    <Name>Sony Playstation</Name>
  </Platform>
</LaunchBox>"#;

/// The card's library below a folder that stands for drive D.
pub fn card() -> TempDir {
    let drive = tempfile::tempdir().unwrap();
    let cover = png(4, 4, [1, 2, 3]);
    let files: &[(&str, &[u8])] = &[
        ("LaunchBox/Data/Platforms.xml", PLATFORMS.as_bytes()),
        ("LaunchBox/Data/Platforms/Sony Playstation.xml", PLAYSTATION.as_bytes()),
        (
            "Roms/psx/Vampire's Voyage (USA) (Disc 1).cue",
            b"FILE \"Vampire's Voyage (USA) (Disc 1).bin\" BINARY\n",
        ),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 1).bin", b"one"),
        (
            "Roms/psx/Vampire's Voyage (USA) (Disc 2).cue",
            b"FILE \"Vampire's Voyage (USA) (Disc 2).bin\" BINARY\n",
        ),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 2).bin", b"two"),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/North America/Vampire_s Voyage_ Dawn-01.jpg",
            &cover,
        ),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/Vampire's Voyage (USA) (Disc 1).png",
            &cover,
        ),
        ("LaunchBox/Videos/Sony Playstation/Vampire_s Voyage_ Dawn-01.mp4", b"video"),
    ];
    fixtures::tree(drive.path(), files);
    drive
}

fn found(root: &Path) -> Found {
    let found = detect(root).remove(0);
    assert_eq!((found.product.as_str(), found.can_read), ("launchbox", true));
    found
}

fn read_at(root: &Path) -> SourceLibrary {
    read(&found(root)).unwrap()
}

fn name(path: &Path, root: &Path) -> String {
    path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")
}

#[test]
fn the_card_s_fixture_gives_exactly_the_expected_record() {
    let drive = card();
    let root = drive.path().join("LaunchBox");
    let library = read_at(&root);
    assert!(library.notes.is_empty(), "{:?}", library.notes);
    let [system] = &library.systems[..] else { panic!("{:?}", library.systems) };
    assert_eq!(system.system.as_deref(), Some("psx"));
    assert_eq!(
        (system.folder.as_str(), &system.path),
        ("Sony Playstation", &drive.path().join("Roms/psx"))
    );

    // One game: its first disc leads, and the second disc is a menu item of the same game.
    let entries = &library.entries;
    let keys: Vec<&str> = entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "Sony Playstation/Vampire's Voyage (USA) (Disc 1).cue",
            "Sony Playstation/Vampire's Voyage (USA) (Disc 2).cue"
        ]
    );
    // Only the title, for a disc that can't be joined.
    assert_eq!(entries[1].fields.keys().collect::<Vec<_>>(), [&Field::Title]);
    assert!(entries[1].media.is_empty());
    let game = &entries[0];
    let field = |field| game.fields.get(&field).map(String::as_str);
    assert_eq!(field(Field::Title), Some("Vampire's Voyage: Dawn"));
    assert_eq!(field(Field::ReleaseDate), Some("1998-03-05"));
    assert_eq!(field(Field::Rating), Some("0.9"));
    assert_eq!(game.raw.get(&Field::Rating).map(String::as_str), Some("4.5"));
    assert_eq!(field(Field::PlayTime), Some("3600"));
    assert_eq!(field(Field::Genre), Some("Role-Playing; Adventure"));
    assert_eq!(field(Field::Region), Some("USA"));
    assert_eq!(field(Field::Emulator), None, "the only emulator of the platform is no choice");
    assert!(game.extra.contains(&("ID".into(), GAME.into())));
    assert!(game.extra.contains(&("Version".into(), "(USA) (Disc 1)".into())));

    let media: Vec<(MediaType, Option<&str>, String)> = game
        .media
        .iter()
        .map(|m| {
            (m.kind, m.region.as_deref(), m.path.file_name().unwrap().to_string_lossy().into())
        })
        .collect();
    assert_eq!(
        media,
        [
            (MediaType::Cover, Some("USA"), "Vampire_s Voyage_ Dawn-01.jpg".into()),
            (MediaType::Video, None, "Vampire_s Voyage_ Dawn-01.mp4".into()),
            (MediaType::Cover, None, "Vampire's Voyage (USA) (Disc 1).png".into()),
        ]
    );
}

#[test]
fn reading_leaves_the_source_as_it_was() {
    let drive = card();
    let before = Snapshot::take(drive.path());
    read_at(&drive.path().join("LaunchBox"));
    assert!(before.diff(&Snapshot::take(drive.path())).is_empty());
}

#[test]
fn the_games_database_and_backups_bring_no_games() {
    let drive = card();
    let root = drive.path().join("LaunchBox");
    let database = "<LaunchBox><Game><Name>Orbit</Name><DatabaseID>7</DatabaseID>\
                    <Platform>Sony Playstation</Platform></Game></LaunchBox>";
    fixtures::write(&root, "Metadata/Metadata.xml", database.as_bytes());
    fixtures::write(&root, "Data/Platforms/Copied database.xml", database.as_bytes());
    fixtures::write(&root, "Backups/LaunchBox-Automatic-2026-12-31.7z", b"7z");
    let library = read_at(&root);
    assert_eq!(library.entries.len(), 2);
    let codes: Vec<&str> = library.notes.iter().map(|n| n.code.as_str()).collect();
    assert_eq!(codes, ["not-a-library"]);
    assert!(library.systems.iter().all(|system| !root.starts_with(&system.path)));
}

const ON_OTHER_DRIVES: &str = r#"<LaunchBox>
  <Game><ID>a1</ID><Title>Orbit</Title><Platform>My SNES</Platform>
    <ApplicationPath>E:\Games\snes\Orbit.sfc</ApplicationPath></Game>
  <Game><ID>a2</ID><Title>Tide</Title><Platform>My SNES</Platform>
    <ApplicationPath>e:/Games/snes/Tide.sfc</ApplicationPath></Game>
  <Game><ID>a3</ID><Title>Comet</Title><Platform>My SNES</Platform>
    <ApplicationPath>\\nas\retro\snes\Comet.sfc</ApplicationPath></Game>
</LaunchBox>"#;

type Question = (&'static str, String, Option<PathBuf>, Option<usize>);

fn asked(found: &Found) -> Option<Question> {
    match read(found) {
        Err(ReadError::FolderMissing { holds, configured, suggestion, games, .. }) => {
            Some((holds, configured, suggestion, games))
        }
        Ok(_) => None,
        Err(other) => panic!("{other}"),
    }
}

#[test]
fn a_drive_that_isn_t_here_is_asked_for_once() {
    let drive = tempfile::tempdir().unwrap();
    let root = drive.path().join("LaunchBox");
    let platforms = "<LaunchBox><Platform><Name>My SNES</Name>\
                     <ScrapeAs>Super Nintendo Entertainment System</ScrapeAs></Platform></LaunchBox>";
    fixtures::write(&root, "Data/Platforms.xml", platforms.as_bytes());
    fixtures::write(&root, "Data/Platforms/My SNES.xml", ON_OTHER_DRIVES.as_bytes());
    // The drive was copied beside the LaunchBox folder.
    fixtures::write(drive.path(), "Games/snes/Orbit.sfc", b"orbit");
    fixtures::write(drive.path(), "Games/snes/Tide.sfc", b"tide");
    let nas = drive.path().join("nas");
    fixtures::write(&nas, "snes/Comet.sfc", b"comet");

    let mut found = found(&root);
    // Both ways of writing E: are one question.
    let here = Some(drive.path().to_path_buf());
    assert_eq!(asked(&found), Some(("games", "E:\\".into(), here, Some(2))));
    found.moved.insert("E:\\".into(), drive.path().to_path_buf());
    assert_eq!(asked(&found), Some(("games", "\\\\nas\\retro".into(), None, Some(1))));
    found.moved.insert("\\\\NAS\\retro".into(), nas.clone());
    let library = read(&found).unwrap();
    assert!(library.notes.is_empty(), "{:?}", library.notes);
    let systems: Vec<(&str, Option<&str>)> =
        library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect();
    assert_eq!(systems, [("My SNES", Some("snes"))]);
    let keys: Vec<&str> = library.entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(
        keys,
        ["Games/snes/Orbit.sfc", "Games/snes/Tide.sfc", "nas/snes/Comet.sfc"]
            .map(|file| format!("My SNES/{file}"))
    );

    // A drive that the person leaves out leaves its games out, with a note.
    found.moved.insert("\\\\NAS\\retro".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!(library.entries.len(), 2);
    assert_eq!(library.notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(), ["left-out"]);
}

const EVERYTHING: &str = r#"<LaunchBox>
  <Game>
    <ID>b1</ID><Title>Orbit</Title><Platform>Arcade</Platform>
    <ApplicationPath>Games\Arcade\orbit.zip</ApplicationPath>
    <Emulator>e2</Emulator><Favorite>true</Favorite><Hide>false</Hide><MaxPlayers>2</MaxPlayers>
    <LastPlayedDate>2024-06-09T16:45:10.9482935-04:00</LastPlayedDate>
    <ManualPath>Manuals\Own\Orbit guide.pdf</ManualPath>
    <MissingVideo>true</MissingVideo><SomethingNew>kept</SomethingNew>
  </Game>
  <AlternateName><GameID>b1</GameID><Name>Orbit Deluxe</Name><Region>Japan</Region></AlternateName>
  <AlternateName><GameID>b1</GameID><Name>Orbita</Name></AlternateName>
  <CustomField><GameID>b1</GameID><Name>Cabinet</Name><Value>Upright</Value></CustomField>
  <AdditionalApplication><Id>c1</Id><GameID>b1</GameID><UseEmulator>true</UseEmulator>
    <ApplicationPath>Games\Arcade\orbitj.zip</ApplicationPath><Region>Japan</Region></AdditionalApplication>
  <AdditionalApplication><Id>c2</Id><GameID>b1</GameID><AutoRunBefore>true</AutoRunBefore>
    <ApplicationPath>Games\Arcade\tool.exe</ApplicationPath></AdditionalApplication>
  <AdditionalApplication><Id>c3</Id><GameID>b1</GameID><Section>Document</Section>
    <ApplicationPath>Games\Arcade\Orbit sheet.pdf</ApplicationPath></AdditionalApplication>
  <AdditionalApplication><Id>c4</Id><GameID>b1</GameID><Section>Link</Section>
    <ApplicationPath>https://example.com/orbit</ApplicationPath></AdditionalApplication>
  <GameControllerSupport><ControllerId>pad</ControllerId><GameId>b1</GameId><SupportLevel>2</SupportLevel></GameControllerSupport>
  <Game><ID>b2</ID><Title>Shop</Title><Platform>Arcade</Platform>
    <ApplicationPath>steam://rungameid/1</ApplicationPath></Game>
  <Game><ID>b3</ID><Title>Gone</Title><Platform>Arcade</Platform>
    <ApplicationPath>Games\Arcade\gone.zip</ApplicationPath></Game>
</LaunchBox>"#;

const EMULATORS: &str = r#"<LaunchBox>
  <Emulator><ID>e1</ID><Title>MAME</Title><ApplicationPath>Emulators\MAME\mame.exe</ApplicationPath></Emulator>
  <Emulator><ID>e2</ID><Title>RetroArch</Title><ApplicationPath>Emulators\RetroArch\retroarch.exe</ApplicationPath></Emulator>
  <EmulatorPlatform><Emulator>e1</Emulator><Platform>Arcade</Platform><Default>true</Default></EmulatorPlatform>
  <EmulatorPlatform><Emulator>e2</Emulator><Platform>Arcade</Platform><Default>false</Default>
    <CommandLine>-L "cores\fbneo_libretro.dll"</CommandLine></EmulatorPlatform>
</LaunchBox>"#;

const PLAYLISTS: [(&str, &str); 2] = [
    (
        "Data/Playlists/Best.xml",
        "<LaunchBox><Playlist><PlaylistId>p1</PlaylistId><Name>Best</Name></Playlist>\
         <PlaylistGame><GameId>a9</GameId><GameTitle>Lost one</GameTitle><ManualOrder>0</ManualOrder></PlaylistGame>\
         <PlaylistGame><GameId>B1</GameId><GameTitle>Orbit</GameTitle><ManualOrder>1</ManualOrder></PlaylistGame>\
         <PlaylistGame><GameId>22222222-2222-4222-8222-222222222222</GameId><ManualOrder>-1</ManualOrder></PlaylistGame>\
         </LaunchBox>",
    ),
    (
        "Data/Playlists/Recent.xml",
        "<LaunchBox><Playlist><PlaylistId>p2</PlaylistId><Name>Recent</Name>\
         <AutoPopulate>true</AutoPopulate></Playlist>\
         <PlaylistFilter><Value>Arcade</Value><FieldKey>Platform</FieldKey></PlaylistFilter></LaunchBox>",
    ),
];

#[test]
fn details_versions_documents_and_playlists_come_in() {
    let drive = card();
    let root = drive.path().join("LaunchBox");
    let cover = png(4, 4, [9, 9, 9]);
    let files: &[(&str, &[u8])] = &[
        ("Data/Platforms/Arcade.xml", EVERYTHING.as_bytes()),
        ("Data/Emulators.xml", EMULATORS.as_bytes()),
        (PLAYLISTS[0].0, PLAYLISTS[0].1.as_bytes()),
        (PLAYLISTS[1].0, PLAYLISTS[1].1.as_bytes()),
        ("Games/Arcade/orbit.zip", b"orbit"),
        ("Games/Arcade/orbitj.zip", b"orbitj"),
        ("Games/Arcade/tool.exe", b"tool"),
        ("Games/Arcade/Orbit sheet.pdf", b"sheet"),
        ("Manuals/Own/Orbit guide.pdf", b"guide"),
        ("Manuals/Arcade/Flyers/Orbit-01.pdf", b"flyer"),
        // Moved by a row of Platforms.xml, and found by the game's ID.
        ("Art/Logos/Japan/Anything.b1-01.png", &cover),
    ];
    fixtures::tree(&root, files);
    let platforms = "<LaunchBox><Platform><Name>Sony Playstation</Name></Platform>\
                     <Platform><Name>Arcade</Name></Platform><PlatformFolder><MediaType>Clear Logo\
                     </MediaType><FolderPath>Art\\Logos</FolderPath><Platform>Arcade</Platform>\
                     </PlatformFolder></LaunchBox>";
    fixtures::write(&root, "Data/Platforms.xml", platforms.as_bytes());
    // An ID in a file name needs the form of a real one.
    std::fs::rename(
        root.join("Art/Logos/Japan/Anything.b1-01.png"),
        root.join("Art/Logos/Japan/Anything.bbbbbbbb-1111-4111-8111-111111111111-01.png"),
    )
    .unwrap();
    let everything = EVERYTHING
        .replace("<ID>b1</ID>", "<ID>BBBBBBBB-1111-4111-8111-111111111111</ID>")
        .replace("<GameID>b1</GameID>", "<GameID>bbbbbbbb-1111-4111-8111-111111111111</GameID>")
        .replace("<GameId>b1</GameId>", "<GameId>bbbbbbbb-1111-4111-8111-111111111111</GameId>");
    fixtures::write(&root, "Data/Platforms/Arcade.xml", everything.as_bytes());
    let playlist = PLAYLISTS[0].1.replace("B1", "bbbbbbbb-1111-4111-8111-111111111111");
    fixtures::write(&root, PLAYLISTS[0].0, playlist.as_bytes());

    let library = read_at(&root);
    let arcade: Vec<_> = library.entries.iter().filter(|e| e.folder == "Arcade").collect();
    let keys: Vec<&str> = arcade.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["Arcade/orbit.zip", "Arcade/orbitj.zip"]);
    let (orbit, japan) = (arcade[0], arcade[1]);
    let field = |field| orbit.fields.get(&field).map(String::as_str);
    assert_eq!(field(Field::AltTitles), Some("Orbit Deluxe; Orbita"));
    assert_eq!((field(Field::Emulator), field(Field::Core)), (Some("libretro"), Some("fbneo")));
    assert_eq!((field(Field::Favorite), field(Field::Hidden)), (Some("true"), Some("false")));
    assert_eq!(field(Field::Players), Some("1-2"));
    assert_eq!(field(Field::LastPlayed), Some("2024-06-09T16:45:10"));
    for kept in
        [("SomethingNew", "kept"), ("MissingVideo", "true"), ("CustomField Cabinet", "Upright")]
    {
        assert!(orbit.extra.contains(&(kept.0.into(), kept.1.into())), "{kept:?}");
    }
    for (kind, text) in [
        ("AdditionalApplication", "ApplicationPath: Games\\Arcade\\tool.exe"),
        ("AdditionalApplication", "ApplicationPath: https://example.com/orbit"),
        ("GameControllerSupport", "ControllerId: pad; SupportLevel: 2"),
    ] {
        assert!(
            orbit.extra.iter().any(|(name, kept)| name == kind && kept.contains(text)),
            "{text}"
        );
    }
    let japan_fields: Vec<(Field, &str)> =
        japan.fields.iter().map(|(f, v)| (*f, v.as_str())).collect();
    assert_eq!(japan_fields, [(Field::Title, "Orbit"), (Field::Region, "Japan")]);

    let media: Vec<(MediaType, Option<&str>, String)> =
        orbit.media.iter().map(|m| (m.kind, m.region.as_deref(), name(&m.path, &root))).collect();
    assert_eq!(
        media,
        [
            (MediaType::Manual, None, "Manuals/Own/Orbit guide.pdf".into()),
            (
                MediaType::Logo,
                Some("Japan"),
                "Art/Logos/Japan/Anything.bbbbbbbb-1111-4111-8111-111111111111-01.png".into()
            ),
            (MediaType::Manual, None, "Manuals/Arcade/Flyers/Orbit-01.pdf".into()),
            (MediaType::Manual, None, "Games/Arcade/Orbit sheet.pdf".into()),
        ]
    );

    let [best] = &library.collections[..] else { panic!("{:?}", library.collections) };
    assert_eq!(best.name, "Best");
    assert_eq!(
        best.entries,
        ["Sony Playstation/Vampire's Voyage (USA) (Disc 1).cue", "Arcade/orbit.zip"]
    );
    assert_eq!(best.missing, ["Lost one"]);
    let mut codes: Vec<&str> = library.notes.iter().map(|n| n.code.as_str()).collect();
    codes.sort();
    assert_eq!(codes, ["entry-without-file", "not-a-file", "rules-playlist"]);
    assert_eq!(name(&library.unfiled[0].path, &root), "Games/Arcade/gone.zip");
}

#[test]
fn a_game_in_the_launchbox_folder_itself_comes_in_alone() {
    let drive = card();
    let root = drive.path().join("LaunchBox");
    let list = "<LaunchBox><Game><ID>d1</ID><Title>Odd</Title><Platform>Sony Playstation</Platform>\
                <ApplicationPath>Odd.cue</ApplicationPath></Game></LaunchBox>";
    fixtures::write(&root, "Data/Platforms/Odd.xml", list.as_bytes());
    fixtures::write(&root, "Odd.cue", b"odd");
    let library = read_at(&root);
    let paths: Vec<&PathBuf> = library.systems.iter().map(|s| &s.path).collect();
    // The folder that holds both. Nothing else in it is read.
    assert_eq!(paths, [drive.path()]);
    assert_eq!(library.listed_only, [drive.path()]);
    assert_eq!(library.entries.len(), 3);
    assert_eq!(codes(&library), [""; 0]);
}

/// A library with one platform. Paths below the folder that stands for the drive, which holds
/// `LaunchBox`, and the rows of the platform's file.
fn library(platform: &str, rows: &str, files: &[&str]) -> (TempDir, PathBuf) {
    let drive = tempfile::tempdir().unwrap();
    let root = drive.path().join("LaunchBox");
    let list = format!("<LaunchBox>{rows}</LaunchBox>");
    fixtures::write(&root, &format!("Data/Platforms/{platform}.xml"), list.as_bytes());
    let platforms = format!("<LaunchBox><Platform><Name>{platform}</Name></Platform></LaunchBox>");
    fixtures::write(&root, "Data/Platforms.xml", platforms.as_bytes());
    for file in files {
        fixtures::write(drive.path(), file, file.as_bytes());
    }
    (drive, root)
}

fn game(id: &str, title: &str, path: &str) -> String {
    format!(
        "<Game><ID>{id}</ID><Title>{title}</Title><ApplicationPath>{path}</ApplicationPath></Game>"
    )
}

/// A row as LaunchBox writes it, with `SideA` and `SideB` in every one.
fn app(id: &str, path: &str, values: &str) -> String {
    format!(
        "<AdditionalApplication><GameID>{id}</GameID><ApplicationPath>{path}</ApplicationPath>\
         <AutoRunBefore>false</AutoRunBefore><UseEmulator>true</UseEmulator>\
         <SideA>false</SideA><SideB>false</SideB>{values}</AdditionalApplication>"
    )
}

fn codes(library: &SourceLibrary) -> Vec<&str> {
    library.notes.iter().map(|note| note.code.as_str()).collect()
}

/// Numbers and file names of the discs that each entry names, with the entry's key.
fn discs(library: &SourceLibrary) -> Vec<(&str, Vec<(u32, String)>)> {
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    let of = |discs: &[(u32, PathBuf)]| discs.iter().map(|(n, path)| (*n, name(path))).collect();
    library.entries.iter().map(|entry| (entry.key.as_str(), of(&entry.discs))).collect()
}

#[test]
fn launchbox_says_which_files_are_the_discs_of_a_game() {
    let rows = [
        game("a1", "Quest", r"..\Roms\Quest A.cue"),
        app("a1", r"..\Roms\Quest B.cue", "<Disc>2</Disc>"),
        app("a1", r"..\Roms\Quest A.cue", "<Disc>1</Disc>"),
        app("a1", r"..\Roms\Quest demo.cue", "<Region>Japan</Region><PlayCount>3</PlayCount>"),
    ];
    let files = ["Roms/Quest A.cue", "Roms/Quest B.cue", "Roms/Quest demo.cue"];
    let (_drive, root) = library("Sony Playstation", &rows.concat(), &files);
    let library = read_at(&root);
    assert_eq!(
        discs(&library),
        [
            (
                "Sony Playstation/Quest A.cue",
                vec![(1, "Quest A.cue".into()), (2, "Quest B.cue".into())]
            ),
            ("Sony Playstation/Quest B.cue", vec![]),
            ("Sony Playstation/Quest demo.cue", vec![]),
        ]
    );
    assert_eq!(library.entries[1].fields.keys().collect::<Vec<_>>(), [&Field::Title]);
    let demo = &library.entries[2].fields;
    assert_eq!(demo[&Field::Title], "Quest");
    assert_eq!((&*demo[&Field::Region], &*demo[&Field::PlayCount]), ("Japan", "3"));
    assert!(library.notes.is_empty(), "{:?}", library.notes);
}

#[test]
fn sides_and_a_first_disc_without_a_row_of_its_own_are_discs() {
    let side = |path: &str, side: &str| {
        app("a1", path, "").replace(&format!("<{side}>false"), &format!("<{side}>true"))
    };
    let rows = [
        game("a1", "Miner", r"..\Roms\Miner front.d64"),
        side(r"..\Roms\Miner back.d64", "SideB"),
        side(r"..\Roms\Miner front.d64", "SideA"),
        game("a2", "Digger", r"..\Roms\Digger.d64"),
        app("a2", r"..\Roms\Digger more.d64", "<Disc>2</Disc>"),
    ];
    let files =
        ["Roms/Miner front.d64", "Roms/Miner back.d64", "Roms/Digger.d64", "Roms/Digger more.d64"];
    let (_drive, root) = library("Commodore 64", &rows.concat(), &files);
    let library = read_at(&root);
    let discs = discs(&library);
    let of = |key: &str| &discs.iter().find(|(name, _)| *name == key).unwrap().1;
    assert_eq!(
        *of("Commodore 64/Miner front.d64"),
        [(1, "Miner front.d64".into()), (1, "Miner back.d64".into())]
    );
    assert_eq!(
        *of("Commodore 64/Digger.d64"),
        [(1, "Digger.d64".into()), (2, "Digger more.d64".into())]
    );
}

/// Libraries often have a disc image beside its packed copy, with the same number.
#[test]
fn two_dumps_of_the_same_discs_are_two_versions() {
    let version = |region: &str, disc: u32| {
        format!(
            "<Disc>{disc}</Disc><Version>({region}) (Disc {disc})</Version><Region>{region}</Region>"
        )
    };
    let first = game("a1", "Quest", r"..\Roms\Quest us 1.chd")
        .replace("</Game>", "<Version>(USA) (Disc 1)</Version><Region>USA</Region></Game>");
    let rows = [
        first,
        app("a1", r"..\Roms\Quest us 1.chd", &version("USA", 1)),
        app("a1", r"..\Roms\Quest eu 1.chd", &version("Europe", 1)),
        app("a1", r"..\Roms\Quest eu 2.chd", &version("Europe", 2)),
        app("a1", r"..\Roms\Quest us 2.chd", &version("USA", 2)),
    ];
    let files = [
        "Roms/Quest us 1.chd",
        "Roms/Quest us 2.chd",
        "Roms/Quest eu 1.chd",
        "Roms/Quest eu 2.chd",
    ];
    let (_drive, root) = library("Sony Playstation", &rows.concat(), &files);
    let library = read_at(&root);
    let sets: Vec<_> = discs(&library).into_iter().filter(|(_, discs)| !discs.is_empty()).collect();
    assert_eq!(
        sets,
        [
            (
                "Sony Playstation/Quest us 1.chd",
                vec![(1, "Quest us 1.chd".into()), (2, "Quest us 2.chd".into())]
            ),
            (
                "Sony Playstation/Quest eu 1.chd",
                vec![(1, "Quest eu 1.chd".into()), (2, "Quest eu 2.chd".into())]
            ),
        ]
    );
}

#[test]
fn a_disc_that_can_t_come_in_gets_a_note() {
    let rows = [
        game("a1", "Quest", r"..\Roms\Quest (Disc 1).cue"),
        app("a1", r"\\nas\roms\Quest (Disc 2).cue", "<Disc>2</Disc>"),
        app("a1", "https://example.com/quest", "<Disc>3</Disc>"),
        app("a1", r"..\Roms\Quest (Disc 4).cue", "<Disc>4</Disc>"),
    ];
    let (_drive, root) = library("Sony Playstation", &rows.concat(), &["Roms/Quest (Disc 1).cue"]);
    let mut found = found(&root);
    found.moved.insert(r"\\nas\roms".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!(codes(&library), ["left-out", "not-a-file", "entry-without-file"]);
    assert!(library.notes[0].text.contains(r"\\nas\roms\Quest (Disc 2).cue"));
    // The disc that isn't there is a gap in the game, not a game of its own.
    assert_eq!((library.entries.len(), library.unfiled.len()), (1, 0));
    assert_eq!(
        library.entries[0].discs.iter().map(|(number, _)| *number).collect::<Vec<_>>(),
        [1, 4]
    );
}

#[test]
fn a_version_that_is_here_gets_the_details_when_the_first_file_is_left_out() {
    let rows = [
        game("a1", "Quest", r"\\nas\roms\Quest.sfc"),
        app("a1", r"..\Roms\Quest (Japan).sfc", "<Region>Japan</Region>"),
    ];
    let platform = "Super Nintendo Entertainment System";
    let files = [
        "Roms/Quest (Japan).sfc",
        "LaunchBox/Images/Super Nintendo Entertainment System/Box - Front/Quest-01.png",
    ];
    let (_drive, root) = library(platform, &rows.concat(), &files);
    let mut found = found(&root);
    found.moved.insert(r"\\nas\roms".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!(codes(&library), ["left-out"]);
    let [quest] = &library.entries[..] else { panic!("{:?}", library.entries) };
    assert_eq!(quest.fields[&Field::Title], "Quest");
    assert_eq!(quest.media.len(), 1);
}

/// File names of each entry's media.
fn media(library: &SourceLibrary) -> Vec<(&str, Vec<String>)> {
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    let of =
        |entry: &crate::model::SourceEntry| entry.media.iter().map(|m| name(&m.path)).collect();
    library.entries.iter().map(|entry| (entry.key.as_str(), of(entry))).collect()
}

#[test]
fn games_with_one_title_get_their_own_artwork_or_a_note() {
    let id = |n: u32| format!("0000000{n}-1111-4111-8111-111111111111");
    let rows = [
        game(&id(1), "Tetra", r"..\Roms\Tetra (USA).nes"),
        game(&id(2), "Tetra", r"..\Roms\Tetra (Unl).nes"),
        game(&id(3), "Pair: One", r"..\Roms\pair1.nes"),
        game(&id(4), "Pair: One", r"..\Roms\pair2.nes"),
        // The file of this game has the name of another game.
        game(&id(5), "Quest", r"..\Roms\q1.nes"),
        game(&id(6), "Older Quest", r"..\Roms\Quest.nes"),
        // Its title ends like a number of a picture of Zone.
        game(&id(7), "Zone", r"..\Roms\z.nes"),
        game(&id(8), "Zone-51", r"..\Roms\z51.nes"),
    ];
    let front = "LaunchBox/Images/Nintendo Entertainment System/Box - Front";
    let own = format!("{front}/Tetra.{}-01.png", id(2));
    let covers = ["Tetra-01", "Pair_ One-01", "Pair_ One-02", "Quest-01", "Zone-51", "Nobody-01"];
    let covers = covers.map(|name| format!("{front}/{name}.png"));
    let mut files = vec![
        "Roms/Tetra (USA).nes",
        "Roms/Tetra (Unl).nes",
        "Roms/pair1.nes",
        "Roms/pair2.nes",
        "Roms/q1.nes",
        "Roms/Quest.nes",
        "Roms/z.nes",
        "Roms/z51.nes",
        &own,
    ];
    files.extend(covers.iter().map(String::as_str));
    let (_drive, root) = library("Nintendo Entertainment System", &rows.concat(), &files);
    let library = read_at(&root);
    let of = |file: &str| {
        let key = format!("Nintendo Entertainment System/{file}.nes");
        media(&library).into_iter().find(|(name, _)| *name == key).unwrap().1
    };
    assert_eq!(of("Tetra (USA)"), ["Tetra-01.png"]);
    assert_eq!(of("Tetra (Unl)"), [format!("Tetra.{}-01.png", id(2))]);
    // LaunchBox shows the same pictures for both, so nothing says whose they are.
    assert_eq!(of("pair1"), ["Pair_ One-01.png", "Pair_ One-02.png"]);
    assert_eq!(of("pair2"), of("pair1"));
    assert_eq!((of("q1"), of("Quest")), (vec!["Quest-01.png".into()], vec![]));
    assert_eq!((of("z"), of("z51")), (vec![], vec!["Zone-51.png".into()]));
    assert_eq!(codes(&library), ["shared-artwork", "artwork-of-another", "unmatched-artwork"]);
    assert!(library.notes[0].text.starts_with("2 games are called Pair: One"));
    assert!(library.notes[1].text.contains("The file of Older Quest"));
    assert!(library.notes[2].text.starts_with("1 pictures"));
}

/// Windows doesn't care about the case of a path, and people copy libraries to Linux.
#[test]
fn a_path_in_another_case_finds_the_file_by_its_real_name() {
    let rows = game("a1", "Orbit", r"..\ROMS\Snes\ORBIT.SFC");
    let platform = "Super Nintendo Entertainment System";
    let cover = "LaunchBox/Images/super nintendo entertainment system/Box - Front/orbit-01.png";
    let (drive, root) = library(platform, &rows, &["Roms/snes/Orbit.sfc", cover]);
    let library = read_at(&root);
    assert_eq!(codes(&library), [""; 0]);
    assert_eq!(library.systems[0].path, drive.path().join("Roms/snes"));
    let orbit = &library.entries[0];
    assert_eq!(orbit.key, format!("{platform}/Orbit.sfc"));
    assert_eq!(name(&orbit.path, drive.path()), "Roms/snes/Orbit.sfc");
    assert_eq!(orbit.media.len(), 1);
}

#[test]
fn a_drive_that_is_here_without_its_games_is_asked_for() {
    let rows = [
        game("a1", "Orbit", r"E:\Games\snes\Orbit.sfc"),
        game("a2", "Tide", r"E:\Games\snes\Tide.sfc"),
        game("a3", "Comet", r"..\Roms\Comet.sfc"),
    ];
    let files = ["Roms/Comet.sfc", "Kept/Games/snes/Tide.sfc"];
    let (drive, root) = library("Super Nintendo Entertainment System", &rows.concat(), &files);
    let mut found = found(&root);
    // Another drive has that letter here, or the wrong folder was chosen.
    found.moved.insert(r"E:\".into(), drive.path().join("Roms"));
    assert_eq!(asked(&found), Some(("games", r"E:\".into(), None, Some(2))));
    // The folder of the games on the drive leads to the one that stands for the drive.
    found.moved.insert(r"E:\".into(), drive.path().join("Kept/Games"));
    let kept = drive.path().join("Kept");
    assert_eq!(asked(&found), Some(("games", r"E:\".into(), Some(kept.clone()), Some(2))));
    // One of its games is enough to know the drive. The other one is missing there.
    found.moved.insert(r"E:\".into(), kept);
    let library = read(&found).unwrap();
    assert_eq!((library.entries.len(), codes(&library)), (2, vec!["entry-without-file"]));
    // Without these games the rest comes in, and nobody is asked again.
    found.moved.insert(r"E:\".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!((library.entries.len(), codes(&library)), (1, vec!["left-out", "left-out"]));
}

#[cfg(windows)]
#[test]
fn drive_c_without_the_games_is_asked_for() {
    let rows = game("a1", "Orbit", r"C:\rvs no such folder\Orbit.sfc");
    let (_drive, root) = library("Super Nintendo Entertainment System", &rows, &[]);
    assert_eq!(asked(&found(&root)), Some(("games", r"C:\".into(), None, Some(1))));
}

/// `\Games\Orbit.sfc` starts at the root of the drive that LaunchBox is on.
#[test]
fn a_path_from_the_root_of_the_drive_is_not_below_launchbox() {
    let (drive, root) = library("Super Nintendo Entertainment System", "", &["Games/Orbit.sfc"]);
    let list = "Data/Platforms/Super Nintendo Entertainment System.xml";
    let below = if cfg!(windows) {
        // Without the letter of the drive.
        drive.path().to_string_lossy()[2..].to_string()
    } else {
        String::new()
    };
    let rows = game("a1", "Orbit", &format!(r"{below}\Games\Orbit.sfc"));
    fixtures::write(&root, list, format!("<LaunchBox>{rows}</LaunchBox>").as_bytes());
    let mut found = found(&root);
    if !cfg!(windows) {
        let here = drive.path().to_path_buf();
        assert_eq!(asked(&found), Some(("games", "\\".into(), Some(here.clone()), Some(1))));
        found.moved.insert("\\".into(), here);
    }
    let library = read(&found).unwrap();
    assert_eq!(name(&library.entries[0].path, drive.path()), "Games/Orbit.sfc");
}

#[test]
fn artwork_on_a_drive_that_is_away_is_asked_for_and_noted_when_left_out() {
    let rows = game("a1", "Orbit", r"..\Roms\Orbit.sfc");
    let (_drive, root) = library("My SNES", &rows, &["Roms/Orbit.sfc"]);
    let platforms = r"<LaunchBox><Platform><Name>My SNES</Name>
        <VideosFolder>\\nas\art\Videos</VideosFolder></Platform></LaunchBox>";
    fixtures::write(&root, "Data/Platforms.xml", platforms.as_bytes());
    let mut found = found(&root);
    assert_eq!(asked(&found), Some(("artwork", r"\\nas\art".into(), None, None)));
    found.moved.insert(r"\\nas\art".into(), PathBuf::new());
    let library = read(&found).unwrap();
    assert_eq!((library.entries.len(), codes(&library)), (1, vec!["artwork-folder-missing"]));
}

fn disc_sets(library: &SourceLibrary) -> Vec<Vec<String>> {
    let sets = discs(library).into_iter().map(|(_, discs)| discs);
    let sets = sets.filter(|discs| !discs.is_empty());
    sets.map(|discs| discs.into_iter().map(|(_, name)| name).collect()).collect()
}

/// As in real libraries, the rows can lack the region of the game. A cue sheet and a CHD of one
/// disc have the same version.
#[test]
fn two_formats_of_the_same_discs_stay_apart_in_any_order() {
    let row = |file: &str, disc: u32, region: &str| {
        let version = format!("<Version>(USA) (Disc {disc})</Version>");
        let values = format!("<Disc>{disc}</Disc>{version}<Region>{region}</Region>");
        app("a1", &format!(r"..\Roms\{file}"), &values)
    };
    let files = ["Roms/Quest 1.cue", "Roms/Quest 1.chd", "Roms/Quest 2.chd", "Roms/Quest 2.cue"];
    for order in [[0, 1, 2, 3], [0, 3, 1, 2]] {
        for region in ["", "North America"] {
            let first = game("a1", "Quest", r"..\Roms\Quest 1.cue").replace(
                "</Game>",
                "<Version>(USA) (Disc 1)</Version><Region>North America</Region></Game>",
            );
            let rows = order.map(|at: usize| {
                let file = files[at].trim_start_matches("Roms/");
                row(file, if file.contains('1') { 1 } else { 2 }, region)
            });
            let (_drive, root) = library("Sony Playstation", &(first + &rows.concat()), &files);
            let library = read_at(&root);
            let expected = [["Quest 1.cue", "Quest 2.cue"], ["Quest 1.chd", "Quest 2.chd"]];
            assert_eq!(disc_sets(&library), expected, "{order:?} {region}");
            assert_eq!(codes(&library), [""; 0]);
        }
    }
    // The person emptied the version of the game, or changed it.
    let dumps = [("Quest A", 1, "USA"), ("Quest B", 2, "USA"), ("Quest C", 1, "Japan")];
    let dumps = dumps.map(|(name, disc, region)| {
        let values = format!("<Disc>{disc}</Disc><Version>({region}) (Disc {disc})</Version>");
        app("a1", &format!(r"..\Roms\{name}.cue"), &values)
    });
    let rows = game("a1", "Quest", r"..\Roms\Quest A.cue") + &dumps.concat();
    let files = ["Roms/Quest A.cue", "Roms/Quest B.cue", "Roms/Quest C.cue"];
    let (_drive, root) = library("Sony Playstation", &rows, &files);
    assert_eq!(disc_sets(&read_at(&root)), [["Quest A.cue", "Quest B.cue"]]);
}

#[test]
fn a_disc_without_its_number_in_launchbox_has_it_in_its_name() {
    let rows = [
        game("a1", "Quest", r"..\Roms\Quest (Disc 1).cue"),
        app("a1", r"..\Roms\Quest (Disc 1).cue", "<Disc>1</Disc>"),
        app("a1", r"..\Roms\Quest (Disc 2).cue", "<Disc>2</Disc>"),
        app("a1", r"..\Roms\Quest (Disc 3).cue", ""),
        // Another version, and no fourth disc of this one.
        app("a1", r"..\Roms\Quest Remix (Disc 4).cue", ""),
    ];
    let files = [
        "Roms/Quest (Disc 1).cue",
        "Roms/Quest (Disc 2).cue",
        "Roms/Quest (Disc 3).cue",
        "Roms/Quest Remix (Disc 4).cue",
    ];
    let (_drive, root) = library("Sony Playstation", &rows.concat(), &files);
    let expected = [["Quest (Disc 1).cue", "Quest (Disc 2).cue", "Quest (Disc 3).cue"]];
    assert_eq!(disc_sets(&read_at(&root)), expected);
    // Without any number in LaunchBox too.
    let rows = rows.concat().replace("<Disc>1</Disc>", "").replace("<Disc>2</Disc>", "");
    fixtures::write(
        &root,
        "Data/Platforms/Sony Playstation.xml",
        format!("<LaunchBox>{rows}</LaunchBox>").as_bytes(),
    );
    assert_eq!(disc_sets(&read_at(&root)), expected);
}

#[test]
fn missing_games_keep_their_details_wherever_they_were() {
    let rows =
        [game("a1", "Tide", r"Games\nes\Tide.nes"), game("a2", "Sea", r"..\Roms\nes\Sea.nes")];
    let platform = "Nintendo Entertainment System";
    for (files, there) in [(&["LaunchBox/Games/nes/Tide.nes"][..], 1), (&[], 0)] {
        let (_drive, root) = library(platform, &rows.concat(), files);
        let library = read_at(&root);
        assert_eq!((library.entries.len(), library.unfiled.len()), (there, 2 - there));
        let sea = library.unfiled.last().unwrap();
        assert_eq!((&*sea.fields[&Field::Title], &*sea.folder), ("Sea", platform));
        assert_eq!(codes(&library), vec!["entry-without-file"; 2 - there]);
    }
}

/// One of two games with the same title has a screenshot of its own. The cover is still for both.
#[test]
fn a_picture_with_an_id_takes_no_other_kind_away() {
    let id = |n: u32| format!("0000000{n}-1111-4111-8111-111111111111");
    let rows = [game(&id(1), "Tetra", r"..\Roms\t1.nes"), game(&id(2), "Tetra", r"..\Roms\t2.nes")];
    let images = "LaunchBox/Images/Nintendo Entertainment System";
    let cover = format!("{images}/Box - Front/Tetra-01.png");
    let own = format!("{images}/Screenshot - Gameplay/Tetra.{}-01.png", id(1));
    let shot = format!("{images}/Screenshot - Gameplay/Tetra-01.png");
    let files = ["Roms/t1.nes", "Roms/t2.nes", &cover, &own, &shot];
    let (_drive, root) = library("Nintendo Entertainment System", &rows.concat(), &files);
    let library = read_at(&root);
    let of: Vec<Vec<MediaType>> =
        library.entries.iter().map(|e| e.media.iter().map(|m| m.kind).collect()).collect();
    let (cover, shot) = (MediaType::Cover, MediaType::Screenshot);
    assert_eq!(of, [[shot, cover], [cover, shot]]);
    assert!(library.entries[0].media[0].path.to_string_lossy().contains(&id(1)));
    assert_eq!(codes(&library), ["shared-artwork"]);
    assert!(!library.notes[0].text.contains("  "), "{}", library.notes[0].text);
}

/// Rule 3 of the card: LaunchBox also accepts a name without punctuation, spaces and tags.
#[test]
fn artwork_with_nearly_the_name_of_a_game_is_for_the_person_to_decide() {
    let rows = game("a1", "Quest: The Sea", r"..\Roms\Quest.nes");
    let near = "LaunchBox/Images/Nintendo Entertainment System/Box - Front/Quest The Sea (USA).png";
    let (_drive, root) = library("Nintendo Entertainment System", &rows, &["Roms/Quest.nes", near]);
    let library = read_at(&root);
    assert!(library.entries[0].media.is_empty());
    assert_eq!(library.loose.len(), 1);
    assert_eq!(codes(&library), ["nearly-matched-artwork"]);
}

#[test]
fn what_can_t_come_in_is_noted_once_for_each_list() {
    let named = |id: &str, title: &str, more: &str| {
        game(id, title, &format!(r"..\Roms\{title}.nes")).replace("</Game>", more) + "</Game>"
    };
    let rows = [
        named("a1", "Tide", r"<VideoPath>X:\v\Tide.mp4</VideoPath><MusicPath>t.mp3</MusicPath>"),
        named("a2", "Sea", r"<ManualPath>Manuals\gone.pdf</ManualPath>"),
        app("gone", r"..\Roms\Orphan.nes", "<Disc>2</Disc>"),
        // Not even the first ten bytes are a date.
        named("a3", "Foam", "<LastPlayedDate>2024-01-0\u{e9}aaaaaaaaaaaaaaaaa</LastPlayedDate>"),
        // The same file twice.
        game("a4", "Sea again", r"..\Roms\sea.nes"),
    ];
    let files = ["Roms/Tide.nes", "Roms/Sea.nes", "Roms/Foam.nes"];
    let (_drive, root) = library("Nintendo Entertainment System", &rows.concat(), &files);
    let library = read_at(&root);
    assert_eq!(codes(&library), ["without-game", "media-missing", "music-left-out", "same-file"]);
    assert!(library.notes[1].text.contains(r": 2, such as X:\v\Tide.mp4"));
    assert!(library.notes[3].text.starts_with("Sea and Sea again start the same file"));
    assert!(!library.entries[2].fields.contains_key(&Field::LastPlayed));
}

/// Only what a game's own folder is comes in with it.
#[test]
fn a_program_brings_its_own_folder_and_no_other() {
    let rooted = game("a3", "Foam", r"..\Programs\Foam 2\bin\start.exe")
        .replace("</Game>", r"<RootFolder>..\Programs\Foam 2</RootFolder></Game>");
    let rows = [
        game("a1", "Tide", r"..\Programs\Tide\Tide.exe"),
        game("a2", "Sea", r"..\Programs\Desktop\start.exe"),
        rooted,
        game("a4", "Reef", r"..\Programs\Reef"),
    ];
    let files = [
        "Programs/Tide/Tide.exe",
        "Programs/Desktop/start.exe",
        "Programs/Foam 2/bin/start.exe",
        "Programs/Reef/x.bin",
    ];
    let (drive, root) = library("Windows", &rows.concat(), &files);
    let library = read_at(&root);
    let paths: Vec<String> = library.entries.iter().map(|e| name(&e.path, drive.path())).collect();
    let expected =
        ["Programs/Tide", "Programs/Desktop/start.exe", "Programs/Foam 2", "Programs/Reef"];
    assert_eq!(paths, expected);
    assert_eq!(codes(&library), ["root-folder", "root-folder", "program-alone"]);
    // An installed game of a console is its folder.
    let rows = game("b1", "Orbit", r"..\PS3\Orbit\PS3_GAME\USRDIR\EBOOT.BIN");
    let file = "PS3/Orbit/PS3_GAME/USRDIR/EBOOT.BIN";
    let (drive, root) = self::library("Sony Playstation 3", &rows, &[file]);
    assert_eq!(name(&read_at(&root).entries[0].path, drive.path()), "PS3/Orbit");
}

/// The paths of the entries below the drive, and the codes of the notes.
fn brought(platform: &str, rows: &[String], files: &[&str]) -> (Vec<String>, Vec<String>) {
    let (drive, root) = library(platform, &rows.concat(), files);
    let library = read_at(&root);
    let paths = library.entries.iter().map(|entry| name(&entry.path, drive.path())).collect();
    (paths, library.notes.iter().map(|note| note.code.clone()).collect())
}

fn with(row: String, values: &str) -> String {
    row.replace("</Game>", values) + "</Game>"
}

/// `RootFolder` can be the folder of everything a person has.
#[test]
fn a_root_folder_comes_in_only_when_no_other_game_lies_in_it() {
    let tide = with(
        game("a1", "Tide", r"..\Games\Tide\bin\start.exe"),
        r"<RootFolder>..\Games</RootFolder>",
    );
    let files = ["Games/Tide/bin/start.exe", "Games/Tide/level.dat", "Games/Sea.nes"];
    let (drive, root) = library("Windows", &tide, &files);
    let library = read_at(&root);
    assert_eq!(name(&library.entries[0].path, drive.path()), "Games");
    let [note] = &library.notes[..] else { panic!("{:?}", library.notes) };
    assert!(note.text.starts_with("Tide brings the whole folder "), "{}", note.text);
    assert!(note.text.ends_with("Games. Files in it: 3."), "{}", note.text);

    // A game of another platform, which is no program.
    let sea = format!("<LaunchBox>{}</LaunchBox>", game("b1", "Sea", r"..\Games\Sea.nes"));
    fixtures::write(&root, "Data/Platforms/Nintendo Entertainment System.xml", sea.as_bytes());
    assert_eq!(codes(&read_at(&root)), ["program-alone"]);

    // A game can have a `Desktop`, and then only its name tells it from a home folder.
    let rooted = |title: &str| {
        with(game("a1", title, r"..\G\Tide\x.exe"), r"<RootFolder>..\G\Tide</RootFolder>")
    };
    let files = ["G/Tide/x.exe", "G/Tide/Desktop/icon.png"];
    assert_eq!(brought("Windows", &[rooted("The Tide")], &files).0, ["G/Tide"]);
    assert_eq!(brought("Windows", &[rooted("Sea")], &files).0, ["G/Tide/x.exe"]);
}

/// `Steam.exe` with a command line starts any game, and its folder holds the person's account.
#[test]
fn a_windows_program_with_a_command_line_comes_alone_unless_launchbox_names_its_folder() {
    let command = "<CommandLine>-applaunch 70</CommandLine>";
    let rows = [
        with(game("a1", "Tide", r"..\Steam\Steam.exe"), command),
        with(
            game("a2", "Sea", r"..\Shop\bin\shop.exe"),
            &format!(r"<RootFolder>..\Shop</RootFolder>{command}"),
        ),
    ];
    let files = ["Steam/Steam.exe", "Steam/config/account.txt", "Shop/bin/shop.exe"];
    let (paths, codes) = brought("Windows", &rows, &files);
    assert_eq!(paths, ["Steam/Steam.exe", "Shop"]);
    assert_eq!(codes, ["root-folder", "program-alone"]);
    let rows = [with(game("a1", "Tide", r"..\dos\Tide\T.EXE"), command)];
    assert_eq!(brought("MS-DOS", &rows, &["dos/Tide/T.EXE"]).0, ["dos/Tide"]);
}

#[test]
fn a_dos_or_scummvm_game_brings_the_folder_of_its_program() {
    let dos = [
        game("a1", "Digger", r"..\dos\Digger\DIG.EXE"),
        // Two games in one folder, and a file of LaunchBox itself.
        game("a2", "Tide", r"..\dos\both\TIDE.EXE"),
        game("a3", "Sea", r"..\dos\both\SEA.BAT"),
        game("a4", "Foam", r"FOAM.EXE"),
    ];
    let files = [
        "dos/Digger/DIG.EXE",
        "dos/Digger/LEVELS.DAT",
        "dos/both/TIDE.EXE",
        "dos/both/SEA.BAT",
        "LaunchBox/FOAM.EXE",
    ];
    let (paths, codes) = brought("MS-DOS", &dos, &files);
    let expected = ["dos/Digger", "dos/both/TIDE.EXE", "dos/both/SEA.BAT", "LaunchBox/FOAM.EXE"];
    assert_eq!(paths, expected);
    assert_eq!(codes, ["root-folder", "program-alone"]);

    let data = |folder: &str| with(game("b1", "Isle", ""), &data(folder));
    let den = game("b2", "Den", r"..\scummvm\Den\x.scummvm");
    let files = ["scummvm/Isle/000.LFL", "scummvm/Den/x.scummvm", "scummvm/Den/DEN.000"];
    let (paths, codes) = brought("ScummVM", &[data(r"..\scummvm\Isle"), den.clone()], &files);
    assert_eq!(paths, ["scummvm/Isle", "scummvm/Den"]);
    assert_eq!(codes, ["root-folder"]);
    let (paths, codes) = brought("ScummVM", &[data(r"..\scummvm"), den], &files);
    assert_eq!(paths, ["scummvm/Den"]);
    assert_eq!(codes, ["not-a-file", "root-folder"]);
}

fn data(folder: &str) -> String {
    format!("<ScummVMGameDataFolderPath>{folder}</ScummVMGameDataFolderPath>")
}

/// A program can lie among anything else, so the person has to see what comes with it.
#[test]
fn every_folder_that_a_program_brings_is_named_with_its_files() {
    let rows = [game("a1", "Digger", r"..\Stuff\DIG.EXE")].concat();
    let files = ["Stuff/DIG.EXE", "Stuff/tax.pdf", "Stuff/old/letter.txt"];
    let (drive, root) = library("MS-DOS", &rows, &files);
    let library = read_at(&root);
    assert_eq!(name(&library.entries[0].path, drive.path()), "Stuff");
    let folder = drive.path().join("Stuff");
    let text = format!("Digger brings the whole folder {}. Files in it: 3.", folder.display());
    assert_eq!(library.notes.iter().map(|note| &*note.text).collect::<Vec<_>>(), [text]);
}

#[test]
fn two_entries_for_one_game_and_entries_without_a_file_keep_no_folder_back() {
    let rows = [
        game("a1", "Digger", r"..\dos\Digger\DIG.EXE"),
        game("a2", "Digger too", r"..\dos\Digger\DIG.EXE"),
        game("a3", "Gone", r"..\dos\Digger\GONE.EXE"),
    ];
    let files = ["dos/Digger/DIG.EXE", "dos/Digger/LEVELS.DAT"];
    let (paths, codes) = brought("MS-DOS", &rows, &files);
    assert_eq!(paths, ["dos/Digger", "dos/Digger"]);
    assert_eq!(codes, ["root-folder", "root-folder", "entry-without-file", "same-file"]);

    let isle = |id, title| with(game(id, title, ""), &data(r"..\scummvm\Isle"));
    let rows = [isle("b1", "Isle"), isle("b2", "Isle (VGA)")];
    let (paths, codes) = brought("ScummVM", &rows, &["scummvm/Isle/000.LFL"]);
    assert_eq!(paths, ["scummvm/Isle", "scummvm/Isle"]);
    assert_eq!(codes, ["same-file"]);
}

#[test]
fn another_program_in_the_folder_of_a_game_is_no_second_game() {
    let command = "<CommandLine>/setup</CommandLine>";
    let config = app("a1", r"..\G\Sea\config.exe", "<UseEmulator>true</UseEmulator>")
        .replace("</AdditionalApplication>", &format!("{command}</AdditionalApplication>"));
    let rows = [game("a1", "Sea", r"..\G\Sea\Sea.exe"), config];
    let files = ["G/Sea/Sea.exe", "G/Sea/config.exe"];
    assert_eq!(brought("Windows", &rows, &files).0, ["G/Sea"]);
}

#[test]
fn an_emulator_that_is_listed_as_a_program_never_brings_its_folder() {
    let rows = [
        with(
            game("a1", "Tide", r"..\Emulators\DOSBox\DOSBox.exe"),
            r"<RootFolder>..\Emulators\DOSBox</RootFolder>",
        ),
        game("a2", "Sea", r"..\dos\Sea\dosbox.conf"),
    ];
    let files = ["Emulators/DOSBox/DOSBox.exe", "Emulators/DOSBox/x.txt", "dos/Sea/dosbox.conf"];
    let (paths, codes) = brought("MS-DOS", &rows, &files);
    assert_eq!(paths, ["Emulators/DOSBox/DOSBox.exe", "dos/Sea"]);
    assert_eq!(codes, ["root-folder", "program-alone"]);

    let isle = game("b1", "Isle", r"..\ScummVM\scummvm.exe");
    let files = ["ScummVM/scummvm.exe", "ScummVM/games/isle/000.LFL"];
    let folder = data(r"..\ScummVM\games\isle");
    assert_eq!(brought("ScummVM", &[with(isle, &folder)], &files).0, ["ScummVM/games/isle"]);
}

/// GOG installs a DOS game with a DOSBox of its own, and LaunchBox starts that.
#[test]
fn a_game_that_starts_its_own_dosbox_brings_its_root_folder() {
    let rooted = |id: &str, title: &str, folder: &str| {
        let command = r"<CommandLine>-conf ..\game.conf</CommandLine>";
        let root = format!(r"<RootFolder>..\{folder}</RootFolder>{command}");
        with(game(id, title, &format!(r"..\{folder}\DOSBOX\DOSBox.exe")), &root)
    };
    let files = ["GOG/Digger/DOSBOX/DOSBox.exe", "GOG/Digger/DIG.EXE", "GOG/Digger/game.conf"];
    let (paths, codes) = brought("Windows", &[rooted("a1", "Digger", r"GOG\Digger")], &files);
    assert_eq!(paths, ["GOG/Digger"]);
    assert_eq!(codes, ["root-folder"]);

    // A folder of another name can hold every game.
    let files = ["Old/DOSBOX/DOSBox.exe", "Old/Tide/TIDE.EXE"];
    let (paths, codes) = brought("Windows", &[rooted("a1", "Digger", "Old")], &files);
    assert_eq!(paths, ["Old/DOSBOX/DOSBox.exe"]);
    assert_eq!(codes, ["program-alone"]);
}

/// Away from Windows every drive has a folder that the person chose.
#[test]
fn the_folder_of_a_whole_drive_is_no_game() {
    let rows = game("a1", "Digger", r"E:\DIG.EXE") + &game("a2", "Orbit", r"E:\default.xex");
    let (drive, root) = library("MS-DOS", &rows, &["E/DIG.EXE", "E/default.xex", "E/other.txt"]);
    let mut found = found(&root);
    found.moved.insert(r"E:\".into(), drive.path().join("E"));
    let entries = read(&found).unwrap().entries;
    let paths: Vec<String> = entries.iter().map(|e| name(&e.path, drive.path())).collect();
    assert_eq!(paths, ["E/DIG.EXE", "E/default.xex"]);
}

/// One game in `Downloads` is no reason to take everything that a person has there.
#[test]
fn a_folder_with_a_person_s_own_files_never_comes_in_whole() {
    let rooted =
        with(game("a3", "Foam", r"..\Me\Foam\FOAM.BAT"), r"<RootFolder>..\Me</RootFolder>");
    let rows = [
        game("a1", "Digger", r"..\Me\downloads\DIG.EXE"),
        game("a2", "Orbit", r"..\Me\Desktop\default.xex"),
        rooted,
        game("a4", "Reef", r"..\Me\downloads"),
    ];
    let files = ["Me/downloads/DIG.EXE", "Me/Desktop/default.xex", "Me/Foam/FOAM.BAT"];
    let (paths, codes) = brought("MS-DOS", &rows, &files);
    assert_eq!(paths, ["Me/downloads/DIG.EXE", "Me/Desktop/default.xex", "Me/Foam"]);
    assert_eq!(codes, ["root-folder", "not-a-file", "program-alone"]);
}

#[cfg(windows)]
#[test]
fn a_server_is_contacted_only_when_the_person_chose_a_folder_on_it() {
    let (_drive, root) = library("Nintendo Entertainment System", "", &[]);
    let mut found = found(&root);
    let is_unknown = |found: &Found, share: &str| {
        super::places::Places::new(found).is_unknown_server(Path::new(share))
    };
    assert!(is_unknown(&found, r"\\nas\games"));
    assert!(!is_unknown(&found, r"D:\"));
    // An answer for one share says nothing about another.
    found.moved.insert(r"\\nas\games".into(), r"\\new\games\old".into());
    assert!(!is_unknown(&found, r"\\new\games"));
    assert!(is_unknown(&found, r"\\nas\films"));
    // Another folder on the share where LaunchBox itself is.
    found.root = r"\\nas\films\LaunchBox".into();
    assert!(!is_unknown(&found, r"\\nas\films"));
    // An export has no answers of the person.
    let places = super::places::Places::at(Path::new(r"D:\LaunchBox"));
    assert!(places.is_unknown_server(Path::new(r"\\nas\games")));
    assert!(places.locate(r"\\nas\games\Orbit.gba").file().is_none());
}
