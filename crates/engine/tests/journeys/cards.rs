//! The library of `devices.rs` on every other target. Each tree is written out by hand from the
//! target's research card in `files/retro-gaming/cards`: its folders, list and list format,
//! picture folders and file names. The card is named above each target.

use crate::devices::*;
use Is::{Shows, Text};

const SLOW_DISCS: &str = "D1/Day.cue\nD2/Night.cue\n";
const BESIDE: &str = "Voyage/D1/Day.cue\nVoyage/D2/Night.cue\n";
pub const HIDDEN: &str = ".multi-disc/Voyage/D1/Day.cue\n.multi-disc/Voyage/D2/Night.cue\n";
const MAP_PSX: &str = "Voyage\tVoyage & Tide\n";
const MAP_GBA: &str = "Orbit (World) (Rev 1).gba\tOrbit & Moon\n";
const ORBIT: Is = Shows(BLUE);
const VOYAGE: Is = Shows(ALTERNATE);

/// No `sortname`, `region`, `lang` or `gametime` (arkos-family.md). Discs need no `hidden`
/// entries: they are in a folder whose name starts with a dot, which EmulationStation never
/// lists, while ArkOS lists the discs and their folder otherwise (arkos-family.md, Multi-disc;
/// `SystemData.cpp` and `FolderData.cpp` of EmulationStation-fcamod at 189b9f8).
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
		<thumbnail>./images/Orbit (World) (Rev 1)-thumb.png</thumbnail>
	</game>
</gameList>
"#;

/// KNULLI knows no `sortname` (knulli.md).
const KNULLI_PSX: &str = r#"<?xml version="1.0"?>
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

/// RetroPie shows `image` and no `thumbnail`, so the cover is in both. Its discs are in a dot
/// folder, because `hidden` works only in kiosk mode (`FileData.cpp`,
/// `DetailedGameListView.cpp`, `SystemData.cpp` and `FileFilterIndex.cpp` of RetroPie's
/// EmulationStation at 39918a6; emulationstation-retropie.md, Media and Multi-disc).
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

const RETROPIE_GBA: &str = r#"<?xml version="1.0"?>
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
	</game>
</gameList>
"#;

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
    files.extend(named([
        (&format!("{root}psx/Sea/Voyage.m3u"), Text(playlist)),
        (&format!("{root}psx/gamelist.xml"), Text(psx)),
        (&format!("{root}gba/gamelist.xml"), Text(gba)),
        (&format!("{root}psx/images/Sea/Voyage-thumb.png"), VOYAGE),
        (&format!("{root}gba/images/Orbit (World) (Rev 1)-thumb.png"), ORBIT),
    ]));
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
    ]));
    files
}

/// Firmwares of the Miyoo and Anbernic handhelds: `Roms/<SYS>` with Onion's names, flat
/// folders, and `Imgs/<stem>.png` beside the games (onion.md, garlic-anbernic-stock.md).
fn flat_handheld(discs_in: &str, playlist: &'static str) -> Vec<(String, Is)> {
    let mut files = discs(&format!("Roms/PS/{discs_in}"));
    files.extend(cartridges("Roms/GBA", ""));
    files.extend(named([
        ("Roms/PS/Voyage.m3u", Text(playlist)),
        ("Roms/PS/Imgs/Voyage.png", VOYAGE),
        ("Roms/GBA/Imgs/Orbit (World) (Rev 1).png", ORBIT),
    ]));
    files
}

/// TrimUI and CrossMix: art in `Imgs/<SYS>` at the root, found by the stem alone (trimui.md).
fn trimui() -> Vec<(String, Is)> {
    let mut files = discs("Roms/PS/Sea/.multi-disc/Voyage");
    files.extend(cartridges("Roms/GBA", "Hacks/"));
    files.extend(named([
        ("Roms/PS/Sea/Voyage.m3u", Text(HIDDEN)),
        ("Imgs/PS/Voyage.png", VOYAGE),
        ("Imgs/GBA/Orbit (World) (Rev 1).png", ORBIT),
    ]));
    files
}

/// MinUI's forks: tagged folders, a game's folder with its own playlist, and `map.txt` for
/// titles. `art` gives the picture's place for the game in `Sea` and for Orbit
/// (minui-nextui.md).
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
    ]));
    files
}

fn expected(target: &str) -> Vec<(String, Is)> {
    match target {
        // arkos-family.md: the games' partition is the root.
        "arkos" | "darkos" | "darkosre" => beside_the_games("", ARKOS_PSX, ARKOS_GBA, true),
        // arkos-family.md: AmberELEC ships its filter for listed discs off, and knows `sortname`.
        // Its EmulationStation skips dot folders too (`SystemData.cpp` at e3846751).
        "amberelec" => beside_the_games("", BATOCERA_PSX, BATOCERA_GBA, true),
        // The card names only the root. Tags as Batocera's. Its EmulationStation hides listed
        // discs by default (`RemoveMultiDiskContent` in `Settings.cpp` at 3de652c).
        "emuelec" => beside_the_games("", BATOCERA_PSX, BATOCERA_GBA, false),
        // arkos-family.md: `roms/`, and listed discs are hidden by default.
        "rocknix" => beside_the_games("roms/", BATOCERA_PSX, BATOCERA_GBA, false),
        "knulli" => beside_the_games("roms/", KNULLI_PSX, BATOCERA_GBA, false),
        // retrobat.md: the tags, media and discs of Batocera.
        "retrobat" => beside_the_games("roms/", BATOCERA_PSX, BATOCERA_GBA, false),
        // emulationstation-retropie.md: `~/RetroPie/roms`, and no `gametime`, `lang` or `region`.
        "retropie" => {
            let mut files = beside_the_games("RetroPie/roms/", RETROPIE_PSX, RETROPIE_GBA, true);
            files.extend(named([
                ("RetroPie/roms/psx/images/Sea/Voyage-image.png", VOYAGE),
                ("RetroPie/roms/gba/images/Orbit (World) (Rev 1)-image.png", ORBIT),
            ]));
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
            ]));
            files
        }
        // onion.md: the stock firmware reads the same list.
        "miyoo-stock" => {
            let mut files = flat_handheld(".multi-disc/Voyage", HIDDEN);
            files.extend(named([
                ("Roms/PS/miyoogamelist.xml", Text(ONION_PSX)),
                ("Roms/GBA/miyoogamelist.xml", Text(ONION_GBA)),
            ]));
            files
        }
        // spruce-allium.md: titles only in alias files, which the card doesn't have.
        "koriki" => flat_handheld(".multi-disc/Voyage", HIDDEN),
        // garlic-anbernic-stock.md: no list, and discs in a folder beside the playlist.
        "garlicos" | "anbernic-stock" => flat_handheld("Voyage", BESIDE),
        "trimui" | "crossmix" => trimui(),
        // spruce-allium.md: subfolders stay, with their pictures below `Imgs`. Allium's own
        // patterns name PlayStation `PSX` first.
        "spruceos" | "allium" => {
            let (ps, psx, gba) = match target {
                "spruceos" => ("PS", SPRUCE_PSX, SPRUCE_GBA),
                _ => ("PSX", ALLIUM_PSX, ALLIUM_GBA),
            };
            let list = if target == "spruceos" { "miyoogamelist.xml" } else { "gamelist.xml" };
            let mut files = discs(&format!("Roms/{ps}/Sea/.multi-disc/Voyage"));
            files.extend(cartridges("Roms/GBA", "Hacks/"));
            files.extend(named([
                (&format!("Roms/{ps}/Sea/Voyage.m3u"), Text(HIDDEN)),
                (&format!("Roms/{ps}/{list}"), Text(psx)),
                (&format!("Roms/GBA/{list}"), Text(gba)),
                (&format!("Roms/{ps}/Imgs/Sea/Voyage.png"), VOYAGE),
                ("Roms/GBA/Imgs/Orbit (World) (Rev 1).png", ORBIT),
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
        other => panic!("{other} has no tree from its card"),
    }
}

/// `devices.rs` has the trees of these, with every picture's size.
const IN_DEVICES: [&str; 7] =
    ["es-de-linux", "es-de-android", "retroarch-windows", "batocera", "onion", "minui", "muos"];

#[test]
fn every_target_writes_the_folders_lists_and_pictures_of_its_research_card() {
    let targets = formats::rules::all().iter().filter(|t| !IN_DEVICES.contains(&t.id.as_str()));
    let targets: Vec<&str> = targets.map(|target| target.id.as_str()).collect();
    assert_eq!(targets.len() + IN_DEVICES.len(), 39, "every target has a tree");
    std::thread::scope(|scope| {
        for group in targets.chunks(4) {
            scope.spawn(move || {
                for target in group {
                    eprintln!("{target}");
                    let (card, _) = sent(target, |_| {});
                    assert_files(card.path(), expected(target));
                }
            });
        }
    });
}
