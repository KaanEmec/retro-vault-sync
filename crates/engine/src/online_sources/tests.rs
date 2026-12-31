use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::{fs, thread};

use formats::model::{Field, SourceEntry};

use super::*;
use crate::catalog::MIGRATIONS;
use crate::testing;
use crate::vault::Vault;

mod screenscraper;

/// The key of the tests. No file of the vault and no log may hold it.
const TEST_KEY: &str = "test-key-5b8e3d71";

/// A site like ScreenScraper, with a developer login and the person's own.
const SITE: Site = Site {
    id: "pretend",
    name: "Pretend",
    sends: &["checksums", "sizes", "file-names", "game-names", "consoles", "account", "app"],
    params: &[
        ("crc", "checksums"),
        ("romtaille", "sizes"),
        ("romnom", "file-names"),
        ("recherche", "game-names"),
        ("systemeid", "consoles"),
        ("ssid", "account"),
        ("sspassword", "account"),
        ("devid", "app"),
        ("devpassword", "app"),
        ("game", "app"),
    ],
    licence: "Invented for tests",
    keys: &["ssid", "sspassword"],
    developer: &[("devid", Some("dev-41")), ("devpassword", Some("dev-word-9c1e"))],
    pace: None,
};

/// A pretend site on this computer. It gives its answers in turn, one for each connection, and
/// keeps the head of every request. Once they are given, it is gone.
struct Pretend {
    url: String,
    heads: Arc<Mutex<Vec<String>>>,
}

/// `(status, more headers, body)`. `{request}` in a body becomes the request's first line, as
/// some servers repeat it.
type Answer = (&'static str, &'static str, &'static str);

fn pretend(answers: Vec<Answer>) -> Pretend {
    serve(
        answers.into_iter().map(|(status, headers, body)| (status, headers, body.into())).collect(),
    )
}

/// The same with any bytes as answers, such as pictures.
fn serve(answers: Vec<(&'static str, &'static str, Vec<u8>)>) -> Pretend {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let heads = Arc::new(Mutex::new(Vec::new()));
    let kept = heads.clone();
    thread::spawn(move || {
        for (status, headers, body) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() <= 2 {
                    break;
                }
                head.push_str(&line);
            }
            let request = head.lines().next().unwrap_or_default();
            let body = match String::from_utf8(body) {
                Ok(text) => text.replace("{request}", request).into_bytes(),
                Err(bytes) => bytes.into_bytes(),
            };
            lock(&kept).push(head);
            let reply = format!(
                "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(&[reply.as_bytes(), &body].concat()).unwrap();
        }
    });
    Pretend { url, heads }
}

impl Pretend {
    fn requests(&self) -> Vec<String> {
        lock(&self.heads).clone()
    }
}

/// The key store of the tests, shared with the [`Online`] that uses it.
#[derive(Clone, Default)]
struct FakeKeys(Arc<Mutex<HashMap<String, String>>>);

impl Keys for FakeKeys {
    fn get(&self, site: &str, name: &str) -> Result<Option<String>> {
        Ok(lock(&self.0).get(&format!("{site} {name}")).cloned())
    }

    fn set(&self, site: &str, name: &str, value: &str) -> Result<()> {
        lock(&self.0).insert(format!("{site} {name}"), value.into());
        Ok(())
    }

    fn delete(&self, site: &str, name: &str) -> Result<()> {
        lock(&self.0).remove(&format!("{site} {name}"));
        Ok(())
    }
}

/// The sites as the app asks them, with the settings folder `settings` in `dir`.
fn online(dir: &Path, keys: &FakeKeys) -> Online {
    Online::new(&dir.join("settings"), Box::new(keys.clone()))
}

fn now() -> u64 {
    seconds(SystemTime::now())
}

#[test]
fn sources_are_asked_only_after_the_person_agreed_to_what_they_are_sent() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    let site = pretend(vec![("200 OK", "", "found")]);
    let url = format!("{}/game", site.url);
    assert_eq!(online.asked(&SITE).unwrap(), None);
    assert!(matches!(online.get(&SITE, &url, &[]), Err(Error::Refused(_))));
    online.answer(&SITE, false).unwrap();
    assert_eq!(online.asked(&SITE).unwrap(), Some(false));
    assert!(matches!(online.get(&SITE, &url, &[]), Err(Error::Refused(_))));
    assert!(site.requests().is_empty());

    online.answer(&SITE, true).unwrap();
    let reply = online.get(&SITE, &url, &[]).unwrap();
    assert_eq!((reply.status, reply.body.as_slice()), (200, b"found".as_slice()));
    // The answer is kept for the next start, until the site is sent something more.
    let again = self::online(dir.path(), &FakeKeys::default());
    assert_eq!(again.asked(&SITE).unwrap(), Some(true));
    const MORE: Site = Site { sends: &["checksums", "file-names", "account", "serials"], ..SITE };
    assert_eq!(again.asked(&MORE).unwrap(), None);
}

#[test]
fn sources_without_the_developer_login_of_the_build_are_off() {
    const UNBUILT: Site = Site { developer: &[("devid", None), ("devpassword", None)], ..SITE };
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    let site = pretend(vec![("200 OK", "", "found")]);
    online.answer(&UNBUILT, true).unwrap();
    assert!(!UNBUILT.is_available());
    assert!(matches!(online.get(&UNBUILT, &site.url, &[]), Err(Error::Refused(_))));
    assert!(site.requests().is_empty());
    // The public code has no login. Only a build with it in its environment has one.
    let built = option_env!("RVS_SCREENSCRAPER_DEVID").is_some()
        && option_env!("RVS_SCREENSCRAPER_DEVPASSWORD").is_some();
    assert_eq!(SCREENSCRAPER.is_available(), built);
    assert!(LIBRETRO_THUMBNAILS.is_available());
}

#[test]
fn sources_get_the_persons_keys_from_the_key_store() {
    let dir = tempfile::tempdir().unwrap();
    let keys = FakeKeys::default();
    let online = online(dir.path(), &keys);
    let site = pretend(vec![("200 OK", "", ""), ("200 OK", "", "")]);
    online.answer(&SITE, true).unwrap();
    online.get(&SITE, &site.url, &[("crc", "1A2B3C4D")]).unwrap();
    online.set_key(&SITE, "ssid", "otter").unwrap();
    online.set_key(&SITE, "sspassword", TEST_KEY).unwrap();
    online.get(&SITE, &site.url, &[("crc", "1A2B3C4D")]).unwrap();
    let requests = site.requests();
    let first = requests[0].lines().next().unwrap();
    assert!(first.contains("crc=1A2B3C4D&devid=dev-41&devpassword=dev-word-9c1e "), "{first}");
    let second = requests[1].lines().next().unwrap();
    assert!(second.contains("&ssid=otter&sspassword=test-key-5b8e3d71 "), "{second}");

    assert!(online.set_key(&SITE, "token", "word").is_err(), "only the site's own keys");
    online.forget_keys(&SITE).unwrap();
    assert!(lock(&keys.0).is_empty());
}

#[test]
fn sources_wait_as_long_as_a_refusal_for_too_many_requests_says_also_after_a_restart() {
    let (dir, vault) = testing::vault();
    let keys = FakeKeys::default();
    let online = online(dir.path(), &keys);
    online.answer(&SITE, true).unwrap();
    let orbit = vault.catalog.add_release(&testing::game("snes", "Orbit")).unwrap();
    let otter = vault.catalog.add_release(&testing::game("snes", "Star Otter")).unwrap();
    vault.catalog.queue_lookups(SITE.id, &[orbit, otter]).unwrap();
    let too_many = ("429 Too Many Requests", "Retry-After: 2\r\n", "slow down");
    let site = pretend(vec![too_many, ("200 OK", "", "found"), ("200 OK", "", "found")]);
    let asked = Mutex::new(Vec::new());
    let run = |online: &Online, vault: &Vault| {
        work_through(&vault.catalog, online, &SITE, &(), |release| {
            lock(&asked).push(release);
            let game = release.to_string();
            online.get(&SITE, &format!("{}/game", site.url), &[("game", &game)]).map(|_| ())
        })
        .unwrap()
    };

    let before = SystemTime::now();
    let until = run(&online, &vault).waits_until.expect("a wait");
    assert!(until >= seconds(before + Duration::from_secs(2)), "as long as the answer says");
    assert_eq!(vault.catalog.queued_lookups(SITE.id).unwrap(), [orbit, otter]);

    // A restart of the app: the wait and the queue are still there, and nothing is asked.
    let root = vault.root().to_path_buf();
    drop((online, vault));
    let (online, vault) = (self::online(dir.path(), &keys), Vault::open(&root).unwrap());
    assert_eq!(online.waits_until(&SITE).unwrap(), Some(until));
    assert_eq!(run(&online, &vault).waits_until, Some(until));
    assert_eq!((site.requests().len(), lock(&asked).len()), (1, 1));

    while now() < until {
        thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(run(&online, &vault), Outcome::default());
    assert_eq!(*lock(&asked), [orbit, orbit, otter], "the game that waited comes first");
    assert_eq!(site.requests().len(), 3);
    assert!(vault.catalog.queued_lookups(SITE.id).unwrap().is_empty());
}

#[test]
fn sources_that_ask_to_wait_without_saying_how_long_are_left_alone_for_a_minute() {
    const OTHER: Site = Site { id: "other", ..SITE };
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    online.answer(&OTHER, true).unwrap();
    let forever = ("429 Too Many Requests", "Retry-After: 99999999999999\r\n", "");
    let site = pretend(vec![("503 Service Unavailable", "", "busy"), forever]);
    let before = now();
    let Err(Error::Wait { until, .. }) = online.get(&SITE, &site.url, &[]) else { panic!() };
    assert!(until >= before + WAIT_UNSAID);
    // Another site is not kept waiting, and no site for ever.
    assert_eq!(online.waits_until(&OTHER).unwrap(), None);
    let Err(Error::Wait { until, .. }) = online.get(&OTHER, &site.url, &[]) else { panic!() };
    assert!(until <= now() + WAIT_LONGEST);
}

#[test]
fn sources_leave_the_test_key_in_no_file_of_the_vault_and_in_no_log() {
    let (dir, vault) = testing::vault();
    let keys = FakeKeys::default();
    let online = online(dir.path(), &keys);
    online.answer(&SITE, true).unwrap();
    online.set_key(&SITE, "ssid", "otter").unwrap();
    online.set_key(&SITE, "sspassword", TEST_KEY).unwrap();
    // The answers repeat the request with its keys, as ScreenScraper's do.
    let found = r#"{"header":{"commandRequested":"{request}"},"jeu":{"id":"3","noms":"Orbit"}}"#;
    let site = pretend(vec![
        ("200 OK", "", found),
        ("403 Forbidden", "", "Wrong login: {request}"),
        ("404 Not Found", "", "Not found: {request}"),
    ]);
    let games = ["Orbit", "Star Otter", "Moon Harbour", "Comet"];
    let games =
        games.map(|title| vault.catalog.add_release(&testing::game("snes", title)).unwrap());
    vault.catalog.queue_lookups(SITE.id, &games).unwrap();
    let source = vault.catalog.add_source(SITE.id, None, "").unwrap();
    let logs = dir.path().join("logs");
    fs::create_dir_all(&logs).unwrap();
    let mut log = fs::File::create(logs.join("retro-vault-sync.log")).unwrap();

    let mut look_up = |release: i64| {
        let asked = format!("sha1:{release:040}");
        let reply = online.get(&SITE, &format!("{}/api2/jeuInfos.php", site.url), &[])?;
        let answer = String::from_utf8_lossy(&reply.body).into_owned();
        match reply.status {
            200 => {
                let mut entry = SourceEntry { key: asked, ..SourceEntry::default() };
                entry.fields.insert(Field::Title, "Orbit".into());
                entry.provided.insert(Field::Title, SITE.provided("3"));
                entry.extra.push(("answer".into(), answer));
                vault.catalog.keep_record(source, Some(release), &entry)
            }
            404 => vault.catalog.remember_miss(SITE.id, &asked, 30),
            // A wrong login stops the run.
            status => Err(Error::Invalid(format!("Pretend answered {status}: {answer}"))),
        }
    };
    // The app's log keeps every failure. The game that failed is given up.
    while let Err(error) = work_through(&vault.catalog, &online, &SITE, &(), &mut look_up) {
        writeln!(log, "Looking up failed: {error}").unwrap();
        let first = vault.catalog.queued_lookups(SITE.id).unwrap()[0];
        vault.catalog.finish_lookup(SITE.id, first).unwrap();
    }
    drop(log);

    assert!(site.requests()[0].contains(TEST_KEY), "the site got the key");
    let (_, kept) = vault.catalog.records(games[0]).unwrap().remove(0);
    assert!(kept.extra[0].1.contains("sspassword=(hidden)"), "{:?}", kept.extra);
    assert!(vault.catalog.is_miss(SITE.id, &format!("sha1:{:040}", games[2])).unwrap());
    let logged = fs::read_to_string(logs.join("retro-vault-sync.log")).unwrap();
    assert_eq!(logged.lines().count(), 2, "the wrong login and the site that is gone: {logged}");
    drop((online, vault));
    let mut files = 0;
    for file in walk(dir.path()) {
        let bytes = fs::read(&file).unwrap();
        let found = bytes.windows(TEST_KEY.len()).any(|w| w == TEST_KEY.as_bytes());
        assert!(!found, "{} holds the key", file.display());
        files += 1;
    }
    assert!(files > 3, "the catalog, the settings and the log were searched");
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { files.extend(walk(&path)) } else { files.push(path) }
    }
    files
}

#[test]
fn a_request_to_sources_holds_no_path_user_name_or_computer_name() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    let site = pretend(vec![("200 OK", "", ""), ("200 OK", "", "")]);
    let by_file = [
        ("crc", "1A2B3C4D"),
        ("romnom", "Star Otter (USA).sfc"),
        ("romtaille", "524288"),
        ("systemeid", "4"),
    ];
    online.get(&SITE, &format!("{}/api2/jeuInfos.php", site.url), &by_file).unwrap();
    let picture = "Nintendo%20-%20Super%20Nintendo/Named_Boxarts/Star%20Otter.png";
    online.get(&SITE, &format!("{}/{picture}", site.url), &[]).unwrap();

    let home = std::env::home_dir().unwrap();
    let user = home.file_name().unwrap().to_string_lossy().to_lowercase();
    let computer = computer_name().unwrap_or_default().to_lowercase();
    let computer = computer.split('.').next().unwrap();
    for request in site.requests() {
        // The first line and the values of the headers; their names are always the same.
        let mut lines = request.lines();
        let sent: Vec<&str> = lines.next().into_iter().collect();
        let values = lines.filter_map(|line| line.split_once(':').map(|(_, value)| value));
        let sent = sent.into_iter().chain(values).collect::<Vec<_>>().join("\n").to_lowercase();
        assert!(!sent.contains(&home.to_string_lossy().to_lowercase()), "{sent}");
        assert!(!has_word(&sent, &user), "{sent}");
        assert!(computer.len() < 3 || !has_word(&sent, computer), "{sent}");
        assert!(sent.contains(&format!("retrovaultsync/{}", crate::VERSION)), "{sent}");
    }

    let refused = |url: &str, query: &[(&str, &str)]| {
        matches!(online.get(&SITE, url, query), Err(Error::Private(_)))
    };
    let path = home.join("roms").join("Star Otter.sfc");
    assert!(refused(&site.url, &[("romnom", &path.to_string_lossy())]));
    assert!(refused(&site.url, &[("romnom", r"C:\Games\Star Otter.sfc")]));
    assert!(refused(&site.url, &[("romnom", "roms/snes/Star Otter.sfc")]));
    assert!(refused(&format!("{}/{}", site.url, encoded(&home.to_string_lossy())), &[]));
    assert!(user.len() < 3 || refused(&format!("{}/{user}/roms", site.url), &[]));
    assert!(computer.len() < 3 || refused(&format!("{}/{computer}/roms", site.url), &[]));
    assert_eq!(site.requests().len(), 2, "nothing more was sent");
}

/// Whether `text` has `word` with no letter or digit right before or after it.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

#[test]
fn sources_send_a_name_in_a_title_but_not_in_a_path() {
    let personal = ["max".to_string(), "home".to_string()];
    let allowed = |url: &str, value: &str| {
        check_private(&SITE, url, &[("recherche", value)], &personal).is_ok()
    };
    let api = "https://api.example.org/api2/jeuRecherche.php";
    assert!(allowed(api, "Max Payne"));
    assert!(allowed(api, "Home Alone"));
    assert!(allowed(api, "Mega Man X / Rockman X"));
    for title in ["AC/DC", "Ranma 1/2 - Hard Battle", "F/A-18 Hornet"] {
        assert!(allowed(api, title), "{title}");
    }
    for path in ["/home/x/a.sfc", r"C:\a", "C:/a", "~/a", r"\\home\games\Home Alone.sfc"] {
        assert!(!allowed(api, path), "{path}");
    }
    assert!(!allowed(api, "/Users/max/roms/Max Payne.iso"));
    assert!(!allowed("https://api.example.org/max/roms", "Max Payne"));
    // A file name has no folders at all.
    let file = |value: &str| check_private(&SITE, api, &[("romnom", value)], &personal).is_ok();
    assert!(file("Ranma 1_2 - Hard Battle (Japan).sfc"));
    assert!(!file("Ranma 1/2 - Hard Battle (Japan).sfc"));
}

#[test]
fn sources_are_asked_at_the_pace_their_answers_set() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    online.set_pace(&SITE, 300).unwrap();
    let site = pretend(vec![("200 OK", "", ""), ("200 OK", "", "")]);
    online.get(&SITE, &site.url, &[]).unwrap();
    let first = Instant::now();
    online.get(&SITE, &site.url, &[]).unwrap();
    assert!(first.elapsed() >= Duration::from_millis(190), "300 a minute is one each 200 ms");
}

#[test]
fn sources_queue_games_in_order_and_forget_removed_ones() {
    let catalog = Catalog::in_memory().unwrap();
    let orbit = catalog.add_release(&testing::game("snes", "Orbit")).unwrap();
    let otter = catalog.add_release(&testing::game("snes", "Star Otter")).unwrap();
    catalog.queue_lookups(SITE.id, &[otter, orbit]).unwrap();
    catalog.queue_lookups(SITE.id, &[orbit]).unwrap();
    catalog.queue_lookups("other", &[orbit]).unwrap();
    assert_eq!(catalog.queued_lookups(SITE.id).unwrap(), [otter, orbit]);
    catalog.remove(&[otter], &[]).unwrap();
    assert_eq!(catalog.queued_lookups(SITE.id).unwrap(), [orbit]);
    catalog.finish_lookup(SITE.id, orbit).unwrap();
    assert!(catalog.queued_lookups(SITE.id).unwrap().is_empty());
    assert_eq!(catalog.queued_lookups("other").unwrap(), [orbit]);
}

#[test]
fn sources_are_not_asked_again_for_a_miss_until_it_expires() {
    let catalog = Catalog::in_memory().unwrap();
    let asked = "sha1:3a7c26b0dc7d2c4b0f7d8a3c6e0b1f8e2d4c6a90";
    assert!(!catalog.is_miss(SITE.id, asked).unwrap());
    catalog.remember_miss(SITE.id, asked, 30).unwrap();
    assert!(catalog.is_miss(SITE.id, asked).unwrap());
    assert!(!catalog.is_miss("other", asked).unwrap());
    catalog.remember_miss(SITE.id, asked, 0).unwrap();
    assert!(!catalog.is_miss(SITE.id, asked).unwrap(), "expired");
}

#[test]
fn values_from_sources_keep_the_site_its_id_the_date_and_the_licence() {
    let provided = SCREENSCRAPER.provided("3");
    assert_eq!((provided.by.as_str(), provided.id.as_deref()), ("screenscraper", Some("3")));
    assert!(provided.licence.as_deref().unwrap().starts_with("CC BY-NC-SA 4.0"));
    let at = provided.at.clone().unwrap();
    assert!(at.len() == 20 && at.ends_with('Z') && at.as_str() >= "2026-01-01", "{at}");

    let catalog = Catalog::in_memory().unwrap();
    let orbit = catalog.add_release(&testing::game("snes", "Orbit")).unwrap();
    let source = catalog.add_source(SCREENSCRAPER.id, None, "").unwrap();
    let mut entry = SourceEntry { key: "3".into(), ..SourceEntry::default() };
    entry.provided.insert(Field::Title, provided);
    catalog.keep_record(source, Some(orbit), &entry).unwrap();
    assert_eq!(catalog.records(orbit).unwrap(), [(source, entry)]);
}

#[test]
fn sources_know_each_consoles_own_ids() {
    assert_eq!(SCREENSCRAPER.ids_of("snes"), ["4"]);
    let snes = ["Nintendo - Super Nintendo Entertainment System"];
    assert_eq!(LIBRETRO_THUMBNAILS.ids_of("snes"), snes);
    assert_eq!(LIBRETRO_THUMBNAILS.ids_of("arcade"), ["MAME", "FBNeo - Arcade Games"]);
    assert!(SCREENSCRAPER.ids_of("2-xl").is_empty());
    assert!(SCREENSCRAPER.ids_of("no-such-console").is_empty());

    for site in SITES {
        let mut consoles = 0;
        for (system, ids) in site.ids() {
            let known = formats::systems::get(system).unwrap_or_else(|| panic!("{system}"));
            for id in ids {
                match site.id {
                    "screenscraper" => assert!(id.parse::<u16>().is_ok(), "{system} {id}"),
                    _ => assert!(known.libretro_db.contains(&id), "{system} {id}"),
                }
            }
            consoles += 1;
        }
        assert!(consoles > 100, "{}: {consoles}", site.id);
    }

    // Checked against the site's own list, as it answers it.
    let list: Vec<&str> = LIBRETRO_THUMBNAILS.ids().flat_map(|(_, ids)| ids).collect();
    let without_snes: Vec<&str> = list.iter().copied().filter(|id| *id != snes[0]).collect();
    assert!(LIBRETRO_THUMBNAILS.missing_from(&list).is_empty());
    assert_eq!(LIBRETRO_THUMBNAILS.missing_from(&without_snes), [("snes", snes[0])]);
}

#[test]
fn an_older_catalog_gets_the_queues_of_sources() {
    let (dir, vault) = testing::vault();
    let orbit = vault.catalog.add_release(&testing::game("snes", "Orbit")).unwrap();
    let root = vault.root().to_path_buf();
    drop(vault);
    let catalog = rusqlite::Connection::open(root.join(crate::catalog::FILE_NAME)).unwrap();
    // Back to the version before the queues, without the tables of that step and later ones.
    let at = MIGRATIONS.iter().position(|step| step.contains("CREATE TABLE online_queue")).unwrap();
    for step in &MIGRATIONS[at..] {
        for table in step.split("CREATE TABLE ").skip(1) {
            let name = table.split_whitespace().next().unwrap();
            catalog.execute_batch(&format!("DROP TABLE {name};")).unwrap();
        }
    }
    catalog.pragma_update(None, "user_version", at as i64).unwrap();
    drop(catalog);

    let vault = Vault::open(&root).unwrap();
    vault.catalog.queue_lookups(SITE.id, &[orbit]).unwrap();
    assert_eq!(vault.catalog.queued_lookups(SITE.id).unwrap(), [orbit]);
    drop(dir);
}

#[test]
fn sources_hide_a_key_in_every_form_that_an_answer_repeats_it() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    online.set_key(&SITE, "sspassword", "P@ss!word/ é").unwrap();
    let echo = r#"sent {request}
typed sspassword=P@ss!word/ é
small sspassword=P%40ss%21word%2f%20%c3%a9
plus sspassword=P%40ss%21word%2F+%C3%A9
json {"commandRequested":"https:\/\/api.example.org\/?sspassword=P@ss!word\/ \u00e9"}
bare P@ss!word/ é"#;
    let site = pretend(vec![("200 OK", "", echo)]);
    let reply = online.get(&SITE, &site.url, &[]).unwrap();
    let first = site.requests()[0].lines().next().unwrap().to_string();
    assert!(first.contains("sspassword=P%40ss%21word%2F%20%C3%A9 "), "sent as hidden: {first}");
    let body = String::from_utf8(reply.body).unwrap();
    for leak in ["P@ss", "P%40ss", "word/", r"word\/", "%c3%a9", "%C3%A9", r"\u00e9", "é"] {
        assert!(!body.contains(leak), "{leak} in {body}");
    }
    // Six forms of the key, and the developer login in the request that was sent back.
    assert_eq!(body.matches("(hidden)").count(), 8, "{body}");
}

/// A computer without a key store, such as a Linux desktop without a Secret Service.
struct NoKeyStore;

impl Keys for NoKeyStore {
    fn get(&self, _: &str, _: &str) -> Result<Option<String>> {
        Err(Error::Refused("The computer's key store didn't answer: no service.".into()))
    }

    fn set(&self, site: &str, name: &str, _: &str) -> Result<()> {
        self.get(site, name).map(|_| ())
    }

    fn delete(&self, site: &str, name: &str) -> Result<()> {
        self.get(site, name).map(|_| ())
    }
}

#[test]
fn sources_without_an_answer_from_the_key_store_are_asked_without_the_account() {
    let dir = tempfile::tempdir().unwrap();
    let online = Online::new(&dir.path().join("settings"), Box::new(NoKeyStore));
    online.answer(&SITE, true).unwrap();
    let site = pretend(vec![("200 OK", "", ""), ("200 OK", "", "")]);
    online.get(&SITE, &site.url, &[]).unwrap();
    let notice = online.notice().expect("said once");
    assert!(notice.contains("key store") && notice.contains("without your account"), "{notice}");
    online.get(&SITE, &site.url, &[]).unwrap();
    assert_eq!(online.notice(), None, "only once");
    for request in site.requests() {
        assert!(request.contains("devid=dev-41") && !request.contains("ssid="), "{request}");
    }
    assert!(online.set_key(&SITE, "sspassword", TEST_KEY).is_err(), "keeping a key fails");
}

#[test]
fn sources_drop_a_game_whose_request_would_send_a_path_with_the_reason_and_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    let catalog = Catalog::in_memory().unwrap();
    let games = ["Orbit", "Star Otter", "Comet"];
    let games = games.map(|title| catalog.add_release(&testing::game("snes", title)).unwrap());
    catalog.queue_lookups(SITE.id, &games).unwrap();
    let site = pretend(vec![]);
    let mut asked = Vec::new();
    let mut look_up = |release: i64| {
        asked.push(release);
        if release != games[1] {
            return Ok(());
        }
        online.get(&SITE, &site.url, &[("romnom", "roms/Star Otter.sfc")]).map(|_| ())
    };
    // Before the person agreed, every game stays.
    let refused = work_through(&catalog, &online, &SITE, &(), &mut look_up);
    assert!(matches!(refused, Err(Error::Refused(_))));
    assert_eq!(catalog.queued_lookups(SITE.id).unwrap(), games);

    online.answer(&SITE, true).unwrap();
    let outcome = work_through(&catalog, &online, &SITE, &(), &mut look_up).unwrap();
    assert_eq!(outcome.waits_until, None);
    let [(game, why)] = outcome.refused.as_slice() else { panic!("{outcome:?}") };
    assert!(*game == games[1] && why.contains("path"), "{why}");
    assert_eq!(asked, games, "the games after it were looked up");
    assert!(catalog.queued_lookups(SITE.id).unwrap().is_empty());
    assert!(site.requests().is_empty());
}

#[test]
fn sources_send_only_the_parameters_they_list_under_what_the_person_agreed_to() {
    for site in SITES.into_iter().chain([&SITE]) {
        for (name, sent) in site.params {
            assert!(site.sends.contains(sent), "{}: {name} sends {sent}", site.id);
        }
        for name in site.keys {
            assert!(site.params.contains(&(name, "account")), "{}: {name}", site.id);
        }
        for (name, _) in site.developer {
            assert!(site.params.contains(&(name, "app")), "{}: {name}", site.id);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    let site = pretend(vec![]);
    let unlisted = online.get(&SITE, &site.url, &[("email", "otter@example.org")]);
    assert!(matches!(unlisted, Err(Error::Invalid(_))), "a mistake of the app's code");
    assert!(site.requests().is_empty());
}

#[test]
fn sources_keep_the_queue_when_consent_is_taken_back_or_the_app_sends_an_unlisted_parameter() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    let catalog = Catalog::in_memory().unwrap();
    let games = ["Orbit", "Star Otter", "Comet"];
    let games = games.map(|title| catalog.add_release(&testing::game("snes", title)).unwrap());
    catalog.queue_lookups(SITE.id, &games).unwrap();
    let site = pretend(vec![("200 OK", "", "")]);

    // An unlisted parameter stops the run at the first game.
    let unlisted = work_through(&catalog, &online, &SITE, &(), |_| {
        online.get(&SITE, &site.url, &[("email", "otter@example.org")]).map(|_| ())
    });
    assert!(matches!(unlisted, Err(Error::Invalid(_))));
    assert_eq!(catalog.queued_lookups(SITE.id).unwrap(), games);

    // The person says no while the first game is looked up.
    let taken_back = work_through(&catalog, &online, &SITE, &(), |release| {
        online.get(&SITE, &site.url, &[("crc", "1A2B3C4D")])?;
        if release == games[0] {
            online.answer(&SITE, false)?;
        }
        Ok(())
    });
    assert!(matches!(taken_back, Err(Error::Refused(_))));
    assert_eq!(catalog.queued_lookups(SITE.id).unwrap(), &games[1..]);
    assert_eq!(site.requests().len(), 1);
}

#[test]
fn sources_never_wait_longer_than_a_week_also_when_the_clock_went_back() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.wait(&SITE, now() + 10 * WAIT_LONGEST).unwrap();
    let until = online.waits_until(&SITE).unwrap().unwrap();
    assert!(until <= now() + WAIT_LONGEST);
}

#[test]
fn sources_hide_a_key_however_an_answer_escapes_it() {
    let secrets = [("sspassword", "a b~é".to_string())];
    let echo = "x a+b~%c3%a9 y a%20b%7E%C3%A9 z sspassword=a+b%7e%C3%a9 j a b~\\u00e9 k a b~é.";
    let hidden = String::from_utf8(hide(echo.as_bytes(), &secrets)).unwrap();
    assert_eq!(
        hidden, "x (hidden) y (hidden) z sspassword=(hidden) j (hidden) k (hidden).",
        "{echo}"
    );
    // A user name only after its parameter, so that a title with the same word stays.
    let secrets = [("ssid", "otter".to_string())];
    let hidden = hide(b"Star Otter otter ssid=ot%74er", &secrets);
    assert_eq!(String::from_utf8(hidden).unwrap(), "Star Otter otter ssid=(hidden)");
}

#[test]
fn sources_hide_a_short_password_without_breaking_the_answer_and_keep_no_answer_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let online = online(dir.path(), &FakeKeys::default());
    online.answer(&SITE, true).unwrap();
    online.set_key(&SITE, "sspassword", "1234").unwrap();
    let answer = r#"{"romsize":"12345","crc":91234,"echo":"sspassword=1234","pin":"1234"}"#;
    let site = pretend(vec![("200 OK", "", answer), ("200 OK", "", r#"{"crc":"9876"}"#)]);
    let reply = online.get(&SITE, &site.url, &[]).unwrap();
    let body = String::from_utf8(reply.body).unwrap();
    let expected =
        r#"{"romsize":"12345","crc":91234,"echo":"sspassword=(hidden)","pin":"(hidden)"}"#;
    assert_eq!(body, expected);
    serde_json::from_str::<serde_json::Value>(&body).expect("still JSON");
    assert!(!reply.keep, "1234 is still inside 12345 and 91234");
    assert!(online.get(&SITE, &site.url, &[]).unwrap().keep, "an answer without it");

    let secrets = [("sspassword", r#"ab""#.to_string())];
    let answer = r#"{"echo":"sspassword=ab%22","escaped":"ab\"","title":"ab"}"#;
    let hidden = String::from_utf8(hide(answer.as_bytes(), &secrets)).unwrap();
    assert_eq!(hidden, r#"{"echo":"sspassword=(hidden)","escaped":"(hidden)","title":"ab"}"#);
    serde_json::from_str::<serde_json::Value>(&hidden).expect("still JSON");
    assert!(holds_password(hidden.as_bytes(), &secrets), "so the answer isn't kept");
}
