//! A game with the covers of two regions, from a folder to a card.

use crate::support::*;
use engine::catalog::questions::QuestionState;
use engine::catalog::releases::Media;
use engine::vault::Vault;
use fixtures::{png, rom, tree};
use formats::model::MediaType;
use std::path::Path;
use tempfile::{TempDir, tempdir};

const EUROPE: Colour = [10, 90, 160];
const JAPAN: Colour = [200, 30, 40];

/// The pictures are of the first revision, so the app asks whether they are of this game.
fn asked(folder: &Path) -> (TempDir, Vault, Vec<i64>) {
    tree(
        folder,
        &[
            ("nes/Orbit (Europe) (Rev 1).nes", &rom::nes(1)),
            ("nes/covers/Orbit (Europe) (En,Fr).png", &png(30, 40, EUROPE)),
            ("nes/covers/Orbit (Japan) (Disc 2).png", &png(30, 40, JAPAN)),
        ],
    );
    let (dir, vault) = new_vault();
    import(&vault, &read(folder, None));
    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    let open: Vec<i64> = open.iter().map(|question| question.id).collect();
    assert_eq!(open.len(), 2);
    (dir, vault, open)
}

fn covers(vault: &Vault) -> Vec<Media> {
    games(vault).remove(0).media
}

fn exported(vault: &Vault) -> Colour {
    let card = tempdir().unwrap();
    export(vault, &request(vault, "es-de-linux", card.path()));
    colour(&card.path().join("ES-DE/downloaded_media/nes/covers/Orbit (Europe) (Rev 1).png"))
}

#[test]
fn of_several_covers_the_one_of_the_games_own_region_goes_to_the_card() {
    let folder = tempdir().unwrap();
    let (_dir, vault, mut open) = asked(folder.path());
    for _ in 0..2 {
        // Whatever the order of the answers.
        open.reverse();
        vault.catalog.answer(&open, QuestionState::Accepted).unwrap();
        let covers = covers(&vault);
        let said = |media: &Media| (media.region.clone(), media.language.clone(), media.disc);
        assert_eq!(said(&covers[0]), (Some("Europe".into()), Some("En; Fr".into()), None));
        assert_eq!(said(&covers[1]), (Some("Japan".into()), None, Some(2)));
        assert_eq!(exported(&vault), EUROPE);
        engine::manage::undo(&vault, vault.catalog.last_change().unwrap().unwrap().id).unwrap();
    }
}

#[test]
fn a_cover_that_the_person_chose_goes_before_the_region() {
    let folder = tempdir().unwrap();
    let (_dir, vault, open) = asked(folder.path());
    vault.catalog.answer(&open, QuestionState::Accepted).unwrap();
    let japan = covers(&vault).into_iter().find(|media| !media.is_main).unwrap();
    vault.catalog.choose_main_media(japan.id, MediaType::Cover).unwrap();
    assert_eq!(exported(&vault), JAPAN);
}
