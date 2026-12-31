//! ScreenScraper's answers (J22.2): a game of `jeuInfos.php` with its details and the best file
//! of each kind of media, the person's limits that every answer repeats, and the consoles of
//! `systemesListe.php`. Its API is described in `files/retro-gaming/providers.md`. Nothing here
//! opens a connection.

use crate::gamelist::players;
use crate::model::{Field, Fields, MediaType};
use crate::read::skyscraper_cache::date;
use serde_json::Value;

#[cfg(test)]
mod tests;

/// A game as ScreenScraper knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    /// ScreenScraper's own id of the game.
    pub id: String,
    pub fields: Fields,
    /// The site's own text of `fields` that were converted, such as a rating out of 20.
    pub raw: Fields,
    /// The best file of each kind of the vault, in the order of [`KINDS`]. Kinds that the vault
    /// has no place for are left out.
    pub media: Vec<Media>,
    /// The checksums of the file that it matched, where the answer gives them, in lower case.
    pub rom: Rom,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rom {
    pub crc: Option<String>,
    pub md5: Option<String>,
    pub sha1: Option<String>,
}

/// A picture, video or manual that ScreenScraper has for a game.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub kind: MediaType,
    /// ScreenScraper's type, such as `box-2D`.
    pub code: String,
    /// ScreenScraper's region, such as `us`. Fanart, videos and some others have none.
    pub region: Option<String>,
}

impl Media {
    /// The `media` that its download asks for, such as `box-2D(us)`.
    pub fn asked(&self) -> String {
        match &self.region {
            Some(region) => format!("{}({region})", self.code),
            None => self.code.clone(),
        }
    }
}

/// The person's limits at ScreenScraper, as its answers say. Each is `None` when not said. The
/// app asks one request after another, which every account's number of threads allows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Account {
    pub per_minute: Option<u32>,
    pub per_day: Option<u32>,
    pub today: Option<u32>,
    /// Files that it didn't know, which have a daily limit of their own.
    pub unknown_per_day: Option<u32>,
    pub unknown_today: Option<u32>,
}

impl Account {
    /// Whether the day's requests, or the day's unknown files, are used up.
    pub fn is_used_up(&self) -> bool {
        let reached = |today: Option<u32>, limit: Option<u32>| matches!((today, limit), (Some(today), Some(limit)) if limit > 0 && today >= limit);
        reached(self.today, self.per_day) || reached(self.unknown_today, self.unknown_per_day)
    }
}

/// ScreenScraper's types of media by the kind of the vault, the better one first. Others are
/// [`MediaType::Other`] and aren't fetched. The generated types `box-3D`, `support-2D` and the
/// mixes are among them, as RomM and ES-DE receive them.
pub const KINDS: [(&str, MediaType); 20] = [
    ("box-2D", MediaType::Cover),
    ("box-2D-back", MediaType::BackCover),
    ("box-3D", MediaType::Box3d),
    ("support-2D", MediaType::PhysicalMedia),
    ("support-texture", MediaType::PhysicalMedia),
    ("ss", MediaType::Screenshot),
    ("sstitle", MediaType::TitleScreen),
    ("wheel-hd", MediaType::Logo),
    ("wheel", MediaType::Logo),
    ("marquee", MediaType::Marquee),
    ("screenmarquee", MediaType::Marquee),
    ("fanart", MediaType::Fanart),
    ("mixrbv2", MediaType::Mix),
    ("mixrbv1", MediaType::Mix),
    ("bezel-16-9", MediaType::Bezel),
    ("bezel-4-3", MediaType::Bezel),
    ("maps", MediaType::Map),
    ("video", MediaType::Video),
    ("video-normalized", MediaType::Video),
    ("manuel", MediaType::Manual),
];

/// After the game's own regions, names and dates are taken in this order, as ES-DE does.
const NAME_REGIONS: [&str; 5] = ["wor", "us", "ss", "eu", "jp"];
/// The same for media.
const MEDIA_REGIONS: [&str; 5] = ["wor", "us", "eu", "jp", "cus"];

/// ScreenScraper's regions with the vault's name of each. `ss` is the site's own neutral
/// version and `cus` a custom one, so they have none.
const REGIONS: [(&str, &str); 30] = [
    ("wor", "World"),
    ("us", "USA"),
    ("eu", "Europe"),
    ("jp", "Japan"),
    ("asi", "Asia"),
    ("au", "Australia"),
    ("br", "Brazil"),
    ("ca", "Canada"),
    ("cn", "China"),
    ("de", "Germany"),
    ("dk", "Denmark"),
    ("fi", "Finland"),
    ("fr", "France"),
    ("gr", "Greece"),
    ("it", "Italy"),
    ("kr", "Korea"),
    ("nl", "Netherlands"),
    ("no", "Norway"),
    ("nz", "New Zealand"),
    ("pl", "Poland"),
    ("pt", "Portugal"),
    ("ru", "Russia"),
    ("se", "Sweden"),
    ("sp", "Spain"),
    ("tw", "Taiwan"),
    ("uk", "UK"),
    ("ame", "Latin America"),
    ("cz", "Czechia"),
    ("hk", "Hong Kong"),
    ("ch", "Switzerland"),
];

/// Texts are taken in English, else in the first language given.
const LANGUAGE: &str = "en";

/// The kind of the vault for one of ScreenScraper's types.
pub fn media_type(code: &str) -> MediaType {
    KINDS.iter().find(|(known, _)| *known == code).map_or(MediaType::Other, |(_, kind)| *kind)
}

/// The vault's name of one of ScreenScraper's regions.
pub fn region_name(code: &str) -> Option<&'static str> {
    REGIONS.iter().find(|(known, _)| *known == code).map(|(_, name)| *name)
}

/// ScreenScraper's regions for the vault's region of a game, such as `USA; Europe`.
pub fn region_codes(regions: &str) -> Vec<&'static str> {
    let named = |name: &str| REGIONS.iter().find(|(_, known)| *known == name.trim());
    regions.split(';').filter_map(named).map(|(code, _)| *code).collect()
}

/// The game in an answer of `jeuInfos.php`, with names, dates and media of `regions` first,
/// ScreenScraper's codes of the game's own regions. `None` for its placeholder of a file that is
/// no game.
pub fn game(body: &[u8], regions: &[&str]) -> Result<Option<Game>, String> {
    let answer = parse(body)?;
    let jeu = &answer["response"]["jeu"];
    let id = text(&jeu["id"]).ok_or("ScreenScraper's answer holds no game")?;
    let names = list(&jeu["noms"]);
    let placeholder = names.iter().any(|name| text(&name["text"]).is_some_and(is_placeholder));
    if text(&jeu["notgame"]).as_deref() == Some("true") || placeholder {
        return Ok(None);
    }
    let by_name = [regions, &NAME_REGIONS].concat();
    let rom = &jeu["rom"];
    let sum = |name: &str| text(&rom[name]).map(|sum| sum.to_lowercase());
    let rom = Rom { crc: sum("romcrc"), md5: sum("rommd5"), sha1: sum("romsha1") };
    let mut game = Game { id, fields: Fields::new(), raw: Fields::new(), media: Vec::new(), rom };
    let found = [
        (Field::Title, pick(names.iter(), "region", &by_name).and_then(|name| text(&name["text"]))),
        (Field::Description, in_language(&jeu["synopsis"])),
        (Field::Developer, text(&jeu["developpeur"]["text"])),
        (Field::Publisher, text(&jeu["editeur"]["text"])),
        (Field::Genre, genres(&jeu["genres"])),
    ];
    game.fields.extend(found.into_iter().filter_map(|(field, value)| Some((field, value?))));
    let converted = [
        (Field::Players, text(&jeu["joueurs"]["text"]), players as fn(&str) -> Option<String>),
        (Field::ReleaseDate, dated(&jeu["dates"], &by_name), date),
        (Field::Rating, text(&jeu["note"]["text"]), rating),
    ];
    for (field, raw, convert) in converted {
        let Some(raw) = raw else { continue };
        let Some(value) = convert(&raw) else { continue };
        if value != raw {
            game.raw.insert(field, raw);
        }
        game.fields.insert(field, value);
    }
    game.media = media(&jeu["medias"], &[regions, &MEDIA_REGIONS].concat());
    Ok(Some(game))
}

/// The person's limits, from any answer that has them.
pub fn account(body: &[u8]) -> Option<Account> {
    let answer = parse(body).ok()?;
    let user = answer["response"].get("ssuser")?;
    let number = |name: &str| text(&user[name]).and_then(|n| n.parse().ok());
    Some(Account {
        per_minute: number("maxrequestspermin"),
        per_day: number("maxrequestsperday"),
        today: number("requeststoday"),
        unknown_per_day: number("maxrequestskoperday"),
        unknown_today: number("requestskotoday"),
    })
}

/// The console ids in an answer of `systemesListe.php`.
pub fn systems(body: &[u8]) -> Result<Vec<String>, String> {
    let answer = parse(body)?;
    let systems = answer["response"]["systemes"].as_array().ok_or("no list of consoles")?;
    Ok(systems.iter().filter_map(|system| text(&system["id"])).collect())
}

/// Reads JSON, also with the stray backslashes that ScreenScraper sometimes sends, as RomM
/// repairs them.
fn parse(body: &[u8]) -> Result<Value, String> {
    let first = match serde_json::from_slice(body) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    let text = String::from_utf8_lossy(body);
    let mut repaired = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        repaired.push(c);
        if c == '\\' {
            match chars.peek() {
                Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't' | 'u') => {
                    repaired.extend(chars.next());
                }
                _ => repaired.push('\\'),
            }
        }
    }
    serde_json::from_str(&repaired)
        .map_err(|_| format!("ScreenScraper's answer could not be read: {first}"))
}

/// A text or a number, trimmed. Empty is none.
fn text(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The first of `items` whose `key` is the earliest in `order`, else the first one.
fn pick<'a>(
    items: impl Iterator<Item = &'a Value> + Clone,
    key: &str,
    order: &[&str],
) -> Option<&'a Value> {
    let of =
        |wanted: &&str| items.clone().find(|item| text(&item[key]).as_deref() == Some(*wanted));
    order.iter().find_map(of).or_else(|| items.clone().next())
}

/// The text in English, of a list of `{langue, text}`.
fn in_language(value: &Value) -> Option<String> {
    pick(list(value).iter(), "langue", &[LANGUAGE]).and_then(|item| text(&item["text"]))
}

fn dated(value: &Value, order: &[&str]) -> Option<String> {
    pick(list(value).iter(), "region", order).and_then(|item| text(&item["text"]))
}

/// `Shooter; Space`.
fn genres(value: &Value) -> Option<String> {
    let names: Vec<String> = list(value).iter().filter_map(|g| in_language(&g["noms"])).collect();
    (!names.is_empty()).then(|| names.join("; "))
}

/// Its note out of 20 as the vault's rating from 0 to 1.
fn rating(raw: &str) -> Option<String> {
    let note: f64 = raw.parse().ok()?;
    (0.0..=20.0).contains(&note).then(|| (note / 20.0).to_string())
}

/// The best file of each kind of the vault: the region first, then the better type.
fn media(value: &Value, order: &[&str]) -> Vec<Media> {
    // Media of a game's roms show something else, such as a cartridge of one edition.
    let all: Vec<Media> = list(value)
        .iter()
        .filter(|m| text(&m["parent"]).is_none_or(|p| p == "jeu"))
        .filter_map(|m| {
            let code = text(&m["type"])?;
            let kind = media_type(&code);
            (kind != MediaType::Other).then(|| Media { kind, code, region: text(&m["region"]) })
        })
        .collect();
    let rank = |media: &Media| {
        let region = media.region.as_deref();
        let region = order.iter().position(|wanted| Some(*wanted) == region);
        let code = KINDS.iter().position(|(code, _)| *code == media.code);
        (region.unwrap_or(order.len()), code)
    };
    let mut chosen: Vec<Media> = Vec::new();
    for (_, kind) in KINDS {
        if chosen.iter().any(|media| media.kind == kind) {
            continue;
        }
        let best = all.iter().filter(|media| media.kind == kind).min_by_key(|media| rank(media));
        chosen.extend(best.cloned());
    }
    chosen
}

/// ScreenScraper names a file that is no game `ZZZ(notgame)`.
fn is_placeholder(name: String) -> bool {
    name.starts_with("ZZZ(notgame)")
}
