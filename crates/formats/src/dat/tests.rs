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
    let xml = XML.replace("<!ENTITY boom \"boom boom boom\">", "").replace(" &boom;", "");
    for text in [xml.as_str(), TEXT] {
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
fn a_list_that_declares_entities_is_refused() {
    let error = parse(XML.as_bytes()).unwrap_err();
    assert!(error.problem.contains("entities"), "{error}");
    let plain = XML.replace("<!ENTITY boom \"boom boom boom\">", "").replace("&boom;", "");
    let dat = parse(plain.as_bytes()).unwrap();
    assert_eq!(dat.games[0].description, "Orbit & Kite");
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
fn details_of_libretro_listxml_and_software_lists_are_read_by_their_own_keys() {
    let libretro = r#"clrmamepro (
	name "Nintendo - Game Boy"
)

game (
	comment "Orbit Kite (World) (Rev 1)"
	genre "Shoot'em Up"
	users 2
	releaseyear "1991"
	rom ( crc 0000000A )
)
"#;
    let dat = parse(libretro.as_bytes()).unwrap();
    let game = &dat.games[0];
    assert_eq!(game.name, "Orbit Kite (World) (Rev 1)", "the comment names the game");
    let pairs = [("genre", "Shoot'em Up"), ("users", "2"), ("releaseyear", "1991")];
    assert_eq!(game.details, pairs.map(|(k, v)| (k.to_string(), v.to_string())));
    assert_eq!(game.roms[0].crc32, Some(10));

    let listxml = r#"<mame build="0.289"><machine name="orbitk"><description>Orbit Kite</description>
        <year>1991</year><manufacturer>Nobody</manufacturer>
        <input players="2" coins="1"><control type="joy"/></input></machine></mame>"#;
    let game = parse(listxml.as_bytes()).unwrap().games.remove(0);
    assert_eq!(game.details, [("players".to_string(), "2".to_string())]);
    let software = r#"<softwarelist name="gameboy"><software name="orbitk">
        <description>Orbit Kite</description><year>1991</year><publisher>Nobody</publisher>
        </software></softwarelist>"#;
    let game = parse(software.as_bytes()).unwrap().games.remove(0);
    assert_eq!(game.details, [("publisher".to_string(), "Nobody".to_string())]);

    // A name stays a name when a comment follows it.
    let named = "game (\n\tname \"Orbit\"\n\tcomment \"a note\"\n)\n";
    assert_eq!(parse(named.as_bytes()).unwrap().games[0].name, "Orbit");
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

#[test]
fn a_software_list_gives_titles_serials_parents_hex_sizes_and_disks() {
    let text = r#"<?xml version="1.0"?><!DOCTYPE softwarelist SYSTEM "softwarelist.dtd">
<softwarelist name="megadriv" description="Console cartridges">
  <software name="hopperj" cloneof="hopper">
    <description>Star Hopper (Japan)</description><info name="alt_title" value="x"/><info name="serial" value="G-1"/>
    <part name="cart" interface="x"><dataarea name="rom" size="0x80000">
      <rom name="a.ic1" size="0x80000" crc="00000001"/>
    </dataarea></part>
    <part name="cd"><diskarea name="cdrom"><disk name="hopper" sha1="AB"/></diskarea></part>
  </software>
</softwarelist>"#;
    let dat = parse(text.as_bytes()).unwrap();
    assert_eq!(dat.header.name, "megadriv");
    let game = &dat.games[0];
    assert_eq!((game.name.as_str(), game.cloneof.as_deref()), ("hopperj", Some("hopper")));
    assert_eq!((game.description.as_str(), game.serial.as_str()), ("Star Hopper (Japan)", "G-1"));
    assert_eq!(game.roms[0].size, Some(0x80000));
    assert_eq!(game.disks[0].sha1, "ab");
}

#[test]
fn numbered_parents_and_the_date_of_a_list_are_read() {
    let text = r#"<datafile><header><name>n</name><date>2026-12-01</date></header>
        <game name="B" id="0002" cloneofid="0001"/></datafile>"#;
    let dat = parse(text.as_bytes()).unwrap();
    assert_eq!(dat.header.date, "2026-12-01");
    assert_eq!((dat.games[0].id.as_str(), dat.games[0].cloneof.as_deref()), ("0002", Some("0001")));
}

#[test]
fn support_files_give_details_by_set_in_both_shapes() {
    let catver = ";; CatVer 0.289 / invented ;;\n[FOLDER_SETTINGS]\nRootFolderIcon mame\n\n\
                  [Category]\norbitk=Shooter / Flying\n[VerAdded]\norbitk=.37b16\n";
    let mut found = Vec::new();
    let version = read_support(catver.as_bytes(), "catver", |set, field, value| {
        found.push(format!("{set}|{field}|{value}"));
    })
    .unwrap();
    assert_eq!(version, "CatVer 0.289 / invented");
    assert_eq!(found, ["orbitk|Category|Shooter / Flying", "orbitk|VerAdded|.37b16"]);
    let mut found = Vec::new();
    read_support("[ROOT_FOLDER]\n[Shooter]\norbitk\n".as_bytes(), "genre", |set, field, value| {
        found.push(format!("{set}|{field}|{value}"));
    })
    .unwrap();
    assert_eq!(found, ["orbitk|genre|Shooter"]);
    assert!(read_support("hello\n[FOLDER_SETTINGS]\na=b\n".as_bytes(), "x", |_, _, _| {}).is_err());
}
