//! One library on six devices. Every file is written out as the launchers' own sources and
//! guides describe it.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::export::report::Report;
use engine::vault::Vault;
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tempfile::{TempDir, tempdir};

const GBA: &[u8] = br#"<gameList>
    <game>
        <path>./Orbit (World) (Rev 1).gba</path>
        <name>Orbit</name>
        <desc>A fictional racer.</desc>
        <releasedate>19980412T000000</releasedate>
        <playtime>125</playtime>
    </game>
</gameList>"#;

pub const BLUE: Colour = [20, 20, 220];
/// The second cover of the worked conversion.
pub const ALTERNATE: Colour = [200, 120, 40];

/// Two consoles, a game on two discs, one in a subfolder, an edited title and the second of two
/// covers chosen.
pub fn vault() -> (TempDir, Vault) {
    let home = tempdir().unwrap();
    fixtures::layout_a(home.path());
    tree(
        home.path(),
        &[
            ("ROMs/gba/Orbit (World) (Rev 1).gba", &rom::gba(21)),
            ("ROMs/gba/Hacks/Drift.gba", &rom::gba(22)),
            ("ES-DE/settings/es_settings.xml", b""),
            ("ES-DE/gamelists/gba/gamelist.xml", GBA),
            ("ES-DE/downloaded_media/gba/covers/Orbit (World) (Rev 1).png", &png(900, 600, BLUE)),
        ],
    );
    let before = Snapshot::take(home.path());
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), Some(&home.path().join("Alternates"))));
    assert!(before.diff(&Snapshot::take(home.path())).is_empty());
    let orbit = game(&vault, "Orbit").id;
    for (field, value) in [(Field::Title, "Orbit & Moon"), (Field::Language, "En; Fr")] {
        vault.catalog.edit(&[orbit], field, &Edit::Set(value.into())).unwrap();
    }
    let alternate = game(&vault, "Voyage & Tide").media[1].id;
    vault.catalog.choose_main_media(alternate, MediaType::Cover).unwrap();
    (dir, vault)
}

/// What a file of the device has to be.
pub enum Is {
    Text(&'static str),
    /// Width, height, colour, and the digest of the bytes. Look at a picture before you store
    /// the digest of a new one.
    Picture(u32, u32, Colour, &'static str),
    /// The very bytes of the source.
    Game(Vec<u8>),
    /// A PNG whose opaque pixels all show this colour, for the picture of one game, in the size
    /// that the target's card gives.
    Shows(Colour, Fit),
}
use Is::{Game, Picture, Shows, Text};

#[derive(Clone, Copy)]
pub enum Fit {
    /// The card gives no size.
    Any,
    /// At most this wide and high.
    Within(u32, u32),
    /// A canvas of exactly this size, with the picture on it at most this wide and high.
    Canvas((u32, u32), (u32, u32)),
}

// The covers as each target gets them.
const VOYAGE_60: Is =
    Picture(60, 90, ALTERNATE, "a1b7eb81d77385f384307de578f84aff4277c11d599c1462ecf1b19daaf75c52");
const ORBIT_900: Is =
    Picture(900, 600, BLUE, "85771f04e9e44aef4531b6f6c55be3ec1e1919714822a1b88680bbf35a61584f");
const ORBIT_512: Is =
    Picture(512, 341, BLUE, "6b7d7e373e400231f78731f888d3f28b8d742daadc7e7e9c7dc71f3f543235fb");
const ORBIT_250: Is =
    Picture(250, 167, BLUE, "88790e7b1a94b2e63274179cb999da8290d6d7d8b72fc3127c21b349585da1a2");
const ORBIT_354: Is =
    Picture(354, 236, BLUE, "5887ee1da9b3cb6407eb28d332782522e5c89b66555fc155200cea929fe24c02");

pub const DAY: &str = "FILE \"Day data.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\nFILE \"Day audio.bin\" BINARY\n  TRACK 02 AUDIO\n    INDEX 01 00:00:00\n";
pub const NIGHT: &str = "FILE \"Night.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";

/// The discs of the game, whose own files find each other wherever their folder is.
pub fn discs(folder: &str) -> Vec<(String, Is)> {
    let track = |seed, serial| Game(fixtures::disc::raw(&fixtures::disc::ps1(seed, serial), 2));
    let files = [
        ("D1/Day.cue", Text(DAY)),
        ("D1/Day data.bin", track(1, "ABCD_000.01")),
        ("D1/Day audio.bin", Game(fixtures::bytes(2, 4 * 2352))),
        ("D2/Night.cue", Text(NIGHT)),
        ("D2/Night.bin", track(3, "ABCD_000.02")),
    ];
    files.into_iter().map(|(name, is)| (format!("{folder}/{name}"), is)).collect()
}

/// `hacks` is where the target gets the game that was in the folder `Hacks`.
pub fn cartridges(folder: &str, hacks: &str) -> Vec<(String, Is)> {
    let game = |name: &str, seed| (format!("{folder}/{name}"), Game(rom::gba(seed)));
    vec![game("Orbit (World) (Rev 1).gba", 21), game(&format!("{hacks}Drift.gba"), 22)]
}

/// Checks that exactly these files are in the folder, besides the app's own.
pub fn assert_files(root: &Path, expected: Vec<(String, Is)>) {
    let mut there = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                there.insert(name, path);
            }
        }
    }
    there.retain(|name, _| !name.starts_with(".retro-vault-sync/"));
    let names: BTreeMap<&str, ()> = expected.iter().map(|(name, _)| (name.as_str(), ())).collect();
    let found: Vec<&str> = there.keys().map(String::as_str).collect();
    assert_eq!(found, names.into_keys().collect::<Vec<_>>());
    for (name, is) in expected {
        let bytes = fs::read(&there[&name]).unwrap();
        match is {
            Text(text) => assert_eq!(String::from_utf8(bytes).unwrap(), text, "{name}"),
            Game(game) => assert!(bytes == game, "{name}"),
            Picture(width, height, shows, sha256) => {
                assert!(bytes.starts_with(b"\x89PNG"), "{name}");
                let digest = Sha256::digest(&bytes);
                let picture = image::load_from_memory(&bytes).unwrap();
                assert_eq!((picture.width(), picture.height()), (width, height), "{name}");
                assert!(picture.to_rgb8().pixels().all(|pixel| pixel.0 == shows), "{name}");
                let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
                assert_eq!(digest, sha256, "{name} has other bytes than before");
            }
            Shows(colour, fit) => {
                assert!(bytes.starts_with(b"\x89PNG"), "{name} is no PNG");
                let picture = image::load_from_memory(&bytes).unwrap().to_rgba8();
                let mut shown: Option<[u32; 4]> = None;
                for (x, y, pixel) in picture.enumerate_pixels().filter(|(_, _, p)| p.0[3] == 255) {
                    assert_eq!(pixel.0[..3], colour, "{name}");
                    let [left, top, right, bottom] = shown.unwrap_or([x, y, x, y]);
                    shown = Some([left.min(x), top.min(y), right.max(x), bottom.max(y)]);
                }
                let [left, top, right, bottom] =
                    shown.unwrap_or_else(|| panic!("{name} shows nothing"));
                let (size, shown) = (picture.dimensions(), (right - left + 1, bottom - top + 1));
                match fit {
                    Fit::Any => {}
                    Fit::Within(width, height) => {
                        assert!(size.0 <= width && size.1 <= height, "{name}: {size:?}");
                    }
                    Fit::Canvas(canvas, (width, height)) => {
                        assert_eq!(size, canvas, "{name}");
                        assert!(shown.0 <= width && shown.1 <= height, "{name}: {shown:?}");
                    }
                }
            }
        }
    }
}

pub fn named<const N: usize>(files: [(&str, Is); N]) -> impl Iterator<Item = (String, Is)> {
    files.into_iter().map(|(name, is)| (name.to_string(), is))
}

pub fn sent(target: &str, prepare: impl Fn(&Path)) -> (TempDir, Report) {
    let (_dir, vault) = vault();
    let card = tempdir().unwrap();
    prepare(card.path());
    let mut request = request(&vault, target, card.path());
    if target == "retroarch-windows" {
        request.root_on_device = Some(r"R:\Games".into());
    }
    let report = export(&vault, &request);
    let unknown = "1 game has fields that only the old library knows. They stay in the vault: \
                   x-fixture.";
    assert!(names(&report, unknown), "{target}: {:?}", report.losses);
    (card, report)
}

pub fn names(report: &Report, text: &str) -> bool {
    report.losses.iter().any(|loss| loss.text() == text)
}

pub const ES_DE_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<sortname>Voyage</sortname>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<favorite>true</favorite>
	</game>
</gameList>
"#;

pub const ES_DE_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<desc>A fictional racer.</desc>
		<releasedate>19980412T000000</releasedate>
		<playtime>125</playtime>
	</game>
</gameList>
"#;

/// A folder with the name of the playlist is one entry, and its picture keeps the `.m3u`.
fn es_de() -> Vec<(String, Is)> {
    let art = "ES-DE/downloaded_media";
    let mut files = discs("ROMs/psx/Sea/Voyage.m3u");
    files.extend(cartridges("ROMs/gba", "Hacks/"));
    files.extend(named([
        ("ROMs/psx/Sea/Voyage.m3u/Voyage.m3u", Text("D1/Day.cue\nD2/Night.cue\n")),
        ("ES-DE/gamelists/psx/gamelist.xml", Text(ES_DE_PSX)),
        ("ES-DE/gamelists/gba/gamelist.xml", Text(ES_DE_GBA)),
        (&format!("{art}/psx/covers/Sea/Voyage.m3u.png"), VOYAGE_60),
        (&format!("{art}/gba/covers/Orbit (World) (Rev 1).png"), ORBIT_900),
    ]));
    files
}

#[test]
fn first_conversion_to_es_de_on_linux() {
    let (card, report) = sent("es-de-linux", |_| {});
    assert_files(card.path(), es_de());
    assert!(names(&report, "1 edited language won't show."));
}

#[test]
fn first_conversion_to_es_de_on_android_keeps_the_pictures_out_of_the_gallery() {
    let (card, _) = sent("es-de-android", |_| {});
    let mut files = es_de();
    files.extend(named([("ES-DE/downloaded_media/.nomedia", Text(""))]));
    assert_files(card.path(), files);
}

const LPL_HEAD: &str = r#"{
  "version": "1.5",
  "default_core_path": "",
  "default_core_name": "",
  "label_display_mode": 0,
  "right_thumbnail_mode": 0,
  "left_thumbnail_mode": 0,
  "thumbnail_match_mode": 0,
  "sort_mode": 0,
  "items": ["#;

/// Every item leaves the core and the checksum to RetroArch.
pub fn lpl(name: &str, items: [(&str, &str); 2]) -> String {
    let items = items.iter().filter(|(path, _)| !path.is_empty()).map(|(path, label)| {
        format!(
            r#"
    {{
      "path": "{path}",
      "label": "{label}",
      "core_path": "DETECT",
      "core_name": "DETECT",
      "crc32": "00000000|crc",
      "db_name": "{name}.lpl"
    }}"#
        )
    });
    format!("{LPL_HEAD}{}\n  ]\n}}", items.collect::<Vec<_>>().join(","))
}

/// The paths are those of the Windows computer, whatever computer writes them. Pictures are
/// found by the label, in which `&` becomes `_`.
#[test]
fn first_conversion_to_retroarch_lists_only_the_playlist_of_a_game_on_two_discs() {
    let (card, report) = sent("retroarch-windows", |_| {});
    let playlist = "Sony - PlayStation";
    let psx =
        lpl(playlist, [(r"R:\\Games\\ROMs\\psx\\Sea\\Voyage.m3u", "Voyage & Tide"), ("", "")]);
    let advance = "Nintendo - Game Boy Advance";
    let gba = lpl(
        advance,
        [
            (r"R:\\Games\\ROMs\\gba\\Hacks\\Drift.gba", "Drift"),
            (r"R:\\Games\\ROMs\\gba\\Orbit (World) (Rev 1).gba", "Orbit & Moon"),
        ],
    );
    let read = |name: &str| fs::read_to_string(card.path().join(name)).unwrap();
    assert_eq!(read("playlists/Sony - PlayStation.lpl"), psx);
    assert_eq!(read("playlists/Nintendo - Game Boy Advance.lpl"), gba);
    fs::remove_dir_all(card.path().join("playlists")).unwrap();

    let mut files = discs("ROMs/psx/Sea/Voyage");
    files.extend(cartridges("ROMs/gba", "Hacks/"));
    files.extend(named([
        ("ROMs/psx/Sea/Voyage.m3u", Text("Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n")),
        (&format!("thumbnails/{playlist}/Named_Boxarts/Voyage _ Tide.png"), VOYAGE_60),
        (&format!("thumbnails/{advance}/Named_Boxarts/Orbit _ Moon.png"), ORBIT_512),
    ]));
    assert_files(card.path(), files);
    for lost in [
        "1 favorite won't show.",
        "1 sort title won't show.",
        "2 release dates won't show.",
        "1 rating won't show.",
        "1 game has more than one cover. Only the main one shows.",
    ] {
        assert!(names(&report, lost), "{lost}");
    }
}

pub const BATOCERA_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<sortname>Voyage</sortname>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<favorite>true</favorite>
		<thumbnail>./images/Sea/Voyage-thumb.png</thumbnail>
	</game>
</gameList>
"#;

pub const BATOCERA_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<desc>A fictional racer.</desc>
		<releasedate>19980412T000000</releasedate>
		<region>wr</region>
		<lang>en,fr</lang>
		<gametime>125</gametime>
		<thumbnail>./images/Orbit (World) (Rev 1)-thumb.png</thumbnail>
	</game>
</gameList>
"#;

/// Lists and pictures lie with the games. Play time is `gametime`, in seconds.
#[test]
fn batocera_gets_its_lists_and_pictures_beside_the_games() {
    let (card, _) = sent("batocera", |_| {});
    let mut files = discs("roms/psx/Sea/Voyage");
    files.extend(cartridges("roms/gba", "Hacks/"));
    files.extend(named([
        ("roms/psx/Sea/Voyage.m3u", Text("Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n")),
        ("roms/psx/gamelist.xml", Text(BATOCERA_PSX)),
        ("roms/gba/gamelist.xml", Text(BATOCERA_GBA)),
        ("roms/psx/images/Sea/Voyage-thumb.png", VOYAGE_60),
        ("roms/gba/images/Orbit (World) (Rev 1)-thumb.png", ORBIT_900),
    ]));
    assert_files(card.path(), files);
}

pub const ONION_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<image>./Imgs/Voyage.png</image>
	</game>
</gameList>
"#;

pub const ONION_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<image>./Imgs/Orbit (World) (Rev 1).png</image>
	</game>
</gameList>
"#;

/// Discs hide behind the playlist, a list names every game, pictures are at most 250 x 360, and
/// the menu caches are gone.
#[test]
fn first_conversion_to_onion_makes_one_small_picture_and_clears_the_caches() {
    let (card, _) = sent("onion", |card| {
        fixtures::write(card, "Roms/GBA/GBA_cache6.db", b"old");
        fixtures::write(card, "Roms/PS/PS_cache2.db", b"older");
    });
    let mut files = discs("Roms/PS/.multi-disc/Voyage");
    files.extend(cartridges("Roms/GBA", ""));
    let playlist = ".multi-disc/Voyage/D1/Day.cue\n.multi-disc/Voyage/D2/Night.cue\n";
    files.extend(named([
        ("Roms/PS/Voyage.m3u", Text(playlist)),
        ("Roms/PS/miyoogamelist.xml", Text(ONION_PSX)),
        ("Roms/GBA/miyoogamelist.xml", Text(ONION_GBA)),
        ("Roms/PS/Imgs/Voyage.png", VOYAGE_60),
        ("Roms/GBA/Imgs/Orbit (World) (Rev 1).png", ORBIT_250),
    ]));
    assert_files(card.path(), files);
}

/// The tag in the folder's name chooses the emulator. A folder with a playlist of its own name
/// is one entry, and `map.txt` holds only titles that MinUI wouldn't show by itself.
#[test]
fn minui_gets_tagged_folders_and_a_map_and_says_that_it_shows_no_covers() {
    let (card, report) = sent("minui", |_| {});
    let (ps, gba) = ("Roms/Sony PlayStation (PS)", "Roms/Game Boy Advance (GBA)");
    let mut files = discs(&format!("{ps}/Sea/Voyage"));
    files.extend(cartridges(gba, "Hacks/"));
    files.extend(named([
        (&format!("{ps}/Sea/Voyage/Voyage.m3u"), Text("D1/Day.cue\nD2/Night.cue\n")),
        (&format!("{ps}/Sea/map.txt"), Text("Voyage\tVoyage & Tide\n")),
        (&format!("{gba}/map.txt"), Text("Orbit (World) (Rev 1).gba\tOrbit & Moon\n")),
    ]));
    assert_files(card.path(), files);
    assert!(names(&report, "2 games have a cover that won't show."));
}

/// Names are found by the file name in lower case, and pictures in the catalogue folder of the
/// console, flat.
#[test]
fn muos_gets_names_in_its_own_files_and_art_in_the_catalogue() {
    let (card, report) = sent("muos", |_| {});
    let (ps, gba) = ("Sony PlayStation", "Nintendo Game Boy Advance");
    let art = "MUOS/info/catalogue";
    let mut files = discs("ROMS/psx/Voyage");
    files.extend(cartridges("ROMS/gba", ""));
    files.extend(named([
        ("ROMS/psx/Voyage/Voyage.m3u", Text("D1/Day.cue\nD2/Night.cue\n")),
        ("MUOS/info/name/psx.json", Text("{\n  \"voyage\": \"Voyage & Tide\"\n}\n")),
        ("MUOS/info/name/gba.json", Text("{\n  \"orbit (world) (rev 1)\": \"Orbit & Moon\"\n}\n")),
        (&format!("{art}/{ps}/box/Voyage.png"), VOYAGE_60),
        (&format!("{art}/{gba}/box/Orbit (World) (Rev 1).png"), ORBIT_354),
        (&format!("{art}/{gba}/text/Orbit (World) (Rev 1).txt"), Text("A fictional racer.\n")),
    ]));
    assert_files(card.path(), files);
    assert_eq!(report.steps, ["Restart the device to see changed titles."]);
}
