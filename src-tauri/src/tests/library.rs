use super::*;
use crate::attention::{Answer, answer_problem, attention, check_files};
use crate::details::{DetailChanges, add_media, game_details, save_details, set_main_media};
use crate::library::{
    all_systems, change_system, change_tags, delete_tag, game_ids, library_summary, list_games,
    remove_games, rename_tag, set_favorite, tags_of, undo_change,
};
use crate::pictures;
use crate::system_files::{accept_files, check_file, find_missing_files};
use fixtures::bytes;
use formats::model::{Field, MediaType};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;

fn id_of(desk: &Desk, title: &str) -> i64 {
    let query = GameQuery { text: title.into(), ..every_game() };
    list_games(&desk.app, query, 0, 1).unwrap().rows[0].id
}

/// Digest of every managed file, by path.
fn digests(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.join("roms"), folder.join("media")];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                let digest = format!("{:x}", Sha256::digest(fs::read(&path).unwrap()));
                found.insert(path, digest);
            }
        }
    }
    found
}

#[test]
fn several_games_change_and_go_back_together() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let games = game_ids(app, every_game()).unwrap();
    set_favorite(app, games.clone(), true).unwrap();
    let summary = library_summary(app).unwrap();
    assert_eq!((summary.games, summary.favorites, summary.verified), (3, 3, 3));
    assert_eq!(summary.last_change.unwrap().action, "favorite");
    undo_change(app).unwrap();
    assert_eq!(library_summary(app).unwrap().favorites, 1);

    change_tags(app, games[..2].to_vec(), vec!["Weekend".into()], Vec::new()).unwrap();
    let tag = tags_of(app, games.clone()).unwrap().pop().unwrap();
    assert_eq!((tag.name.as_str(), tag.games), ("Weekend", 2));
    rename_tag(app, tag.id, "Holiday".into()).unwrap();
    let query = GameQuery { tag: Some(tag.id), ..every_game() };
    assert_eq!(list_games(app, query, 0, 10).unwrap().total, 2);
    delete_tag(app, tag.id).unwrap();
    assert!(library_summary(app).unwrap().tags.is_empty());
}

#[test]
fn another_system_moves_the_game_and_undo_brings_it_back() {
    let desk = Desk::with_games();
    let kite = id_of(&desk, "Kite");
    let path = |desk: &Desk| game_details(&desk.app, kite).unwrap().files[0].path.clone();
    let before = path(&desk);
    change_system(&desk.app, vec![kite], "gb".into()).unwrap();
    assert_ne!(path(&desk), before);
    undo_change(&desk.app).unwrap();
    assert_eq!(path(&desk), before);
    assert!(desk.path("vault").join(before).is_file());
}

#[test]
fn no_file_moves_while_the_files_are_checked() {
    let desk = Desk::with_games();
    let kite = id_of(&desk, "Kite");
    let refused = desk.app.task.run("check", |_| remove_games(&desk.app, vec![kite])).unwrap();
    assert_eq!(refused.unwrap_err().kind, "refused");
}

#[test]
fn details_are_saved_together_and_can_go_back() {
    let desk = Desk::with_games();
    let orbit = id_of(&desk, "Orbit");
    let changes = |set: &[(Field, Option<&str>)], revert: &[Field]| DetailChanges {
        set: set.iter().map(|(field, value)| (*field, value.map(String::from))).collect(),
        revert: revert.to_vec(),
    };
    let set = [(Field::Title, Some("Orbit Deluxe")), (Field::Players, Some("1-2"))];
    let saved = save_details(&desk.app, orbit, changes(&set, &[])).unwrap();
    assert_eq!((saved.title.as_str(), saved.edited), ("Orbit Deluxe", true));
    let title = saved.fields.iter().find(|field| field.field == Field::Title).unwrap();
    assert!(title.edited && title.original.is_some());
    let back = [Field::Title, Field::Players];
    let saved = save_details(&desk.app, orbit, changes(&[], &back)).unwrap();
    assert_eq!((saved.title.as_str(), saved.edited), ("Orbit", false));
}

#[test]
fn choosing_another_cover_changes_no_file() {
    let desk = Desk::with_games();
    let before = digests(&desk.path("vault"));
    let details = game_details(&desk.app, id_of(&desk, "Orbit")).unwrap();
    let picture = details.media.iter().find(|m| m.kind == MediaType::Screenshot).unwrap();
    let details = set_main_media(&desk.app, picture.id, MediaType::Cover).unwrap();
    let main = details.media.iter().find(|m| m.kind == MediaType::Cover && m.main).unwrap();
    assert_eq!(main.file_id, picture.file_id);
    assert!(before.len() >= 6);
    assert_eq!(digests(&desk.path("vault")), before);
}

#[test]
fn only_a_real_picture_becomes_artwork() {
    let desk = Desk::with_games();
    let orbit = id_of(&desk, "Orbit");
    let before = digests(&desk.path("vault"));
    let fake = desk.path("notes.png");
    fs::write(&fake, "This is only text.").unwrap();
    let refused = add_media(&desk.app, orbit, MediaType::Cover, fake).unwrap_err();
    assert_eq!(refused.kind, "refused");
    assert_eq!(digests(&desk.path("vault")), before);

    let real = desk.path("back.png");
    fs::write(&real, png(20, 30, [9, 9, 9])).unwrap();
    let details = add_media(&desk.app, orbit, MediaType::BackCover, real).unwrap();
    assert!(details.media.iter().any(|media| media.kind == MediaType::BackCover && media.main));
}

#[test]
fn pictures_come_small_and_full_and_nothing_else_is_served() {
    let desk = Desk::with_games();
    let details = game_details(&desk.app, id_of(&desk, "Orbit")).unwrap();
    let cover = details.media.iter().find(|m| m.kind == MediaType::Cover).unwrap();
    let full = pictures::answer(&desk.app, &format!("/full-{}", cover.file_id), None);
    assert_eq!(
        (full.status, full.content_type, full.bytes.len() as u64),
        (200, "image/png", cover.bytes)
    );
    let small = pictures::answer(&desk.app, &format!("/small-{}", cover.file_id), None);
    assert_eq!(small.status, 200);
    assert_ne!(small.bytes, full.bytes);

    let game = details.files[0].id.unwrap();
    for path in
        [format!("/full-{game}"), "/full-9999".into(), "/full-../library.sqlite".into(), "/".into()]
    {
        assert_eq!(pictures::answer(&desk.app, &path, None).status, 404, "{path}");
    }
}

#[test]
fn a_long_video_is_served_piece_by_piece() {
    let desk = Desk::with_games();
    let mut video = b"\0\0\0\x18ftypisom\0\0\0\0isommp42".to_vec();
    video.extend(bytes(7, 5 << 20));
    let path = desk.path("clip.mp4");
    fs::write(&path, &video).unwrap();
    let details = add_media(&desk.app, id_of(&desk, "Orbit"), MediaType::Video, path).unwrap();
    let id = details.media.iter().find(|m| m.kind == MediaType::Video).unwrap().file_id;
    let ask = |range| pictures::answer(&desk.app, &format!("/full-{id}"), range);

    let start = ask(Some("bytes=0-1"));
    assert_eq!((start.status, start.bytes.as_slice()), (206, &video[..2]));
    assert_eq!(start.range.unwrap(), format!("bytes 0-1/{}", video.len()));
    for range in [Some("bytes=0-"), None] {
        let piece = ask(range);
        assert!(piece.status == 206 && piece.bytes.len() < video.len(), "{range:?}");
    }
    assert_eq!(ask(Some("bytes=99999999-")).status, 416);
}

#[test]
fn a_lost_file_is_found_again_and_its_problem_goes() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let kite = game_details(app, id_of(&desk, "Kite")).unwrap();
    let place = desk.path("vault").join(&kite.files[0].path);
    fs::create_dir(desk.path("attic")).unwrap();
    fs::rename(&place, desk.path("attic/old name.gba")).unwrap();
    assert_eq!(check_files(app, false).unwrap().missing, 1);
    let found = attention(app, false).unwrap();
    let problem = &found.problems[0];
    assert!(problem.id.parse::<i64>().is_err(), "a bare number would name a question");
    let one =
        check_file(app, problem.locate.clone(), desk.path("attic/old name.gba"), None).unwrap();
    assert_eq!(serde_json::to_value(&one).unwrap()["match"], "exact");

    answer_problem(app, problem.id.clone(), Answer::Ignore).unwrap();
    assert_eq!(
        (attention(app, false).unwrap().ignored, library_summary(app).unwrap().problems),
        (1, 0)
    );
    answer_problem(app, problem.id.clone(), Answer::Restore).unwrap();

    let matches = find_missing_files(app, desk.path("attic"), None).unwrap();
    crate::tests::shapes::check("LocateMatch", &matches[0]);
    accept_files(app, matches, None).unwrap();
    assert!(place.is_file() && attention(app, false).unwrap().problems.is_empty());
    assert_eq!(desk.event_names().last().unwrap(), "library-changed");
}

#[test]
fn systems_are_listed_without_a_vault() {
    let desk = Desk::new();
    assert!(all_systems(&desk.app).unwrap().iter().any(|system| system.id == "psx"));
    assert_eq!(library_summary(&desk.app).unwrap_err().kind, "refused");
}
