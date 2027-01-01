//! One TOML file per target in `data/rules/`. Everything that differs between targets
//! and can be data is here, so a new target needs no code when a writer fits.
//! `data/README.md` explains how to write one.

use crate::model::{Field, MediaType};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::LazyLock;

static FILES: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../data/rules");

static TARGETS: LazyLock<Vec<Target>> = LazyLock::new(|| {
    let mut targets: Vec<Target> = FILES
        .files()
        .filter(|file| file.path().extension().is_some_and(|e| e == "toml"))
        .map(|file| {
            let id = file.path().file_stem().unwrap_or_default().to_string_lossy();
            // The files are part of the program, and a test reads every one of them.
            Target::parse(&id, file.contents_utf8().unwrap_or_default())
                .unwrap_or_else(|e| panic!("data/rules/{e}"))
        })
        .collect();
    targets.sort_by(|a, b| a.id.cmp(&b.id));
    targets
});

/// Every target the app knows, sorted by id.
pub fn all() -> &'static [Target] {
    &TARGETS
}

pub fn get(id: &str) -> Option<&'static Target> {
    all().iter().find(|t| t.id == id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// Same as the file name, such as `es-de-linux`.
    pub id: String,
    pub name: String,
    /// Name of the software shared by its variants, such as `es-de`.
    pub product: String,
    pub writer: Writer,
    /// Where the software runs: `windows`, `macos`, `linux`, `android`, `card`, `server`.
    pub runs_on: Vec<String>,
    /// Version the rules were taken from.
    pub version: String,
    /// Public links the rules come from.
    pub sources: Vec<String>,
    /// File in `data/folders/` with the target's folders and file types.
    pub folders: String,
    /// Each person names the consoles, and can keep the games anywhere. An export then looks for
    /// the name of a console among the lists and pictures too.
    #[serde(default)]
    pub own_names: bool,
    /// File systems the card may have. Empty means any.
    #[serde(default)]
    pub file_systems: Vec<String>,
    pub roms: Roms,
    /// Places of the game list. The first one that exists is updated, because a second list
    /// would hide it. If none exists, the first is created.
    #[serde(default)]
    pub lists: Vec<String>,
    /// How the launcher keeps the person's own game lists, or why it can't. Every rule file says.
    #[serde(default)]
    pub game_lists: GameLists,
    /// The place for lists that the launcher looks at last, below the root of the device's
    /// system. The export root is then a home folder two levels down, such as `/home/pi`.
    #[serde(default)]
    pub system_list: Option<String>,
    /// Files in which the launcher keeps the folders that it searches for games, one whole path on
    /// each line. The first one whose folder has the launcher's settings gets ours.
    #[serde(default)]
    pub folder_lists: Vec<String>,
    /// Folders of this file that the launcher's own settings can move, by the setting's name. When
    /// the one with the games is among them, the person can choose any folder for the games.
    #[serde(default)]
    pub moved_by: BTreeMap<String, String>,
    /// Folders that the launcher makes itself. Where the games' folder is without one of them,
    /// as on a memory card, the launcher uses the one in the home folder.
    #[serde(default)]
    pub kept_at_home: Vec<String>,
    /// File on the small partition the device starts from. The games are on another one.
    #[serde(default)]
    pub start_partition: Option<String>,
    #[serde(default)]
    pub bios: Option<String>,
    /// Folders with saved games. They can be the games' own folders, where the saves lie
    /// beside the games. The app never changes a file there that it didn't write.
    #[serde(default)]
    pub saves: Vec<String>,
    /// Folders among `saves` where no source settles which saves they hold. A backup leaves
    /// them out and says so, apart from the folders that `saves` names inside them. `*` stands
    /// for any one folder name.
    #[serde(default)]
    pub saves_unconfirmed: Vec<String>,
    /// Folder of RetroArch's settings, for products that come with RetroArch.
    #[serde(default)]
    pub retroarch: Option<String>,
    /// Where the emulator chosen for a whole console goes: `list` for ES-DE's tag in the game
    /// list, a `.conf` file for `key=value` lines, or an XML settings file of `<string>` entries.
    /// `None` when no source says where the launcher keeps it.
    #[serde(default)]
    pub console_emulator: Option<String>,
    /// A source shows only the core for a whole console, so only the core is written there. A
    /// name whose core doesn't tell it apart from the others is for single games only.
    #[serde(default)]
    pub console_core_only: bool,
    /// Slots in the order they are filled.
    #[serde(default)]
    pub media: Vec<MediaSlot>,
    /// Vault kinds without a slot. Together with `media` it names every kind.
    #[serde(default)]
    pub media_not_kept: Vec<MediaType>,
    /// Empty files the target needs, such as `.nomedia`.
    #[serde(default)]
    pub create: Vec<String>,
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
    /// What the person has to do before the export and the app can't check, such as quitting
    /// the launcher on a device.
    #[serde(default)]
    pub before: Vec<String>,
    /// Steps left for the person, three at most.
    #[serde(default)]
    pub steps: Vec<String>,
    /// The same, but only after an export that changed a game list.
    #[serde(default)]
    pub list_steps: Vec<String>,
    /// Short help for "Games not showing up?".
    #[serde(default)]
    pub help: Vec<String>,
    /// Any one of these signs identifies the target.
    #[serde(default)]
    pub detect: Vec<Sign>,
    /// Options only one writer understands. `OPTIONS` below names them.
    #[serde(default)]
    pub options: BTreeMap<String, String>,
    /// What no source settles, in plain words. Nobody should rely on a guess about it.
    #[serde(default)]
    pub not_established: Vec<String>,
    /// Signs of another program's own folder, such as Steam's `config/loginusers.vdf`. The
    /// export refuses a folder that has one, or lies below one.
    #[serde(default)]
    pub never_inside: Vec<String>,
    /// Products from `data/products.toml` that are changed as a whole only, such as a ready-made
    /// pack. The export refuses a folder that holds one, or lies in one.
    #[serde(default)]
    pub never_into: Vec<String>,
    /// More games than the launcher handles well. The plan says so above it.
    #[serde(default)]
    pub most_games: Option<usize>,
    /// `None` means that nobody has tried it on the real thing.
    #[serde(default)]
    pub tried: Option<Tried>,
}

/// Names allowed in [`Target::options`], so that a misspelt one is an error. The module of
/// each writer explains its own.
const OPTIONS: &[&str] = &[
    // What every device calls the export root, such as `/storage`. Playlists hold absolute paths.
    "device-root",
    // A path that fits the target better than a home folder, for the question about the root.
    "device-example",
    // Imgs folder and MinUI. With `console-config-needed`, the device shows no console without one.
    "console-config",
    "console-config-needed",
    "list-when",
    "section-groups",
    // Names of arcade sets. Cannoli's `map.txt` hides them.
    "title-file",
    // muOS
    "descriptions",
    "global-names",
    "names",
    // Steam ROM Manager
    "launcher",
    "launcher-options",
    // Attract-Mode
    "displays",
    "emulator-file",
];

/// Placeholders allowed in paths. [`MediaSlot::path`] explains the common ones. `{catalogue}`
/// is a console in muOS, `{tag}` the short name in a MinUI folder, `{list}` a game list's name.
#[rustfmt::skip]
const PLACEHOLDERS: &[&str] = &[
    "folder", "dir", "stem", "file", "title", "ext", "libretro", "catalogue", "tag", "list",
];

/// Placeholders allowed in [`GameLists::line`].
const LINE_PLACEHOLDERS: &[&str] = &["path", "root", "folder", "entry"];

const FILE_SYSTEMS: &[&str] = &["FAT32", "exFAT", "NTFS", "ext4", "btrfs"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Writer {
    /// EmulationStation `gamelist.xml`, including ES-DE.
    Gamelist,
    /// RetroArch `.lpl` playlists.
    Playlist,
    /// `miyoogamelist.xml`, `gamelist.xml` or `alias.txt` beside the games, or no list.
    ImgsFolder,
    /// MinUI family and Cannoli: `map.txt`.
    Minui,
    /// muOS name files and catalogue texts.
    Muos,
    /// HyperSpin 1's `<menu>` lists.
    Hyperspin,
    /// The same lists, and the text files of RetroFE's collections.
    Retrofe,
    /// Pegasus's `metadata.pegasus.txt` in each console folder.
    Pegasus,
    /// Folders only, no list.
    Folders,
    /// A list for the Manual parser of Steam ROM Manager.
    SteamRomManager,
    /// The XML files in LaunchBox's `Data/`.
    Launchbox,
    /// Lists, emulator files and tags of Attract-Mode.
    AttractMode,
}

/// The launcher's collections: one file for each of the person's game lists.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameLists {
    /// The file of a list. `{list}` is its name, which the launcher shows. A file ending in
    /// `.lpl` is a RetroArch playlist, any other has one [`GameLists::line`] for each game.
    #[serde(default)]
    pub path: Option<String>,
    /// How a line names a game: `{path}` is the launched file below the export root, `{root}`
    /// the export root as the device names it, `{folder}` the console folder and `{entry}` the
    /// game below it, as the launcher lists it.
    #[serde(default)]
    pub line: Option<String>,
    /// The launcher's settings file, which names the lists that it shows. The app changes it
    /// only after a yes of its own, because the person may have switched lists off there.
    #[serde(default)]
    pub switch: Option<String>,
    /// Names of the launcher's own files beside the lists, in any case.
    #[serde(default)]
    pub reserved: Vec<String>,
    /// Characters that make the launcher skip a list whose name has one.
    #[serde(default)]
    pub forbidden: String,
    /// The launcher skips a list with the name of one of its console folders, in any case. Only
    /// the names of the folder table are checked, not systems outside it such as ES-DE's `steam`.
    #[serde(default)]
    pub no_console_names: bool,
    /// The longest line in bytes that the launcher reads whole. A game with a longer one is left
    /// out of the list.
    #[serde(default)]
    pub longest_line: Option<usize>,
    /// Why the target can't take the lists, when it can't. Then nothing else is given.
    #[serde(default)]
    pub none: Option<String>,
    /// What the launcher does instead of keeping the order of a list, when a source says it.
    #[serde(default)]
    pub order: Option<String>,
}

impl GameLists {
    fn problem(&self) -> Option<String> {
        let path = match (&self.path, &self.none) {
            (Some(_), Some(_)) => return Some("game_lists has a path and says none".into()),
            (None, None) => return Some("game_lists needs a path or says why none".into()),
            (None, Some(_))
                if self.line.is_some() || self.switch.is_some() || self.order.is_some() =>
            {
                return Some("game_lists says none and gives more".into());
            }
            (None, Some(_)) => return None,
            (Some(path), None) => path,
        };
        if !path.contains("{list}") {
            return Some(format!("game list {path:?} has no {{list}}"));
        }
        let line = match (path.ends_with(".lpl"), self.line.as_deref()) {
            (true, None) => return None,
            (false, Some(line)) => line,
            _ => return Some("game_lists needs a line, unless it is a playlist".into()),
        };
        line.split('{').skip(1).find_map(|rest| {
            let name = rest.split('}').next().unwrap_or(rest);
            let known = LINE_PLACEHOLDERS.contains(&name);
            (!known).then(|| format!("unknown placeholder {{{name}}} in {line:?}"))
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roms {
    /// Such as `ROMs/{folder}`.
    pub path: String,
    /// Without the folder above them, the console folders can also lie in the root.
    #[serde(default)]
    pub or_in_root: bool,
    #[serde(default)]
    pub discs: DiscLayout,
    /// Whether games may lie in subfolders of the system folder.
    #[serde(default = "yes")]
    pub subfolders: bool,
    /// Deepest level of subfolders the target reads. Absent means any.
    #[serde(default)]
    pub max_depth: Option<u32>,
    /// The launcher lists every disc beside its playlist unless a hidden entry says otherwise.
    #[serde(default)]
    pub hide_discs: bool,
    /// The launcher finds artwork by itself. A file that is named as in the game database helps it,
    /// so the export offers such names.
    #[serde(default)]
    pub name_from_database: bool,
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
    /// The same for every game with several files, whatever they are, because a folder is one
    /// game and each file beside it another one (RomM).
    OneFolder,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaSlot {
    /// The target's own name, such as a gamelist tag or a folder.
    pub name: String,
    /// Vault kinds that may fill it, best first.
    pub from: Vec<MediaType>,
    /// Relative to the export root. `{folder}` system folder, `{libretro}` name of the system
    /// in the libretro database, `{dir}` subfolder of the game with a trailing `/`, `{stem}`
    /// file name without type, `{file}` file name, `{title}` title through
    /// `playlist::thumbnail_name`, `{ext}` file type.
    /// A folder that stands for a file keeps its type in `{stem}`.
    pub path: String,
    /// The target's name doesn't say what the picture shows, so a reader can only guess.
    #[serde(default)]
    pub guessed: bool,
    /// Accepted file types, best first. A picture of another type is converted to the first.
    pub formats: Vec<String>,
    /// Largest width and height in pixels.
    #[serde(default)]
    pub max: Option<[u32; 2]>,
    /// Exact canvas in pixels. The picture is fitted and centred on it.
    #[serde(default)]
    pub canvas: Option<[u32; 2]>,
    /// Files that the device makes out of our picture, which it then deletes. It shows the first
    /// one, or a smaller one of the others, also when there is a new picture.
    #[serde(default)]
    pub turned_into: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRule {
    /// Name in the target's format.
    pub name: String,
    /// What the target changes, such as `rating in tenths`, shown in the report.
    #[serde(default)]
    pub changed: Option<String>,
    /// Where the value goes instead of the game list: a settings file of `key=value` lines, or
    /// with `{folder}` a file for user data beside each list, as Recalbox 10 has, or a text file
    /// of its own, as in Attract-Mode.
    #[serde(default)]
    pub file: Option<String>,
    /// The vault's names that this version doesn't know although its product does.
    #[serde(default)]
    pub unknown: Vec<String>,
}

impl FieldRule {
    /// The value without the names that this version doesn't know. `None` when none is left.
    pub(crate) fn known<'a>(&self, value: &'a str) -> Option<Cow<'a, str>> {
        if self.unknown.is_empty() {
            return Some(value.into());
        }
        let names = value.split("; ").filter(|name| !self.unknown.iter().any(|not| not == name));
        let names: Vec<&str> = names.collect();
        (!names.is_empty()).then(|| names.join("; ").into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sign {
    /// Name of the drive, such as `EASYROMS`, or of the root folder with a `*`, such as
    /// `*coinops*`. It has to match as well.
    #[serde(default)]
    pub volume: Option<String>,
    /// Paths relative to the export root that must all exist. `*` matches within one name.
    pub all: Vec<String>,
    /// Paths that must not exist.
    #[serde(default)]
    pub none: Vec<String>,
    /// Text that must be near the start of a file, by path. For names many programs use.
    #[serde(default)]
    pub contains: BTreeMap<String, String>,
    /// File that names the version.
    #[serde(default)]
    pub version_file: Option<String>,
    /// What the sign alone says about the version, such as `2606 or later`.
    #[serde(default)]
    pub version: Option<String>,
    /// Only this program leaves it, so its product counts beside another one although it is weak.
    #[serde(default)]
    pub strong: bool,
    /// The sign doesn't fit when `version_file` names a version before this one, such as `10.1`.
    #[serde(default)]
    pub since: Option<String>,
    /// The sign doesn't fit when `version_file` names this version or a later one.
    #[serde(default)]
    pub before: Option<String>,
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
        let error = |problem| RuleError { file: format!("{id}.toml"), problem };
        let target: Target = toml::from_str(text).map_err(|e| error(e.to_string()))?;
        match target.problem(id) {
            Some(problem) => Err(error(problem)),
            None => Ok(target),
        }
    }

    /// The first mistake that the types alone don't catch.
    fn problem(&self, id: &str) -> Option<String> {
        if self.id != id {
            return Some(format!("id is {:?}", self.id));
        }
        if self.sources.is_empty() {
            return Some("no source link".into());
        }
        if let Some(link) = self.sources.iter().find(|s| !s.starts_with("https://")) {
            return Some(format!("source {link:?} is not a public link"));
        }
        if self.console_core_only && self.console_emulator.is_none() {
            return Some("console_core_only without console_emulator".into());
        }
        if self.console_emulator.is_some() && self.field(Field::Emulator).is_none() {
            return Some("console_emulator without an emulator field".into());
        }
        if self.steps.len() + self.list_steps.len() > 3 {
            return Some("more than three steps".into());
        }
        if let Some(name) = self.options.keys().find(|k| !OPTIONS.contains(&k.as_str())) {
            return Some(format!("unknown option {name:?}"));
        }
        if let Some(name) = self.file_systems.iter().find(|f| !FILE_SYSTEMS.contains(&f.as_str())) {
            return Some(format!("unknown file system {name:?}"));
        }
        for &kind in MediaType::ALL {
            let has_slot = self.media.iter().any(|slot| slot.from.contains(&kind));
            if has_slot == self.media_not_kept.contains(&kind) {
                return Some(format!("{kind} needs either a slot or a place in media_not_kept"));
            }
        }
        if let Some(slot) = self.media.iter().find(|s| s.from.is_empty() || s.formats.is_empty()) {
            return Some(format!("media slot {:?} has no kinds or no formats", slot.name));
        }
        self.game_lists.problem().or_else(|| self.templates().find_map(template_problem))
    }

    /// Every path in the file that may hold placeholders.
    pub(crate) fn templates(&self) -> impl Iterator<Item = &str> {
        let lists = [&self.lists, &self.saves, &self.create, &self.delete, &self.pending_edits];
        let folders = self.moved_by.values().chain(&self.start_partition);
        let folders = folders.chain(&self.kept_at_home).chain(&self.system_list);
        let folders = folders.chain(&self.folder_lists);
        let copies = self.media.iter().flat_map(|slot| &slot.turned_into);
        let fields = self.fields.values().filter_map(|f| f.file.as_ref());
        let fields = fields.chain(self.console_emulator.iter().filter(|path| *path != "list"));
        let game_lists = self.game_lists.path.iter().chain(&self.game_lists.switch);
        std::iter::once(&self.roms.path)
            .chain(&self.bios)
            .chain(&self.retroarch)
            .chain(self.media.iter().map(|slot| &slot.path))
            .chain(lists.into_iter().flatten())
            .chain(fields)
            .chain(game_lists)
            .chain(folders)
            .chain(copies)
            .map(String::as_str)
    }

    /// The same target where some folders lie elsewhere: each usual folder with its real one,
    /// or `None` for one that can't be reached. What belongs in there is left out then. An
    /// empty name is the export root.
    pub fn with_folders(&self, places: &[(&str, Option<String>)]) -> Target {
        let find = |path: &str| -> Option<String> {
            let inside = |usual: &str| path.strip_prefix(usual).filter(|r| r.starts_with('/'));
            let usual =
                places.iter().filter(|(usual, _)| *usual == path || inside(usual).is_some());
            match usual.max_by_key(|(usual, _)| usual.len()) {
                None => Some(path.to_string()),
                Some((usual, real)) => {
                    let path = real.clone()? + &path[usual.len()..];
                    Some(path.trim_start_matches('/').to_string())
                }
            }
        };
        let all = |paths: &[String]| paths.iter().filter_map(|path| find(path)).collect();
        let mut target = self.clone();
        target.roms.path = find(&self.roms.path).unwrap_or(target.roms.path);
        target.lists = all(&self.lists);
        target.saves = all(&self.saves);
        target.saves_unconfirmed = all(&self.saves_unconfirmed);
        target.bios = self.bios.as_deref().and_then(find);
        target.media.retain_mut(|slot| find(&slot.path).map(|path| slot.path = path).is_some());
        target
    }

    /// Whether the launcher takes no titles and no artwork from an export.
    pub fn keeps_only_games(&self) -> bool {
        self.media.is_empty() && self.fields.is_empty()
    }

    /// The rule for a field, or `None` when the target loses it.
    pub fn field(&self, field: Field) -> Option<&FieldRule> {
        self.fields.get(&field)
    }
}

fn template_problem(path: &str) -> Option<String> {
    if path.starts_with('/') || path.contains('\\') || path.split('/').any(|part| part == "..") {
        return Some(format!("path {path:?} must be relative and use /"));
    }
    path.split('{').skip(1).find_map(|rest| {
        let name = rest.split('}').next().unwrap_or(rest);
        let known = PLACEHOLDERS.contains(&name);
        (!known).then(|| format!("unknown placeholder {{{name}}} in {path:?}"))
    })
}

#[cfg(test)]
mod tests;
