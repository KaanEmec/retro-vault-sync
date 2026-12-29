//! One TOML file per target in `data/rules/`. Everything that differs between targets
//! and can be data is here, so a new target needs no code when a writer fits.

use crate::model::{Field, MediaType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// Same as the file name, such as `es-de-linux`.
    pub id: String,
    pub name: String,
    /// Name of the software shared by its variants, such as `es-de`.
    pub product: String,
    pub writer: Writer,
    /// Where the software runs: `windows`, `macos`, `linux`, `android`, `card`.
    pub runs_on: Vec<String>,
    /// Version the rules were taken from.
    pub version: String,
    /// Public links the rules come from.
    pub sources: Vec<String>,
    /// File in `data/folders/` with the target's folders and file types.
    pub folders: String,
    /// File systems the card may have. Empty means any.
    #[serde(default)]
    pub file_systems: Vec<String>,
    pub roms: Roms,
    #[serde(default)]
    pub bios: Option<String>,
    /// Places with saved games. Never written.
    #[serde(default)]
    pub saves: Vec<String>,
    /// Slots in the order they are filled. A vault kind without a slot is not kept.
    #[serde(default)]
    pub media: Vec<MediaSlot>,
    /// Details the target keeps. A vault field that is missing here is reported as lost.
    #[serde(default)]
    pub fields: BTreeMap<Field, FieldRule>,
    /// Caches to delete so that new games appear. `{folder}` is the system folder.
    #[serde(default)]
    pub delete: Vec<String>,
    /// Programs that must be closed before writing.
    #[serde(default)]
    pub close: Vec<String>,
    /// Folders with edits the launcher hasn't saved into its list yet.
    #[serde(default)]
    pub pending_edits: Vec<String>,
    /// Steps left for the person, three at most.
    #[serde(default)]
    pub steps: Vec<String>,
    /// Short help for "Games not showing up?".
    #[serde(default)]
    pub help: Vec<String>,
    /// Any one of these signs identifies the target.
    #[serde(default)]
    pub detect: Vec<Sign>,
    /// Options only one writer understands, such as the path of its list file.
    #[serde(default)]
    pub options: BTreeMap<String, String>,
    /// `None` means that nobody has tried it on the real thing.
    #[serde(default)]
    pub tried: Option<Tried>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Writer {
    /// EmulationStation `gamelist.xml`, including ES-DE.
    Gamelist,
    /// RetroArch `.lpl` playlists.
    Playlist,
    /// `miyoogamelist.xml`, `gamelist.xml` or `alias.txt` beside the games, or no list.
    ImgsFolder,
    /// MinUI family: `map.txt`.
    Minui,
    /// muOS name files and catalogue texts.
    Muos,
    /// Folders only, no list.
    Folders,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roms {
    /// Such as `ROMs/{folder}`.
    pub path: String,
    #[serde(default)]
    pub discs: DiscLayout,
    /// Whether games may lie in subfolders of the system folder.
    #[serde(default = "yes")]
    pub subfolders: bool,
}

fn yes() -> bool {
    true
}

/// How a game with several files is placed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiscLayout {
    /// The playlist beside a folder of the same name that holds the discs.
    #[default]
    Beside,
    /// `Game.m3u/Game.m3u`: a folder that stands for one file (ES-DE).
    FolderAsFile,
    /// The playlist, with discs in `.multi-disc/` (Onion).
    Hidden,
    /// `Game/Game.m3u`, with the discs in the same folder (MinUI).
    OwnFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaSlot {
    /// The target's own name, such as a gamelist tag or a folder.
    pub name: String,
    /// Vault kinds that may fill it, best first.
    pub from: Vec<MediaType>,
    /// Relative to the export root. `{folder}` system folder, `{dir}` subfolder of the game
    /// with a trailing `/`, `{stem}` file name without type, `{file}` file name, `{title}`
    /// sanitised title, `{ext}` file type.
    pub path: String,
    /// Accepted file types, best first. A picture of another type is converted to the first.
    pub formats: Vec<String>,
    /// Largest width and height in pixels.
    #[serde(default)]
    pub max: Option<[u32; 2]>,
    /// Exact canvas in pixels. The picture is fitted and centred on it.
    #[serde(default)]
    pub canvas: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRule {
    /// Name in the target's format.
    pub name: String,
    /// What the target changes, such as `rating in tenths`, shown in the report.
    #[serde(default)]
    pub changed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    /// Paths relative to the root that must all exist. `*` matches within one name.
    pub all: Vec<String>,
    /// Paths that must not exist.
    #[serde(default)]
    pub none: Vec<String>,
    /// File that names the version.
    #[serde(default)]
    pub version_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tried {
    pub version: String,
    pub device: String,
    pub date: String,
    pub by: String,
}

#[derive(Debug, thiserror::Error)]
#[error("{file}: {problem}")]
pub struct RuleError {
    pub file: String,
    pub problem: String,
}

impl Target {
    /// Reads and checks one rule file.
    pub fn parse(id: &str, text: &str) -> Result<Target, RuleError> {
        let error = |problem: String| RuleError { file: format!("{id}.toml"), problem };
        let target: Target = toml::from_str(text).map_err(|e| error(e.to_string()))?;
        if target.id != id {
            return Err(error(format!("id is {:?}", target.id)));
        }
        if target.sources.is_empty() {
            return Err(error("no source link".into()));
        }
        if target.steps.len() > 3 {
            return Err(error("more than three steps".into()));
        }
        Ok(target)
    }

    /// The rule for a field, or `None` when the target loses it.
    pub fn field(&self, field: Field) -> Option<&FieldRule> {
        self.fields.get(&field)
    }
}
