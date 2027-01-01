use super::*;
use crate::attention::{
    Answer, answer_problems, answer_questions, artwork_preview, attention, check_files,
    delete_artwork, settle_questions, undo_answers,
};
use crate::database::{remove_game_database, use_game_database_file};
use crate::details::{DetailChanges, add_media, game_details, save_details, set_main_media};
use crate::export::plan_export;
use crate::library::{
    all_systems, change_system, change_tags, delete_tag, game_ids, library_summary, list_games,
    remove_games, rename_tag, set_favorite, tags_of, undo_change,
};
use crate::pictures;
use crate::system_files::{
    accept_files, check_file, find_missing_files, system_file_details, system_files,
};
use engine::catalog::questions::{NewQuestion, Proposal};
use engine::online_sources::screenscraper::NAME_MATCH;
use fixtures::bytes;
use formats::model::{Field, MediaType};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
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
fn a_game_that_is_gone_is_told_apart_from_a_failure() {
    // The window asks once more for a game that was just removed.
    assert_eq!(game_details(&Desk::with_games().app, 999).unwrap_err().kind, "invalid");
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

    fs::create_dir(desk.path("card")).unwrap();
    let request = copying::everything(&desk, "es-de-linux", "card");
    let covers = plan_export(&desk.app, request).unwrap().covers;
    let shown: Vec<_> = covers.rows.iter().map(|row| (row.game.as_str(), row.chosen)).collect();
    assert_eq!((covers.total, shown), (1, vec![("Orbit", true)]), "only what isn't as usual");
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
fn a_detail_from_a_skyscraper_cache_says_which_site_gave_it_and_when() {
    let desk = Desk::with_games();
    let id = format!("{:x}", sha1::Sha1::digest(rom::gba(1)));
    let rom = "/home/pi/roms/gba/Orbit (USA).gba";
    let game = fixtures::CachedGame { id: &id, rom, title: "Orbit" };
    fixtures::skyscraper_cache(&desk.path("cache/gba"), &[game]);
    is_done(&desk.import("cache", None));
    let details = game_details(&desk.app, id_of(&desk, "Orbit")).unwrap();
    let genre = details.fields.iter().find(|value| value.field == Field::Genre).unwrap();
    assert_eq!(genre.value.as_deref(), Some("Action; Platform"));
    let provided = genre.provided.as_ref().unwrap();
    super::shapes::check("FieldValue", genre);
    super::shapes::check("Provided", provided);
    assert_eq!(
        (provided.by.as_str(), provided.at.as_deref()),
        ("screenscraper", Some("2026-01-01T00:00:00Z"))
    );
    let region = details.fields.iter().find(|value| value.field == Field::Region).unwrap();
    assert_eq!(region.provided, None, "the card says nothing of where its values came from");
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
fn a_game_lists_each_of_its_files_with_name_place_size_and_check() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let voyage = id_of(&desk, "Voyage");
    let details = game_details(app, voyage).unwrap();
    assert!(details.files.len() >= 3, "{:?}", details.files);
    for file in &details.files {
        let place = desk.path("vault").join(&file.path);
        assert_eq!(file.bytes, fs::metadata(&place).unwrap().len(), "{}", file.path);
        assert!(file.path.ends_with(&file.name), "{} {}", file.path, file.name);
        assert_eq!(file.status, crate::library::FileStatus::Verified, "{}", file.path);
    }
    let disc = details.files.iter().find(|file| file.disc == Some(2)).unwrap();
    fs::write(desk.path("vault").join(&disc.path), b"other bytes").unwrap();
    check_files(app, true).unwrap();
    let after = game_details(app, voyage).unwrap();
    let status = |path: &str| after.files.iter().find(|file| file.path == path).unwrap().status;
    assert_eq!(status(&disc.path), crate::library::FileStatus::Changed);
    assert_eq!(after.status, crate::library::FileStatus::Changed);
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

    answer_problems(app, vec![problem.id.clone()], Answer::Ignore).unwrap();
    assert_eq!(
        (attention(app, false).unwrap().ignored, library_summary(app).unwrap().problems),
        (1, 0)
    );
    answer_problems(app, vec![problem.id.clone()], Answer::Restore).unwrap();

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

#[test]
fn a_game_says_which_list_knows_it_and_only_equal_content_is_a_known_good_copy() {
    let desk = Desk::with_games();
    let app = &desk.app;
    assert!(!library_summary(app).unwrap().game_database);
    let orbit = id_of(&desk, "Orbit");
    assert!(game_details(app, orbit).unwrap().recognised.is_none());

    let content = rom::gba(1);
    let entry = |name: &str, rom: String| format!(r#"<game name="{name}">{rom}</game>"#);
    let equal = format!(
        r#"<rom name="a.gba" size="{}" crc="{:08x}"/>"#,
        content.len(),
        crc32fast::hash(&content)
    );
    let other = r#"<rom name="b.gba" size="7" crc="00000007"/>"#.to_string();
    let list = format!(
        "<datafile><header><name>Nintendo - Game Boy Advance</name><version>v1</version></header>
        {}{}</datafile>",
        entry("Orbit (USA, Europe)", equal),
        entry("Kite (Europe)", other)
    );
    fixtures::write(&desk.path("lists"), "no-intro/gba.dat", list.as_bytes());
    gamedb::build(&desk.path("lists"), &desk.path("games.sqlite")).unwrap();
    use_game_database_file(app, desk.path("games.sqlite")).unwrap();
    let known = |id| game_details(app, id).unwrap().recognised;
    desk.wait(|| known(orbit).is_some() && !app.hashing.is_running());
    let found = known(orbit).unwrap();
    assert_eq!((found.database.as_str(), found.version.as_str()), ("no-intro", "v1"));
    assert!(found.verified && found.by != "name");
    assert_eq!(found.differs, [], "the region it lacked is the game's own now");
    let set = HashMap::from([(Field::Title, Some("My Orbit".into())), (Field::Region, None)]);
    save_details(app, orbit, DetailChanges { set, revert: Vec::new() }).unwrap();
    let differs = known(orbit).unwrap().differs;
    let differs: Vec<_> = differs.iter().map(|k| (k.field, k.value.as_str())).collect();
    assert_eq!(differs, [(Field::Title, "Orbit"), (Field::Region, "USA; Europe")]);
    let by_name = known(id_of(&desk, "Kite"));
    assert!(by_name.is_none_or(|found| !found.verified));

    assert!(library_summary(app).unwrap().game_database);
    remove_game_database(app).unwrap();
    assert_eq!(desk.event_names().last().unwrap(), "library-changed");
    assert!(known(orbit).is_some(), "what was recognised stays");
}

#[test]
fn a_picture_without_a_game_gets_the_picked_one_and_can_go_back() {
    let desk = Desk::new();
    let app = &desk.app;
    let source = desk.path("source");
    library(&source);
    let pictures = desk.path("pictures");
    fixtures::write(&pictures, "Unknown Thing.png", &png(30, 40, [1, 9, 1]));
    let request = ScanRequest { media_path: Some(pictures), ..request(&source) };
    let plan = scan_source(app, request).unwrap();
    let choices = ImportChoices {
        new_vault_path: Some(desk.path("vault")),
        keep_unmatched: true,
        ..plan.choices
    };
    desk.finished(start_import(app, plan.scan_id, choices).unwrap().id);
    let open = || {
        let groups = attention(app, false).unwrap().questions;
        groups.into_iter().find(|group| group.kind == "unmatched-media")
    };
    let question = open().unwrap().questions.remove(0);
    assert!(question.game.is_none() && question.incoming.file_id.is_some());
    assert_eq!(question.about.as_deref(), Some("Unknown Thing"));
    assert_eq!(question.shows, Some(formats::model::MediaType::Cover));
    super::shapes::check("Question", &question);
    // No game shows the file, and its name is no arcade set.
    assert_eq!((attention(app, false).unwrap().certain, settle_questions(app).unwrap()), (0, 0));
    let answer = |game| answer_questions(app, vec![question.id], Answer::Accept, game);
    assert_eq!(answer(None).unwrap_err().kind, "refused");
    let kite = id_of(&desk, "Kite");
    let pictures = || game_details(app, kite).unwrap().media.len();
    let before = pictures();
    answer(Some(kite)).unwrap();
    assert_eq!((pictures(), open().is_none()), (before + 1, true));
    undo_answers(app).unwrap();
    assert_eq!((pictures(), open().unwrap().questions[0].game.is_none()), (before, true));
    let preview = artwork_preview(app, vec![question.id]).unwrap();
    assert_eq!((preview.files, preview.shared_files), (1, 0));
    delete_artwork(app, vec![question.id]).unwrap();
    assert!(open().is_none() && !attention(app, false).unwrap().can_undo);
}

#[test]
fn settings_name_the_files_that_no_import_took() {
    let desk = Desk::new();
    let folder = "system/configs/retroarch";
    let preset = format!("{folder}/config/Snes9x/Orbit.cfg");
    let secret = format!("{folder}/retroarch.cfg");
    let files: [(&str, &[u8]); 4] = [
        ("system/batocera.conf", b"system.language=en_US\n"),
        ("roms/snes/Orbit.sfc", &rom::snes(1, false)),
        (&preset, b"video_smooth = \"true\"\n"),
        (&secret, b"cheevos_password = \"invented-word\"\n"),
    ];
    tree(&desk.path("source"), &files);
    desk.import("source", Some("vault"));
    let row =
        system_files(&desk.app, None).unwrap().into_iter().find(|row| row.name == "Orbit.cfg");
    let details = system_file_details(&desk.app, row.unwrap().id, None).unwrap();
    assert_eq!(details.left_out, ["retroarch.cfg"]);
}

#[test]
fn a_description_found_online_by_name_waits_as_a_question_from_the_site() {
    let desk = Desk::with_games();
    let app = &desk.app;
    let kite = id_of(&desk, "Kite");
    let catalog = &app.vault().unwrap().catalog;
    let source = catalog.add_source("screenscraper", None, "").unwrap();
    let proposal = Proposal::Field {
        field: Field::Description,
        value: "A kite in the wind.".into(),
        raw: None,
        source: Some(source),
        matched: None,
    };
    let subject = format!("{NAME_MATCH}:{kite}:screenscraper:90001:description");
    let release = Some(kite);
    catalog.ask(&NewQuestion { group: NAME_MATCH.into(), subject, release, proposal }).unwrap();

    let groups = attention(app, false).unwrap().questions;
    let question = &groups.iter().find(|group| group.id == NAME_MATCH).unwrap().questions[0];
    assert_eq!(question.evidence, "Found online by the file name, not by the checksum.");
    assert_eq!(question.incoming.source.as_deref(), Some("ScreenScraper"));
    let fields = game_details(app, kite).unwrap().fields;
    let description = fields.iter().find(|value| value.field == Field::Description);
    assert!(description.is_none_or(|value| value.value.is_none()));
}
