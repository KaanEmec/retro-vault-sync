//! From the vault to a destination.
//!
//! [`plan::plan`] works out every file and writes nothing. [`journal::begin`] gives an
//! export its number and [`write::run`] carries the plan out.
//! [`report::Report`] says what the destination won't show, before and after. [`apps`] does
//! the same for several apps at one destination.
pub mod apps;
pub mod artwork;
mod assign;
pub mod changes_back;
pub mod check;
mod consoles;
pub mod destinations;
pub mod emulators;
mod game_lists;
mod gather;
#[cfg(test)]
mod given_up;
pub mod journal;
#[cfg(test)]
mod launchbox;
mod layout;
mod lists;
mod manifest;
mod media;
pub(crate) mod own;
pub mod place;
pub mod places;
pub mod plan;
mod proposal;
mod records;
pub mod report;
#[cfg(test)]
mod safety;
pub mod saves;
mod states;
#[cfg(test)]
mod testing;
mod transfer;
#[cfg(test)]
mod two_drives;
pub mod update;
#[cfg(test)]
mod versions;
pub mod warnings;
pub mod write;

use crate::Result;
use crate::drive::{check_same, size_on_drive};
use formats::model::{ChangedThere, ExportGame, MediaType};
use formats::rules::Target;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

pub use proposal::{Proposal, choose, propose};
pub use update::{Gone, GoneApp, Update};

/// What to send where. It is all that is needed to plan again, so an interrupted export
/// continues from it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Id of a rule file.
    pub target: String,
    pub root: PathBuf,
    /// Folders for the parts that the person keeps apart from `root`. Each stands for the
    /// target's usual folder of that part.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<place::Part, PathBuf>,
    /// The root as the device names it, such as `/storage/1A2B-3C4D`, when the person said so.
    #[serde(default)]
    pub root_on_device: Option<String>,
    /// The command that starts a game, for a target that needs one, when the person said so.
    #[serde(default)]
    pub launch_command: Option<String>,
    pub scope: Scope,
    /// Kinds of media that the person leaves out this time.
    #[serde(default)]
    pub without: Vec<MediaType>,
    /// Name games after the game database, where the launcher looks for artwork by file name.
    #[serde(default)]
    pub database_names: bool,
    /// What to do with files that someone else changed, by the path of the planned file. Without
    /// an answer they stay.
    #[serde(default)]
    pub answers: BTreeMap<String, Answer>,
    /// DAT file of the arcade sets that the destination's emulator takes.
    #[serde(default)]
    pub arcade_list: Option<PathBuf>,
    /// When this export updates a remembered destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<Update>,
    /// The person's game lists that go along, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub game_lists: Vec<i64>,
    /// A yes to switching the lists on in the launcher's settings, which changes them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub switch_on_lists: bool,
    /// Emulators the person chose for consoles and games at this destination.
    #[serde(default, skip_serializing_if = "Emulators::is_empty")]
    pub emulators: Emulators,
}

/// The emulators chosen at one destination, as its target lists them. A game's choice comes
/// before its console's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Emulators {
    /// By console id.
    pub consoles: BTreeMap<String, String>,
    /// By release id.
    pub games: BTreeMap<i64, String>,
    /// Every choice that the last export wrote there, by its key. One that isn't chosen any
    /// more is taken back, and one that someone changed there since is left alone.
    pub written: BTreeMap<String, String>,
    /// Keys of choices that someone changed there and that the person said yes to replacing.
    pub replace: BTreeSet<String>,
}

impl Emulators {
    pub fn is_empty(&self) -> bool {
        self.consoles.is_empty()
            && self.games.is_empty()
            && self.written.is_empty()
            && self.replace.is_empty()
    }
}

/// Whole consoles, with single games added and taken out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scope {
    pub systems: Vec<String>,
    pub added: Vec<i64>,
    pub removed: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Answer {
    Keep,
    /// Only the file that the person was shown, and nothing that comes to its place later.
    Replace {
        shown: Shown,
    },
}

/// Someone's file at the destination, as the plan found it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub path: String,
    pub size: u64,
    /// Only the content tells two files apart: some archives give every file the same time. Empty
    /// for a file that can't be read.
    pub sha256: String,
}

/// Everything an export will do.
#[derive(Debug, Clone)]
pub struct Plan {
    pub request: Request,
    /// With the folders as the launcher's settings at the destination have them.
    pub target: Cow<'static, Target>,
    pub places: places::Places,
    /// In the order of the places.
    pub drives: Vec<places::OnDrive>,
    /// The version that the launcher's own file names.
    pub launcher_version: Option<String>,
    /// The chosen games in order, also those that can't go along.
    pub games: Vec<PlannedGame>,
    /// Every file once, in the order they are written.
    pub files: Vec<PlannedFile>,
    /// What the destination won't show, the person's own edits first.
    pub losses: Vec<report::Loss>,
    pub covers: Vec<report::ChosenCover>,
    pub checks: warnings::Checks,
    pub notices: Vec<place::Notice>,
    /// What the lists can't take as it is: a path and a text.
    pub notes: Vec<(String, String)>,
    /// Emulator choices that someone changed at the destination since the last export. Each
    /// stays until its key is in [`Emulators::replace`].
    pub changed_choices: Vec<ChangedThere>,
    pub blockers: Vec<Blocker>,
    /// For an update: the games that the card's record lists for this vault and that are no
    /// longer chosen, or whose files are at a place that no app uses now.
    pub gone: Vec<Gone>,
    /// For an update: the apps that are no longer at the destination and whose own files are
    /// still there.
    pub gone_apps: Vec<GoneApp>,
    /// For an update: chosen games that are new at the destination, by position in `games`.
    pub added: Vec<usize>,
    /// For an update: chosen games that are there and change, by position in `games`.
    pub changed: Vec<usize>,
    /// The person's game lists that go along, in the order of the request.
    pub game_lists: Vec<PlannedList>,
    /// Games of the lists that this export leaves out and an earlier one left there, unchanged.
    pub(crate) kept_in_lists: HashMap<i64, ExportGame>,
    /// The launcher's settings file, when it doesn't show some of the lists yet.
    pub switch: Option<Switch>,
    /// Files that are there as this app needs them, whose line in the record doesn't name this
    /// app yet. The record needs it, or another app could take them away.
    pub(crate) unnoted: usize,
    /// The card carries the mark of a remembered destination that is elsewhere, as a copy does.
    /// The export gives it one of its own, also when nothing else is to write.
    pub(crate) is_copy: bool,
}

/// One of the person's game lists, as it will be at the destination.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedList {
    pub id: i64,
    pub name: String,
    /// Its file below the export root. `None` when it can't go along, and `why` says why.
    pub path: Option<String>,
    pub why: Option<String>,
    /// Its games, in its order.
    pub(crate) games: Vec<i64>,
    /// How many games the file names.
    pub entries: usize,
    /// Its games that won't be at the destination.
    pub missing: Vec<Missing>,
}

/// A game of a list that won't be at the destination.
#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub release: i64,
    pub title: String,
    /// Why it stays behind. `None` for a game that the person didn't choose for this export, which
    /// comes along when it is added.
    pub reason: Option<Reason>,
}

/// The launcher's settings file, which names the lists that it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Switch {
    pub path: String,
    /// The lists of this export that it doesn't show yet.
    pub names: Vec<String>,
    /// The file is there. Before the launcher's first start it isn't, and nothing can be switched on.
    pub is_there: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedGame {
    pub release: i64,
    /// The title in the vault, or the file name.
    pub title: String,
    pub system: String,
    /// The console's folder at the destination, or `None` when it has none.
    pub folder: Option<String>,
    /// Why the game stays behind.
    pub excluded: Option<Reason>,
    /// The launched file isn't at the destination yet.
    pub is_new: bool,
    /// An arcade BIOS or device set, which goes along for other games and isn't listed.
    pub needed: bool,
    /// What the lists say about it.
    pub(crate) listed: ExportGame,
    /// Discs and tracks that the launcher would list beside the game.
    pub(crate) hidden: Vec<String>,
    /// When it came into the vault. After a restore from a backup another game can get its id.
    pub(crate) added_at: String,
    /// Paths of files that an earlier game already brings.
    pub(crate) shared: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedFile {
    /// The usual path below the export root, with `/`. [`places::Places`] knows the real one.
    pub path: String,
    pub what: What,
    pub state: State,
    /// Bytes to write. An estimate for pictures that have to be converted.
    pub size: u64,
    /// Position in [`Plan::games`]. The first one, when games share the file.
    pub game: Option<usize>,
    /// All games that it is for, with a space between them. Each one is the id of the vault, the
    /// id of the game and when it was added. No other game ever has the same.
    pub(crate) games: String,
    /// Why it is excluded or conflicting.
    pub reason: Option<Reason>,
    /// The name it would have if the destination accepted it.
    pub renamed_from: Option<String>,
    pub(crate) source: Source,
    /// Fingerprint of what the bytes are made from.
    pub(crate) made_from: String,
    /// The file that is there now, and that a yes is about.
    pub shown: Option<Shown>,
    /// Size of the file that is there now.
    pub(crate) old_size: u64,
    /// The path in [`PlannedGame::listed`], when the file type turned out to be another one.
    pub(crate) planned_as: Option<String>,
    /// A picture of another file type that would be shown instead, so it has to go.
    pub(crate) replaces: Option<String>,
    /// Pictures that the device would show instead of this one. Most likely it made them out of
    /// our older picture, but the person may have put them there.
    pub(crate) old_copies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum What {
    Game,
    SystemFile,
    /// An empty file the target needs, such as `.nomedia`.
    Marker,
    Media(MediaType),
    List,
    /// One of the person's game lists, which is a whole file of its own.
    GameList,
}

formats::named_enum! {
    State {
        New = "new",
        Identical = "identical",
        /// The app wrote it before for this game and nobody changed it since, or it is a list.
        Updated = "updated",
        Excluded = "excluded",
        /// Someone else wrote or changed it, or it belongs to another game.
        Conflicting = "conflicting",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Source {
    /// A file of the vault, copied as it is.
    Vault {
        path: String,
        sha256: String,
    },
    /// A picture of the vault that is fitted into one of the target's slots.
    Picture {
        path: String,
        sha256: String,
        kind: MediaType,
        slot: usize,
    },
    Bytes(Vec<u8>),
}

/// Why something isn't written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "code")]
pub enum Reason {
    LeftOut,
    NoConsole,
    /// The card's launcher knows only the consoles that the card has settings for.
    NotSetUp,
    /// The settings of a server keep it from showing the games.
    Hidden {
        why: String,
    },
    /// A link there leads out of the chosen folder.
    Elsewhere {
        place: String,
    },
    MissingFile {
        name: String,
    },
    TooLarge,
    NameRefused,
    NameTaken {
        by: String,
    },
    /// Updates and add-ons.
    InstalledSeparately,
    ChangedThere,
    /// The app wrote it for another game, or out of another vault.
    OtherGame,
    /// A folder has the name of the file.
    FolderThere,
    /// A file has the name of a folder that the file needs.
    FileThere {
        name: String,
    },
    /// Damaged, or the system refuses it.
    UnreadableThere,
    UnreadableList,
    /// The path of a game is longer than a line that the launcher reads in a list.
    LineTooLong,
    Failed {
        why: String,
    },
}

impl Reason {
    pub fn text(&self) -> String {
        match self {
            Reason::LeftOut => "You left it out.".into(),
            Reason::NoConsole => "The destination has no folder for this console.".into(),
            Reason::NotSetUp => {
                "The device isn't set up for this console, so it wouldn't show the games.".into()
            }
            Reason::Hidden { why } => why.clone(),
            Reason::Elsewhere { place } => {
                format!("Its folder is a link to {place}, outside the chosen folder.")
            }
            Reason::MissingFile { name } => format!("{name} is missing in the vault."),
            Reason::TooLarge => "The drive can't hold a file of this size.".into(),
            Reason::NameRefused => "The drive can't hold this name, and it must not change.".into(),
            Reason::NameTaken { by } => format!("{by} uses the same name there."),
            Reason::InstalledSeparately => {
                "Updates and add-ons are installed in the emulator.".into()
            }
            Reason::ChangedThere => "Someone else wrote or changed this file.".into(),
            Reason::OtherGame => {
                "This file belongs to another game that the app exported here.".into()
            }
            Reason::FolderThere => {
                "A folder with this name is there. Rename or move it, or go on without this file."
                    .into()
            }
            Reason::FileThere { name } => format!(
                "{name} is a file there, and a folder is needed. Rename or move it, or go on \
                 without this file."
            ),
            Reason::UnreadableThere => "This file is there and can't be read.".into(),
            Reason::UnreadableList => "The list can't be read, so it stays as it is.".into(),
            Reason::LineTooLong => "Its path is longer than the launcher reads in a list.".into(),
            Reason::Failed { why } => why.clone(),
        }
    }

    /// The same without names and paths.
    fn name(&self) -> &'static str {
        match self {
            Reason::LeftOut => "left out",
            Reason::NoConsole => "no console folder",
            Reason::NotSetUp => "console not set up on the device",
            Reason::Hidden { .. } => "hidden by the settings of the server",
            Reason::Elsewhere { .. } => "outside the chosen folder",
            Reason::MissingFile { .. } => "missing in the vault",
            Reason::TooLarge => "too large for the drive",
            Reason::NameRefused => "name not possible",
            Reason::NameTaken { .. } => "name taken",
            Reason::InstalledSeparately => "installed separately",
            Reason::ChangedThere => "changed at the destination",
            Reason::OtherGame => "file of another game",
            Reason::FolderThere | Reason::FileThere { .. } => "file and folder with one name",
            Reason::UnreadableThere => "unreadable at the destination",
            Reason::UnreadableList => "unreadable list",
            Reason::LineTooLong => "path too long for the list",
            Reason::Failed { .. } => "not written",
        }
    }
}

/// Why an export can't start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocker {
    NothingChosen,
    Space {
        missing: u64,
        /// Where, when the export writes to several folders.
        folder: Option<PathBuf>,
    },
    ProgramOpen {
        name: String,
    },
    /// The lists hold absolute paths. The person has to say where the device sees the root.
    /// `why` says what was wrong with the path given.
    DeviceRoot {
        example: String,
        why: Option<&'static str>,
    },
    /// Nothing at the destination starts the games. The person has to name a command. `why`
    /// says what was wrong with the command given.
    LaunchCommand {
        example: &'static str,
        why: Option<&'static str>,
    },
    /// The games belong in another folder, and `text` names it.
    OtherFolder {
        text: String,
    },
}

impl Blocker {
    /// What an export that can't go on tells the person.
    fn text(&self) -> String {
        match self {
            Blocker::NothingChosen => "Nothing is left to export.".into(),
            Blocker::Space { missing, folder } => {
                let place = folder.as_ref().map(|folder| format!("in {}", folder.display()));
                let place = place.unwrap_or_else(|| "at the destination".into());
                format!("You need {} more space {place}.", size_text(*missing))
            }
            Blocker::ProgramOpen { name } => format!("Close {name} first."),
            Blocker::DeviceRoot { .. } => {
                "The game lists need the full path of this folder on the device.".into()
            }
            Blocker::LaunchCommand { .. } => {
                "The game list needs the command that starts a game.".into()
            }
            Blocker::OtherFolder { text } => text.clone(),
        }
    }
}

/// `4.1 GB`, in the units of the window. Rounded up, because it is said how much to free.
fn size_text(bytes: u64) -> String {
    let units = [(1 << 40, "TB"), (1 << 30, "GB"), (1 << 20, "MB")];
    match units.into_iter().find(|(unit, _)| bytes >= *unit) {
        Some((unit, name)) => {
            format!("{} {name}", (bytes as f64 / unit as f64 * 10.0).ceil() / 10.0)
        }
        None => format!("{} KB", bytes.div_ceil(1 << 10)),
    }
}

/// Whatever the app takes away and can't make again is moved here.
const KEPT: &str = ".retro-vault-sync/kept";

fn moved_text(names: &str) -> String {
    format!("{names} will move to {KEPT} there. The device would show it instead of new pictures.")
}

/// The first of many names, for a text of one line.
fn first_of(names: &[&String]) -> Option<String> {
    let first = names.first()?;
    Some(match names.len() {
        1 => first.to_string(),
        count => format!("{first} and {} more", count - 1),
    })
}

impl PlannedFile {
    /// Tells which pictures have to make room for this one.
    pub fn moved(&self) -> Option<String> {
        let names = self.old_copies.join(", ");
        (!names.is_empty()).then(|| moved_text(&names))
    }

    /// Nothing can be written before the person moves away what is there.
    pub fn is_blocked(&self) -> bool {
        matches!(self.reason, Some(Reason::FolderThere | Reason::FileThere { .. }))
    }

    /// Someone's or the app's own older picture, which goes once the lists name this one.
    pub(crate) fn older(&self) -> Option<&String> {
        self.replaces.as_ref().filter(|older| **older != self.path)
    }
}

impl Plan {
    pub fn count(&self, state: State) -> usize {
        self.files.iter().filter(|file| file.state == state).count()
    }

    /// Tells which pictures have to make room for new ones, all together.
    pub fn moved(&self) -> Option<String> {
        let names: Vec<&String> = self.files.iter().flat_map(|file| &file.old_copies).collect();
        first_of(&names).map(|names| moved_text(&names))
    }

    /// Space that these files take on the destination's drives once they are there.
    pub fn size(&self, which: impl Fn(&PlannedFile) -> bool) -> u64 {
        let files = self.files.iter().filter(|file| which(file));
        files.map(|file| self.on_drive(file, file.size)).sum()
    }

    /// The space that will be taken on each drive. Folders on one drive count together, under the
    /// first of them.
    pub fn sizes(&self) -> Vec<(&places::OnDrive, u64)> {
        let size = |first| self.size(|file| self.is_written(file) && self.drive(file) == first);
        self.first_on_drive().map(|first| (&self.drives[first], size(first))).collect()
    }

    /// Positions of the places without those on the drive of an earlier one.
    fn first_on_drive(&self) -> impl Iterator<Item = usize> {
        (0..self.drives.len()).filter(|at| self.first_on_same_drive(*at) == *at)
    }

    fn first_on_same_drive(&self, at: usize) -> usize {
        let volume = &self.drives[at].identity.volume;
        self.drives.iter().position(|on| on.identity.volume == *volume).unwrap_or(at)
    }

    /// The first place on the drive that this file goes to.
    fn drive(&self, file: &PlannedFile) -> usize {
        self.first_on_same_drive(self.places.split(&file.path).0)
    }

    /// Every folder is still the one that the plan was made for.
    fn check_same(&self) -> Result<()> {
        self.drives.iter().try_for_each(|on| check_same(&on.identity))
    }

    /// Space that `size` bytes take where this file goes.
    fn on_drive(&self, file: &PlannedFile, size: u64) -> u64 {
        size_on_drive(size, self.drives[self.places.split(&file.path).0].space.block)
    }

    /// Games that will be at the destination, without the sets that others need.
    pub fn included(&self) -> impl Iterator<Item = &PlannedGame> {
        self.games.iter().filter(|game| game.excluded.is_none() && !game.needed)
    }

    pub fn is_up_to_date(&self) -> bool {
        !self.files.iter().any(|file| self.is_written(file))
            && self.removed().is_empty()
            && self.unnoted == 0
            && !self.is_copy
    }

    pub fn is_written(&self, file: &PlannedFile) -> bool {
        match file.state {
            State::New | State::Updated => true,
            State::Conflicting if file.is_blocked() => false,
            State::Conflicting => match (self.request.answers.get(&file.path), &file.shown) {
                (Some(Answer::Replace { shown }), Some(now)) => shown == now,
                _ => false,
            },
            State::Identical | State::Excluded => false,
        }
    }
}
