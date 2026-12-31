//! Media Descriptor Sheets (Alcohol 120%): binary, little endian. A header
//! points to session blocks, those to track blocks, and each track block to a
//! footer that points to the name of its data file, often `*.mdf`.

use super::{Error, MAX_REFERENCES, Reference, Role};

const SESSION: usize = 0x18;
const TRACK: usize = 0x50;
const MAX_NAME: usize = 1024;
const WILDCARD: &str = "*.";

fn number<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N], Error> {
    at.checked_add(N)
        .and_then(|end| bytes.get(at..end))
        .and_then(|b| b.try_into().ok())
        .ok_or(Error::Malformed("an offset points outside the file"))
}

fn u16_at(bytes: &[u8], at: usize) -> Result<usize, Error> {
    Ok(u16::from_le_bytes(number(bytes, at)?).into())
}

fn u32_at(bytes: &[u8], at: usize) -> Result<usize, Error> {
    Ok(u32::from_le_bytes(number(bytes, at)?) as usize)
}

struct Name {
    /// Where the string starts and ends, without its terminating zero.
    start: usize,
    end: usize,
    wide: bool,
}

impl Name {
    fn read(bytes: &[u8], footer: usize) -> Result<Name, Error> {
        let start = u32_at(bytes, footer)?;
        let wide = u32_at(bytes, footer.saturating_add(4))? != 0;
        let rest =
            bytes.get(start..).ok_or(Error::Malformed("a file name lies outside the file"))?;
        // Bounds the work when many footers point into a huge file.
        let rest = &rest[..rest.len().min(MAX_NAME)];
        let length = match wide {
            true => rest.as_chunks().0.iter().position(|c| *c == [0, 0]).map(|i| i * 2),
            false => rest.iter().position(|&b| b == 0),
        };
        // A name at the very end may lack its zero.
        let whole = rest.len() - if wide { rest.len() % 2 } else { 0 };
        let end = start + length.unwrap_or(whole);
        Ok(Name { start, end, wide })
    }

    fn text(&self, bytes: &[u8]) -> String {
        let raw = &bytes[self.start..self.end];
        if !self.wide {
            return String::from_utf8_lossy(raw).into_owned();
        }
        let units = raw.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c));
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    }
}

/// The footers of all tracks, without repeats.
fn footers(bytes: &[u8]) -> Result<Vec<usize>, Error> {
    if !bytes.starts_with(b"MEDIA DESCRIPTOR") {
        return Err(Error::Malformed("not a media descriptor"));
    }
    let sessions = u16_at(bytes, 0x14)?;
    let first_session = u32_at(bytes, 0x50)?;
    let mut footers = Vec::new();
    let mut tracks_seen = 0;
    for session in 0..sessions {
        let at = first_session.saturating_add(session * SESSION);
        let blocks = usize::from(number::<1>(bytes, at.saturating_add(0x0a))?[0]);
        let first_track = u32_at(bytes, at.saturating_add(0x14))?;
        tracks_seen += blocks;
        // A disc has at most 99 sessions of 99 tracks and a few extra blocks.
        if tracks_seen > MAX_REFERENCES {
            return Err(Error::TooLarge);
        }
        for block in 0..blocks {
            let track = first_track.saturating_add(block * TRACK);
            // Entries from 0xA0 describe the table of contents, not a track.
            if number::<1>(bytes, track.saturating_add(4))?[0] >= 0xa0 {
                continue;
            }
            let footer = u32_at(bytes, track.saturating_add(0x34))?;
            if footer != 0 && !footers.contains(&footer) {
                footers.push(footer);
            }
        }
    }
    Ok(footers)
}

/// One reference per data file, `stem` standing in for `*`.
pub fn parse(bytes: &[u8], stem: &str) -> Result<Vec<Reference>, Error> {
    let mut references: Vec<Reference> = Vec::new();
    for footer in footers(bytes)? {
        let name = Name::read(bytes, footer)?;
        let written = name.text(bytes);
        let (file, span) = match written.strip_prefix(WILDCARD) {
            Some(extension) => (format!("{stem}.{extension}"), 0..0),
            None => (written, name.start..name.end),
        };
        if !file.is_empty() && !references.iter().any(|r| r.name == file) {
            references.push(Reference::new(file, Role::Image, span));
        }
    }
    Ok(references)
}

/// A new name that fits takes the old one's place. A longer one is appended and
/// the footers that used the old name point to it, so nothing else moves.
pub fn rewrite(
    bytes: &[u8],
    references: &[Reference],
    mut new_name: impl FnMut(&Reference) -> Option<String>,
) -> Result<Vec<u8>, Error> {
    let mut out = bytes.to_vec();
    let footers = footers(bytes)?;
    for reference in references.iter().filter(|r| !r.span.is_empty()) {
        let Some(new) = new_name(reference).filter(|n| *n != reference.name) else {
            continue;
        };
        if new.is_empty() || new.chars().any(|c| c.is_control()) {
            return Err(Error::Unwritable(new));
        }
        let users: Vec<(usize, Name)> = footers
            .iter()
            .filter_map(|&f| Some((f, Name::read(bytes, f).ok()?)))
            .filter(|(_, name)| name.text(bytes) == reference.name)
            .collect();
        for (footer, name) in &users {
            let encoded: Vec<u8> = match name.wide {
                true => new.encode_utf16().flat_map(u16::to_le_bytes).collect(),
                false => new.clone().into_bytes(),
            };
            let room = name.end - name.start;
            if encoded.len() <= room {
                let mut padded = encoded;
                padded.resize(room, 0);
                out[name.start..name.end].copy_from_slice(&padded);
            } else {
                let at = u32::try_from(out.len()).map_err(|_| Error::TooLarge)?;
                out.extend_from_slice(&encoded);
                out.extend_from_slice(if name.wide { &[0, 0] } else { &[0] });
                out[*footer..*footer + 4].copy_from_slice(&at.to_le_bytes());
            }
        }
    }
    Ok(out)
}
