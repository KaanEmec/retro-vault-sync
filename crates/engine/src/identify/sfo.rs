//! `PARAM.SFO`, the small table of details in PSP, PS3, Vita and PS4 games.

use super::content::array;

pub const MAX_SIZE: usize = 64 << 10;

/// The text stored under `key`.
pub fn value(data: &[u8], key: &str) -> Option<String> {
    let number = |at| array(data, at).map(|bytes| u32::from_le_bytes(bytes) as usize);
    if !data.starts_with(b"\0PSF") {
        return None;
    }
    let (keys, values, count) = (number(0x08)?, number(0x0C)?, number(0x10)?);
    for entry in (0..count.min(256)).map(|n| 0x14 + n * 16) {
        let name = data.get(keys + usize::from(u16::from_le_bytes(array(data, entry)?))..)?;
        if name.starts_with(key.as_bytes()) && name.get(key.len()) == Some(&0) {
            let start = values.checked_add(number(entry + 12)?)?;
            let value = data.get(start..start.checked_add(number(entry + 4)?)?)?;
            let text = String::from_utf8_lossy(value);
            return Some(text.trim_end_matches('\0').to_string());
        }
    }
    None
}
