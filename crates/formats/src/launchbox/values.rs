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
        Field::LastPlayed => trimmed.get(..19).filter(|time| is_moment(time)).map(str::to_string),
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
        Field::LastPlayed => is_moment(value).then(|| value.to_string())?,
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
        // Not allowed in XML, not even as `&#7;`.
        _ => value.replace(
            |c: char| c.is_control() && !"\n\t".contains(c) || "\u{fffe}\u{ffff}".contains(c),
            "",
        ),
    })
}

/// What LaunchBox shows for a vault value. `None` when it can't hold it.
pub(crate) fn shown(field: Field, value: &str) -> Option<String> {
    let text = write(field, value)?;
    // A line can end with or without `\r`.
    let is_same = |shown: &String| *shown == value.replace('\r', "");
    if text.is_empty() {
        return Some(value.to_string());
    }
    read(field, &text).map(|shown| if is_same(&shown) { value.to_string() } else { shown })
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

/// A day that there was, such as `2024-02-29`. LaunchBox refuses a list with another one.
fn is_date(text: &str) -> bool {
    let Some([year, month, day]) = numbers(text, '-', [4, 2, 2]) else { return false };
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + u32::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    year > 0 && (1..=12).contains(&month) && (1..=days).contains(&day)
}

/// Such as `2024-06-09T16:45:10`.
fn is_moment(text: &str) -> bool {
    text.split_once('T').is_some_and(|(date, time)| {
        let time = numbers(time, ':', [2, 2, 2]);
        is_date(date)
            && time.is_some_and(|[hour, minute, second]| hour < 24 && minute < 60 && second < 60)
    })
}

/// Three numbers with exactly so many digits.
fn numbers(text: &str, between: char, digits: [usize; 3]) -> Option<[u32; 3]> {
    let mut parts = text.split(between);
    let mut found = [0; 3];
    for (number, digits) in found.iter_mut().zip(digits) {
        let part = parts.next().filter(|part| part.len() == digits)?;
        *number = part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())??;
    }
    parts.next().is_none().then_some(found)
}
