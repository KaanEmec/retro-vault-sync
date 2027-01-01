//! What a file name says about a game, for the No-Intro, Redump, TOSEC and
//! GoodTools conventions and for names that follow none of them.
//!
//! Names are only read, never changed. The result is a hint, not an identity.

mod codes;
mod tags;
mod title;

#[cfg(test)]
mod tests;

pub use title::{sort as sort_title, title_key};

use crate::model::{Field, Fields};
use tags::{Segment, Tag};

/// The convention a name appears to follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Style {
    NoIntro,
    Redump,
    Tosec,
    GoodTools,
    Switch,
    Whdload,
    /// An arcade set name. Only a database knows the title.
    Arcade,
    #[default]
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Bios,
    Demo,
    Sample,
    Alpha,
    Beta,
    Proto,
    Unlicensed,
    Aftermarket,
    Pirate,
    Homebrew,
    PublicDomain,
    Verified,
    BadDump,
    Overdump,
    Alternate,
    Fixed,
    Hack,
    Trainer,
    Cracked,
    Translation,
    /// Of a Switch game.
    Update,
    /// Of a Switch game.
    AddOn,
}

impl Flag {
    /// In a version, such as `Beta 2` or `Cracked by ABC`. `None` for what makes no version.
    fn word(self, detail: Option<&str>) -> Option<String> {
        let word = match self {
            Self::Demo => "Demo",
            Self::Sample => "Sample",
            Self::Alpha => "Alpha",
            Self::Beta => "Beta",
            Self::Proto => "Proto",
            Self::Unlicensed => "Unlicensed",
            Self::Pirate => "Pirate",
            Self::BadDump => "Bad dump",
            Self::Overdump => "Overdump",
            Self::Alternate => "Alternate",
            Self::Fixed => "Fixed",
            Self::Hack => "Hack",
            Self::Trainer => "Trainer",
            Self::Cracked => "Cracked",
            Self::Translation => "Translation",
            Self::Bios
            | Self::Aftermarket
            | Self::Homebrew
            | Self::PublicDomain
            | Self::Verified
            | Self::Update
            | Self::AddOn => return None,
        };
        Some(match detail {
            Some(who) if self == Self::Cracked => format!("{word} by {who}"),
            Some(detail) if self == Self::Trainer || tags::is_digits(detail) => {
                format!("{word} {detail}")
            }
            // The codes of GoodTools, such as `1C` or `Fre1.0_Group`, say nothing to a reader.
            _ => word.to_string(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileName {
    pub style: Style,
    /// For display, with a trailing article moved back to the front.
    pub title: String,
    /// The title as written.
    pub title_raw: String,
    pub sort_title: String,
    /// Canonical region names, such as `USA`, in the order written.
    pub regions: Vec<&'static str>,
    /// Language codes as No-Intro spells them, only those the name states.
    pub languages: Vec<String>,
    /// As written, such as `Rev 1` or `v1.1`. Two are joined with `; `.
    pub revision: Option<String>,
    pub disc: Option<u32>,
    pub disc_count: Option<u32>,
    pub side: Option<char>,
    pub track: Option<u32>,
    /// Free text after the disc number, such as `Bonus Disc`.
    pub disc_title: Option<String>,
    /// Flags with their number or name, such as `Beta` with `2`.
    pub flags: Vec<(Flag, Option<String>)>,
    /// TOSEC release date or No-Intro build date, as written.
    pub date: Option<String>,
    pub publisher: Option<String>,
    pub alt_title: Option<String>,
    /// Of a Switch package.
    pub title_id: Option<String>,
    /// Tags and loose text that mean nothing to us, as written.
    pub unknown_tags: Vec<String>,
}

impl FileName {
    /// The details worth storing. An arcade set name gives none, so that it
    /// never competes with a title from a database.
    pub fn fields(&self) -> Fields {
        let mut fields = Fields::new();
        if self.style == Style::Arcade {
            return fields;
        }
        let mut put = |field, value: String| {
            if !value.is_empty() {
                fields.insert(field, value);
            }
        };
        put(Field::Title, self.title.clone());
        put(Field::SortTitle, self.sort_title.clone());
        put(Field::AltTitles, self.alt_title.clone().unwrap_or_default());
        put(Field::Region, self.regions.join("; "));
        put(Field::Language, self.languages.join("; "));
        put(Field::Revision, self.version().unwrap_or_default());
        put(Field::Publisher, self.publisher.clone().unwrap_or_default());
        // A No-Intro date is the date of a build, not of a release.
        if self.style == Style::Tosec {
            let date = self.date.as_deref().unwrap_or_default();
            put(Field::ReleaseDate, tags::known_date(date));
        }
        fields
    }

    /// What tells the editions of one game apart: the revision and the known words, such as
    /// `Rev 1, Proto`.
    pub fn version(&self) -> Option<String> {
        let words = self.flags.iter().filter_map(|(flag, detail)| flag.word(detail.as_deref()));
        let mut all: Vec<String> = Vec::new();
        for word in self.revision.iter().cloned().chain(words) {
            if !all.contains(&word) {
                all.push(word);
            }
        }
        (!all.is_empty()).then(|| all.join(", "))
    }

    fn apply(&mut self, tag: Tag) {
        match tag {
            Tag::Regions(regions) => {
                for region in regions {
                    if !self.regions.contains(&region) {
                        self.regions.push(region);
                    }
                }
            }
            Tag::Languages(languages) => self.languages.extend(languages),
            Tag::Revision(revision) => match &mut self.revision {
                Some(first) if *first == revision => {}
                Some(first) => *first = format!("{first}; {revision}"),
                none => *none = Some(revision),
            },
            Tag::Disc(disc) => {
                self.disc = disc.number.or(self.disc);
                self.disc_count = disc.count.or(self.disc_count);
                self.side = disc.side.or(self.side);
            }
            Tag::Track(track) => self.track = Some(track),
            Tag::Flags(flags) => self.flags.extend(flags),
            Tag::Date(date) => self.date = Some(date),
            Tag::AltTitle(title) => self.alt_title = Some(title),
            Tag::TitleId(id) => self.set_title_id(id),
            Tag::Several(tags) => tags.into_iter().for_each(|tag| self.apply(tag)),
            Tag::Ignored => {}
        }
    }

    fn set_title_id(&mut self, id: String) {
        match &id[13..] {
            "000" => {}
            "800" => self.flags.push((Flag::Update, None)),
            _ => self.flags.push((Flag::AddOn, None)),
        }
        self.title_id = Some(id);
    }
}

/// Reads a file or folder name. `arcade` says that the name is an arcade set
/// name, which must not be split or interpreted.
pub fn parse(file_name: &str, arcade: bool) -> FileName {
    let (stem, extension) = split_extension(file_name);
    let mut name = FileName::default();
    if arcade {
        name.style = Style::Arcade;
        name.title = stem.to_string();
        name.title_raw = name.title.clone();
        name.sort_title = name.title.clone();
        return name;
    }
    if is_whdload(stem, &extension) {
        read_whdload(&mut name, stem);
        return name;
    }

    let segments = tags::segments(stem);
    name.style = tags::detect(&segments, &extension);
    let title = read_segments(&mut name, stem, &segments);
    set_title(&mut name, title);
    name
}

/// The title and the version in the description of an arcade set: `Orbit Kite (World, set 2)` is
/// `Orbit Kite` in the version `World, set 2`. Every bracket behind the title counts, as written.
/// One with more title behind it belongs to the title.
pub fn described(description: &str) -> (String, Option<String>) {
    let segments = tags::segments(description);
    let Some(last) = segments.iter().rposition(Segment::is_text) else {
        return (description.trim().to_string(), None);
    };
    let groups = segments[last + 1..].iter().map(|group| group.inner.trim());
    let version = groups.filter(|group| !group.is_empty()).collect::<Vec<_>>().join(", ");
    let title = title::display(description[..segments[last].end()].trim());
    (title, Some(version).filter(|version| !version.is_empty()))
}

/// Applies every tag and returns the part of the name that is the title.
fn read_segments<'a>(name: &mut FileName, stem: &'a str, segments: &[Segment<'a>]) -> &'a str {
    let style = name.style;
    let tags: Vec<Option<Tag>> = tags::classify_all(segments, style);
    // Unknown groups belong to the title only when more title text follows them.
    let last_text = segments.iter().rposition(Segment::is_text);
    let first_text = segments.iter().position(Segment::is_text);
    let mut title = None::<(usize, usize)>;
    let mut title_done = false;
    // Publisher is by position in TOSEC: the group right after the date.
    let mut publisher_next = false;
    let mut after_disc = false;

    for (i, (segment, tag)) in segments.iter().zip(tags).enumerate() {
        let inside_title =
            tag.is_none() && first_text.is_some_and(|f| i > f) && last_text.is_some_and(|l| i < l);
        if !title_done && (segment.is_text() || inside_title) {
            let start = title.map_or(segment.start, |t| t.0);
            title = Some((start, segment.end()));
            continue;
        }
        title_done |= title.is_some();

        let publisher = std::mem::take(&mut publisher_next);
        let disc_just_read = std::mem::take(&mut after_disc);
        if publisher && segment.open == Some('(') {
            if segment.inner != "-" {
                name.publisher = Some(segment.inner.to_string());
            }
            continue;
        }
        match tag {
            Some(tag) => {
                publisher_next = style == Style::Tosec && matches!(tag, Tag::Date(_));
                after_disc = matches!(tag, Tag::Disc(_));
                name.apply(tag);
            }
            None if disc_just_read && segment.open == Some('(') && style != Style::Tosec => {
                name.disc_title = Some(segment.inner.to_string());
            }
            None => name.unknown_tags.push(segment.written(stem).to_string()),
        }
    }
    title.map_or("", |(start, end)| stem[start..end].trim())
}

fn set_title(name: &mut FileName, title: &str) {
    let mut title = title.to_string();
    if name.style == Style::Tosec {
        // TOSEC writes the version after the title, outside any bracket.
        if let Some((rest, version)) = title::split_version(&title) {
            name.apply(Tag::Revision(version.to_string()));
            title = rest.to_string();
        }
    }
    name.title = title::display(&title);
    name.sort_title = title::sort(&title);
    name.title_raw = title;
}

/// `Star Hopper v1.2` has no extension, so only short names with a letter and a
/// few known long ones count.
fn split_extension(file_name: &str) -> (&str, String) {
    let trimmed = file_name.trim().trim_end_matches(['.', ' ']);
    let split = trimmed.rsplit_once('.').filter(|(stem, ext)| {
        let lower = ext.to_ascii_lowercase();
        !stem.is_empty()
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
            && ext.chars().any(|c| c.is_ascii_alphabetic())
            && (ext.len() <= 4
                || ["psexe", "minipsf", "scummvm", "squashfs"].contains(&lower.as_str()))
    });
    match split {
        Some((stem, ext)) => (stem.trim_end_matches(['.', ' ']), ext.to_ascii_lowercase()),
        None => (trimmed, String::new()),
    }
}

/// Amiga WHDLoad archives: `StarHopper_v1.2_AGA_2Disk.lha`.
fn is_whdload(stem: &str, extension: &str) -> bool {
    matches!(extension, "lha" | "lzx")
        && !stem.contains([' ', '(', '['])
        && stem.split('_').skip(1).any(title::is_version)
}

fn read_whdload(name: &mut FileName, stem: &str) {
    let mut parts = stem.split('_');
    let first = parts.next().unwrap_or(stem);
    name.style = Style::Whdload;
    for part in parts {
        let discs = part.strip_suffix("Disk").and_then(|n| n.parse().ok());
        if title::is_version(part) {
            name.apply(Tag::Revision(part.to_string()));
        } else if discs.is_some() {
            name.disc_count = discs;
        } else {
            name.unknown_tags.push(part.to_string());
        }
    }
    name.title = title::split_at_capitals(first);
    name.title_raw = first.to_string();
    name.sort_title = title::sort(&name.title);
}

/// A name without its disc tag, to group discs that have no playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscName {
    /// The name without extension, disc, track and disc title. Every other tag stays.
    pub rest: String,
    pub disc: u32,
    /// Sides of one disk are a second level below the disk number.
    pub side: Option<char>,
    /// Only when two files of one `rest` share a disc number does this tell them apart.
    pub disc_title: Option<String>,
}

/// `None` when the name has no disc or side tag. A group needs two or more
/// distinct disc numbers, which the caller checks.
pub fn disc_name(file_name: &str) -> Option<DiscName> {
    let (stem, extension) = split_extension(file_name);
    let segments = tags::segments(stem);
    let style = tags::detect(&segments, &extension);
    let mut rest = String::new();
    let mut found = None;
    let mut disc_title = None;
    let mut after_disc = false;
    for (segment, tag) in segments.iter().zip(tags::classify_all(&segments, style)) {
        let disc_just_read = std::mem::take(&mut after_disc);
        match tag {
            Some(Tag::Disc(disc)) if disc.number.is_some() || disc.side.is_some() => {
                let (number, side) = found.unwrap_or((None, None));
                found = Some((disc.number.or(number), disc.side.or(side)));
                after_disc = true;
            }
            Some(Tag::Track(_)) => {}
            None if disc_just_read && segment.open == Some('(') && style != Style::Tosec => {
                disc_title = Some(segment.inner.to_string());
            }
            _ => {
                rest.push_str(segment.written(stem));
                rest.push(' ');
            }
        }
    }
    let (number, side) = found?;
    Some(DiscName {
        rest: rest.split_whitespace().collect::<Vec<_>>().join(" "),
        disc: number.unwrap_or(1),
        side,
        disc_title,
    })
}
