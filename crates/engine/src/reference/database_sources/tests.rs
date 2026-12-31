use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;
use crate::reference::Reference;
use crate::reference::database_files::{add, files};

/// A file on the pretend site, with its entity tag.
#[derive(Clone)]
struct Page {
    body: Vec<u8>,
    etag: String,
    status: u16,
    /// Headers of an answer without a body, such as `Location`.
    extra: String,
}

/// A pretend site on this computer. It records what it was asked and can cut off one answer.
struct Site {
    base: String,
    pages: Arc<Mutex<HashMap<String, Page>>>,
    requests: Arc<Mutex<Vec<String>>>,
    /// The next answer ends after this many bytes of its body.
    cut: Arc<Mutex<Option<usize>>>,
}

impl Site {
    fn start() -> Site {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let site =
            Site { base, pages: Arc::default(), requests: Arc::default(), cut: Arc::default() };
        let (pages, requests, cut) = (site.pages.clone(), site.requests.clone(), site.cut.clone());
        // The thread ends with the test process.
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                while reader.read_line(&mut request).unwrap() > 2 {}
                requests.lock().unwrap().push(request.clone());
                let head = request.lines().next().unwrap_or_default().to_string();
                let mut words = head.split(' ');
                let (method, path) = (words.next().unwrap(), words.next().unwrap());
                let header = |name: &str| {
                    request.lines().find_map(|line| {
                        let (key, value) = line.split_once(": ")?;
                        key.eq_ignore_ascii_case(name).then(|| value.trim().to_string())
                    })
                };
                let page = pages.lock().unwrap().get(path).cloned();
                let Some(page) = page else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                };
                if page.status != 200 || !page.extra.is_empty() {
                    let (status, extra) = (page.status, &page.extra);
                    let length =
                        if extra.contains("Content-Length") { "" } else { "Content-Length: 0\r\n" };
                    let _ = stream.write_all(
                        format!("HTTP/1.1 {status} X\r\n{extra}{length}Connection: close\r\n\r\n")
                            .as_bytes(),
                    );
                    continue;
                }
                let from = header("range")
                    .filter(|_| header("if-range").as_deref() == Some(page.etag.as_str()))
                    .and_then(|range| range.strip_prefix("bytes=")?.strip_suffix('-')?.parse().ok())
                    .filter(|from| *from < page.body.len())
                    .unwrap_or(0);
                let status = match from {
                    0 => "200 OK".to_string(),
                    _ => format!(
                        "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
                        page.body.len() - 1,
                        page.body.len()
                    ),
                };
                let body = &page.body[from..];
                let head = format!(
                    "HTTP/1.1 {status}\r\nETag: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    page.etag,
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                if method == "GET" {
                    let send = cut.lock().unwrap().take().map_or(body.len(), |n| n.min(body.len()));
                    let _ = stream.write_all(&body[..send]);
                }
            }
        });
        site
    }

    fn put(&self, path: &str, body: &[u8], etag: &str) {
        let etag = format!("\"{etag}\"");
        let page = Page { body: body.to_vec(), etag, status: 200, extra: String::new() };
        self.pages.lock().unwrap().insert(path.into(), page);
    }

    /// An answer without a body.
    fn answer(&self, path: &str, status: u16, extra: &str) {
        let page = Page { body: Vec::new(), etag: String::new(), status, extra: extra.into() };
        self.pages.lock().unwrap().insert(path.into(), page);
    }

    fn refuse(&self, path: &str, status: u16) {
        self.pages.lock().unwrap().get_mut(path).unwrap().status = status;
    }

    /// The first line of each request since the last call.
    fn asked(&self) -> Vec<String> {
        let requests = std::mem::take(&mut *self.requests.lock().unwrap());
        requests.iter().map(|r| r.lines().next().unwrap_or_default().to_string()).collect()
    }

    /// `source` as it is, but on this site.
    fn source(&self, id: &str, path: &str) -> Source {
        let address = format!("{}{path}", self.base).leak();
        Source { address, ..source(id).unwrap().clone() }
    }
}

/// Adds a download as the person would, giving the arcade to a list without a console.
fn keep(mut prepared: Prepared, folder: &Path) {
    let downloaded = prepared.take_downloaded();
    let answers = prepared
        .consoles
        .iter()
        .map(|c| (c.name.clone(), Some(c.system.clone().unwrap_or("arcade".into()))))
        .collect();
    add(prepared, folder, &answers, None).unwrap();
    downloaded.unwrap().remember(folder).unwrap();
}

fn systems(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

fn logiqx(name: &str, games: &[(&str, u32)]) -> String {
    let games: String = games
        .iter()
        .map(|(game, crc)| {
            format!(
                r#"<game name="{game}"><description>{game}</description><rom name="{game}.bin" size="4" crc="{crc:08x}"/></game>"#
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?><datafile><header><name>{name}</name><version>20261229</version></header>{games}</datafile>"#
    )
}

/// A Redump list as its site sends it: one list in a zip.
fn redump(name: &str, games: &[(&str, u32)]) -> Vec<u8> {
    let member = format!("{name} - Datfile (2) (2026-12-29).dat");
    fixtures::zip(&[(member.as_str(), logiqx(name, games).as_bytes())])
}

const LISTXML: &str = r#"<?xml version="1.0"?>
<mame build="0.289 (invented)">
  <machine name="orbitk"><description>Orbit Kite (World)</description><year>1991</year>
    <rom name="a.bin" size="16" crc="0000000c"/></machine>
</mame>"#;

#[test]
fn every_source_says_where_it_comes_from_its_licence_size_and_credit() {
    for source in SOURCES {
        assert!(source.address.starts_with("https://"), "{}", source.id);
        for text in [source.name, source.content, source.licence, source.size, source.credit] {
            assert!(!text.trim().is_empty(), "{}", source.id);
        }
    }
}

#[test]
fn no_source_that_the_app_downloads_points_to_a_blocked_site() {
    for source in SOURCES.iter().filter(|source| source.how != How::Person) {
        assert!(!is_blocked(source.address), "{} downloads from a blocked site", source.id);
    }
    // The sites that refuse apps are only opened in the browser.
    let person: Vec<&str> = SOURCES.iter().filter(|s| s.how == How::Person).map(|s| s.id).collect();
    assert_eq!(person, ["no-intro", "tosec", "catver"]);
    assert!(SOURCES.iter().filter(|s| s.how == How::Person).all(|s| is_blocked(s.address)));
    assert!(is_blocked("https://www.tosecdev.org/downloads"));
    assert!(is_blocked("https://github.com/mamedev/mame/releases/download/mame0289/x.zip"));
    assert!(!is_blocked("https://api.github.com/repos/mamedev/mame/releases/latest"));
}

#[test]
fn a_download_from_a_blocked_site_or_one_the_person_adds_is_refused_before_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let arcade = systems(&["arcade"]);
    let blocked = Source { address: "https://datomatic.no-intro.org/x.dat", ..SOURCES[2].clone() };
    assert!(download(&blocked, &arcade, dir.path(), 1, &()).is_err());
    let refused = download(source("tosec").unwrap(), &arcade, dir.path(), 1, &());
    assert!(matches!(refused, Err(Error::Refused(_))));
    assert!(files(dir.path()).unwrap().is_empty());
}

#[test]
fn redump_lists_are_fetched_only_for_consoles_in_the_vault_and_added_only_after_a_yes() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer (Europe)", 1)]), "a");
    site.put("/datfile/PS2", &redump("Sony - PlayStation 2", &[("Orbit Racer 2", 2)]), "b");
    let redump = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("databases");
    let vault = systems(&["psx", "snes"]);
    assert!(is_offered(&redump, &vault));
    assert!(!is_offered(&redump, &systems(&["snes"])));

    let prepared = download(&redump, &vault, &folder, 1, &()).unwrap();
    assert_eq!(site.asked(), ["GET /datfile/PSX HTTP/1.1"]);
    assert_eq!(prepared.consoles.len(), 1);
    assert_eq!(prepared.consoles[0].name, "Sony - PlayStation");
    assert_eq!(prepared.consoles[0].system.as_deref(), Some("psx"), "suggested as for a file");
    assert!(files(&folder).unwrap().is_empty(), "nothing is added before the yes");
    assert!(!folder.join("downloads").read_dir().unwrap().any(|_| true), "no download is left");

    add(prepared, &folder, &BTreeMap::new(), None).unwrap();
    let added = files(&folder).unwrap();
    let lists = Reference::open(&added[0]).unwrap().lists().unwrap();
    assert_eq!(lists.len(), 1);
    assert_eq!((lists[0].source.as_str(), lists[0].notice.as_str()), ("Redump", redump.credit));
}

#[test]
fn a_request_names_only_the_app_and_its_version() {
    let site = Site::start();
    site.put(
        "/fbneo.dat",
        logiqx("FinalBurn Neo - Arcade Games", &[("orbitk", 3)]).as_bytes(),
        "a",
    );
    let fbneo = site.source("fbneo", "/fbneo.dat");
    let dir = tempfile::tempdir().unwrap();
    *site.cut.lock().unwrap() = Some(40);
    assert!(download(&fbneo, &systems(&["arcade"]), dir.path(), 1, &()).is_err());
    keep(download(&fbneo, &systems(&["arcade"]), dir.path(), 1, &()).unwrap(), dir.path());
    check(&fbneo, &systems(&["arcade"]), dir.path(), 2).unwrap();
    let requests = site.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let agent = format!("user-agent: retrovaultsync/{}", crate::VERSION);
    for request in requests.iter() {
        let lines: Vec<String> = request.lines().map(str::to_ascii_lowercase).collect();
        assert!(lines[0].ends_with(" /fbneo.dat http/1.1"), "{}", lines[0]);
        assert!(lines.contains(&agent), "{request}");
        let allowed = ["host:", "user-agent:", "accept: */*", "range: bytes=", "if-range: \""];
        for line in lines[1..].iter().filter(|l| !l.is_empty()) {
            assert!(allowed.iter().any(|a| line.starts_with(a)), "{line}");
        }
    }
}

#[test]
fn a_second_check_on_the_same_day_makes_no_request() {
    let site = Site::start();
    let list = |crc| redump("Sony - PlayStation", &[("Orbit Racer (Europe)", crc)]);
    site.put("/datfile/PSX", &list(1), "first");
    let redump = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let vault = systems(&["psx"]);

    assert_eq!(check(&redump, &vault, dir.path(), 10).unwrap(), None, "never downloaded");
    drop(download(&redump, &vault, dir.path(), 10, &()).unwrap());
    assert_eq!(check(&redump, &vault, dir.path(), 10).unwrap(), None, "never added");
    keep(download(&redump, &vault, dir.path(), 10, &()).unwrap(), dir.path());
    site.asked();
    assert_eq!(check(&redump, &vault, dir.path(), 10).unwrap(), Some(false));
    assert!(site.asked().is_empty(), "the download asked today");

    assert_eq!(check(&redump, &vault, dir.path(), 11).unwrap(), Some(false));
    assert_eq!(site.asked(), ["HEAD /datfile/PSX HTTP/1.1"]);
    site.put("/datfile/PSX", &list(2), "second");
    assert_eq!(check(&redump, &vault, dir.path(), 11).unwrap(), Some(false));
    assert!(site.asked().is_empty(), "a second run on the same day");
    assert_eq!(check(&redump, &vault, dir.path(), 12).unwrap(), Some(true));
    assert_eq!(check(&redump, &vault, dir.path(), 12).unwrap(), Some(true));
    assert_eq!(site.asked().len(), 1);
}

#[test]
fn a_site_that_asks_to_wait_is_not_asked_again_that_day() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 1)]), "a");
    let redump = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let vault = systems(&["psx"]);
    keep(download(&redump, &vault, dir.path(), 1, &()).unwrap(), dir.path());
    site.refuse("/datfile/PSX", 429);
    site.asked();
    let error = check(&redump, &vault, dir.path(), 2).unwrap_err();
    assert!(error.to_string().contains("asks to wait"), "{error}");
    assert_eq!(check(&redump, &vault, dir.path(), 2).unwrap(), Some(false));
    assert_eq!(site.asked().len(), 1);
}

#[test]
fn an_interrupted_download_continues_where_it_stopped() {
    let site = Site::start();
    let list = logiqx("FinalBurn Neo - Arcade Games", &[("orbitk", 3), ("orbitkj", 4)]);
    site.put("/fbneo.dat", list.as_bytes(), "a");
    let fbneo = site.source("fbneo", "/fbneo.dat");
    let dir = tempfile::tempdir().unwrap();
    let arcade = systems(&["arcade"]);
    *site.cut.lock().unwrap() = Some(100);
    let error = download(&fbneo, &arcade, dir.path(), 1, &()).unwrap_err();
    assert!(error.to_string().contains("continue"), "{error}");
    let prepared = download(&fbneo, &arcade, dir.path(), 1, &()).unwrap();
    assert_eq!(prepared.consoles[0].games, 2);
    let requests = site.requests.lock().unwrap();
    let second = requests[1].to_ascii_lowercase();
    assert!(second.contains("range: bytes=100-") && second.contains("if-range: \"a\""), "{second}");
}

#[test]
fn a_file_that_changed_since_the_interruption_is_fetched_again_from_the_start() {
    let site = Site::start();
    site.put(
        "/fbneo.dat",
        logiqx("FinalBurn Neo - Arcade Games", &[("orbitk", 3)]).as_bytes(),
        "a",
    );
    let fbneo = site.source("fbneo", "/fbneo.dat");
    let dir = tempfile::tempdir().unwrap();
    let arcade = systems(&["arcade"]);
    *site.cut.lock().unwrap() = Some(100);
    assert!(download(&fbneo, &arcade, dir.path(), 1, &()).is_err());
    let newer =
        logiqx("FinalBurn Neo - Arcade Games", &[("orbitk", 3), ("orbitkj", 4), ("orbx", 5)]);
    site.put("/fbneo.dat", newer.as_bytes(), "b");
    let prepared = download(&fbneo, &arcade, dir.path(), 1, &()).unwrap();
    assert_eq!(prepared.consoles[0].games, 3);
}

#[test]
fn mames_list_comes_from_its_newest_release_and_only_for_a_vault_with_arcade_games() {
    let site = Site::start();
    let release = format!(
        r#"{{"tag_name":"mame0289","assets":[
            {{"id":6,"name":"mame0289b_x64.exe","url":"{0}/assets/6"}},
            {{"id":7,"name":"mame0289lx.zip","url":"{0}/assets/7"}}]}}"#,
        site.base
    );
    site.put("/releases/latest", release.as_bytes(), "r");
    site.put("/assets/7", &fixtures::zip(&[("mame0289.xml", LISTXML.as_bytes())]), "z");
    let mame = site.source("mame", "/releases/latest");
    let dir = tempfile::tempdir().unwrap();

    let refused = download(&mame, &systems(&["snes"]), dir.path(), 1, &());
    assert!(matches!(refused, Err(Error::Refused(_))));
    assert!(site.asked().is_empty());

    let prepared = download(&mame, &systems(&["snes", "arcade"]), dir.path(), 1, &()).unwrap();
    assert_eq!(prepared.consoles[0].games, 1);
    let requests: Vec<String> = std::mem::take(&mut *site.requests.lock().unwrap())
        .iter()
        .map(|request| request.to_ascii_lowercase())
        .collect();
    assert!(requests[0].contains("accept: application/vnd.github+json"), "{}", requests[0]);
    assert!(
        requests[1].starts_with("get /assets/7 ")
            && requests[1].contains("application/octet-stream")
    );

    keep(prepared, dir.path());
    // The release says whether the list changed, without fetching it.
    assert_eq!(check(&mame, &systems(&["arcade"]), dir.path(), 2).unwrap(), Some(false));
    assert_eq!(site.asked(), ["GET /releases/latest HTTP/1.1"]);
}

#[test]
fn a_hostile_list_is_refused_as_a_file_would_be_and_leaves_nothing() {
    let mut entities = String::from("<!ENTITY lol0 \"lol\">");
    for level in 1..10 {
        let refs = format!("&lol{};", level - 1).repeat(10);
        entities += &format!("<!ENTITY lol{level} \"{refs}\">");
    }
    let bomb = format!(
        "<?xml version=\"1.0\"?><!DOCTYPE datafile [{entities}]>\
         <datafile><header><name>FinalBurn Neo</name></header>\
         <game name=\"&lol9;\"><rom name=\"a\" size=\"1\" crc=\"00000001\"/></game></datafile>"
    );
    let site = Site::start();
    site.put("/fbneo.dat", bomb.as_bytes(), "a");
    let fbneo = site.source("fbneo", "/fbneo.dat");
    let dir = tempfile::tempdir().unwrap();
    let error = download(&fbneo, &systems(&["arcade"]), dir.path(), 1, &()).unwrap_err();
    assert!(error.to_string().contains("entities"), "{error}");
    assert!(files(dir.path()).unwrap().is_empty());
    assert!(!dir.path().join("downloads").read_dir().unwrap().any(|_| true));
}

#[test]
fn libretro_lists_come_only_from_its_own_folders_for_the_consoles_in_the_vault() {
    let libretro = source("libretro").unwrap();
    let urls: Vec<String> =
        per_console(libretro, &systems(&["snes", "arcade"])).into_iter().map(|r| r.url).collect();
    let base = "https://raw.githubusercontent.com/libretro/libretro-database/master/metadat";
    let snes = "Nintendo%20-%20Super%20Nintendo%20Entertainment%20System.dat";
    let expected: Vec<String> =
        LIBRETRO_FOLDERS.iter().map(|folder| format!("{base}/{folder}/{snes}")).collect();
    assert_eq!(urls, expected);
    assert!(is_offered(libretro, &systems(&["snes"])));
    // It has nothing of its own for arcade sets.
    assert!(!is_offered(libretro, &systems(&["arcade"])));
    let shared = per_console(libretro, &systems(&["snes", "snes"]));
    assert_eq!(shared.len(), LIBRETRO_FOLDERS.len(), "a shared list is fetched once");
}

#[test]
fn libretro_lists_bring_their_games_and_details_once_downloaded() {
    let site = Site::start();
    let snes = "Nintendo%20-%20Super%20Nintendo%20Entertainment%20System.dat";
    for (folder, detail) in [("genre", "genre \"Platform\""), ("maxusers", "users 2")] {
        let text = format!(
            "clrmamepro (\n\tname \"Nintendo - Super Nintendo Entertainment System\"\n)\n\
             game (\n\tcomment \"Orbit Kite (USA)\"\n\t{detail}\n\trom ( crc 0000000A )\n)\n"
        );
        site.put(&format!("/metadat/{folder}/{snes}"), text.as_bytes(), folder);
    }
    let libretro = site.source("libretro", "/metadat/{}");
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("databases");
    // The other folders have no list for this console, which is no error.
    let prepared = download(&libretro, &systems(&["snes"]), &folder, 1, &()).unwrap();
    assert_eq!(prepared.consoles[0].system.as_deref(), Some("snes"));
    assert_eq!((prepared.consoles[0].lists, prepared.consoles[0].games), (2, 1));
    keep(prepared, &folder);
    let reference = Reference::open(&files(&folder).unwrap()[0]).unwrap();
    let details = reference.details("snes", &["Orbit Kite (USA)"]).unwrap();
    let found: Vec<(&str, &str, &str)> =
        details.iter().map(|d| (d.database.as_str(), d.key.as_str(), d.value.as_str())).collect();
    assert_eq!(
        found,
        [("libretro-database", "genre", "Platform"), ("libretro-database", "users", "2")]
    );
}

#[test]
fn a_redirect_is_followed_only_to_an_https_site_that_allows_apps() {
    let site = Site::start();
    site.put(
        "/fbneo.dat",
        logiqx("FinalBurn Neo - Arcade Games", &[("orbitk", 3)]).as_bytes(),
        "a",
    );
    site.answer("/moved", 302, "Location: /fbneo.dat\r\n");
    let arcade = systems(&["arcade"]);
    let dir = tempfile::tempdir().unwrap();
    let prepared = download(&site.source("fbneo", "/moved"), &arcade, dir.path(), 1, &()).unwrap();
    assert_eq!(prepared.consoles[0].games, 1);
    assert_eq!(site.asked(), ["GET /moved HTTP/1.1", "GET /fbneo.dat HTTP/1.1"]);

    // Refused before any request goes there.
    for to in [
        "https://github.com/mamedev/mame/releases/download/mame0289/mame0289lx.zip",
        "https://WWW.TosecDev.org./downloads",
        "http://lists.example/fbneo.dat",
    ] {
        site.answer("/moved", 302, &format!("Location: {to}\r\n"));
        let error = download(&site.source("fbneo", "/moved"), &arcade, dir.path(), 1, &());
        let error = error.unwrap_err().to_string();
        assert!(error.contains("doesn't let apps") || error.contains("not an HTTPS"), "{error}");
        assert_eq!(site.asked(), ["GET /moved HTTP/1.1"]);
    }
    site.answer("/moved", 302, "Location: //github.com/mamedev/mame/releases/download/x.zip\r\n");
    let error = download(&site.source("fbneo", "/moved"), &arcade, dir.path(), 1, &());
    assert!(error.unwrap_err().to_string().contains("doesn't let apps"));
    assert_eq!(site.asked(), ["GET /moved HTTP/1.1"]);
    site.answer("/loop", 302, "Location: /loop\r\n");
    assert!(download(&site.source("fbneo", "/loop"), &arcade, dir.path(), 1, &()).is_err());
    assert_eq!(site.asked().len(), MAX_HOPS + 1);
}

#[test]
fn a_release_asset_on_a_blocked_site_is_refused() {
    let site = Site::start();
    let release = r#"{"assets":[{"id":7,"name":"mame0289lx.zip",
        "url":"https://github.com/mamedev/mame/releases/download/mame0289/mame0289lx.zip"}]}"#;
    site.put("/releases/latest", release.as_bytes(), "r");
    let dir = tempfile::tempdir().unwrap();
    let mame = site.source("mame", "/releases/latest");
    let error = download(&mame, &systems(&["arcade"]), dir.path(), 1, &()).unwrap_err();
    assert!(error.to_string().contains("doesn't let apps"), "{error}");
    assert_eq!(site.asked(), ["GET /releases/latest HTTP/1.1"]);
}

#[test]
fn each_vault_is_asked_only_about_the_lists_it_added() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 1)]), "a");
    site.put("/datfile/PS2", &redump("Sony - PlayStation 2", &[("Orbit Racer 2", 2)]), "b");
    let lists = site.source("redump", "/datfile/{}");
    // The added databases serve every vault on this computer.
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (systems(&["psx"]), systems(&["ps2"]));
    keep(download(&lists, &one, dir.path(), 1, &()).unwrap(), dir.path());
    keep(download(&lists, &two, dir.path(), 1, &()).unwrap(), dir.path());
    site.asked();

    assert_eq!(check(&lists, &one, dir.path(), 2).unwrap(), Some(false));
    assert_eq!(site.asked(), ["HEAD /datfile/PSX HTTP/1.1"]);
    assert_eq!(check(&lists, &two, dir.path(), 2).unwrap(), Some(false));
    assert_eq!(site.asked(), ["HEAD /datfile/PS2 HTTP/1.1"]);
    // A console whose list was never added is not asked about.
    let three = systems(&["psx", "ps2", "saturn"]);
    assert_eq!(check(&lists, &three, dir.path(), 3).unwrap(), Some(false));
    let mut asked = site.asked();
    asked.sort();
    assert_eq!(asked, ["HEAD /datfile/PS2 HTTP/1.1", "HEAD /datfile/PSX HTTP/1.1"]);
    assert_eq!(check(&lists, &systems(&["saturn"]), dir.path(), 4).unwrap(), None);
    assert!(site.asked().is_empty());

    site.put("/datfile/PS2", &redump("Sony - PlayStation 2", &[("Orbit Racer 2", 3)]), "c");
    assert_eq!(check(&lists, &two, dir.path(), 5).unwrap(), Some(true));
    assert_eq!(check(&lists, &one, dir.path(), 5).unwrap(), Some(false));
}

#[test]
fn a_check_that_fails_keeps_a_known_update() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 1)]), "a");
    let lists = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let vault = systems(&["psx"]);
    keep(download(&lists, &vault, dir.path(), 1, &()).unwrap(), dir.path());
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 2)]), "b");
    assert_eq!(check(&lists, &vault, dir.path(), 2).unwrap(), Some(true));
    // The site fails on the next day.
    site.refuse("/datfile/PSX", 500);
    assert!(check(&lists, &vault, dir.path(), 3).is_err());
    assert_eq!(check(&lists, &vault, dir.path(), 3).unwrap(), Some(true));
}

#[test]
fn a_file_announced_far_larger_than_any_list_is_refused_before_it_is_read() {
    let site = Site::start();
    site.answer("/fbneo.dat", 200, &format!("Content-Length: {}\r\n", MAX_DOWNLOAD + 1));
    let dir = tempfile::tempdir().unwrap();
    let fbneo = site.source("fbneo", "/fbneo.dat");
    let error = download(&fbneo, &systems(&["arcade"]), dir.path(), 1, &()).unwrap_err();
    assert!(error.to_string().contains("larger than any list"), "{error}");
    assert!(!dir.path().join("downloads").read_dir().unwrap().any(|_| true));
}

#[test]
fn a_name_from_a_site_never_becomes_a_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("download.part");
    fs::write(&file, b"PK\x03\x04").unwrap();
    for name in ["C:x lx.zip", "../../evil", "a/b\\c.dat", ""] {
        let named = named(name, &file).unwrap();
        assert!(!named.contains(['/', '\\', ':']) && !named.starts_with('.'), "{named}");
        assert!(named.ends_with(".zip"), "{named}");
    }
}

#[test]
fn checks_at_the_same_time_ask_about_a_list_once_a_day() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 1)]), "a");
    let lists = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let vault = systems(&["psx"]);
    keep(download(&lists, &vault, dir.path(), 1, &()).unwrap(), dir.path());
    site.asked();
    thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| assert_eq!(check(&lists, &vault, dir.path(), 2).unwrap(), Some(false)));
        }
    });
    assert_eq!(site.asked(), ["HEAD /datfile/PSX HTTP/1.1"]);
    assert_eq!(check(&lists, &vault, dir.path(), 2).unwrap(), Some(false));
    assert!(site.asked().is_empty());
}

#[test]
fn settings_know_what_the_last_check_said_without_asking_and_which_source_a_database_is_from() {
    let site = Site::start();
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 1)]), "a");
    let lists = site.source("redump", "/datfile/{}");
    let dir = tempfile::tempdir().unwrap();
    let vault = systems(&["psx"]);
    assert_eq!(known(&lists, &vault, dir.path()), None);
    keep(download(&lists, &vault, dir.path(), 1, &()).unwrap(), dir.path());
    site.asked();
    assert_eq!(known(&lists, &vault, dir.path()), Some(false));
    site.put("/datfile/PSX", &redump("Sony - PlayStation", &[("Orbit Racer", 2)]), "b");
    assert_eq!(known(&lists, &vault, dir.path()), Some(false), "until somebody checks");
    assert!(site.asked().is_empty());
    assert_eq!(check(&lists, &vault, dir.path(), 2).unwrap(), Some(true));
    assert_eq!(known(&lists, &vault, dir.path()), Some(true));
    assert_eq!(known(&lists, &systems(&["saturn"]), dir.path()), None);

    let file = &database_files::files(dir.path()).unwrap()[0];
    let about = database_files::about(file).unwrap();
    assert_eq!(of_database(&about.name, &about.notice).map(|source| source.id), Some("redump"));
    // A file of the person's with the same name is no download.
    assert!(of_database("Redump", "Added by you from Redump").is_none());
    assert!(of_database("nplayers.ini", "Added from nplayers.ini on this computer").is_none());
    // Downloads of earlier versions, whose credit was worded otherwise, are still downloads.
    let mame = "MAME -listxml from the MAME team's GitHub release. Downloaded from api.github.com, \
                kept on this computer only.";
    assert_eq!(of_database("MAME arcade list", mame).map(|source| source.id), Some("mame"));
    let fbneo = "FinalBurn Neo (github.com/finalburnneo/FBNeo), under its non-commercial licence. \
                 Downloaded from libretro's copy, kept on this computer only.";
    let found = of_database("FinalBurn Neo arcade list", fbneo);
    assert_eq!(found.map(|source| source.id), Some("fbneo"));
}
