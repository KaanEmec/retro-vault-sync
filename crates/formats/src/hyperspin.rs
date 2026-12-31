//! The game lists of HyperSpin 1, `Databases/<System>/<System>.xml`. RetroFE reads them as well.
//!
//! An entry names its game by the file name without type. Writing changes single values in the
//! text that is there, so everything else in it survives.

use crate::descriptors::text::Text;
use crate::gamelist::ListError;
use crate::gamelist::xml::{self, Element};
use crate::gamelist::{players, release_date};
use crate::model::{ExportGame, Field, Fields, Note};
use crate::read::note;
use crate::rules::Target;
use crate::write::shown as listed;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

#[cfg(test)]
mod tests;

const TAGS: [(&str, Field); 8] = [
    ("description", Field::Title),
    ("manufacturer", Field::Publisher),
    ("developer", Field::Developer),
    ("year", Field::ReleaseDate),
    ("genre", Field::Genre),
    // An age rating such as `ESRB - E (Everyone)`.
    ("rating", Field::AgeRating),
    ("players", Field::Players),
    ("enabled", Field::Hidden),
];

/// What HyperHQ puts into every entry, in its order. The launcher expects them all.
const ALWAYS: [&str; 8] =
    ["description", "cloneof", "crc", "manufacturer", "year", "genre", "rating", "enabled"];

/// They follow from the title and the file, so there is nothing to keep.
const DERIVED: [&str; 4] = ["name", "@index", "@image", "crc"];

/// The settings of HyperSpin and RocketLauncher.
pub(crate) struct Ini(String);

impl Ini {
    pub fn new(bytes: &[u8]) -> Ini {
        Ini(Text::decode(bytes).text)
    }

    /// Without a section, the key counts wherever it is.
    pub fn value(&self, section: Option<&str>, key: &str) -> Option<String> {
        let mut here = section.is_none();
        for line in self.0.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
                here = section.is_none_or(|section| name.trim().eq_ignore_ascii_case(section));
            } else if here
                && let Some((name, value)) = line.split_once('=')
                && name.trim().eq_ignore_ascii_case(key)
            {
                return Some(value.trim().to_string()).filter(|value| !value.is_empty());
            }
        }
        None
    }

    /// HyperSpin's own setting for the folder of a console's games.
    pub fn own_games(&self) -> Option<String> {
        self.value(Some("exe info"), "rompath")
    }

    /// The same of RocketLauncher, which knows several.
    pub fn rocket_launcher_games(&self) -> Vec<String> {
        let folders = self.value(None, "rom_path").unwrap_or_default();
        let folders = folders.split('|').map(str::trim).filter(|folder| !folder.is_empty());
        folders.map(str::to_string).collect()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct List {
    /// In the order of the wheel.
    pub entries: Vec<Entry>,
    /// How many `&` aren't written as XML asks. They were read as they stand.
    pub repaired: usize,
    /// How many entries have no name. Nothing says which game they are for.
    pub nameless: usize,
    /// The encoding that the list declares, when it needs one that the app can't read. Values
    /// with other letters than A to Z are left out then.
    pub unknown_encoding: Option<String>,
}

impl List {
    /// What the person should know about how the list was read.
    pub(crate) fn notes(&self, path: &Path) -> impl Iterator<Item = Note> {
        let repaired = format!(
            "{} times an & isn't written as XML asks for it. The list was read as if it were.",
            self.repaired
        );
        let nameless = format!(
            "{} entries have no name, so nothing says which game they are for.",
            self.nameless
        );
        let encoding = self.unknown_encoding.as_ref().map(|encoding| {
            let text = format!(
                "This list is written in {encoding}, which the app can't read. Names, titles and details \
                 with other letters than A to Z were left out."
            );
            note("unknown-encoding", path, text)
        });
        [
            (self.repaired > 0).then(|| note("repaired-list", path, repaired)),
            (self.nameless > 0).then(|| note("entry-without-name", path, nameless)),
            encoding,
        ]
        .into_iter()
        .flatten()
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Entry {
    /// File name of the game without its type, and the name of its pictures.
    pub name: String,
    pub fields: Fields,
    /// The text in the list, for `fields` that were converted.
    pub raw: Fields,
    /// Everything else in source order. Attributes start with `@`.
    pub extra: Vec<(String, String)>,
}

pub fn read(bytes: &[u8]) -> Result<List, ListError> {
    let text = Text::decode(bytes).text;
    let top = xml::elements(&text)?;
    menu(&top)?;
    let games: Vec<&Element> =
        top.iter().filter(|element| element.name == "menu").flat_map(games).collect();
    let mut entries: Vec<Entry> = games.iter().filter_map(|game| entry(&text, game)).collect();
    let nameless = games.len() - entries.len();
    let unknown_encoding = unknown_encoding(bytes, &text);
    if unknown_encoding.is_some() {
        entries.retain(|entry| entry.name.is_ascii());
        for entry in &mut entries {
            entry.fields.retain(|_, value| value.is_ascii());
            entry.raw.retain(|_, value| value.is_ascii());
            entry.extra.retain(|(_, value)| value.is_ascii());
        }
    }
    Ok(List { entries, repaired: bare_ampersands(&text), nameless, unknown_encoding })
}

/// The encoding in the first line, when the bytes need it and [`Text::decode`] has read them as
/// something else.
fn unknown_encoding(bytes: &[u8], text: &str) -> Option<String> {
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        return None;
    }
    std::str::from_utf8(bytes).err()?;
    let first_line = text.trim_start().strip_prefix("<?xml")?.split("?>").next()?;
    let (_, value) = first_line.split_once("encoding")?;
    let name = value.split(['"', '\'']).nth(1)?;
    let known = ["utf-8", "us-ascii", "iso-8859-1", "latin1", "windows-1252", "cp1252"];
    (!known.iter().any(|known| name.eq_ignore_ascii_case(known))).then(|| name.to_string())
}

fn menu(top: &[Element]) -> Result<&Element, ListError> {
    top.iter().find(|element| element.name == "menu").ok_or(ListError::NoMenu)
}

fn games(menu: &Element) -> impl Iterator<Item = &Element> {
    menu.children.iter().filter(|element| element.name == "game")
}

fn attribute<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    let found = element.attributes.iter().find(|(key, _)| key == name);
    found.map(|(_, value)| value.as_str())
}

/// An entry without a name starts nothing.
fn entry(text: &str, game: &Element) -> Option<Entry> {
    let name = attribute(game, "name").filter(|name| !name.trim().is_empty())?;
    let mut entry = Entry { name: name.into(), ..Entry::default() };
    let attributes = game.attributes.iter().filter(|(key, _)| key != "name");
    let mut extra: Vec<(String, String)> =
        attributes.map(|(key, value)| (format!("@{key}"), value.clone())).collect();
    for child in &game.children {
        let raw = xml::decode(&text[child.inner.clone()]);
        let field = TAGS.iter().find(|(tag, _)| *tag == child.name).map(|(_, field)| *field);
        match field.filter(|field| !entry.fields.contains_key(field)) {
            Some(field) => match decode(field, &raw) {
                Some(value) => {
                    if raw.trim() != value {
                        entry.raw.insert(field, raw);
                    }
                    entry.fields.insert(field, value);
                }
                None if field == Field::Hidden => {}
                None => extra.push((child.name.clone(), raw)),
            },
            None => extra.push((child.name.clone(), raw)),
        }
    }
    extra.retain(|(name, value)| !value.trim().is_empty() && !DERIVED.contains(&name.as_str()));
    entry.extra = extra;
    Some(entry)
}

/// A value in the vault's form. `None` when there is none, or when it has another form.
fn decode(field: Field, raw: &str) -> Option<String> {
    let raw = raw.trim();
    match field {
        Field::ReleaseDate => release_date(raw),
        Field::Players => players(raw),
        // A shown game says nothing that every other game doesn't.
        Field::Hidden => {
            let off = ["no", "false", "0"].iter().any(|no| raw.eq_ignore_ascii_case(no));
            off.then(|| "true".into())
        }
        _ => Some(raw.to_string()).filter(|value| !value.is_empty()),
    }
}

/// A vault value as the list has it.
fn encode(field: Field, value: &str) -> String {
    match field {
        Field::Hidden => if value == "true" { "No" } else { "Yes" }.into(),
        // The list has a year only.
        Field::ReleaseDate => value.chars().take(4).collect(),
        // Control characters are not allowed in XML, not even as `&#7;`.
        _ => value.replace(|c: char| c.is_control() && !"\n\t".contains(c), ""),
    }
}

/// What the launcher makes of a vault value.
pub(crate) fn shown(field: Field, value: &str) -> Option<String> {
    match field {
        Field::Hidden | Field::Favorite | Field::Description => Some(value.into()),
        _ => decode(field, &encode(field, value)),
    }
}

/// Counts every `&` that starts neither an entity nor a character number.
fn bare_ampersands(text: &str) -> usize {
    let is_name = |name: &str| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
    };
    let mut rest = text;
    let mut found = 0;
    while let Some(at) = rest.find(['&', '<']) {
        rest = &rest[at..];
        let skipped = [("<![CDATA[", "]]>"), ("<!--", "-->")]
            .iter()
            .find_map(|(open, close)| Some(rest.strip_prefix(open)?.split_once(close)?.1));
        if let Some(after) = skipped {
            rest = after;
            continue;
        }
        if rest.starts_with('&') {
            let end = rest.bytes().take(12).position(|b| b == b';');
            let is_entity = end.and_then(|end| rest.get(1..end)).is_some_and(is_name);
            found += usize::from(!is_entity);
        }
        rest = &rest[1..];
    }
    found
}

/// The list of one system with these games in it.
///
/// Only the tags named in the target's rules change, and only for games in `games`. New games
/// go where their title belongs. When nothing changes, the result is `existing`, byte for byte.
pub fn render(
    target: &Target,
    games: &[&ExportGame],
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, ListError> {
    let existing = existing.filter(|bytes| !bytes.trim_ascii().is_empty());
    let system = games.first().map_or("", |game| &game.folder);
    let new = new_list(system);
    let list = Document::parse(existing.unwrap_or(new.as_bytes()))?;
    let mut edits = Vec::new();
    let mut added = Vec::new();
    let mut seen = HashSet::new();
    for game in games {
        let name = listed(target, &game.entry).stem;
        if !seen.insert(name.to_lowercase()) {
            continue;
        }
        match list.find(name) {
            Some(old) => list.change(old, target, game, &mut edits),
            None => added.push((title(name, game), name, *game)),
        }
    }
    list.add(target, added, &mut edits);
    list.with(edits)
}

fn new_list(system: &str) -> String {
    let system = xml::escape(system);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<menu>\n\t<header>\n\t\t\
         <listname>{system}</listname>\n\t\t<lastlistupdate></lastlistupdate>\n\t\t\
         <listversion></listversion>\n\t\t<exporterversion></exporterversion>\n\t</header>\n\
         </menu>\n"
    )
}

fn title<'a>(name: &'a str, game: &'a ExportGame) -> &'a str {
    let title = game.fields.get(&Field::Title).map(String::as_str);
    title.filter(|title| !title.is_empty()).unwrap_or(name)
}

fn by_title(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

type Edit = (Range<usize>, String);

struct Document<'a> {
    bytes: &'a [u8],
    text: Text,
    /// The `<menu>`.
    menu: Element,
    /// Position among the children of the menu, by the name in lower case.
    names: HashMap<String, usize>,
    /// The file can't hold every character as it is.
    only_ascii: bool,
}

impl<'a> Document<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, ListError> {
        let text = Text::decode(bytes);
        // Its names can't be compared with those of the games.
        if unknown_encoding(bytes, &text.text).is_some() {
            return Err(ListError::Encoding);
        }
        let mut top = xml::elements(&text.text)?;
        menu(&top)?;
        // Nobody knows whether HyperSpin reads a second one, so a new entry has no sure place.
        if let Some(second) = top.iter().filter(|element| element.name == "menu").nth(1) {
            return Err(ListError::broken(&text.text, second.outer.start, &"a second <menu>"));
        }
        let at = top.iter().position(|element| element.name == "menu").unwrap_or_default();
        let menu = top.swap_remove(at);
        let mut names = HashMap::new();
        for (index, game) in menu.children.iter().enumerate().filter(|(_, e)| e.name == "game") {
            if let Some(name) = attribute(game, "name") {
                names.entry(name.to_lowercase()).or_insert(index);
            }
        }
        let first_line = text.text.trim_start().split('>').next().unwrap_or_default();
        let other_encoding = first_line.starts_with("<?xml")
            && first_line.contains("encoding")
            && !first_line.to_lowercase().contains("utf-8");
        let only_ascii = other_encoding || std::str::from_utf8(bytes).is_err();
        Ok(Document { bytes, text, menu, names, only_ascii })
    }

    fn find(&self, name: &str) -> Option<&Element> {
        self.names.get(&name.to_lowercase()).map(|index| &self.menu.children[*index])
    }

    fn value(&self, element: &Element) -> String {
        xml::decode(&self.text.text[element.inner.clone()])
    }

    fn change(&self, old: &Element, target: &Target, game: &ExportGame, edits: &mut Vec<Edit>) {
        let space = self.space_inside(old).unwrap_or_default();
        let mut added = String::new();
        for (tag, field, value) in values(target, game) {
            let mut new = encode(field, value);
            if field == Field::Title && new.is_empty() {
                new = listed(target, &game.entry).stem.into();
            }
            let Some(element) = old.children.iter().find(|child| child.name == tag) else {
                // Without the tag a game is shown.
                if !new.is_empty() && (field, new.as_str()) != (Field::Hidden, "Yes") {
                    added += &format!("{space}{}", node(tag, &new));
                }
                continue;
            };
            let raw = self.value(element);
            let same = match field {
                Field::Hidden => decode(field, &raw) == decode(field, &new),
                _ => raw.trim() == new.trim(),
            };
            if !same {
                edits.push(self.set(element, &new));
            }
        }
        if added.is_empty() {
            return;
        }
        let end = old.outer.end;
        edits.push(match old.children.last() {
            Some(last) => (last.outer.end..last.outer.end, added),
            // `<game name="Orbit"/>`
            None if old.inner.start == end => (end - 2..end, format!(">{added}</{}>", old.name)),
            None => (old.inner.start..old.inner.start, added),
        });
    }

    fn set(&self, element: &Element, value: &str) -> Edit {
        let Range { start, end } = element.inner;
        let value = xml::escape(value);
        if start == element.outer.end {
            // `<year/>`
            return (start - 2..end, format!(">{value}</{}>", element.name));
        }
        (start..end, value)
    }

    /// Puts new games between the others, and marks the first game of every letter that no other
    /// game stands for. The launcher jumps to those.
    fn add(
        &self,
        target: &Target,
        mut games: Vec<(&str, &str, &ExportGame)>,
        edits: &mut Vec<Edit>,
    ) {
        if games.is_empty() {
            return;
        }
        games.sort_by(|a, b| by_title(a.0, b.0).then_with(|| a.1.cmp(b.1)));
        let old: Vec<(String, &Element)> = self::games(&self.menu)
            .map(|game| {
                let title = game.children.iter().find(|child| child.name == "description");
                let title = title.map(|title| self.value(title));
                let name = || attribute(game, "name").unwrap_or_default().to_string();
                (title.filter(|title| !title.is_empty()).unwrap_or_else(name), game)
            })
            .collect();
        let marked = old.iter().filter(|(_, game)| attribute(game, "index") == Some("true"));
        let mut letters: HashSet<String> =
            marked.filter_map(|(_, game)| Some(attribute(game, "image")?.to_lowercase())).collect();
        let outer = self.space_inside(&self.menu).unwrap_or("\n\t").to_string();
        let inner = old.first().and_then(|(_, game)| self.space_inside(game));
        let inner = inner.map_or_else(|| format!("{outer}\t"), str::to_string);
        let is_closed = self.menu.inner.start == self.menu.outer.end;
        let last = self.menu.children.last().map_or(self.menu.inner.start, |last| last.outer.end);
        let mut at_end = String::new();
        for (title, name, game) in games {
            let letter = title.chars().next().filter(char::is_ascii_alphanumeric);
            let letter = letter.map(|letter| letter.to_ascii_lowercase().to_string());
            let first = letter.filter(|letter| letters.insert(letter.clone()));
            let new = new_game(target, name, game, first.as_deref(), &outer, &inner);
            let place = old.partition_point(|(other, _)| by_title(other, title).is_le());
            match old.get(place) {
                Some((_, next)) => {
                    let at = next.outer.start;
                    edits.push((at..at, format!("{new}{outer}")));
                }
                None => at_end += &format!("{outer}{new}"),
            }
        }
        if at_end.is_empty() {
            return;
        }
        if is_closed {
            edits.push((last - 2..last, format!(">{at_end}\n</menu>")));
        } else {
            let end = if self.menu.inner.is_empty() { "\n" } else { "" };
            edits.push((last..last, at_end + end));
        }
    }

    /// Line break and indentation of the first child.
    fn space_inside(&self, element: &Element) -> Option<&str> {
        let first = element.children.first()?;
        let before = &self.text.text[element.inner.start..first.outer.start];
        Some(&before[before.trim_end().len()..])
    }

    fn with(&self, mut edits: Vec<Edit>) -> Result<Vec<u8>, ListError> {
        edits.sort_by_key(|(place, _)| place.start);
        if self.only_ascii {
            edits.iter_mut().for_each(|(_, new)| *new = ascii(new));
        }
        self.text.splice(self.bytes, &edits).map_err(|_| ListError::Encoding)
    }
}

/// The tags that the target has for a game, with the vault's values.
fn values<'a>(
    target: &'a Target,
    game: &'a ExportGame,
) -> impl Iterator<Item = (&'a str, Field, &'a str)> {
    let rules = target.fields.iter().filter(|(_, rule)| rule.file.is_none());
    rules.filter_map(|(field, rule)| {
        Some((rule.name.as_str(), *field, game.fields.get(field)?.as_str()))
    })
}

fn new_game(
    target: &Target,
    name: &str,
    game: &ExportGame,
    letter: Option<&str>,
    outer: &str,
    inner: &str,
) -> String {
    let values: Vec<_> = values(target, game).collect();
    let mut text = format!(
        "<game name=\"{}\" index=\"{}\" image=\"{}\">",
        xml::escape(name).replace('"', "&quot;"),
        if letter.is_some() { "true" } else { "" },
        letter.unwrap_or_default(),
    );
    let mut add = |tag: &str, value: &str| text += &format!("{inner}{}", node(tag, value));
    for tag in ALWAYS {
        let value = values.iter().find(|(name, ..)| *name == tag);
        let value = value.map(|(_, field, value)| encode(*field, value));
        match tag {
            "description" => add(tag, &value.filter(|v| !v.is_empty()).unwrap_or(name.into())),
            "enabled" => add(tag, value.as_deref().unwrap_or("Yes")),
            _ => add(tag, &value.unwrap_or_default()),
        }
    }
    for (tag, field, value) in values.iter().filter(|(tag, ..)| !ALWAYS.contains(tag)) {
        let value = encode(*field, value);
        if !value.is_empty() {
            add(tag, &value);
        }
    }
    text + outer + "</game>"
}

fn node(tag: &str, value: &str) -> String {
    format!("<{tag}>{}</{tag}>", xml::escape(value))
}

/// Character numbers mean the same in every encoding.
fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii() { c.to_string() } else { format!("&#{};", u32::from(c)) })
        .collect()
}

/// `favorites.txt` or another list with one name in each line, with these names in it. A name that
/// is there stays, because the person can have chosen it in the launcher. `None` when it can't take
/// a name.
pub(crate) fn add_names(existing: &[u8], names: &[&str]) -> Option<Vec<u8>> {
    let text = Text::decode(existing);
    let mut known: HashSet<String> =
        text.text.lines().map(|line| line.trim().to_lowercase()).collect();
    let line_end = if text.text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new: String =
        if text.text.is_empty() || text.text.ends_with('\n') { "" } else { line_end }.into();
    let start = new.len();
    for name in names.iter().filter(|name| known.insert(name.to_lowercase())) {
        new += &format!("{name}{line_end}");
    }
    if new.len() == start {
        return Some(existing.to_vec());
    }
    let end = text.text.len();
    text.splice(existing, &[(end..end, new)]).ok()
}
