//! The values of a `<Game>` in the vault's form, and back in LaunchBox's.

use super::{region, region_folder};
use crate::model::Field;

/// Reads a value as the vault stores it. `None` when LaunchBox means that it isn't known, or
/// when it makes no sense.
pub(crate) fn read(field: Field, text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    match field {
        Field::Genre => Some(list(trimmed)),
        Field::Region => Some(regions(trimmed)).filter(|regions| !regions.is_empty()),
        Field::Players => players(trimmed),
        Field::ReleaseDate => trimmed.get(..10).filter(|date| is_date(date)).map(str::to_string),
        Field::LastPlayed => {
            trimmed.get(..19).filter(|time| time.get(..10).is_some_and(is_date)).map(str::to_string)
        }
        Field::Rating => rating(trimmed),
        Field::PlayCount | Field::PlayTime => Some(trimmed.to_string()).filter(|n| n != "0"),
        Field::Favorite | Field::Hidden | Field::Broken | Field::Completed => {
            Some(trimmed.to_lowercase())
        }
        _ => Some(text.to_string()),
    }
}

/// Writes a vault value as LaunchBox does. Empty when LaunchBox says the same by leaving the
/// element out, `None` when it can't hold the value. It can't hold a part of a date, and refuses
/// one that isn't whole.
pub(crate) fn write(field: Field, value: &str) -> Option<String> {
    if value.is_empty() {
        return Some(String::new());
    }
    Some(match field {
        Field::ReleaseDate => is_date(value).then(|| value.to_string())?,
        Field::LastPlayed => {
            let (date, time) = value.split_once('T')?;
            let is_time = |time: &str| time.len() == 8 && time.split(':').all(|n| n.len() == 2);
            (is_date(date) && is_time(time)).then(|| value.to_string())?
        }
        // The highest number. LaunchBox has no lowest one.
        Field::Players => value.rsplit('-').next()?.parse::<u32>().ok()?.to_string(),
        Field::Rating => {
            let stars = value.parse::<f64>().ok()?.clamp(0.0, 1.0) * 5.0;
            match (stars * 100.0).round() / 100.0 {
                0.0 => String::new(),
                stars => stars.to_string(),
            }
        }
        Field::Region => {
            let names = value.split("; ").map(|name| region_folder(name).unwrap_or(name));
            names.collect::<Vec<_>>().join(", ")
        }
        Field::PlayCount | Field::PlayTime => value.parse::<u64>().ok()?.to_string(),
        // Control characters are not allowed in XML, not even as `&#7;`.
        _ => value.replace(|c: char| c.is_control() && !"\n\t".contains(c), ""),
    })
}

/// What LaunchBox shows for a vault value. `None` when it can't hold it.
pub(crate) fn shown(field: Field, value: &str) -> Option<String> {
    let text = write(field, value)?;
    if text.is_empty() { Some(value.to_string()) } else { read(field, &text) }
}

/// A list with `;` between the items.
fn list(text: &str) -> String {
    let items = text.split(';').map(str::trim).filter(|item| !item.is_empty());
    items.collect::<Vec<_>>().join("; ")
}

/// `North America, Japan` as `USA; Japan`.
fn regions(text: &str) -> String {
    let names = text.split(',').map(str::trim).filter(|name| !name.is_empty());
    names.map(|name| region(name).unwrap_or(name)).collect::<Vec<_>>().join("; ")
}

fn players(text: &str) -> Option<String> {
    match text.parse::<u32>().ok()? {
        0 => None,
        1 => Some("1".into()),
        most => Some(format!("1-{most}")),
    }
}

/// A user's rating of 0 to 5. 0 means unrated.
fn rating(text: &str) -> Option<String> {
    let stars: f64 = text.parse().ok().filter(|stars: &f64| *stars > 0.0 && *stars <= 5.0)?;
    let rating = format!("{:.2}", stars / 5.0);
    Some(rating.trim_end_matches('0').trim_end_matches('.').to_string())
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes
            .iter()
            .enumerate()
            .all(|(at, b)| if at == 4 || at == 7 { *b == b'-' } else { b.is_ascii_digit() })
}
