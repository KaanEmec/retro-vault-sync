//! Splits a name into text and bracket groups and says what each group means.

use super::codes::{LANGUAGES, country, full_regions, letter_regions, translation_language};
use super::{Flag, Style};

/// A run of loose text, or one `(...)` or `[...]` group.
#[derive(Debug, Clone, Copy)]
pub struct Segment<'a> {
    pub open: Option<char>,
    pub inner: &'a str,
    /// Byte range in the stem, brackets included.
    pub start: usize,
    len: usize,
}

impl<'a> Segment<'a> {
    pub fn is_text(&self) -> bool {
        self.open.is_none()
    }

    pub fn end(&self) -> usize {
        self.start + self.len
    }

    pub fn written(&self, stem: &'a str) -> &'a str {
        &stem[self.start..self.end()]
    }
}

/// What a group means.
#[derive(Debug)]
pub enum Tag {
    Regions(Vec<&'static str>),
    Languages(Vec<String>),
    Revision(String),
    Disc(Disc),
    Track(u32),
    Flags(Vec<(Flag, Option<String>)>),
    Date(String),
    AltTitle(String),
    TitleId(String),
    /// A translation code says both that it is one and into which language.
    Several(Vec<Tag>),
    /// Understood, and nothing to keep: `[UPD]` beside an update id, or `(M3)` for three languages.
    Ignored,
}

#[derive(Debug, Default)]
pub struct Disc {
    pub number: Option<u32>,
    pub count: Option<u32>,
    pub side: Option<char>,
}

/// An unmatched opener is title text.
pub fn segments(stem: &str) -> Vec<Segment<'_>> {
    // Matching in one pass keeps hostile names with many openers linear.
    let mut closer = std::collections::HashMap::new();
    let (mut round, mut square) = (Vec::new(), Vec::new());
    for (i, c) in stem.char_indices() {
        match c {
            '(' => round.push(i),
            '[' => square.push(i),
            ')' => _ = round.pop().map(|open| closer.insert(open, i)),
            ']' => _ = square.pop().map(|open| closer.insert(open, i)),
            _ => {}
        }
    }

    let mut segments = Vec::new();
    let mut text_start = 0;
    let mut skip_to = 0;
    let text = |from: usize, to: usize, segments: &mut Vec<_>| {
        let part = &stem[from..to];
        let inner = part.trim();
        if !inner.is_empty() {
            let start = from + part.len() - part.trim_start().len();
            segments.push(Segment { open: None, inner, start, len: inner.len() });
        }
    };
    for (i, c) in stem.char_indices() {
        let Some(&close) = closer.get(&i).filter(|_| i >= skip_to) else {
            continue;
        };
        text(text_start, i, &mut segments);
        segments.push(Segment {
            open: Some(c),
            inner: &stem[i + 1..close],
            start: i,
            len: close + 1 - i,
        });
        skip_to = close + 1;
        text_start = skip_to;
    }
    text(text_start, stem.len(), &mut segments);
    segments
}

pub fn detect(segments: &[Segment], extension: &str) -> Style {
    let square = || segments.iter().filter(|s| s.open == Some('['));
    let round = || segments.iter().filter(|s| s.open == Some('('));
    if square().any(|s| is_title_id(s.inner)) {
        return Style::Switch;
    }
    // TOSEC: a date right after the title or `(demo)`, then the publisher.
    let mut after_title = round().filter(|s| !s.inner.starts_with("demo"));
    if after_title.next().is_some_and(|s| is_tosec_date(s.inner)) && after_title.next().is_some() {
        return Style::Tosec;
    }
    if round().any(|s| full_regions(s.inner).is_some()) {
        let discs = round().any(|s| disc(s.inner).is_some() || track(s.inner).is_some());
        let disc_file = matches!(extension, "cue" | "gdi" | "iso" | "chd");
        return match discs || disc_file {
            true => Style::Redump,
            false => Style::NoIntro,
        };
    }
    if square().any(|s| dump_code(s.inner).is_some())
        || round().any(|s| !is_digits(s.inner) && letter_regions(s.inner).is_some())
    {
        return Style::GoodTools;
    }
    Style::Free
}

pub fn classify_all(segments: &[Segment], style: Style) -> Vec<Option<Tag>> {
    // Sega's digit regions look like the `(1)` of a copied file, so they need
    // a second GoodTools sign.
    let dumps = segments.iter().any(|s| s.open == Some('[') && dump_code(s.inner).is_some());
    segments
        .iter()
        .map(|s| match s.open? {
            '(' => round_tag(s.inner, style, dumps),
            _ => square_tag(s.inner, style),
        })
        .collect()
}

fn square_tag(inner: &str, style: Style) -> Option<Tag> {
    if inner == "BIOS" {
        return flag(Flag::Bios, "");
    }
    if style == Style::Switch {
        if is_title_id(inner) {
            return Some(Tag::TitleId(inner.to_ascii_uppercase()));
        }
        if let Some(n) = inner.strip_prefix('v').filter(|n| is_digits(n)) {
            return Some(Tag::Revision(format!("v{n}")));
        }
        return ["UPD", "DLC", "BASE", "APP"].contains(&inner).then_some(Tag::Ignored);
    }
    if let Some(title) = inner.strip_prefix("aka ") {
        return Some(Tag::AltTitle(title.trim().to_string()));
    }
    dump_code(inner)
}

/// GoodTools and TOSEC dump codes, such as `b2`, `T+Fre1.0_Group` or `cr ABC`.
fn dump_code(inner: &str) -> Option<Tag> {
    match inner {
        "!" => return flag(Flag::Verified, ""),
        "!p" => return flag(Flag::Verified, "pending"),
        "cr" => return flag(Flag::Cracked, ""),
        _ => {}
    }
    if let Some(who) = inner.strip_prefix("cr ") {
        return flag(Flag::Cracked, who);
    }
    let translation = inner
        .strip_prefix("T+")
        .or_else(|| inner.strip_prefix("T-"))
        .or_else(|| inner.strip_prefix("tr "));
    if let Some(rest) = translation {
        // The language is the three letters before the version and group.
        let code: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
        let mut tags = vec![Tag::Flags(vec![(Flag::Translation, some(rest))])];
        if let Some(language) = translation_language(&code) {
            tags.push(Tag::Languages(vec![language.to_string()]));
        }
        return Some(Tag::Several(tags));
    }
    let mut chars = inner.chars();
    let kind = match chars.next()? {
        'a' => Flag::Alternate,
        'b' => Flag::BadDump,
        'f' => Flag::Fixed,
        'h' => Flag::Hack,
        'o' => Flag::Overdump,
        'p' => Flag::Pirate,
        't' => Flag::Trainer,
        _ => return None,
    };
    let rest = chars.as_str();
    let numbered = rest.is_empty() || is_digits(rest);
    let described = match kind {
        Flag::Hack => rest.starts_with(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase()),
        Flag::Trainer => rest.starts_with(" +"),
        _ => false,
    };
    (numbered || described).then(|| Tag::Flags(vec![(kind, some(rest.trim()))]))
}

fn round_tag(inner: &str, style: Style, dumps: bool) -> Option<Tag> {
    if let Some(number) = track(inner) {
        return Some(Tag::Track(number));
    }
    if let Some(disc) = disc(inner) {
        return Some(Tag::Disc(disc));
    }
    if is_revision(inner) {
        return Some(Tag::Revision(inner.to_string()));
    }
    if style == Style::Tosec {
        return tosec_tag(inner);
    }
    if let Some(regions) = full_regions(inner) {
        return Some(Tag::Regions(regions));
    }
    if let Some(languages) = languages(inner) {
        return Some(Tag::Languages(languages));
    }
    // Beside a full region, `(F)` or `(C)` means something else.
    if style == Style::GoodTools
        && (dumps || !is_digits(inner))
        && let Some(regions) = letter_regions(inner)
    {
        return Some(Tag::Regions(regions));
    }
    if is_iso_date(inner) {
        return Some(Tag::Date(inner.to_string()));
    }
    if inner.strip_prefix('M').is_some_and(is_digits) {
        return Some(Tag::Ignored);
    }
    word_flag(inner)
}

fn word_flag(inner: &str) -> Option<Tag> {
    let (word, number) = inner.rsplit_once(' ').unwrap_or((inner, ""));
    let (word, number) = match is_digits(number) {
        true => (word, number),
        false => (inner, ""),
    };
    let kind = match word {
        "Demo" => Flag::Demo,
        "Sample" => Flag::Sample,
        "Alpha" => Flag::Alpha,
        "Beta" => Flag::Beta,
        "Proto" => Flag::Proto,
        "Alt" => Flag::Alternate,
        "Unl" => Flag::Unlicensed,
        "Aftermarket" => Flag::Aftermarket,
        "Pirate" => Flag::Pirate,
        "Homebrew" => Flag::Homebrew,
        "PD" => Flag::PublicDomain,
        _ => return None,
    };
    flag(kind, number)
}

/// TOSEC has its own spellings: ISO countries, lower-case languages.
fn tosec_tag(inner: &str) -> Option<Tag> {
    if is_tosec_date(inner) {
        return Some(Tag::Date(inner.to_string()));
    }
    let countries: Option<Vec<_>> = inner.split('-').map(country).collect();
    if let Some(countries) = countries {
        return Some(Tag::Regions(countries));
    }
    if inner.split('-').all(|c| c.len() == 2 && c.chars().all(|c| c.is_ascii_lowercase())) {
        let codes: Vec<String> =
            inner.split('-').map(|c| c[..1].to_ascii_uppercase() + &c[1..]).collect();
        return codes
            .iter()
            .all(|c| LANGUAGES.contains(&c.as_str()))
            .then_some(Tag::Languages(codes));
    }
    if inner.strip_prefix('M').is_some_and(is_digits) {
        return Some(Tag::Ignored);
    }
    if inner == "demo" || inner.starts_with("demo-") {
        return flag(Flag::Demo, inner.strip_prefix("demo-").unwrap_or(""));
    }
    let kind = match inner {
        "alpha" => Flag::Alpha,
        "beta" => Flag::Beta,
        "proto" => Flag::Proto,
        "PD" => Flag::PublicDomain,
        _ => return None,
    };
    flag(kind, "")
}

fn flag(kind: Flag, detail: &str) -> Option<Tag> {
    Some(Tag::Flags(vec![(kind, some(detail))]))
}

fn some(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

pub fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_title_id(inner: &str) -> bool {
    inner.len() == 16 && inner.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `1986`, `19xx`, `199x`, `1986-05-17`, `1986-05-xx`.
fn is_tosec_date(inner: &str) -> bool {
    let mut parts = inner.split('-');
    let year = parts.next().unwrap_or("");
    let part =
        |p: &str, len: usize| p.len() == len && p.chars().all(|c| c.is_ascii_digit() || c == 'x');
    part(year, 4) && (year.starts_with("19") || year.starts_with("20")) && parts.all(|p| part(p, 2))
}

fn is_iso_date(inner: &str) -> bool {
    inner.len() == 10 && inner.contains('-') && is_tosec_date(inner)
}

/// The part of a date that is known, never more precise than written.
pub fn known_date(date: &str) -> String {
    let known: Vec<&str> = date.split('-').take_while(|p| is_digits(p)).collect();
    known.join("-")
}

fn is_revision(inner: &str) -> bool {
    let short =
        |t: &str| !t.is_empty() && t.len() <= 4 && t.bytes().all(|b| b.is_ascii_alphanumeric());
    inner.strip_prefix("Rev ").is_some_and(short)
        || inner.strip_prefix("REV").is_some_and(is_digits)
        || inner.strip_prefix("PRG").is_some_and(is_digits)
        || inner
            .strip_prefix("Version ")
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        || super::title::is_version(inner)
        || is_altered(inner)
}

/// `Hack`, `Hack by Nobody`, `bootleg, set 2`. No list has one spelling for these.
fn is_altered(inner: &str) -> bool {
    let words = inner.split(|c: char| !c.is_alphanumeric());
    words.into_iter().any(|word| ["hack", "bootleg"].iter().any(|w| word.eq_ignore_ascii_case(w)))
}

fn track(inner: &str) -> Option<u32> {
    let (word, number) = inner.split_once(' ')?;
    word.eq_ignore_ascii_case("track").then(|| number.parse().ok()).flatten()
}

/// `Disc 1`, `Disk 1 of 2 Side A`, `CD1`, `Side B`. The other words are the
/// ones Retool treats as a disc.
fn disc(inner: &str) -> Option<Disc> {
    const WORDS: [&str; 12] = [
        "disco", "disc", "disk", "cd", "disque", "dysk", "lato", "seite", "teil", "tape", "part",
        "file",
    ];
    let lower = inner.to_ascii_lowercase();
    let mut words = lower.split_whitespace().peekable();
    let mut disc = Disc::default();
    let first = *words.peek()?;
    if first != "side" {
        words.next();
        let number = match WORDS.iter().find_map(|w| first.strip_prefix(w))? {
            "" => words.next()?,
            attached if is_digits(attached) => attached,
            _ => return None,
        };
        disc.number = Some(ordinal(number)?);
        if words.next_if_eq(&"of").is_some() {
            disc.count = Some(ordinal(words.next()?)?);
        }
    }
    if words.next_if_eq(&"side").is_some() {
        let side = words.next()?;
        let mut letters = side.chars();
        let letter = letters.next().filter(char::is_ascii_alphanumeric)?;
        letters.next().is_none().then_some(())?;
        disc.side = Some(letter.to_ascii_uppercase());
    }
    words.next().is_none().then_some(disc)
}

/// Digits, a letter, a Roman numeral or a number word.
fn ordinal(text: &str) -> Option<u32> {
    const ROMAN: [&str; 10] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
    const WORDS: [&str; 6] = ["one", "two", "three", "four", "five", "six"];
    if is_digits(text) {
        return text.parse().ok();
    }
    let position = |list: &[&str]| list.iter().position(|w| *w == text).map(|i| i as u32 + 1);
    position(&ROMAN).or_else(|| position(&WORDS)).or_else(|| match text.as_bytes() {
        [letter @ b'a'..=b'z'] => Some(u32::from(letter - b'a') + 1),
        _ => None,
    })
}

/// Codes are compared with case: `UK` is a region and `Uk` is Ukrainian.
fn languages(inner: &str) -> Option<Vec<String>> {
    inner
        .split(',')
        .map(|code| {
            let code = code.trim();
            LANGUAGES.contains(&code).then(|| code.to_string())
        })
        .collect()
}
