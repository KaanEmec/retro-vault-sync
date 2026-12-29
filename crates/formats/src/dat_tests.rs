use super::*;

const XML: &str = r#"<?xml version="1.0"?>
<!DOCTYPE datafile [
<!ELEMENT datafile (header?, game+)>
<!ENTITY boom "boom boom boom">
]>
<datafile>
  <header><name>Invented</name><description>Invented sets</description><version>1.0</version></header>
  <game name="orbitk" romof="orbbios">
    <description>Orbit &amp; Kite &boom;</description>
    <year>1991</year><manufacturer>Nobody</manufacturer>
    <rom name="a.bin" size="16" crc="0000000a" sha1="AB"/>
    <rom name="bad.bin" size="4" crc="0000000b" status="baddump"/>
    <rom name="lost.bin" size="4" status="nodump"/>
    <disk name="orbitk" sha1="CD"/>
    <device_ref name="orbsnd"/>
  </game>
  <game name="orbbios" runnable="no" isbios="yes"><description>Orbit BIOS</description></game>
</datafile>"#;

const TEXT: &str = r#"clrmamepro (
	name "Invented"
	description "Invented sets"
	version 1.0
)

game (
	name orbitk
	description "Orbit & Kite (World) )"
	year 1991
	manufacturer "Nobody"
	romof orbbios
	rom ( name a.bin size 16 crc 0000000a sha1 AB )
	rom ( name "bad one (1).bin" size 4 crc 0000000b flags baddump )
	rom ( name lost.bin size 4 flags nodump )
	disk ( name orbitk sha1 CD )
)

resource (
	name orbbios
	description "Orbit BIOS"
)
"#;

#[test]
fn both_dat_shapes_give_the_same_header_parents_bios_sets_and_disks() {
    for text in [XML, TEXT] {
        let dat = parse(text.as_bytes()).unwrap();
        assert_eq!(dat.header.name, "Invented");
        assert_eq!(dat.header.version, "1.0");
        let game = &dat.games[0];
        assert_eq!((game.name.as_str(), game.romof.as_deref()), ("orbitk", Some("orbbios")));
        assert_eq!((game.year.as_str(), game.manufacturer.as_str()), ("1991", "Nobody"));
        assert_eq!((game.roms[0].size, game.roms[0].crc32), (Some(16), Some(10)));
        assert_eq!(game.roms[0].sha1, "ab");
        assert!(game.roms[1].baddump && game.roms[2].nodump);
        assert_eq!(game.disks[0].sha1, "cd");
        assert!(dat.games[1].isbios);
    }
}

#[test]
fn a_declared_entity_is_never_expanded() {
    let dat = parse(XML.as_bytes()).unwrap();
    assert_eq!(dat.games[0].description, "Orbit & Kite &boom;");
    assert_eq!(dat.games[0].device_refs, ["orbsnd"]);
}

#[test]
fn listxml_is_read_with_its_build_as_version() {
    let text = r#"<mame build="0.289 (invented)"><machine name="orbsnd" isdevice="yes" runnable="no">
        <description>Orbit sound</description></machine></mame>"#;
    let dat = parse(text.as_bytes()).unwrap();
    assert_eq!(dat.header.version, "0.289 (invented)");
    assert!(dat.games[0].isdevice && !dat.games[0].runnable);
}

#[test]
fn broken_or_foreign_files_are_errors_not_panics() {
    let cases = [
        "",
        "hello world",
        "<html></html>",
        "<datafile><game name=\"a\">",
        "game ( name a",
        "game ( name a ) )",
        "( )",
        "a ( a ( a ( a ( a ( a ( a ( a ( a ( a (",
        "<datafile><game name=\"a\"></wrong></datafile>",
    ];
    let nested = format!("<datafile>{}", "<a>".repeat(100));
    for text in cases.into_iter().chain([nested.as_str()]) {
        assert!(parse(text.as_bytes()).is_err(), "{text:?}");
    }
}
