use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;

use super::*;

/// A server on this computer that gives one answer.
fn answer(status: &str, body: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/repos/owner/app/releases/latest", listener.local_addr().unwrap());
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 2 {
            line.clear();
        }
        stream.write_all(reply.as_bytes()).unwrap();
    });
    url
}

#[test]
fn the_newest_release_is_read_from_its_tag() {
    let body = r#"{"tag_name":"v1.2.0","html_url":"https://example.org","draft":false}"#;
    let url = answer("200 OK", body);
    assert_eq!(latest_at(&url).unwrap().as_deref(), Some("1.2.0"));
}

#[test]
fn no_release_yet_is_no_error() {
    let url = answer("404 Not Found", r#"{"message":"Not Found"}"#);
    assert_eq!(latest_at(&url).unwrap(), None);
}

#[test]
fn another_answer_or_no_server_is_an_error() {
    let url = answer("403 Forbidden", r#"{"message":"rate limit"}"#);
    assert!(latest_at(&url).unwrap_err().to_string().contains("403"));
    let url = answer("200 OK", "<html>");
    assert!(latest_at(&url).is_err());
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    assert!(latest_at(&format!("http://{closed}/")).is_err());
}

#[test]
fn only_https_leaves_this_computer() {
    assert!(latest_at("http://api.github.com/repos/owner/app/releases/latest").is_err());
}

#[test]
fn versions_compare_by_their_numbers() {
    assert!(is_newer("1.0.1", "1.0.0"));
    assert!(is_newer("v1.10.0", "1.9.2"));
    assert!(is_newer("2", "1.99.99"));
    assert!(is_newer("1.0.0", "1.0.0-rc.1"));
    assert!(!is_newer("1.0.0", "1.0.0"));
    assert!(!is_newer("v1.0", "1.0.0"));
    assert!(!is_newer("1.0.0-rc.2", "1.0.0"));
    assert!(!is_newer("0.9.0", "1.0.0"));
    assert!(!is_newer("1.0.0+build.5", "1.0.0"));
    assert!(is_newer("nightly", "1.0.0"));
}

#[test]
fn without_a_repository_nothing_is_asked() {
    if REPOSITORY.is_empty() {
        assert!(matches!(latest(), Err(Error::Refused(_))));
        assert!(matches!(release_page(), Err(Error::Refused(_))));
    } else {
        assert!(release_page().unwrap().starts_with("https://github.com/"));
    }
}
