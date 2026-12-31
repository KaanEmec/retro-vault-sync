//! Changes in a list that already exists. Every change replaces a small piece of the text.

use super::dialect::{Value, is_absolute};
use super::xml::{self, Element};
use super::{Dialect, ListError, counting, path, text};
use crate::model::{ExportGame, Field, MediaType};
use crate::paths::file_stem;
use crate::rules::Target;
use crate::write::shown;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

#[cfg(test)]
mod tests;

const NEW_LIST: &str = "<?xml version=\"1.0\"?>\n<gameList>\n</gameList>\n";

/// Set on the device while playing, so a value that is there wins over the vault's.
const DEVICE_FIELDS: [Field; 4] =
    [Field::Favorite, Field::PlayCount, Field::PlayTime, Field::LastPlayed];

/// The list of one system folder with these games in it.
///
/// Only the tags named in the target's rules change, and only for games in `games`. A field
/// that is missing there stays as it is in the list, and an empty one is cleared. When nothing
/// changes, the result is `existing`, byte for byte.
pub fn render(
    target: &Target,
    folder: &str,
    games: &[&ExportGame],
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, ListError> {
    let dialect = Dialect::of(&target.product);
    let updates: Vec<_> = games.iter().map(|game| update(target, dialect, folder, game)).collect();
    merge(existing, folder, &updates, dialect)
}

/// What we want to be in the list for one game.
struct Update<'a> {
    /// Relative to the system folder.
    file: &'a str,
    /// Tag, field and the vault's value.
    fields: Vec<(&'a str, Field, &'a str)>,
    /// Tag and path relative to the system folder.
    media: Vec<(&'a str, Cow<'a, str>)>,
}

fn update<'a>(
    target: &'a Target,
    dialect: &Dialect,
    folder: &str,
    game: &'a ExportGame,
) -> Update<'a> {
    let file = shown(target, &game.entry).path;
    let fields = target
        .fields
        .iter()
        .filter(|(_, rule)| rule.file.is_none())
        .filter_map(|(field, rule)| Some((rule.name.as_str(), *field, game.fields.get(field)?)))
        .map(|(tag, field, value)| (tag, field, value.as_str()))
        .collect();
    let moved = game.moved.games.clone();
    let roms = moved.unwrap_or_else(|| target.roms.path.replace("{folder}", folder));
    // Pictures outside the games' folder only get in when the card's settings put them there.
    let below = |path: &'a str| match path.strip_prefix(&roms).and_then(|p| p.strip_prefix('/')) {
        Some(below) => Some(Cow::Borrowed(below)),
        None if game.moved.pictures.is_some() => {
            Some(Cow::Owned("../".repeat(roms.split('/').count()) + path))
        }
        None => None,
    };
    let media = game
        .media
        .iter()
        .filter_map(|(kind, path)| Some((slot(target, *kind, path)?, below(path)?)))
        .filter(|(tag, _)| dialect.media.contains(tag))
        .collect();
    Update { file, fields, media }
}

/// The slot a written picture belongs to. One kind can fill several slots, and then the
/// path tells them apart.
fn slot<'a>(target: &'a Target, kind: MediaType, path: &str) -> Option<&'a str> {
    let mut slots = target.media.iter().filter(|slot| slot.from.contains(&kind));
    let first = slots.clone().next()?;
    Some(&slots.find(|slot| fits(&slot.path, path)).unwrap_or(first).name)
}

/// Whether a path can come from a pattern such as `roms/{folder}/images/{stem}-thumb.{ext}`.
fn fits(pattern: &str, path: &str) -> bool {
    let mut fixed = pattern.split('{').map(|part| part.split_once('}').map_or(part, |p| p.1));
    let Some(mut rest) = fixed.next().and_then(|start| path.strip_prefix(start)) else {
        return false;
    };
    fixed.all(|part| match rest.rfind(part) {
        // `{stem}` can itself contain the next fixed part, so take the last one that is left.
        Some(at) if !part.is_empty() => {
            rest = &rest[at + part.len()..];
            true
        }
        _ => part.is_empty(),
    })
}

fn merge(
    existing: Option<&[u8]>,
    folder: &str,
    updates: &[Update],
    dialect: &Dialect,
) -> Result<Vec<u8>, ListError> {
    let existing = existing.filter(|bytes| !bytes.trim_ascii().is_empty());
    let list = Document::parse(existing.unwrap_or(NEW_LIST.as_bytes()), folder, dialect)?;
    let mut edits = Vec::new();
    let mut added = String::new();
    let mut seen = HashSet::new();
    for update in updates.iter().filter(|update| seen.insert(update.file)) {
        match list.find("game", update.file) {
            Some(game) => list.change(game, update, &mut edits),
            None => added += &list.new_game(update),
        }
    }
    list.append(added, &mut edits);
    let mut merged = list.with(edits);
    if dialect.size_must_change
        && existing.is_some_and(|old| old != merged && old.len() == merged.len())
    {
        merged.push(b'\n');
    }
    Ok(merged)
}

/// Batocera, KNULLI and their relatives save edits as small lists in `recovery/<system>/`
/// until they are closed cleanly. This puts them into the list, as the program does at its
/// next start. It ignores edits made for a list of another size, and broken files.
pub fn with_pending_edits(
    list: &[u8],
    pending: &[&[u8]],
    folder: &str,
    dialect: &Dialect,
) -> Result<Vec<u8>, ListError> {
    let size = list.len().to_string();
    let list = Document::parse(list, folder, dialect)?;
    let mut edits = Vec::new();
    let mut added = String::new();
    for pending in pending {
        let Ok(pending) = Document::parse(pending, folder, dialect) else { continue };
        let for_this_list = |root: &&Element| {
            root.attributes.iter().any(|(name, value)| name == "parentHash" && *value == size)
        };
        for entry in pending.top.iter().filter(for_this_list).flat_map(|root| &root.children) {
            let Some(path) = path(pending.text, entry) else { continue };
            let Some(old) = list.find(&entry.name, &dialect.file(&path)) else {
                added += &format!("{}{}", list.space_before_game(), pending.outer(entry));
                continue;
            };
            let counting = counting(list.text, old, dialect);
            for child in entry.children.iter().filter(|child| child.name != "path") {
                match counting.get(child.name.as_str()) {
                    Some(index) => {
                        let place = old.children[*index].outer.clone();
                        edits.push((place, pending.outer(child).into()));
                    }
                    None => list.insert(old, pending.outer(child), &mut edits),
                }
            }
        }
    }
    list.append(added, &mut edits);
    Ok(list.with(edits))
}

/// The list with ES-DE's emulator for the whole console, as the label of one of its commands.
/// ES-DE writes it beside `<gameList>` and also reads it inside. An empty label removes it, so
/// that ES-DE takes its usual one.
pub fn with_alternative_emulator(list: &[u8], label: &str) -> Result<Vec<u8>, ListError> {
    let text = text(list)?;
    let top = xml::elements(text)?;
    let inside = top.iter().filter(|e| e.name == "gameList").flat_map(|e| &e.children);
    let found = top.iter().chain(inside).find(|e| e.name == "alternativeEmulator");
    let element = format!(
        "<alternativeEmulator>\n\t<label>{}</label>\n</alternativeEmulator>",
        xml::escape(label)
    );
    let (place, new) = match found {
        Some(found) if label.is_empty() => {
            let end = found.outer.end + usize::from(text[found.outer.end..].starts_with('\n'));
            (found.outer.start..end, String::new())
        }
        None if label.is_empty() => return Ok(list.to_vec()),
        Some(found) => match found.children.iter().find(|e| e.name == "label") {
            Some(old) if xml::decode(&text[old.inner.clone()]) == label => {
                return Ok(list.to_vec());
            }
            // Also `<label/>`.
            Some(old) => (old.outer.clone(), format!("<label>{}</label>", xml::escape(label))),
            // Also `<alternativeEmulator/>`.
            None => (found.outer.clone(), element),
        },
        None => {
            let list = top.iter().find(|e| e.name == "gameList").ok_or(ListError::NoList)?;
            let at = list.outer.start;
            (at..at, element + "\n")
        }
    };
    let start = list.len() - text.len();
    let mut out = list[..start + place.start].to_vec();
    out.extend_from_slice(new.as_bytes());
    out.extend_from_slice(&list[start + place.end..]);
    Ok(out)
}

type Edit = (Range<usize>, String);

struct Document<'a> {
    bytes: &'a [u8],
    text: &'a str,
    dialect: &'a Dialect,
    top: Vec<Element>,
    /// The `<gameList>` in `top` that takes new games.
    list: usize,
    /// Position in `top` and in its children, by element name and file.
    entries: HashMap<(String, String), (usize, usize)>,
}

impl<'a> Document<'a> {
    fn parse(bytes: &'a [u8], folder: &str, dialect: &'a Dialect) -> Result<Self, ListError> {
        let text = text(bytes)?;
        let top = xml::elements(text)?;
        let list = top.iter().position(|e| e.name == "gameList").ok_or(ListError::NoList)?;
        let system = format!("/{folder}/");
        let mut entries = HashMap::new();
        let mut absolute = HashMap::new();
        for (t, root) in top.iter().enumerate().filter(|(_, root)| root.name == "gameList") {
            for (c, entry) in root.children.iter().enumerate() {
                let Some(path) = path(text, entry) else { continue };
                let file = dialect.file(&path);
                if is_absolute(&file) {
                    // The device's own root isn't known here, but the system folder is.
                    for (at, _) in file.match_indices(&system) {
                        let below = file[at + system.len()..].to_string();
                        absolute.insert((entry.name.clone(), below), (t, c));
                    }
                }
                // The program reads from top to bottom, so the last entry for a file counts.
                entries.insert((entry.name.clone(), file), (t, c));
            }
        }
        for (key, place) in absolute {
            entries.entry(key).or_insert(place);
        }
        Ok(Document { bytes, text, dialect, top, list, entries })
    }

    fn find(&self, name: &str, file: &str) -> Option<&Element> {
        let (t, c) = self.entries.get(&(name.to_string(), file.to_string()))?;
        Some(&self.top[*t].children[*c])
    }

    fn outer(&self, element: &Element) -> &str {
        &self.text[element.outer.clone()]
    }

    fn change(&self, game: &Element, update: &Update, edits: &mut Vec<Edit>) {
        let counting = counting(self.text, game, self.dialect);
        let current = |tag: &str| counting.get(tag).map(|index| &game.children[*index]);
        for (tag, field, value) in &update.fields {
            let Some(mut new) = self.dialect.encode(*field, value) else { continue };
            if *field == Field::Title && new.is_empty() {
                new = file_stem(update.file).into();
            }
            let Some(element) = current(tag) else {
                if !new.is_empty() {
                    self.insert(game, &node(tag, &new), edits);
                }
                continue;
            };
            let raw = xml::decode(&self.text[element.inner.clone()]);
            let old = self.dialect.decode(*field, &raw);
            let from_device = DEVICE_FIELDS.contains(field) && matches!(old, Value::Known(_));
            let same = raw == new || old == Value::Known(value.to_string());
            if from_device || same || new.is_empty() && old == Value::NotKnown {
                continue;
            }
            if new.is_empty() {
                for element in game.children.iter().filter(|child| child.name == *tag) {
                    let space = space_before(&self.text[..element.outer.start]).len();
                    edits.push((element.outer.start - space..element.outer.end, String::new()));
                }
            } else {
                edits.push(self.set(element, &new));
            }
        }
        for (tag, path) in &update.media {
            match current(tag) {
                None => self.insert(game, &node(tag, &format!("./{path}")), edits),
                Some(element) => {
                    let old = xml::decode(&self.text[element.inner.clone()]);
                    if self.dialect.file(&old) != *path {
                        edits.push(self.set(element, &format!("./{path}")));
                    }
                }
            }
        }
    }

    fn set(&self, element: &Element, value: &str) -> Edit {
        let Range { start, end } = element.inner;
        if start == element.outer.end {
            // `<name/>`
            (start - 2..end, format!(">{}</{}>", xml::escape(value), element.name))
        } else {
            (start..end, xml::escape(value))
        }
    }

    /// Adds a child to an entry, laid out like the ones it has.
    fn insert(&self, entry: &Element, child: &str, edits: &mut Vec<Edit>) {
        let at = entry.children.last().map_or(entry.inner.start, |last| last.outer.end);
        edits.push((at..at, format!("{}{child}", self.space_inside(entry).unwrap_or_default())));
    }

    fn new_game(&self, update: &Update) -> String {
        let outer = self.space_before_game();
        let sibling = self.top[self.list].children.iter().find(|e| e.name == "game");
        let inner = sibling.and_then(|game| self.space_inside(game));
        let inner = inner.map_or_else(|| format!("{outer}\t"), str::to_string);

        let mut game = format!("{outer}<game>");
        let mut add = |tag: &str, value: &str| game += &format!("{inner}{}", node(tag, value));
        add("path", &format!("./{}", update.file));
        // Allium refuses a whole list when one game has no name.
        if !update
            .fields
            .iter()
            .any(|(_, field, value)| *field == Field::Title && !value.is_empty())
        {
            add("name", file_stem(update.file));
        }
        for (tag, field, value) in &update.fields {
            match self.dialect.encode(*field, value) {
                Some(value) if !value.is_empty() => add(tag, &value),
                _ => {}
            }
        }
        for (tag, path) in &update.media {
            add(tag, &format!("./{path}"));
        }
        game + outer + "</game>"
    }

    /// Adds finished entries at the end of the list.
    fn append(&self, entries: String, edits: &mut Vec<Edit>) {
        if entries.is_empty() {
            return;
        }
        let list = &self.top[self.list];
        if list.inner.start == list.outer.end {
            let at = list.outer.end;
            edits.push((at - 2..at, format!(">{entries}\n</gameList>")));
        } else {
            let at = list.children.last().map_or(list.inner.start, |last| last.outer.end);
            let end = if list.inner.is_empty() { "\n" } else { "" };
            edits.push((at..at, entries + end));
        }
    }

    fn space_before_game(&self) -> &str {
        self.space_inside(&self.top[self.list]).unwrap_or("\n\t")
    }

    /// Line break and indentation of the first child.
    fn space_inside(&self, element: &Element) -> Option<&str> {
        let first = element.children.first()?;
        Some(space_before(&self.text[element.inner.start..first.outer.start]))
    }

    fn with(&self, mut edits: Vec<Edit>) -> Vec<u8> {
        edits.sort_by_key(|(place, _)| place.start);
        let mark = self.bytes.len() - self.text.len();
        let mut out = self.bytes[..mark].to_vec();
        let mut done = 0;
        for (place, new) in edits {
            // Two changes of the same place can't both be right. The first one stays.
            if place.start >= done {
                out.extend_from_slice(&self.bytes[mark + done..mark + place.start]);
                out.extend_from_slice(new.as_bytes());
                done = place.end;
            }
        }
        out.extend_from_slice(&self.bytes[mark + done..]);
        out
    }
}

fn node(tag: &str, value: &str) -> String {
    format!("<{tag}>{}</{tag}>", xml::escape(value))
}

fn space_before(text: &str) -> &str {
    &text[text.trim_end().len()..]
}
