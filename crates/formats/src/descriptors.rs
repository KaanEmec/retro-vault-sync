//! Files that point at other files: M3U playlists, CUE, GDI, CCD and MDS.
//!
//! [`parse`] gives the references in order. [`rewrite`] replaces only the
//! referenced names and keeps every other byte: line ends, comments, encoding.
//! Nothing here touches the file system, so a playlist that names itself or a
//! missing track is for the caller to find.

mod mds;
pub(crate) mod text;

#[cfg(test)]
mod tests;

use std::ops::Range;
use text::Text;

/// Far above any real descriptor. A larger file is not one.
const MAX_BYTES: usize = 4 << 20;
const MAX_REFERENCES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    M3u,
    Cue,
    Gdi,
    Ccd,
    Mds,
}

pub fn kind_of(file_name: &str) -> Option<Kind> {
    let (_, extension) = file_name.rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "m3u" | "m3u8" => Kind::M3u,
        "cue" => Kind::Cue,
        "gdi" => Kind::Gdi,
        "ccd" => Kind::Ccd,
        "mds" => Kind::Mds,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A playlist line: usually a disc.
    Entry,
    /// A file of a CUE or GDI that holds tracks.
    Track,
    /// The sector data beside a CCD or MDS.
    Image,
    /// The subchannel data beside a CCD. Many images have none.
    Subchannel,
    CdText,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub number: u32,
    /// As written in a CUE, such as `MODE2/2352`. For a GDI `AUDIO/2352` or
    /// `DATA/2048`.
    pub mode: String,
    /// CUE `INDEX` lines as number and position in frames (75 a second).
    pub indexes: Vec<(u32, u32)>,
    /// GDI start sector.
    pub start: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The file meant, as written, with its own separators.
    pub name: String,
    pub role: Role,
    /// Text after `|` in a playlist line: a disk label or an option.
    pub label: Option<String>,
    pub tracks: Vec<Track>,
    /// Where the name stands in the decoded text or MDS bytes. Empty for a
    /// name the descriptor only implies.
    span: Range<usize>,
}

impl Reference {
    fn new(name: impl Into<String>, role: Role, span: Range<usize>) -> Reference {
        Reference { name: name.into(), role, label: None, tracks: Vec::new(), span }
    }

    /// The name with `/`. Playlists written on Windows use `\`.
    pub fn path(&self) -> String {
        self.name.replace('\\', "/")
    }

    /// A path of another computer, which only a mapping can resolve.
    pub fn is_absolute(&self) -> bool {
        let path = self.path();
        path.starts_with('/') || path.as_bytes().get(1) == Some(&b':')
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("too large to be a descriptor")]
    TooLarge,
    #[error("line {line}: {problem}")]
    Line { line: usize, problem: &'static str },
    #[error("{0}")]
    Malformed(&'static str),
    #[error("the name {0:?} can't be written into this file")]
    Unwritable(String),
}

/// The files a descriptor needs, in its order. `file_name` is the descriptor's
/// own name, which CCD and MDS companions share.
pub fn parse(kind: Kind, file_name: &str, bytes: &[u8]) -> Result<Vec<Reference>, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let stem = file_name.rsplit_once('.').map_or(file_name, |s| s.0);
    let references = match kind {
        Kind::M3u => playlist(&Text::decode(bytes).text)?,
        Kind::Cue => cue(&Text::decode(bytes).text)?,
        Kind::Gdi => gdi(&Text::decode(bytes).text)?,
        Kind::Ccd => ccd(&Text::decode(bytes).text, file_name, stem)?,
        Kind::Mds => mds::parse(bytes, stem)?,
    };
    match references.len() > MAX_REFERENCES {
        true => Err(Error::TooLarge),
        false => Ok(references),
    }
}

/// Copies a descriptor with new names. `new_name` is asked for every name that
/// is written in the file, and `None` keeps it. A CCD writes none, and the
/// `*.mdf` of an MDS follows the descriptor's own name, so it is not asked for.
/// New names use `/`, and get `\` where the old name did.
pub fn rewrite(
    kind: Kind,
    bytes: &[u8],
    mut new_name: impl FnMut(&Reference) -> Option<String>,
) -> Result<Vec<u8>, Error> {
    // The descriptor's own name only affects implied names, which are skipped.
    let mut references = parse(kind, "", bytes)?;
    references.sort_by_key(|r| r.span.start);
    if kind == Kind::Mds {
        return mds::rewrite(bytes, &references, new_name);
    }
    let decoded = Text::decode(bytes);
    let mut changes = Vec::new();
    for reference in references.iter().filter(|r| !r.span.is_empty()) {
        let Some(mut name) = new_name(reference).filter(|n| *n != reference.name) else {
            continue;
        };
        if name.is_empty() || name.chars().any(|c| c.is_control()) {
            return Err(Error::Unwritable(name));
        }
        if reference.name.contains('\\') {
            name = name.replace('/', "\\");
        }
        let quoted = decoded.text[..reference.span.start].ends_with('"');
        match kind {
            Kind::M3u if name.starts_with('#') || name.contains('|') => {
                return Err(Error::Unwritable(name));
            }
            Kind::Cue | Kind::Gdi if name.contains('"') => return Err(Error::Unwritable(name)),
            Kind::Cue | Kind::Gdi if !quoted && name.contains(char::is_whitespace) => {
                name = format!("\"{name}\"");
            }
            _ => {}
        }
        changes.push((reference.span.clone(), name));
    }
    decoded.splice(bytes, &changes)
}

/// Lines with their position in the text, for any line end.
fn lines(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let (mut number, mut offset, mut after_return) = (0, 0, false);
    text.split_inclusive(['\n', '\r']).filter_map(move |line| {
        let start = offset;
        offset += line.len();
        // The second half of a `\r\n` is not a line of its own.
        let rest_of_end = after_return && line == "\n";
        after_return = line.ends_with('\r');
        if rest_of_end {
            return None;
        }
        number += 1;
        Some((number, start, line.trim_end_matches(['\n', '\r'])))
    })
}

/// Position of `part` in the text, where `part` is a slice of `line`.
fn span(start: usize, line: &str, part: &str) -> Range<usize> {
    let from = start + (part.as_ptr() as usize - line.as_ptr() as usize);
    from..from + part.len()
}

fn playlist(text: &str) -> Result<Vec<Reference>, Error> {
    let mut references = Vec::new();
    for (_, start, line) in lines(text) {
        // `#EXTM3U`, `#EXTINF` and the cores' own `#SAVEDISK:` are all comments.
        if line.trim_start().starts_with('#') {
            continue;
        }
        let (path, label) = match line.split_once('|') {
            Some((path, label)) => (path.trim(), Some(label.to_string())),
            None => (line.trim(), None),
        };
        if path.is_empty() {
            continue;
        }
        let mut reference = Reference::new(path, Role::Entry, span(start, line, path));
        reference.label = label;
        references.push(reference);
        if references.len() > MAX_REFERENCES {
            return Err(Error::TooLarge);
        }
    }
    Ok(references)
}

/// The first word of a line, and the rest.
fn word(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    (&line[..end], line[end..].trim_start())
}

/// A file name in quotes, or bare up to `after` trailing words.
fn file_name(rest: &str, after: usize) -> Option<&str> {
    let name = match rest.strip_prefix('"') {
        Some(quoted) => &quoted[..quoted.rfind('"')?],
        None => {
            // Bare names may hold spaces, so count words from the end.
            let mut name = rest.trim_end();
            for _ in 0..after {
                name = name[..name.rfind(char::is_whitespace)?].trim_end();
            }
            name
        }
    };
    (!name.is_empty()).then_some(name)
}

fn cue(text: &str) -> Result<Vec<Reference>, Error> {
    let mut references: Vec<Reference> = Vec::new();
    // Indexes into `references`, so that hostile sheets cost no searching.
    let (mut file, mut with_track) = (None::<usize>, None::<usize>);
    for (line_number, start, line) in lines(text) {
        let error = |problem| Error::Line { line: line_number, problem };
        let (command, rest) = word(line);
        let command = command.to_ascii_uppercase();
        match command.as_str() {
            "FILE" | "CDTEXTFILE" => {
                let is_file = command == "FILE";
                // The file type after a bare name may be left out.
                let typed = rest.split_whitespace().last().is_some_and(|last| {
                    ["BINARY", "MOTOROLA", "WAVE", "MP3", "AIFF"]
                        .iter()
                        .any(|t| last.eq_ignore_ascii_case(t))
                });
                let after = usize::from(is_file && typed);
                let name = file_name(rest, after).ok_or_else(|| error("no file name"))?;
                let role = if is_file { Role::Track } else { Role::CdText };
                if is_file {
                    file = Some(references.len());
                }
                references.push(Reference::new(name, role, span(start, line, name)));
                if references.len() > MAX_REFERENCES {
                    return Err(Error::TooLarge);
                }
            }
            "TRACK" => {
                let (number, mode) = word(rest);
                let number = number.parse().map_err(|_| error("no track number"))?;
                let file = file.ok_or_else(|| error("TRACK before FILE"))?;
                with_track = Some(file);
                references[file].tracks.push(Track {
                    number,
                    mode: mode.trim_end().to_ascii_uppercase(),
                    indexes: Vec::new(),
                    start: None,
                });
            }
            "INDEX" => {
                let (number, time) = word(rest);
                let index = number.parse().ok().zip(frames(time.trim_end()));
                let index = index.ok_or_else(|| error("unreadable INDEX"))?;
                // A track may continue in the next FILE after its INDEX 00.
                let track = with_track.and_then(|i| references[i].tracks.last_mut());
                track.ok_or_else(|| error("INDEX before TRACK"))?.indexes.push(index);
            }
            _ => {}
        }
    }
    Ok(references)
}

/// `mm:ss:ff` in frames.
fn frames(time: &str) -> Option<u32> {
    let mut parts = time.split(':').map(|p| p.parse::<u32>().ok());
    let (minutes, seconds, frames) = (parts.next()??, parts.next()??, parts.next()??);
    let valid = parts.next().is_none() && minutes < 1000 && seconds < 60 && frames < 75;
    valid.then(|| (minutes * 60 + seconds) * 75 + frames)
}

/// A count, then `number start type sector-size file offset` for each track.
fn gdi(text: &str) -> Result<Vec<Reference>, Error> {
    let mut lines = lines(text).filter(|l| !l.2.trim().is_empty());
    let count: usize = lines
        .next()
        .and_then(|l| l.2.trim().parse().ok())
        .ok_or(Error::Malformed("no track count"))?;
    let mut references = Vec::new();
    for (line_number, start, line) in lines {
        let error = Error::Line { line: line_number, problem: "not a track line" };
        let mut numbers = [0u32; 4];
        let mut rest = line;
        for number in &mut numbers {
            let (next, tail) = word(rest);
            *number = next.parse().map_err(|_| error.clone())?;
            rest = tail;
        }
        let [track, lba, control, sector] = numbers;
        let name = file_name(rest, 1).ok_or_else(|| error.clone())?;
        let mut reference = Reference::new(name, Role::Track, span(start, line, name));
        let kind = if control == 0 { "AUDIO" } else { "DATA" };
        reference.tracks.push(Track {
            number: track,
            mode: format!("{kind}/{sector}"),
            indexes: Vec::new(),
            start: Some(lba),
        });
        references.push(reference);
        if references.len() > MAX_REFERENCES {
            return Err(Error::TooLarge);
        }
    }
    match references.len() == count {
        true => Ok(references),
        false => Err(Error::Malformed("the track count doesn't match the lines")),
    }
}

/// A CloneCD sheet describes the disc and names no file: its data lies beside
/// it under the same name.
fn ccd(text: &str, file_name: &str, stem: &str) -> Result<Vec<Reference>, Error> {
    if !text.trim_start().starts_with("[CloneCD]") {
        return Err(Error::Malformed("not a CloneCD sheet"));
    }
    let upper = file_name.ends_with(".CCD");
    let companion = |extension: &str, role| {
        let extension = match upper {
            true => extension.to_ascii_uppercase(),
            false => extension.to_string(),
        };
        Reference::new(format!("{stem}.{extension}"), role, 0..0)
    };
    Ok(vec![companion("img", Role::Image), companion("sub", Role::Subchannel)])
}
