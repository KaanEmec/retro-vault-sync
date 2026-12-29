//! The two layouts of the worked conversion: one game on two discs, in ES-DE
//! folders (A) and in a collector's own folders (B).

use std::path::Path;

use crate::{bytes, disc, png, tree};

const PLAYLIST: &[u8] = b"D1/Day.cue\nD2/Night.cue\n";

const DAY_CUE: &[u8] = br#"FILE "Day data.bin" BINARY
  TRACK 01 MODE2/2352
    INDEX 01 00:00:00
FILE "Day audio.bin" BINARY
  TRACK 02 AUDIO
    INDEX 01 00:00:00
"#;

const NIGHT_CUE: &[u8] = br#"FILE "Night.bin" BINARY
  TRACK 01 MODE2/2352
    INDEX 01 00:00:00
"#;

const GAMELIST: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<gameList>
  <game>
    <path>./Sea/Voyage.m3u</path>
    <name>Voyage &amp; Tide</name>
    <sortname>Voyage</sortname>
    <rating>0.8</rating>
    <releasedate>19981003T000000</releasedate>
    <favorite>true</favorite>
    <x-fixture>keep this field</x-fixture>
  </game>
</gameList>
"#;

/// The preferred cover of both layouts.
pub fn cover() -> Vec<u8> {
    png(60, 90, [30, 90, 160])
}

/// The second cover of both layouts.
pub fn alternate_cover() -> Vec<u8> {
    png(60, 90, [200, 120, 40])
}

/// The playlist, both descriptors and their three tracks, below `folder`.
fn game(root: &Path, folder: &str) {
    let day = disc::raw(&disc::ps1(1, "ABCD_000.01"), 2);
    let audio = bytes(2, 4 * 2352);
    let night = disc::raw(&disc::ps1(3, "ABCD_000.02"), 2);
    let files: [(&str, &[u8]); 6] = [
        ("Voyage.m3u", PLAYLIST),
        ("D1/Day.cue", DAY_CUE),
        ("D1/Day data.bin", &day),
        ("D1/Day audio.bin", &audio),
        ("D2/Night.cue", NIGHT_CUE),
        ("D2/Night.bin", &night),
    ];
    tree(&root.join(folder), &files);
}

/// ES-DE: `ROMs/` and `ES-DE/` are selected separately, `Alternates/` holds the
/// second cover.
pub fn layout_a(root: &Path) {
    game(root, "ROMs/psx/Sea");
    tree(
        root,
        &[
            ("ES-DE/gamelists/psx/gamelist.xml", GAMELIST),
            ("ES-DE/downloaded_media/psx/covers/Sea/Voyage.png", &cover()),
            ("Alternates/Sea/Voyage.png", &alternate_cover()),
        ],
    );
}

/// Custom: `Shelf/` holds PS1 games, `Prints/` the preferred cover, `Spare/`
/// the other. There is no metadata file.
pub fn layout_b(root: &Path) {
    game(root, "Shelf");
    tree(root, &[("Prints/Voyage.png", &cover()), ("Spare/Voyage.png", &alternate_cover())]);
}
