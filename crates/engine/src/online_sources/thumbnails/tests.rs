use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use formats::model::MediaType;
use tempfile::TempDir;

use super::*;
use crate::catalog::matches::Match;
use crate::catalog::questions::{Proposal, QuestionState};
use crate::lookup::KINDS;
use crate::online_sources::{Keys, decoded, lock, screenscraper};
use crate::testing;
use std::time::Instant;

pub(crate) const SNES: &str = "/Nintendo - Super Nintendo Entertainment System";

/// A pretend server of the thumbnails on this computer. It answers each path, decoded, from
/// `pages`, and every other one with 404, and keeps the paths that it was asked for.
pub(crate) struct Pretend {
    pub(crate) url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

pub(crate) fn pretend(pages: Vec<(String, Vec<u8>)>) -> Pretend {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let path = decoded(first.split(' ').nth(1).unwrap_or_default());
            let page = pages.iter().find(|(at, _)| *at == path).map(|(_, page)| page);
            // A page listed again with `!` before its path fails the first time.
            let fails = pages.iter().any(|(at, _)| at.strip_prefix('!') == Some(&path))
                && !lock(&kept).contains(&path);
            lock(&kept).push(path);
            let (status, body) = match page {
                _ if fails => ("500 Internal Server Error", b"Broken".as_slice()),
                Some(page) => ("200 OK", page.as_slice()),
                None => ("404 Not Found", b"Not found".as_slice()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    Pretend { url, asked }
}

impl Pretend {
    pub(crate) fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }
}

/// The site has no keys, so the key store is never asked.
pub(crate) struct NoKeys;

impl Keys for NoKeys {
    fn get(&self, _: &str, _: &str) -> Result<Option<String>> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn delete(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
}

/// A vault, the sites as this computer asks them, with consent for the thumbnails, and the
/// folder of the kept lists.
pub(crate) fn setup() -> (TempDir, Vault, Online, PathBuf) {
    let (dir, vault) = testing::vault();
    let online = Online::new(&dir.path().join("settings"), Box::new(NoKeys));
    online.answer(&LIBRETRO_THUMBNAILS, true).unwrap();
    // Faster than the site's own pace, so that the tests don't wait.
    online.set_pace(&LIBRETRO_THUMBNAILS, 60_000).unwrap();
    let lists = dir.path().join("data/thumbnail-lists");
    (dir, vault, online, lists)
}

/// An arcade game of the set `set`, that the arcade database knows by its content, with the
/// description `description` as its title.
fn arcade_game(vault: &Vault, set: &str, description: &str) -> i64 {
    let mut new = testing::game("arcade", description);
    let zip = format!("{set}.zip");
    let rom = testing::put(vault, FileKind::Rom, &format!("roms/arcade/{zip}"), set.as_bytes());
    new.parts.push(testing::part(&zip, rom, crate::catalog::releases::Role::Entry));
    let release = vault.catalog.add_release(&new).unwrap();
    let found = Match {
        database: "arcade".into(),
        list: "MAME".into(),
        version: "MAME 0.280".into(),
        entry: set.into(),
        algo: "crc32".into(),
        verified: true,
    };
    vault.catalog.set_match(release, &found).unwrap();
    release
}

/// A folder's page that lists these pictures.
pub(crate) fn page(names: &[&str]) -> Vec<u8> {
    let links = names.iter().map(|name| format!("<a href=\"{}.png\">x</a>\n", encoded(name)));
    links.collect::<String>().into_bytes()
}

/// A Super Nintendo game whose file is called `file`. With `database`, the game database knows
/// the file by that name from its checksum.
pub(crate) fn game(vault: &Vault, file: &str, database: Option<&str>) -> i64 {
    let mut new = testing::game("snes", file.split('.').next().unwrap());
    let rom = testing::put(vault, FileKind::Rom, &format!("roms/snes/{file}"), file.as_bytes());
    new.parts.push(testing::part(file, rom, crate::catalog::releases::Role::Entry));
    let release = vault.catalog.add_release(&new).unwrap();
    if let Some(entry) = database {
        let found = Match {
            database: "no-intro".into(),
            list: "Nintendo - Super Nintendo Entertainment System".into(),
            version: "2026-01-01".into(),
            entry: entry.into(),
            algo: "sha1".into(),
            verified: true,
        };
        vault.catalog.set_match(release, &found).unwrap();
    }
    release
}

pub(crate) fn cover() -> Vec<u8> {
    fixtures::png(32, 40, [40, 90, 160])
}

/// The covers of the console, and nothing else.
fn covers_only() -> Vec<(String, Vec<u8>)> {
    vec![
        (format!("{SNES}/Named_Boxarts/"), fixtures::THUMBNAIL_LIST.into()),
        (format!("{SNES}/Named_Boxarts/Orbit Racer (USA).png"), cover()),
        (format!("{SNES}/Named_Boxarts/Tidal Drift (USA).png"), fixtures::png(8, 8, [1, 2, 3])),
        (format!("{SNES}/Named_Boxarts/Café Rally (France).png"), fixtures::png(8, 8, [4, 5, 6])),
    ]
}

fn run(vault: &Vault, online: &Online, site: &Pretend, lists: &Path) -> Outcome {
    find_thumbnails(vault, online, &site.url, lists, &KINDS, &(), |_, _| Ok(())).unwrap()
}

#[test]
fn libretro_thumbnails_find_the_cover_of_a_game_known_by_checksum_whose_file_was_renamed() {
    let (_dir, vault, online, lists) = setup();
    let mut pages = covers_only();
    pages.push((format!("{SNES}/Named_Titles/"), fixtures::THUMBNAIL_LIST.into()));
    pages.push((format!("{SNES}/Named_Titles/Orbit Racer (USA).png"), fixtures::png(4, 3, [9; 3])));
    let site = pretend(pages);
    let orbit = game(&vault, "my racer.sfc", Some("Orbit Racer (USA)"));
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[orbit]).unwrap();

    assert_eq!(run(&vault, &online, &site, &lists), Outcome::default());

    let release = vault.catalog.releases(&[orbit]).unwrap().remove(0);
    let covers: Vec<_> = release.media.iter().filter(|m| m.kind == MediaType::Cover).collect();
    assert_eq!(covers.len(), 1);
    assert!(covers[0].is_main && !covers[0].chosen);
    assert_eq!(covers[0].file.path, "media/snes/covers/Orbit Racer (USA).png");
    assert_eq!(fs::read(vault.resolve(&covers[0].file.path).unwrap()).unwrap(), cover());
    assert_eq!(covers[0].region.as_deref(), Some("USA"));
    let title = release.media.iter().find(|m| m.kind == MediaType::TitleScreen).unwrap();
    assert_eq!(title.file.path, "media/snes/title-screens/Orbit Racer (USA).png");
    // Where they came from goes with them.
    let records = vault.catalog.records(orbit).unwrap();
    let (source, record) = &records[0];
    assert_eq!(covers[0].source, Some(*source));
    let kinds: Vec<MediaType> =
        records.iter().flat_map(|(_, record)| record.media.iter().map(|m| m.kind)).collect();
    assert_eq!(kinds, [MediaType::Cover, MediaType::TitleScreen]);
    let provided = record.media[0].provided.clone().unwrap();
    assert_eq!(provided.by, "libretro-thumbnails");
    let id = format!("{}/Named_Boxarts/Orbit Racer (USA).png", &SNES[1..]);
    assert_eq!(provided.id, Some(id));
    assert!(provided.at.is_some() && provided.licence.is_some());
    assert!(record.media[0].path.to_string_lossy().starts_with(&site.url));
    assert!(vault.catalog.questions(QuestionState::Open).unwrap().is_empty());
    assert!(vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap().is_empty());
}

#[test]
fn libretro_thumbnails_ask_for_no_file_again_on_a_second_run() {
    let (dir, vault, online, lists) = setup();
    let site = pretend(covers_only());
    let games = [
        game(&vault, "a.sfc", Some("Orbit Racer (USA)")),
        // Listed, but the site doesn't give it.
        game(&vault, "b.sfc", Some("Moon Harbour (USA)")),
        // No picture has its title.
        game(&vault, "Comet.sfc", None),
        game(&vault, "Tidal Drift (Europe).sfc", None),
        game(&vault, "Café Rally (France).sfc", None),
    ];
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &games).unwrap();
    run(&vault, &online, &site, &lists);
    let first = site.asked();
    // Each list once, and each picture that a game lacks.
    let mut expected: Vec<String> =
        ["Named_Boxarts/", "Named_Snaps/", "Named_Titles/", "Named_Logos/"]
            .map(|folder| format!("{SNES}/{folder}"))
            .into();
    expected.extend(
        ["Orbit Racer (USA)", "Moon Harbour (USA)", "Tidal Drift (USA)", "Café Rally (France)"]
            .map(|name| format!("{SNES}/Named_Boxarts/{name}.png")),
    );
    let mut sorted = first.clone();
    sorted.sort();
    expected.sort();
    assert_eq!(sorted, expected);
    assert!(
        vault
            .catalog
            .is_miss(
                LIBRETRO_THUMBNAILS.id,
                &format!("{}/Named_Boxarts/Moon Harbour (USA).png", &SNES[1..])
            )
            .unwrap()
    );

    // Again, also after a restart, and with the questions not yet answered.
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &games).unwrap();
    run(&vault, &online, &site, &lists);
    let online = Online::new(&dir.path().join("settings"), Box::new(NoKeys));
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &games).unwrap();
    assert_eq!(run(&vault, &online, &site, &lists), Outcome::default());
    assert_eq!(site.asked(), first, "nothing was asked again");

    // A refused picture isn't fetched again either.
    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    let ids: Vec<i64> = open.iter().map(|q| q.id).collect();
    screenscraper::answer(&vault, &ids, QuestionState::Rejected, &()).unwrap();
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &games).unwrap();
    run(&vault, &online, &site, &lists);
    assert_eq!(site.asked(), first);
}

#[test]
fn libretro_thumbnails_ask_about_a_cover_found_by_a_name_alone_and_never_link_it() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(covers_only());
    let tidal = game(&vault, "Tidal Drift (Europe).sfc", None);
    let cafe = game(&vault, "Café Rally (France).sfc", None);
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[tidal, cafe]).unwrap();
    run(&vault, &online, &site, &lists);

    for release in vault.catalog.releases(&[tidal, cafe]).unwrap() {
        assert!(release.media.is_empty(), "{}", release.title());
    }
    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    let groups: Vec<(Option<i64>, &str)> =
        open.iter().map(|q| (q.release, q.group.as_str())).collect();
    // The same title only is answered game by game; the same whole name for the console.
    let by_title = format!("online-name-match:game-{tidal}");
    assert_eq!(groups, [(Some(tidal), by_title.as_str()), (Some(cafe), "online-name-match:snes")]);

    // A yes brings it in as the main cover of a game without one.
    screenscraper::answer(&vault, &[open[0].id], QuestionState::Accepted, &()).unwrap();
    let release = vault.catalog.releases(&[tidal]).unwrap().remove(0);
    assert_eq!(release.media[0].file.path, "media/snes/covers/Tidal Drift (Europe).png");
    let bytes = fs::read(vault.resolve(&release.media[0].file.path).unwrap()).unwrap();
    assert_eq!(bytes, fixtures::png(8, 8, [1, 2, 3]));
    assert!(release.media[0].is_main);

    // A yes to a picture that the cache lost asks the site again.
    let Proposal::Fetched { path, .. } = &open[1].proposal else { panic!("{:?}", open[1]) };
    fs::remove_file(vault.resolve(path).unwrap()).unwrap();
    screenscraper::answer(&vault, &[open[1].id], QuestionState::Accepted, &()).unwrap();
    assert_eq!(vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap(), [cafe]);
    let asked = site.asked().len();
    run(&vault, &online, &site, &lists);
    assert_eq!(site.asked().len(), asked + 1);
    assert_eq!(vault.catalog.questions(QuestionState::Open).unwrap().len(), 1);
}

#[test]
fn libretro_thumbnails_add_a_different_cover_of_a_sure_match_beside_a_chosen_one() {
    let (_dir, vault, online, lists) = setup();
    let snap = fixtures::png(16, 12, [200, 10, 10]);
    let mut pages = covers_only();
    pages.push((format!("{SNES}/Named_Snaps/"), fixtures::THUMBNAIL_LIST.into()));
    pages.push((format!("{SNES}/Named_Snaps/Orbit Racer (USA).png"), snap.clone()));
    let site = pretend(pages);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    let own = testing::put(&vault, FileKind::Media, "media/snes/covers/mine.png", &cover()[..20]);
    vault.catalog.add_own_media(orbit, &testing::media(own, MediaType::Cover)).unwrap();
    // Found by its name alone, a cover beside the game's own isn't even asked for.
    let tidal = game(&vault, "Tidal Drift (Europe).sfc", None);
    let theirs = testing::put(&vault, FileKind::Media, "media/snes/covers/tidal.png", b"t");
    vault.catalog.add_media(tidal, &testing::media(theirs, MediaType::Cover)).unwrap();
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[orbit, tidal]).unwrap();
    let mut found = Vec::new();
    let kinds = [MediaType::Cover, MediaType::Screenshot];
    find_thumbnails(&vault, &online, &site.url, &lists, &kinds, &(), |release, got| {
        found.extend(got.map(|picture| (release, picture.clone())));
        Ok(())
    })
    .unwrap();

    let asked = site.asked();
    assert!(!asked.iter().any(|path| path.contains("Boxarts/Tidal")), "{asked:?}");
    assert!(!site.asked().iter().any(|path| path.contains("Named_Titles")), "only the kinds asked");
    let release = vault.catalog.releases(&[orbit]).unwrap().remove(0);
    let main = |kind| release.media.iter().find(|m| m.kind == kind && m.is_main).unwrap();
    assert_eq!(main(MediaType::Cover).file.id, own);
    assert!(main(MediaType::Cover).chosen);
    let covers: Vec<_> = release.media.iter().filter(|m| m.kind == MediaType::Cover).collect();
    assert_eq!(covers.len(), 2, "the found cover comes beside by itself (D-111)");
    assert_eq!(fs::read(vault.resolve(&covers[1].file.path).unwrap()).unwrap(), cover());
    let screenshot = main(MediaType::Screenshot);
    assert_eq!(fs::read(vault.resolve(&screenshot.file.path).unwrap()).unwrap(), snap);

    let got: Vec<_> = found.iter().filter(|(release, _)| *release == orbit).map(|f| &f.1).collect();
    assert!(got.iter().all(|picture| picture.how == How::SameFile));
    let beside: Vec<(MediaType, bool)> = got.iter().map(|p| (p.kind, p.beside)).collect();
    assert_eq!(beside, [(MediaType::Cover, true), (MediaType::Screenshot, false)]);
    assert_eq!(got[0].main_before, Some((main(MediaType::Cover).id, true)));
    let tidal = found.iter().filter(|(release, _)| *release == tidal);
    assert!(tidal.clone().all(|(_, picture)| picture.kind != MediaType::Cover), "{found:?}");
}

#[test]
fn libretro_thumbnails_are_asked_nothing_before_the_person_agreed() {
    let (dir, vault, _, lists) = setup();
    let online = Online::new(&dir.path().join("other-settings"), Box::new(NoKeys));
    let site = pretend(covers_only());
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[orbit]).unwrap();
    let result = find_thumbnails(&vault, &online, &site.url, &lists, &KINDS, &(), |_, _| Ok(()));
    assert!(matches!(result, Err(Error::Refused(_))), "{result:?}");
    assert!(site.asked().is_empty());
    assert_eq!(vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap(), [orbit]);
}

#[test]
fn libretro_thumbnails_keep_a_record_for_each_game_that_finds_one_picture() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(covers_only());
    let europe = game(&vault, "Tidal Drift (Europe).sfc", None);
    let japan = game(&vault, "Tidal Drift (Japan).sfc", None);
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[europe, japan]).unwrap();
    run(&vault, &online, &site, &lists);
    let first = site.asked();

    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[europe, japan]).unwrap();
    run(&vault, &online, &site, &lists);
    assert_eq!(site.asked(), first, "nothing was asked again");
    let source = vault.catalog.add_source(LIBRETRO_THUMBNAILS.id, None, "").unwrap();
    let mut keys: Vec<String> = vault.catalog.known_entries(source).unwrap().into_keys().collect();
    keys.sort();
    let picture = format!("{}/Named_Boxarts/Tidal Drift (USA)", &SNES[1..]);
    assert_eq!(keys, [format!("{europe}/{picture}"), format!("{japan}/{picture}")]);
}

#[test]
fn libretro_thumbnails_find_an_arcade_game_by_its_description() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(vec![
        ("/MAME/Named_Boxarts/".into(), page(&["Orbit Kite (World)", "Orbit Kite (Japan)"])),
        ("/MAME/Named_Boxarts/Orbit Kite (World).png".into(), cover()),
    ]);
    let kite = arcade_game(&vault, "orbitk", "Orbit Kite (World)");
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[kite]).unwrap();
    run(&vault, &online, &site, &lists);
    let release = vault.catalog.releases(&[kite]).unwrap().remove(0);
    assert_eq!(release.media[0].file.path, "media/arcade/covers/Orbit Kite (World).png");
    assert!(release.media[0].is_main);
}

#[test]
fn libretro_thumbnails_prefer_a_whole_name_in_any_console_to_a_title_in_the_first() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(vec![
        ("/MAME/Named_Boxarts/".into(), page(&["Orbit Kite (Japan)"])),
        ("/MAME/Named_Boxarts/Orbit Kite (Japan).png".into(), fixtures::png(8, 8, [1, 1, 1])),
        ("/FBNeo - Arcade Games/Named_Boxarts/".into(), page(&["Orbit Kite (World)"])),
        ("/FBNeo - Arcade Games/Named_Boxarts/Orbit Kite (World).png".into(), cover()),
    ]);
    let kite = arcade_game(&vault, "orbitk", "Orbit Kite (World)");
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[kite]).unwrap();
    run(&vault, &online, &site, &lists);
    let release = vault.catalog.releases(&[kite]).unwrap().remove(0);
    assert_eq!(release.media[0].file.path, "media/arcade/covers/Orbit Kite (World).png");
    assert!(vault.catalog.questions(QuestionState::Open).unwrap().is_empty());
    assert!(!site.asked().iter().any(|path| path.ends_with("(Japan).png")), "{:?}", site.asked());
}

#[test]
fn libretro_thumbnails_keep_no_list_from_a_page_without_pictures() {
    let (_dir, vault, online, lists) = setup();
    let busy = b"<html><body>Down for maintenance</body></html>".to_vec();
    let site = pretend(vec![(format!("{SNES}/Named_Boxarts/"), busy)]);
    let orbit = game(&vault, "a.sfc", Some("Orbit Racer (USA)"));
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[orbit]).unwrap();
    let result = find_thumbnails(&vault, &online, &site.url, &lists, &KINDS, &(), |_, _| Ok(()));
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    assert!(!lists.join(&SNES[1..]).join("Named_Boxarts.txt").exists());
    assert_eq!(vault.catalog.queued_lookups(LIBRETRO_THUMBNAILS.id).unwrap(), [orbit]);
}

#[test]
fn libretro_thumbnails_are_asked_once_a_second_unless_the_site_says_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let online = Online::new(&dir.path().join("settings"), Box::new(NoKeys));
    online.answer(&LIBRETRO_THUMBNAILS, true).unwrap();
    let site = pretend(Vec::new());
    online.get(&LIBRETRO_THUMBNAILS, &format!("{}/a", site.url), &[]).unwrap();
    let first = Instant::now();
    online.get(&LIBRETRO_THUMBNAILS, &format!("{}/b", site.url), &[]).unwrap();
    assert!(first.elapsed() >= Duration::from_millis(990), "{:?}", first.elapsed());
}

#[test]
fn libretro_thumbnails_leave_nothing_in_the_vault_after_a_no() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(covers_only());
    let tidal = game(&vault, "Tidal Drift (Europe).sfc", None);
    let files = vault.catalog.file_count().unwrap();
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[tidal]).unwrap();
    run(&vault, &online, &site, &lists);
    assert_eq!(vault.catalog.file_count().unwrap(), files, "the picture waits outside the vault");

    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    screenscraper::answer(&vault, &[open[0].id], QuestionState::Rejected, &()).unwrap();
    assert_eq!(vault.catalog.file_count().unwrap(), files);
    let waiting = vault.resolve("cache/online").unwrap();
    assert!(fs::read_dir(&waiting).map_or(true, |mut entries| entries.next().is_none()));
    assert!(!vault.resolve("media/snes/covers").unwrap().exists());
}

#[test]
fn libretro_thumbnails_keep_a_cover_chosen_after_the_question_main_on_a_yes() {
    let (_dir, vault, online, lists) = setup();
    let site = pretend(covers_only());
    let cafe = game(&vault, "Café Rally (France).sfc", None);
    vault.catalog.queue_lookups(LIBRETRO_THUMBNAILS.id, &[cafe]).unwrap();
    run(&vault, &online, &site, &lists);
    let own = testing::put(&vault, FileKind::Media, "media/snes/covers/mine.png", &cover());
    vault.catalog.add_own_media(cafe, &testing::media(own, MediaType::Cover)).unwrap();

    let open = vault.catalog.questions(QuestionState::Open).unwrap();
    screenscraper::answer(&vault, &[open[0].id], QuestionState::Accepted, &()).unwrap();
    let release = vault.catalog.releases(&[cafe]).unwrap().remove(0);
    let covers: Vec<(i64, bool, bool)> =
        release.media.iter().map(|m| (m.file.id, m.is_main, m.chosen)).collect();
    assert_eq!(covers.len(), 2, "the new cover comes beside: {covers:?}");
    assert!(covers.contains(&(own, true, true)), "{covers:?}");
}
