//! The shared shape between every reader, the vault and every writer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceMedia {
    pub kind: MediaType,
    pub path: PathBuf,
    /// The source doesn't say what the picture shows, so the kind is a guess.
    #[serde(default)]
    pub guessed: bool,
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
}
