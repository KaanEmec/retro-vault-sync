//! From one launcher to the next to the next. What the first two can hold has to reach the third.

use crate::support::*;
use engine::catalog::edits::Edit;
use fixtures::{Snapshot, disc, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use tempfile::tempdir;

const GBA: &[u8] = br#"<?xml version="1.0"?>
<gameList>
	<game><path>./Orbit.gba</path><name>Orbit & Moon</name><image>./Imgs/Orbit.png</image></game>
	<game><path>./Drift.gba</path><name>Drift</name></game>
</gameList>
"#;

const GREEN: Colour = [10, 200, 10];
const BLUE: Colour = [20, 20, 220];

#[test]
fn an_onion_card_reaches_batocera_and_then_es_de_with_its_titles_covers_and_discs() {
    let onion = tempdir().unwrap();
    let discs = [disc::chd(1, b"CHT2", None), disc::chd(2, b"CHT2", None)];
    tree(
        onion.path(),
        &[
            (".tmp_update/onionVersion/version.txt", b"4.3"),
            ("Roms/GBA/Orbit.gba", &rom::gba(1)),
            ("Roms/GBA/Drift.gba", &rom::gba(2)),
            ("Roms/GBA/miyoogamelist.xml", GBA),
            ("Roms/GBA/Imgs/Orbit.png", &png(250, 250, BLUE)),
            ("Roms/GBA/GBA_cache6.db", b"a cache"),
            (
                "Roms/PS/Voyage.m3u",
                b".multi-disc/Voyage (Disc 1).chd\n.multi-disc/Voyage (Disc 2).chd\n",
            ),
            ("Roms/PS/.multi-disc/Voyage (Disc 1).chd", &discs[0]),
            ("Roms/PS/.multi-disc/Voyage (Disc 2).chd", &discs[1]),
            ("Roms/PS/Imgs/Voyage.png", &png(200, 200, GREEN)),
        ],
    );
    let original = Snapshot::take(onion.path());

    let (_first_dir, first) = new_vault();
    import(&first, &read(onion.path(), None));
    let voyage = game(&first, "Voyage").id;
    first.catalog.edit(&[voyage], Field::Genre, &Edit::Set("Sailing".into())).unwrap();
    first.catalog.edit(&[voyage], Field::Title, &Edit::Set("Voyage: Tide".into())).unwrap();

    let batocera = tempdir().unwrap();
    tree(batocera.path(), &[("system/batocera.conf", b"")]);
    export(&first, &request(&first, "batocera", batocera.path()));
    let (_second_dir, second) = new_vault();
    import(&second, &read(batocera.path(), None));
    let played = game(&second, "Orbit & Moon").id;
    second.catalog.edit(&[played], Field::Favorite, &Edit::Set("true".into())).unwrap();

    let es_de = tempdir().unwrap();
    export(&second, &request(&second, "es-de-linux", es_de.path()));

    let read = |name: &str| fs::read(es_de.path().join(name)).unwrap();
    let text = |name: &str| String::from_utf8(read(name)).unwrap();
    assert_eq!(
        text("ES-DE/gamelists/gba/gamelist.xml"),
        r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Drift.gba</path>
		<name>Drift</name>
	</game>
	<game>
		<path>./Orbit.gba</path>
		<name>Orbit &amp; Moon</name>
		<favorite>true</favorite>
	</game>
</gameList>
"#
    );
    assert_eq!(
        text("ES-DE/gamelists/psx/gamelist.xml"),
        r#"<?xml version="1.0"?>
<gameList>
	<game>
		<path>./Voyage.m3u</path>
		<name>Voyage: Tide</name>
		<genre>Sailing</genre>
	</game>
</gameList>
"#
    );
    let playlist = text("ROMs/psx/Voyage.m3u/Voyage.m3u");
    assert_eq!(playlist, "Voyage (Disc 1).chd\nVoyage (Disc 2).chd\n");
    for (at, bytes) in discs.iter().enumerate() {
        assert!(read(&format!("ROMs/psx/Voyage.m3u/Voyage (Disc {}).chd", at + 1)) == *bytes);
    }
    assert!(read("ROMs/gba/Orbit.gba") == rom::gba(1));
    let cover = |name: &str| colour(&es_de.path().join("ES-DE/downloaded_media").join(name));
    assert_eq!(cover("gba/covers/Orbit.png"), BLUE);
    assert_eq!(cover("psx/covers/Voyage.m3u.png"), GREEN);
    assert_eq!(pictures(&second, &game(&second, "Orbit & Moon"))[&MediaType::Cover], [BLUE]);
    assert!(original.diff(&Snapshot::take(onion.path())).is_empty());
}
