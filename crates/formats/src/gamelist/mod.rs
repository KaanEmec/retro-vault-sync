//! The game lists of EmulationStation and everything that copied its format: ES-DE, RetroPie,
//! Batocera, KNULLI, RetroBat, ArkOS, and `miyoogamelist.xml` on small handhelds.
//!
//! One reader takes them all. [`Dialect`] holds what differs. Writing means changing single
//! values in the text that is already there, so everything else in it survives.

mod dialect;
mod merge;
#[cfg(test)]
mod tests;
mod user_data;
pub(crate) mod xml;

pub use dialect::Dialect;
pub(crate) use dialect::{players, release_date};
pub use merge::{render, with_alternative_emulator, with_pending_edits};
pub use user_data::{UserData, read_user_data, render_user_data, with_user_data};
pub(crate) use user_data::{below_folder, has_no_form, user_data_file};

use crate::model::Fields;
use dialect::Value;
use std::collections::{HashMap, HashSet};
use xml::Element;

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum ListError {
    #[error("the list isn't UTF-8 text")]
    Encoding,
    #[error("line {line}: {problem}")]
    Broken { line: usize, problem: String },
    #[error("there is no <gameList> in it")]
    NoList,
    #[error("there is no <menu> in it")]
    NoMenu,
}

impl ListError {
    pub(crate) fn broken(text: &str, at: usize, problem: &dyn std::fmt::Display) -> ListError {
        let before = &text.as_bytes()[..at.min(text.len())];
        let line = 1 + before.iter().filter(|b| **b == b'\n').count();
        ListError::Broken { line, problem: problem.to_string() }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct List {
    /// In the order of the file.
    pub entries: Vec<Entry>,
    /// ES-DE's emulator choice for the whole system, as its label.
    pub alternative_emulator: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    /// A `<folder>` instead of a `<game>`.
    pub folder: bool,
    /// Relative to the system folder and without `./`, or absolute.
    pub file: String,
    /// The program itself skips this entry, because of the way its path is written.
    pub ignored: bool,
    /// A later entry has the same file, and that one counts.
    pub superseded: bool,
    pub fields: Fields,
    /// The text in the list, for `fields` that were converted.
    pub raw: Fields,
    /// Tag and path, in the same form as `file`. A path may start with `~/`.
    pub media: Vec<(String, String)>,
    /// Everything else in source order. Attributes of the entry start with `@`. An element
    /// with attributes or children is kept as XML.
    pub extra: Vec<(String, String)>,
}

pub fn read(bytes: &[u8], dialect: &Dialect) -> Result<List, ListError> {
    let text = text(bytes)?;
    let top = xml::elements(text)?;
    if !top.iter().any(|e| e.name == "gameList") {
        return Err(ListError::NoList);
    }
    let mut list = List::default();
    // ES-DE writes the choice beside the list, and also reads it inside.
    let inside = top.iter().filter(|e| e.name == "gameList").flat_map(|e| &e.children);
    for element in top.iter().chain(inside) {
        match element.name.as_str() {
            "game" | "folder" => list.entries.extend(entry(text, element, dialect)),
            "alternativeEmulator" => {
                let label = element.children.iter().find(|e| e.name == "label");
                list.alternative_emulator = label.map(|e| xml::decode(&text[e.inner.clone()]));
            }
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    for entry in list.entries.iter_mut().rev() {
        entry.superseded = !seen.insert((entry.folder, entry.file.clone()));
    }
    Ok(list)
}

/// The text without its byte order mark.
fn text(bytes: &[u8]) -> Result<&str, ListError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ListError::Encoding)?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(text))
}

/// The path as it is written. Nothing is trimmed, because a file name can start with a space.
fn path(text: &str, entry: &Element) -> Option<String> {
    let path = entry.children.iter().find(|e| e.name == "path")?;
    Some(xml::decode(&text[path.inner.clone()])).filter(|path| !path.is_empty())
}

/// For every tag the child that counts.
fn counting<'a>(text: &str, entry: &'a Element, dialect: &Dialect) -> HashMap<&'a str, usize> {
    let mut found = HashMap::new();
    for (index, child) in entry.children.iter().enumerate() {
        let has_value = || {
            let raw = xml::decode(&text[child.inner.clone()]);
            match dialect.field(&child.name) {
                Some(field) => dialect.decode(field, &raw) != Value::NotKnown,
                None => !raw.is_empty(),
            }
        };
        if !found.contains_key(child.name.as_str())
            || dialect.last_counts && child.name != "path" && has_value()
        {
            found.insert(child.name.as_str(), index);
        }
    }
    found
}

/// An entry without a path leads nowhere in any of the programs.
fn entry(text: &str, element: &Element, dialect: &Dialect) -> Option<Entry> {
    let path = path(text, element)?;
    let mut entry = Entry {
        folder: element.name == "folder",
        file: dialect.file(&path),
        ignored: !dialect.finds(&path),
        ..Entry::default()
    };
    for (name, value) in &element.attributes {
        entry.extra.push((format!("@{name}"), value.clone()));
    }
    let counting = counting(text, element, dialect);
    for (index, child) in element.children.iter().enumerate() {
        let tag = child.name.as_str();
        let plain = child.children.is_empty();
        let raw = xml::decode(&text[child.inner.clone()]);
        let mut kept = false;
        if plain && counting[tag] == index {
            if tag == "path" {
                kept = true;
            } else if let Some(field) = dialect.field(tag) {
                let value = dialect.decode(field, &raw);
                kept = value != Value::Odd;
                if let Value::Known(value) = value {
                    if raw.trim() != value {
                        entry.raw.insert(field, raw.clone());
                    }
                    entry.fields.insert(field, value);
                }
            } else if dialect.media.contains(&tag) {
                kept = true;
                if !raw.is_empty() {
                    entry.media.push((tag.into(), dialect.file(&raw)));
                }
            }
        }
        if tag == "maps" && dialect.media.contains(&tag) {
            let paths = child.children.iter().filter(|map| map.name == "map");
            let paths = paths.flat_map(|map| &map.attributes).filter(|(name, _)| name == "path");
            let paths = paths.filter(|(_, path)| !path.is_empty());
            entry.media.extend(paths.map(|(_, path)| ("map".into(), dialect.file(path))));
        }
        if !plain || !child.attributes.is_empty() {
            entry.extra.push((tag.into(), text[child.outer.clone()].into()));
        } else if !kept {
            entry.extra.push((tag.into(), raw));
        }
    }
    Some(entry)
}
