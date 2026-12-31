//! LaunchBox's names: its platforms, image types and region folders, how it names media files,
//! and the elements of its XML. The tables are in `data/launchbox/`, and `data/README.md`
//! explains them. LaunchBox publishes no file schema; the sources are in `data/SOURCES.md`.

use crate::model::{Field, MediaType};
use crate::systems::{self, System};
use std::sync::LazyLock;

/// One platform name and the vault console it means.
#[derive(Debug, PartialEq)]
pub struct Platform {
    /// LaunchBox's own name, such as `Sony Playstation` with a small s.
    pub name: &'static str,
    /// Vault console id. `None` when the platform holds games of several consoles or of none
    /// the vault knows; `note` says why, and the person chooses.
    pub system: Option<&'static str>,
    /// Why there is no console, or what else the platform holds.
    pub note: &'static str,
}

static PLATFORMS: LazyLock<Vec<Platform>> = LazyLock::new(|| {
    rows(include_str!("../../../data/launchbox/platforms.tsv"))
        .map(|[name, system, note]| Platform {
            name,
            system: Some(system).filter(|s| !s.is_empty()),
            note,
        })
        .collect()
});

/// LaunchBox's other names for its platforms, as `[platform, alternate]`.
static ALTERNATES: LazyLock<Vec<[&str; 2]>> =
    LazyLock::new(|| rows(include_str!("../../../data/launchbox/alternates.tsv")).collect());

static IMAGES: LazyLock<Vec<(&str, MediaType)>> = LazyLock::new(|| {
    rows(include_str!("../../../data/launchbox/images.tsv"))
        .map(|[name, kind]| {
            // The table is part of the program, and a test reads all of it.
            let kind = MediaType::parse(kind).unwrap_or_else(|| panic!("images.tsv: {kind}"));
            (name, kind)
        })
        .collect()
});

static REGIONS: LazyLock<Vec<[&str; 2]>> =
    LazyLock::new(|| rows(include_str!("../../../data/launchbox/regions.tsv")).collect());

/// Every platform in the table, in its order.
pub fn platforms() -> &'static [Platform] {
    &PLATFORMS
}

/// The row of a platform name, in any case. Some files escape `&` twice.
pub fn platform(name: &str) -> Option<&'static Platform> {
    let name = clean(name);
    platforms().iter().find(|p| p.name.to_lowercase() == name)
}

/// The vault console of a platform. A person can rename a platform and keep LaunchBox's name in
/// its `ScrapeAs`, so that is tried first. Another name is looked up like a folder name, which
/// finds names such as `Sega Mega Drive`, and among LaunchBox's alternate names, such as `PSX`.
/// Some alternates are loose, such as `MSX 2` for `Microsoft MSX`, so when the two lookups find
/// different consoles the person is asked. `None` means: ask the person.
pub fn system(name: &str, scrape_as: Option<&str>) -> Option<&'static System> {
    let mut names = scrape_as.into_iter().chain([name]).filter(|n| !n.trim().is_empty());
    names.find_map(|name| {
        let by_name = |name: &str| match platform(name) {
            Some(platform) => platform.system.and_then(systems::get),
            None => systems::find(&clean(name)),
        };
        let Some(own) = alternate(name).filter(|_| platform(name).is_none()) else {
            return by_name(name);
        };
        match (by_name(own), systems::find(&clean(name))) {
            (by_alternate, None) => by_alternate,
            (Some(a), Some(b)) if a.id == b.id => Some(a),
            _ => None,
        }
    })
}

/// LaunchBox's own name for one of its alternate names. `None` also when the name is an
/// alternate of several platforms, such as `NES/Famicom`.
pub fn alternate(name: &str) -> Option<&'static str> {
    let name = clean(name);
    let mut platforms = ALTERNATES.iter().filter(|[_, alternate]| clean(alternate) == name);
    let [platform, _] = platforms.next()?;
    platforms.all(|[other, _]| other == platform).then_some(*platform)
}

/// LaunchBox's name for a vault console, for an export.
pub fn platform_name(system: &str) -> Option<&'static str> {
    platforms().iter().find(|p| p.system == Some(system)).map(|p| p.name)
}

/// The vault kind of an image type folder, such as `Box - Front`. A type that isn't in the table
/// is `other`, so no picture is left behind.
pub fn image_kind(image_type: &str) -> MediaType {
    let image_type = image_type.trim();
    let known = IMAGES.iter().find(|(name, _)| name.eq_ignore_ascii_case(image_type));
    known.map_or(MediaType::Other, |(_, kind)| *kind)
}

/// The image type an export uses for a vault kind. `None` when LaunchBox has none.
pub fn image_type(kind: MediaType) -> Option<&'static str> {
    IMAGES.iter().find(|(_, k)| *k == kind).map(|(name, _)| *name)
}

/// The vault kind of a file in `Videos/<platform>/`: its sub-folder, or `""` for the folder
/// itself. Videos for a marquee screen are kept as `other`.
pub fn video_kind(folder: &str) -> MediaType {
    match folder.trim().to_lowercase().as_str() {
        "" | "recordings" | "trailer" | "theme" => MediaType::Video,
        _ => MediaType::Other,
    }
}

/// The vault region of a region folder, such as `USA` for `North America`. A region the vault
/// has no name for keeps LaunchBox's. `None`: the folder isn't a region LaunchBox looks in.
/// `<Game><Region>` uses the same names.
pub fn region(folder: &str) -> Option<&'static str> {
    let folder = folder.trim();
    REGIONS.iter().find(|[name, _]| name.eq_ignore_ascii_case(folder)).map(|[_, region]| *region)
}

/// The region folder an export uses for a vault region.
pub fn region_folder(region: &str) -> Option<&'static str> {
    REGIONS.iter().find(|[_, r]| *r == region).map(|[folder, _]| *folder)
}

/// Folders in `Images/` that hold no platform's games: art of platforms, playlists and
/// categories, and caches LaunchBox makes itself.
pub fn is_platform_image_folder(name: &str) -> bool {
    const OTHERS: [&str; 4] = ["platforms", "playlists", "platform categories", "media packs"];
    let name = name.to_lowercase();
    !OTHERS.contains(&name.as_str()) && !name.starts_with("cache-")
}

/// A title or platform name as LaunchBox puts it into a file name: `< > : " / \ | ? *`,
/// control characters and the apostrophe become `_`, and a run of `_` becomes one.
pub fn file_name(name: &str) -> String {
    let forbidden = |c: char| c.is_control() || "<>:\"/\\|?*'".contains(c);
    let mut out = String::with_capacity(name.len());
    for c in name.chars().map(|c| if forbidden(c) { '_' } else { c }) {
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// The file name of a game's picture, video or manual without its type, such as
/// `Vampire_s Voyage_ Dawn-01`. LaunchBox numbers them from 1.
pub fn media_name(title: &str, number: u32) -> String {
    format!("{}-{number:02}", file_name(title))
}

/// A media file name without its type, split into the name and its number, such as `-01`.
/// A title can end in a dash and digits itself, so try the whole name first.
pub fn split_number(stem: &str) -> (&str, Option<u32>) {
    match stem.rsplit_once('-') {
        Some((name, digits))
            if !name.is_empty()
                && !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (name, digits.parse().ok())
        }
        _ => (stem, None),
    }
}

/// How a record names itself, its game and its emulator. The spelling differs between records,
/// so match each exactly.
#[derive(Debug, PartialEq)]
pub struct Record {
    pub name: &'static str,
    pub id: Option<&'static str>,
    pub game: Option<&'static str>,
    pub emulator: Option<&'static str>,
}

const fn record(
    name: &'static str,
    id: Option<&'static str>,
    game: Option<&'static str>,
    emulator: Option<&'static str>,
) -> Record {
    Record { name, id, game, emulator }
}

/// The records of `Data/Platforms/*.xml`, `Data/Playlists/*.xml` and `Data/Emulators.xml`.
#[rustfmt::skip]
pub const RECORDS: &[Record] = &[
    record("Game", Some("ID"), None, Some("Emulator")),
    record("AdditionalApplication", Some("Id"), Some("GameID"), Some("EmulatorId")),
    record("AlternateName", None, Some("GameID"), None),
    record("CustomField", None, Some("GameID"), None),
    record("Mount", None, Some("GameID"), None),
    record("GameControllerSupport", None, Some("GameId"), None),
    record("Playlist", Some("PlaylistId"), None, None),
    record("PlaylistGame", None, Some("GameId"), None),
    record("Emulator", Some("ID"), None, None),
    record("EmulatorPlatform", None, None, Some("Emulator")),
];

/// Elements of `<Game>` that hold a vault detail, and how the value differs from the vault's.
/// Other elements are kept as they are. `<AlternateName><Name>` holds `alt_titles`.
#[rustfmt::skip]
pub const GAME_FIELDS: &[(&str, Field, &str)] = &[
    ("Title", Field::Title, ""),
    ("SortTitle", Field::SortTitle, "empty means the title"),
    ("Notes", Field::Description, ""),
    ("Developer", Field::Developer, ""),
    ("Publisher", Field::Publisher, ""),
    ("Genre", Field::Genre, "several joined with `; `"),
    ("Series", Field::Series, "several joined with `;`"),
    ("MaxPlayers", Field::Players, "the highest number; 0 means unknown"),
    ("ReleaseDate", Field::ReleaseDate, "a date and time; the first ten characters are the date"),
    ("StarRatingFloat", Field::Rating, "0 to 5; 0 means unrated"),
    ("StarRating", Field::Rating, "an older whole-number copy, for when StarRatingFloat is missing"),
    ("Rating", Field::AgeRating, "such as `E - Everyone`"),
    ("Region", Field::Region, "LaunchBox's region names, joined with `, `"),
    ("Favorite", Field::Favorite, ""),
    ("Hide", Field::Hidden, ""),
    ("Completed", Field::Completed, "replaced by Progress, which is text"),
    ("Broken", Field::Broken, ""),
    ("PlayCount", Field::PlayCount, ""),
    ("PlayTime", Field::PlayTime, ""),
    ("LastPlayedDate", Field::LastPlayed, "with a UTC offset"),
    ("Emulator", Field::Emulator, "the ID of an Emulator record"),
];

/// Lower case without escapes and extra spaces, for comparing names.
fn clean(name: &str) -> String {
    let name = name.replace("&amp;", "&").to_lowercase();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn rows<const N: usize>(table: &'static str) -> impl Iterator<Item = [&'static str; N]> {
    table.lines().skip(1).map(|line| {
        let mut cells = line.split('\t');
        std::array::from_fn(|_| cells.next().unwrap_or_default())
    })
}

#[cfg(test)]
mod launchbox_rules;
