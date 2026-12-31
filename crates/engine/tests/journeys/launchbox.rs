//! A LaunchBox library comes into the vault: the fixture of the research card
//! (cards/launchbox.md, Fixture), with its discs, details and regional covers.

use crate::support::*;
use fixtures::{Snapshot, png};
use formats::model::{Field, MediaType};
use tempfile::tempdir;

const PLAYSTATION: &str = r#"<?xml version="1.0" standalone="yes"?>
<LaunchBox>
  <Game>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <ID>22222222-2222-4222-8222-222222222222</ID>
    <Platform>Sony Playstation</Platform>
    <ReleaseDate>1998-03-05T00:00:00-05:00</ReleaseDate>
    <StarRatingFloat>4.5</StarRatingFloat>
    <Title>Vampire's Voyage: Dawn</Title>
    <Region>North America</Region>
    <Genre>Role-Playing; Adventure</Genre>
    <PlayTime>3600</PlayTime>
  </Game>
  <AdditionalApplication>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 1).cue</ApplicationPath>
    <UseEmulator>true</UseEmulator>
    <Disc>1</Disc>
  </AdditionalApplication>
  <AdditionalApplication>
    <GameID>22222222-2222-4222-8222-222222222222</GameID>
    <ApplicationPath>..\Roms\psx\Vampire's Voyage (USA) (Disc 2).cue</ApplicationPath>
    <UseEmulator>true</UseEmulator>
    <Disc>2</Disc>
  </AdditionalApplication>
</LaunchBox>"#;

#[test]
fn a_launchbox_library_comes_in_with_its_discs_details_and_regional_covers() {
    let drive = tempdir().unwrap();
    let (front, root_cover) = (png(8, 8, [10, 20, 30]), png(8, 8, [40, 50, 60]));
    let disc = |number: u8| {
        format!(
            "FILE \"Vampire's Voyage (USA) (Disc {number}).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n"
        )
    };
    let (one, two) = (disc(1), disc(2));
    let files: &[(&str, &[u8])] = &[
        (
            "LaunchBox/Data/Platforms.xml",
            b"<LaunchBox><Platform><Name>Sony Playstation</Name></Platform></LaunchBox>",
        ),
        ("LaunchBox/Data/Platforms/Sony Playstation.xml", PLAYSTATION.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 1).cue", one.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 1).bin", &fixtures::bytes(1, 2352 * 4)),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 2).cue", two.as_bytes()),
        ("Roms/psx/Vampire's Voyage (USA) (Disc 2).bin", &fixtures::bytes(2, 2352 * 4)),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/North America/Vampire_s Voyage_ Dawn-01.png",
            &front,
        ),
        (
            "LaunchBox/Images/Sony Playstation/Box - Front/Vampire's Voyage (USA) (Disc 1).png",
            &root_cover,
        ),
        ("LaunchBox/Videos/Sony Playstation/Vampire_s Voyage_ Dawn-01.mp4", b"video"),
    ];
    fixtures::tree(drive.path(), files);
    let before = Snapshot::take(drive.path());

    let (_dir, vault) = new_vault();
    let source = read(&drive.path().join("LaunchBox"), None);
    let report = import(&vault, &source);
    assert_eq!(report.games_added, 1);
    let game = game(&vault, "Vampire's Voyage: Dawn");
    assert_eq!(game.system, "psx");
    let shown = shown(&game);
    let field = |field| shown.get(&field).map(String::as_str);
    assert_eq!(field(Field::ReleaseDate), Some("1998-03-05"));
    assert_eq!(field(Field::Rating), Some("0.9"));
    assert_eq!(field(Field::PlayTime), Some("3600"));
    assert_eq!(field(Field::Genre), Some("Role-Playing; Adventure"));

    let discs: Vec<(Option<u32>, &str)> = game
        .parts
        .iter()
        .filter(|part| part.name.ends_with(".cue"))
        .map(|part| (part.disc, part.name.as_str()))
        .collect();
    assert_eq!(
        discs,
        [
            (Some(1), "Vampire's Voyage (USA) (Disc 1).cue"),
            (Some(2), "Vampire's Voyage (USA) (Disc 2).cue")
        ],
    );
    // The region folder says USA. The other cover's name says it too.
    let covers: Vec<([u8; 3], Option<&str>)> = game
        .media
        .iter()
        .filter(|media| media.kind == MediaType::Cover)
        .map(|media| (colour(&vault.resolve(&media.file.path).unwrap()), media.region.as_deref()))
        .collect();
    assert_eq!(covers, [([10, 20, 30], Some("USA")), ([40, 50, 60], Some("USA"))]);
    assert_eq!(game.media.iter().filter(|media| media.kind == MediaType::Video).count(), 1);

    assert!(before.diff(&Snapshot::take(drive.path())).is_empty(), "the source is unchanged");
}

fn row(path: &str, values: &str) -> String {
    format!(
        "<AdditionalApplication><GameID>a1</GameID><ApplicationPath>{path}</ApplicationPath>\
         <UseEmulator>true</UseEmulator><SideA>false</SideA><SideB>false</SideB>{values}\
         </AdditionalApplication>"
    )
}

/// The file names say nothing about discs here, only LaunchBox does.
#[test]
fn discs_that_only_launchbox_numbers_are_one_game() {
    let drive = tempdir().unwrap();
    let list = [
        "<LaunchBox><Game><ID>a1</ID><Title>Quest</Title><ApplicationPath>..\\Roms\\Quest A.cue\
         </ApplicationPath><Platform>Sony Playstation</Platform></Game>"
            .to_string(),
        row(r"..\Roms\Quest B.cue", "<Disc>2</Disc>"),
        row(r"..\Roms\Quest C.cue", "<Disc>3</Disc>"),
        row(r"..\Roms\quest a.cue", "<Disc>1</Disc>"),
        row(r"..\Roms\Quest demo.cue", ""),
        "</LaunchBox>".to_string(),
    ];
    let sheet = |name: &str| {
        format!("FILE \"{name}.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n")
    };
    fixtures::write(
        drive.path(),
        "LaunchBox/Data/Platforms.xml",
        b"<LaunchBox><Platform><Name>Sony Playstation</Name></Platform></LaunchBox>",
    );
    let platform = "LaunchBox/Data/Platforms/Sony Playstation.xml";
    fixtures::write(drive.path(), platform, list.concat().as_bytes());
    for (at, name) in ["Quest A", "Quest B", "Quest demo"].into_iter().enumerate() {
        fixtures::write(drive.path(), &format!("Roms/{name}.cue"), sheet(name).as_bytes());
        let bytes = fixtures::bytes(at as u64, 2352 * 4);
        fixtures::write(drive.path(), &format!("Roms/{name}.bin"), &bytes);
    }
    let (_dir, vault) = new_vault();
    let source = read(&drive.path().join("LaunchBox"), None);
    let missing: Vec<&str> = source.notes.iter().map(|note| note.code.as_str()).collect();
    assert_eq!(missing, ["entry-without-file"], "disc 3 isn't there");
    assert_eq!(import(&vault, &source).games_added, 2, "the discs, and the other version");
    let quest = games(&vault)
        .into_iter()
        .find(|game| game.parts.iter().any(|part| part.name == "Quest A.cue"))
        .unwrap();
    let parts: Vec<(Option<u32>, &str)> =
        quest.parts.iter().map(|part| (part.disc, part.name.as_str())).collect();
    assert_eq!(
        parts,
        [
            (Some(1), "Quest A.cue"),
            (Some(1), "Quest A.bin"),
            (Some(2), "Quest B.cue"),
            (Some(2), "Quest B.bin"),
            (Some(3), "Quest C.cue"),
        ]
    );
}
