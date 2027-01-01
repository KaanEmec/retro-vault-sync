use super::*;

/// One line of the research's test vectors. Empty means not present.
struct Vector {
    name: &'static str,
    style: Style,
    title: &'static str,
    regions: &'static str,
    languages: &'static str,
    revision: &'static str,
    /// Disc number, `of`, side, track.
    disc: (Option<u32>, Option<u32>, Option<char>, Option<u32>),
    flags: &'static [(Flag, &'static str)],
}

const PLAIN: Vector = Vector {
    name: "",
    style: Style::NoIntro,
    title: "",
    regions: "",
    languages: "",
    revision: "",
    disc: (None, None, None, None),
    flags: &[],
};

fn disc(number: u32) -> (Option<u32>, Option<u32>, Option<char>, Option<u32>) {
    (Some(number), None, None, None)
}

#[rustfmt::skip]
fn vectors() -> Vec<Vector> {
    use Flag::*;
    use Style::*;
    let v = |name, style, title| Vector { name, style, title, ..PLAIN };
    vec![
        Vector { regions: "USA", ..v("Star Hopper (USA).sfc", NoIntro, "Star Hopper") },
        Vector { regions: "Europe", languages: "En,Fr,De", revision: "Rev 1",
            ..v("Sleeping Robot, The - A New Dawn (Europe) (En,Fr,De) (Rev 1).gba", NoIntro, "The Sleeping Robot - A New Dawn") },
        Vector { regions: "Japan,USA", languages: "En", ..v("Metro Runner (Japan, USA) (En).md", NoIntro, "Metro Runner") },
        Vector { regions: "USA", flags: &[(Beta, "2")], ..v("Moon Farm (USA) (Beta 2) (1994-03-11).sfc", NoIntro, "Moon Farm") },
        Vector { regions: "Japan", flags: &[(Proto, "")], ..v("Moon Farm (Japan) (Proto).gb", NoIntro, "Moon Farm") },
        Vector { regions: "World", revision: "v1.1", flags: &[(Bios, "")], ..v("[BIOS] Handy Boy (World) (v1.1).bin", NoIntro, "Handy Boy") },
        Vector { regions: "World", flags: &[(Aftermarket, ""), (Unlicensed, "")],
            ..v("Tiny Kart (World) (Aftermarket) (Unl).nes", NoIntro, "Tiny Kart") },
        Vector { regions: "UK", languages: "Uk,Ru", ..v("Tiny Kart (UK) (Uk,Ru).gba", NoIntro, "Tiny Kart") },
        Vector { regions: "USA", disc: disc(1), ..v("Dune Patrol (USA) (Disc 1).cue", Redump, "Dune Patrol") },
        Vector { regions: "USA", disc: disc(2), ..v("Dune Patrol (USA) (Disc 2) (Bonus Disc).chd", Redump, "Dune Patrol") },
        Vector { regions: "USA", disc: (Some(1), None, None, Some(2)), ..v("Dune Patrol (USA) (Disc 1) (Track 02).bin", Redump, "Dune Patrol") },
        Vector { regions: "Europe", revision: "Rev 2", disc: disc(1), ..v("Orbit 9 (Europe) (Disc A) (Rev 2).chd", Redump, "Orbit 9") },
        Vector { regions: "Export", ..v("Iron Harbor (Export).iso", Redump, "Iron Harbor") },
        Vector { regions: "USA", revision: "v1.2", disc: (Some(1), Some(2), Some('A'), None),
            flags: &[(Cracked, "ABC"), (Alternate, "2")],
            ..v("Pixel Miner v1.2 (1988)(Fable Soft)(US)(Disk 1 of 2 Side A)[cr ABC][a2].adf", Tosec, "Pixel Miner") },
        Vector { languages: "De", flags: &[(Demo, ""), (PublicDomain, "")],
            ..v("Pixel Miner (demo) (1988-05-xx)(-)(de)(PD).dsk", Tosec, "Pixel Miner") },
        Vector { regions: "UK", ..v("Glass Tower, The (19xx)(Loom)(GB)(M3)[aka Tower].tap", Tosec, "The Glass Tower") },
        Vector { regions: "USA", revision: "V1.1", flags: &[(Verified, "")], ..v("Star Hopper (U) (V1.1) [!].smc", GoodTools, "Star Hopper") },
        Vector { regions: "Japan,USA,Europe", languages: "Fr", flags: &[(Translation, "Fre1.0_Group")],
            ..v("Star Hopper (JUE) [T+Fre1.0_Group].smc", GoodTools, "Star Hopper") },
        Vector { regions: "Europe", flags: &[(BadDump, "2")], ..v("Star Hopper (E) [b2].smc", GoodTools, "Star Hopper") },
        Vector { regions: "France", flags: &[(Hack, "1C")], ..v("Moon Farm (F) [h1C].gb", GoodTools, "Moon Farm") },
        v("Cloud Diver [0100ABCDEF012000][v0].nsp", Switch, "Cloud Diver"),
        Vector { flags: &[(Update, "")], ..v("Cloud Diver [UPD] [0100ABCDEF012800][v131072].nsp", Switch, "Cloud Diver") },
        Vector { flags: &[(AddOn, "")], ..v("Cloud Diver [Extra Stage] [0100ABCDEF013001][v0].nsp", Switch, "Cloud Diver") },
        Vector { revision: "v1.2", disc: (None, Some(2), None, None), ..v("StarHopper_v1.2_AGA_2Disk.lha", Whdload, "Star Hopper") },
        Vector { disc: disc(1), ..v("Dune Patrol (CD1).img", Free, "Dune Patrol") },
        v("03 - Star Hopper.zip", Free, "03 - Star Hopper"),
        v("1942 Squadron.nes", Free, "1942 Squadron"),
        v("Agent (Double) Zero.iso", Free, "Agent (Double) Zero"),
        v("Star Hopper (USA.sfc", Free, "Star Hopper (USA"),
        Vector { regions: "France", ..v("\u{c9}toile (France).sfc", NoIntro, "\u{c9}toile") },
        Vector { regions: "France", ..v("E\u{301}toile (France).sfc", NoIntro, "E\u{301}toile") },
        Vector { regions: "USA", revision: "Rev A; Rev 1", ..v("Star Hopper (USA) (Rev A) (Rev 1).sfc", NoIntro, "Star Hopper") },
    ]
}

#[test]
fn every_test_vector_is_read_as_the_research_says() {
    // The revision of a Switch name is checked below.
    for v in vectors() {
        let name = parse(v.name, false);
        assert_eq!(name.style, v.style, "style of {}", v.name);
        assert_eq!(name.title, v.title, "title of {}", v.name);
        assert_eq!(name.regions.join(","), v.regions, "regions of {}", v.name);
        assert_eq!(name.languages.join(","), v.languages, "languages of {}", v.name);
        if v.style != Style::Switch {
            let revision = name.revision.as_deref().unwrap_or("");
            assert_eq!(revision, v.revision, "revision of {}", v.name);
        }
        let disc = (name.disc, name.disc_count, name.side, name.track);
        assert_eq!(disc, v.disc, "disc of {}", v.name);
        let flags: Vec<_> =
            name.flags.iter().map(|(f, d)| (*f, d.as_deref().unwrap_or(""))).collect();
        assert_eq!(flags, v.flags, "flags of {}", v.name);
    }
}

#[test]
fn an_arcade_set_name_is_not_split_into_words() {
    for set in ["metrorun.zip", "orbitk.zip", "metrorunj.7z"] {
        let name = parse(set, true);
        assert_eq!(name.style, Style::Arcade);
        assert_eq!(name.title, set.split_once('.').unwrap().0);
        assert!(name.fields().is_empty());
    }
}

#[test]
fn the_details_beside_title_and_region_are_kept() {
    let beta = parse("Moon Farm (USA) (Beta 2) (1994-03-11).sfc", false);
    assert_eq!(beta.date.as_deref(), Some("1994-03-11"));
    assert!(!beta.fields().contains_key(&Field::ReleaseDate));

    let bonus = parse("Dune Patrol (USA) (Disc 2) (Bonus Disc).chd", false);
    assert_eq!(bonus.disc_title.as_deref(), Some("Bonus Disc"));
    assert!(bonus.unknown_tags.is_empty());

    let tosec =
        parse("Pixel Miner v1.2 (1988)(Fable Soft)(US)(Disk 1 of 2 Side A)[cr ABC][a2].adf", false);
    assert_eq!(tosec.publisher.as_deref(), Some("Fable Soft"));
    assert_eq!(tosec.fields()[&Field::ReleaseDate], "1988");

    let unknown_publisher = parse("Pixel Miner (demo) (1988-05-xx)(-)(de)(PD).dsk", false);
    assert_eq!(unknown_publisher.publisher, None);
    assert_eq!(unknown_publisher.fields()[&Field::ReleaseDate], "1988-05");

    let tower = parse("Glass Tower, The (19xx)(Loom)(GB)(M3)[aka Tower].tap", false);
    assert!(tower.unknown_tags.is_empty());
    assert_eq!(tower.alt_title.as_deref(), Some("Tower"));
    assert_eq!(tower.sort_title, "Glass Tower, The");
    assert!(!tower.fields().contains_key(&Field::ReleaseDate));

    let whdload = parse("StarHopper_v1.2_AGA_2Disk.lha", false);
    assert_eq!(whdload.unknown_tags, ["AGA"]);
}

#[test]
fn switch_updates_and_add_ons_have_an_id_and_a_version() {
    for (file, id, revision) in [
        ("Cloud Diver [0100ABCDEF012000][v0].nsp", "0100ABCDEF012000", "v0"),
        ("Cloud Diver [UPD] [0100ABCDEF012800][v131072].nsp", "0100ABCDEF012800", "v131072"),
        ("Cloud Diver [Extra Stage] [0100abcdef013001][v0].nsp", "0100ABCDEF013001", "v0"),
    ] {
        let name = parse(file, false);
        assert_eq!(name.title_id.as_deref(), Some(id));
        assert_eq!(name.revision.as_deref(), Some(revision));
    }
}

#[test]
fn an_unknown_tag_is_kept_and_stays_out_of_the_title() {
    for (file, tags) in [
        ("Star Hopper (USA) (Virtual Console) [x].sfc", &["(Virtual Console)", "[x]"][..]),
        ("Star Hopper (Fan Edition).sfc", &["(Fan Edition)"]),
        ("Star Hopper (USA) (Rev 1) Extra [!].sfc", &["Extra"]),
        ("Star Hopper (Double) (USA) more.sfc", &["more"]),
    ] {
        let name = parse(file, false);
        assert_eq!(name.unknown_tags, tags, "{file}");
        assert!(name.title.starts_with("Star Hopper"), "{file}");
        assert!(!name.title.contains("more"), "{file}");
    }
}

#[test]
fn uk_is_a_region_and_uk_with_a_small_k_is_ukrainian() {
    let name = parse("Tiny Kart (UK) (Uk).gba", false);
    assert_eq!(name.regions, ["UK"]);
    assert_eq!(name.languages, ["Uk"]);
}

#[test]
fn a_copy_number_is_not_a_sega_region() {
    let copy = parse("Star Hopper (1).zip", false);
    assert_eq!((copy.style, copy.regions.len()), (Style::Free, 0));
    let other = parse("Star Hopper (USA) (C).gbc", false);
    assert_eq!(other.regions, ["USA"]);
    assert_eq!(parse("Star Hopper (4) [!].md", false).regions, ["USA"]);
}

#[test]
fn odd_names_are_read_without_panicking() {
    assert_eq!(parse("Star Hopper v1.2", false).title, "Star Hopper v1.2");
    assert_eq!(parse("Star Hopper (USA).sfc . ", false).title, "Star Hopper");
    assert_eq!(parse("(USA).sfc", false).regions, ["USA"]);
    let long = "Long ".repeat(48) + "(USA).sfc";
    assert_eq!(parse(&long, false).title.len(), 239);
    for garbage in ["", ".", "((((", "))]]", "[", "(\u{e9}", "_v1.lha", "a\u{0}b"] {
        parse(garbage, false);
        disc_name(garbage);
        title_key(garbage);
    }
    parse(&"(".repeat(100_000), false);
}

#[test]
fn the_title_key_ignores_case_accents_articles_and_normal_form() {
    assert_eq!(title_key("\u{c9}toile"), title_key("E\u{301}toile"));
    assert_eq!(title_key("\u{c9}toile"), "etoile");
    assert_eq!(title_key("STAR HOPPER"), title_key("star hopper"));
    assert_eq!(
        title_key("Sleeping Robot, The - A New Dawn"),
        title_key("The Sleeping Robot: A New Dawn")
    );
    assert_eq!(title_key("Salt & Pepper"), title_key("Salt and Pepper"));
    assert_eq!(title_key("\u{661f}\u{306e}\u{65c5}"), "\u{661f}\u{306e}\u{65c5}");
    assert_ne!(title_key("\u{304c}"), title_key("\u{304b}"));
}

#[test]
fn discs_without_a_playlist_share_the_name_left_over() {
    let discs: Vec<DiscName> = [
        "Dune Patrol (USA) (Disc 1) (Story Disc).chd",
        "Dune Patrol (USA) (Disc 2) (Arena Disc).chd",
        "Dune Patrol (USA) (CD3).chd",
    ]
    .iter()
    .map(|n| disc_name(n).unwrap())
    .collect();
    assert!(discs.iter().all(|d| d.rest == "Dune Patrol (USA)"));
    assert_eq!(discs.iter().map(|d| d.disc).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(discs[0].disc_title.as_deref(), Some("Story Disc"));
}

#[test]
fn region_revision_and_language_keep_disc_groups_apart() {
    let rest = |name| disc_name(name).unwrap().rest;
    assert_eq!(rest("Orbit 9 (Europe) (Disc 1) (Rev 2).cue"), "Orbit 9 (Europe) (Rev 2)");
    assert_eq!(rest("Orbit 9 (Disc 1 of 2)[a].adf"), "Orbit 9 [a]");
    assert_ne!(rest("Orbit 9 (USA) (Disc 1).cue"), rest("Orbit 9 (Europe) (Disc 2).cue"));
}

#[test]
fn every_spelling_of_a_disc_is_recognised() {
    for (tag, disc) in [
        ("Disc 1", 1),
        ("Disc 2 of 3", 2),
        ("Disc B", 2),
        ("Disk 1", 1),
        ("CD 1", 1),
        ("CD1", 1),
        ("Disque 2", 2),
        ("Disco 2", 2),
        ("disco2", 2),
        ("Disc II", 2),
        ("Disc Two", 2),
        ("Tape 1", 1),
        ("Part 1", 1),
        ("File 1 of 3", 1),
        ("Side B", 1),
    ] {
        let found = disc_name(&format!("Orbit 9 ({tag}).img")).map(|d| (d.rest, d.disc));
        assert_eq!(found, Some(("Orbit 9".to_string(), disc)), "{tag}");
    }
    for tag in ["CD-ROM", "Discovery", "Disco", "Side Story"] {
        assert_eq!(disc_name(&format!("Orbit 9 ({tag}).img")), None, "{tag}");
    }
}

#[test]
fn sides_and_tracks_are_removed_too() {
    let side = disc_name("Pixel Miner (Disk 1 Side B).adf").unwrap();
    assert_eq!((side.rest.as_str(), side.disc, side.side), ("Pixel Miner", 1, Some('B')));
    let track = disc_name("Dune Patrol (USA) (Disc 1) (Track 02).bin").unwrap();
    assert_eq!((track.rest.as_str(), track.disc), ("Dune Patrol (USA)", 1));
    assert_eq!(disc_name("Dune Patrol (USA) (Track 02).bin"), None);
    assert_eq!(disc_name("Dune Patrol (USA).cue"), None);
}

#[test]
fn known_words_join_the_version() {
    for (file, version) in [
        ("Star Hopper (USA).sfc", None),
        ("Star Hopper (USA) [!].sfc", None),
        ("Star Hopper (World) (Aftermarket) (Unl).nes", Some("Unlicensed")),
        ("Star Hopper (USA) (Rev 1) (Proto).sfc", Some("Rev 1, Proto")),
        ("Star Hopper (USA) (Beta 2) (1994-03-11).sfc", Some("Beta 2")),
        ("Star Hopper (U) [h1C][a2].smc", Some("Hack, Alternate 2")),
        ("Star Hopper (JUE) [T+Fre1.0_Group].smc", Some("Translation")),
        ("Star Hopper v1.2 (1988)(Fable Soft)[cr ABC][t +2 ABC].adf", {
            Some("v1.2, Cracked by ABC, Trainer +2 ABC")
        }),
        ("Star Hopper (1988)(Fable Soft)(US)(beta).adf", Some("Beta")),
        ("Star Hopper (Hack).zip", Some("Hack")),
        ("Star Hopper (Hack) (Hack).zip", Some("Hack")),
        ("Star Hopper (USA) (Winter Hack by Nobody).sfc", Some("Winter Hack by Nobody")),
        ("Star Hopper (bootleg).md", Some("bootleg")),
        ("Star Hopper (Version 2).lha", Some("Version 2")),
        ("Star Hopper (Hackney Edition) (Version Two).zip", None),
    ] {
        let name = parse(file, false);
        assert_eq!(name.fields().get(&Field::Revision).map(String::as_str), version, "{file}");
        assert!(name.title == "Star Hopper", "{file}: {}", name.title);
    }
}

#[test]
fn a_description_gives_the_title_and_the_version() {
    for (description, title, version) in [
        ("Orbit Kite", "Orbit Kite", None),
        ("Orbit Kite (World, set 2)", "Orbit Kite", Some("World, set 2")),
        ("Orbit Dash (bootleg of Orbit Kite)", "Orbit Dash", Some("bootleg of Orbit Kite")),
        ("Orbit Kite (Japan) (prototype)", "Orbit Kite", Some("Japan, prototype")),
        ("Orbit Kite (V2.1)(Hack)[set 1]", "Orbit Kite", Some("V2.1, Hack, set 1")),
        ("Orbit Kite (V1.0 (Beta), Japan)", "Orbit Kite", Some("V1.0 (Beta), Japan")),
        ("Orbit Kite (Turbo) 97 (Asia)", "Orbit Kite (Turbo) 97", Some("Asia")),
        ("Orbit Kite Mix v0.13", "Orbit Kite Mix v0.13", None),
        ("Orbit Kite (World", "Orbit Kite (World", None),
        ("Orbit Kite ()", "Orbit Kite", None),
        ("Kite, The (World)", "The Kite", Some("World")),
        ("(Orbit)", "(Orbit)", None),
        (" ", "", None),
    ] {
        let found = described(description);
        assert_eq!((found.0.as_str(), found.1.as_deref()), (title, version), "{description}");
    }
}
