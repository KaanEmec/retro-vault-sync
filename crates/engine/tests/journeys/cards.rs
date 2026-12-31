//! The library of `devices.rs` on every other target, with a screenshot, a logo and a video
//! beside Orbit's cover. Each tree was first taken from what the export wrote, then checked
//! against the target's research card in `files/retro-gaming/cards`: its folders, list and
//! tags, and the place, format and size of each picture. Where the card left it open, the
//! launcher's source decided. Where the output and the card or source differed, the export was
//! fixed, as for RetroPie's `image` and its discs. The card is named beside each target.

use crate::devices::*;
use crate::support::*;
use Fit::{Any, Canvas, Within};
use Is::{Game, Shows, Text};
use engine::catalog::edits::Edit;
use engine::export::place::Notice;
use engine::export::warnings::Cause;
use formats::model::{Field, MediaType};
use tempfile::TempDir;

const SLOW_DISCS: &str = "D1/Day.cue\nD2/Night.cue\n";
const BESIDE: &str = "Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n";
pub const HIDDEN: &str = ".multi-disc/Voyage/D1/Day.cue\n.multi-disc/Voyage/D2/Night.cue\n";
const MAP_PSX: &str = "Voyage\tVoyage & Tide\n";
const MAP_GBA: &str = "Orbit (World) (Rev 1).gba\tOrbit & Moon\n";
const ORBIT: Is = Shows(BLUE, Any);
const VOYAGE: Is = Shows(ALTERNATE, Any);
/// Orbit's screenshot and logo.
const SCREEN: Colour = [40, 170, 70];
const LOGO: Colour = [150, 40, 160];
const VIDEO: &[u8] = b"\0\0\0\x18ftypmp42moving pictures";

/// No `sortname`, `region`, `lang` or `gametime` (arkos-family.md:77). Discs need no
/// `hidden` entries: they are in a folder whose name starts with a dot, which EmulationStation
/// never lists, while ArkOS lists the discs and their folder otherwise (arkos-family.md:130; `SystemData.cpp` and `FolderData.cpp` of EmulationStation-fcamod at 189b9f8).
const ARKOS_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<favorite>true</favorite>
		<thumbnail>./images/Sea/Voyage-thumb.png</thumbnail>
	</game>
</gameList>
"#;

/// A screenshot in `image`, the cover in `thumbnail`, the logo in `marquee` and the video in
/// `video` (arkos-family.md:101: `images/<stem>-image`, `-thumb`, `-marquee`,
/// `videos/<stem>-video.mp4`).
const ARKOS_GBA: &str = r#"<?xml version="1.0"?>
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
		<image>./images/Orbit (World) (Rev 1)-image.png</image>
		<thumbnail>./images/Orbit (World) (Rev 1)-thumb.png</thumbnail>
		<marquee>./images/Orbit (World) (Rev 1)-marquee.png</marquee>
		<video>./videos/Orbit (World) (Rev 1)-video.mp4</video>
	</game>
</gameList>
"#;

/// The five keys that the Manual parser reads, and `romFile` and `written` for the next export
/// (steam-srm.md).
const STEAM_LIST: &str = r#"[
  {
    "title": "Drift",
    "target": "/usr/bin/retroarch",
    "startIn": "",
    "launchOptions": "-L mgba '/home/ada/Emulation/roms/gba/Hacks/Drift.gba'",
    "appendArgsToExecutable": false,
    "romFile": "/home/ada/Emulation/roms/gba/Hacks/Drift.gba",
    "written": [
      "/usr/bin/retroarch",
      "-L mgba '/home/ada/Emulation/roms/gba/Hacks/Drift.gba'"
    ]
  },
  {
    "title": "Orbit & Moon",
    "target": "/usr/bin/retroarch",
    "startIn": "",
    "launchOptions": "-L mgba '/home/ada/Emulation/roms/gba/Orbit (World) (Rev 1).gba'",
    "appendArgsToExecutable": false,
    "romFile": "/home/ada/Emulation/roms/gba/Orbit (World) (Rev 1).gba",
    "written": [
      "/usr/bin/retroarch",
      "-L mgba '/home/ada/Emulation/roms/gba/Orbit (World) (Rev 1).gba'"
    ]
  },
  {
    "title": "Voyage & Tide",
    "target": "/usr/bin/retroarch",
    "startIn": "",
    "launchOptions": "-L mednafen_psx '/home/ada/Emulation/roms/psx/Sea/Voyage.m3u'",
    "appendArgsToExecutable": false,
    "romFile": "/home/ada/Emulation/roms/psx/Sea/Voyage.m3u",
    "written": [
      "/usr/bin/retroarch",
      "-L mednafen_psx '/home/ada/Emulation/roms/psx/Sea/Voyage.m3u'"
    ]
  }
]
"#;

/// HyperSpin 1's `<menu>` with the header and the nine tags of the card, sorted by title
/// (other-desktop.md, HyperSpin 1). A year and nothing more, and `index` marks the first game of
/// each letter.
const HYPERSPIN_PSX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<menu>
	<header>
		<listname>Sony PlayStation</listname>
		<lastlistupdate></lastlistupdate>
		<listversion></listversion>
		<exporterversion></exporterversion>
	</header>
	<game name="Voyage" index="true" image="v">
		<description>Voyage &amp; Tide</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year>1998</year>
		<genre></genre>
		<rating></rating>
		<enabled>Yes</enabled>
	</game>
</menu>
"#;

const HYPERSPIN_GBA: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<menu>
	<header>
		<listname>Nintendo Game Boy Advance</listname>
		<lastlistupdate></lastlistupdate>
		<listversion></listversion>
		<exporterversion></exporterversion>
	</header>
	<game name="Drift" index="true" image="d">
		<description>Drift</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year></year>
		<genre></genre>
		<rating></rating>
		<enabled>Yes</enabled>
	</game>
	<game name="Orbit (World) (Rev 1)" index="true" image="o">
		<description>Orbit &amp; Moon</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year>1998</year>
		<genre></genre>
		<rating></rating>
		<enabled>Yes</enabled>
	</game>
</menu>
"#;

/// The settings of a collection, with every folder written out, because the settings of the whole
/// RetroFE can move the usual ones.
const RETROFE_PSX: &str = "\
list.path = collections/Sony PlayStation/roms
list.extensions = m3u
list.includeMissingItems = false
list.menuSort = yes
launcher = Sony PlayStation
media.artwork_front = collections/Sony PlayStation/medium_artwork/artwork_front
media.artwork_back = collections/Sony PlayStation/medium_artwork/artwork_back
media.medium_front = collections/Sony PlayStation/medium_artwork/medium_front
media.logo = collections/Sony PlayStation/medium_artwork/logo
media.marquee = collections/Sony PlayStation/medium_artwork/marquee
media.screenshot = collections/Sony PlayStation/medium_artwork/screenshot
media.screentitle = collections/Sony PlayStation/medium_artwork/screentitle
media.bezel = collections/Sony PlayStation/medium_artwork/bezel
media.video = collections/Sony PlayStation/medium_artwork/video
media.story = collections/Sony PlayStation/medium_artwork/story
";

const RETROFE_GBA: &str = "\
list.path = collections/Nintendo Game Boy Advance/roms
list.extensions = gba
list.includeMissingItems = false
list.menuSort = yes
launcher = Nintendo Game Boy Advance
media.artwork_front = collections/Nintendo Game Boy Advance/medium_artwork/artwork_front
media.artwork_back = collections/Nintendo Game Boy Advance/medium_artwork/artwork_back
media.medium_front = collections/Nintendo Game Boy Advance/medium_artwork/medium_front
media.logo = collections/Nintendo Game Boy Advance/medium_artwork/logo
media.marquee = collections/Nintendo Game Boy Advance/medium_artwork/marquee
media.screenshot = collections/Nintendo Game Boy Advance/medium_artwork/screenshot
media.screentitle = collections/Nintendo Game Boy Advance/medium_artwork/screentitle
media.bezel = collections/Nintendo Game Boy Advance/medium_artwork/bezel
media.video = collections/Nintendo Game Boy Advance/medium_artwork/video
media.story = collections/Nintendo Game Boy Advance/medium_artwork/story
";

/// The columns by position, and the header that the program writes (other-desktop.md). The empty
/// ones at the end are the mark of the export, and no version reads the last.
const ATTRACT_PSX: &str = "\
#Name;Title;Emulator;CloneOf;Year;Manufacturer;Category;Players;Rotation;Control;Status;DisplayCount;DisplayType;AltRomname;AltTitle;Extra;Buttons;Series;Language;Region;Rating
Voyage;Voyage & Tide;psx;;1998;;;;;;;;;;;;;;;;;;;;
";
const ATTRACT_GBA: &str = "\
#Name;Title;Emulator;CloneOf;Year;Manufacturer;Category;Players;Rotation;Control;Status;DisplayCount;DisplayType;AltRomname;AltTitle;Extra;Buttons;Series;Language;Region;Rating
Drift;Drift;gba;;;;;;;;;;;;;;;;;;;;;;
Orbit (World) (Rev 1);Orbit & Moon;gba;;1998;;;;;;;;;;;;;;\"En; Fr\";World;;;;;
";
const ATTRACT_PSX_EMULATOR: &str = "\
executable           /usr/bin/retroarch
args                 -L mednafen_psx \"[romfilename]\"
rompath              /home/ada/roms/psx
romext               .m3u
system               PlayStation
artwork    snap            /home/ada/artwork/psx/snap
artwork    wheel           /home/ada/artwork/psx/wheel
artwork    marquee         /home/ada/artwork/psx/marquee
artwork    flyer           /home/ada/artwork/psx/flyer
artwork    fanart          /home/ada/artwork/psx/fanart
";
const ATTRACT_GBA_EMULATOR: &str = "\
executable           /usr/bin/retroarch
args                 -L mgba \"[romfilename]\"
rompath              /home/ada/roms/gba
romext               .gba
system               Game Boy Advance
artwork    snap            /home/ada/artwork/gba/snap
artwork    wheel           /home/ada/artwork/gba/wheel
artwork    marquee         /home/ada/artwork/gba/marquee
artwork    flyer           /home/ada/artwork/gba/flyer
artwork    fanart          /home/ada/artwork/gba/fanart
";

/// Batocera's tags with region, languages and play time (batocera.md:122-133, knulli.md:87-90).
const BATOCERA_GBA_ALL: &str = r#"<?xml version="1.0"?>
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
		<image>./images/Orbit (World) (Rev 1)-image.png</image>
		<thumbnail>./images/Orbit (World) (Rev 1)-thumb.png</thumbnail>
		<marquee>./images/Orbit (World) (Rev 1)-marquee.png</marquee>
		<video>./videos/Orbit (World) (Rev 1)-video.mp4</video>
	</game>
</gameList>
"#;

/// RetroPie shows `image` and no `thumbnail`, so Voyage's cover is in both. Its discs are in a
/// dot folder, because `hidden` works only in kiosk mode (`FileData.cpp`,
/// `DetailedGameListView.cpp`, `SystemData.cpp` and `FileFilterIndex.cpp` of RetroPie's
/// EmulationStation at 39918a6; emulationstation-retropie.md:111 and 121).
const RETROPIE_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<sortname>Voyage</sortname>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<favorite>true</favorite>
		<image>./images/Sea/Voyage-image.png</image>
		<thumbnail>./images/Sea/Voyage-thumb.png</thumbnail>
	</game>
</gameList>
"#;

/// Recalbox's tags: `timeplayed`, a region by its name, and no `sortname` or `lang`
/// (recalbox.md: Read). Up to 10.0 the cover is `thumbnail`, from 10.1 `box` beside `logo`.
/// Paths have no `./`. From 10.0 favourites and play times are in `gamelist-userdata.ini` (Write).
const RECALBOX_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
{favorite}		<{cover}>media/boxes/Sea/Voyage.png</{cover}>
	</game>
</gameList>
"#;

const RECALBOX_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<desc>A fictional racer.</desc>
		<releasedate>19980412T000000</releasedate>
		<region>wor</region>
{timeplayed}		<image>media/images/Orbit (World) (Rev 1).png</image>
		<{cover}>media/boxes/Orbit (World) (Rev 1).png</{cover}>{logo}
		<video>media/videos/Orbit (World) (Rev 1).mp4</video>
	</game>
</gameList>
"#;

/// KNULLI knows no `sortname` (knulli.md).
const KNULLI_PSX: &str = ARKOS_PSX;

/// Every `game` has a `name`, `image` comes first, and there is no description
/// (spruce-allium.md).
const ALLIUM_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<image>./Imgs/Sea/Voyage.png</image>
	</game>
</gameList>
"#;

const ALLIUM_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<releasedate>19980412T000000</releasedate>
		<image>./Imgs/Orbit (World) (Rev 1).png</image>
	</game>
</gameList>
"#;

/// spruceOS reads Onion's list and keeps subfolders (spruce-allium.md).
const SPRUCE_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
		<image>./Imgs/Sea/Voyage.png</image>
	</game>
</gameList>
"#;

const SPRUCE_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<image>./Imgs/Orbit (World) (Rev 1).png</image>
	</game>
</gameList>
"#;

/// A folder is one game, so there are no subfolders and the list names the folder of the discs.
/// RomM reads neither favorites nor play times from a list, and artwork by these tags (romm.md;
/// `gamelist_handler.py` of RomM at 5c58486).
const ROMM_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Voyage</path>
		<name>Voyage &amp; Tide</name>
		<sortname>Voyage</sortname>
		<releasedate>19981003T000000</releasedate>
		<rating>0.8</rating>
		<cover>./covers/Voyage.png</cover>
	</game>
</gameList>
"#;

/// Regions and languages by name, with a comma between them (`normalize_provider_values` in
/// `base_handler.py`).
const ROMM_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<desc>A fictional racer.</desc>
		<releasedate>19980412T000000</releasedate>
		<region>World</region>
		<lang>En, Fr</lang>
		<cover>./covers/Orbit (World) (Rev 1).png</cover>
		<screenshot>./screenshots/Orbit (World) (Rev 1).png</screenshot>
		<marquee>./marquees/Orbit (World) (Rev 1).png</marquee>
		<video>./videos/Orbit (World) (Rev 1).mp4</video>
	</game>
</gameList>
"#;

/// Only path, name, description and genre are known to arrive (daijisho.md, Write).
const DAIJISHO_PSX: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Sea/Voyage.m3u</path>
		<name>Voyage &amp; Tide</name>
	</game>
</gameList>
"#;

const DAIJISHO_GBA: &str = r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Hacks/Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit (World) (Rev 1).gba</path>
		<name>Orbit &amp; Moon</name>
		<desc>A fictional racer.</desc>
	</game>
</gameList>
"#;

/// An EmulationStation firmware: lists and `images/<stem>-thumb` beside the games. The discs
/// are in a folder beside a plain playlist, or in a dot folder where the launcher lists them.
fn beside_the_games(
    root: &str,
    psx: &'static str,
    gba: &'static str,
    dot: bool,
) -> Vec<(String, Is)> {
    let (folder, playlist) = if dot { (".multi-disc/", HIDDEN) } else { ("", BESIDE) };
    let mut files = discs(&format!("{root}psx/Sea/{folder}Voyage"));
    files.extend(cartridges(&format!("{root}gba"), "Hacks/"));
    let images = format!("{root}gba/images/Orbit (World) (Rev 1)");
    files.extend(named([
        (&format!("{root}psx/Sea/Voyage.m3u"), Text(playlist)),
        (&format!("{root}psx/gamelist.xml"), Text(psx)),
        (&format!("{root}gba/gamelist.xml"), Text(gba)),
        (&format!("{root}psx/images/Sea/Voyage-thumb.png"), VOYAGE),
        (&format!("{images}-thumb.png"), ORBIT),
        (&format!("{images}-image.png"), Shows(SCREEN, Any)),
        (&format!("{images}-marquee.png"), Shows(LOGO, Any)),
        (&format!("{root}gba/videos/Orbit (World) (Rev 1)-video.mp4"), Game(VIDEO.to_vec())),
    ]));
    files
}

/// Recalbox: lists beside the games, and artwork in the scraper's folders of `media`, bound by
/// tag only. Files that a playlist names never show up as games of their own (recalbox.md).
fn recalbox(cover: &str, has_user_data: bool) -> Vec<(String, Is)> {
    let (roms, orbit) = ("roms/", "Orbit (World) (Rev 1)");
    let logo = match cover {
        "box" => format!("\n\t\t<logo>media/wheels/{orbit}.png</logo>"),
        _ => String::new(),
    };
    let in_list = |tag: &str| if has_user_data { String::new() } else { format!("\t\t{tag}\n") };
    let leaked = |text: &str| -> &'static str {
        let text = text.replace("{cover}", cover).replace("{logo}", &logo);
        let text = text.replace("{favorite}", &in_list("<favorite>true</favorite>"));
        text.replace("{timeplayed}", &in_list("<timeplayed>125</timeplayed>")).leak()
    };
    let mut files = discs(&format!("{roms}psx/Sea/Voyage"));
    files.extend(cartridges(&format!("{roms}gba"), "Hacks/"));
    files.extend(named([
        (&format!("{roms}psx/Sea/Voyage.m3u"), Text(BESIDE)),
        (&format!("{roms}psx/gamelist.xml"), Text(leaked(RECALBOX_PSX))),
        (&format!("{roms}gba/gamelist.xml"), Text(leaked(RECALBOX_GBA))),
        (&format!("{roms}psx/media/boxes/Sea/Voyage.png"), VOYAGE),
        (&format!("{roms}gba/media/boxes/{orbit}.png"), ORBIT),
        (&format!("{roms}gba/media/images/{orbit}.png"), Shows(SCREEN, Any)),
        (&format!("{roms}gba/media/videos/{orbit}.mp4"), Game(VIDEO.to_vec())),
    ]));
    if has_user_data {
        let time = "Orbit (World) (Rev 1).gba:timeplayed=125\n";
        files.extend(named([
            (&format!("{roms}psx/gamelist-userdata.ini"), Text("Sea/Voyage.m3u:favorite=true\n")),
            (&format!("{roms}gba/gamelist-userdata.ini"), Text(time)),
        ]));
    }
    if cover == "box" {
        files.extend(named([(&format!("{roms}gba/media/wheels/{orbit}.png"), Shows(LOGO, Any))]));
    }
    files
}

/// ES-DE and its bundles: a folder named after the playlist, lists and pictures elsewhere
/// (es-de.md, emudeck.md, retrodeck.md).
fn es_de(roms: &str, lists: &str, media: &str) -> Vec<(String, Is)> {
    let mut files = discs(&format!("{roms}/psx/Sea/Voyage.m3u"));
    files.extend(cartridges(&format!("{roms}/gba"), "Hacks/"));
    files.extend(named([
        (&format!("{roms}/psx/Sea/Voyage.m3u/Voyage.m3u"), Text(SLOW_DISCS)),
        (&format!("{lists}/psx/gamelist.xml"), Text(ES_DE_PSX)),
        (&format!("{lists}/gba/gamelist.xml"), Text(ES_DE_GBA)),
        (&format!("{media}/psx/covers/Sea/Voyage.m3u.png"), VOYAGE),
        (&format!("{media}/gba/covers/Orbit (World) (Rev 1).png"), ORBIT),
        // es-de.md:122-127: `screenshots`, `marquees` for logos, `videos`.
        (&format!("{media}/gba/screenshots/Orbit (World) (Rev 1).png"), Shows(SCREEN, Any)),
        (&format!("{media}/gba/marquees/Orbit (World) (Rev 1).png"), Shows(LOGO, Any)),
        (&format!("{media}/gba/videos/Orbit (World) (Rev 1).mp4"), Game(VIDEO.to_vec())),
    ]));
    files
}

/// Firmwares of the Miyoo and Anbernic handhelds: `Roms/<SYS>` with Onion's names, flat
/// folders, and one PNG per game at `Imgs/<stem>.png` beside the games, the cover first
/// (onion.md:106, garlic-anbernic-stock.md:84-90). `fit` is the size the card gives.
fn flat_handheld(discs_in: &str, playlist: &'static str, fit: Fit) -> Vec<(String, Is)> {
    let mut files = discs(&format!("Roms/PS/{discs_in}"));
    files.extend(cartridges("Roms/GBA", ""));
    files.extend(named([
        ("Roms/PS/Voyage.m3u", Text(playlist)),
        ("Roms/PS/Imgs/Voyage.png", Shows(ALTERNATE, fit)),
        ("Roms/GBA/Imgs/Orbit (World) (Rev 1).png", Shows(BLUE, fit)),
    ]));
    files
}

/// TrimUI and CrossMix: art in `Imgs/<SYS>` at the root, found by the stem alone, at most
/// 400 x 580 (trimui.md:107; the size is what CrossMix's scraper asks for).
fn trimui() -> Vec<(String, Is)> {
    let mut files = discs("Roms/PS/Sea/.multi-disc/Voyage");
    files.extend(cartridges("Roms/GBA", "Hacks/"));
    files.extend(named([
        ("Roms/PS/Sea/Voyage.m3u", Text(HIDDEN)),
        ("Imgs/PS/Voyage.png", Shows(ALTERNATE, Within(400, 580))),
        ("Imgs/GBA/Orbit (World) (Rev 1).png", Shows(BLUE, Within(400, 580))),
    ]));
    files
}

/// MinUI's forks: tagged folders, a game's folder with its own playlist, and `map.txt` for
/// titles. `art` gives the picture's place for the game in `Sea` and for Orbit
/// (minui-nextui.md). PNG of any size (line 97).
fn minui_fork(sea: &str, art: [&str; 2], hacks: &str) -> Vec<(String, Is)> {
    let (ps, gba) = ("Roms/Sony PlayStation (PS)", "Roms/Game Boy Advance (GBA)");
    let mut files = discs(&format!("{ps}/{sea}Voyage"));
    files.extend(cartridges(gba, hacks));
    files.extend(named([
        (&format!("{ps}/{sea}Voyage/Voyage.m3u"), Text(SLOW_DISCS)),
        (&format!("{ps}/{sea}map.txt"), Text(MAP_PSX)),
        (&format!("{gba}/map.txt"), Text(MAP_GBA)),
        (&format!("{ps}/{}", art[0]), VOYAGE),
        (&format!("{gba}/{}", art[1]), ORBIT),
    ]));
    files
}

/// Rating in percent, the date as far as it is known, and artwork that is also found by the file
/// name of the game (pegasus.md; `PegasusMetadata.cpp` and `PegasusAssets.cpp` at 3702598).
const PEGASUS_PSX: &str = "collection: PlayStation
shortname: psx

game: Voyage & Tide
file: Sea/Voyage.m3u
sort-by: Voyage
release: 1998-10-03
rating: 80%
assets.boxFront: media/Sea/Voyage/boxFront.png
";

const PEGASUS_GBA: &str = "collection: Game Boy Advance
shortname: gba

game: Drift
file: Hacks/Drift.gba

game: Orbit & Moon
file: Orbit (World) (Rev 1).gba
release: 1998-04-12
description: A fictional racer.
assets.boxFront: media/Orbit (World) (Rev 1)/boxFront.png
assets.logo: media/Orbit (World) (Rev 1)/logo.png
assets.screenshot: media/Orbit (World) (Rev 1)/screenshot.png
assets.video: media/Orbit (World) (Rev 1)/video.mp4
";

/// One file for each console beside its games, and a folder with artwork for each game
/// (pegasus.md).
fn pegasus() -> Vec<(String, Is)> {
    let mut files = discs("roms/psx/Sea/Voyage");
    files.extend(cartridges("roms/gba", "Hacks/"));
    let orbit = "roms/gba/media/Orbit (World) (Rev 1)";
    files.extend(named([
        ("roms/psx/Sea/Voyage.m3u", Text(BESIDE)),
        ("roms/psx/metadata.pegasus.txt", Text(PEGASUS_PSX)),
        ("roms/gba/metadata.pegasus.txt", Text(PEGASUS_GBA)),
        ("roms/psx/media/Sea/Voyage/boxFront.png", VOYAGE),
        (&format!("{orbit}/boxFront.png"), ORBIT),
        (&format!("{orbit}/screenshot.png"), Shows(SCREEN, Any)),
        (&format!("{orbit}/logo.png"), Shows(LOGO, Any)),
        (&format!("{orbit}/video.mp4"), Game(VIDEO.to_vec())),
    ]));
    files
}

/// RetroArch and Lakka: games where they are, playlists with whole paths, and a picture named
/// after the title in `Named_Boxarts` (retroarch.md).
fn retroarch(roms: &str, on_device: &str, lists: &str, thumbnails: &str) -> Vec<(String, Is)> {
    let (psx, gba) = ("Sony - PlayStation", "Nintendo - Game Boy Advance");
    let mut files = discs(&format!("{roms}/psx/Sea/Voyage"));
    files.extend(cartridges(&format!("{roms}/gba"), "Hacks/"));
    let path = |path: &str| format!("{on_device}/{path}");
    let voyage = path("psx/Sea/Voyage.m3u");
    let (drift, orbit) = (path("gba/Hacks/Drift.gba"), path("gba/Orbit (World) (Rev 1).gba"));
    let lists = [
        (format!("{lists}/{psx}.lpl"), lpl(psx, [(&voyage, "Voyage & Tide"), ("", "")])),
        (format!("{lists}/{gba}.lpl"), lpl(gba, [(&drift, "Drift"), (&orbit, "Orbit & Moon")])),
    ];
    // `Text` holds text that lives as long as the test.
    files.extend(lists.map(|(name, text)| (name, Text(text.leak()))));
    files.extend(named([
        (&format!("{roms}/psx/Sea/Voyage.m3u"), Text(BESIDE)),
        (&format!("{thumbnails}/{psx}/Named_Boxarts/Voyage _ Tide.png"), VOYAGE),
        (&format!("{thumbnails}/{gba}/Named_Boxarts/Orbit _ Moon.png"), ORBIT),
        // retroarch.md:159-161: screenshots in `Named_Snaps`, logos in `Named_Logos`.
        (&format!("{thumbnails}/{gba}/Named_Snaps/Orbit _ Moon.png"), Shows(SCREEN, Any)),
        (&format!("{thumbnails}/{gba}/Named_Logos/Orbit _ Moon.png"), Shows(LOGO, Any)),
    ]));
    files
}

/// launchbox.md: no line break at the end, and only the elements that have a value. No emulator,
/// because this LaunchBox has none yet. The IDs are the hash of the folder and the game.
const LAUNCHBOX_PSX: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n\
    <LaunchBox>\r\n  \
    <Game>\r\n    \
    <ApplicationPath>Games\\Sony Playstation\\Sea\\Voyage.m3u</ApplicationPath>\r\n    \
    <ID>2ea23b6a-cd73-85c7-b4c8-42c481f723f5</ID>\r\n    \
    <Platform>Sony Playstation</Platform>\r\n    \
    <Title>Voyage &amp; Tide</Title>\r\n    \
    <Favorite>true</Favorite>\r\n    \
    <ReleaseDate>1998-10-03</ReleaseDate>\r\n    \
    <SortTitle>Voyage</SortTitle>\r\n    \
    <StarRatingFloat>4</StarRatingFloat>\r\n  \
    </Game>\r\n\
    </LaunchBox>";
const LAUNCHBOX_GBA: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n\
    <LaunchBox>\r\n  \
    <Game>\r\n    \
    <ApplicationPath>Games\\Nintendo Game Boy Advance\\Hacks\\Drift.gba</ApplicationPath>\r\n    \
    <ID>04815615-c3c9-8db8-a49f-4fa0f3f3fd04</ID>\r\n    \
    <Platform>Nintendo Game Boy Advance</Platform>\r\n    \
    <Title>Drift</Title>\r\n  \
    </Game>\r\n  \
    <Game>\r\n    \
    <ApplicationPath>Games\\Nintendo Game Boy Advance\\Orbit (World) (Rev 1).gba</ApplicationPath>\r\n    \
    <ID>53d408f8-0089-8e16-95a1-56d9fb1d3804</ID>\r\n    \
    <Platform>Nintendo Game Boy Advance</Platform>\r\n    \
    <Title>Orbit &amp; Moon</Title>\r\n    \
    <Notes>A fictional racer.</Notes>\r\n    \
    <PlayTime>125</PlayTime>\r\n    \
    <Region>World</Region>\r\n    \
    <ReleaseDate>1998-04-12</ReleaseDate>\r\n  \
    </Game>\r\n\
    </LaunchBox>";
const LAUNCHBOX_PLATFORMS: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  \
    <Platform>\r\n    <Name>Nintendo Game Boy Advance</Name>\r\n  </Platform>\r\n  \
    <Platform>\r\n    <Name>Sony Playstation</Name>\r\n  </Platform>\r\n</LaunchBox>";
const LAUNCHBOX_PARENTS: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n  \
    <Parent>\r\n    <PlatformName>Nintendo Game Boy Advance</PlatformName>\r\n  </Parent>\r\n  \
    <Parent>\r\n    <PlatformName>Sony Playstation</PlatformName>\r\n  </Parent>\r\n</LaunchBox>";

fn expected(target: &str) -> Vec<(String, Is)> {
    match target {
        // arkos-family.md: the games' partition is the root.
        "arkos" | "darkos" | "darkosre" => beside_the_games("", ARKOS_PSX, ARKOS_GBA, true),
        // arkos-family.md: AmberELEC ships its filter for listed discs off, and knows `sortname`.
        // Its EmulationStation skips dot folders too (`SystemData.cpp` at e3846751).
        "amberelec" => beside_the_games("", BATOCERA_PSX, BATOCERA_GBA_ALL, true),
        // The card names only the root. Tags as Batocera's. Its EmulationStation hides listed
        // discs by default (`RemoveMultiDiskContent` in `Settings.cpp` at 3de652c), and the
        // `es_settings.cfg` that EmuELEC ships at 7051dda doesn't turn it off.
        "emuelec" => beside_the_games("", BATOCERA_PSX, BATOCERA_GBA_ALL, false),
        // arkos-family.md: `roms/`, and listed discs are hidden by default.
        "rocknix" => beside_the_games("roms/", BATOCERA_PSX, BATOCERA_GBA_ALL, false),
        "knulli" => beside_the_games("roms/", KNULLI_PSX, BATOCERA_GBA_ALL, false),
        "recalbox-9" => recalbox("thumbnail", false),
        "recalbox-10.0" => recalbox("thumbnail", true),
        "recalbox-10.1" => recalbox("box", true),
        // retrobat.md: the tags, media and discs of Batocera.
        "retrobat" => beside_the_games("roms/", BATOCERA_PSX, BATOCERA_GBA_ALL, false),
        // emulationstation-retropie.md: `~/RetroPie/roms`, and no `gametime`, `lang` or `region`.
        "retropie" => {
            let mut files = beside_the_games("RetroPie/roms/", RETROPIE_PSX, ARKOS_GBA, true);
            files.extend(named([("RetroPie/roms/psx/images/Sea/Voyage-image.png", VOYAGE)]));
            files
        }
        "es-de-macos" | "es-de-windows" => {
            es_de("ROMs", "ES-DE/gamelists", "ES-DE/downloaded_media")
        }
        "emudeck" => es_de(
            "Emulation/roms",
            "Emulation/storage/es-de/gamelists",
            "Emulation/tools/downloaded_media",
        ),
        "emudeck-windows" => es_de(
            "Emulation/roms",
            "Emulation/storage/es-de/gamelists",
            "Emulation/storage/downloaded_media",
        ),
        "retrodeck" => {
            es_de("retrodeck/roms", "retrodeck/ES-DE/gamelists", "retrodeck/ES-DE/downloaded_media")
        }
        // launchers.md: ES-DE's folders, and the picture of a playlist named after its stem.
        "folders" => {
            let mut files = discs("roms/psx/Sea/Voyage");
            files.extend(cartridges("roms/gba", "Hacks/"));
            files.extend(named([
                ("roms/psx/Sea/Voyage.m3u", Text(BESIDE)),
                ("media/psx/covers/Sea/Voyage.png", VOYAGE),
                ("media/gba/covers/Orbit (World) (Rev 1).png", ORBIT),
                // folders.toml: the vault's own folder names.
                ("media/gba/screenshots/Orbit (World) (Rev 1).png", Shows(SCREEN, Any)),
                ("media/gba/logos/Orbit (World) (Rev 1).png", Shows(LOGO, Any)),
                ("media/gba/videos/Orbit (World) (Rev 1).mp4", Game(VIDEO.to_vec())),
            ]));
            files
        }
        // other-desktop.md: only games, in a folder that people drag into the window. OpenEmu
        // skips hidden folders, and would take a visible disc for a game of its own.
        "openemu" => {
            let mut files = discs("roms/psx/Sea/.multi-disc/Voyage");
            files.extend(cartridges("roms/gba", "Hacks/"));
            files.extend(named([("roms/psx/Sea/Voyage.m3u", Text(HIDDEN))]));
            files
        }
        // other-android.md: only games. Nothing says that these look into subfolders.
        "beacon" | "console-launcher" | "reset-collection" | "retroframe" | "rglauncher" => {
            let mut files = discs("ROMs/psx/Voyage");
            files.extend(cartridges("ROMs/gba", ""));
            files.extend(named([("ROMs/psx/Voyage.m3u", Text(BESIDE))]));
            files
        }
        // other-android.md: only games. Lemuroid compares the lines of a playlist with bare file
        // names, and NeoStation makes a folder for each game with discs, with the playlist in it.
        "lemuroid" | "neostation" => {
            let mut files = discs("ROMs/psx/Sea/Voyage");
            files.extend(cartridges("ROMs/gba", "Hacks/"));
            files.extend(named([("ROMs/psx/Sea/Voyage/Voyage.m3u", Text(SLOW_DISCS))]));
            files
        }
        // onion.md: the stock firmware reads the same list. PNG of at most 250 x 360
        // (onion.md:106, 146).
        "miyoo-stock" => {
            let mut files = flat_handheld(".multi-disc/Voyage", HIDDEN, Within(250, 360));
            files.extend(named([
                ("Roms/PS/miyoogamelist.xml", Text(ONION_PSX)),
                ("Roms/GBA/miyoogamelist.xml", Text(ONION_GBA)),
            ]));
            files
        }
        // spruce-allium.md: titles only in alias files, which the card doesn't have.
        // PNG, no size (spruce-allium.md:116).
        "koriki" => flat_handheld(".multi-disc/Voyage", HIDDEN, Any),
        // garlic-anbernic-stock.md: no list, and discs in a folder beside the playlist. GarlicOS
        // has a 640 x 480 canvas with the cover fitted into 340 x 480. Which half it sits in is
        // not checked: it is centred (a known limit). Anbernic stock stretches every picture to
        // 4:3, so a cover is letterboxed onto a 4:3 canvas of 320 x 240 (lines 86-90).
        "garlicos" => flat_handheld("Voyage", BESIDE, Canvas((640, 480), (340, 480))),
        "anbernic-stock" => flat_handheld("Voyage", BESIDE, Canvas((320, 240), (320, 240))),
        "trimui" | "crossmix" => trimui(),
        // spruce-allium.md: subfolders stay, with their pictures below `Imgs`. Allium's own
        // patterns name PlayStation `PSX` first. Allium's pictures are 250 px wide (line 115);
        // spruceOS gives no size.
        "spruceos" | "allium" => {
            let (ps, psx, gba, fit) = match target {
                "spruceos" => ("PS", SPRUCE_PSX, SPRUCE_GBA, Any),
                _ => ("PSX", ALLIUM_PSX, ALLIUM_GBA, Within(250, u32::MAX)),
            };
            let list = if target == "spruceos" { "miyoogamelist.xml" } else { "gamelist.xml" };
            let mut files = discs(&format!("Roms/{ps}/Sea/.multi-disc/Voyage"));
            files.extend(cartridges("Roms/GBA", "Hacks/"));
            files.extend(named([
                (&format!("Roms/{ps}/Sea/Voyage.m3u"), Text(HIDDEN)),
                (&format!("Roms/{ps}/{list}"), Text(psx)),
                (&format!("Roms/GBA/{list}"), Text(gba)),
                (&format!("Roms/{ps}/Imgs/Sea/Voyage.png"), Shows(ALTERNATE, fit)),
                ("Roms/GBA/Imgs/Orbit (World) (Rev 1).png", Shows(BLUE, fit)),
            ]));
            files
        }
        // MyMinUI: `Imgs/<name>.png`, and nested folders lose their art, so they are flat.
        "myminui" => minui_fork("", ["Imgs/Voyage.png", "Imgs/Orbit (World) (Rev 1).png"], ""),
        // NextUI: `.media/<name without its last extension>.png` beside the entry.
        "nextui" => minui_fork(
            "Sea/",
            ["Sea/.media/Voyage.png", ".media/Orbit (World) (Rev 1).png"],
            "Hacks/",
        ),
        // PakUI: `.res/<whole file name>.png`.
        "pakui" => minui_fork(
            "Sea/",
            ["Sea/.res/Voyage.png", ".res/Orbit (World) (Rev 1).gba.png"],
            "Hacks/",
        ),
        // other-android.md, "Cannoli": bare tags, flat pictures in `Art/<TAG>`, no title for a
        // game that is a folder, and `.nomedia` (android-platform.md).
        "cannoli" => {
            let mut files = discs("Roms/PS/Voyage");
            files.extend(cartridges("Roms/GBA", ""));
            files.extend(named([
                ("Roms/PS/Voyage/Voyage.m3u", Text(SLOW_DISCS)),
                ("Roms/GBA/map.txt", Text(MAP_GBA)),
                ("Art/PS/Voyage.png", VOYAGE),
                ("Art/GBA/Orbit (World) (Rev 1).png", ORBIT),
                ("Art/.nomedia", Text("")),
            ]));
            files
        }
        "retroarch-linux" => retroarch(
            "ROMs",
            "/home/ada/ROMs",
            ".config/retroarch/playlists",
            ".config/retroarch/thumbnails",
        ),
        "retroarch-flatpak" => {
            let config = ".var/app/org.libretro.RetroArch/config/retroarch";
            retroarch(
                "ROMs",
                "/home/ada/ROMs",
                &format!("{config}/playlists"),
                &format!("{config}/thumbnails"),
            )
        }
        // Playlists in Documents, pictures in Application Support.
        "retroarch-macos" => retroarch(
            "ROMs",
            "/home/ada/ROMs",
            "Documents/RetroArch/playlists",
            "Library/Application Support/RetroArch/thumbnails",
        ),
        "retroarch-android" => {
            let mut files = retroarch(
                "ROMs",
                "/storage/1A2B-3C4D/ROMs",
                "RetroArch/playlists",
                "RetroArch/thumbnails",
            );
            files.extend(named([("RetroArch/thumbnails/.nomedia", Text(""))]));
            files
        }
        // Everything on `/storage`.
        "lakka" => retroarch("roms", "/storage/roms", "playlists", "thumbnails"),
        // Tab-separated path, title and CRC32, and only `Named_Snaps` is shown.
        "ludo" => {
            let (psx, gba) = ("Sony - PlayStation", "Nintendo - Game Boy Advance");
            let data = ".local/share/ludo";
            let mut files = discs("ROMs/psx/Sea/Voyage");
            files.extend(cartridges("ROMs/gba", "Hacks/"));
            files.extend(named([
                ("ROMs/psx/Sea/Voyage.m3u", Text(BESIDE)),
                (
                    &format!("{data}/playlists/{psx}.csv"),
                    Text("/home/ada/ROMs/psx/Sea/Voyage.m3u\tVoyage & Tide\t0\n"),
                ),
                (
                    &format!("{data}/playlists/{gba}.csv"),
                    Text(
                        "/home/ada/ROMs/gba/Hacks/Drift.gba\tDrift\t0\n\
                         /home/ada/ROMs/gba/Orbit (World) (Rev 1).gba\tOrbit & Moon\t0\n",
                    ),
                ),
                (&format!("{data}/thumbnails/{psx}/Named_Snaps/Voyage _ Tide.png"), VOYAGE),
                (&format!("{data}/thumbnails/{gba}/Named_Snaps/Orbit _ Moon.png"), ORBIT),
            ]));
            files
        }
        // daijisho.md: ES-DE's folders for the games, and beside them one folder for each console
        // with its list and flat folders of pictures. No logo and no video. At most 512 pixels
        // (media.md, Target limits).
        "daijisho" => {
            let mut files = discs("ROMs/psx/Sea/Voyage");
            files.extend(cartridges("ROMs/gba", "Hacks/"));
            let (psx, gba) = ("Daijisho-import/psx", "Daijisho-import/gba");
            let orbit = "Orbit (World) (Rev 1).png";
            files.extend(named([
                ("ROMs/psx/Sea/Voyage.m3u", Text(BESIDE)),
                (&format!("{psx}/gamelist.xml"), Text(DAIJISHO_PSX)),
                (&format!("{gba}/gamelist.xml"), Text(DAIJISHO_GBA)),
                (&format!("{psx}/box-art/Voyage.png"), Shows(ALTERNATE, Within(512, 512))),
                (&format!("{gba}/box-art/{orbit}"), Shows(BLUE, Within(512, 512))),
                (&format!("{gba}/screenshots/{orbit}"), Shows(SCREEN, Within(512, 512))),
            ]));
            files
        }
        // steam-srm.md: one list for the Manual parser in EmuDeck's folders, and the pictures
        // named after the titles in it, in Steam's sizes. RetroArch opens the playlist, so
        // the discs are beside it.
        "steam-rom-manager" => {
            let mut files = discs("Emulation/roms/psx/Sea/Voyage");
            files.extend(cartridges("Emulation/roms/gba", "Hacks/"));
            let art = "Emulation/steam-rom-manager";
            let tall = Canvas((600, 900), (600, 900));
            files.extend(named([
                ("Emulation/roms/psx/Sea/Voyage.m3u", Text(BESIDE)),
                (&format!("{art}/manifests/retro-vault-sync.json"), Text(STEAM_LIST)),
                (&format!("{art}/tall/Voyage & Tide.png"), Shows(ALTERNATE, tall)),
                (&format!("{art}/tall/Orbit & Moon.png"), Shows(BLUE, tall)),
                (
                    &format!("{art}/long/Orbit & Moon.png"),
                    Shows(SCREEN, Canvas((920, 430), (920, 430))),
                ),
                (&format!("{art}/logo/Orbit & Moon.png"), Shows(LOGO, Any)),
            ]));
            files
        }
        // other-desktop.md: a list and a `Media` folder for each console. `Artwork1` to
        // `Artwork4` have no fixed meaning; the rule file names what goes there.
        "hyperspin" => {
            let (psx, gba) = ("Sony PlayStation", "Nintendo Game Boy Advance");
            let orbit = |folder: &str| format!("Media/{gba}/{folder}/Orbit (World) (Rev 1)");
            let mut files = discs(&format!("Roms/{psx}/Voyage"));
            files.extend(cartridges(&format!("Roms/{gba}"), ""));
            files.extend(named([
                (&format!("Roms/{psx}/Voyage.m3u"), Text(BESIDE)),
                (&format!("Databases/{psx}/{psx}.xml"), Text(HYPERSPIN_PSX)),
                (&format!("Databases/{gba}/{gba}.xml"), Text(HYPERSPIN_GBA)),
                (&format!("Databases/{psx}/favorites.txt"), Text("Voyage\n")),
                (&format!("Media/{psx}/Images/Artwork1/Voyage.png"), VOYAGE),
                (&format!("{}.png", orbit("Images/Artwork1")), ORBIT),
                (&format!("{}.png", orbit("Images/Artwork3")), Shows(SCREEN, Any)),
                (&format!("{}.png", orbit("Images/Wheel")), Shows(LOGO, Any)),
                (&format!("{}.mp4", orbit("Video")), Game(VIDEO.to_vec())),
            ]));
            files
        }
        // other-desktop.md: folders for Auto Import and the types of its override folders.
        // There is no file for titles, and the database is private.
        "hyperspin-2" => {
            let (psx, gba) = ("Sony PlayStation", "Nintendo Game Boy Advance");
            let orbit = |folder: &str| format!("Media/{gba}/{folder}/Orbit (World) (Rev 1)");
            let mut files = discs(&format!("Roms/{psx}/Voyage"));
            files.extend(cartridges(&format!("Roms/{gba}"), ""));
            files.extend(named([
                (&format!("Roms/{psx}/Voyage.m3u"), Text(BESIDE)),
                (&format!("Media/{psx}/Boxes - 2D/Voyage.png"), VOYAGE),
                (&format!("{}.png", orbit("Boxes - 2D")), ORBIT),
                (&format!("{}.png", orbit("Snaps - Gameplay")), Shows(SCREEN, Any)),
                (&format!("{}.png", orbit("Logos - Game")), Shows(LOGO, Any)),
                (&format!("{}.mp4", orbit("Video Snaps")), Game(VIDEO.to_vec())),
            ]));
            files
        }
        // other-desktop.md: HyperSpin's list in `meta`, and everything else in the folder of the
        // collection. The settings and the menu are what RetroFE's source reads.
        "retrofe" => {
            let (psx, gba) = ("Sony PlayStation", "Nintendo Game Boy Advance");
            let own = |name: &str, path: &str| format!("collections/{name}/{path}");
            let art =
                |folder: &str| own(gba, &format!("medium_artwork/{folder}/Orbit (World) (Rev 1)"));
            let mut files = discs(&own(psx, "roms/Voyage"));
            files.extend(cartridges(&own(gba, "roms"), ""));
            files.extend(named([
                (
                    "collections/Main/menu.txt",
                    Text("Nintendo Game Boy Advance\nSony PlayStation\n"),
                ),
                (&own(psx, "roms/Voyage.m3u"), Text(BESIDE)),
                (&own(psx, "settings.conf"), Text(RETROFE_PSX)),
                (&own(gba, "settings.conf"), Text(RETROFE_GBA)),
                (&own(psx, "playlists/favorites.txt"), Text("Voyage\n")),
                (&format!("meta/hyperlist/{psx}.xml"), Text(HYPERSPIN_PSX)),
                (&format!("meta/hyperlist/{gba}.xml"), Text(HYPERSPIN_GBA)),
                (&own(psx, "medium_artwork/artwork_front/Voyage.png"), VOYAGE),
                (&format!("{}.png", art("artwork_front")), ORBIT),
                (&format!("{}.png", art("screenshot")), Shows(SCREEN, Any)),
                (&format!("{}.png", art("logo")), Shows(LOGO, Any)),
                (&format!("{}.mp4", art("video")), Game(VIDEO.to_vec())),
                (&format!("{}.txt", art("story")), Text("A fictional racer.\n")),
            ]));
            files
        }
        // launchbox.md: the names, folders and elements of LaunchBox. A picture has the title and
        // a number, and `&` is allowed in its name.
        "launchbox" => {
            let (psx, gba) = ("Sony Playstation", "Nintendo Game Boy Advance");
            let mut files = discs(&format!("Games/{psx}/Sea/Voyage"));
            files.extend(cartridges(&format!("Games/{gba}"), "Hacks/"));
            files.extend(named([
                (&format!("Games/{psx}/Sea/Voyage.m3u"), Text(BESIDE)),
                (&format!("Data/Platforms/{psx}.xml"), Text(LAUNCHBOX_PSX)),
                (&format!("Data/Platforms/{gba}.xml"), Text(LAUNCHBOX_GBA)),
                ("Data/Platforms.xml", Text(LAUNCHBOX_PLATFORMS)),
                ("Data/Parents.xml", Text(LAUNCHBOX_PARENTS)),
                (&format!("Images/{psx}/Box - Front/Voyage & Tide-01.png"), VOYAGE),
                (&format!("Images/{gba}/Box - Front/Orbit & Moon-01.png"), ORBIT),
                (
                    &format!("Images/{gba}/Screenshot - Gameplay/Orbit & Moon-01.png"),
                    Shows(SCREEN, Any),
                ),
                (&format!("Images/{gba}/Clear Logo/Orbit & Moon-01.png"), Shows(LOGO, Any)),
                (&format!("Videos/{gba}/Orbit & Moon-01.mp4"), Game(VIDEO.to_vec())),
            ]));
            files
        }
        // other-desktop.md: a line per game by the name of its file, artwork by the same name
        // below a folder for each label, and the favourites in a tag file. The program doesn't
        // look into subfolders, so Drift moves up.
        "attract-mode" | "attract-mode-plus" => {
            let mut files = discs("roms/psx/Voyage");
            files.extend(cartridges("roms/gba", ""));
            files.extend(named([
                ("roms/psx/Voyage.m3u", Text(BESIDE)),
                ("romlists/psx.txt", Text(ATTRACT_PSX)),
                ("romlists/psx.tag", Text("Voyage;psx\n")),
                ("romlists/gba.txt", Text(ATTRACT_GBA)),
                ("emulators/psx.cfg", Text(ATTRACT_PSX_EMULATOR)),
                ("emulators/gba.cfg", Text(ATTRACT_GBA_EMULATOR)),
                ("scraper/gba/overview/Orbit (World) (Rev 1).txt", Text("A fictional racer.\n")),
                ("artwork/psx/flyer/Voyage.png", VOYAGE),
                ("artwork/gba/flyer/Orbit (World) (Rev 1).png", ORBIT),
                ("artwork/gba/snap/Orbit (World) (Rev 1).png", Shows(SCREEN, Any)),
                ("artwork/gba/snap/Orbit (World) (Rev 1).mp4", Game(VIDEO.to_vec())),
                ("artwork/gba/wheel/Orbit (World) (Rev 1).png", Shows(LOGO, Any)),
            ]));
            files
        }
        "pegasus" | "pegasus-android" => pegasus(),
        // romm.md: structure A, with the media folders beside the games.
        "romm" => {
            let mut files = discs("roms/psx/Voyage");
            files.extend(cartridges("roms/gba", ""));
            files.extend(named([
                ("roms/psx/Voyage/Voyage.m3u", Text(SLOW_DISCS)),
                ("roms/psx/gamelist.xml", Text(ROMM_PSX)),
                ("roms/gba/gamelist.xml", Text(ROMM_GBA)),
                ("roms/psx/covers/Voyage.png", VOYAGE),
                ("roms/gba/covers/Orbit (World) (Rev 1).png", ORBIT),
                ("roms/gba/screenshots/Orbit (World) (Rev 1).png", Shows(SCREEN, Any)),
                ("roms/gba/marquees/Orbit (World) (Rev 1).png", Shows(LOGO, Any)),
                ("roms/gba/videos/Orbit (World) (Rev 1).mp4", Game(VIDEO.to_vec())),
            ]));
            files
        }
        other => panic!("{other} has no tree from its card"),
    }
}

/// The library of `devices.rs`, with a screenshot, a logo and a video beside Orbit's cover.
fn sent_with_more(target: &str) -> TempDir {
    let (dir, vault) = vault();
    let orbit = game(&vault, "Orbit & Moon").id;
    let more = [
        (MediaType::Screenshot, "shot.png", fixtures::png(320, 240, SCREEN)),
        (MediaType::Logo, "logo.png", fixtures::png(400, 150, LOGO)),
        (MediaType::Video, "clip.mp4", VIDEO.to_vec()),
    ];
    for (kind, name, bytes) in more {
        let file = dir.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        engine::media::add(&vault, orbit, kind, &file, &()).unwrap();
    }
    let card = tempfile::tempdir().unwrap();
    export(&vault, &request(&vault, target, card.path()));
    card
}

/// `devices.rs` has the trees of these, with every picture's size.
const IN_DEVICES: [&str; 7] =
    ["es-de-linux", "es-de-android", "retroarch-windows", "batocera", "onion", "minui", "muos"];

#[test]
fn every_target_writes_the_folders_lists_and_pictures_of_its_research_card() {
    let targets = formats::rules::all().iter().filter(|t| !IN_DEVICES.contains(&t.id.as_str()));
    let targets: Vec<&str> = targets.map(|target| target.id.as_str()).collect();
    assert_eq!(targets.len() + IN_DEVICES.len(), 62, "every target has a tree");
    std::thread::scope(|scope| {
        for group in targets.chunks(4) {
            scope.spawn(move || {
                for target in group {
                    eprintln!("{target}");
                    assert_files(sent_with_more(target).path(), expected(target));
                }
            });
        }
    });
}

/// KNULLI finds games in `roms/<system>/` and one folder below, and nothing deeper (knulli.md:81). A game two folders deep goes one folder up, with its list entry.
#[test]
fn knulli_gets_a_game_two_folders_deep_one_folder_higher_up() {
    let home = tempfile::tempdir().unwrap();
    let files: [(&str, &[u8]); 2] = [
        ("ROMs/gba/Hacks/Old/Glide.gba", &fixtures::rom::gba(23)),
        ("ES-DE/settings/es_settings.xml", b""),
    ];
    fixtures::tree(home.path(), &files);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempfile::tempdir().unwrap();
    let report = export(&vault, &request(&vault, "knulli", card.path()));
    assert_eq!(report.notices, [Notice::Flattened { games: 1, depth: 1 }]);
    let list = "<?xml version=\"1.0\"?>\n<gameList>\n\t<game>\n\t\t<path>./Hacks/Glide.gba</path>\n\t\t<name>Glide</name>\n\t</game>\n</gameList>\n";
    assert_files(
        card.path(),
        named([
            ("roms/gba/Hacks/Glide.gba", Game(fixtures::rom::gba(23))),
            ("roms/gba/gamelist.xml", Text(list)),
        ])
        .collect(),
    );
}

fn same_names(plan: &engine::export::Plan) -> Vec<(&str, usize)> {
    let warnings = plan.checks.warnings.iter();
    let warnings = warnings.filter(|warning| warning.cause == Cause::SameName);
    warnings.map(|warning| (&*warning.system, warning.games.len())).collect()
}

/// Without a picture there is nothing to show for the wrong game.
#[test]
fn games_with_one_name_are_a_warning_only_for_a_picture_that_goes_along() {
    let home = tempfile::tempdir().unwrap();
    let covers = "ES-DE/downloaded_media";
    let cover = fixtures::png(30, 40, BLUE);
    let files: [(&str, &[u8]); 11] = [
        ("ES-DE/settings/es_settings.xml", b""),
        ("ES-DE/gamelists/gba/gamelist.xml", b"<gameList></gameList>"),
        // Each pair differs in its folder and file type, so both keep their names.
        ("ROMs/gba/Moss.gba", &fixtures::rom::gba(1)),
        ("ROMs/gba/Hacks/Moss.agb", &fixtures::rom::gba(2)),
        ("ROMs/gba/Kite.gba", &fixtures::rom::gba(3)),
        ("ROMs/gba/Hacks/Kite.agb", &fixtures::rom::gba(4)),
        ("ROMs/gba/Orbit.gba", &fixtures::rom::gba(5)),
        ("ROMs/gba/Orbit.agb", &fixtures::rom::gba(6)),
        ("ROMs/gba/Tide.gba", &fixtures::rom::gba(7)),
        (&format!("{covers}/gba/covers/Hacks/Moss.png"), &cover),
        (&format!("{covers}/gba/covers/Tide.png"), &cover),
    ];
    fixtures::tree(home.path(), &files);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempfile::tempdir().unwrap();
    let mut request = request(&vault, "daijisho", card.path());
    assert_eq!(same_names(&plan_export(&vault, &request)), [("gba", 2)], "the two of Moss");
    request.without = MediaType::ALL.to_vec();
    assert_eq!(same_names(&plan_export(&vault, &request)), []);

    // The same folder, but another file type.
    let cover = home.path().join("ES-DE/downloaded_media/gba/covers/Tide.png");
    engine::media::add(&vault, game(&vault, "Kite").id, MediaType::Cover, &cover, &()).unwrap();
    request.without.clear();
    assert_eq!(same_names(&plan_export(&vault, &request)), [("gba", 4)]);
}

/// Allium looks for a picture by the game's subfolder and name (allium.md), so a hack in another
/// folder has its own and a game of another type hasn't. Batocera's list names each game's picture.
#[test]
fn only_games_that_a_launcher_cannot_tell_apart_are_a_warning() {
    let home = tempfile::tempdir().unwrap();
    let covers = "ES-DE/downloaded_media/gba/covers";
    let cover = fixtures::png(30, 40, BLUE);
    let files: [(&str, &[u8]); 8] = [
        ("ES-DE/settings/es_settings.xml", b""),
        ("ES-DE/gamelists/gba/gamelist.xml", b"<gameList></gameList>"),
        ("ROMs/gba/Moss.gba", &fixtures::rom::gba(1)),
        ("ROMs/gba/Hacks/Moss.agb", &fixtures::rom::gba(2)),
        ("ROMs/gba/Orbit.gba", &fixtures::rom::gba(3)),
        ("ROMs/gba/Orbit.agb", &fixtures::rom::gba(4)),
        (&format!("{covers}/Moss.png"), &cover),
        (&format!("{covers}/Orbit.png"), &cover),
    ];
    fixtures::tree(home.path(), &files);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempfile::tempdir().unwrap();
    for (target, warned) in
        [("daijisho", vec![("gba", 4)]), ("allium", vec![("gba", 2)]), ("batocera", vec![])]
    {
        let plan = plan_export(&vault, &request(&vault, target, card.path()));
        assert_eq!(same_names(&plan), warned, "{target}");
    }
}

/// muOS keeps the pictures of all arcade consoles in one folder (muos.md, Media).
#[test]
fn muos_warns_about_two_consoles_that_share_the_folder_of_a_picture() {
    let home = tempfile::tempdir().unwrap();
    let art = "ES-DE/downloaded_media";
    let files: [(&str, &[u8]); 7] = [
        ("ES-DE/settings/es_settings.xml", b""),
        ("ES-DE/gamelists/mame/gamelist.xml", b"<gameList></gameList>"),
        ("ROMs/fbneo/alpha.zip", &fixtures::zip(&[("alpha.1", b"one")])),
        ("ROMs/mame/alpha.zip", &fixtures::zip(&[("alpha.1", b"two")])),
        ("ROMs/mame/beta.zip", &fixtures::zip(&[("beta.1", b"three")])),
        (&format!("{art}/mame/covers/alpha.png"), &fixtures::png(30, 40, BLUE)),
        (&format!("{art}/mame/covers/beta.png"), &fixtures::png(30, 40, SCREEN)),
    ];
    fixtures::tree(home.path(), &files);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempfile::tempdir().unwrap();
    let plan = plan_export(&vault, &request(&vault, "muos", card.path()));
    let mut warned = same_names(&plan);
    warned.sort_unstable();
    assert_eq!(warned, [("fbneo", 1), ("mame", 1)], "{:?}", plan.checks);
}

/// Daijisho binds a picture to the file name alone (daijisho.md, At a glance). A second cartridge
/// with the same name has a number since it is in the vault, so it keeps its own picture. The files
/// of a disc image find each other by name, so those get no number.
#[test]
fn daijisho_warns_about_two_games_with_one_file_name_in_different_folders() {
    let home = tempfile::tempdir().unwrap();
    let covers = "ES-DE/downloaded_media";
    let disc = |seed| fixtures::disc::raw(&fixtures::disc::ps1(seed, "ABCD_000.01"), 2);
    let sheet = b"[CloneCD]\r\nVersion=3\r\n";
    let files: [(&str, &[u8]); 12] = [
        ("ES-DE/gamelists/gba/gamelist.xml", b"<gameList></gameList>"),
        ("ROMs/gba/Glide.gba", &fixtures::rom::gba(23)),
        ("ROMs/gba/Hacks/Glide.gba", &fixtures::rom::gba(24)),
        ("ROMs/psx/Tide.ccd", sheet),
        ("ROMs/psx/Tide.img", &disc(25)),
        ("ROMs/psx/Hacks/Tide.ccd", sheet),
        ("ROMs/psx/Hacks/Tide.img", &disc(26)),
        (&format!("{covers}/gba/covers/Glide.png"), &fixtures::png(30, 40, BLUE)),
        (&format!("{covers}/gba/covers/Hacks/Glide.png"), &fixtures::png(30, 40, SCREEN)),
        (&format!("{covers}/psx/covers/Tide.png"), &fixtures::png(30, 40, BLUE)),
        (&format!("{covers}/psx/covers/Hacks/Tide.png"), &fixtures::png(30, 40, SCREEN)),
        ("ES-DE/settings/es_settings.xml", b""),
    ];
    fixtures::tree(home.path(), &files);
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempfile::tempdir().unwrap();
    let warned = |target| {
        let plan = plan_export(&vault, &request(&vault, target, card.path()));
        assert_eq!(plan.included().count(), 4, "all games go along");
        let warnings = plan.checks.warnings.into_iter();
        let warnings = warnings.filter(|warning| warning.cause == Cause::SameName);
        warnings.map(|warning| (warning.system, warning.games.len())).collect::<Vec<_>>()
    };
    assert_eq!(warned("es-de-android"), [], "it has pictures in subfolders");
    assert_eq!(warned("daijisho"), [("psx".to_string(), 2)]);

    let report = export(&vault, &request(&vault, "daijisho", card.path()));
    let art = |file: &str| card.path().join("Daijisho-import").join(file).is_file();
    assert!(art("gba/box-art/Glide.png") && art("gba/box-art/Glide (2).png"));
    let left: Vec<_> = report.skipped.iter().filter_map(|item| item.path.as_deref()).collect();
    assert_eq!(left, ["Daijisho-import/psx/box-art/Tide.png"], "the second game's own cover");
}

#[test]
fn daijisho_report_names_the_details_and_media_that_stay_behind() {
    let (_dir, vault) = vault();
    let orbit = game(&vault, "Orbit & Moon").id;
    for (field, value) in [(Field::Rating, "0.8"), (Field::Players, "1-4")] {
        vault.catalog.edit(&[orbit], field, &Edit::Set(value.into())).unwrap();
    }
    let more = [(MediaType::Video, "clip.mp4", VIDEO), (MediaType::Manual, "book.pdf", b"%PDF-1")];
    let files = tempfile::tempdir().unwrap();
    for (kind, name, bytes) in more {
        let file = files.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        engine::media::add(&vault, orbit, kind, &file, &()).unwrap();
    }
    let card = tempfile::tempdir().unwrap();
    let report = export(&vault, &request(&vault, "daijisho", card.path()));
    for text in [
        "1 edited rating won't show.",
        "1 edited number of players won't show.",
        "1 game has a video that won't show.",
        "1 game has a manual that won't show.",
    ] {
        assert!(names(&report, text), "{text} in {:?}", report.losses);
    }
}
