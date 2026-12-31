//! One XML file of LaunchBox: flat records below `<LaunchBox>`. Every change replaces a small
//! piece of the text, so whatever isn't changed goes back byte for byte.

use crate::gamelist::xml::{self, Element};
use std::ops::Range;

/// As LaunchBox writes a file: no encoding in the first line, and no line break at the end.
const NEW: &str = "<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n</LaunchBox>";

/// The byte order mark that some editors put before the text.
const MARK: char = '\u{feff}';

pub(crate) struct Document {
    text: String,
    has_mark: bool,
    root: Element,
    edits: Vec<(Range<usize>, String)>,
    added: String,
}

/// The place of one record in a file, and its elements in order.
pub(crate) struct Record {
    pub name: String,
    values: Vec<Value>,
}

struct Value {
    name: String,
    text: String,
    /// With its tags.
    place: Range<usize>,
}

impl Record {
    /// The text of an element, or nothing when it isn't there.
    pub fn get(&self, name: &str) -> &str {
        self.value(name).map_or("", |value| &value.text)
    }

    /// Whether it has nothing else, as in a row that an export added.
    pub fn has_only(&self, name: &str) -> bool {
        self.values.iter().all(|value| value.name == name)
    }

    pub fn is(&self, name: &str) -> bool {
        self.get(name).trim().eq_ignore_ascii_case("true")
    }

    fn value(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|value| value.name == name)
    }
}

impl Document {
    /// Without `bytes` a new file. `None` when they aren't a file of LaunchBox.
    pub fn parse(bytes: Option<Vec<u8>>) -> Option<Document> {
        let bytes = bytes.filter(|bytes| !bytes.trim_ascii().is_empty());
        let mut text =
            bytes.map_or(Some(NEW.to_string()), |bytes| String::from_utf8(bytes).ok())?;
        let has_mark = text.starts_with(MARK);
        if has_mark {
            text.drain(..MARK.len_utf8());
        }
        // Its other letters would be read wrong, and written so.
        if !is_utf8(&text) {
            return None;
        }
        // Only the records. A large platform has millions of elements in them.
        let top = xml::elements_to(&text, 2).ok()?;
        let root = top.into_iter().find(|element| element.name == "LaunchBox")?;
        Some(Document { text, has_mark, root, edits: Vec::new(), added: String::new() })
    }

    pub fn len(&self) -> usize {
        self.root.children.len()
    }

    pub fn records(&self) -> impl Iterator<Item = Record> {
        (0..self.len()).map(|at| self.record(at))
    }

    pub fn record(&self, at: usize) -> Record {
        let Element { name, outer, .. } = &self.root.children[at];
        let text = &self.text[outer.clone()];
        // The whole file was read without an error before.
        let inside = xml::elements_to(text, 2).unwrap_or_default();
        let values = inside.into_iter().flat_map(|record| record.children).map(|child| Value {
            text: xml::decode(&text[child.inner.clone()]),
            place: outer.start + child.outer.start..outer.start + child.outer.end,
            name: child.name,
        });
        Record { name: name.clone(), values: values.collect() }
    }

    /// Changes one element of a record, or adds it at the end. An empty value takes it away.
    pub fn set(&mut self, at: usize, record: &Record, name: &str, value: &str) {
        match record.value(name) {
            Some(old) if value.is_empty() => {
                let space = space_before(&self.text[..old.place.start]).len();
                self.edits.push((old.place.start - space..old.place.end, String::new()));
            }
            Some(old) => self.edits.push((old.place.clone(), node(name, value))),
            None if value.is_empty() => {}
            None => {
                let outer = &self.root.children[at].outer;
                let first = record.values.first().map(|first| first.place.start);
                let space = first.map(|first| space_before(&self.text[outer.start..first]));
                let node = format!("{}{}", space.unwrap_or_default(), node(name, value));
                match record.values.last() {
                    Some(last) => self.edits.push((last.place.end..last.place.end, node)),
                    // `<Game />` has nothing that anyone could lose.
                    None => {
                        let name = &record.name;
                        self.edits.push((outer.clone(), format!("<{name}>{node}</{name}>")));
                    }
                }
            }
        }
    }

    /// Adds a record at the end, laid out like the others. Empty values are left out.
    pub fn add(&mut self, name: &str, values: &[(&str, &str)]) {
        let first = self.text.split_once('\n').map(|(first, _)| first);
        let line = if first.is_none_or(|first| first.ends_with('\r')) { "\r\n" } else { "\n" };
        self.added += &format!("{line}  <{name}>");
        for (name, value) in values.iter().filter(|(_, value)| !value.is_empty()) {
            self.added += &format!("{line}    {}", node(name, value));
        }
        self.added += &format!("{line}  </{name}>");
    }

    pub fn is_changed(&self) -> bool {
        !self.edits.is_empty() || !self.added.is_empty()
    }

    /// The file with all changes. Without any it is the same, byte for byte.
    pub fn finish(mut self) -> Vec<u8> {
        if !self.added.is_empty() {
            let Range { start, end } = self.root.inner;
            let added = std::mem::take(&mut self.added);
            match self.root.children.last() {
                Some(last) => self.edits.push((last.outer.end..last.outer.end, added)),
                None if start == self.root.outer.end => {
                    // `<LaunchBox />`
                    let whole = format!("<LaunchBox>{added}\r\n</LaunchBox>");
                    self.edits.push((self.root.outer.clone(), whole));
                }
                None => {
                    let space = if start == end { "\r\n" } else { "" };
                    self.edits.push((start..start, added + space));
                }
            }
        }
        self.edits.sort_by_key(|(place, _)| place.start);
        let mut out = String::with_capacity(self.text.len());
        out.extend(self.has_mark.then_some(MARK));
        let mut done = 0;
        for (place, new) in self.edits {
            out += &self.text[done..place.start];
            out += &new;
            done = place.end;
        }
        out += &self.text[done..];
        out.into_bytes()
    }
}

/// Whether the first line says so, or says nothing.
fn is_utf8(text: &str) -> bool {
    let line = text.strip_prefix("<?xml").and_then(|text| text.split_once("?>"));
    let said = line.and_then(|(line, _)| line.split_once("encoding"));
    let said = said.map(|(_, said)| said.trim_matches(|c: char| c == '=' || c.is_whitespace()));
    said.is_none_or(|said| {
        let name = said.get(1..).unwrap_or_default();
        let name = name.split(['"', '\'']).next().unwrap_or_default();
        name.eq_ignore_ascii_case("utf-8")
    })
}

fn node(name: &str, value: &str) -> String {
    format!("<{name}>{}</{name}>", xml::escape(value))
}

fn space_before(text: &str) -> &str {
    &text[text.trim_end().len()..]
}
