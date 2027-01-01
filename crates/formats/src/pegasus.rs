//! The metadata files of Pegasus: plain text with one `key: value` per line, which people also
//! write by hand. DuoLauncher reads them too.
//!
//! The rules are those of `MetaFile.cpp` and `PegasusMetadata.cpp` of pegasus-frontend. A line
//! that starts with a space goes on with the value above it, `.` stands for an empty line in a
//! text, and a real empty line ends the value. A `game` belongs to every `collection` above it.

mod merge;
#[cfg(test)]
mod tests;

pub use merge::{Drive, Merged, NotText, render};

use crate::gamelist::players;
use crate::model::{Field, MediaType};
use crate::paths;
use crate::systems::{self, System};
use std::ops::Range;

/// One key with its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// In lower case.
    pub key: String,
    /// One for each line. Empty for a line that is only `.`.
    pub values: Vec<String>,
    /// Its lines in the file, counted from 0.
    pub lines: Range<usize>,
}

/// A file as Pegasus reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub entries: Vec<Entry>,
    /// Lines that Pegasus skips, with their number counted from 0: text after an empty line, a
    /// line without a colon, and a key without a value.
    pub skipped: Vec<(usize, String)>,
}

/// A game, and the collections above it in the same file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Game<'a> {
    /// The `game` line first.
    pub entries: &'a [Entry],
    pub collections: usize,
}

/// Names that Pegasus takes for a metadata file.
pub fn is_metadata_file(name: &str) -> bool {
    ["metadata.pegasus.txt", "metadata.txt"].iter().any(|usual| {
        name.strip_suffix(usual).is_some_and(|start| start.is_empty() || start.ends_with('.'))
    })
}

pub fn parse(text: &str) -> Metadata {
    let mut metadata = Metadata::default();
    let mut open: Option<Entry> = None;
    let close = |open: &mut Option<Entry>, metadata: &mut Metadata| {
        if let Some(entry) = open.take() {
            match entry.values.is_empty() {
                true => metadata.skipped.push((entry.lines.start, format!("{}:", entry.key))),
                false => metadata.entries.push(entry),
            }
        }
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (number, line) in text.split('\n').enumerate() {
        if line.starts_with('#') {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            close(&mut open, &mut metadata);
        } else if line.starts_with(char::is_whitespace) {
            match &mut open {
                Some(entry) => {
                    entry.values.push(if trimmed == "." { "" } else { trimmed }.into());
                    entry.lines.end = number + 1;
                }
                None => metadata.skipped.push((number, trimmed.into())),
            }
        } else {
            close(&mut open, &mut metadata);
            match trimmed.split_once(':') {
                Some((key, value)) if !key.is_empty() => {
                    let value = value.trim();
                    open = Some(Entry {
                        key: key.trim().to_lowercase(),
                        values: (!value.is_empty()).then(|| value.into()).into_iter().collect(),
                        lines: number..number + 1,
                    });
                }
                _ => metadata.skipped.push((number, trimmed.into())),
            }
        }
    }
    close(&mut open, &mut metadata);
    metadata
}

impl Metadata {
    /// The collections with the lines that describe them.
    pub fn collections(&self) -> impl Iterator<Item = &[Entry]> {
        self.blocks().filter(|block| block[0].key == "collection")
    }

    pub fn games(&self) -> impl Iterator<Item = Game<'_>> {
        let mut collections = 0;
        self.blocks().filter_map(move |entries| {
            let is_game = entries[0].key == "game";
            collections += usize::from(!is_game);
            is_game.then_some(Game { entries, collections })
        })
    }

    /// Lines above the first collection and game, which Pegasus gives to nobody.
    pub fn above(&self) -> &[Entry] {
        &self.entries[..self.first_block()]
    }

    fn first_block(&self) -> usize {
        self.entries.iter().position(Entry::opens).unwrap_or(self.entries.len())
    }

    fn blocks(&self) -> impl Iterator<Item = &[Entry]> {
        self.entries[self.first_block()..].chunk_by(|_, next| !next.opens())
    }
}

impl Entry {
    fn opens(&self) -> bool {
        self.key == "game" || self.key == "collection"
    }
}

/// The console of a collection, by its short name or its name.
pub(crate) fn console(collection: &[Entry]) -> Option<&'static System> {
    ["shortname", "collection"].iter().find_map(|key| {
        systems::find(collection.iter().find(|entry| entry.key == *key)?.values.first()?)
    })
}

/// A file as a metadata file in `folder` writes it, below the export root. `None` when it leads
/// out of that. Of the files that a whole path can mean, the first that `is_known` counts.
pub(crate) fn file_in(
    folder: &str,
    written: &str,
    is_known: impl Fn(&str) -> bool,
) -> Option<String> {
    let mut files = seen_from(folder, written);
    files = files.iter().filter_map(|file| paths::resolve(folder, file)).collect();
    let known = if files.len() > 1 { files.iter().position(|file| is_known(file)) } else { None };
    files.into_iter().nth(known.unwrap_or(0))
}

/// Whether a path starts at a drive or at the root of a device.
pub(crate) fn is_whole(written: &str) -> bool {
    let rest = written.strip_prefix(|c: char| c.is_ascii_alphabetic());
    let rest = rest.and_then(|rest| rest.strip_prefix(':')).unwrap_or(written);
    rest.starts_with(['/', '\\'])
}

/// What a path can mean as seen from `folder`, with `/` in it. Where a whole path starts on its
/// device isn't known, but the folder is, so it can be what follows any folder of that name. The
/// longest comes first.
pub(crate) fn seen_from(folder: &str, written: &str) -> Vec<String> {
    let slashed = written.replace('\\', "/");
    if !is_whole(&slashed) {
        return vec![slashed];
    }
    let same = |(a, b): (&&str, &&str)| a.eq_ignore_ascii_case(b);
    let folder: Vec<&str> = folder.split('/').collect();
    let is_name = |part: &&str| !matches!(*part, "" | ".");
    let parts: Vec<&str> = slashed.split('/').filter(is_name).collect();
    let after = (folder.len()..parts.len())
        .filter(|&end| parts[end - folder.len()..end].iter().zip(&folder).all(same));
    after.map(|end| parts[end..].join("/")).collect()
}

impl<'a> Game<'a> {
    pub fn title(&self) -> &'a str {
        first(&self.entries[..1])
    }

    /// As they are written, without the lines that are only `.`.
    pub fn files(&self) -> impl Iterator<Item = &'a str> {
        let lines = self.entries.iter().filter(|entry| matches!(&*entry.key, "file" | "files"));
        lines.flat_map(|entry| &entry.values).map(String::as_str).filter(|file| !file.is_empty())
    }
}

/// The first line of the last entry, which counts where only one value has a place.
fn first(entries: &[Entry]) -> &str {
    entries.last().and_then(|entry| entry.values.first()).map_or("", String::as_str)
}

/// The keys of each detail in the order they are written, the usual one first. A title has none,
/// because it opens the game.
pub const KEYS: [(Field, &[&str]); 8] = [
    (
        Field::SortTitle,
        &[
            "sort-by",
            "sort_by",
            "sortby",
            "sort-title",
            "sort_title",
            "sorttitle",
            "sort-name",
            "sort_name",
            "sortname",
        ],
    ),
    (Field::Developer, &["developer", "developers"]),
    (Field::Publisher, &["publisher", "publishers"]),
    (Field::Genre, &["genre", "genres"]),
    (Field::Players, &["players"]),
    (Field::ReleaseDate, &["release"]),
    (Field::Rating, &["rating"]),
    (Field::Description, &["description"]),
];

/// What the entries of one detail say, as the vault stores it. `None` when Pegasus can't read it
/// either.
pub fn value(field: Field, entries: &[Entry]) -> Option<String> {
    let raw = first(entries);
    let value = match field {
        Field::Developer | Field::Publisher | Field::Genre => list(entries).join("; "),
        Field::Description => text(&entries.last()?.values),
        Field::Players => players(raw)?,
        Field::ReleaseDate => release_date(raw)?,
        Field::Rating => rating(raw)?,
        _ => raw.to_string(),
    };
    Some(value).filter(|value| !value.is_empty())
}

pub(crate) fn list(entries: &[Entry]) -> Vec<&str> {
    let values = entries.iter().flat_map(|entry| &entry.values).map(String::as_str);
    values.filter(|value| !value.is_empty()).collect()
}

/// The lines of a text put together, as Pegasus does it for descriptions and commands.
pub(crate) fn joined(values: &[String]) -> String {
    let mut text = String::new();
    for value in values {
        if value.is_empty() {
            text += "\n\n";
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push(' ');
        }
        text += value;
    }
    text.trim().to_string()
}

/// In a description `\n` is a line break, and `\\n` the two characters `\n`.
fn text(values: &[String]) -> String {
    let text = joined(values).replace("\\\\n", "\0").replace("\\n", "\n").replace('\0', "\\n");
    text.trim().to_string()
}

fn release_date(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw.split('-').collect();
    let is_number = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if parts.len() > 3 || parts[0].len() != 4 || !parts.iter().all(is_number) {
        return None;
    }
    let year: u32 = parts[0].parse().ok()?;
    let mut date = parts[0].to_string();
    let mut most = 12;
    for part in &parts[1..] {
        let number: u32 =
            part.parse().ok().filter(|n| part.len() <= 2 && (1..=most).contains(n))?;
        date += &format!("-{number:02}");
        most = days(year, number);
    }
    Some(date)
}

fn days(year: u32, month: u32) -> u32 {
    let divides = |by| year.is_multiple_of(by);
    let is_leap = divides(4) && !divides(100) || divides(400);
    match month {
        2 => 28 + u32::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `86%` or `0.86`.
fn rating(raw: &str) -> Option<String> {
    let rating = match raw.strip_suffix('%') {
        Some(percent) => f64::from(percent.parse::<u32>().ok()?) / 100.0,
        None if raw.starts_with(|c: char| c.is_ascii_digit()) => raw.parse().ok()?,
        None => return None,
    };
    (0.0..=1.0).contains(&rating).then(|| rating.to_string())
}

/// The lines for a value of the vault. Empty for an empty value, and `None` for one that the
/// format has no form for.
pub(crate) fn lines(key: &str, field: Field, vault: &str) -> Option<String> {
    let vault = vault.trim();
    if vault.is_empty() {
        return Some(String::new());
    }
    let lines = match field {
        Field::Developer | Field::Publisher | Field::Genre => {
            let items = vault.split("; ").map(one_line).filter(|item| !item.is_empty());
            items.map(|item| format!("{key}: {item}\n")).collect()
        }
        Field::Description => entry(key, &text_lines(vault)),
        Field::Rating => {
            let rating = vault.parse::<f64>().ok()?;
            let percent = rating * 100.0;
            // Pegasus takes only whole percents.
            match (percent - percent.round()).abs() < 1e-9 {
                true => format!("{key}: {}%\n", percent.round()),
                false => format!("{key}: {rating}\n"),
            }
        }
        _ => format!("{key}: {}\n", one_line(vault)),
    };
    value(field, &parse(&lines).entries).map(|_| lines)
}

/// What Pegasus reads when it gets this value of the vault.
pub(crate) fn shown(field: Field, vault: &str) -> Option<String> {
    match field {
        Field::Title => Some(one_line(vault)),
        _ => value(field, &parse(&lines("key", field, vault)?).entries),
    }
}

/// Everything but a text has to fit on one line.
pub(crate) fn one_line(text: &str) -> String {
    let words = text.split(|c: char| c.is_control()).map(str::trim);
    words.filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A key with its values, on lines of their own when there are several.
fn entry(key: &str, values: &[String]) -> String {
    match values {
        [value] => format!("{key}: {value}\n"),
        _ => {
            let line =
                |value: &String| format!("  {}\n", if value.is_empty() { "." } else { value });
            format!("{key}:\n{}", values.iter().map(line).collect::<String>())
        }
    }
}

/// A description as lines, with an empty one for each empty line in it.
fn text_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n").replace("\\n", "\\\\n");
    // A backslash before the line break would turn it into the two characters.
    let text = text.replace("\\\n", "\\ \n");
    // Pegasus ends the text at a line of any kind of space, such as U+00A0.
    let lines = text.split('\n').map(|line| if line.trim().is_empty() { "" } else { line });
    let text = lines.collect::<Vec<_>>().join("\n");
    let blank = |c: char| c.is_whitespace() && c != '\n';
    let parts: Vec<&str> = text.split("\n\n").map(|part| part.trim_matches(blank)).collect();
    if parts.contains(&".") {
        // On a line of its own it would be an empty line.
        return vec![text.replace('\n', "\\n")];
    }
    let mut lines = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            lines.push(String::new());
        }
        if !part.is_empty() {
            lines.push(part.replace('\n', "\\n"));
        }
    }
    lines
}

/// Pegasus's names of artwork, each with the vault's kind: the usual name, then others that mean
/// the same.
const ASSETS: &[(MediaType, &[&str])] = &[
    (MediaType::Cover, &["boxfront", "box_front", "boxart2d"]),
    (MediaType::BackCover, &["boxback", "box_back"]),
    (MediaType::Other, &["boxspine", "box_spine", "boxside", "box_side"]),
    (MediaType::Other, &["boxfull", "box_full", "box"]),
    (MediaType::PhysicalMedia, &["cartridge", "disc", "cart"]),
    (MediaType::Logo, &["logo", "wheel"]),
    (MediaType::Marquee, &["marquee"]),
    (MediaType::Bezel, &["bezel", "screenmarquee", "border"]),
    (MediaType::Other, &["panel"]),
    (MediaType::Other, &["cabinetleft", "cabinet_left"]),
    (MediaType::Other, &["cabinetright", "cabinet_right"]),
    (MediaType::Other, &["tile"]),
    (MediaType::Other, &["banner"]),
    (MediaType::Other, &["steam", "steamgrid", "grid"]),
    (MediaType::Other, &["poster", "flyer"]),
    (MediaType::Fanart, &["background"]),
    (MediaType::Screenshot, &["screenshot", "screenshots"]),
    (MediaType::TitleScreen, &["titlescreen"]),
    (MediaType::Video, &["video", "videos"]),
];

/// The usual name and the kind of an artwork name, such as `boxFront` or `screenshot01`. The
/// longest name that it starts with counts.
pub(crate) fn asset(name: &str) -> Option<(&'static str, MediaType)> {
    let name = name.to_lowercase();
    let all = ASSETS.iter().flat_map(|(kind, names)| {
        names.iter().map(|known| (known.len(), names[0], *kind, name.starts_with(known)))
    });
    let (_, usual, kind, _) = all.filter(|row| row.3).max_by_key(|row| row.0)?;
    Some((usual, kind))
}

/// The artwork name in a key such as `assets.boxfront`.
pub(crate) fn asset_key(key: &str) -> Option<&str> {
    key.strip_prefix("assets.").or_else(|| key.strip_prefix("asset."))
}

/// `http://…` or `steam:123`. `C:/Games` is a path.
pub(crate) fn is_address(written: &str) -> bool {
    written.split_once(':').is_some_and(|(scheme, rest)| {
        let known = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
        scheme.len() > 1 && scheme.chars().all(known) && !rest.is_empty()
    })
}
