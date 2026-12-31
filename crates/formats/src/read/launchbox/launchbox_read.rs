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
    assert!(entries[1].fields.is_empty() && entries[1].media.is_empty());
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
    let asked = |found: &Found| match read(found) {
        Err(ReadError::FolderMissing { holds, configured, suggestion, .. }) => {
            Some((holds, configured, suggestion))
        }
        Ok(_) => None,
        Err(other) => panic!("{other}"),
    };
    // Both ways of writing E: are one question.
    assert_eq!(asked(&found), Some(("games", "E:\\".into(), Some(drive.path().to_path_buf()))));
    found.moved.insert("E:\\".into(), drive.path().to_path_buf());
    assert_eq!(asked(&found), Some(("games", "\\\\nas\\retro".into(), None)));
    found.moved.insert("\\\\NAS\\retro".into(), nas.clone());
    let library = read(&found).unwrap();
    assert!(library.notes.is_empty(), "{:?}", library.notes);
    let systems: Vec<(&str, Option<&str>)> =
        library.systems.iter().map(|s| (s.folder.as_str(), s.system.as_deref())).collect();
    assert_eq!(systems, [("My SNES", Some("snes")), ("My SNES 2", Some("snes"))]);
    let keys: Vec<&str> = library.entries.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["My SNES/Orbit.sfc", "My SNES/Tide.sfc", "My SNES 2/Comet.sfc"]);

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
        .replace("<GameID>b1</GameID>", "<GameID>bbbbbbbb-1111-4111-8111-111111111111</GameID>");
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
fn a_game_in_the_launchbox_folder_itself_is_left_out() {
    let drive = card();
    let root = drive.path().join("LaunchBox");
    let list = "<LaunchBox><Game><ID>d1</ID><Title>Odd</Title><Platform>Sony Playstation</Platform>\
                <ApplicationPath>Odd.cue</ApplicationPath></Game></LaunchBox>";
    fixtures::write(&root, "Data/Platforms/Odd.xml", list.as_bytes());
    fixtures::write(&root, "Odd.cue", b"odd");
    let library = read_at(&root);
    let paths: Vec<&PathBuf> = library.systems.iter().map(|s| &s.path).collect();
    assert_eq!(paths, [&drive.path().join("Roms/psx")]);
    assert_eq!(
        library.notes.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(),
        ["entry-outside"]
    );
}
