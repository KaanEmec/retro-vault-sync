use super::*;
use crate::model::Field;

fn list(product: &str, xml: &str) -> List {
    read(xml.as_bytes(), Dialect::of(product)).unwrap()
}

fn one(product: &str, xml: &str) -> Entry {
    let mut entries = list(product, xml).entries;
    assert_eq!(entries.len(), 1);
    entries.remove(0)
}

/// A game with one more element.
fn with(product: &str, element: &str) -> Entry {
    one(product, &format!("<gameList><game><path>./V.chd</path>{element}</game></gameList>"))
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn fields<const N: usize>(fields: [(Field, &str); N]) -> Fields {
    fields.map(|(field, value)| (field, value.to_string())).into()
}

/// Tags of three dialects in one entry.
const MIXED: &str = r#"<gameList><game id="99001"><path>Voyage.chd</path><name>Voyage</name><players>1-4</players>
<image>./images/Voyage-image.png</image><gametime>90</gametime><completed>true</completed><shelf>B2</shelf></game></gameList>"#;

#[test]
fn the_mixed_entry_is_read_as_each_program_would() {
    let title = (Field::Title, "Voyage");
    let players = (Field::Players, "1-4");
    let image = pairs(&[("image", "images/Voyage-image.png")]);
    let id = ("@id", "99001");
    let time = ("gametime", "90");
    let completed = ("completed", "true");
    let shelf = ("shelf", "B2");

    for (product, ignored, forgets) in [
        ("retropie", false, false),
        ("emulationstation", true, true),
        ("recalbox", false, true),
        ("onion", false, false),
    ] {
        let entry = one(product, MIXED);
        assert_eq!(entry.file, "Voyage.chd", "{product}");
        assert_eq!(entry.ignored, ignored, "{product}");
        assert_eq!(Dialect::of(product).forgets_unknown_tags, forgets, "{product}");
        assert_eq!(entry.fields, fields([title, players]), "{product}");
        assert_eq!(entry.media, image, "{product}");
        assert_eq!(entry.extra, pairs(&[id, time, completed, shelf]), "{product}");
    }

    let entry = one("es-de", MIXED);
    assert!(entry.ignored);
    assert_eq!(entry.fields, fields([title, players, (Field::Completed, "true")]));
    assert_eq!(entry.media, []);
    let extra = pairs(&[id, ("image", "./images/Voyage-image.png"), time, shelf]);
    assert_eq!(entry.extra, extra);

    for product in ["batocera", "knulli", "retrobat"] {
        let entry = one(product, MIXED);
        assert!(entry.ignored);
        assert_eq!(entry.fields, fields([title, players, (Field::PlayTime, "90")]));
        assert_eq!(entry.media, image);
        assert_eq!(entry.extra, pairs(&[id, completed, shelf]));
    }
}

#[test]
fn es_de_puts_a_second_root_element_beside_the_list() {
    let read = list(
        "es-de",
        r#"<?xml version="1.0"?>
<alternativeEmulator>
	<label>SwanStation</label>
</alternativeEmulator>
<gameList>
	<game><path>./Sea/Voyage.chd</path><name>Voyage</name><rating>0.8</rating><playtime>3600</playtime><favorite>true</favorite></game>
	<game><path>./Orbit.m3u</path><name>Orbit</name><shelf>B2</shelf></game>
	<game><path>Lost.chd</path><name>Lost</name></game>
</gameList>"#,
    );
    assert_eq!(read.alternative_emulator.as_deref(), Some("SwanStation"));
    let [voyage, orbit, lost] = &read.entries[..] else { panic!() };
    assert_eq!(voyage.file, "Sea/Voyage.chd");
    let expected = [
        (Field::Title, "Voyage"),
        (Field::Rating, "0.8"),
        (Field::PlayTime, "3600"),
        (Field::Favorite, "true"),
    ];
    assert_eq!(voyage.fields, fields(expected));
    assert_eq!(orbit.extra, pairs(&[("shelf", "B2")]));
    assert!(!voyage.ignored && !orbit.ignored && lost.ignored);
}

#[test]
fn an_emulator_choice_inside_the_list_counts_too() {
    let xml = "<gameList><alternativeEmulator><label>A</label></alternativeEmulator></gameList>";
    assert_eq!(list("es-de", xml).alternative_emulator.as_deref(), Some("A"));
}

#[test]
fn batocera_keeps_a_scraper_record_and_a_source() {
    let entry = one(
        "batocera",
        r#"<gameList>
	<game id="99001" source="ScreenScraper.fr">
		<path>./Sea/Voyage (EU).cue</path><name>Voyage</name><region>eu</region><lang>en,fr</lang>
		<image>./images/Voyage (EU)-image.png</image><thumbnail>./images/Voyage (EU)-thumb.png</thumbnail>
		<gametime>125</gametime><shelf>B2</shelf>
		<scrap name="ScreenScraper" date="20260504T101500"/>
	</game>
</gameList>"#,
    );
    assert_eq!(entry.file, "Sea/Voyage (EU).cue");
    let expected = [
        (Field::Title, "Voyage"),
        (Field::Region, "Europe"),
        (Field::Language, "En; Fr"),
        (Field::PlayTime, "125"),
    ];
    assert_eq!(entry.fields, fields(expected));
    let media =
        [("image", "images/Voyage (EU)-image.png"), ("thumbnail", "images/Voyage (EU)-thumb.png")];
    assert_eq!(entry.media, pairs(&media));
    let extra = [
        ("@id", "99001"),
        ("@source", "ScreenScraper.fr"),
        ("shelf", "B2"),
        ("scrap", r#"<scrap name="ScreenScraper" date="20260504T101500"/>"#),
    ];
    assert_eq!(entry.extra, pairs(&extra));
}

#[test]
fn retrobat_paths_may_use_backslashes() {
    let xml = r"<gameList><game><path>.\Voyage (EU).cue</path>
<thumbnail>.\images\Voyage (EU)-thumb.png</thumbnail><emulator>duckstation</emulator></game></gameList>";
    let entry = one("retrobat", xml);
    assert_eq!(entry.file, "Voyage (EU).cue");
    assert!(!entry.ignored);
    assert_eq!(entry.media, pairs(&[("thumbnail", "images/Voyage (EU)-thumb.png")]));
    assert_eq!(entry.fields, fields([(Field::Emulator, "duckstation")]));
    // Everywhere else it is a character of the file name.
    assert_eq!(one("batocera", xml).file, r".\Voyage (EU).cue");
}

#[test]
fn arkos_keeps_its_governor_as_an_extra() {
    let entry =
        with("arkos", "<sortname>V</sortname><governor>performance</governor><core>a</core>");
    assert_eq!(entry.fields, fields([(Field::Core, "a")]));
    assert_eq!(entry.extra, pairs(&[("sortname", "V"), ("governor", "performance")]));
}

#[test]
fn a_bare_ampersand_is_text() {
    let xml = "<?xml version=\"1.0\"?>\n<gameList>\n    <game>\n        <path>./Orbit.gba</path>\n        <name>Orbit & Moon</name>\n        <image>./Imgs/Orbit.png</image>\n    </game>\n</gameList>";
    let entry = one("onion", xml);
    assert_eq!(entry.fields[&Field::Title], "Orbit & Moon");
    assert_eq!(entry.media, pairs(&[("image", "Imgs/Orbit.png")]));
    assert_eq!(
        with("onion", "<name>A&B &amp; C; &#68;&#x45;</name>").fields[&Field::Title],
        "A&B & C; DE"
    );
}

#[test]
fn allium_separates_genres_with_commas() {
    let entry =
        with("allium", "<genre>Racing, Arcade</genre><releasedate>19930401T000000</releasedate>");
    assert_eq!(
        entry.fields,
        fields([(Field::Genre, "Racing; Arcade"), (Field::ReleaseDate, "1993-04-01")])
    );
}

#[test]
fn each_dialects_defaults_are_not_facts() {
    let unknown =
        "<developer>unknown</developer><publisher>unknown</publisher><genre>unknown</genre>";
    let empty = "<name/><desc></desc><rating>0</rating><rating>0.000000</rating>\
                 <playcount>0</playcount><lastplayed>0</lastplayed><hidden>false</hidden>";
    let no_date = "<releasedate>not-a-date-time</releasedate>";
    for (product, xml) in [
        ("emulationstation", format!("{unknown}{no_date}<players>1</players>")),
        ("retropie", format!("{unknown}{no_date}{empty}<players>1</players>")),
        ("arkos", format!("{unknown}{no_date}{empty}<players>1</players>")),
        (
            "es-de",
            format!(
                "{unknown}{empty}<players>unknown</players><releasedate>19700101T000000</releasedate>"
            ),
        ),
        ("batocera", format!("{no_date}{empty}<gametime>0</gametime>")),
        ("recalbox", format!("{empty}<players>1</players><releasedate></releasedate>")),
    ] {
        assert_eq!(with(product, &xml).fields, Fields::new(), "{product}");
    }
    // One player is a fact where the default is something else.
    assert_eq!(with("es-de", "<players>1</players>").fields[&Field::Players], "1");
    assert_eq!(with("batocera", "<players>1</players>").fields[&Field::Players], "1");
}

#[test]
fn values_arrive_in_the_vaults_form() {
    for (tag, field, raw, expected) in [
        ("rating", Field::Rating, "0.800000", "0.8"),
        ("rating", Field::Rating, "0.86", "0.86"),
        ("rating", Field::Rating, "1", "1"),
        ("players", Field::Players, "2-2", "2"),
        ("players", Field::Players, " 1 - 4 ", "1-4"),
        ("releasedate", Field::ReleaseDate, "19981003T000000", "1998-10-03"),
        ("releasedate", Field::ReleaseDate, "19981003", "1998-10-03"),
        ("releasedate", Field::ReleaseDate, "19981000T000000", "1998-10"),
        ("releasedate", Field::ReleaseDate, "19980000T000000", "1998"),
        ("lastplayed", Field::LastPlayed, "20260504T101500", "2026-05-04T10:15:00"),
        ("favorite", Field::Favorite, "true", "true"),
    ] {
        let entry = with("retropie", &format!("<{tag}>{raw}</{tag}>"));
        assert_eq!(entry.fields, fields([(field, expected)]), "{raw}");
        assert_eq!(entry.extra, []);
    }
}

#[test]
fn batoceras_codes_for_regions_and_languages_become_names_and_codes_again() {
    let dialect = Dialect::of("batocera");
    for (field, code, name) in [
        (Field::Region, "us", "USA"),
        (Field::Region, "wr", "World"),
        (Field::Region, "Atlantis", "Atlantis"),
        (Field::Language, "jp", "Ja"),
        (Field::Language, "en,fr", "En; Fr"),
        (Field::Language, "klingon", "klingon"),
    ] {
        let tag = if field == Field::Region { "region" } else { "lang" };
        assert_eq!(with("batocera", &format!("<{tag}>{code}</{tag}>")).fields[&field], name);
        assert_eq!(dialect.encode(field, name).as_deref(), Some(code));
    }
    assert_eq!(dialect.shown(Field::Region, "Europe; USA").as_deref(), Some("Europe"));
}

#[test]
fn recalbox_gets_all_regions_as_its_codes_without_a_space() {
    let dialect = Dialect::of("recalbox");
    let region = Field::Region;
    for (name, code) in [("USA; Europe", "us,eu"), ("World", "wor"), ("UK; Hong Kong", "uk,hk")] {
        assert_eq!(dialect.encode(region, name).as_deref(), Some(code));
        assert_eq!(dialect.shown(region, name).as_deref(), Some(name));
        let list = with("recalbox", &format!("<region>{code}</region>"));
        assert_eq!(list.fields[&region], name);
    }
    for (written, name) in
        [("USA, europe", "USA; Europe"), ("united kingdom", "UK"), ("Atlantis", "Atlantis")]
    {
        let list = with("recalbox", &format!("<region>{written}</region>"));
        assert_eq!(list.fields[&region], name);
    }
    assert_eq!(dialect.shown(region, "USA; Scandinavia").as_deref(), Some("USA"));
    assert_eq!(dialect.shown(region, "Scandinavia"), None, "reported, as Recalbox drops it");
}

#[test]
fn a_value_in_another_form_is_kept_as_it_is() {
    for (tag, raw) in [
        ("rating", "4.5"),
        ("rating", "NaN"),
        ("players", "2+"),
        ("players", "4-1"),
        ("releasedate", "October 1998"),
        ("releasedate", "19981399"),
        ("releasedate", "1998é"),
        ("lastplayed", "20260504Tnoon"),
        ("playcount", "-1"),
        ("favorite", "TRUE"),
    ] {
        let entry = with("es-de", &format!("<{tag}>{raw}</{tag}>"));
        assert_eq!(entry.fields, Fields::new(), "{raw}");
        assert_eq!(entry.extra, pairs(&[(tag, raw)]));
    }
    // Batocera compares without case.
    assert_eq!(with("batocera", "<favorite>TRUE</favorite>").fields[&Field::Favorite], "true");
}

#[test]
fn a_repeated_tag_counts_as_in_the_program_and_the_others_are_kept() {
    let xml = "<name>First</name><name>Second</name><name></name><shelf>A</shelf><shelf>B</shelf>";
    let first = with("es-de", xml);
    assert_eq!(first.fields[&Field::Title], "First");
    let extra = [("name", "Second"), ("name", ""), ("shelf", "A"), ("shelf", "B")];
    assert_eq!(first.extra, pairs(&extra));

    let last = with("batocera", xml);
    assert_eq!(last.fields[&Field::Title], "Second");
    let extra = [("name", "First"), ("name", ""), ("shelf", "A"), ("shelf", "B")];
    assert_eq!(last.extra, pairs(&extra));
}

#[test]
fn the_last_of_two_entries_for_one_file_counts() {
    let xml = "<gameList><game><path>./V.chd</path><name>Old</name></game>
<folder><path>./V.chd</path></folder><game><path>V.chd</path><name>New</name></game></gameList>";
    let superseded: Vec<_> = list("retropie", xml).entries.iter().map(|e| e.superseded).collect();
    assert_eq!(superseded, [true, false, false]);
}

#[test]
fn spaces_in_a_path_belong_to_the_file_name() {
    let xml = "<gameList><game><path>./ Voyage .chd</path></game></gameList>";
    assert_eq!(one("es-de", xml).file, " Voyage .chd");
}

#[test]
fn nested_elements_and_attributes_are_kept_as_xml() {
    let maps = r#"<maps><map title="North" path="a.png"/><map path=""/></maps>"#;
    let entry = with("recalbox", maps);
    assert_eq!(entry.extra, pairs(&[("maps", maps)]));
    assert_eq!(entry.media, pairs(&[("map", "a.png")]));
    let name = r#"<name lang="en">Voyage</name>"#;
    let entry = with("es-de", name);
    assert_eq!(entry.fields[&Field::Title], "Voyage");
    assert_eq!(entry.extra, pairs(&[("name", name)]));
}

#[test]
fn a_byte_order_mark_two_lists_comments_and_cdata_are_fine() {
    let xml = "\u{feff}<!-- a --><gameList><game><path>./A.gba</path><desc><![CDATA[1 < 2 & 3]]></desc></game></gameList>
<gameList><!-- b --><game><path>./B.gba</path></game></gameList>";
    let read = list("batocera", xml);
    assert_eq!(read.entries[0].fields[&Field::Description], "1 < 2 & 3");
    assert_eq!(read.entries[1].file, "B.gba");
}

#[test]
fn an_unknown_entity_stays_as_text_and_opens_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let secret = folder.path().join("secret.txt");
    std::fs::write(&secret, "SECRET").unwrap();
    let xml = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE gameList [<!ENTITY file SYSTEM \"file://{}\">
<!ENTITY web SYSTEM \"http://127.0.0.1:9/x\"><!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;\">]>
<gameList><game><path>./V.chd</path><name>&file;&web;&b;</name></game></gameList>",
        secret.display()
    );
    assert_eq!(one("es-de", &xml).fields[&Field::Title], "&file;&web;&b;");
}

#[test]
fn a_broken_list_is_an_error_that_names_the_line() {
    let dialect = Dialect::of("es-de");
    let error = |bytes: &[u8]| read(bytes, dialect).unwrap_err();
    let cut = error(b"<gameList>\n<game>\n<path>./V.chd</pa");
    assert!(matches!(cut, ListError::Broken { line: 3, .. }), "{cut}");
    let unclosed = error(b"<gameList>\n<game>\n");
    assert!(matches!(unclosed, ListError::Broken { line: 3, .. }), "{unclosed}");
    let crossed = error(b"<gameList><game></gameList></game>");
    assert!(matches!(crossed, ListError::Broken { line: 1, .. }), "{crossed}");
    assert_eq!(error(b"<systemList/>"), ListError::NoList);
    assert_eq!(error(b""), ListError::NoList);
    assert_eq!(error(b"<gameList>\xe9</gameList>"), ListError::Encoding);
    assert_eq!(error(b"\xff\xfe<\0g\0"), ListError::Encoding);
}

#[test]
fn very_deep_nesting_does_no_harm() {
    let deep = format!("{}{}", "<a>".repeat(200_000), "</a>".repeat(200_000));
    assert_eq!(with("es-de", &deep).extra, pairs(&[("a", &deep)]));
}

/// Recalbox 10: a list, and favourites and play times beside it.
const RECALBOX: &str = "<gameList><game><path>./Sea/Voyage.chd</path><favorite>true</favorite>\
<hidden>true</hidden><playcount>4</playcount><genreid>256</genreid></game>\
<game><path>Orbit.zip</path><favorite>false</favorite></game></gameList>";

#[test]
fn user_data_wins_over_the_list() {
    let data = read_user_data(
        b"Sea/Voyage.chd:favorite=false,timeplayed=90,ratio=4/3,playcount=x\n\
          Orbit.zip:favorite=true,emulator=libretro,core=snes9x\nGone.zip:favorite=true\n\n",
    );
    let mut list = list("recalbox", RECALBOX);
    with_user_data(&mut list, &data, Dialect::of("recalbox"));
    let [voyage, orbit] = &list.entries[..] else { panic!("two games") };
    assert_eq!(voyage.fields, fields([(Field::Hidden, "true"), (Field::PlayTime, "90")]));
    let extra = [("genreid", "256"), ("ratio", "4/3"), ("playcount", "x")];
    assert_eq!(voyage.extra, pairs(&extra));
    let chosen =
        [(Field::Favorite, "true"), (Field::Emulator, "libretro"), (Field::Core, "snes9x")];
    assert_eq!(orbit.fields, fields(chosen));
    assert_eq!(list.entries.len(), 2, "a line for a game the list doesn't name is ignored");
}

#[test]
fn a_user_data_line_is_split_at_its_first_colon_and_then_at_commas() {
    let data = read_user_data("\u{feff}a:b.zip:favorite=true,=x,odd\nno colon\n".as_bytes());
    assert_eq!(data.games["a"], pairs(&[("b.zip:favorite", "true")]));
    assert_eq!((data.games.len(), data.unreadable), (1, 0));
    assert_eq!(read_user_data(b"\n"), UserData::default());
    let data = read_user_data(b"P\xe9.zip:favorite=true\nA.zip:favorite=true\n");
    assert_eq!((data.games["A.zip"].len(), data.games.len(), data.unreadable), (1, 1, 1));
}
