//! The libretro thumbnails, as `files/retro-gaming/providers.md` describes them: a folder per
//! console, named like its playlist, with a folder per kind of picture, and one PNG per game,
//! named after its No-Intro, Redump or MAME name with ``& * / : ` " < > ? \ |`` as `_`.
//! Here are the rules of the names and of the server's lists. The engine asks the server.

use crate::model::MediaType;
use crate::names::{self, Flag, title_key};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

/// The folders of a console, with the kind of picture in each.
pub const FOLDERS: [(&str, MediaType); 4] = [
    ("Named_Boxarts", MediaType::Cover),
    ("Named_Snaps", MediaType::Screenshot),
    ("Named_Titles", MediaType::TitleScreen),
    ("Named_Logos", MediaType::Logo),
];

/// A name as the thumbnails write it, without `.png`.
pub fn thumbnail_name(name: &str) -> String {
    name.replace(['&', '*', '/', ':', '`', '"', '<', '>', '?', '\\', '|'], "_")
}

/// The names of the pictures that the server lists on the page of a folder, without `.png`:
/// the target of every link to a PNG, decoded.
pub fn read_list(page: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (at, _) in page.match_indices("href=") {
        let rest = &page[at + 5..];
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        let Some(end) = rest[1..].find(quote) else { continue };
        // The page writes `'` as `&#39;`, so the entities go before the address is split.
        let target = entities_decoded(&rest[1..1 + end]);
        let target = target.split(['?', '#']).next().unwrap_or_default();
        let name = percent_decoded(target.rsplit('/').next().unwrap_or_default());
        // A name with a character that the thumbnails replace, such as `/`, is no picture of
        // theirs, and could lead out of a folder. Nor is one with a control character.
        let is_theirs = |name: &&str| {
            !name.is_empty() && thumbnail_name(name) == *name && !name.contains(char::is_control)
        };
        if let Some(name) = name.strip_suffix(".png").filter(is_theirs) {
            names.push(name.to_string());
        }
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// How a picture was found for a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// The whole name, region and every other tag included.
    Name,
    /// Only the title, such as "Orbit Racer" of "Orbit Racer (Europe)" for "Orbit Racer (USA)".
    /// It can be another edition or another game.
    Title,
}

/// The pictures of one folder, ready for finding names.
#[derive(Debug, Default)]
pub struct List {
    names: HashSet<String>,
    /// By [`title_key`] of their title, in the order of the list.
    titles: HashMap<String, Vec<String>>,
}

impl List {
    pub fn new(names: Vec<String>) -> List {
        let mut titles: HashMap<String, Vec<String>> = HashMap::new();
        for name in &names {
            titles.entry(short(name)).or_default().push(name.clone());
        }
        titles.retain(|key, _| !key.is_empty());
        List { names: names.into_iter().collect(), titles }
    }

    /// The picture of a game known as `name`: the one with its whole name, or else one with the
    /// same title: a beta, prototype, demo or sample last, then one of its own region, then
    /// one with the fewest other tags.
    pub fn find(&self, name: &str) -> Option<(&str, Found)> {
        let name = thumbnail_name(name);
        if let Some(whole) = self.names.get(&name) {
            return Some((whole, Found::Name));
        }
        let regions = names::parse(&format!("{name}.png"), false).regions;
        // Smaller is better.
        let rank = |other: &String| {
            let other_name = names::parse(&format!("{other}.png"), false);
            let early = [Flag::Alpha, Flag::Beta, Flag::Proto, Flag::Demo, Flag::Sample];
            let is_early = other_name.flags.iter().any(|(flag, _)| early.contains(flag));
            let shared = other_name.regions.iter().filter(|r| regions.contains(r)).count();
            let tags = other.matches(['(', '[']).count();
            (is_early, std::cmp::Reverse(shared), tags, other.clone())
        };
        let best = self.titles.get(&short(&name))?.iter().min_by_key(|other| rank(other))?;
        Some((best, Found::Title))
    }
}

/// The title of a name, as titles are compared.
fn short(name: &str) -> String {
    title_key(&names::parse(&format!("{name}.png"), false).title)
}

/// `%20` and the like as the characters they stand for.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|hex| std::str::from_utf8(hex).ok());
        match (bytes[at], hex.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The few entities that a link of a web server's list can hold.
fn entities_decoded(text: &str) -> String {
    [("&#39;", "'"), ("&#x27;", "'"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">")]
        .iter()
        .fold(text.to_string(), |text, (entity, character)| text.replace(entity, character))
        .replace("&amp;", "&")
}
