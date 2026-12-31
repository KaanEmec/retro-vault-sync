//! The `vault` protocol: `small-<file id>` is a thumbnail and `full-<file id>` the original of a
//! picture or video. It serves only media that the catalog knows. `source-<scan id>-<picture>`
//! is a picture of the source being imported, read where it lies: only one that the scan
//! found. `found-<question id>` is a picture found online that waits in the cache for an answer.

use crate::review;
use crate::state::{App, lock};
use engine::catalog::files::{FileKind, StoredFile};
use engine::media;
use engine::vault::Vault;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

/// A video is sent in pieces of this size, as the player asks for them.
const PIECE: u64 = 4 << 20;
/// Large pictures take a lot of memory while they are made small, so only a few at once.
static AT_ONCE: [Mutex<()>; 4] = [const { Mutex::new(()) }; 4];

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub status: u16,
    pub content_type: &'static str,
    /// `bytes 0-99/500` for a part of the file.
    pub range: Option<String>,
    pub bytes: Vec<u8>,
}

/// `path` is that of the address and `range` the header of the same name.
pub fn answer(app: &App, path: &str, range: Option<&str>) -> Answer {
    let missing = || Answer { status: 404, ..Answer::default() };
    let path = path.trim_start_matches('/');
    if let Some((scan, picture)) =
        path.strip_prefix("source-").and_then(|rest| rest.rsplit_once('-'))
    {
        let found =
            picture.parse().ok().and_then(|picture| review::source_picture(app, scan, picture));
        return found.and_then(|path| serve(&path, range)).unwrap_or_else(missing);
    }
    // A picture found online that waits for the person's answer.
    if let Some(question) = path.strip_prefix("found-").and_then(|id| id.parse().ok()) {
        let found = crate::find::waiting_picture(app, question);
        return found.and_then(|path| serve(&path, range)).unwrap_or_else(missing);
    }
    let Some((size, id)) = path.split_once('-') else { return missing() };
    let Ok(id) = id.parse::<i64>() else { return missing() };
    let found = app.read(|vault| Ok((vault.handle()?, vault.catalog.files(&[id])?.pop())));
    let Ok((vault, Some(file))) = found else { return missing() };
    if file.kind != FileKind::Media {
        return missing();
    }
    let served = match size {
        "small" => small(&vault, &file, id),
        "full" => vault.resolve(&file.path).ok().and_then(|path| serve(&path, range)),
        _ => None,
    };
    served.unwrap_or_else(missing)
}

fn small(vault: &Vault, file: &StoredFile, id: i64) -> Option<Answer> {
    let _turn = lock(&AT_ONCE[id.unsigned_abs() as usize % AT_ONCE.len()]);
    serve(&media::small(vault, file).ok()?, None)
}

fn serve(path: &Path, range: Option<&str>) -> Option<Answer> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let mut head = Vec::new();
    file.by_ref().take(16).read_to_end(&mut head).ok()?;
    let content_type = content_type(&head)?;
    // A whole video would fill the memory, so without a range its first piece has to do.
    let range =
        range.or((content_type.starts_with("video/") && length > PIECE).then_some("bytes=0-"));
    let Some(range) = range else {
        let mut bytes = head;
        file.read_to_end(&mut bytes).ok()?;
        return Some(Answer { status: 200, content_type, range: None, bytes });
    };
    let Some((start, end)) = piece(range, length) else {
        let range = Some(format!("bytes */{length}"));
        return Some(Answer { status: 416, content_type, range, bytes: Vec::new() });
    };
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(end - start + 1).read_to_end(&mut bytes).ok()?;
    let range = Some(format!("bytes {start}-{end}/{length}"));
    Some(Answer { status: 206, content_type, range, bytes })
}

/// First and last byte to send for `bytes=100-`, `bytes=0-1` or `bytes=-500`.
fn piece(range: &str, length: u64) -> Option<(u64, u64)> {
    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (start, end) = match (start, end) {
        ("", tail) => (length.saturating_sub(tail.parse().ok()?), last),
        (start, "") => (start.parse().ok()?, last),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(last)),
    };
    (start <= end).then(|| (start, end.min(start + PIECE - 1)))
}

/// By content, so that nothing else is ever shown as a page. `None` for other files.
fn content_type(head: &[u8]) -> Option<&'static str> {
    Some(match head {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'B', b'M', ..] => "image/bmp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' ', ..] => "video/x-msvideo",
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "video/mp4",
        // Matroska and WebM share their beginning, and players look inside.
        [0x1a, 0x45, 0xdf, 0xa3, ..] => "video/webm",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_gets_the_piece_it_asks_for() {
        assert_eq!(piece("bytes=0-1", 100), Some((0, 1)));
        assert_eq!(piece("bytes=90-", 100), Some((90, 99)));
        assert_eq!(piece("bytes=-10", 100), Some((90, 99)));
        assert_eq!(piece("bytes=0-", PIECE * 3), Some((0, PIECE - 1)));
        for bad in ["bytes=100-", "bytes=5-2", "bytes=a-b", "items=0-1", "bytes=0-1,4-5"] {
            assert_eq!(piece(bad, 100), None, "{bad}");
        }
        assert_eq!(piece("bytes=0-", 0), None);
    }

    #[test]
    fn a_page_or_a_script_is_never_served() {
        assert_eq!(content_type(b"<!doctype html>"), None);
        assert_eq!(content_type(b"<svg xmlns="), None);
        assert_eq!(content_type(b""), None);
    }
}
