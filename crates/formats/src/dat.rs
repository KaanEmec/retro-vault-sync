//! DAT files, in the shapes collectors have: Logiqx XML (also `mame -listxml` and
//! MAME software lists) and clrmamepro text. A DAT is untrusted input.

use quick_xml::events::{BytesStart, Event};
use std::io::BufRead;

/// A full `mame -listxml` is about 300 MB.
const MAX_BYTES: u64 = 1 << 30;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dat {
    pub header: Header,
    pub games: Vec<Game>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Header {
    pub name: String,
    pub description: String,
    pub version: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    /// No-Intro numbers its games and names parents by number.
    pub id: String,
    pub description: String,
    pub year: String,
    pub manufacturer: String,
    pub serial: String,
    pub cloneof: Option<String>,
    pub romof: Option<String>,
    pub isbios: bool,
    pub isdevice: bool,
    pub runnable: bool,
    pub roms: Vec<Rom>,
    pub disks: Vec<Disk>,
    pub device_refs: Vec<String>,
    /// What else a list says of the game, by its own key: libretro's `genre`, `users`,
    /// `releaseyear`, `developer`, `publisher` and `franchise`, a software list's `publisher`
    /// and MAME's `players`.
    pub details: Vec<(String, String)>,
}

impl Default for Game {
    fn default() -> Self {
        Game {
            name: String::new(),
            id: String::new(),
            description: String::new(),
            year: String::new(),
            manufacturer: String::new(),
            serial: String::new(),
            cloneof: None,
            romof: None,
            isbios: false,
            isdevice: false,
            runnable: true,
            roms: Vec::new(),
            disks: Vec::new(),
            device_refs: Vec::new(),
            details: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rom {
    pub name: String,
    pub size: Option<u64>,
    pub crc32: Option<u32>,
    /// Hashes are lower-case hex, empty when the DAT has none.
    pub md5: String,
    pub sha1: String,
    pub serial: String,
    /// Name of the same file in the parent or BIOS set.
    pub merge: Option<String>,
    pub baddump: bool,
    /// No dump exists, so no collection can hold it.
    pub nodump: bool,
    pub optional: bool,
}

/// A CHD. MAME lists the SHA-1 stored in its header, not the hash of the file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Disk {
    pub name: String,
    pub sha1: String,
    pub merge: Option<String>,
    pub nodump: bool,
}

#[derive(Debug, thiserror::Error)]
#[error("DAT file, byte {at}: {problem}")]
pub struct DatError {
    pub at: u64,
    pub problem: String,
}

pub fn parse(reader: impl BufRead) -> Result<Dat, DatError> {
    let mut games = Vec::new();
    let header = read(reader, |game| games.push(game))?;
    Ok(Dat { header, games })
}

/// Hands over one game at a time, for DATs too large to keep twice.
pub fn read(reader: impl BufRead, each: impl FnMut(Game)) -> Result<Header, DatError> {
    let mut reader = reader.take(MAX_BYTES);
    let start = reader.fill_buf().map_err(|e| error(0, e))?;
    let text = start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start);
    let xml = text.trim_ascii_start().starts_with(b"<");
    let header = if xml { read_xml(&mut reader, each) } else { read_text(&mut reader, each) }?;
    if reader.limit() == 0 {
        return Err(error(MAX_BYTES, "the file is too large"));
    }
    Ok(header)
}

fn error(at: u64, problem: impl std::fmt::Display) -> DatError {
    DatError { at, problem: problem.to_string() }
}

/// One `name value` pair of a game, from either shape.
fn set_game(game: &mut Game, key: &str, value: String) {
    let some = |v: String| (!v.is_empty()).then_some(v);
    match key {
        "name" => game.name = value,
        // libretro-database names a game only in a comment.
        "comment" if game.name.is_empty() => game.name = value,
        "id" => game.id = value,
        "cloneofid" => game.cloneof = game.cloneof.take().or(some(value)),
        "description" => game.description = value,
        "year" => game.year = value,
        "manufacturer" => game.manufacturer = value,
        "serial" => game.serial = value,
        "cloneof" => game.cloneof = some(value),
        "romof" => game.romof = some(value),
        "isbios" => game.isbios = value == "yes",
        "isdevice" => game.isdevice = value == "yes",
        "runnable" => game.runnable = value != "no",
        "genre" | "users" | "releaseyear" | "developer" | "publisher" | "franchise" => {
            game.details.push((key.into(), value));
        }
        _ => {}
    }
}

fn set_rom(rom: &mut Rom, key: &str, value: String) {
    match key {
        "name" => rom.name = value,
        // Software lists write sizes in hex.
        "size" => {
            rom.size = match value.strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16).ok(),
                None => value.parse().ok(),
            }
        }
        "crc" => rom.crc32 = u32::from_str_radix(&value, 16).ok(),
        "md5" => rom.md5 = value.to_ascii_lowercase(),
        "sha1" => rom.sha1 = value.to_ascii_lowercase(),
        "serial" => rom.serial = value,
        "merge" => rom.merge = Some(value),
        "status" | "flags" => {
            rom.baddump = value == "baddump";
            rom.nodump = value == "nodump";
        }
        "optional" => rom.optional = value == "yes",
        _ => {}
    }
}

fn add_disk(game: &mut Game, rom: Rom) {
    let Rom { name, sha1, merge, nodump, .. } = rom;
    game.disks.push(Disk { name, sha1, merge, nodump });
}

#[derive(Default)]
struct Xml {
    header: Header,
    game: Option<Game>,
    open: Vec<String>,
    text: String,
    root: bool,
}

fn read_xml(reader: impl BufRead, mut each: impl FnMut(Game)) -> Result<Header, DatError> {
    let mut xml = quick_xml::Reader::from_reader(reader);
    let mut state = Xml::default();
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        let event = match xml.read_event_into(&mut buffer) {
            Ok(event) => event,
            Err(e) => return Err(error(xml.error_position(), e)),
        };
        match event {
            Event::Start(tag) => {
                state.start(&tag).map_err(|e| error(xml.buffer_position(), e))?;
            }
            Event::Empty(tag) => {
                state.start(&tag).map_err(|e| error(xml.buffer_position(), e))?;
                state.end(&mut each);
            }
            Event::End(_) => state.end(&mut each),
            Event::Text(text) => state.text.push_str(&String::from_utf8_lossy(&text)),
            Event::CData(text) => state.text.push_str(&String::from_utf8_lossy(&text)),
            // No DAT needs entities of its own, and expanding them is how a small file fills
            // memory. Only the five XML entities and character numbers are resolved.
            Event::DocType(doctype) if doctype.windows(8).any(|w| w == b"<!ENTITY") => {
                return Err(error(xml.buffer_position(), "the list declares its own XML entities"));
            }
            Event::GeneralRef(name) => {
                let entity = format!("&{};", String::from_utf8_lossy(&name));
                state.text.push_str(&unescape(entity.as_bytes()));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !state.root || !state.open.is_empty() {
        return Err(error(xml.buffer_position(), "the file ends early or is not a DAT"));
    }
    Ok(state.header)
}

fn unescape(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    match quick_xml::escape::unescape(&text) {
        Ok(plain) => plain.into_owned(),
        Err(_) => text.into_owned(),
    }
}

fn attributes(tag: &BytesStart) -> impl Iterator<Item = (String, String)> {
    tag.attributes()
        .flatten()
        .map(|a| (String::from_utf8_lossy(a.key.as_ref()).into_owned(), unescape(&a.value)))
}

impl Xml {
    fn start(&mut self, tag: &BytesStart) -> Result<(), String> {
        let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
        self.text.clear();
        // Deeper than any DAT goes. Stops a file of open tags from filling memory.
        if self.open.len() > 8 {
            return Err("tags nested too deeply".into());
        }
        if self.open.is_empty() {
            if !matches!(name.as_str(), "datafile" | "mame" | "dat" | "softwarelist") {
                return Err(format!("<{name}> does not start a DAT"));
            }
            self.root = true;
            if let Some((_, build)) = attributes(tag).find(|(key, _)| key == "build") {
                self.header = Header { name: "MAME".into(), version: build, ..Header::default() };
            }
            if name == "softwarelist" {
                for (key, value) in attributes(tag) {
                    match key.as_str() {
                        "name" => self.header.name = value,
                        "description" => self.header.description = value,
                        _ => {}
                    }
                }
            }
        }
        match name.as_str() {
            "game" | "machine" | "software" => {
                let mut game = Game::default();
                for (key, value) in attributes(tag) {
                    set_game(&mut game, &key, value);
                }
                self.game = Some(game);
            }
            "rom" | "disk" => {
                if let Some(game) = &mut self.game {
                    let mut rom = Rom::default();
                    for (key, value) in attributes(tag) {
                        set_rom(&mut rom, &key, value);
                    }
                    if name == "rom" { game.roms.push(rom) } else { add_disk(game, rom) }
                }
            }
            "info" => {
                let mut pairs = attributes(tag);
                if let Some(game) = &mut self.game
                    && pairs.any(|(key, value)| key == "name" && value == "serial")
                    && let Some((_, serial)) = attributes(tag).find(|(key, _)| key == "value")
                {
                    game.serial = serial;
                }
            }
            "input" => {
                if let Some(game) = &mut self.game
                    && let Some((_, players)) = attributes(tag).find(|(key, _)| key == "players")
                {
                    game.details.push(("players".into(), players));
                }
            }
            "device_ref" => {
                if let Some(game) = &mut self.game {
                    game.device_refs.extend(attributes(tag).map(|(_, value)| value));
                }
            }
            _ => {}
        }
        self.open.push(name);
        Ok(())
    }

    fn end(&mut self, each: &mut impl FnMut(Game)) {
        let Some(name) = self.open.pop() else { return };
        let text = std::mem::take(&mut self.text).trim().to_string();
        match self.open.last().map(String::as_str) {
            Some("header") => match name.as_str() {
                "name" => self.header.name = text,
                "description" => self.header.description = text,
                "version" => self.header.version = text,
                "date" => self.header.date = text,
                _ => {}
            },
            Some("game" | "machine" | "software") => {
                if let Some(game) = &mut self.game
                    && matches!(
                        name.as_str(),
                        "description" | "year" | "manufacturer" | "serial" | "publisher"
                    )
                {
                    set_game(game, &name, text);
                }
            }
            _ => {}
        }
        if matches!(name.as_str(), "game" | "machine" | "software")
            && let Some(game) = self.game.take()
        {
            each(game);
        }
    }
}

/// Words and quoted strings of one line. A quoted bracket is text, not structure.
fn words(line: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut rest = line;
    std::iter::from_fn(move || {
        rest = rest.trim_start();
        if rest.is_empty() {
            return None;
        }
        let (word, quoted, after) = match rest.strip_prefix('"') {
            Some(inner) => {
                let (word, after) = inner.split_once('"').unwrap_or((inner, ""));
                (word, true, after)
            }
            None => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (&rest[..end], false, &rest[end..])
            }
        };
        rest = after;
        Some((word, quoted))
    })
}

#[derive(Default)]
struct Text {
    header: Header,
    game: Game,
    rom: Rom,
    blocks: Vec<String>,
    key: Option<String>,
    found: bool,
}

fn read_text(mut reader: impl BufRead, mut each: impl FnMut(Game)) -> Result<Header, DatError> {
    let mut state = Text::default();
    let mut line = Vec::new();
    let mut at = 0;
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line).map_err(|e| error(at, e))?;
        if length == 0 {
            break;
        }
        at += length as u64;
        let text = String::from_utf8_lossy(&line);
        for (word, quoted) in words(text.trim_start_matches('\u{feff}')) {
            state.word(word, quoted, &mut each).map_err(|e| error(at, e))?;
        }
    }
    if !state.found || !state.blocks.is_empty() {
        return Err(error(at, "the file ends early or is not a DAT"));
    }
    Ok(state.header)
}

impl Text {
    fn word(
        &mut self,
        word: &str,
        quoted: bool,
        each: &mut impl FnMut(Game),
    ) -> Result<(), String> {
        match (word, quoted) {
            ("(", false) => {
                let block = self.key.take().ok_or("a bracket without a name")?;
                if self.blocks.is_empty() {
                    self.game = Game { isbios: block == "resource", ..Game::default() };
                }
                self.rom = Rom::default();
                self.blocks.push(block);
                // Deeper than any DAT goes. Stops a file of brackets from filling memory.
                if self.blocks.len() > 8 {
                    return Err("too many brackets".into());
                }
            }
            (")", false) => self.close(each)?,
            _ => match self.key.take() {
                None => self.key = Some(word.to_string()),
                Some(key) => self.pair(&key, word.to_string()),
            },
        }
        Ok(())
    }

    fn pair(&mut self, key: &str, value: String) {
        match (self.blocks.first().map(String::as_str), self.blocks.get(1).map(String::as_str)) {
            (Some("clrmamepro"), None) => match key {
                "name" => self.header.name = value,
                "description" => self.header.description = value,
                "version" => self.header.version = value,
                "date" => self.header.date = value,
                _ => {}
            },
            (Some("game" | "machine" | "resource"), None) => set_game(&mut self.game, key, value),
            (Some(_), Some("rom" | "disk")) => set_rom(&mut self.rom, key, value),
            _ => {}
        }
    }

    fn close(&mut self, each: &mut impl FnMut(Game)) -> Result<(), String> {
        self.key = None;
        let block = self.blocks.pop().ok_or("a bracket too many")?;
        match (block.as_str(), self.blocks.len()) {
            ("rom", 1) => self.game.roms.push(std::mem::take(&mut self.rom)),
            ("disk", 1) => add_disk(&mut self.game, std::mem::take(&mut self.rom)),
            ("game" | "machine" | "resource", 0) => {
                self.found = true;
                each(std::mem::take(&mut self.game));
            }
            ("clrmamepro", 0) => self.found = true,
            _ => {}
        }
        Ok(())
    }
}

/// Reads a support file such as `catver.ini` or `nplayers.ini`, which give details of sets by
/// name. A `set=value` line hands over `(set, section, value)`: `[Category] 1942=Shooter`. A
/// line with a set alone hands over `(set, kind, section)`: `[Shooter] 1942` in `genre.ini`,
/// where `kind` names the file. Returns the first comment, which names the version.
pub fn read_support(
    reader: impl BufRead,
    kind: &str,
    mut each: impl FnMut(&str, &str, &str),
) -> Result<String, DatError> {
    let mut reader = reader.take(MAX_BYTES);
    let (mut version, mut section, mut found) = (None, None::<String>, false);
    let (mut line, mut at) = (Vec::new(), 0);
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line).map_err(|e| error(at, e))?;
        if length == 0 {
            break;
        }
        at += length as u64;
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_start_matches('\u{feff}').trim();
        if let Some(comment) = text.strip_prefix(';') {
            version.get_or_insert_with(|| comment.trim_matches([';', ' ']).to_string());
        } else if let Some(name) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            // The first two say how a frontend shows the file, not anything about a set.
            section = Some(name.trim().to_string())
                .filter(|name| !matches!(name.as_str(), "FOLDER_SETTINGS" | "ROOT_FOLDER"));
        } else if let Some(section) = section.as_deref().filter(|_| !text.is_empty()) {
            match text.split_once('=') {
                Some((set, value)) => each(set.trim(), section, value.trim()),
                None => each(text, kind, section),
            }
            found = true;
        }
    }
    if reader.limit() == 0 {
        return Err(error(MAX_BYTES, "the file is too large"));
    }
    if !found {
        return Err(error(at, "it names no sets"));
    }
    Ok(version.unwrap_or_default())
}

/// The key that a full game name is compared by: the title as
/// [`title_key`](crate::names::title_key) reads it, then everything in its tags.
pub fn name_key(name: &str) -> String {
    let (title, tags) = name.split_at(name.find(['(', '[']).unwrap_or(name.len()));
    let tags = tags.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase);
    format!("{}|{}", crate::names::title_key(title), tags.collect::<String>())
}

#[cfg(test)]
mod tests;
