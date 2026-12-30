//! The text files of MinUI, NextUI, MyMinUI and PakUI: `map.txt`, folder tags and
//! collections.

use crate::paths::file_name;
use std::collections::BTreeMap;

/// The launchers read lines into 256 bytes, which leaves 254 before the line end.
/// A longer line is split and corrupts the next entry.
const MAX_LINE: usize = 254;

/// One `file name<TAB>title` line. A title that starts with `.` hides the entry.
#[derive(Debug, Clone, PartialEq)]
pub struct MapLine {
    pub file: String,
    pub title: String,
}

impl MapLine {
    pub fn hidden(&self) -> bool {
        self.title.starts_with('.')
    }
}

pub fn parse_map(bytes: &[u8]) -> Vec<MapLine> {
    lines(bytes).filter_map(map_line).collect()
}

fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .split(|&byte| byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty())
}

fn map_line(line: &[u8]) -> Option<MapLine> {
    let (file, title) = std::str::from_utf8(line).ok()?.split_once('\t')?;
    (!file.is_empty() && !title.is_empty())
        .then(|| MapLine { file: file.to_string(), title: title.to_string() })
}

/// What the export wants for one game.
#[derive(Debug, Clone, Default)]
pub struct MapEntry {
    /// Exact file name with its type.
    pub file: String,
    /// `None` leaves the title on the card as it is.
    pub title: Option<String>,
    pub hidden: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct MapFile {
    /// Empty when there is nothing to say, so no file is needed.
    pub bytes: Vec<u8>,
    /// Files whose title was cut, or left out because the file name leaves no room.
    pub shortened: Vec<String>,
}

/// Merges by file name. Lines of other files, and lines that can't be read, stay as
/// they are. A title that the launcher would show anyway gets no line.
pub fn render_map(existing: &[u8], entries: &[MapEntry]) -> MapFile {
    let mut wanted: BTreeMap<&str, &MapEntry> = entries
        .iter()
        .filter(|entry| entry.title.is_some() || entry.hidden)
        .map(|entry| (entry.file.as_str(), entry))
        .collect();
    let ours = wanted.clone();
    let mut out = MapFile::default();
    for line in lines(existing) {
        match map_line(line).filter(|old| ours.contains_key(old.file.as_str())) {
            Some(old) => {
                if let Some(entry) = wanted.remove(old.file.as_str()) {
                    push_line(&mut out, entry, Some(&old));
                }
            }
            None => {
                out.bytes.extend_from_slice(line);
                out.bytes.push(b'\n');
            }
        }
    }
    for entry in wanted.into_values() {
        push_line(&mut out, entry, None);
    }
    out
}

fn push_line(out: &mut MapFile, entry: &MapEntry, old: Option<&MapLine>) {
    let clean = |text: &str| text.replace(['\t', '\r', '\n'], " ").trim().to_string();
    if entry.file.contains(['\t', '\r', '\n']) {
        return;
    }
    let shown = display_name(&entry.file);
    let title = match &entry.title {
        Some(title) => clean(title),
        None => old.map_or_else(|| shown.clone(), |line| line.title.clone()),
    };
    let title = title.trim_start_matches('.');
    let mark = if entry.hidden { "." } else { "" };
    if title.is_empty() || (!entry.hidden && title == shown) {
        return;
    }
    let room = MAX_LINE.saturating_sub(entry.file.len() + 1 + mark.len());
    let mut end = title.len().min(room);
    while !title.is_char_boundary(end) {
        end -= 1;
    }
    if end < title.len() {
        out.shortened.push(entry.file.clone());
    }
    let cut = title[..end].trim_end();
    if !cut.is_empty() {
        let line = format!("{}\t{mark}{cut}\n", entry.file);
        out.bytes.extend_from_slice(line.as_bytes());
    }
}

/// The name the launcher shows without a `map.txt` line: no file types of up to four
/// characters, no trailing `(...)` or `[...]`, and no sorting prefix such as `001) `.
pub fn display_name(file: &str) -> String {
    let mut name = file_name(file);
    while let Some((rest, kind)) = name.rsplit_once('.') {
        if rest.is_empty() || !(1..=4).contains(&kind.chars().count()) {
            break;
        }
        name = rest;
    }
    loop {
        name = name.trim_end();
        let open = match name.chars().last() {
            Some(')') => '(',
            Some(']') => '[',
            _ => break,
        };
        match name.rfind(open) {
            Some(at) if at > 0 => name = &name[..at],
            _ => break,
        }
    }
    let unsorted = name.trim_start_matches(|c: char| c.is_ascii_digit());
    if unsorted.len() < name.len() {
        name = unsorted.strip_prefix(')').unwrap_or(name);
    }
    name.trim().to_string()
}

/// Menu name and emulator tag of a folder directly below `Roms`. The tag is the text
/// in the last brackets. Without brackets the whole name is both.
pub fn folder_tag(folder: &str) -> (&str, &str) {
    let tagged = folder.rsplit_once('(').and_then(|(name, rest)| {
        let (tag, _) = rest.rsplit_once(')')?;
        Some((name.trim_end(), tag))
    });
    tagged.unwrap_or((folder, folder))
}

/// Names the launchers leave out of their lists.
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".disabled") || name == "map.txt"
}

/// `Collections/<Name>.txt`: one path per line from the card root, in order. Paths of
/// missing games are kept, so that they can be reported.
pub fn parse_collection(bytes: &[u8]) -> Vec<String> {
    lines(bytes).map(|line| String::from_utf8_lossy(line).into_owned()).collect()
}

#[cfg(test)]
mod tests;
