//! Pictures that the person removed from a game, between imports, their Undo and the
//! computer's bin (J22.8, D-119).

use super::*;
use crate::catalog::files::FileKind;
use crate::catalog::questions::QuestionState;
use crate::catalog::undo::ImportChanges;
use crate::import::enrich::Settle;
use crate::testing::{game, media, put, vault};
use fixtures::{png, rom, write};
use formats::model::{Field, MediaType};
use tempfile::{TempDir, tempdir};

const COVER: MediaType = MediaType::Cover;

/// A card with the game Orbit and a cover and genre of its own.
fn card(shade: u8) -> TempDir {
    let dir = tempdir().unwrap();
    write(dir.path(), "ROMs/gb/Orbit (World).gb", &rom::gb(1));
    let list = "<gameList><game><path>./Orbit (World).gb</path><name>Orbit</name>";
    let list = format!("{list}<genre>Genre {shade}</genre></game></gameList>");
    write(dir.path(), "ES-DE/gamelists/gb/gamelist.xml", list.as_bytes());
    let cover = "ES-DE/downloaded_media/gb/covers/Orbit (World).png";
    write(dir.path(), cover, &png(8, 8, [shade, 0, 0]));
    dir
}

fn covers_by(rule: Rule) -> Choices {
    let overwrite = Overwrite { media: [(COVER, rule)].into(), ..Overwrite::default() };
    Choices { overwrite, ..Choices::default() }
}

/// A vault with Orbit from the first card, and what a second card then brought by the rule.
fn after_two(rule: Rule) -> (Vec<TempDir>, Vault, i64, Source) {
    let (first, second) = (card(1), card(2));
    let (dir, vault) = vault();
    import(&vault, &read(first.path()));
    let orbit = releases(&vault)[0].id;
    let source = read(second.path());
    start(&vault, &source, &covers_by(rule), &()).unwrap();
    (vec![first, second, dir], vault, orbit, source)
}

/// The links of a game's covers and whether each is the main one, the oldest first.
fn covers(vault: &Vault, game: i64) -> Vec<(i64, bool)> {
    let mut game = vault.catalog.releases(&[game]).unwrap().remove(0);
    game.media.retain(|media| media.kind == COVER);
    game.media.sort_by_key(|media| media.id);
    game.media.iter().map(|media| (media.id, media.is_main)).collect()
}

/// Removes a cover. The id of the change is for its Undo.
fn remove(vault: &Vault, link: i64) -> i64 {
    vault.catalog.remove_media(link).unwrap();
    vault.catalog.last_change().unwrap().unwrap().id
}

fn pictures(vault: &Vault) -> usize {
    let files = |folder| std::fs::read_dir(vault.root().join(folder)).map_or(0, Iterator::count);
    files("media/gb/covers")
}

fn close(vault: &Vault) {
    crate::manage::bin_removed_media(vault).unwrap();
}

/// A link that is gone may not hand its id to a later picture: Undo of the import would take it.
#[test]
fn undo_of_an_import_leaves_a_picture_that_the_person_added_after_a_removal() {
    let (dirs, vault, orbit, _) = after_two(Rule::AddBeside);
    let comet = vault.catalog.add_release(&game("gb", "Comet")).unwrap();
    remove(&vault, covers(&vault, orbit)[1].0);
    let own = dirs[2].path().join("mine.png");
    std::fs::write(&own, png(30, 30, [9, 9, 9])).unwrap();
    crate::media::add(&vault, comet, COVER, &own, &()).unwrap();
    // Nothing of the import is left in the vault that Undo could take back.
    if let Some(preview) = undo_preview(&vault).unwrap() {
        undo(&vault, &preview).unwrap();
    }
    assert_eq!((covers(&vault, comet).len(), covers(&vault, orbit).len()), (1, 1));
    close(&vault);
    assert_eq!(pictures(&vault), 2);
}

/// The import put another cover in the place of the old one, which the person then removed.
#[test]
fn undo_of_an_import_says_which_games_end_without_a_cover_and_the_removed_one_becomes_it() {
    let (_dirs, vault, orbit, _) = after_two(Rule::Overwrite);
    let removal = remove(&vault, covers(&vault, orbit)[0].0);
    let preview = undo_preview(&vault).unwrap().unwrap();
    assert_eq!(preview.left_without, ["Orbit"]);
    let unsaid = ImportUndo { left_without: Vec::new(), ..preview.clone() };
    assert!(undo(&vault, &unsaid).is_err(), "only what the person saw");
    undo(&vault, &preview).unwrap();
    assert_eq!(covers(&vault, orbit), []);
    crate::manage::undo(&vault, removal).unwrap();
    assert!(matches!(covers(&vault, orbit)[..], [(_, true)]), "it is the cover again");
}

/// Undo of the import and of the removal are possible in either order.
#[test]
fn a_removed_picture_of_an_undone_import_stays_until_the_app_closes() {
    let (_dirs, vault, orbit, _) = after_two(Rule::Overwrite);
    let removal = remove(&vault, covers(&vault, orbit)[1].0);
    undo(&vault, &undo_preview(&vault).unwrap().unwrap()).unwrap();
    assert_eq!((covers(&vault, orbit).len(), pictures(&vault)), (1, 2));
    crate::manage::undo(&vault, removal).unwrap();
    assert_eq!(covers(&vault, orbit).len(), 2);
}

/// After its file went to the bin, only the checksum tells that the person didn't want it.
#[test]
fn a_binned_picture_is_neither_copied_nor_asked_about_again() {
    let (_dirs, vault, orbit, source) = after_two(Rule::AddBeside);
    remove(&vault, covers(&vault, orbit)[1].0);
    close(&vault);
    assert_eq!(pictures(&vault), 1);

    let ask = covers_by(Rule::Ask);
    let compared = compare(&source, &vault, &()).unwrap();
    let mut asked = differences(&vault, &source, &compared, &ask, &[]).unwrap();
    asked.retain(|found| found.kind == Kind::Media(COVER));
    assert_eq!(asked, []);
    assert_eq!(planned(&source, &ask, Some(&vault)).effects.questions, 0);
    let files = vault.catalog.file_count().unwrap();
    for rule in [Rule::Ask, Rule::AddBeside, Rule::Overwrite] {
        let report = start(&vault, &source, &covers_by(rule), &()).unwrap();
        assert_eq!((report.questions, report.files_written), (0, 0), "{rule:?}");
    }
    assert_eq!((covers(&vault, orbit).len(), pictures(&vault)), (1, 1));
    assert_eq!(vault.catalog.file_count().unwrap(), files);
}

/// Two pictures that fit a game equally well are asked about, whatever the rules.
#[test]
fn a_binned_picture_beside_the_games_is_not_asked_about_again() {
    let (dir, (_vault_dir, vault)) = (tempdir().unwrap(), vault());
    write(dir.path(), "card/ROMs/gb/Orbit (World).gb", &rom::gb(1));
    let list =
        "<gameList><game><path>./Orbit (World).gb</path><name>Orbit</name></game></gameList>";
    write(dir.path(), "card/ES-DE/gamelists/gb/gamelist.xml", list.as_bytes());
    for (folder, shade) in [("a", 1), ("b", 2)] {
        let path = format!("art/covers/{folder}/Orbit (World).png");
        write(dir.path(), &path, &png(8, 8, [shade, 0, 0]));
    }
    let art = dir.path().join("art");
    let source = read_with(&dir.path().join("card"), Some(&art), &[]);
    assert_eq!(import(&vault, &source).questions, 2);
    let questions = vault.catalog.questions(QuestionState::Open).unwrap();
    let ids: Vec<i64> = questions.iter().map(|question| question.id).collect();
    vault.catalog.answer(&ids, QuestionState::Accepted).unwrap();
    let orbit = releases(&vault)[0].id;
    remove(&vault, covers(&vault, orbit)[1].0);
    close(&vault);
    let again = import(&vault, &source);
    assert_eq!((again.questions, again.files_written), (0, 0));
}

#[test]
fn a_picture_from_an_answered_question_goes_to_the_bin_when_it_is_removed() {
    let (_dirs, vault, orbit, _) = after_two(Rule::Ask);
    let questions = vault.catalog.questions(QuestionState::Open).unwrap();
    let ids: Vec<i64> = questions.iter().map(|question| question.id).collect();
    assert_eq!(ids.len(), 1);
    vault.catalog.answer(&ids, QuestionState::Accepted).unwrap();
    remove(&vault, covers(&vault, orbit)[1].0);
    close(&vault);
    assert_eq!(pictures(&vault), 1);
}

/// Removing one game takes no file that Undo can still give back to another one.
#[test]
fn a_removed_picture_of_two_games_stays_while_one_of_them_does() {
    let (_dir, vault) = vault();
    let shared = put(&vault, FileKind::Media, "media/gb/covers/both.png", &png(8, 8, [1, 0, 0]));
    let mut removals = Vec::new();
    for title in ["Orbit", "Comet"] {
        let id = vault.catalog.add_release(&game("gb", title)).unwrap();
        let path = format!("media/gb/covers/{title}.png");
        let own = put(&vault, FileKind::Media, &path, &png(8, 8, [title.len() as u8, 0, 0]));
        vault.catalog.add_media(id, &media(own, COVER)).unwrap();
        let link = vault.catalog.add_media(id, &media(shared, COVER)).unwrap();
        removals.push((id, remove(&vault, link)));
    }
    let [(orbit, _), (comet, removal)] = removals[..] else { unreachable!() };
    crate::manage::remove(&vault, &[orbit]).unwrap();
    crate::manage::undo(&vault, removal).unwrap();
    assert_eq!((covers(&vault, comet).len(), pictures(&vault)), (2, 2));
}

/// A value that the person deleted is no difference to ask about, and the plan doesn't count it.
#[test]
fn a_deleted_value_is_not_asked_about_again() {
    let (_dirs, vault, orbit, source) = after_two(Rule::Skip);
    let genre = Kind::Detail(Field::Genre);
    let asked = || {
        let compared = compare(&source, &vault, &()).unwrap();
        let found = differences(&vault, &source, &compared, &asking(), &[]).unwrap();
        let questions = planned(&source, &asking(), Some(&vault)).effects.questions;
        (found.iter().filter(|found| found.kind == genre).count(), questions)
    };
    let (differences, questions) = asked();
    assert_eq!(differences, 1);
    vault.catalog.remove_value(orbit, Field::Genre, "Genre 2").unwrap();
    assert_eq!(asked(), (0, questions - 1));
}

/// Whoever brings files that are in the vault already, as an online site does.
#[test]
fn a_removed_picture_is_not_linked_again_whoever_brings_it() {
    let (_dir, vault) = vault();
    let orbit = vault.catalog.add_release(&game("gb", "Orbit")).unwrap();
    let cover = |name: &str| {
        let path = format!("media/gb/covers/{name}.png");
        let file = put(&vault, FileKind::Media, &path, name.as_bytes());
        (file, vault.catalog.add_media(orbit, &media(file, COVER)).unwrap())
    };
    let ((_, kept), (file, link)) = (cover("a"), cover("b"));
    remove(&vault, link);
    let release = vault.catalog.releases(&[orbit]).unwrap().remove(0);
    let overwrite = covers_by(Rule::AddBeside).overwrite;
    let mut changes = ImportChanges::default();
    let settle = Settle { overwrite: &overwrite, answers: &overwrite.answers(), game: "" };
    settle.media(&vault.catalog, &release, &[media(file, COVER)], &mut changes).unwrap();
    assert_eq!(covers(&vault, orbit), [(kept, true)]);
}
