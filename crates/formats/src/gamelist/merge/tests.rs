use super::super::read;
use super::*;

/// A rule file with only what matters for a list.
fn target(product: &str, roms: &str, fields: &str, media: &str) -> Target {
    let slots: String = media
        .lines()
        .map(|line| {
            let [name, from, path] = line.split('|').collect::<Vec<_>>()[..] else { panic!() };
            let from = from.replace(' ', "\", \"");
            format!("[[media]]\nname = \"{name}\"\nfrom = [\"{from}\"]\npath = \"{path}\"\nformats = [\"png\"]\n")
        })
        .collect();
    let fields: String = fields
        .split(' ')
        .map(|field| field.split_once('=').unwrap())
        .map(|(field, tag)| format!("{field} = {{ name = \"{tag}\" }}\n"))
        .collect();
    let text = format!(
        "id = \"test\"\nname = \"Test\"\nproduct = \"{product}\"\nwriter = \"gamelist\"\nruns_on = []\n\
         version = \"\"\nsources = []\nfolders = \"test\"\n[roms]\n{roms}\n{slots}[fields]\n{fields}"
    );
    toml::from_str(&text).unwrap()
}

fn es_de() -> Target {
    target(
        "es-de",
        "path = \"ROMs/{folder}\"\ndiscs = \"folder-as-file\"",
        "title=name description=desc rating=rating release_date=releasedate players=players \
         favorite=favorite play_count=playcount play_time=playtime last_played=lastplayed",
        "covers|cover|ES-DE/downloaded_media/{folder}/covers/{dir}{stem}.{ext}",
    )
}

fn batocera() -> Target {
    target(
        "batocera",
        "path = \"roms/{folder}\"",
        "title=name language=lang favorite=favorite play_count=playcount play_time=gametime",
        "image|screenshot cover|roms/{folder}/images/{stem}-image.{ext}\n\
         thumbnail|cover|roms/{folder}/images/{stem}-thumb.{ext}",
    )
}

fn game(entry: &str, fields: &[(Field, &str)]) -> ExportGame {
    ExportGame {
        entry: entry.into(),
        fields: fields.iter().map(|(field, value)| (*field, value.to_string())).collect(),
        ..ExportGame::default()
    }
}

/// The list of `psx`, checked to be the same after writing the same games again.
fn write(target: &Target, games: &[ExportGame], existing: Option<&str>) -> String {
    let games: Vec<&ExportGame> = games.iter().collect();
    let list = render(target, "psx", &games, existing.map(str::as_bytes)).unwrap();
    assert_eq!(render(target, "psx", &games, Some(&list)).unwrap(), list);
    String::from_utf8(list).unwrap()
}

#[test]
fn a_new_list_has_the_documented_form() {
    let voyage = game("Sea/Voyage.chd", &[(Field::Title, "Voyage & Tide")]);
    let expected = "<?xml version=\"1.0\"?>
<gameList>
	<game>
		<path>./Sea/Voyage.chd</path>
		<name>Voyage &amp; Tide</name>
	</game>
</gameList>
";
    assert_eq!(write(&es_de(), &[voyage], None), expected);
    assert_eq!(
        write(&es_de(), &[], Some("")),
        "<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n"
    );
}

#[test]
fn what_only_the_device_knows_survives_a_new_title() {
    let old = r#"<?xml version="1.0"?>
<alternativeEmulator>
	<label>SwanStation</label>
</alternativeEmulator>
<gameList>
	<!-- mine -->
	<game id="7">
		<path>./Voyage.chd</path>
		<name>voyage</name>
		<favorite>true</favorite>
		<shelf row="2">B&W</shelf>
		<playcount>12</playcount>
	</game>
	<folder><path>./Sea</path></folder>
	<game><path>./Foreign.chd</path><name>Only here</name></game>
</gameList>
"#;
    let fields = [
        (Field::Title, "Voyage"),
        (Field::Favorite, "false"),
        (Field::PlayCount, "3"),
        (Field::PlayTime, "60"),
    ];
    let new = write(&es_de(), &[game("Voyage.chd", &fields)], Some(old));
    let expected = old
        .replace("<name>voyage</name>", "<name>Voyage</name>")
        .replace("</playcount>", "</playcount>\n\t\t<playtime>60</playtime>");
    assert_eq!(new, expected);
}

#[test]
fn a_list_with_every_known_tag_and_an_invented_one_is_unchanged_without_news() {
    let tags = "name sortname collectionsortname desc rating releasedate developer publisher genre \
        players family tags genreid genres arcadesystemname aliases licences region lang favorite \
        hidden kidgame completed broken nogamecount nomultiscrape hidemetadata adult playcount \
        lastplayed playtime gametime timeplayed emulator core ratio rotation altemulator controller \
        screen folderlink crc32 md5 hash cheevosHash cheevosId scrap multidisk parent \
        defaultversion lastPatch supporttype image thumbnail video marquee wheel fanart titleshot \
        boxart boxback cartridge mix bezel magazine manual map box logo tips governor invented";
    let elements: String =
        tags.split_whitespace().map(|tag| format!("\r\n  <{tag} >1 & 2</{tag} >")).collect();
    let old = format!(
        "\u{feff}<gameList  hashversion='1'><game id = '5'><path>./V.chd</path>{elements}\
         <maps><map title=\"a\" path=\"b\"/></maps></game></gameList><!-- end -->"
    );
    for product in ["es-de", "batocera", "retropie", "recalbox", "arkos", "allium"] {
        let target = target(product, "path = \"x\"", "title=name", "a|cover|b");
        assert_eq!(write(&target, &[game("V.chd", &[])], Some(&old)), old, "{product}");

        let entries = read(old.as_bytes(), Dialect::of(product)).unwrap().entries;
        let known = entries[0].fields.len() + entries[0].media.len() + entries[0].extra.len();
        // `@id` and `maps`. Recalbox also takes the picture out of `maps`.
        let maps = usize::from(product == "recalbox");
        assert_eq!(known, tags.split_whitespace().count() + 2 + maps, "{product}");
    }
}

#[test]
fn a_missing_field_is_left_alone_and_an_empty_one_is_cleared() {
    let old = "<gameList>\n\t<game>\n\t\t<path>./V.chd</path>\n\t\t<name>My title</name>\n\t\t<desc>Text</desc>\n\t</game>\n</gameList>\n";
    assert_eq!(write(&es_de(), &[game("V.chd", &[])], Some(old)), old);

    let cleared = write(&es_de(), &[game("V.chd", &[(Field::Description, "")])], Some(old));
    assert_eq!(cleared, old.replace("\n\t\t<desc>Text</desc>", ""));
    let rated = old.replace("desc>", "rating>").replace("Text", "0.8");
    let cleared = write(&es_de(), &[game("V.chd", &[(Field::Rating, "")])], Some(&rated));
    assert_eq!(cleared, old.replace("\n\t\t<desc>Text</desc>", ""));
    // Without a title every program shows the file name.
    let cleared = write(&es_de(), &[game("V.chd", &[(Field::Title, "")])], Some(old));
    assert_eq!(cleared, old.replace("My title", "V"));
}

#[test]
fn a_game_is_found_by_any_way_to_write_its_path() {
    let new = [game("Sea/V.chd", &[(Field::Title, "New")])];
    for (product, path) in [
        ("retropie", "Sea/V.chd"),
        ("retropie", "././Sea/V.chd"),
        ("retropie", "/home/ada/RetroPie/roms/psx/Sea/V.chd"),
        ("retrobat", r".\Sea\V.chd"),
        ("retrobat", r"D:\RetroBat\roms\psx\Sea\V.chd"),
    ] {
        let target = target(product, "path = \"roms/{folder}\"", "title=name", "a|cover|b");
        let old = format!("<gameList><game><path>{path}</path><name>Old</name></game></gameList>");
        assert_eq!(write(&target, &new, Some(&old)), old.replace("Old", "New"), "{path}");
    }
}

#[test]
fn the_entry_that_counts_is_the_one_that_changes() {
    let old = "<gameList><game><path>./V.chd</path><name>A</name></game>\
               <game><path>./V.chd</path><name>B</name><name>C</name></game></gameList>";
    let new = [game("V.chd", &[(Field::Title, "New")])];
    assert_eq!(write(&es_de(), &new, Some(old)), old.replace(">B<", ">New<"));
    assert_eq!(write(&batocera(), &new, Some(old)), old.replace(">C<", ">New<"));
}

#[test]
fn empty_elements_can_be_filled() {
    let title = [game("V.chd", &[(Field::Title, "V < W")])];
    assert_eq!(
        write(
            &es_de(),
            &title,
            Some("<gameList><game><path>./V.chd</path><name /></game></gameList>")
        ),
        "<gameList><game><path>./V.chd</path><name >V &lt; W</name></game></gameList>"
    );
    let added = "\n\t<game>\n\t\t<path>./V.chd</path>\n\t\t<name>V &lt; W</name>\n\t</game>\n";
    for empty in ["<gameList />", "<gameList ></gameList>"] {
        let list = write(&es_de(), &title, Some(empty));
        assert_eq!(list, format!("<gameList >{added}</gameList>"));
    }
}

#[test]
fn a_list_we_cannot_read_is_an_error_and_not_a_new_list() {
    for broken in ["<gameList><game><path>./V.chd</path>", "not a list", "<config/>"] {
        let result = render(&es_de(), "psx", &[&game("V.chd", &[])], Some(broken.as_bytes()));
        assert!(result.is_err(), "{broken}");
    }
}

#[test]
fn es_de_write_names_no_artwork_and_uses_the_folder_of_a_multi_disc_game() {
    let mut orbit = game("Sea/Orbit.m3u/Orbit.m3u", &[(Field::Title, "Orbit")]);
    let cover = "ES-DE/downloaded_media/psx/covers/Sea/Orbit.m3u.png";
    orbit.media.push((MediaType::Cover, cover.into()));
    let list = write(&es_de(), &[orbit], None);
    assert!(list.contains("<path>./Sea/Orbit.m3u</path>"));
    assert!(!list.contains("covers"));
}

#[test]
fn values_are_written_in_the_programs_form() {
    let fields = [
        (Field::Rating, "0.86"),
        (Field::ReleaseDate, "1998"),
        (Field::Players, "1-4"),
        (Field::Genre, "Racing; Arcade"),
        (Field::PlayTime, "60"),
        (Field::LastPlayed, "2026-05-04T10:15:00"),
        (Field::Hidden, "false"),
        (Field::Developer, "Example\u{7} Works"),
    ];
    let names = "rating=rating release_date=releasedate players=players genre=genre \
                 play_time=time last_played=lastplayed hidden=hidden developer=developer";
    let written = |product: &str| {
        let list = write(
            &target(product, "path = \"x\"", names, "a|cover|b"),
            &[game("V.chd", &fields)],
            None,
        );
        let start = list.find("<developer>").unwrap();
        list[start..].split_whitespace().take_while(|line| *line != "</game>").collect::<String>()
    };
    let common = |genre: &str, players: &str, rating: &str| {
        format!(
            "<developer>ExampleWorks</developer><genre>{genre}</genre><players>{players}</players>\
             <releasedate>19980101T000000</releasedate><rating>{rating}</rating>\
             <time>60</time><lastplayed>20260504T101500</lastplayed>"
        )
    };
    assert_eq!(written("es-de"), common("Racing;Arcade", "1-4", "0.9"));
    assert_eq!(written("batocera"), common("Racing;Arcade", "1-4", "0.86"));
    assert_eq!(written("retropie"), common("Racing;Arcade", "4", "0.86"));
    assert_eq!(written("arkos"), common("Racing;Arcade", "4", "0.86"));
    assert_eq!(written("allium"), common("Racing,Arcade", "1-4", "0.9"));
}

#[test]
fn a_value_we_cannot_convert_changes_nothing() {
    for (field, tag, odd) in [
        (Field::ReleaseDate, "releasedate", "soon"),
        (Field::ReleaseDate, "releasedate", "19é8"),
        (Field::Players, "players", "many"),
        (Field::Rating, "rating", "86%"),
    ] {
        let old = format!("<gameList><game><path>./V.chd</path><{tag}>1</{tag}></game></gameList>");
        assert_eq!(write(&es_de(), &[game("V.chd", &[(field, odd)])], Some(&old)), old);
    }
}

#[test]
fn an_exact_value_isnt_replaced_by_our_rounded_one() {
    let old = "<gameList><game><path>./V.chd</path><rating>0.860000</rating></game></gameList>";
    assert_eq!(write(&es_de(), &[game("V.chd", &[(Field::Rating, "0.86")])], Some(old)), old);
}

#[test]
fn batocera_write_keeps_unknown_tags_and_tags_two_pictures_of_one_kind() {
    let old = r#"<gameList>
	<game id="99001" source="ScreenScraper.fr">
		<path>./Sea/Voyage (EU).cue</path><name>Voyage</name><lang>en,fr</lang>
		<image>./images/Voyage (EU)-image.png</image>
		<gametime>125</gametime><shelf>B2</shelf>
		<scrap name="ScreenScraper" date="20260504T101500"/>
	</game>
</gameList>"#;
    let mut voyage =
        game("Sea/Voyage (EU).cue", &[(Field::Title, "Voyage"), (Field::PlayTime, "5")]);
    voyage.media = vec![
        (MediaType::Cover, "roms/psx/images/Voyage (EU)-thumb.png".into()),
        (MediaType::Cover, "roms/psx/images/Voyage (EU)-image.png".into()),
    ];
    let thumbnail = "<thumbnail>./images/Voyage (EU)-thumb.png</thumbnail>";
    let after = r#"date="20260504T101500"/>"#;
    let expected = old.replace(after, &format!("{after}\n\t\t{thumbnail}"));
    assert_eq!(write(&batocera(), &[voyage], Some(old)), expected);
}

#[test]
fn arkos_write_keeps_the_governor_and_the_hidden_disc() {
    let old = r#"<gameList>
  <game><path>./Voyage.m3u</path><name>Voyage</name>
    <image>./images/Voyage-image.png</image><players>1-2</players><governor>performance</governor></game>
  <game><path>./Voyage (Disc 1).chd</path><name>Voyage (Disc 1)</name><hidden>true</hidden></game>
</gameList>"#;
    let arkos =
        target("arkos", "path = \"{folder}\"", "title=name players=players", "image|cover|x");
    let voyage = game("Voyage.m3u", &[(Field::Title, "Voyage II"), (Field::Players, "1-2")]);
    let new = write(&arkos, &[voyage], Some(old));
    assert_eq!(new, old.replace("<name>Voyage</name>", "<name>Voyage II</name>"));
}

#[test]
fn onion_write_repairs_only_the_name_it_changes() {
    let onion = target(
        "onion",
        "path = \"Roms/{folder}\"",
        "title=name",
        "image|cover|Roms/{folder}/Imgs/{stem}.{ext}",
    );
    let old = "<gameList>\n    <game>\n        <path>./Orbit.gba</path>\n        <name>Orbit & Sun</name>\n    </game>\n</gameList>\n";
    let mut orbit = game("Orbit.gba", &[(Field::Title, "Orbit & Moon")]);
    orbit.media.push((MediaType::Cover, "Roms/psx/Imgs/Orbit.png".into()));
    let new = write(&onion, &[orbit, game("Drift.gba", &[])], Some(old));
    let expected = "<gameList>
    <game>
        <path>./Orbit.gba</path>
        <name>Orbit &amp; Moon</name>
        <image>./Imgs/Orbit.png</image>
    </game>
    <game>
        <path>./Drift.gba</path>
        <name>Drift</name>
    </game>
</gameList>
";
    assert_eq!(new, expected);
}

#[test]
fn an_allium_list_with_other_content_has_another_size() {
    let allium = target("allium", "path = \"Roms/{folder}\"", "title=name", "image|cover|x");
    let old = write(&allium, &[game("V.sfc", &[(Field::Title, "Drift")])], None);
    let new = write(&allium, &[game("V.sfc", &[(Field::Title, "Orbit")])], Some(&old));
    assert_eq!(new, old.replace("Drift", "Orbit") + "\n");
}

#[test]
fn a_pending_edit_wins_only_over_the_list_it_was_made_for() {
    let list = "<gameList>
  <game>
    <path>./Voyage.m3u</path>
    <name>Voyage: Collector's Cut</name>
    <favorite>true</favorite>
    <x-shelf>B2</x-shelf>
  </game>
</gameList>";
    let edit = |size: usize| {
        format!(
            "<?xml version=\"1.0\"?>\n<gameList parentHash=\"{size}\"><game><path>./Voyage.m3u</path>\
             <name>Voyage</name><playcount>3</playcount></game>\
             <game><path>./New.chd</path></game></gameList>"
        )
    };
    let dialect = Dialect::of("knulli");
    let apply = |edit: &str| {
        let pending: [&[u8]; 2] = [b"<gameList parentHash=", edit.as_bytes()];
        let new = with_pending_edits(list.as_bytes(), &pending, "segacd", dialect).unwrap();
        String::from_utf8(new).unwrap()
    };
    let expected = list
        .replace("Voyage: Collector's Cut", "Voyage")
        .replace("</x-shelf>", "</x-shelf>\n    <playcount>3</playcount>")
        .replace("\n</gameList>", "\n  <game><path>./New.chd</path></game>\n</gameList>");
    assert_eq!(apply(&edit(list.len())), expected);
    assert_eq!(apply(&edit(list.len() + 1)), list);
}

#[test]
fn a_damaged_list_never_panics() {
    let old = "\u{feff}<gameList><game id='é'><path>./V.chd</path><name/>&#x;&é;<a b=c><![CDATA[x]]></a>\
               <rating>é</rating><releasedate>1998é1</releasedate></game><!-- é --></gameList>";
    let voyage = game("V.chd", &[(Field::Title, "é"), (Field::ReleaseDate, "1998")]);
    let try_all = |bytes: &[u8]| {
        for target in [es_de(), batocera()] {
            let _ = render(&target, "psx", &[&voyage], Some(bytes));
            let _ = read(bytes, Dialect::of(&target.product));
        }
    };
    for at in 0..old.len() {
        try_all(&old.as_bytes()[..at]);
        for byte in *b"<>&/;'\0 " {
            let mut damaged = old.as_bytes().to_vec();
            damaged[at] = byte;
            try_all(&damaged);
        }
    }
}
