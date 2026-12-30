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
                if page.status != 200 {
                    let _ = stream.write_all(
                        format!(
                            "HTTP/1.1 {} Wait\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            page.status
                        )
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
        let page = Page { body: body.to_vec(), etag: format!("\"{etag}\""), status: 200 };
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

    add(prepared, &folder, &BTreeMap::new()).unwrap();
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
    download(&fbneo, &systems(&["arcade"]), dir.path(), 1, &()).unwrap();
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
    download(&redump, &vault, dir.path(), 10, &()).unwrap();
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
    download(&redump, &vault, dir.path(), 1, &()).unwrap();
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
    assert!(!is_offered(libretro, &systems(&["arcade"])));
    let shared = per_console(libretro, &systems(&["snes", "snes"]));
    assert_eq!(shared.len(), LIBRETRO_FOLDERS.len(), "a shared list is fetched once");
}
