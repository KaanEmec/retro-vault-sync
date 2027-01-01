//! The shared shape between every reader, the vault and every writer.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Defines an enum whose variants have one stable text name, used in the
/// catalog, in rule files and in the UI.
#[macro_export]
macro_rules! named_enum {
    ($(#[$doc:meta])* $name:ident {
        $($(#[$variant_doc:meta])* $variant:ident = $text:literal),+ $(,)?
    }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum $name { $($(#[$variant_doc])* #[serde(rename = $text)] $variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
            pub fn parse(text: &str) -> Option<$name> {
                match text { $($text => Some($name::$variant),)+ _ => None }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

named_enum! {
    /// A detail of a game. Values are text in one canonical form:
    /// - dates: `1998`, `1998-10` or `1998-10-03`, never more precise than the source
    /// - `Rating`: 0 to 1 as a decimal, such as `0.86`. Absent means unrated, `0` is a rating
    /// - `Players`: `1` or `1-4`
    /// - `PlayTime`: seconds. `LastPlayed`: `1998-10-03T12:30:00`
    /// - flags: `true` or `false`
    /// - `Revision`: what the screen calls the version, such as `Rev 1` or `World, set 1`
    /// - several genres, developers or publishers: joined with `; ` in source order
    Field {
        Title = "title",
        SortTitle = "sort_title",
        AltTitles = "alt_titles",
        Description = "description",
        Developer = "developer",
        Publisher = "publisher",
        Genre = "genre",
        Series = "series",
        Players = "players",
        ReleaseDate = "release_date",
        Rating = "rating",
        AgeRating = "age_rating",
        Region = "region",
        Language = "language",
        Revision = "revision",
        Favorite = "favorite",
        Hidden = "hidden",
        Completed = "completed",
        KidGame = "kid_game",
        Broken = "broken",
        PlayCount = "play_count",
        PlayTime = "play_time",
        LastPlayed = "last_played",
        Emulator = "emulator",
        Core = "core",
    }
}

named_enum! {
    /// Kinds of media. Region, language, disc and number are attributes of a file, not kinds.
    /// `Cover`, `PhysicalMedia`, `Screenshot`, `Video` and `Manual` are the five marks in the wide grid.
    MediaType {
        Cover = "cover",
        BackCover = "back_cover",
        Box3d = "box_3d",
        PhysicalMedia = "physical_media",
        Screenshot = "screenshot",
        TitleScreen = "title_screen",
        Logo = "logo",
        Marquee = "marquee",
        Fanart = "fanart",
        Mix = "mix",
        Bezel = "bezel",
        Map = "map",
        Video = "video",
        Manual = "manual",
        Other = "other",
    }
}

impl MediaType {
    /// Folder under `media/<system>/` in the vault.
    pub fn folder(self) -> &'static str {
        match self {
            MediaType::Cover => "covers",
            MediaType::BackCover => "back-covers",
            MediaType::Box3d => "3d-boxes",
            MediaType::PhysicalMedia => "physical-media",
            MediaType::Screenshot => "screenshots",
            MediaType::TitleScreen => "title-screens",
            MediaType::Logo => "logos",
            MediaType::Marquee => "marquees",
            MediaType::Fanart => "fanart",
            MediaType::Mix => "mixes",
            MediaType::Bezel => "bezels",
            MediaType::Map => "maps",
            MediaType::Video => "videos",
            MediaType::Manual => "manuals",
            MediaType::Other => "other",
        }
    }
}

pub type Fields = BTreeMap<Field, String>;

/// Everything a reader found in one library. Readers never decide about the vault
/// and never write.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceLibrary {
    /// Id of the recognised product, such as `es-de`, or `folders`.
    pub product: String,
    pub version: Option<String>,
    pub systems: Vec<SourceSystem>,
    pub entries: Vec<SourceEntry>,
    /// Entries of a game list whose game file isn't there. Their details and media can still
    /// go to a game that the vault has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unfiled: Vec<SourceEntry>,
    pub collections: Vec<SourceCollection>,
    /// Folders of pictures whose name doesn't say what they show. The person is asked once for
    /// each, and until then its pictures are [`MediaType::Other`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unnamed: Vec<UnnamedArtwork>,
    /// The game lists that the launcher uses, when it can keep them outside its folders of games.
    #[serde(default)]
    pub lists: Vec<PathBuf>,
    /// BIOS folders and files, and settings files worth keeping.
    pub system_paths: Vec<PathBuf>,
    pub settings: Vec<SettingsFile>,
    /// Things the person should know: unreadable lists, entries without a file, skipped logins.
    pub notes: Vec<Note>,
    /// Folders of `systems` that hold other things as well, such as Downloads. Only the files of
    /// the games in `entries` are read there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub listed_only: Vec<PathBuf>,
    /// Media with a name that is only nearly that of a game, so the person decides.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loose: Vec<SourceMedia>,
}

/// One folder of games in the source.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceSystem {
    /// Name of the folder in the source.
    pub folder: String,
    pub path: PathBuf,
    /// Vault system id, or `None` when it must be asked.
    pub system: Option<String>,
}

/// One menu item of the source. Its discs and tracks are found by the engine's grouping.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceEntry {
    /// Stable within the source: `<system folder>/<path relative to it>`, with `/`.
    pub key: String,
    pub folder: String,
    /// The launched file or folder.
    pub path: PathBuf,
    /// No list names it. Only its file type says that the launcher takes it for a game.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unlisted: bool,
    /// Vault system id, when the source names the console of the game and its folder holds
    /// several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The disc number and file of each disc, in order, when the source itself says which files
    /// are the discs of this game. Otherwise their names tell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discs: Vec<(u32, PathBuf)>,
    pub fields: Fields,
    /// The source's own text of `fields` that were converted, such as a rating.
    #[serde(default, skip_serializing_if = "Fields::is_empty")]
    pub raw: Fields,
    pub media: Vec<SourceMedia>,
    /// Fields without a place in [`Field`], as `(name, raw value)` in source order.
    pub extra: Vec<(String, String)>,
    /// Who gave each of `fields` and when, for a source that keeps it, such as a scraper's cache.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub provided: BTreeMap<Field, Provided>,
    /// SHA-1 of the launched file as the source recorded it, for an entry without its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    /// What other sites said beside `fields` and `media`, for a source that keeps several, such
    /// as a scraper's cache (D-101).
    #[serde(default, skip_serializing_if = "Alternatives::is_empty")]
    pub alternatives: Alternatives,
}

/// Values that a source keeps beside the ones it would use itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alternatives {
    /// Each differs from the field's value and from the others of its field.
    pub fields: Vec<OtherValue>,
    pub media: Vec<SourceMedia>,
}

impl Alternatives {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.media.is_empty()
    }
}

/// A value of a detail that another site gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OtherValue {
    pub field: Field,
    pub value: String,
    pub provided: Provided,
}

/// Where a value came from: the site or tool that gave it, and when, as
/// `2026-11-03T12:00:00Z` if the source says. A value fetched online also has the site's own id
/// of the game or picture, and the licence note of the site, because a vault gets shared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Provided {
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
}

/// `2026-01-01T00:00:00Z` for milliseconds since 1970, without a library for dates.
pub fn utc(millis: u64) -> String {
    let seconds = millis / 1000;
    let (days, time) = ((seconds / 86_400) as i64, seconds % 86_400);
    // From days to a date in the proleptic Gregorian calendar (Howard Hinnant's method).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (time / 3600, time % 3600 / 60, time % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceMedia {
    pub kind: MediaType,
    pub path: PathBuf,
    /// The source doesn't say what the picture shows, so the kind is a guess.
    #[serde(default)]
    pub guessed: bool,
    /// The source may have made the picture smaller than the original. It is no original, and
    /// never takes the place of a picture that a game has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub smaller: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provided: Option<Provided>,
    /// The region the source files the picture under, such as `USA`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnnamedArtwork {
    /// The console it belongs to, as the launcher names it.
    pub folder: String,
    /// The launcher's own name, such as `Artwork1`.
    pub name: String,
    /// Every picture in here has the kind that the person chooses.
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SourceCollection {
    pub name: String,
    /// Entry keys in order.
    pub entries: Vec<String>,
    /// Lines that lead to no entry.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsFile {
    pub path: PathBuf,
    pub emulator: String,
    /// `settings`, `core-options`, `override`, `remap`, `shader`.
    pub kind: String,
    pub system: Option<String>,
    pub entry_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Stable code for the UI, such as `broken-list` or `entry-without-file`.
    pub code: String,
    pub path: Option<PathBuf>,
    pub text: String,
}

/// One game as a writer sees it. The engine has already decided all paths.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExportGame {
    /// Vault system id.
    pub system: String,
    /// The target's folder for that system.
    pub folder: String,
    /// Launched file relative to the system's ROM folder, with `/`.
    pub entry: String,
    /// For a game that is a whole folder: the file in it that starts the game, relative like
    /// `entry`. Empty when the names of its files don't tell which one that is.
    pub starts: Option<String>,
    /// Vault values. Writers convert them with the target's rules.
    pub fields: Fields,
    /// Written media, relative to the export root, with `/`.
    pub media: Vec<(MediaType, String)>,
    pub moved: Moved,
    /// What the launcher finds pictures by, when it isn't just the title.
    pub picture_name: Option<String>,
    /// The title in the vault, when the one in `fields` has the version behind it.
    pub plain_title: Option<String>,
}

/// Folders that a card's own settings name instead of the usual ones, relative to the export
/// root, with `/`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Moved {
    pub games: Option<String>,
    pub pictures: Option<String>,
    /// Name of a media slot and its folder.
    pub slots: Vec<(String, String)>,
}

/// List files for one export. Paths are relative to the export root, with `/`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rendered {
    pub files: Vec<(String, Vec<u8>)>,
    /// Existing lists that can't be read and so must be left alone.
    pub unreadable: Vec<String>,
    /// Values the target can't take as they are, such as `title-shortened`.
    pub notes: Vec<Note>,
    /// Every emulator choice that the app has at the destination once these lists are there,
    /// by its key. Give it back as [`Choices::written`] next time, with the earlier value of
    /// each key whose file in [`Rendered::emulator_files`] wasn't written: see
    /// [`crate::write::written_after`].
    pub emulators: BTreeMap<String, String>,
    /// The file of each choice in [`Rendered::emulators`], and of each one taken back, by its key.
    pub emulator_files: BTreeMap<String, String>,
    /// Choices that someone changed at the destination since the app wrote them. They stay as
    /// they are there, until the person says yes to [`Choices::replace`].
    pub changed_there: Vec<ChangedThere>,
}

/// Emulator choices of one destination, besides each game's own in its fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choices {
    /// For whole consoles, by console id, as the target lists them.
    pub consoles: BTreeMap<String, String>,
    /// [`Rendered::emulators`] of the last export. A value that isn't chosen any more is unset
    /// at the destination, and one that someone changed there is left alone.
    pub written: BTreeMap<String, String>,
    /// Keys of [`ChangedThere`] that the person said yes to replacing.
    pub replace: BTreeSet<String>,
}

/// An emulator choice that differs at the destination from what the app wrote there last.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangedThere {
    pub key: String,
    /// The file it is in, relative to the export root.
    pub path: String,
    /// The value there now. Empty when it was taken back there.
    pub there: String,
    /// The value that the app would write. Empty to take it back.
    pub ours: String,
}
