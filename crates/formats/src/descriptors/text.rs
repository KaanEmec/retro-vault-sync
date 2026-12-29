//! Reads a descriptor's text and puts changed names back into its bytes.

use super::Error;
use std::ops::Range;

/// The characters Windows-1252 puts where Latin-1 has control codes.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

#[derive(Debug, Clone, Copy)]
enum Encoding {
    Utf8,
    /// Anything that isn't UTF-8, as old Windows tools write it.
    Windows1252,
    Utf16Le,
    Utf16Be,
}

pub struct Text {
    pub text: String,
    encoding: Encoding,
    bom: usize,
}

impl Text {
    pub fn decode(bytes: &[u8]) -> Text {
        let utf16 = |encoding, unit: fn([u8; 2]) -> u16| {
            let units = bytes[2..].chunks_exact(2).map(|c| unit([c[0], c[1]]));
            Text {
                text: char::decode_utf16(units)
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect(),
                encoding,
                bom: 2,
            }
        };
        match bytes {
            [0xff, 0xfe, ..] => return utf16(Encoding::Utf16Le, u16::from_le_bytes),
            [0xfe, 0xff, ..] => return utf16(Encoding::Utf16Be, u16::from_be_bytes),
            _ => {}
        }
        let bom = if bytes.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
        match std::str::from_utf8(&bytes[bom..]) {
            Ok(text) => Text { text: text.to_string(), encoding: Encoding::Utf8, bom },
            Err(_) => Text {
                text: bytes[bom..].iter().map(|&b| windows_1252(b)).collect(),
                encoding: Encoding::Windows1252,
                bom,
            },
        }
    }

    /// Bytes the text takes in the file.
    fn length(&self, text: &str) -> usize {
        match self.encoding {
            Encoding::Utf8 => text.len(),
            Encoding::Windows1252 => text.chars().count(),
            Encoding::Utf16Le | Encoding::Utf16Be => text.encode_utf16().count() * 2,
        }
    }

    fn encode(&self, text: &str) -> Option<Vec<u8>> {
        Some(match self.encoding {
            Encoding::Utf8 => text.as_bytes().to_vec(),
            Encoding::Utf16Le => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            Encoding::Utf16Be => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Encoding::Windows1252 => text
                .chars()
                .map(|c| (0..=255).find(|&b| windows_1252(b) == c))
                .collect::<Option<_>>()?,
        })
    }

    /// Replaces spans of the text, given in order, in the original bytes.
    pub fn splice(
        &self,
        bytes: &[u8],
        changes: &[(Range<usize>, String)],
    ) -> Result<Vec<u8>, Error> {
        let mut out = Vec::with_capacity(bytes.len());
        // Positions in the text and in the bytes, moving together.
        let (mut at, mut byte) = (0, self.bom);
        out.extend_from_slice(&bytes[..byte]);
        for (span, name) in changes {
            let before = self.length(&self.text[at..span.start]);
            out.extend_from_slice(&bytes[byte..byte + before]);
            let encoded = self.encode(name).ok_or_else(|| Error::Unwritable(name.clone()))?;
            out.extend_from_slice(&encoded);
            byte += before + self.length(&self.text[span.clone()]);
            at = span.end;
        }
        out.extend_from_slice(&bytes[byte..]);
        Ok(out)
    }
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9f => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}
