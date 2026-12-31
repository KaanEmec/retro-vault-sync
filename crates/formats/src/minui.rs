//! The text files of MinUI, NextUI, MyMinUI and PakUI: `map.txt`, folder tags and
//! collections. Cannoli on Android took over `map.txt` and the tags, with rules of its own.

use crate::paths::{file_name, file_stem};
use std::collections::BTreeMap;

/// The MinUI family reads lines into 256 bytes, which leaves 254 before the line end.
/// A longer line is split and corrupts the next entry. Cannoli reads lines of any length.
const MAX_LINE: usize = 254;

/// Whose rules a `map.txt` follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launcher {
    /// MinUI and its forks.
    Minui,
    Cannoli,
}

impl Launcher {
    pub fn of(product: &str) -> Launcher {
        if product == "cannoli" { Launcher::Cannoli } else { Launcher::Minui }
    }

    /// The name in the list without a `map.txt` line.
    pub fn display_name(self, file: &str) -> String {
        match self {
            Launcher::Minui => display_name(file),
            Launcher::Cannoli => without_brackets(self.stem(file)),
        }
    }

    /// The name that a game's picture has, without its type.
    pub fn stem(self, file: &str) -> &str {
        let cart = file.len().checked_sub(".p8.png".len()).filter(|&end| {
            let kind = file.get(end..);
            self == Launcher::Cannoli && kind.is_some_and(|k| k.eq_ignore_ascii_case(".p8.png"))
        });
        cart.map_or_else(|| file_stem(file), |end| &file[..end])
    }

    /// Cannoli shows what a file name has in brackets when two games have the same title, but
    /// not for a game with a line in `map.txt`.
    pub fn tells_apart(self, file: &str) -> bool {
        self == Launcher::Cannoli && self.display_name(file) != self.stem(file)
    }

    /// Cannoli trims the file names in `map.txt`, but not the one it looks up. So a line never
    /// counts for a file whose name starts or ends with a space.
    pub fn takes_titles_for(self, file: &str) -> bool {
        self == Launcher::Minui || file.trim() == file
    }

    /// Whether the launcher shows this title, and only this, without a line.
    fn shows(self, file: &str, title: &str) -> bool {
        title == self.display_name(file) && !self.tells_apart(file)
    }
}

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

pub fn parse_map(launcher: Launcher, bytes: &[u8]) -> Vec<MapLine> {
    lines(launcher, bytes).filter_map(|line| map_line(launcher, line)).collect()
}

/// For Cannoli a lone `\r` ends a line too.
fn lines(launcher: Launcher, bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .split(move |&byte| byte == b'\n' || (byte == b'\r' && launcher == Launcher::Cannoli))
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty())
}

/// Cannoli ignores the space around both parts, and shows an empty title as nothing. For the MinUI
/// family the file name has to be exact.
fn map_line(launcher: Launcher, line: &[u8]) -> Option<MapLine> {
    let (file, title) = std::str::from_utf8(line).ok()?.split_once('\t')?;
    let (file, title, is_line) = match launcher {
        Launcher::Minui => (file, title, !title.is_empty()),
        Launcher::Cannoli => (file.trim(), title.trim(), true),
    };
    (is_line && !file.is_empty())
        .then(|| MapLine { file: file.to_string(), title: title.to_string() })
}

/// What the export wants for one game.
#[derive(Debug, Clone, Default)]
pub struct MapEntry {
    /// Exact file name with its type.
    pub file: String,
    /// `None` leaves the title on the card as it is.
    pub title: Option<String>,
    /// Only for the MinUI family.
    pub hidden: bool,
    /// The launcher has a name of its own for it, so a title that is the file name needs a line.
    pub has_name: bool,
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
pub fn render_map(launcher: Launcher, existing: &[u8], entries: &[MapEntry]) -> MapFile {
    let mut wanted: BTreeMap<&str, &MapEntry> = entries
        .iter()
        .filter(|entry| entry.title.is_some() || entry.hidden)
        .map(|entry| (entry.file.as_str(), entry))
        .collect();
    let ours = wanted.clone();
    let mut out = MapFile::default();
    for line in lines(launcher, existing) {
        match map_line(launcher, line).filter(|old| ours.contains_key(old.file.as_str())) {
            Some(old) => {
                if let Some(entry) = wanted.remove(old.file.as_str()) {
                    push_line(launcher, &mut out, entry, Some(&old));
                }
            }
            None => {
                out.bytes.extend_from_slice(line);
                out.bytes.push(b'\n');
            }
        }
    }
    for entry in wanted.into_values() {
        push_line(launcher, &mut out, entry, None);
    }
    out
}

fn push_line(launcher: Launcher, out: &mut MapFile, entry: &MapEntry, old: Option<&MapLine>) {
    let clean = |text: &str| text.replace(['\t', '\r', '\n'], " ").trim().to_string();
    if entry.file.contains(['\t', '\r', '\n']) || !launcher.takes_titles_for(&entry.file) {
        return;
    }
    let title = match &entry.title {
        Some(title) => clean(title),
        None => old.map_or_else(|| launcher.display_name(&entry.file), |line| line.title.clone()),
    };
    let (title, max) = match launcher {
        Launcher::Minui => (title.trim_start_matches('.'), MAX_LINE),
        Launcher::Cannoli => (title.as_str(), usize::MAX),
    };
    let mark = if entry.hidden { "." } else { "" };
    let is_shown = !entry.hidden && !entry.has_name && launcher.shows(&entry.file, title);
    if title.is_empty() || is_shown {
        return;
    }
    let room = max.saturating_sub(entry.file.len() + 1 + mark.len());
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

/// A name without any `(...)` and `[...]`, unless nothing else is in it. Cannoli shows the folder
/// of a game like this.
pub fn without_brackets(name: &str) -> String {
    let mut out = name.to_string();
    let mut from = 0;
    while let Some(open) = out[from..].find(['(', '[']).map(|at| from + at) {
        let close = if out[open..].starts_with('(') { ')' } else { ']' };
        from = match out[open..].find(close) {
            Some(end) => {
                let start = out[..open].trim_end().len();
                out.replace_range(start..=open + end, "");
                start
            }
            None => open + 1,
        };
    }
    let out = out.trim();
    if out.is_empty() { name.to_string() } else { out.to_string() }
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
    lines(Launcher::Minui, bytes).map(|line| String::from_utf8_lossy(line).into_owned()).collect()
}

#[cfg(test)]
mod tests;
