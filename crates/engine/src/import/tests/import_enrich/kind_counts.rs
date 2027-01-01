//! What a plan says about each kind of media and each detail, held against what the import
//! then does.

use super::*;
use crate::import::plan::KindCount;

const COVER: Kind = Kind::Media(MediaType::Cover);
const VIDEO: Kind = Kind::Media(MediaType::Video);
const TITLE: Kind = Kind::Detail(Field::Title);
const DESCRIPTION: Kind = Kind::Detail(Field::Description);

fn count(plan: &ImportPlan, kind: Kind) -> KindCount {
    let found = plan.kinds.iter().find(|(one, _)| *one == kind);
    found.unwrap_or_else(|| panic!("no {kind:?} in {:?}", plan.kinds)).1.clone()
}

/// The size of a cover file, which the counts add up.
fn size(colour: u8) -> u64 {
    cover(colour).len() as u64
}

fn key(source: &Source, file: &str) -> Option<String> {
    Some(source.games.iter().find(|game| game.name == file).unwrap().key().to_string())
}

fn answers(answers: Vec<Answered>) -> Choices {
    with_rules(Overwrite { all: Rule::Ask, answers, ..Overwrite::default() })
}

/// Seven games of the vault. Three have a video, and a second card has another one for all.
fn seven_videos(size: u64) -> (TempDir, Vault, Card) {
    let (first, second) = (Card::new(), Card::new());
    for seed in 0..7 {
        let name = format!("Game {seed} (World)");
        first.rom("gb", &format!("{name}.gb"), &rom::gb(seed));
        second.rom("gb", &format!("{name}.gb"), &rom::gb(seed));
        if seed < 3 {
            first.media("gb", "videos", &format!("{name}.mp4"), &[seed as u8; 500]);
        }
        let video = format!("{name}.mp4");
        second.media("gb", "videos", &video, &[100 + seed as u8; 1000]);
        let path = second.0.path().join("ES-DE/downloaded_media/gb/videos").join(video);
        fs::OpenOptions::new().write(true).open(path).unwrap().set_len(size).unwrap();
    }
    first.list("gb", &[]);
    second.list("gb", &[]);
    let (dir, vault) = vault();
    assert_eq!(import(&vault, &first.read()).games_added, 7);
    (dir, vault, second)
}

fn only_videos(rule: Rule) -> Choices {
    with_rules(Overwrite {
        all: Rule::Skip,
        media: [(MediaType::Video, rule)].into(),
        ..Overwrite::default()
    })
}

#[test]
fn four_missing_and_three_other_videos_are_four_with_fill_gaps_and_seven_with_overwrite() {
    const VIDEO_SIZE: u64 = 24 << 20;
    let (_vault_dir, vault, second) = seven_videos(VIDEO_SIZE);
    let source = second.read();
    let video = |rule| count(&planned(&source, &only_videos(rule), Some(&vault)), VIDEO);
    let differ = KindCount { differ: 3, ..KindCount::default() };
    let fill = KindCount { planned: 4, bytes: 4 * VIDEO_SIZE, ..differ.clone() };
    assert_eq!(video(Rule::FillGaps), fill);
    let all = KindCount { planned: 7, bytes: 7 * VIDEO_SIZE, ..differ.clone() };
    assert_eq!(video(Rule::AddBeside), all);
    assert_eq!(video(Rule::Overwrite), KindCount { replaced: 3, ..all });
    assert_eq!(video(Rule::Ask), KindCount { questions: 3, unanswered: 3, ..fill });
    assert_eq!(video(Rule::Skip), differ);
}

#[test]
fn the_import_brings_the_videos_that_the_plan_counted_and_the_drive_may_need_more() {
    for (rule, files, replaced) in [(Rule::FillGaps, 4, 0), (Rule::Overwrite, 7, 3)] {
        let (_vault_dir, vault, second) = seven_videos(1000);
        let source = second.read();
        let plan = planned(&source, &only_videos(rule), Some(&vault));
        let video = count(&plan, VIDEO);
        assert_eq!(
            (video.planned, video.bytes, video.replaced),
            (files, files as u64 * 1000, replaced)
        );
        assert!(plan.needed_bytes > video.bytes, "whole blocks: {}", plan.needed_bytes);
        let report = start(&vault, &source, &only_videos(rule), &()).unwrap();
        assert_eq!((report.files_written, report.replaced), (files, replaced));
        assert_eq!(report.bytes_written, video.bytes);
    }
}

#[test]
fn a_new_game_counts_with_what_it_brings_and_a_skipped_kind_with_nothing() {
    let (_vault_dir, vault) = orbit_in_vault(&Card::new());
    let second = second_card();
    second.media("gb", "covers", "Comet (World).png", &cover(5));
    let source = second.read();

    let plan = planned(&source, &Choices::default(), Some(&vault));
    let cover = KindCount { differ: 1, planned: 1, bytes: size(5), ..KindCount::default() };
    assert_eq!(count(&plan, COVER), cover, "only Comet's");
    assert_eq!(count(&plan, TITLE), KindCount { differ: 1, planned: 1, ..KindCount::default() });
    assert_eq!(count(&plan, DESCRIPTION).planned, 1);

    let plan = planned(&source, &rule_for_all(Rule::Skip), Some(&vault));
    let skipped = KindCount { differ: 1, ..KindCount::default() };
    assert_eq!((count(&plan, COVER), count(&plan, TITLE)), (skipped.clone(), skipped));
    assert_eq!(count(&plan, DESCRIPTION), KindCount::default());

    // Without games of their own, only the games of the vault get something.
    let media = Choices { no_new_games: true, ..Choices::default() };
    let plan = planned(&source, &media, Some(&vault));
    assert_eq!((count(&plan, TITLE).planned, count(&plan, DESCRIPTION).planned), (0, 1));
}

#[test]
fn what_is_identical_or_was_imported_before_is_not_counted() {
    let first = Card::new();
    let (_vault_dir, vault) = orbit_in_vault(&first);
    let plan = planned(&first.read(), &rule_for_all(Rule::Overwrite), Some(&vault));
    assert_eq!((count(&plan, COVER), count(&plan, TITLE)), Default::default());
}

#[test]
fn an_edited_title_is_kept_by_a_rule_and_by_an_answer_for_the_rest() {
    let (first, second) = (Card::new(), Card::new());
    let (_vault_dir, vault) = three_differing(&first, &second);
    let source = second.read();
    let title = |choices: &Choices| count(&planned(&source, choices, Some(&vault)), TITLE);
    let differ = KindCount { differ: 3, ..KindCount::default() };
    assert_eq!(title(&Choices::default()), differ);
    let two = KindCount { planned: 2, replaced: 2, ..differ.clone() };
    assert_eq!(title(&rule_for_all(Rule::Overwrite)), KindCount { kept: 1, ..two.clone() });

    let asked = KindCount { questions: 3, ..differ.clone() };
    assert_eq!(title(&asking()), KindCount { unanswered: 3, ..asked.clone() });
    let rest = Answered { kind: TITLE, game: None, answer: Answer::TakeNew };
    let bulk = answers(vec![rest.clone()]);
    assert_eq!(title(&bulk), KindCount { questions: 3, unanswered: 1, ..two });
    let own = Answered { game: key(&source, "Orbit (World).gb"), ..rest.clone() };
    let all = title(&answers(vec![rest.clone(), own]));
    assert_eq!(all, KindCount { planned: 3, replaced: 3, ..asked.clone() });
    let mine = title(&answers(vec![Answered { answer: Answer::KeepMine, ..rest }]));
    assert_eq!(mine, KindCount { unanswered: 1, ..asked });

    start(&vault, &source, &bulk, &()).unwrap();
    assert_eq!(titles(&vault), ["Comet II", "Moon II", "My Orbit"]);
}

/// Orbit's cover in the vault is the person's own choice, and the source has another.
#[test]
fn a_chosen_cover_stays_the_main_one_with_overwrite_and_with_keep_both() {
    let keep_both = Answered { kind: COVER, game: None, answer: Answer::KeepBoth };
    for is_answer in [false, true] {
        let (_vault_dir, vault) = orbit_in_vault(&Card::new());
        let own = tempdir().unwrap();
        write(own.path(), "my cover.png", &cover(9));
        let orbit = release(&vault, "Orbit").id;
        let file = own.path().join("my cover.png");
        crate::media::add(&vault, orbit, MediaType::Cover, &file, &()).unwrap();
        let added =
            release(&vault, "Orbit").media.into_iter().find(|media| !media.is_main).unwrap();
        vault.catalog.choose_main_media(added.id, MediaType::Cover).unwrap();
        let mine = main_file(&release(&vault, "Orbit"), MediaType::Cover);
        assert_eq!(mine, Some(added.file.path));

        let second = second_card();
        let source = &second.read();
        let choices = if is_answer {
            let own = Answered { game: key(source, "Orbit (World).gb"), ..keep_both.clone() };
            answers(vec![own])
        } else {
            rule_for_all(Rule::Overwrite)
        };
        let covers = count(&planned(source, &choices, Some(&vault)), COVER);
        let beside = KindCount { differ: 1, planned: 1, bytes: size(2), ..KindCount::default() };
        let expected = match is_answer {
            true => KindCount { questions: 1, ..beside },
            false => KindCount { kept: 1, ..beside },
        };
        assert_eq!(covers, expected);

        start(&vault, source, &choices, &()).unwrap();
        let orbit = releases(&vault).into_iter().find(|game| game.id == orbit).unwrap();
        assert_eq!(main_file(&orbit, MediaType::Cover), mine, "the person's choice stays");
        assert_eq!(orbit.media.len(), 3, "the new cover came in beside the two");
    }
}

#[test]
fn keep_both_leaves_an_imported_main_cover_the_main_one_too() {
    let (_vault_dir, vault) = orbit_in_vault(&Card::new());
    let second = second_card();
    let main = main_file(&release(&vault, "Orbit"), MediaType::Cover);
    let both = Answered { kind: COVER, game: None, answer: Answer::KeepBoth };
    start(&vault, &second.read(), &answers(vec![both]), &()).unwrap();
    let orbit = release(&vault, "Orbit");
    assert_eq!((main_file(&orbit, MediaType::Cover), orbit.media.len()), (main, 2));
}

#[test]
fn a_cover_that_waits_for_an_answer_is_not_planned_unless_another_game_gets_it() {
    let (first, second) = (Card::new(), Card::new());
    first.rom("gb", "Orbit (World).gb", &rom::gb(1)).rom("gb", "Comet (World).gb", &rom::gb(2));
    first.list("gb", &[]).media("gb", "covers", "Orbit (World).png", &cover(1));
    second.list("gb", &[]);
    let (_vault_dir, vault) = vault();
    import(&vault, &first.read());
    for (seed, name) in [(1, "Orbit"), (2, "Comet")] {
        second.rom("gb", &format!("{name} (World).gb"), &rom::gb(seed));
    }
    second.media("gb", "covers", "Orbit (World).png", &cover(2));
    let covers = || count(&planned(&second.read(), &asking(), Some(&vault)), COVER);
    let waits = KindCount { differ: 1, questions: 1, unanswered: 1, ..KindCount::default() };
    assert_eq!(covers(), waits);
    // Comet has none, so its own comes in without a question.
    second.media("gb", "covers", "Comet (World).png", &cover(3));
    assert_eq!(covers(), KindCount { planned: 1, bytes: size(3), ..waits });
}

#[test]
fn artwork_without_a_game_has_its_own_number() {
    let (_vault_dir, vault) = orbit_in_vault(&Card::new());
    let second = second_card();
    write(second.0.path(), "ROMs/gb/covers/Nowhere (World).png", &cover(7));
    let plan = planned(&second.read(), &keeping(), Some(&vault));
    assert_eq!((plan.unmatched.files, count(&plan, COVER).planned), (1, 0));
}

#[test]
fn without_a_vault_everything_is_planned() {
    let second = second_card();
    let plan = planned(&second.read(), &Choices::default(), None);
    let cover = KindCount { planned: 1, bytes: size(2), ..KindCount::default() };
    assert_eq!(count(&plan, COVER), cover);
    assert_eq!((count(&plan, TITLE).planned, count(&plan, DESCRIPTION).planned), (2, 1));
}
