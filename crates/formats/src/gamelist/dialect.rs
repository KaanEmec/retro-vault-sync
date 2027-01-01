//! What differs between the programs that share the `gamelist.xml` format, as data,
//! and the conversion between their values and the vault's.

use crate::model::Field;

/// Tag names and the field they hold.
type Tags = &'static [(&'static str, Field)];

pub struct Dialect {
    pub(super) tags: &'static [Tags],
    /// Tags that hold the path of a picture, video or document.
    pub(super) media: &'static [&'static str],
    /// Values that mean "not known", besides an empty text, `0`, `false` and `not-a-date-time`.
    not_known: &'static [(Field, &'static str)],
    /// A `<path>` without `./` in front still leads to the game.
    pub(super) bare_paths: bool,
    /// The program writes its paths without `./`.
    pub(super) writes_bare_paths: bool,
    /// `\` separates folders.
    pub(super) backslashes: bool,
    /// Which one counts when a tag appears twice: the last one with a value, or the first.
    pub(super) last_counts: bool,
    /// `TRUE` counts as `true`.
    any_case_flags: bool,
    /// Players are one number, the highest.
    one_player_number: bool,
    /// Ratings are used in tenths.
    rating_in_tenths: bool,
    /// Fields where a comma separates several values instead of the vault's `; `.
    with_comma: &'static [Field],
    /// Regions and languages are the short codes that choose a flag, such as `eu` and `en,fr`.
    short_codes: bool,
    /// Regions are Recalbox's codes with a comma between them. Others are dropped.
    region_codes: bool,
    /// A game's emulator counts only with a core beside it.
    pub(crate) needs_core: bool,
    /// The program only reads a list again when its size changes (Allium).
    pub(super) size_must_change: bool,
    /// Elements and attributes the program doesn't know are gone after it saves its list,
    /// even when the game itself wasn't changed.
    pub forgets_unknown_tags: bool,
}

const COMMON: Tags = &[
    ("name", Field::Title),
    ("desc", Field::Description),
    ("rating", Field::Rating),
    ("releasedate", Field::ReleaseDate),
    ("developer", Field::Developer),
    ("publisher", Field::Publisher),
    ("genre", Field::Genre),
    ("players", Field::Players),
    ("playcount", Field::PlayCount),
    ("lastplayed", Field::LastPlayed),
];
const SORT_NAME: Tags = &[("sortname", Field::SortTitle)];
const FLAGS: Tags =
    &[("favorite", Field::Favorite), ("hidden", Field::Hidden), ("kidgame", Field::KidGame)];
const EMULATOR: Tags = &[("emulator", Field::Emulator), ("core", Field::Core)];

const DEVELOPER: (Field, &str) = (Field::Developer, "unknown");
const PUBLISHER: (Field, &str) = (Field::Publisher, "unknown");
const GENRE: (Field, &str) = (Field::Genre, "unknown");

/// The 2014 release that all others come from.
static CLASSIC: Dialect = Dialect {
    tags: &[COMMON],
    media: &["image", "thumbnail"],
    not_known: &[DEVELOPER, PUBLISHER, GENRE, (Field::Players, "1")],
    bare_paths: false,
    writes_bare_paths: false,
    backslashes: false,
    last_counts: false,
    any_case_flags: false,
    one_player_number: true,
    rating_in_tenths: false,
    with_comma: &[],
    short_codes: false,
    region_codes: false,
    needs_core: false,
    size_must_change: false,
    forgets_unknown_tags: true,
};

static RETROPIE: Dialect = Dialect {
    tags: &[COMMON, SORT_NAME, FLAGS],
    media: &["image", "thumbnail", "video", "marquee"],
    bare_paths: true,
    forgets_unknown_tags: false,
    ..CLASSIC
};

/// ArkOS and dArkOS. `governor` is theirs alone and stays an extra.
static ARKOS: Dialect = Dialect { tags: &[COMMON, FLAGS, EMULATOR], ..RETROPIE };

/// Finds artwork by file name, so `<image>` and the like mean nothing to it.
static ES_DE: Dialect = Dialect {
    tags: &[
        COMMON,
        SORT_NAME,
        FLAGS,
        &[
            ("completed", Field::Completed),
            ("broken", Field::Broken),
            ("playtime", Field::PlayTime),
            ("altemulator", Field::Emulator),
        ],
    ],
    media: &[],
    not_known: &[
        DEVELOPER,
        PUBLISHER,
        GENRE,
        (Field::Players, "unknown"),
        (Field::ReleaseDate, "19700101T000000"),
    ],
    bare_paths: false,
    one_player_number: false,
    rating_in_tenths: true,
    ..RETROPIE
};

/// Daijisho finds artwork by file name too. Its import knows no value that means "not known".
static DAIJISHO: Dialect = Dialect { tags: &[COMMON], media: &[], not_known: &[], ..RETROPIE };

/// Batocera, KNULLI, ROCKNIX, AmberELEC and EmuELEC.
static BATOCERA: Dialect = Dialect {
    tags: &[
        COMMON,
        SORT_NAME,
        FLAGS,
        EMULATOR,
        &[
            ("family", Field::Series),
            ("region", Field::Region),
            ("lang", Field::Language),
            ("gametime", Field::PlayTime),
        ],
    ],
    media: &[
        "image",
        "thumbnail",
        "video",
        "marquee",
        "wheel",
        "fanart",
        "titleshot",
        "boxart",
        "boxback",
        "cartridge",
        "mix",
        "bezel",
        "magazine",
        "manual",
        "map",
    ],
    not_known: &[],
    bare_paths: false,
    last_counts: true,
    any_case_flags: true,
    one_player_number: false,
    short_codes: true,
    ..RETROPIE
};

/// From `LangParser.cpp` of batocera-emulationstation.
const REGIONS: [(&str, &str); 9] = [
    ("USA", "us"),
    ("Europe", "eu"),
    ("World", "wr"),
    ("Japan", "jp"),
    ("Brazil", "br"),
    ("Russia", "ru"),
    ("Korea", "kr"),
    ("China", "cn"),
    ("India", "in"),
];
/// The languages whose code there isn't the usual one.
const LANGUAGES: [(&str, &str); 5] =
    [("Ja", "jp"), ("Ko", "kr"), ("Zh", "cn"), ("El", "gr"), ("Sv", "sw")];

static RETROBAT: Dialect = Dialect { backslashes: true, ..BATOCERA };

/// From `Regions.cpp`, for the names that the vault uses. `Deserialize4Regions` drops a code it
/// doesn't know, and each code with a space before it. Export and Scandinavia have none.
const RECALBOX_REGIONS: [(&str, &str); 39] = [
    ("USA", "us"),
    ("Europe", "eu"),
    ("Japan", "jp"),
    ("World", "wor"),
    ("Asia", "asi"),
    ("Australia", "au"),
    ("Brazil", "br"),
    ("Canada", "ca"),
    ("China", "cn"),
    ("France", "fr"),
    ("Germany", "de"),
    ("Hong Kong", "hk"),
    ("Italy", "it"),
    ("Korea", "kr"),
    ("Netherlands", "nl"),
    ("Spain", "es"),
    ("Sweden", "se"),
    ("Taiwan", "tw"),
    ("UK", "uk"),
    ("Russia", "ru"),
    ("Latin America", "ame"),
    ("South Africa", "za"),
    ("New Zealand", "nz"),
    ("Singapore", "sg"),
    ("Ireland", "ie"),
    ("Switzerland", "ch"),
    ("Ukraine", "ua"),
    ("Austria", "at"),
    ("Belgium", "be"),
    ("Denmark", "dk"),
    ("Finland", "fi"),
    ("Greece", "gr"),
    ("Norway", "no"),
    ("Poland", "pl"),
    ("Portugal", "pt"),
    ("Argentina", "ar"),
    ("Mexico", "mx"),
    ("Israel", "il"),
    ("Czechia", "cz"),
];

/// `maps` holds `<map title="" path=""/>` elements. Up to 10.0.7 the cover is `thumbnail`, from
/// 10.1 it is `box`.
static RECALBOX: Dialect = Dialect {
    tags: &[COMMON, FLAGS, EMULATOR, &[("region", Field::Region), ("timeplayed", Field::PlayTime)]],
    media: &["image", "thumbnail", "video", "box", "logo", "manual", "map", "maps", "tips"],
    not_known: &[(Field::Players, "1")],
    writes_bare_paths: true,
    one_player_number: false,
    region_codes: true,
    needs_core: true,
    forgets_unknown_tags: true,
    ..RETROPIE
};

static ALLIUM: Dialect = Dialect { rating_in_tenths: true, ..MIYOO };

/// `miyoogamelist.xml` and the `gamelist.xml` of spruceOS and Allium. Onion reads only name
/// and image, but a list from another program may hold more, and that is worth keeping.
static MIYOO: Dialect = Dialect {
    media: &["image", "thumbnail"],
    not_known: &[DEVELOPER, PUBLISHER, GENRE],
    one_player_number: false,
    with_comma: &[Field::Genre],
    size_must_change: true,
    ..RETROPIE
};

/// From `gamelist_handler.py`. RomM takes regions and languages by their names. It splits these
/// three at the comma, and also `family`, `developer` and `publisher`, which the vault keeps as one
/// text.
static ROMM: Dialect = Dialect {
    tags: &[
        COMMON,
        SORT_NAME,
        &[("family", Field::Series), ("region", Field::Region), ("lang", Field::Language)],
    ],
    media: &[
        "cover",
        "backcover",
        "box3d",
        "physicalmedia",
        "screenshot",
        "title_screen",
        "marquee",
        "fanart",
        "miximage",
        "miximage_v2",
        "video",
        "manual",
        "image",
        "thumbnail",
    ],
    not_known: &[],
    one_player_number: false,
    with_comma: &[Field::Genre, Field::Region, Field::Language],
    ..RETROPIE
};

impl Dialect {
    /// The dialect of a product, such as `es-de`. RetroPie's is the closest to a list
    /// of unknown origin.
    pub fn of(product: &str) -> &'static Dialect {
        match product {
            "es-de" | "emudeck" | "retrodeck" => &ES_DE,
            "batocera" | "knulli" | "rocknix" | "amberelec" | "emuelec" => &BATOCERA,
            "retrobat" => &RETROBAT,
            "daijisho" => &DAIJISHO,
            "recalbox" => &RECALBOX,
            "arkos" | "darkos" => &ARKOS,
            "emulationstation" => &CLASSIC,
            "allium" => &ALLIUM,
            "romm" => &ROMM,
            "onion" | "miyoo-stock" | "spruceos" | "koriki" => &MIYOO,
            _ => &RETROPIE,
        }
    }

    pub(super) fn field(&self, tag: &str) -> Option<Field> {
        self.tags.iter().copied().flatten().find(|(name, _)| *name == tag).map(|(_, field)| *field)
    }

    /// A written path in one form: `Sea/Voyage.chd` below the system folder, or absolute.
    pub(super) fn file(&self, written: &str) -> String {
        let path = if self.backslashes { written.replace('\\', "/") } else { written.to_string() };
        let mut path = path.as_str();
        while let Some(rest) = path.strip_prefix("./") {
            path = rest;
        }
        path.to_string()
    }

    /// Whether the program itself finds a game by this path.
    pub(super) fn finds(&self, written: &str) -> bool {
        let dot = written.starts_with("./") || self.backslashes && written.starts_with(".\\");
        dot || is_absolute(written) || self.bare_paths && !written.starts_with("~/")
    }

    /// Reads a value as the vault stores it.
    pub(super) fn decode(&self, field: Field, raw: &str) -> Value {
        let raw = raw.trim();
        if raw.is_empty() || self.not_known.contains(&(field, raw)) {
            return Value::NotKnown;
        }
        let value = match field {
            Field::Rating => return rating(raw),
            Field::ReleaseDate | Field::LastPlayed if raw == "not-a-date-time" || raw == "0" => {
                return Value::NotKnown;
            }
            Field::ReleaseDate => release_date(raw),
            Field::LastPlayed => last_played(raw),
            Field::Players => players(raw),
            Field::PlayCount | Field::PlayTime => match raw.parse::<u64>() {
                Ok(0) => return Value::NotKnown,
                number => number.ok().map(|n| n.to_string()),
            },
            Field::Favorite | Field::Hidden | Field::KidGame | Field::Completed | Field::Broken => {
                let lower = raw.to_ascii_lowercase();
                match if self.any_case_flags { &lower } else { raw } {
                    "true" => Some("true".into()),
                    "false" => return Value::NotKnown,
                    _ => None,
                }
            }
            _ if self.with_comma.contains(&field) => {
                Some(raw.split(',').map(str::trim).collect::<Vec<_>>().join("; "))
            }
            Field::Region if self.short_codes => {
                let known = REGIONS.iter().find(|(_, code)| code.eq_ignore_ascii_case(raw));
                Some(known.map_or(raw, |(name, _)| *name).to_string())
            }
            Field::Region if self.region_codes => {
                let name = |written: &str| {
                    let is_it = |(name, code): &&(&str, &str)| {
                        code.eq_ignore_ascii_case(written) || name.eq_ignore_ascii_case(written)
                    };
                    let known = RECALBOX_REGIONS.iter().find(is_it).map(|(name, _)| *name);
                    let long = written.eq_ignore_ascii_case("United Kingdom").then_some("UK");
                    known.or(long).unwrap_or(written).to_string()
                };
                Some(raw.split(',').map(str::trim).map(name).collect::<Vec<_>>().join("; "))
            }
            Field::Language if self.short_codes => {
                let name = |code: &str| {
                    let known =
                        LANGUAGES.iter().find(|(_, short)| short.eq_ignore_ascii_case(code));
                    known.map_or_else(|| capitalised(code), |(name, _)| name.to_string())
                };
                Some(raw.split(',').map(str::trim).map(name).collect::<Vec<_>>().join("; "))
            }
            _ => Some(raw.to_string()),
        };
        value.map_or(Value::Odd, Value::Known)
    }

    /// Writes a vault value in the program's form. Empty when the program shows the same
    /// by leaving the tag out, `None` when the value can't be converted.
    pub(super) fn encode(&self, field: Field, value: &str) -> Option<String> {
        if value.is_empty() {
            return Some(String::new());
        }
        let text = self.convert(field, value)?;
        match self.decode(field, &text) {
            Value::Known(_) => Some(text),
            Value::NotKnown => Some(String::new()),
            Value::Odd => None,
        }
    }

    /// What the program makes of a vault value. `None` when it can't be converted.
    pub(crate) fn shown(&self, field: Field, value: &str) -> Option<String> {
        let text = self.convert(field, value)?;
        match self.decode(field, &text) {
            Value::Known(shown) => Some(shown),
            Value::NotKnown => Some(text),
            Value::Odd => None,
        }
    }

    fn convert(&self, field: Field, value: &str) -> Option<String> {
        let digits = |text: &str| text.replace(['-', ':'], "");
        Some(match field {
            Field::Rating if self.rating_in_tenths => {
                format!("{}", (value.parse::<f64>().ok()? * 10.0).round() / 10.0)
            }
            Field::ReleaseDate => {
                // The format has no shorter dates, so a year becomes its first of January.
                let date = digits(&release_date(&digits(value))?);
                format!("{date}{}T000000", &"0101"[date.len() - 4..])
            }
            Field::LastPlayed => digits(value),
            Field::Players if self.one_player_number => {
                value.rsplit('-').next().unwrap_or_default().to_string()
            }
            _ if self.with_comma.contains(&field) => value.replace("; ", ", "),
            // There is room for one region.
            Field::Region if self.short_codes => {
                let code = |name: &str| REGIONS.iter().find(|(known, _)| *known == name);
                value.split("; ").find_map(code).map_or(value, |(_, code)| *code).to_string()
            }
            Field::Region if self.region_codes => {
                let code = |name: &str| RECALBOX_REGIONS.iter().find(|(known, _)| *known == name);
                let codes: Vec<&str> =
                    value.split("; ").filter_map(code).map(|(_, code)| *code).collect();
                Some(codes.join(",")).filter(|codes| !codes.is_empty())?
            }
            Field::Language if self.short_codes => {
                let code = |name: &str| {
                    let known = LANGUAGES.iter().find(|(known, _)| *known == name);
                    known.map_or_else(|| name.to_lowercase(), |(_, code)| code.to_string())
                };
                value.split("; ").map(code).collect::<Vec<_>>().join(",")
            }
            // Control characters are not allowed in XML, not even as `&#7;`.
            _ => value.replace(|c: char| c.is_control() && !"\n\t".contains(c), ""),
        })
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Value {
    Known(String),
    /// Empty, or the program's own default.
    NotKnown,
    /// Not in the form this field has.
    Odd,
}

/// `en` as `En`, and nothing that is longer than a code.
fn capitalised(code: &str) -> String {
    match code.as_bytes() {
        [first, second] if code.is_ascii() => {
            [first.to_ascii_uppercase(), second.to_ascii_lowercase()]
                .map(char::from)
                .iter()
                .collect()
        }
        _ => code.to_string(),
    }
}

pub(super) fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
        || matches!(path.as_bytes(), [_, b':', b'/' | b'\\', ..] | [b'\\', b'\\', ..])
}

fn rating(raw: &str) -> Value {
    match raw.parse::<f64>() {
        Ok(0.0) => Value::NotKnown,
        Ok(rating) if (0.0..=1.0).contains(&rating) => Value::Known(rating.to_string()),
        _ => Value::Odd,
    }
}

/// `1`, `1-4`. An open range such as `2+` has no form in the vault.
pub(crate) fn players(raw: &str) -> Option<String> {
    let (low, high) = raw.split_once('-').unwrap_or((raw, raw));
    let (low, high): (u32, u32) = (low.trim().parse().ok()?, high.trim().parse().ok()?);
    match (low, high) {
        (0, _) => None,
        _ if low == high => Some(low.to_string()),
        _ if low < high => Some(format!("{low}-{high}")),
        _ => None,
    }
}

/// Year, month and day of `YYYYMMDD` with an optional time. A shorter date, or zeros for the
/// month or day, means that the rest isn't known.
pub(crate) fn release_date(raw: &str) -> Option<String> {
    let date = raw.split('T').next()?;
    if !matches!(date.len(), 4 | 6 | 8) || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize| date.get(from..from + 2).unwrap_or("00");
    match (&date[..4], part(4), part(6)) {
        ("0000", ..) => None,
        (_, month, day) if month > "12" || day > "31" => None,
        (year, "00", _) => Some(year.into()),
        (year, month, "00") => Some(format!("{year}-{month}")),
        (year, month, day) => Some(format!("{year}-{month}-{day}")),
    }
}

fn last_played(raw: &str) -> Option<String> {
    let date = release_date(raw).filter(|date| date.len() == 10)?;
    let time = raw.get(9..).unwrap_or("000000");
    if time.len() != 6 || !time.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{date}T{}:{}:{}", &time[..2], &time[2..4], &time[4..]))
}
