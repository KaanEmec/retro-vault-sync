use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::files::FileKind;
use crate::catalog::releases::{NewPart, NewRelease, Role};
use crate::testing::{details, game, listed_file, media, part, vault, voyage};

fn titles(catalog: &Catalog, filter: &Filter) -> Vec<String> {
    let page = catalog.list(filter, Sort::Title, false, 0, 100).unwrap();
    assert_eq!(page.total as usize, page.rows.len());
    page.rows.into_iter().map(|r| r.title).collect()
}

fn search(catalog: &Catalog, text: &str) -> Vec<String> {
    titles(catalog, &Filter { text: text.into(), ..Filter::default() })
}

fn add_media(catalog: &Catalog, release: i64, kind: MediaType) {
    let path = format!("media/x/{}/{release}", kind.folder());
    let file = listed_file(catalog, FileKind::Media, &path, 1000);
    catalog.add_media(release, &media(file, kind)).unwrap();
}

/// A game with one file of the given size.
fn sized(catalog: &Catalog, system: &str, title: &str, size: u64) -> i64 {
    let name = format!("{title}.rom");
    let file = listed_file(catalog, FileKind::Rom, &format!("roms/{system}/{name}"), size);
    let parts = vec![part(&name, file, Role::Entry)];
    catalog.add_release(&NewRelease { parts, ..game(system, title) }).unwrap()
}

#[test]
fn a_part_of_the_title_finds_a_game_once_with_all_its_files_and_covers() {
    let (_dir, vault) = vault();
    voyage(&vault);
    let page = vault
        .catalog
        .list(&Filter { text: "voyage".into(), ..Filter::default() }, Sort::Title, false, 0, 100)
        .unwrap();
    assert_eq!((page.total, page.rows.len()), (1, 1));
    let row = &page.rows[0];
    assert_eq!((row.title.as_str(), row.favorite), ("Voyage & Tide", true));
    assert_eq!((row.status, &row.media[..]), (Status::Available, &[MediaType::Cover][..]));
}

#[test]
fn case_accents_and_punctuation_do_not_matter() {
    let catalog = Catalog::in_memory().unwrap();
    for title in ["Voyage & Tide", "Élan", "Mega-Orb \"II\""] {
        catalog.add_release(&game("nes", title)).unwrap();
    }
    for (text, found) in [
        ("VOY", "Voyage & Tide"),
        ("voyage & tide", "Voyage & Tide"),
        ("tide voyage", "Voyage & Tide"),
        ("elan", "Élan"),
        ("E\u{301}LAN", "Élan"),
        ("mega-orb", "Mega-Orb \"II\""),
        ("\"ii", "Mega-Orb \"II\""),
    ] {
        assert_eq!(search(&catalog, text), [found], "{text}");
    }
    assert_eq!(search(&catalog, "voyage AND"), Vec::<String>::new());
    assert_eq!(search(&catalog, " & ").len(), 3, "no word to search for");
}

#[test]
fn file_names_versions_other_titles_genres_tags_and_systems_are_searched() {
    let catalog = Catalog::in_memory().unwrap();
    let file = listed_file(&catalog, FileKind::Rom, "roms/psx/x.bin", 1);
    let values = [
        (Field::Title, "Flight"),
        (Field::SortTitle, "Aviator"),
        (Field::AltTitles, "Hikou"),
        (Field::Revision, "World, set 1"),
        (Field::Genre, "Racing"),
    ];
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    let new = NewRelease {
        details: details(Some(source), &values),
        parts: vec![part("Night Sky.bin", file, Role::Entry)],
        ..game("psx", "")
    };
    let id = catalog.add_release(&new).unwrap();
    catalog.tag(&[id], "Party", true).unwrap();
    for text in [
        "flight",
        "aviator",
        "hikou",
        "flight set 1",
        "night",
        "racing",
        "party",
        "psx",
        "psx racing",
        "ps1",
        "PlayStation",
    ] {
        assert_eq!(search(&catalog, text), ["Flight"], "{text}");
    }
}

#[test]
fn search_follows_an_edit_and_a_deleted_tag() {
    let catalog = Catalog::in_memory().unwrap();
    let id = catalog.add_release(&game("nes", "Flight")).unwrap();
    catalog.tag(&[id], "Party", true).unwrap();
    catalog.edit(&[id], Field::Title, &Edit::Set("Glide".into())).unwrap();
    catalog.delete_tag("Party").unwrap();
    assert_eq!(search(&catalog, "glide"), ["Glide"]);
    assert_eq!(search(&catalog, "flight"), Vec::<String>::new());
    assert_eq!(search(&catalog, "party"), Vec::<String>::new());
}

#[test]
fn missing_videos_combine_with_a_system_and_a_tag() {
    let catalog = Catalog::in_memory().unwrap();
    let add = |system: &str, title: &str, video: bool, tag: bool| {
        let id = catalog.add_release(&game(system, title)).unwrap();
        add_media(&catalog, id, MediaType::Cover);
        if video {
            add_media(&catalog, id, MediaType::Video);
        }
        catalog.tag(&[id], "Party", tag).unwrap();
    };
    add("nes", "A", true, true);
    add("nes", "B", false, true);
    add("nes", "C", false, false);
    add("psx", "D", false, true);

    let mut filter = Filter { missing_media: Some(MediaType::Video), ..Filter::default() };
    assert_eq!(titles(&catalog, &filter), ["B", "C", "D"]);
    filter.system = Some("nes".into());
    filter.tag = Some("party".into());
    assert_eq!(titles(&catalog, &filter), ["B"]);
}

#[test]
fn region_status_favourite_edited_and_a_selection_filter_the_list() {
    let catalog = Catalog::in_memory().unwrap();
    let add = |title: &str, region: &str| {
        let values = [(Field::Title, title), (Field::Region, region)];
        let new = NewRelease { details: details(None, &values), ..game("nes", "") };
        catalog.add_release(&new).unwrap()
    };
    let (a, b) = (add("A", "Europe; USA"), add("B", "Japan"));
    let lost = NewPart { file: None, ..part("c.rom", 0, Role::Entry) };
    catalog.add_release(&NewRelease { parts: vec![lost], ..game("nes", "C") }).unwrap();
    catalog.edit(&[a], Field::Favorite, &Edit::Set("true".into())).unwrap();
    catalog.edit(&[b], Field::Genre, &Edit::Clear).unwrap();

    let none = Filter::default;
    assert_eq!(titles(&catalog, &Filter { region: Some("USA".into()), ..none() }), ["A"]);
    assert_eq!(titles(&catalog, &Filter { status: Some(Status::Missing), ..none() }), ["C"]);
    assert_eq!(titles(&catalog, &Filter { favorite: true, ..none() }), ["A"]);
    assert_eq!(titles(&catalog, &Filter { edited: true, ..none() }), ["B"]);
    assert_eq!(titles(&catalog, &Filter { among: Some(vec![a, b]), ..none() }), ["A", "B"]);
    assert_eq!(catalog.regions().unwrap(), ["Europe", "Japan", "USA"]);
}

#[test]
fn pages_share_no_game_and_skip_none() {
    let catalog = Catalog::in_memory().unwrap();
    for _ in 0..25 {
        catalog.add_release(&game("nes", "Same title")).unwrap();
    }
    for reverse in [false, true] {
        let all = catalog.list_ids(&Filter::default(), Sort::Title, reverse).unwrap();
        let mut paged = Vec::new();
        for offset in [0, 10, 20] {
            let page = catalog.list(&Filter::default(), Sort::Title, reverse, offset, 10).unwrap();
            assert_eq!(page.total, 25);
            paged.extend(page.rows.iter().map(|r| r.id));
        }
        assert_eq!(paged, all);
        paged.sort();
        paged.dedup();
        assert_eq!(paged.len(), 25);
    }
}

#[test]
fn games_sort_by_their_sort_title_without_case_and_accents() {
    let catalog = Catalog::in_memory().unwrap();
    for title in ["Zoom", "Élan", "eagle", "Fable"] {
        catalog.add_release(&game("nes", title)).unwrap();
    }
    let values = [(Field::Title, "The Comet"), (Field::SortTitle, "Comet, The")];
    let new = NewRelease { details: details(None, &values), ..game("nes", "") };
    catalog.add_release(&new).unwrap();
    let sorted = titles(&catalog, &Filter::default());
    assert_eq!(sorted, ["The Comet", "eagle", "Élan", "Fable", "Zoom"]);
}

#[test]
fn a_new_title_takes_the_sort_title_along_that_the_app_worked_out() {
    let catalog = Catalog::in_memory().unwrap();
    let guess = [(Field::Title, "The Comet"), (Field::SortTitle, "Comet, The")];
    let guess = NewRelease { details: details(None, &guess), ..game("nes", "") };
    let guess = catalog.add_release(&guess).unwrap();
    let source = catalog.add_source("es-de", None, "/cards/old").unwrap();
    let said = [(Field::Title, "Zoom"), (Field::SortTitle, "Fable")];
    let said = NewRelease { details: details(Some(source), &said), ..game("nes", "") };
    let said = catalog.add_release(&said).unwrap();
    let sort_title = |id| {
        let release = catalog.releases(&[id]).unwrap().remove(0);
        release.shown(Field::SortTitle).map(String::from)
    };
    assert_eq!(sort_title(guess).as_deref(), Some("Comet, The"));

    for (id, title) in [(guess, "The Xenon"), (said, "Alpha")] {
        catalog.edit(&[id], Field::Title, &Edit::Set(title.into())).unwrap();
    }
    assert_eq!(sort_title(guess).as_deref(), Some("Xenon, The"));
    assert_eq!(sort_title(said).as_deref(), Some("Fable"), "the source said so");
    assert_eq!(titles(&catalog, &Filter::default()), ["Alpha", "The Xenon"]);

    catalog.edit(&[guess], Field::Title, &Edit::Set("Aviator".into())).unwrap();
    assert_eq!(sort_title(guess), None);
    assert_eq!(titles(&catalog, &Filter::default()), ["Aviator", "Alpha"]);
}

#[test]
fn games_with_one_title_show_their_file_where_the_version_is_no_help() {
    let catalog = Catalog::in_memory().unwrap();
    let add = |system: &str, title: &str, version: &str, file: &str| {
        let path = format!("roms/{system}/{file}");
        let parts = vec![part(file, listed_file(&catalog, FileKind::Rom, &path, 1), Role::Entry)];
        let values = [(Field::Title, title), (Field::Revision, version)];
        let values = if version.is_empty() { &values[..1] } else { &values };
        let new = NewRelease { parts, details: details(None, values), ..game(system, "") };
        catalog.add_release(&new).unwrap()
    };
    let set = add("arcade", "Orbit Kite", "World, set 1", "kite.zip");
    add("arcade", "Orbit Kite", "bootleg", "kiteb.zip");
    add("arcade", "Orbit kite", "", "kitec.zip");
    add("arcade", "Orbit Kite", "", "kited.zip");
    add("nes", "Orbit Kite", "", "Orbit Kite.nes");
    add("nes", "Comet", "Rev 1", "Comet (USA).nes");
    let again = add("nes", "Comet", "rev 1", "Comet (Europe).nes");
    let seen = |filter: &Filter| -> Vec<(Option<String>, Option<String>)> {
        let page = catalog.list(filter, Sort::Title, false, 0, 100).unwrap();
        page.rows.into_iter().map(|row| (row.version, row.file_name)).collect()
    };
    let row = |version: &str, file: &str| {
        let text = |text: &str| Some(text.to_string()).filter(|text| !text.is_empty());
        (text(version), text(file))
    };
    let all = [
        row("Rev 1", "Comet (USA).nes"),
        row("rev 1", "Comet (Europe).nes"),
        row("World, set 1", ""),
        row("bootleg", ""),
        row("", "kitec.zip"),
        row("", "kited.zip"),
        row("", ""),
    ];
    assert_eq!(seen(&Filter::default()), all);
    // The other games count too when a search hides them.
    let one = Filter { among: Some(vec![again]), ..Filter::default() };
    assert_eq!(seen(&one), all[1..2]);

    catalog.edit(&[again], Field::Revision, &Edit::Set("Rev 2".into())).unwrap();
    assert_eq!(seen(&one), [row("Rev 2", "")]);
    catalog.edit(&[set], Field::Revision, &Edit::Clear).unwrap();
    let set = Filter { among: Some(vec![set]), ..Filter::default() };
    assert_eq!(seen(&set), [row("", "kite.zip")]);
}

#[test]
fn games_sort_by_size_and_status() {
    let catalog = Catalog::in_memory().unwrap();
    sized(&catalog, "nes", "Big", 300);
    let small = sized(&catalog, "nes", "Small", 5);
    let file = catalog.releases(&[small]).unwrap()[0].parts[0].file.as_ref().unwrap().id;
    catalog.set_status(&[file], Status::Changed).unwrap();
    let first = |sort, reverse| {
        let page = catalog.list(&Filter::default(), sort, reverse, 0, 1).unwrap();
        page.rows[0].title.clone()
    };
    assert_eq!(first(Sort::Size, false), "Small");
    assert_eq!(first(Sort::Size, true), "Big");
    assert_eq!(first(Sort::Status, true), "Small", "the worst first");
}

#[test]
fn counts_per_system_ignore_the_chosen_system_but_not_the_other_filters() {
    let catalog = Catalog::in_memory().unwrap();
    for (system, title) in [("nes", "Orb"), ("nes", "Flight"), ("psx", "Orbit")] {
        catalog.add_release(&game(system, title)).unwrap();
    }
    let filter = Filter { text: "orb".into(), system: Some("nes".into()), ..Filter::default() };
    let page = catalog.list(&filter, Sort::Title, false, 0, 10).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.systems, [("nes".to_string(), 1), ("psx".to_string(), 1)]);
}

#[test]
fn a_game_without_a_title_shows_its_file_name() {
    let catalog = Catalog::in_memory().unwrap();
    let id = sized(&catalog, "nes", "Orbit (Europe)", 5);
    catalog.edit(&[id], Field::Title, &Edit::Clear).unwrap();
    assert_eq!(titles(&catalog, &Filter::default()), ["Orbit (Europe)"]);
}

#[test]
fn sets_that_other_games_need_are_not_listed() {
    let catalog = Catalog::in_memory().unwrap();
    let kind = ReleaseKind::Needed;
    catalog.add_release(&NewRelease { kind, ..game("arcade", "Board BIOS") }).unwrap();
    assert_eq!(titles(&catalog, &Filter::default()), Vec::<String>::new());
}

#[test]
fn a_rebuilt_index_gives_the_same_results() {
    let (_dir, vault) = vault();
    let catalog = &vault.catalog;
    let id = voyage(&vault);
    catalog.tag(&[id], "Party", true).unwrap();
    sized(catalog, "nes", "Flight", 3);
    let queries = ["", "voy", "party", "night", "flight", "nothing"];
    let results = || {
        queries.map(|text| {
            let filter = Filter { text: text.into(), ..Filter::default() };
            catalog.list(&filter, Sort::Title, false, 0, 10).unwrap()
        })
    };
    let before = results();
    catalog.db.execute_batch("DROP TABLE listing; DROP TABLE search;").unwrap();
    catalog.rebuild_search().unwrap();
    assert_eq!(results(), before);
}

#[test]
fn the_size_of_a_scope_has_the_games_and_the_main_media_that_were_asked_for() {
    let catalog = Catalog::in_memory().unwrap();
    let [flight, voyage] =
        [("Flight", 10), ("Voyage", 20)].map(|(title, size)| sized(&catalog, "nes", title, size));
    let orbit = sized(&catalog, "gba", "Orbit", 40);
    let gone = NewPart { file: None, ..part("Gone.gba", 0, Role::Entry) };
    catalog.add_release(&NewRelease { parts: vec![gone], ..game("gba", "Gone") }).unwrap();
    add_media(&catalog, flight, MediaType::Cover);
    add_media(&catalog, flight, MediaType::Video);
    add_media(&catalog, orbit, MediaType::Cover);
    // Of two covers one is shown.
    let other = listed_file(&catalog, FileKind::Media, "media/x/covers/other", 7);
    catalog.add_media(flight, &media(other, MediaType::Cover)).unwrap();

    let size = |systems: &[&str], added: &[i64], removed: &[i64], kinds: &[MediaType]| {
        let scope = Scope {
            systems: systems.iter().map(|id| id.to_string()).collect(),
            added: added.to_vec(),
            removed: removed.to_vec(),
        };
        let all = ["nes", "gba"].map(String::from);
        let result = catalog.size_of(&scope, &all, kinds, 1).unwrap();
        // The rows are derived, so building them again changes nothing.
        catalog.rebuild_search().unwrap();
        assert_eq!(catalog.size_of(&scope, &all, kinds, 1).unwrap(), result);
        assert_eq!(catalog.size_of(&scope, &[], kinds, 1).unwrap(), (0, 0));
        result
    };
    let both = [MediaType::Cover, MediaType::Video];
    assert_eq!(size(&["nes"], &[], &[], &both), (2, 2030));
    assert_eq!(size(&["nes"], &[], &[], &[MediaType::Cover]), (2, 1030));
    assert_eq!(size(&["nes"], &[orbit], &[voyage], &[]), (2, 50));
    assert_eq!(size(&[], &[orbit], &[], &both), (1, 1040));
    assert_eq!(size(&["gba"], &[], &[], &[]), (1, 40), "a game without its file stays behind");
    assert_eq!(size(&[], &[], &[], &both), (0, 0));
    let scope = Scope { added: vec![orbit], ..Scope::default() };
    let in_blocks = catalog.size_of(&scope, &["gba".into()], &both, 512).unwrap();
    assert_eq!(in_blocks, (1, 512 + 1024));
}
