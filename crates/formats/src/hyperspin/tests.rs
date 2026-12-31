//! Lists as the research card shows them, and what an export does to them.

use super::*;
use crate::rules;

/// The entry of the card, one with a bare `&`, and one that is switched off.
const CARD: &str = r#"<menu>
  <header>
    <listname>Super Nintendo Entertainment System</listname>
    <lastlistupdate>12/01/2026</lastlistupdate>
    <listversion>1.0</listversion>
    <exporterversion>1.0</exporterversion>
  </header>
  <game name="Star Otter (USA)" index="true" image="s">
    <description>Star Otter</description>
    <cloneof></cloneof>
    <crc>1A2B3C4D</crc>
    <manufacturer>Fable Soft</manufacturer>
    <year>1993</year>
    <genre>Platform</genre>
    <rating>ESRB - E (Everyone)</rating>
    <enabled>Yes</enabled>
  </game>
  <game name="Tide & Moss (Europe)" index="true" image="t">
    <description>Tide & Moss</description>
    <cloneof>Tide</cloneof>
    <manufacturer>Moss &amp; Co</manufacturer>
    <year>199?</year>
    <score>8</score>
    <enabled>No</enabled>
  </game>
</menu>
"#;

fn target() -> &'static Target {
    rules::get("hyperspin").unwrap()
}

fn game(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    ExportGame {
        system: "snes".into(),
        folder: "Super Nintendo Entertainment System".into(),
        entry: entry.into(),
        fields: fields.iter().map(|(field, value)| (*field, value.to_string())).collect(),
        ..ExportGame::default()
    }
}

fn written(games: &[ExportGame], existing: Option<&[u8]>) -> Vec<u8> {
    render(target(), &games.iter().collect::<Vec<_>>(), existing).unwrap()
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

#[test]
fn hyperspin_lists_give_titles_and_details_and_repair_a_bare_ampersand() {
    let list = read(CARD.as_bytes()).unwrap();
    assert_eq!(list.repaired, 2);
    let [otter, tide] = &list.entries[..] else { panic!("{list:?}") };
    let expected = [
        (Field::Title, "Star Otter"),
        (Field::Publisher, "Fable Soft"),
        (Field::Genre, "Platform"),
        (Field::ReleaseDate, "1993"),
        (Field::AgeRating, "ESRB - E (Everyone)"),
    ];
    assert_eq!(otter.name, "Star Otter (USA)");
    assert_eq!(otter.fields, expected.map(|(field, value)| (field, value.into())).into());
    assert_eq!((&otter.extra[..], otter.raw.len()), (&[][..], 0));

    assert_eq!(tide.name, "Tide & Moss (Europe)");
    assert_eq!(tide.fields[&Field::Title], "Tide & Moss");
    assert_eq!(tide.fields[&Field::Publisher], "Moss & Co");
    assert_eq!((&*tide.fields[&Field::Hidden], &*tide.raw[&Field::Hidden]), ("true", "No"));
    // A year that isn't one stays as it is written.
    let extra = [("cloneof", "Tide"), ("year", "199?"), ("score", "8")];
    assert_eq!(tide.extra, extra.map(|(name, value)| (name.into(), value.into())));
}

#[test]
fn hyperspin_counts_only_ampersands_that_no_entity_starts() {
    for (text, count) in [
        ("Moss &amp; Co &#38; &#x26; &eacute;", 0),
        ("Moss & Co", 1),
        ("Moss&Co; & more", 1),
        ("a &", 1),
        ("<!-- a & b --><![CDATA[c & d]]>", 0),
        ("Tide & <!-- a & b --> & on", 2),
    ] {
        assert_eq!(bare_ampersands(text), count, "{text}");
    }
}

#[test]
fn hyperspin_lists_from_old_windows_tools_are_read_and_stay_in_their_encoding() {
    let old = b"<menu><game name=\"Oc\xe9an\"><description>Oc\xe9an</description></game></menu>";
    let list = read(old).unwrap();
    assert_eq!(
        (&*list.entries[0].name, &*list.entries[0].fields[&Field::Title]),
        ("Océan", "Océan")
    );
    let new = written(&[game("Océan.sfc", &[(Field::Title, "Océan 海")])], Some(old));
    let expected = b"<menu><game name=\"Oc\xe9an\"><description>Oc&#233;an &#28023;</description>";
    assert!(new.starts_with(expected), "{}", String::from_utf8_lossy(&new));
    assert_eq!(read(&new).unwrap().entries[0].fields[&Field::Title], "Océan 海");
}

#[test]
fn hyperspin_gets_a_new_list_sorted_by_title_with_the_first_game_of_each_letter_marked() {
    let games = [
        game("tide.sfc", &[(Field::Title, "Tide")]),
        game("b.sfc", &[(Field::Title, "Orbit & \"Moon\""), (Field::ReleaseDate, "1998-10-03")]),
        game("a.sfc", &[(Field::Title, "orbit"), (Field::Hidden, "true")]),
        game("2.sfc", &[]),
    ];
    let text = text(written(&games, None));
    let expected = r#"<?xml version="1.0" encoding="UTF-8"?>
<menu>
	<header>
		<listname>Super Nintendo Entertainment System</listname>
		<lastlistupdate></lastlistupdate>
		<listversion></listversion>
		<exporterversion></exporterversion>
	</header>
	<game name="2" index="true" image="2">
		<description>2</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year></year>
		<genre></genre>
		<rating></rating>
		<enabled>Yes</enabled>
	</game>
	<game name="a" index="true" image="o">
		<description>orbit</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year></year>
		<genre></genre>
		<rating></rating>
		<enabled>No</enabled>
	</game>
	<game name="b" index="" image="">
		<description>Orbit &amp; "Moon"</description>
		<cloneof></cloneof>
		<crc></crc>
		<manufacturer></manufacturer>
		<year>1998</year>
"#;
    assert!(text.starts_with(expected), "{text}");
    assert!(text.ends_with("\t</game>\n</menu>\n"), "{text}");
    assert!(text.contains("<game name=\"tide\" index=\"true\" image=\"t\">"), "{text}");
}

#[test]
fn hyperspin_changes_only_what_differs_and_puts_new_games_where_their_title_belongs() {
    let same = game(
        "Star Otter (USA).sfc",
        &[(Field::Title, "Star Otter"), (Field::ReleaseDate, "1993-05")],
    );
    assert_eq!(written(std::slice::from_ref(&same), Some(CARD.as_bytes())), CARD.as_bytes());

    let mut games = [
        same,
        game("star otter 2.sfc", &[(Field::Title, "Star Otter 2")]),
        // The list has this game with other capitals.
        game(
            "TIDE & MOSS (Europe).sfc",
            &[(Field::Title, "Tide & Moss"), (Field::Hidden, "false")],
        ),
    ];
    games[0].fields.insert(Field::Genre, "Action & Puzzle".into());
    let text = text(written(&games, Some(CARD.as_bytes())));
    let start = CARD.replace("<genre>Platform<", "<genre>Action &amp; Puzzle<");
    let start = &start[..start.find("  <game name=\"Tide").unwrap()];
    let new =
        "  <game name=\"star otter 2\" index=\"\" image=\"\">\n    <description>Star Otter 2</";
    assert!(text.starts_with(&format!("{start}{new}")), "{text}");
    // What the person wrote stays as it is, also the bare `&`.
    let end = &CARD[CARD.find("  <game name=\"Tide").unwrap()..].replace(">No<", ">Yes<");
    assert!(text.ends_with(end.as_str()), "{text}");
}

#[test]
fn hyperspin_lists_without_a_menu_are_left_alone() {
    let games = [game("a.sfc", &[])];
    for broken in ["<gameList></gameList>", "<menu><game name=\"a\">"] {
        assert!(
            render(target(), &games.iter().collect::<Vec<_>>(), Some(broken.as_bytes())).is_err()
        );
    }
    let closed = text(written(&games, Some(b"<menu/>")));
    assert!(
        closed.starts_with("<menu>\n\t<game name=\"a\"") && closed.ends_with("</game>\n</menu>")
    );
}

#[test]
fn hyperspin_favorites_keep_the_ones_chosen_in_the_launcher() {
    let add = |old: &[u8], names: &[&str]| add_names(old, names).unwrap();
    assert_eq!(add(b"", &["Tide", "Orbit"]), b"Tide\nOrbit\n");
    assert_eq!(add(b"Moss\r\ntide", &["Tide", "Orbit"]), b"Moss\r\ntide\r\nOrbit\r\n");
    assert_eq!(add(b"Moss\r\ntide", &["Tide"]), b"Moss\r\ntide");
    assert_eq!(add_names(b"Oc\xe9an\n", &["海"]), None);
}

#[test]
fn hyperspin_details_of_an_entry_without_any_go_between_its_tags() {
    let old = b"<menu>\n\t<game name=\"Orbit\"/>\n\t<game name=\"Tide\"></game>\n</menu>";
    let games = [
        game("Orbit.sfc", &[(Field::Title, "Orbit II"), (Field::Genre, "Racing")]),
        game("Tide.sfc", &[(Field::Title, "Tide II")]),
    ];
    let new = written(&games, Some(old));
    let list = read(&new).unwrap();
    let title = |at: usize| list.entries[at].fields[&Field::Title].as_str();
    assert_eq!((list.entries.len(), title(0), title(1)), (2, "Orbit II", "Tide II"));
    assert_eq!(list.entries[0].fields[&Field::Genre], "Racing");
    let new = text(new);
    assert!(new.contains("<game name=\"Orbit\"><description>Orbit II</description>"), "{new}");
    assert_eq!(text(written(&games, Some(new.as_bytes()))), new, "a second time");
}

#[test]
fn hyperspin_lists_in_an_encoding_of_other_letters_give_no_garbled_titles() {
    // `Океан` in windows-1251, which looks like `Îêåàí` in windows-1252.
    let old = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?><menu><game name=\"Orbit\">\
        <description>\xce\xea\xe5\xe0\xed</description><genre>Racing</genre></game>\
        <game name=\"\xce\xea\xe5\xe0\xed\"><description>Tide</description></game></menu>";
    let list = read(old).unwrap();
    assert_eq!(list.unknown_encoding.as_deref(), Some("windows-1251"));
    let [orbit] = &list.entries[..] else { panic!("{:?}", list.entries) };
    assert_eq!(orbit.fields, [(Field::Genre, "Racing".to_string())].into());
    let codes: Vec<String> = list.notes(Path::new("a.xml")).map(|note| note.code).collect();
    assert_eq!(codes, ["unknown-encoding"]);
    // An export can't tell which entry is which game either.
    assert!(render(target(), &[&game("a.sfc", &[])], Some(old)).is_err());

    // Without such letters any encoding reads the same, and many lists are UTF-8 in truth.
    for known in [
        "<?xml version='1.0' encoding='shift_jis'?><menu/>",
        "<?xml version=\"1.0\" encoding=\"windows-1251\"?><menu><game name=\"Океан\"/></menu>",
    ] {
        assert_eq!(read(known.as_bytes()).unwrap().unknown_encoding, None);
    }
    let latin =
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><menu><game name=\"Oc\xe9an\"/></menu>";
    assert_eq!(read(latin).unwrap().entries[0].name, "Océan");
}

#[test]
fn hyperspin_entries_without_a_name_are_counted_and_a_second_menu_is_read_too() {
    let list = "<menu><game><description>Orbit</description></game><game name=\"Tide\"/></menu>\
                <menu><game name=\"Moss\"/></menu>";
    let found = read(list.as_bytes()).unwrap();
    let names: Vec<&str> = found.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!((names, found.nameless), (vec!["Tide", "Moss"], 1));
    let codes: Vec<String> = found.notes(Path::new("a.xml")).map(|note| note.code).collect();
    assert_eq!(codes, ["entry-without-name"]);
    assert!(render(target(), &[&game("Moss.sfc", &[])], Some(list.as_bytes())).is_err());
}
