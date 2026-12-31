//! RetroArch playlists (`.lpl`) and the tab-separated lists of Ludo.
//!
//! A playlist holds a path, a label and a core for each game, and nothing else that the
//! vault knows. Lakka uses the same files as RetroArch.

use crate::model::{ExportGame, Field};
use crate::paths::file_stem;
use crate::rules::Target;
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Read;

#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum PlaylistError {
    #[error("the playlist isn't UTF-8 text")]
    Encoding,
    #[error("the playlist is compressed")]
    Compressed,
    #[error("the playlist is compressed in a newer way (version {0})")]
    NewerCompression(u8),
    #[error("the compressed playlist is damaged")]
    Damaged,
    #[error("the playlist isn't valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("this isn't a playlist")]
    NotAPlaylist,
}

/// Reads a playlist as JSON. One in the old format with six lines per game is converted.
pub fn read(bytes: &[u8]) -> Result<Map<String, Value>, PlaylistError> {
    if bytes.starts_with(b"#RZIPv") {
        return Err(PlaylistError::Compressed);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| PlaylistError::Encoding)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if !text.trim_start().starts_with('{') {
        return read_old_format(text);
    }
    let playlist: Map<String, Value> = serde_json::from_str(text)?;
    match playlist.get("items") {
        Some(Value::Array(_)) => Ok(playlist),
        _ => Err(PlaylistError::NotAPlaylist),
    }
}

/// Largest playlist that is unpacked. Real ones have a few megabytes.
const MAX_UNPACKED: u64 = 256 << 20;

/// A playlist that RetroArch compressed when `playlist_compression` is on, unpacked. Other
/// bytes come back as they are.
///
/// The file starts with `#RZIPv`, the version 1 and `#`, then the chunk size as 4 and the
/// unpacked size as 8 little-endian bytes. Each chunk follows as its packed size in 4 bytes and
/// zlib data ([rzip_stream.c](https://github.com/libretro/RetroArch/blob/v1.22.2/libretro-common/streams/rzip_stream.c),
/// `rzipstream_read_file_header` and `rzipstream_read_chunk`). Unreleased versions also write
/// version 2, with zstd.
pub fn unpack(bytes: &[u8]) -> Result<Cow<'_, [u8]>, PlaylistError> {
    let Some(rest) = bytes.strip_prefix(b"#RZIPv") else { return Ok(Cow::Borrowed(bytes)) };
    let number = |at: usize, len: usize| -> Result<u64, PlaylistError> {
        let field = rest.get(at..at + len).ok_or(PlaylistError::Damaged)?;
        Ok(field.iter().rev().fold(0, |value, byte| value << 8 | u64::from(*byte)))
    };
    match rest.get(..2) {
        Some([1, b'#']) => {}
        Some([version, b'#']) => return Err(PlaylistError::NewerCompression(*version)),
        _ => return Err(PlaylistError::Damaged),
    }
    let (chunk, size) = (number(2, 4)?, number(6, 8)?);
    if chunk == 0 || size == 0 || size > MAX_UNPACKED {
        return Err(PlaylistError::Damaged);
    }
    let mut unpacked = Vec::with_capacity(size as usize);
    let mut at = 14;
    while at < rest.len() {
        let packed = number(at, 4)? as usize;
        let data = rest.get(at + 4..at + 4 + packed).ok_or(PlaylistError::Damaged)?;
        let before = unpacked.len();
        // The header can claim a chunk of 4 GB. One byte too many is enough to see that.
        let most = chunk.min(size - before as u64 + 1);
        let mut chunk_data = flate2::read::ZlibDecoder::new(data).take(most);
        chunk_data.read_to_end(&mut unpacked).map_err(|_| PlaylistError::Damaged)?;
        if packed == 0 || unpacked.len() == before || unpacked.len() as u64 > size {
            return Err(PlaylistError::Damaged);
        }
        at += 4 + packed;
    }
    match unpacked.len() as u64 == size {
        true => Ok(Cow::Owned(unpacked)),
        false => Err(PlaylistError::Damaged),
    }
}

/// Six lines per game, then up to five lines such as `sort_mode = "0"`.
fn read_old_format(text: &str) -> Result<Map<String, Value>, PlaylistError> {
    let lines: Vec<&str> = text.lines().collect();
    let (games, rest) = lines.as_chunks::<6>();
    let mut playlist = empty_playlist();
    for line in rest.iter().filter(|line| !line.is_empty()) {
        let (key, value) = line
            .strip_suffix('"')
            .and_then(|line| line.split_once(" = \""))
            .ok_or(PlaylistError::NotAPlaylist)?;
        if let ("thumbnail_mode", Some((right, left))) = (key, value.split_once('|')) {
            playlist.insert("right_thumbnail_mode".into(), mode(right)?);
            playlist.insert("left_thumbnail_mode".into(), mode(left)?);
        } else {
            let value = if key.ends_with("_mode") { mode(value)? } else { json!(value) };
            playlist.insert(key.into(), value);
        }
    }
    let mut items = Vec::new();
    for game in games {
        // Any text has lines. Only a playlist has a checksum such as `00000000|crc` here.
        if !(game[4].is_empty() || game[4] == "DETECT" || game[4].contains('|')) {
            return Err(PlaylistError::NotAPlaylist);
        }
        let keys = ["path", "label", "core_path", "core_name", "crc32", "db_name"];
        items.push(keys.iter().zip(game).map(|(k, v)| (k.to_string(), json!(v))).collect());
    }
    playlist.insert("items".into(), Value::Array(items));
    Ok(playlist)
}

fn mode(text: &str) -> Result<Value, PlaylistError> {
    text.parse::<u32>().map(|number| json!(number)).map_err(|_| PlaylistError::NotAPlaylist)
}

fn empty_playlist() -> Map<String, Value> {
    let mut playlist = Map::new();
    for (key, value) in [
        ("version", json!("1.5")),
        ("default_core_path", json!("")),
        ("default_core_name", json!("")),
        ("label_display_mode", json!(0)),
        ("right_thumbnail_mode", json!(0)),
        ("left_thumbnail_mode", json!(0)),
        ("thumbnail_match_mode", json!(0)),
        ("sort_mode", json!(0)),
        ("items", json!([])),
    ] {
        playlist.insert(key.into(), value);
    }
    playlist
}

struct Game<'a> {
    path: String,
    title: Option<&'a str>,
    /// File name without its type, shown when there is no title.
    stem: &'a str,
}

/// The playlist of one system with these games in it.
///
/// `root` is the export root as the device names it, such as `/storage/1A2B-3C4D` or `D:\`,
/// `folder` the system folder and `name` the system's name in the libretro database, which is
/// also the name of the playlist and of its thumbnail folder.
///
/// Games that only the playlist has, their cores and every unknown key stay. When nothing
/// changes, the result is `existing`, byte for byte.
pub fn render(
    target: &Target,
    root: &str,
    folder: &str,
    name: &str,
    games: &[&ExportGame],
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, PlaylistError> {
    let existing = existing.filter(|bytes| !bytes.trim_ascii().is_empty());
    let mut seen = HashSet::new();
    let games: Vec<Game> = games
        .iter()
        .map(|game| Game {
            path: device_path(target, root, folder, &game.entry),
            title: game.fields.get(&Field::Title).map(String::as_str).filter(|t| !t.is_empty()),
            stem: file_stem(&game.entry),
        })
        .filter(|game| seen.insert(game.path.clone()))
        .collect();
    if target.product == "ludo" {
        return render_ludo(&games, existing);
    }

    let before = existing.map(read).transpose()?;
    let mut playlist = before.clone().unwrap_or_else(empty_playlist);
    if let Some(Value::Array(items)) = playlist.get_mut("items") {
        let known: HashMap<String, usize> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| Some((same_path(item.get("path")?.as_str()?), index)))
            .collect();
        let database = format!("{name}.lpl");
        for game in &games {
            match known.get(&same_path(&game.path)) {
                Some(index) => {
                    // The core and the checksum there are better than what we could write.
                    if let Some(title) = game.title {
                        items[*index]["label"] = json!(title);
                    }
                    items[*index]["db_name"] = json!(database);
                }
                // The same values as RetroArch's own scan. The person picks a core once,
                // because its file name differs between devices.
                None => items.push(json!({
                    "path": game.path,
                    "label": game.title.unwrap_or(game.stem),
                    "core_path": "DETECT",
                    "core_name": "DETECT",
                    "crc32": "00000000|crc",
                    "db_name": database,
                })),
            }
        }
    }
    match existing {
        Some(existing) if before.as_ref() == Some(&playlist) => Ok(existing.to_vec()),
        _ => Ok(serde_json::to_string_pretty(&playlist)?.into_bytes()),
    }
}

/// A playlist of the person's own, with games of any console in its order. Each game has the
/// name of its console in the libretro database beside it, which picks its pictures.
pub fn render_list(target: &Target, root: &str, games: &[(&ExportGame, String)]) -> Vec<u8> {
    let mut playlist = empty_playlist();
    // Without this RetroArch shows the games by title.
    playlist.insert("sort_mode".into(), json!(SORT_AS_LISTED));
    let items = games.iter().map(|(game, database)| {
        json!({
            "path": device_path(target, root, &game.folder, &game.entry),
            "label": game.fields.get(&Field::Title).filter(|t| !t.is_empty())
                .map_or_else(|| file_stem(&game.entry), String::as_str),
            "core_path": "DETECT",
            "core_name": "DETECT",
            "crc32": "00000000|crc",
            "db_name": format!("{database}.lpl"),
        })
    });
    playlist.insert("items".into(), Value::Array(items.collect()));
    serde_json::to_string_pretty(&playlist).unwrap_or_default().into_bytes()
}

/// `sort_mode` that keeps the order of the file.
const SORT_AS_LISTED: u32 = 2;

/// Ludo's lists have a path, a name and a CRC32 per line and no header.
fn render_ludo(games: &[Game], existing: Option<&[u8]>) -> Result<Vec<u8>, PlaylistError> {
    let text = std::str::from_utf8(existing.unwrap_or_default());
    let text = text.map_err(|_| PlaylistError::Encoding)?;
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut known = HashMap::new();
    for (index, line) in lines.iter().enumerate().filter(|(_, line)| !line.is_empty()) {
        let (path, _) = line.split_once('\t').ok_or(PlaylistError::NotAPlaylist)?;
        known.insert(path.to_string(), index);
    }
    for game in games {
        let (path, name) = (tab_field(&game.path), tab_field(game.title.unwrap_or(game.stem)));
        match known.get(&path) {
            Some(index) if game.title.is_some() => {
                let crc = lines[*index].rsplit('\t').next().unwrap_or("0");
                lines[*index] = format!("{path}\t{name}\t{crc}");
            }
            Some(_) => {}
            None => lines.push(format!("{path}\t{name}\t0")),
        }
    }
    Ok(lines.iter().map(|line| format!("{line}\n")).collect::<String>().into_bytes())
}

/// A playlist, and the lines that can't be read.
type WithSkipped = (Map<String, Value>, Vec<String>);

/// A list of Ludo as a RetroArch playlist called `name`, with a path, a name and a CRC32 in hex
/// per line (`playlists.go`).
pub fn read_ludo(bytes: &[u8], name: &str) -> Result<WithSkipped, PlaylistError> {
    let database = format!("{name}.lpl");
    read_lines(bytes, '\t', |fields| {
        let crc = fields.get(2).map_or("", |crc| crc.trim());
        let [path, name, ..] = fields else { return None };
        Some(
            json!({"path": path, "label": name, "crc32": format!("{crc:0>8}"), "db_name": database}),
        )
    })
}

/// Ludo's history has a path, a name, the system and the core per line (`history.go`).
pub fn read_ludo_history(bytes: &[u8]) -> Result<WithSkipped, PlaylistError> {
    read_lines(bytes, ',', |fields| {
        let [path, name, system, core] = fields else { return None };
        Some(json!({"path": path, "label": name, "db_name": system, "core_path": core}))
    })
}

fn read_lines(
    bytes: &[u8],
    separator: char,
    item: impl Fn(&[String]) -> Option<Value>,
) -> Result<WithSkipped, PlaylistError> {
    let text = std::str::from_utf8(bytes).map_err(|_| PlaylistError::Encoding)?;
    let (mut items, mut skipped) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        match item(&csv_fields(line, separator)) {
            Some(item) => items.push(item),
            None => skipped.push(line.to_string()),
        }
    }
    // Another kind of file has no line that fits.
    if items.is_empty() && !skipped.is_empty() {
        return Err(PlaylistError::NotAPlaylist);
    }
    let mut playlist = Map::new();
    playlist.insert("items".into(), Value::Array(items));
    Ok((playlist, skipped))
}

/// `"A ""B"""` is `A "B"`. A `"` that doesn't start a field is part of it: Ludo writes its own
/// lists without quoting.
fn csv_fields(line: &str, separator: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut rest = Some(line);
    while let Some(text) = rest {
        let quoted = text.strip_prefix('"').and_then(|inside| {
            let mut from = 0;
            loop {
                let end = from + inside[from..].find('"')?;
                let after = &inside[end + 1..];
                if after.starts_with('"') {
                    from = end + 2;
                } else if after.is_empty() || after.starts_with(separator) {
                    return Some((
                        inside[..end].replace("\"\"", "\""),
                        after.strip_prefix(separator),
                    ));
                } else {
                    return None;
                }
            }
        });
        let (field, after) = quoted.unwrap_or_else(|| match text.split_once(separator) {
            Some((field, after)) => (field.to_string(), Some(after)),
            None => (text.to_string(), None),
        });
        fields.push(field);
        rest = after;
    }
    fields
}

/// Ludo reads its lists as CSV, where a `"` means something.
fn tab_field(text: &str) -> String {
    let text = text.replace(['\t', '\n', '\r'], " ");
    if text.contains('"') { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

/// A game's path as the device sees it. The root tells which kind of system that is.
fn device_path(target: &Target, root: &str, folder: &str, entry: &str) -> String {
    let below = target.roms.path.replace("{folder}", folder);
    let path = format!("{}/{below}/{entry}", root.trim_end_matches(['/', '\\']));
    if is_windows(root) { path.replace('/', "\\") } else { path }
}

pub(crate) fn is_windows(path: &str) -> bool {
    path.starts_with("\\\\") || path.as_bytes().get(1) == Some(&b':')
}

/// Windows ignores case and takes both separators.
pub(crate) fn same_path(path: &str) -> String {
    if is_windows(path) { path.replace('\\', "/").to_lowercase() } else { path.to_string() }
}

/// The file name Ludo looks for. Unlike RetroArch it keeps `"` and `\` (`thumbnail.go`).
pub fn ludo_thumbnail_name(label: &str) -> String {
    label.replace(['&', '*', '/', ':', '`', '<', '>', '?', '|'], "_")
}

/// The file name RetroArch looks for when it shows the picture of a game with this label.
pub fn thumbnail_name(label: &str) -> String {
    label.replace(['&', '*', '/', ':', '`', '"', '<', '>', '?', '\\', '|'], "_")
}
