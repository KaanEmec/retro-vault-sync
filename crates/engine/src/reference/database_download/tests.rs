use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;

/// A server on this computer that serves one file and records what it was asked.
struct Server {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

/// `cut` ends the first answer after that many bytes.
fn serve(content: Vec<u8>, cut: Option<usize>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/games.gz", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    // The thread ends with the test process.
    thread::spawn(move || {
        for (number, stream) in listener.incoming().enumerate() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            while reader.read_line(&mut request).unwrap() > 2 {}
            let from: usize = request
                .to_ascii_lowercase()
                .split_once("range: bytes=")
                .map_or(0, |(_, rest)| rest.split('-').next().unwrap().parse().unwrap());
            log.lock().unwrap().push(request);
            let body = &content[from..];
            let status = if from > 0 {
                format!(
                    "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
                    content.len() - 1,
                    content.len()
                )
            } else {
                "200 OK".into()
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let send = cut.filter(|_| number == 0).map_or(body.len(), |n| n.min(body.len()));
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body[..send]);
        }
    });
    Server { url, requests }
}

/// A real database, compressed as it is published, and its manifest.
fn published(folder: &Path, url: &str) -> (Vec<u8>, Manifest) {
    let database = super::super::tests::database(folder);
    let compressed = folder.join("games.gz");
    gamedb::compress(&database, &compressed).unwrap();
    let bytes = fs::read(&compressed).unwrap();
    let manifest = Manifest {
        version: "1".into(),
        url: url.into(),
        sha256: gamedb::sha256(&compressed).unwrap(),
        size: bytes.len() as u64,
    };
    (bytes, manifest)
}

fn files_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> =
        entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

fn setup(cut: Option<usize>, damage: bool) -> (tempfile::TempDir, Server, Manifest, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let (mut bytes, mut manifest) = published(folder.path(), "");
    if damage {
        bytes[20] ^= 0xff;
    }
    let server = serve(bytes, cut);
    manifest.url = server.url.clone();
    let database = folder.path().join("app").join("games.sqlite");
    (folder, server, manifest, database)
}

#[test]
fn a_download_installs_the_database_and_sends_nothing_about_games() {
    let (_folder, server, manifest, database) = setup(None, false);
    download(&manifest, &database, &()).unwrap();
    assert!(Reference::open(&database).unwrap().is_available());
    assert_eq!(files_in(database.parent().unwrap()), ["games.sqlite"]);
    let requests = server.requests.lock().unwrap();
    let lines: Vec<String> = requests[0].lines().map(str::to_ascii_lowercase).collect();
    assert_eq!(lines[0], "get /games.gz http/1.1");
    let allowed = ["host:", "user-agent: retrovaultsync", "accept: */*"];
    for line in lines[1..].iter().filter(|l| !l.is_empty()) {
        assert!(allowed.iter().any(|a| line.starts_with(a)), "{line}");
    }
}

#[test]
fn a_download_that_stops_halfway_continues() {
    let (_folder, server, manifest, database) = setup(Some(100), false);
    assert!(download(&manifest, &database, &()).is_err());
    assert!(!database.exists());
    download(&manifest, &database, &()).unwrap();
    assert!(Reference::open(&database).unwrap().is_available());
    assert!(server.requests.lock().unwrap()[1].to_ascii_lowercase().contains("range: bytes=100-"));
}

#[test]
fn a_download_with_a_wrong_checksum_is_thrown_away_and_the_old_database_stays() {
    let (_folder, _server, manifest, database) = setup(None, true);
    fs::create_dir_all(database.parent().unwrap()).unwrap();
    fs::write(&database, b"the old one").unwrap();
    assert!(download(&manifest, &database, &()).is_err());
    assert_eq!(fs::read(&database).unwrap(), b"the old one");
    assert_eq!(files_in(database.parent().unwrap()), ["games.sqlite"]);
}

#[test]
fn a_cancelled_download_leaves_no_database() {
    struct Stop;
    impl Progress for Stop {
        fn cancelled(&self) -> bool {
            true
        }
    }
    let (_folder, _server, manifest, database) = setup(None, false);
    assert!(matches!(download(&manifest, &database, &Stop), Err(Error::Cancelled)));
    assert!(!database.exists());
}

#[test]
fn a_chosen_file_is_installed_only_when_it_is_a_database_and_can_be_removed() {
    let folder = tempfile::tempdir().unwrap();
    let plain = super::super::tests::database(folder.path());
    let database = folder.path().join("app").join("games.sqlite");
    install(&plain, &database).unwrap();
    let other = folder.path().join("other.txt");
    fs::write(&other, b"hello").unwrap();
    assert!(install(&other, &database).is_err());
    assert!(Reference::open(&database).unwrap().is_available(), "the old one stays");
    fs::write(part_of(&database, &"a".repeat(64)), b"rest").unwrap();
    remove(&database).unwrap();
    remove(&database).unwrap();
    assert!(files_in(database.parent().unwrap()).is_empty());
}

#[test]
fn the_download_is_off_while_no_address_is_set_and_reads_a_manifest_when_it_is() {
    assert!(offer().unwrap().is_none());
    let text = format!(
        r#"{{"version":"2","url":"https://example.invalid/a","sha256":"{}","size":3}}"#,
        "0".repeat(64)
    );
    let server = serve(text.into_bytes(), None);
    assert_eq!(manifest_at(&server.url).unwrap().unwrap().version, "2");
    assert!(manifest_at("http://example.invalid/m.json").is_err());
}
