//! Media and details for games that the vault has: the route without new games, the rules,
//! Compare, personal edits and Undo of the whole import.

use super::*;
use crate::catalog::edits::Edit;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::import::enrich::Effects;
use crate::import::match_certainty::{Likeness, Verdict, candidates, same_files};
use crate::import::plan::Blocker;
use crate::testing::vault;
use fixtures::{Snapshot, png, rom, write};
use formats::model::{Field, MediaType};
use std::collections::BTreeMap;
use std::fs;
use tempfile::{TempDir, tempdir};

/// A card in the layout of ES-DE.
struct Card(TempDir);

impl Card {
    fn new() -> Card {
        Card(tempdir().unwrap())
    }

    fn rom(&self, system: &str, file: &str, bytes: &[u8]) -> &Card {
        write(self.0.path(), &format!("ROMs/{system}/{file}"), bytes);
        self
    }

    /// The game list of a system, with the inner XML of each game.
    fn list(&self, system: &str, games: &[(&str, &str)]) -> &Card {
        let games: String = games
            .iter()
            .map(|(file, inner)| format!("<game><path>./{file}</path>{inner}</game>"))
            .collect();
        let list = format!("<gameList>{games}</gameList>");
        write(self.0.path(), &format!("ES-DE/gamelists/{system}/gamelist.xml"), list.as_bytes());
        self
    }

    fn media(&self, system: &str, folder: &str, file: &str, bytes: &[u8]) -> &Card {
        write(self.0.path(), &format!("ES-DE/downloaded_media/{system}/{folder}/{file}"), bytes);
        self
    }

    fn read(&self) -> Source {
        read(self.0.path())
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot::take(self.0.path())
    }
}

fn cover(colour: u8) -> Vec<u8> {
    png(8, 8, [colour, 0, 0])
}

fn release(vault: &Vault, title: &str) -> Release {
    let found = releases(vault).into_iter().find(|game| game.title() == title);
    found.unwrap_or_else(|| panic!("no game {title}"))
}

fn main_file(game: &Release, kind: MediaType) -> Option<String> {
    let main = game.media.iter().find(|media| media.kind == kind && media.is_main);
    main.map(|media| media.file.path.clone())
}

/// Every game with its parts and their files.
fn game_files(vault: &Vault) -> Vec<String> {
    let parts = releases(vault).into_iter().flat_map(|game| {
        let file = |part: &crate::catalog::releases::Part| part.file.as_ref().map(|f| f.id);
        game.parts
            .iter()
            .map(|part| format!("{} {} {:?}", game.id, part.name, file(part)))
            .collect::<Vec<_>>()
    });
    parts.collect()
}

/// What Undo must bring back: every detail and the main file of every kind.
fn looks(game: &Release) -> (BTreeMap<Field, crate::catalog::edits::FieldValue>, Vec<String>) {
    let main = game.media.iter().filter(|media| media.is_main);
    (game.fields.clone(), main.map(|media| format!("{}={}", media.kind, media.file.path)).collect())
}

fn with_rules(overwrite: Overwrite) -> Choices {
    Choices { overwrite, ..Choices::default() }
}

fn rule_for_all(rule: Rule) -> Choices {
    with_rules(Overwrite { all: rule, ..Overwrite::default() })
}

fn open_questions(vault: &Vault) -> Vec<crate::catalog::questions::Question> {
    vault.catalog.questions(QuestionState::Open).unwrap()
}

/// A vault with Orbit from a first card, with its title and cover.
fn orbit_in_vault(first: &Card) -> (TempDir, Vault) {
    first
        .rom("gb", "Orbit (World).gb", &rom::gb(1))
        .list("gb", &[("Orbit (World).gb", "<name>Orbit</name>")]);
    first.media("gb", "covers", "Orbit (World).png", &cover(1));
    let (dir, vault) = vault();
    assert_eq!(import(&vault, &first.read()).games_added, 1);
    (dir, vault)
}

/// A second card with Orbit, another title, a description and another cover, and a new game.
fn second_card() -> Card {
    let second = Card::new();
    second.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom("gb", "Comet (World).gb", &rom::gb(2));
    let orbit = "<name>Orbit Deluxe</name><desc>A trip around a small moon.</desc>";
    second.list("gb", &[("Orbit (World).gb", orbit), ("Comet (World).gb", "<name>Comet</name>")]);
    second.media("gb", "covers", "Orbit (World).png", &cover(2));
    second
}

#[test]
fn media_and_details_alone_leave_the_games_and_their_files_as_they_were() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let second = second_card();
    second.media("gb", "screenshots", "Orbit (World).png", &cover(3));
    let before = (game_files(&vault), second.snapshot());

    let source = second.read();
    let choices = Choices { no_new_games: true, ..Choices::default() };
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games, plan.staying_games), (0, 1, 1));
    assert_eq!((plan.not_in_vault, plan.effects.filled_details), (1, 1), "Comet, the description");
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let report = start(&vault, &source, &choices, &()).unwrap();

    assert_eq!((report.games_added, report.games_existing, report.questions), (0, 1, 0));
    assert_eq!((report.games_updated, report.filled_details, report.replaced), (1, 1, 0));
    assert_eq!(game_files(&vault), before.0, "the same games with the same game files");
    assert!(before.1.diff(&second.snapshot()).is_empty(), "the source is untouched");
    let orbit = release(&vault, "Orbit");
    assert_eq!(orbit.shown(Field::Description), Some("A trip around a small moon."));
    assert!(main_file(&orbit, MediaType::Cover).unwrap().ends_with("Orbit (World).png"));
    assert!(main_file(&orbit, MediaType::Screenshot).is_some(), "a gap is filled");
    assert_eq!(report.files_written, 1, "only the screenshot, which the game lacked");
}

#[test]
fn bios_files_stay_in_the_source_when_only_media_and_details_come() {
    let dir = tempdir().unwrap();
    fixtures::tree(
        dir.path(),
        &[
            ("system/batocera.conf", b"system.language=en_US\n"),
            ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
            ("bios/scph5501.bin", &fixtures::bytes(3, 524_288)),
        ],
    );
    let source = read(dir.path());
    let (_vault_dir, vault) = vault();
    assert_eq!(planned(&source, &Choices::default(), Some(&vault)).system_files.len(), 1);
    let choices = Choices { no_new_games: true, ..Choices::default() };
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.system_files.len(), plan.staying_games), (0, 1));
    assert_eq!(plan.blockers, [Blocker::NothingNew]);
    let report = start(&vault, &source, &choices, &()).unwrap();
    assert_eq!((report.games_added, report.system_files.len()), (0, 0));
    assert_eq!(vault.catalog.file_count().unwrap(), 0);
}

#[test]
fn a_list_entry_without_its_file_brings_details_and_a_cover_to_the_game_it_named_before() {
    let card = Card::new();
    card.rom("gb", "Orbit (World).gb", &rom::gb(1))
        .list("gb", &[("Orbit (World).gb", "<name>Orbit</name>")]);
    let (_vault_dir, vault) = vault();
    import(&vault, &card.read());
    let files = game_files(&vault);

    fs::remove_file(card.0.path().join("ROMs/gb/Orbit (World).gb")).unwrap();
    let orbit = "<name>Orbit</name><desc>A trip around a small moon.</desc>";
    card.list("gb", &[("Orbit (World).gb", orbit), ("Ghost.gb", "<name>Ghost</name>")]);
    card.media("gb", "covers", "Orbit (World).png", &cover(1));
    let source = card.read();
    let plan = planned(&source, &Choices::default(), Some(&vault));
    assert_eq!((plan.new_games, plan.existing_games, plan.staying_games), (0, 1, 1));

    let report = import(&vault, &source);
    assert_eq!(report.games_added, 0, "a game without a file never comes in");
    assert_eq!(game_files(&vault), files);
    let orbit = release(&vault, "Orbit");
    assert_eq!(orbit.shown(Field::Description), Some("A trip around a small moon."));
    assert!(main_file(&orbit, MediaType::Cover).is_some());
}

#[test]
fn a_list_entry_without_a_file_that_was_accepted_as_a_game_of_the_vault_gives_its_description() {
    let first = Card::new();
    first.rom("snes", "Star Hopper (USA).sfc", &rom::snes(1, false));
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    let ours = releases(&vault)[0].id;

    let second = Card::new();
    second.rom("snes", "Moon Racer (Europe).sfc", &rom::snes(3, false));
    let europe = "<name>Star Hopper EU</name><desc>Hop across Europe.</desc>";
    second.list("snes", &[("Star Hopper (Europe).sfc", europe)]);
    second.media("snes", "covers", "Star Hopper (Europe).png", &cover(4));
    let source = second.read();
    let key = source.games.iter().find(|game| game.name.contains("Hopper")).unwrap().key();
    let matched = [(key.to_string(), ours)].into();
    let choices = Choices { matched, no_new_games: true, ..Choices::default() };
    let report = start(&vault, &source, &choices, &()).unwrap();

    assert_eq!((report.games_added, report.games_existing), (0, 1));
    let game = vault.catalog.releases(&[ours]).unwrap().remove(0);
    assert_eq!(game.shown(Field::Description), Some("Hop across Europe."));
    assert_eq!(game.title(), "Star Hopper", "the title belongs to the other edition");
    assert!(main_file(&game, MediaType::Cover).is_some());

    // Overwrite all doesn't make another edition's details more than fillers of gaps.
    let europe = "<name>Star Hopper EU</name><desc>Hop around Europe.</desc>";
    second.list("snes", &[("Star Hopper (Europe).sfc", europe)]);
    let choices = Choices { overwrite: rule_for_all(Rule::Overwrite).overwrite, ..choices };
    start(&vault, &second.read(), &choices, &()).unwrap();
    let game = vault.catalog.releases(&[ours]).unwrap().remove(0);
    assert_eq!(game.shown(Field::Description), Some("Hop across Europe."));
}

#[test]
fn fill_gaps_only_keeps_everything_the_game_has_and_asks_nothing() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let had = main_file(&release(&vault, "Orbit"), MediaType::Cover);

    let report = import(&vault, &second_card().read());
    assert_eq!((report.games_added, report.questions), (1, 0));
    let orbit = release(&vault, "Orbit");
    assert_eq!(orbit.shown(Field::Description), Some("A trip around a small moon."));
    assert_eq!((main_file(&orbit, MediaType::Cover), orbit.media.len()), (had, 1));
    assert!(open_questions(&vault).is_empty());
}

#[test]
fn the_same_card_with_a_changed_title_keeps_the_vaults_under_fill_gaps_and_asks_under_ask() {
    let card = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&card);
    card.list("gb", &[("Orbit (World).gb", "<name>Orbit Returns</name>")]);

    let report = import(&vault, &card.read());
    assert_eq!(report.questions, 0);
    assert_eq!(titles(&vault), ["Orbit"], "nobody edited it, and it is no gap");
    let report = import_asking(&vault, &card.read());
    assert_eq!(report.questions, 1);
    let Proposal::Field { field, value, .. } = &open_questions(&vault)[0].proposal else {
        panic!()
    };
    assert_eq!((*field, value.as_str()), (Field::Title, "Orbit Returns"));
    assert_eq!(titles(&vault), ["Orbit"]);
}

#[test]
fn overwrite_all_makes_the_new_cover_the_main_one_and_the_old_one_can_be_chosen_again() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let old = release(&vault, "Orbit").media[0].clone();

    let report = start(&vault, &second_card().read(), &rule_for_all(Rule::Overwrite), &());
    assert_eq!(report.unwrap().questions, 0);
    let orbit = release(&vault, "Orbit Deluxe");
    let new = main_file(&orbit, MediaType::Cover).unwrap();
    assert_ne!(new, old.file.path);
    let kept = orbit.media.iter().find(|media| media.id == old.id).expect("the old cover stays");
    assert!(vault.resolve(&kept.file.path).unwrap().is_file());

    vault.catalog.choose_main_media(old.id, MediaType::Cover).unwrap();
    let orbit = release(&vault, "Orbit Deluxe");
    assert_eq!(main_file(&orbit, MediaType::Cover), Some(old.file.path));
    assert!(vault.resolve(&new).unwrap().is_file(), "the new one stays as well");
}

#[test]
fn with_only_videos_set_to_overwrite_nothing_but_videos_changes() {
    let first = Card::new();
    first.media("gb", "videos", "Orbit (World).mp4", &fixtures::bytes(1, 3000));
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let before = release(&vault, "Orbit");
    let second = second_card();
    second.media("gb", "videos", "Orbit (World).mp4", &fixtures::bytes(2, 3000));
    second.media("gb", "screenshots", "Orbit (World).png", &cover(3));

    let only_videos = Overwrite {
        all: Rule::Skip,
        media: [(MediaType::Video, Rule::Overwrite)].into(),
        ..Overwrite::default()
    };
    let choices = Choices { no_new_games: true, ..with_rules(only_videos) };
    let report = start(&vault, &second.read(), &choices, &()).unwrap();

    assert_eq!(report.files_written, 1);
    let after = release(&vault, "Orbit");
    assert_eq!(after.fields, before.fields, "no detail, not even a gap");
    assert_eq!(main_file(&after, MediaType::Cover), main_file(&before, MediaType::Cover));
    assert_eq!(main_file(&after, MediaType::Screenshot), None);
    assert_ne!(main_file(&after, MediaType::Video), main_file(&before, MediaType::Video));
    let others =
        |game: &Release| game.media.iter().filter(|media| media.kind != MediaType::Video).count();
    assert_eq!(others(&after), others(&before));
    assert_eq!(after.media.len(), before.media.len() + 1, "the old video stays");
}

#[test]
fn a_skipped_kind_stays_out_of_new_games_too() {
    let card = second_card();
    let skip = Overwrite {
        media: [(MediaType::Cover, Rule::Skip)].into(),
        details: [(Field::Description, Rule::Skip)].into(),
        ..Overwrite::default()
    };
    let (_vault_dir, vault) = vault();
    let report = start(&vault, &card.read(), &with_rules(skip), &()).unwrap();
    assert_eq!(report.games_added, 2);
    let orbit = release(&vault, "Orbit Deluxe");
    assert_eq!((orbit.shown(Field::Description), orbit.media.len()), (None, 0));
}

#[test]
fn add_beside_keeps_the_main_cover_and_links_the_new_one() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let had = main_file(&release(&vault, "Orbit"), MediaType::Cover);
    let beside =
        Overwrite { media: [(MediaType::Cover, Rule::AddBeside)].into(), ..Default::default() };
    start(&vault, &second_card().read(), &with_rules(beside), &()).unwrap();
    let orbit = release(&vault, "Orbit");
    assert_eq!((main_file(&orbit, MediaType::Cover), orbit.media.len()), (had, 2));
}

#[test]
fn a_detail_or_an_answer_for_one_beside_another_is_refused() {
    let source = second_card().read();
    let beside =
        Overwrite { details: [(Field::Title, Rule::AddBeside)].into(), ..Default::default() };
    let goal = Goal::default();
    assert!(matches!(plan(&source, &with_rules(beside), &goal), Err(crate::Error::Invalid(_))));
    let both = Answered { kind: Kind::Detail(Field::Title), game: None, answer: Answer::KeepBoth };
    let both = Overwrite { answers: vec![both], ..Overwrite::default() };
    assert!(matches!(plan(&source, &with_rules(both), &goal), Err(crate::Error::Invalid(_))));
}

#[test]
fn an_import_from_a_system_or_from_selected_games_brings_media_only_to_those() {
    let first = Card::new();
    first.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom("snes", "Comet.sfc", &rom::snes(2, false));
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    let comet = release(&vault, "Comet").id;
    let second = Card::new();
    second.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom(
        "snes",
        "Comet.sfc",
        &rom::snes(2, false),
    );
    second.rom("gb", "Moon.gb", &rom::gb(3));
    second.media("gb", "covers", "Orbit (World).png", &cover(1));
    second.media("snes", "covers", "Comet.png", &cover(2));
    second.list("gb", &[("Orbit (World).gb", ""), ("Moon.gb", "")]);
    second.list("snes", &[("Comet.sfc", "")]);
    let source = second.read();
    let covers = |vault: &Vault| {
        let mut games = releases(vault);
        games.sort_by_key(|game| game.id);
        games.iter().map(|game| (game.title().to_string(), game.media.len())).collect::<Vec<_>>()
    };

    let limit = Some(Limit::Games([comet].into()));
    let only_comet = Choices { limit, no_new_games: true, ..Choices::default() };
    assert_eq!(planned(&source, &only_comet, Some(&vault)).staying_games, 2);
    start(&vault, &source, &only_comet, &()).unwrap();
    assert_eq!(covers(&vault), [("Orbit".into(), 0), ("Comet".into(), 1)]);

    let limit = Some(Limit::System("gb".into()));
    let only_gb = Choices { limit, no_new_games: true, ..Choices::default() };
    start(&vault, &source, &only_gb, &()).unwrap();
    assert_eq!(covers(&vault), [("Orbit".into(), 1), ("Comet".into(), 1)], "Moon stays out");
}

/// Three games of a first card, the first with a title of the person's own, and a second card
/// with other titles and covers for all of them.
fn three_differing(first: &Card, second: &Card) -> (TempDir, Vault) {
    let names = ["Orbit", "Comet", "Moon"];
    for (seed, name) in names.iter().enumerate() {
        let file = format!("{name} (World).gb");
        first.rom("gb", &file, &rom::gb(seed as u64));
        first.media("gb", "covers", &format!("{name} (World).png"), &cover(seed as u8));
        second.rom("gb", &file, &rom::gb(seed as u64));
        second.media("gb", "covers", &format!("{name} (World).png"), &cover(10 + seed as u8));
    }
    for (card, suffix) in [(first, ""), (second, " II")] {
        let list = names
            .map(|name| (format!("{name} (World).gb"), format!("<name>{name}{suffix}</name>")));
        let games: Vec<(&str, &str)> = list.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        card.list("gb", &games);
    }
    let (dir, vault) = vault();
    import(&vault, &first.read());
    let orbit = release(&vault, "Orbit").id;
    vault.catalog.edit(&[orbit], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
    (dir, vault)
}

#[test]
fn asked_differences_stand_side_by_side_and_one_answer_settles_the_rest_of_a_kind() {
    let (first, second) = (Card::new(), Card::new());
    let (_vault_dir, vault) = three_differing(&first, &second);
    let source = second.read();
    let compared = compare(&source, &vault, &()).unwrap();
    let ask = rule_for_all(Rule::Ask);
    let found = differences(&vault, &source, &compared, &ask, &[]).unwrap();
    assert_eq!(found.len(), 6, "{found:?}");
    let title = found.iter().find(|d| d.kind == Kind::Detail(Field::Title) && d.edited).unwrap();
    assert_eq!((title.old.as_deref(), title.new.as_str()), (Some("My Orbit"), "Orbit II"));
    let orbit_key = title.game.clone();
    let cover_of_orbit = found
        .iter()
        .find(|d| d.game == orbit_key && d.kind == Kind::Media(MediaType::Cover))
        .unwrap();
    assert!(cover_of_orbit.old.as_ref().unwrap().starts_with("media/gb/covers/"));
    assert!(cover_of_orbit.new.ends_with("Orbit (World).png"));

    let answer =
        |kind, game: Option<&str>, answer| Answered { kind, game: game.map(String::from), answer };
    let cover = Kind::Media(MediaType::Cover);
    let answers = vec![
        answer(cover, Some(&orbit_key), Answer::KeepMine),
        answer(cover, None, Answer::TakeNew),
        answer(Kind::Detail(Field::Title), None, Answer::TakeNew),
    ];
    let choices = with_rules(Overwrite { all: Rule::Ask, answers, ..Overwrite::default() });
    let plan = planned(&source, &choices, Some(&vault));
    let effects = Effects { replaced: 4, questions: 6, unanswered: 1, ..Effects::default() };
    assert_eq!(plan.effects, effects, "titles and covers of Comet and Moon");
    let kinds: Vec<_> = plan.kinds.iter().map(|count| (count.kind, count.differ)).collect();
    assert_eq!(kinds, [(cover, 3), (Kind::Detail(Field::Title), 3)]);
    let report = start(&vault, &source, &choices, &()).unwrap();

    assert_eq!(report.questions, 1, "only the edited title waits in Needs attention");
    assert_eq!((report.replaced, report.games_updated), (4, 2));
    assert_eq!(report.files_written, 2, "the cover that was kept isn't copied");
    let titles = titles(&vault);
    assert_eq!(titles, ["Comet II", "Moon II", "My Orbit"]);
    let orbit = release(&vault, "My Orbit");
    assert_eq!(orbit.media.len(), 1);
    let comet = release(&vault, "Comet II");
    assert!(comet.media.iter().any(|media| media.is_main && media.chosen));
    let asked = open_questions(&vault);
    assert_eq!((asked.len(), asked[0].group.as_str()), (1, "field:title"));
    let Proposal::Field { value, .. } = &asked[0].proposal else { panic!() };
    assert_eq!(value, "Orbit II");
}

#[test]
fn an_edited_title_is_never_replaced_by_a_rule_for_all_games() {
    let (first, second) = (Card::new(), Card::new());
    let (_vault_dir, vault) = three_differing(&first, &second);
    let (source, overwrite) = (second.read(), rule_for_all(Rule::Overwrite));
    let effects = planned(&source, &overwrite, Some(&vault)).effects;
    assert_eq!((effects.replaced, effects.edits_kept), (5, 1), "two titles and three covers");
    let report = start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!((report.edits_kept, report.questions, report.replaced), (1, 0, 5));
    assert_eq!(titles(&vault), ["Comet II", "Moon II", "My Orbit"]);

    // Only an answer for that one game can replace it.
    let source = second.read();
    let key =
        source.games.iter().find(|game| game.name == "Orbit (World).gb").unwrap().key().to_string();
    let title = Kind::Detail(Field::Title);
    let rest = Answered { kind: title, game: None, answer: Answer::TakeNew };
    let ask = |answers| with_rules(Overwrite { all: Rule::Ask, answers, ..Overwrite::default() });
    start(&vault, &source, &ask(vec![rest.clone()]), &()).unwrap();
    assert_eq!(titles(&vault), ["Comet II", "Moon II", "My Orbit"]);
    let own = Answered { game: Some(key), ..rest };
    start(&vault, &source, &ask(vec![own]), &()).unwrap();
    assert_eq!(titles(&vault), ["Comet II", "Moon II", "Orbit II"]);
}

#[test]
fn undo_brings_back_every_detail_and_main_picture_and_takes_away_what_the_import_added() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let before = looks(&release(&vault, "Orbit"));
    let (files_before, paths_before) =
        (vault.catalog.file_count().unwrap(), Snapshot::take(vault.root()));
    let second = second_card();
    let card_before = second.snapshot();
    let report = start(&vault, &second.read(), &rule_for_all(Rule::Overwrite), &()).unwrap();
    assert_eq!(report.games_added, 1);
    let orbit = release(&vault, "Orbit Deluxe");
    let new_cover = main_file(&orbit, MediaType::Cover).unwrap();

    let preview = undo_preview(&vault).unwrap().unwrap();
    assert_eq!((preview.games_added, preview.games_changed), (1, 1));
    assert!(preview.edited_since.is_empty());
    vault.catalog.edit(&[orbit.id], Field::Title, &Edit::Set("My Orbit".into())).unwrap();
    assert_eq!(undo_preview(&vault).unwrap().unwrap().edited_since, ["My Orbit"]);

    let seen = undo_preview(&vault).unwrap().unwrap();
    assert!(!was_undone(&vault, seen.operation).unwrap());
    assert!(can_undo(&vault, seen.operation).unwrap());
    undo(&vault, &seen).unwrap();
    assert!(was_undone(&vault, seen.operation).unwrap(), "the report says so");
    assert!(!can_undo(&vault, seen.operation).unwrap());
    assert_eq!(titles(&vault), ["Orbit"]);
    assert_eq!(looks(&release(&vault, "Orbit")), before);
    assert!(!vault.resolve(&new_cover).unwrap().exists(), "the new cover went to the bin");
    assert_eq!(vault.catalog.file_count().unwrap(), files_before);
    let diff = paths_before.diff(&Snapshot::take(vault.root()));
    let is_game_or_media = |path: &&String| path.starts_with("roms/") || path.starts_with("media/");
    let moved: Vec<_> = diff.added.iter().chain(&diff.removed).filter(is_game_or_media).collect();
    assert!(moved.is_empty(), "{moved:?}");
    assert!(card_before.diff(&second.snapshot()).is_empty(), "the source is untouched");
    assert_eq!(undo_preview(&vault).unwrap(), None, "nothing is left to undo");
}

#[test]
fn an_import_can_no_longer_be_undone_once_the_next_one_starts() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let second = second_card();
    start(&vault, &second.read(), &rule_for_all(Rule::Overwrite), &()).unwrap();
    let preview = undo_preview(&vault).unwrap().unwrap();

    let next = begin(&vault, &first.read(), &Choices::default()).unwrap();
    assert_eq!(undo_preview(&vault).unwrap(), None, "an import that runs can't be undone");
    assert!(matches!(undo(&vault, &preview), Err(crate::Error::Refused(_))));
    run(&vault, &first.read(), &Choices::default(), &Reference::none(), next, &()).unwrap();
    assert_eq!(undo_preview(&vault).unwrap(), None, "the last import changed nothing");
    assert_eq!(titles(&vault), ["Comet", "Orbit Deluxe"]);
}

/// D-52: an accepted match gives all of its details only when it is the vault's very file. The
/// plan, Compare and the copy judge it alike: by the checksums that a list entry holds, and for
/// a game with a file by the matcher's verdict, here a file without its copier header.
#[test]
fn an_accepted_match_of_the_very_file_brings_all_its_details_and_another_edition_only_its_description()
 {
    let first = Card::new();
    first.rom("snes", "Star Hopper (USA).sfc", &rom::snes(1, false));
    first.rom("snes", "Lamp Quest (Europe).sfc", &rom::snes(5, false));
    first.rom("snes", "Moon Racer (USA).sfc", &rom::snes(3, true));
    let named = [
        ("Star Hopper (USA).sfc", "<name>Star Hopper</name>"),
        ("Lamp Quest (Europe).sfc", "<name>Lamp Quest</name>"),
        ("Moon Racer (USA).sfc", "<name>Moon Racer</name>"),
    ];
    first.list("snes", &named);
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    // The background reading stores the checksums that a list is compared with.
    recognise(&vault, &Reference::none(), &()).unwrap();
    let id = |title| release(&vault, title).id;
    let (hopper, lamp, racer) = (id("Star Hopper"), id("Lamp Quest"), id("Moon Racer"));

    let second = Card::new();
    second.rom("snes", "Moon Racer (Europe).sfc", &rom::snes(3, false));
    let details = "<name>Plus</name><desc>Hop.</desc><developer>Hop Soft</developer>";
    let entry = |seed: u64| {
        let crc32 = crc32fast::hash(&rom::snes(seed, false));
        format!("{details}<crc32>{crc32:08X}</crc32>")
    };
    // The same file as the vault's, another edition, and the same file without its header.
    let (same, other) = (entry(1), entry(9));
    let listed = [
        ("Star Hopper (USA).sfc", same.as_str()),
        ("Lamp Quest (Europe).sfc", other.as_str()),
        ("Moon Racer (Europe).sfc", details),
    ];
    second.list("snes", &listed);
    let source = second.read();
    let key = |name: &str| source.games.iter().find(|g| g.name.contains(name)).unwrap().key();
    let matched: BTreeMap<String, i64> = [("Hopper", hopper), ("Lamp", lamp), ("Racer", racer)]
        .map(|(name, id)| (key(name).to_string(), id))
        .into();
    let choices = Choices { matched: matched.clone(), no_new_games: true, ..Choices::default() };
    let compared = compare(&source, &vault, &()).unwrap();
    let found =
        candidates(&vault, &source, &compared, &Choices::default(), &Reference::none(), &())
            .unwrap();
    let verdict = |name: &str| {
        let candidate = found.iter().find(|c| source.games[c.game].name.contains(name)).unwrap();
        candidate.suggestions[0].verdict.clone()
    };
    assert_eq!(verdict("Hopper"), Verdict::SameFile, "the checksum that the list holds");
    assert_eq!(verdict("Racer"), Verdict::SameFile, "the file without its header");
    assert_eq!(verdict("Lamp"), Verdict::CantTell(Likeness::FullName));

    let goal = Goal {
        vault: Some(vault.root()),
        compared: Some(&compared),
        candidates: Some(&found),
        ..Goal::default()
    };
    let plan = plan(&source, &choices, &goal).unwrap();
    // Description and developer of both same files, whose title differs, and the other
    // edition's description.
    assert_eq!(plan.effects.filled_details, 5, "{:?}", plan.effects);
    let asked = differences(&vault, &source, &compared, &choices, &found).unwrap();
    let mut titles_asked: Vec<i64> =
        asked.iter().filter(|d| d.kind == Kind::Detail(Field::Title)).map(|d| d.release).collect();
    titles_asked.sort();
    assert_eq!(titles_asked, [hopper, racer], "only the same files' titles differ");
    // The import starts with what Check matches showed.
    let same_files = same_files(&found, &matched);
    assert_eq!(same_files, [key("Hopper").to_string(), key("Racer").to_string()].into());
    let report = start(&vault, &source, &Choices { same_files, ..choices }, &()).unwrap();
    assert_eq!((report.games_added, report.games_existing, report.games_updated), (0, 3, 3));

    let game = |id| vault.catalog.releases(&[id]).unwrap().remove(0);
    for same in [hopper, racer] {
        let same = game(same);
        assert_eq!(same.shown(Field::Developer), Some("Hop Soft"), "a gap of the same file");
        assert_ne!(same.title(), "Plus", "Fill gaps keeps the title");
    }
    let lamp = game(lamp);
    assert_eq!(lamp.shown(Field::Description), Some("Hop."));
    assert_eq!(lamp.shown(Field::Developer), None, "it belongs to the other edition");
    assert_eq!(report.filled_details, 5, "two details for each same file and one description");
}

#[test]
fn media_and_details_alone_add_no_missing_track_extra_file_or_lost_file_to_games_of_the_vault() {
    let track = |number: u32| {
        let name = format!("Wave (World) (Track {number}).bin");
        format!("FILE \"{name}\" BINARY\n  TRACK 0{number} AUDIO\n    INDEX 01 00:00:00\n")
    };
    let sheet = [track(1), track(2)].concat();
    let first = Card::new();
    first.rom("psx", "Wave (World).cue", sheet.as_bytes());
    first.rom("psx", "Wave (World) (Track 1).bin", &fixtures::disc::ps1(1, "ABCD-12345"));
    first.rom("gb", "Orbit (World).gb", &rom::gb(1));
    first.list("psx", &[("Wave (World).cue", "<name>Wave</name>")]);
    let (_vault_dir, vault) = vault();
    assert_eq!(import(&vault, &first.read()).games_added, 2);
    let lost = vault.root().join("roms/gb/Orbit (World).gb");
    fs::remove_file(&lost).unwrap();
    let before = game_files(&vault);
    assert!(before.iter().any(|part| part.ends_with("(Track 2).bin None")), "{before:?}");

    // The same card gets the missing track, a file of subchannel data beside the sheet and a
    // description. It still has the file that the vault lost.
    let second = first;
    second.rom("psx", "Wave (World) (Track 2).bin", &vec![0; 2352 * 40]);
    second.rom("psx", "Wave (World).sbi", b"SBI\0");
    second.list("psx", &[("Wave (World).cue", "<name>Wave</name><desc>Surf.</desc>")]);
    let card_before = second.snapshot();
    let source = second.read();
    let choices = Choices { no_new_games: true, ..Choices::default() };
    let plan = planned(&source, &choices, Some(&vault));
    assert_eq!((plan.needed_bytes, plan.restored.len()), (0, 0));
    let report = start(&vault, &source, &choices, &()).unwrap();

    assert_eq!((report.games_added, report.files_written, report.restored.len()), (0, 0, 0));
    assert_eq!(game_files(&vault), before, "the same games with the same parts and files");
    assert!(!lost.exists(), "a lost file comes back only with an import of games");
    assert_eq!(release(&vault, "Wave").shown(Field::Description), Some("Surf."));
    assert!(card_before.diff(&second.snapshot()).is_empty(), "the source is untouched");
}

#[test]
fn a_main_cover_that_the_person_added_stays_main_under_overwrite_all() {
    let first = Card::new();
    first.rom("gb", "Orbit (World).gb", &rom::gb(1));
    first.list("gb", &[("Orbit (World).gb", "<name>Orbit</name>")]);
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    let own = tempdir().unwrap();
    write(own.path(), "my cover.png", &cover(9));
    let orbit = release(&vault, "Orbit").id;
    crate::media::add(&vault, orbit, MediaType::Cover, &own.path().join("my cover.png"), &())
        .unwrap();
    let mine = main_file(&release(&vault, "Orbit"), MediaType::Cover).unwrap();

    start(&vault, &second_card().read(), &rule_for_all(Rule::Overwrite), &()).unwrap();
    let orbit = release(&vault, "Orbit Deluxe");
    assert_eq!(main_file(&orbit, MediaType::Cover), Some(mine), "the person's choice stays");
    assert_eq!(orbit.media.len(), 2, "the new cover comes in beside it");
}

#[test]
fn undo_is_refused_when_a_game_was_edited_after_the_preview_that_the_person_confirmed() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    start(&vault, &second_card().read(), &rule_for_all(Rule::Overwrite), &()).unwrap();
    let shown = undo_preview(&vault).unwrap().unwrap();
    let orbit = release(&vault, "Orbit Deluxe").id;
    vault.catalog.edit(&[orbit], Field::Title, &Edit::Set("My Orbit".into())).unwrap();

    assert!(matches!(undo(&vault, &shown), Err(crate::Error::Refused(_))));
    assert_eq!(titles(&vault), ["Comet", "My Orbit"], "nothing was undone");
    let again = undo_preview(&vault).unwrap().unwrap();
    assert_eq!(again.edited_since, ["My Orbit"]);
    undo(&vault, &again).unwrap();
    assert_eq!(titles(&vault), ["Orbit"]);
}

#[test]
fn an_import_of_an_earlier_version_that_kept_no_changes_cannot_be_undone() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    start(&vault, &second_card().read(), &rule_for_all(Rule::Overwrite), &()).unwrap();
    assert!(undo_preview(&vault).unwrap().is_some());
    // An earlier version kept nothing for Undo.
    let db = rusqlite::Connection::open(vault.root().join("library.sqlite")).unwrap();
    db.execute("DELETE FROM import_changes", []).unwrap();
    drop(db);

    assert_eq!(undo_preview(&vault).unwrap(), None);
    let shown = ImportUndo {
        operation: vault.catalog.operations().unwrap()[0].id,
        games_added: 1,
        games_changed: 1,
        edited_since: Vec::new(),
        edited_games: Vec::new(),
        system_files_stay: 0,
    };
    assert!(matches!(undo(&vault, &shown), Err(crate::Error::Refused(_))));
    assert_eq!(titles(&vault), ["Comet", "Orbit Deluxe"]);
}

#[test]
fn an_import_that_only_added_covers_beside_or_only_asked_can_be_undone() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let before = release(&vault, "Orbit");
    let second = Card::new();
    second.rom("gb", "Orbit (World).gb", &rom::gb(1));
    second.list("gb", &[("Orbit (World).gb", "<name>Orbit</name>")]);
    second.media("gb", "covers", "Orbit (World).png", &cover(2));
    let beside =
        Overwrite { media: [(MediaType::Cover, Rule::AddBeside)].into(), ..Default::default() };
    start(&vault, &second.read(), &with_rules(beside), &()).unwrap();
    assert_eq!(release(&vault, "Orbit").media.len(), 2);

    let preview = undo_preview(&vault).unwrap().expect("a link beside can be undone");
    assert_eq!((preview.games_added, preview.games_changed), (0, 1));
    undo(&vault, &preview).unwrap();
    assert_eq!(release(&vault, "Orbit").media, before.media);

    second.list("gb", &[("Orbit (World).gb", "<name>Orbit Again</name>")]);
    assert_eq!(import_asking(&vault, &second.read()).questions, 2);
    let preview = undo_preview(&vault).unwrap().expect("questions can be undone");
    assert_eq!((preview.games_added, preview.games_changed), (0, 1));
    undo(&vault, &preview).unwrap();
    assert!(open_questions(&vault).is_empty());
    assert_eq!(release(&vault, "Orbit").media, before.media);
}

#[test]
fn undo_takes_away_open_questions_and_leaves_answered_ones_and_what_they_did() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let second = second_card();
    assert_eq!(import_asking(&vault, &second.read()).questions, 2);
    let questions = open_questions(&vault);
    let title = questions.iter().find(|q| q.group == "field:title").unwrap();
    vault.catalog.answer(&[title.id], QuestionState::Accepted).unwrap();
    assert_eq!(titles(&vault), ["Comet", "Orbit Deluxe"]);

    let preview = undo_preview(&vault).unwrap().unwrap();
    undo(&vault, &preview).unwrap();
    assert_eq!(titles(&vault), ["Orbit Deluxe"], "the answer and what it did stay");
    assert!(open_questions(&vault).is_empty(), "the open question about the cover went");
    let accepted = vault.catalog.questions(QuestionState::Accepted).unwrap();
    assert_eq!(accepted.iter().map(|q| q.id).collect::<Vec<_>>(), [title.id]);
}

#[test]
fn undo_brings_back_what_the_source_remembered_before_the_import() {
    let card = Card::new();
    card.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom("gb", "Comet (World).gb", &rom::gb(2));
    card.list("gb", &[("Orbit (World).gb", "<name>Orbit</name>")]);
    let source = card.read();
    let key = |name: &str| source.games.iter().find(|g| g.name.contains(name)).unwrap().key();
    let (_vault_dir, vault) = vault();
    let only_orbit =
        Choices { picked: Some([key("Orbit").to_string()].into()), ..Choices::default() };
    start(&vault, &source, &only_orbit, &()).unwrap();
    let left_out = remembered(&source, &vault).unwrap().left_out;
    assert_eq!(left_out, [key("Comet").to_string()].into());

    start(&vault, &source, &Choices::default(), &()).unwrap();
    assert!(remembered(&source, &vault).unwrap().left_out.is_empty());
    undo(&vault, &undo_preview(&vault).unwrap().unwrap()).unwrap();
    assert_eq!(titles(&vault), ["Orbit"]);
    assert_eq!(remembered(&source, &vault).unwrap().left_out, left_out);
}

#[test]
fn the_plan_counts_what_the_rules_would_bring_so_overwrite_after_fill_gaps_or_undo_is_not_nothing_new()
 {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let second = second_card();
    let source = second.read();
    let fill = Choices { no_new_games: true, ..Choices::default() };
    let overwrite = Choices { no_new_games: true, ..rule_for_all(Rule::Overwrite) };
    let covers = |choices: &Choices| {
        let plan = planned(&source, choices, Some(&vault));
        let cover = plan.media.iter().find(|total| total.kind == MediaType::Cover);
        (cover.map_or(0, |total| total.files), plan.blockers)
    };
    assert_eq!(covers(&fill), (0, vec![]), "the description fills a gap, the cover none");
    start(&vault, &source, &fill, &()).unwrap();
    assert_eq!(covers(&fill), (0, vec![Blocker::NothingNew]));

    assert_eq!(covers(&overwrite), (1, vec![]), "another title and the cover come");
    start(&vault, &source, &overwrite, &()).unwrap();
    assert_eq!(covers(&overwrite).1, [Blocker::NothingNew]);
    undo(&vault, &undo_preview(&vault).unwrap().unwrap()).unwrap();
    assert_eq!(covers(&overwrite), (1, vec![]));
}

#[test]
fn an_entry_without_its_file_is_in_no_list_no_familiar_count_and_raises_no_system_question() {
    let first = Card::new();
    first.rom("gb", "Ghost (World).gb", &rom::gb(5));
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());

    let card = Card::new();
    card.rom("gb", "Orbit (World).gb", &rom::gb(1));
    let favourite = "<favorite>true</favorite>";
    let ghost = format!("<name>Ghost</name>{favourite}");
    card.list("gb", &[("Orbit (World).gb", favourite), ("Ghost (World).gb", &ghost)]);
    // A folder of no known system, whose list names only a missing file.
    card.rom("mystery", "notes.txt", b"nothing to play");
    card.list("mystery", &[("Lost.bin", "<name>Lost</name>")]);
    let source = card.read();
    let names: Vec<&str> = source.games.iter().map(|game| game.name.as_str()).collect();
    assert_eq!(names, ["Orbit (World).gb", "Ghost (World).gb", "Lost.bin"], "kept apart");
    let compared = compare(&source, &vault, &()).unwrap();
    let goal = Goal { vault: Some(vault.root()), compared: Some(&compared), ..Goal::default() };
    let plan = plan(&source, &Choices::default(), &goal).unwrap();

    let favourites = plan.lists.iter().find(|list| list.id == "favourites").unwrap();
    assert_eq!((favourites.games, favourites.chosen), (1, 1));
    assert_eq!((plan.new_games, plan.familiar_games), (1, 0));
    assert!(!plan.blockers.contains(&Blocker::Question), "{:?}", plan.blockers);
    let rows = games(&source, &Choices::default(), Some(&compared));
    assert_eq!(rows.iter().map(|row| row.title.as_str()).collect::<Vec<_>>(), ["Orbit"]);
}

#[test]
fn values_only_guessed_from_the_file_name_are_gaps_that_a_list_fills_but_an_edit_stays() {
    let plain = tempdir().unwrap();
    let files = [("Orbit (Europe).gb", rom::gb(1)), ("Comet (Europe).gb", rom::gb(2))];
    for (name, bytes) in &files {
        write(plain.path(), &format!("gb/{name}"), bytes);
    }
    let (_vault_dir, vault) = vault();
    import(&vault, &read(plain.path()));
    let guessed = release(&vault, "Orbit");
    assert_eq!(guessed.fields[&Field::Title].source, None, "the title is a guess");
    let region = guessed.shown(Field::Region).map(str::to_string);
    assert!(region.is_some(), "the region is guessed from the name");
    let comet = release(&vault, "Comet").id;
    vault.catalog.edit(&[comet], Field::Title, &Edit::Set("My Comet".into())).unwrap();

    let card = tempdir().unwrap();
    write(card.path(), "system/batocera.conf", b"system.language=en_US\n");
    for (name, bytes) in &files {
        write(card.path(), &format!("roms/gb/{name}"), bytes);
    }
    let game = |name: &str, title: &str| {
        format!("<game><path>./{name}</path><name>{title}</name><region>jp</region></game>")
    };
    let list = [game(files[0].0, "Orbit Deluxe"), game(files[1].0, "Comet Deluxe")].concat();
    write(card.path(), "roms/gb/gamelist.xml", format!("<gameList>{list}</gameList>").as_bytes());
    let report = import(&vault, &read(card.path()));

    assert_eq!((report.games_added, report.questions), (0, 0));
    assert_eq!(titles(&vault), ["My Comet", "Orbit Deluxe"]);
    let orbit = release(&vault, "Orbit Deluxe");
    assert!(orbit.fields[&Field::Region].source.is_some(), "the list's region");
    assert_ne!(orbit.shown(Field::Region).map(str::to_string), region);
}

#[test]
fn media_and_details_alone_or_a_limited_import_keep_what_only_a_part_left_out() {
    let card = Card::new();
    card.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom("gb", "Comet (World).gb", &rom::gb(2));
    card.list("gb", &[("Orbit (World).gb", "<name>Orbit</name><desc>Round.</desc>")]);
    let source = card.read();
    let key = |name: &str| source.games.iter().find(|g| g.name.contains(name)).unwrap().key();
    let (_vault_dir, vault) = vault();
    let only_orbit =
        Choices { picked: Some([key("Orbit").to_string()].into()), ..Choices::default() };
    start(&vault, &source, &only_orbit, &()).unwrap();
    let left_out = remembered(&source, &vault).unwrap().left_out;
    assert_eq!(left_out, [key("Comet").to_string()].into());

    let orbit = release(&vault, "Orbit").id;
    let routes = [
        Choices { no_new_games: true, ..rule_for_all(Rule::Overwrite) },
        Choices { limit: Some(Limit::Games([orbit].into())), ..rule_for_all(Rule::Overwrite) },
    ];
    for choices in routes {
        start(&vault, &source, &choices, &()).unwrap();
        assert_eq!(remembered(&source, &vault).unwrap().left_out, left_out, "{choices:?}");
    }
    assert_eq!(titles(&vault), ["Orbit"]);
}

#[test]
fn undo_tells_two_edited_games_with_one_title_apart() {
    let first = Card::new();
    first.rom("gb", "Tetris (World).gb", &rom::gb(1)).rom(
        "nes",
        "Tetris (World).nes",
        &rom::nes(2),
    );
    for (system, file) in [("gb", "Tetris (World).gb"), ("nes", "Tetris (World).nes")] {
        first.list(system, &[(file, "<name>Tetris</name>")]);
    }
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    for (system, file) in [("gb", "Tetris (World).gb"), ("nes", "Tetris (World).nes")] {
        first.list(system, &[(file, "<name>Tetris</name><desc>Falling blocks.</desc>")]);
    }
    start(&vault, &first.read(), &Choices::default(), &()).unwrap();
    let games = releases(&vault);
    let edit = |system: &str| {
        let game = games.iter().find(|game| game.system == system).unwrap();
        let text = Edit::Set(format!("Blocks on the {system}."));
        vault.catalog.edit(&[game.id], Field::Description, &text).unwrap();
    };
    edit("gb");
    let shown = undo_preview(&vault).unwrap().unwrap();
    assert_eq!(shown.edited_since, ["Tetris"]);
    edit("nes");
    assert_eq!(undo_preview(&vault).unwrap().unwrap().edited_since, ["Tetris", "Tetris"]);

    assert!(matches!(undo(&vault, &shown), Err(crate::Error::Refused(_))), "not shown");
    undo(&vault, &undo_preview(&vault).unwrap().unwrap()).unwrap();
    assert!(releases(&vault).iter().all(|game| game.shown(Field::Description).is_none()));
}
