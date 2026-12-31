//! Where every element of a list file starts and ends. The text itself is never rebuilt,
//! so whatever we don't change goes back exactly as it was.

use super::ListError;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::ops::Range;

/// `gameList`, `game`, its fields and one level inside them.
const DEPTH: usize = 4;

pub(crate) struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    /// With its tags.
    pub outer: Range<usize>,
    /// Between its tags. For `<name/>` this is the empty range at the end of `outer`.
    pub inner: Range<usize>,
    pub children: Vec<Element>,
}

/// The top-level elements. Several are fine, because ES-DE writes two.
pub(crate) fn elements(text: &str) -> Result<Vec<Element>, ListError> {
    elements_to(text, DEPTH)
}

/// The same down to this level. Deeper elements stay plain text.
pub(crate) fn elements_to(text: &str, most: usize) -> Result<Vec<Element>, ListError> {
    let mut reader = Reader::from_str(text);
    // Onion's own generator writes a bare `&`.
    reader.config_mut().allow_dangling_amp = true;

    let mut top = Vec::new();
    let mut open: Vec<Element> = Vec::new();
    let mut depth = 0;
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|e| ListError::broken(text, reader.error_position() as usize, &e))?;
        let end = reader.buffer_position() as usize;
        let closed = match event {
            Event::Start(tag) => {
                depth += 1;
                if depth <= most {
                    open.push(element(&tag, start..end));
                }
                None
            }
            Event::Empty(tag) if depth < most => Some(element(&tag, start..end)),
            Event::End(_) => {
                depth -= 1;
                if depth < most { open.pop() } else { None }.map(|mut element| {
                    element.inner.end = start;
                    element.outer.end = end;
                    element
                })
            }
            Event::Eof if depth > 0 => {
                return Err(ListError::broken(text, text.len(), &"the file ends too early"));
            }
            Event::Eof => return Ok(top),
            _ => None,
        };
        if let Some(element) = closed {
            open.last_mut().map_or(&mut top, |parent| &mut parent.children).push(element);
        }
    }
}

fn element(tag: &BytesStart, at: Range<usize>) -> Element {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Element {
        name: text(tag.name().as_ref()),
        attributes: tag
            .attributes()
            .with_checks(false)
            .flatten()
            .map(|a| (text(a.key.as_ref()), decode(&text(&a.value))))
            .collect(),
        inner: at.end..at.end,
        outer: at,
        children: Vec::new(),
    }
}

/// Plain text of an element without children. Only the five built-in entities and character
/// numbers are replaced. Anything else, such as an entity from a DTD, stays as it is written.
pub(crate) fn decode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find(['&', '<']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((text, tail)) = between(rest, "<![CDATA[", "]]>") {
            out.push_str(text);
            rest = tail;
        } else if let Some((_, tail)) = between(rest, "<!--", "-->") {
            rest = tail;
        } else if let Some((character, tail)) = entity(rest) {
            out.push(character);
            rest = tail;
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out + rest
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<(&'a str, &'a str)> {
    text.strip_prefix(open)?.split_once(close)
}

fn entity(text: &str) -> Option<(char, &str)> {
    // The longest valid one is `&#x10FFFF;`. The limit keeps a text full of `&` fast.
    let end = text.bytes().take(12).position(|b| b == b';')?;
    let name = text.get(1..end)?;
    let character = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    };
    Some((character, &text[end + 1..]))
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
