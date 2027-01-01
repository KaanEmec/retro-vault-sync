//! What to know about the card or folder of an export.

use super::check::check;
use super::places::{OnDrive, Places};
use super::{Blocker, Request, consoles};
use crate::drive::{self, Drive, check_closed, drive_of};
use crate::file_names::FileSystem;
use crate::vault::Vault;
use crate::{Error, Result};
use formats::detect::{Found, detect};
use formats::rules::{self, Target};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::Path;

/// Something the person should know. It doesn't stop the export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "code")]
pub enum Notice {
    /// The launcher takes nothing but the games. It is the first notice.
    OnlyGames,
    /// The card has none of the target's files, as if its handheld never started with it.
    NotPrepared,
    /// The device can't read a card in this format.
    FileSystem { found: String, wanted: String },
    /// Another connected card belongs to the same system, and devices often use only one.
    SecondCard { name: String },
    /// The rules were taken from another version.
    OtherVersion { found: String, rules: String },
    /// The card's settings for a console can't be followed, so its games go to the usual folder.
    ConsoleSettings { folder: String, problem: String },
    /// The device takes a console's titles from another file than the one that is written.
    MovedList { folder: String, list: String },
    /// The device takes titles from a file that the settings name, and they name none.
    NoTitles { folder: String },
    /// The games of a console are their own pictures, as with PICO-8 carts.
    OwnPictures { folder: String },
    /// Edits the launcher hadn't saved into its list. The export puts them in.
    UnsavedEdits { files: usize },
    /// A part of the library is outside the chosen folder, so the export doesn't change it.
    Elsewhere {
        what: Part,
        /// The consoles concerned. Empty for all of them.
        folders: Vec<String>,
        place: String,
        /// The folder to choose instead, when there is one.
        choose: Option<String>,
    },
    /// The launcher's settings name a place on the device that is taken for a folder in the chosen
    /// one, only because both have the same name.
    TakenByName { settings: String, folder: String },
    /// The launcher uses a new list beside the games from now on, and not the one that is outside
    /// the chosen folder.
    HiddenLists { folders: Vec<String>, place: String },
    /// The launcher doesn't look so deep into folders, so these games lie higher up.
    Flattened { games: usize, depth: u32 },
    /// The launcher's settings look for a console somewhere else than an export puts it.
    OtherFolder { text: String },
    /// The app put these games there before under another name. It deletes nothing by itself.
    OtherNames { games: usize },
    /// More games than the launcher handles well.
    ManyGames { games: usize, most: usize },
    /// Files that nothing chosen needs stay, because the launcher's lists are its menu and would
    /// still show their games without them.
    StayListed { games: usize },
    /// Games whose files get other names than another app at the destination gives them, so they
    /// are there twice.
    NotShared { games: usize, app: String },
    /// Games that share a title with another one of their console in this export, so the lists say
    /// their version behind it. The titles in the vault stay.
    LongerTitles { games: usize },
    /// An app that is no longer at the destination left files there. Its settings and the lists
    /// that keep the person's edits stay, and so do its files in folders apart from the plan's.
    AppGone { app: String, kept: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Games,
    Pictures,
    Lists,
    SystemFiles,
}

impl Part {
    pub fn noun(self) -> &'static str {
        match self {
            Part::Games => "games",
            Part::Pictures => "pictures",
            Part::Lists => "game lists",
            Part::SystemFiles => "system files",
        }
    }
}

impl Notice {
    pub fn text(&self) -> String {
        match self {
            Notice::OnlyGames => "Titles and artwork stay in your vault.".into(),
            Notice::NotPrepared => "This card has no files of the chosen system. Start the \
                 handheld with it once, or check that this is the right card."
                .into(),
            Notice::FileSystem { found, wanted } => {
                format!("The card is formatted as {found}. The device reads {wanted}.")
            }
            Notice::SecondCard { name } => format!(
                "{name} is a card of the same system. If the handheld takes its games from \
                 that card, export to it."
            ),
            Notice::OtherVersion { found, rules } => {
                format!("The card has version {found}. The app knows version {rules}.")
            }
            Notice::ConsoleSettings { folder, problem } => format!(
                "The card's settings for {folder} can't be followed: {problem}. The games go to \
                 the usual folder, and the device may look in another one."
            ),
            Notice::MovedList { folder, list } => format!(
                "The card's settings take the titles for {folder} from {list}. The export \
                 doesn't change that file, so the device may show other titles."
            ),
            Notice::NoTitles { folder } => format!(
                "The card's settings for {folder} name no file for titles, so its games show \
                 their file names."
            ),
            Notice::OwnPictures { folder } => format!(
                "The games in {folder} are their own pictures on this card, so their covers \
                 aren't copied."
            ),
            Notice::UnsavedEdits { files } => format!(
                "The launcher left {files} unsaved edits. They go into its list with this \
                 export."
            ),
            Notice::Elsewhere { what, folders, place, choose } => {
                elsewhere(*what, folders, place, choose.as_deref())
            }
            Notice::TakenByName { settings, folder } => format!(
                "The launcher's settings keep the games in {settings}. The export takes that for \
                 {folder}, because the folders have the same name. If the launcher's \
                 folder is on another storage, the games don't show up there."
            ),
            Notice::HiddenLists { folders, place } => format!(
                "The launcher takes the games of {} from a new list beside them from now on. It \
                 has everything from the old one, which stays in {place} and isn't used any more.",
                folders.join(", ")
            ),
            Notice::Flattened { games, depth } => {
                let folders = if *depth == 1 { "folder" } else { "folders" };
                let moved = match games {
                    1 => "1 game from a deeper folder goes".into(),
                    _ => format!("{games} games from deeper folders go"),
                };
                format!("The device finds games only {depth} {folders} deep. {moved} higher up.")
            }
            Notice::OtherFolder { text } => text.clone(),
            Notice::OtherNames { games: 1 } => "1 game is there under another name as well, from \
                 an earlier export. That file stays, so the game shows up twice."
                .into(),
            Notice::OtherNames { games } => format!(
                "{games} games are there under another name as well, from an earlier export. \
                 Those files stay, so the games show up twice."
            ),
            Notice::ManyGames { games, most } => format!(
                "You chose {games} games. This launcher gets slow with more than {most}, so \
                 choose your favourites or a few consoles."
            ),
            Notice::StayListed { games } => format!(
                "{} files that nothing chosen needs. The app can't take {} off this launcher's \
                 lists yet, so the files stay.",
                if *games == 1 { "1 game has".into() } else { format!("{games} games have") },
                if *games == 1 { "it" } else { "them" }
            ),
            Notice::LongerTitles { games: 1 } => "1 game shares its title with another one, so \
                 its version stands behind the title there. The title in your vault stays."
                .into(),
            Notice::LongerTitles { games } => format!(
                "{games} games share their titles with others, so their versions stand behind \
                 the titles there. The titles in your vault stay."
            ),
            Notice::AppGone { app, kept } => format!(
                "{app} is no longer at the destination. {}Its files in folders apart from this \
                 destination aren't offered for removal.",
                match kept {
                    0 => String::new(),
                    1 => "1 of its files stays: its settings or a list with edits. ".into(),
                    _ => format!("{kept} of its files stay: its settings and lists with edits. "),
                }
            ),
            Notice::NotShared { games, app } => format!(
                "{} other names than {app} gives them, so {} there twice.",
                if *games == 1 {
                    "1 game's files get".into()
                } else {
                    format!("{games} games' files get")
                },
                if *games == 1 { "it is" } else { "they are" }
            ),
        }
    }
}

fn elsewhere(what: Part, folders: &[String], place: &str, choose: Option<&str>) -> String {
    let (name, result) = match what {
        Part::Games => ("games", "so they are left out"),
        Part::Pictures => ("pictures and videos", "so none are copied"),
        Part::Lists => {
            ("game lists", "so the lists stay as they are and new games show file names")
        }
        Part::SystemFiles => ("system files", "so none are copied"),
    };
    let of =
        if folders.is_empty() { String::new() } else { format!(" for {}", folders.join(", ")) };
    let text = format!("The {name}{of} are kept in {place}, outside the chosen folder, {result}.");
    match choose {
        Some(folder) => format!("{text} To export them too, choose {folder} instead."),
        None => text,
    }
}

pub(super) struct Look {
    /// With the folders as the launcher's settings at the destination have them.
    pub target: Cow<'static, Target>,
    pub places: Places,
    /// In the order of the places.
    pub drives: Vec<OnDrive>,
    pub launcher_version: Option<String>,
    pub notices: Vec<Notice>,
    pub blockers: Vec<Blocker>,
}

pub(super) fn look(vault: &Vault, request: &Request, target: &'static Target) -> Result<Look> {
    let mut places = Places::new(request, target)?;
    let drive = drive_of(&request.root)?;
    let (mut from_settings, mut stops) = (Vec::new(), Vec::new());
    let followed = consoles::follow(&mut places, target, &mut from_settings, &mut stops);
    check(vault, &places, &followed)?;
    let here = recognise(&request.root, target);
    let runs_on_card = target.runs_on.iter().all(|system| system == "card");
    let is_card = runs_on_card && same_place(&drive.mount, &request.root);
    let second = match is_card {
        false => None,
        true => drive::drives()?.into_iter().find(|other| {
            let connected = other.removable && other.space.is_some() && other.mount != drive.mount;
            connected && recognise(&other.mount, target).is_some()
        }),
    };
    let recognised = here.is_some();
    let launcher_version = here.and_then(|found| found.version);
    let mut blockers = Vec::new();
    for name in &target.close {
        match check_closed(std::slice::from_ref(name)) {
            Err(Error::Refused(_)) => blockers.push(Blocker::ProgramOpen { name: name.clone() }),
            other => other?,
        }
    }
    if let Some(file) = &target.start_partition
        && request.root.join(file).is_file()
    {
        let text = format!(
            "This is the partition that the device starts from. The games are on another one. If \
             this computer doesn't show it, it has a format that only Linux reads. Then export to \
             the device over the network, with {} running.",
            target.name
        );
        blockers.push(Blocker::OtherFolder { text });
    }
    let mut notices = notices(target, is_card, recognised, launcher_version.as_deref(), second);
    notices.extend(wrong_format(target, &drive.file_system).filter(|_| is_card));
    notices.extend(from_settings);
    blockers.extend(stops);
    Ok(Look {
        drives: places.folders().map(OnDrive::of).collect::<Result<_>>()?,
        target: followed,
        places,
        notices,
        launcher_version,
        blockers,
    })
}

/// The product's own files in this folder, also inside another product such as EmuDeck. They can
/// be of another version for the same devices, which the notices name then.
fn recognise(root: &Path, target: &Target) -> Option<Found> {
    let mut found = detect(root);
    while let Some(this) = found.pop() {
        if this.product == target.product
            && this.targets.iter().any(|id| {
                *id == target.id
                    || rules::get(id).is_some_and(|other| other.runs_on == target.runs_on)
            })
            && same_place(&this.root, root)
        {
            return Some(this);
        }
        found.extend(this.inside.map(|inside| *inside));
    }
    None
}

fn notices(
    target: &Target,
    is_card: bool,
    recognised: bool,
    version: Option<&str>,
    second: Option<Drive>,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    if is_card && !recognised && !target.detect.is_empty() {
        notices.push(Notice::NotPrepared);
    }
    notices.extend(second.map(|drive| Notice::SecondCard { name: drive.name }));
    // `10 or later` can be the version of the rules, and `9.2.3-Pulstar` is 9.2.3 by its name.
    let is_named = |rest: &str| {
        rest.strip_prefix('-').is_some_and(|name| name.starts_with(char::is_alphabetic))
    };
    let same = |found: &str| {
        target.version.contains(found.trim_end_matches(" or later"))
            || found.strip_prefix(&target.version).is_some_and(is_named)
    };
    if let Some(found) = version.filter(|found| !same(found)) {
        let rules = target.version.clone();
        notices.push(Notice::OtherVersion { found: found.into(), rules });
    }
    notices
}

fn wrong_format(target: &Target, file_system: &str) -> Option<Notice> {
    let found = FileSystem::parse(file_system)?;
    let reads = |name: &String| FileSystem::parse(name) == Some(found);
    let wanted = &target.file_systems;
    (!wanted.is_empty() && !wanted.iter().any(reads))
        .then(|| Notice::FileSystem { found: file_system.into(), wanted: wanted.join(" or ") })
}

/// The drive's own rules, and those of the system that will read it.
pub(super) fn name_rules(file_system: &str, target: &Target) -> Vec<FileSystem> {
    let mut rules = vec![FileSystem::parse(file_system).unwrap_or(FileSystem::ExFat)];
    for (system, rule) in [("windows", FileSystem::Ntfs), ("android", FileSystem::Android)] {
        if target.runs_on.iter().any(|runs_on| runs_on == system) && !rules.contains(&rule) {
            rules.push(rule);
        }
    }
    rules
}

fn same_place(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(name: &str) -> Drive {
        Drive {
            name: name.into(),
            mount: format!("/Volumes/{name}").into(),
            file_system: "msdos".into(),
            source: "disk9".into(),
            removable: true,
            network: false,
            space: None,
        }
    }

    #[test]
    fn a_card_its_handheld_never_set_up_is_noticed() {
        let onion = rules::get("onion").unwrap();
        assert_eq!(notices(onion, true, false, None, None), [Notice::NotPrepared]);
        assert_eq!(notices(onion, true, true, None, None), []);
        // A folder on the computer that is copied to a card later.
        assert_eq!(notices(onion, false, false, None, None), []);
    }

    #[test]
    fn a_second_card_and_another_version_are_noticed() {
        let onion = rules::get("onion").unwrap();
        let found = notices(onion, true, true, Some("9.9"), Some(drive("GAMES2")));
        assert_eq!(found.len(), 2);
        assert!(found[0].text().contains("GAMES2"));
        assert!(found[1].text().contains("9.9") && found[1].text().contains("4.3.1-1"));
        assert_eq!(notices(onion, true, true, Some("4.3.1-1"), None), []);
        assert_eq!(notices(onion, true, true, Some("4.3.1-2"), None).len(), 1);
    }

    #[test]
    fn a_share_of_another_version_than_the_chosen_one_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in [("system/recalbox.conf", ""), ("system/.share.version", "10.0.7")] {
            fixtures::write(dir.path(), path, text.as_bytes());
        }
        let notices = |id: &str| {
            let target = rules::get(id).unwrap();
            let version = recognise(dir.path(), target).unwrap().version;
            notices(target, true, true, version.as_deref(), None)
        };
        assert_eq!(notices("recalbox-10.0"), []);
        for id in ["recalbox-9", "recalbox-10.1"] {
            assert!(matches!(&notices(id)[..], [Notice::OtherVersion { .. }]), "{id}");
        }
    }

    #[test]
    fn a_version_with_its_name_or_an_open_one_is_no_other_version() {
        let of = |id: &str, found| notices(rules::get(id).unwrap(), true, true, Some(found), None);
        assert_eq!(of("recalbox-9", "9.2.3-Pulstar"), []);
        assert_eq!(of("recalbox-10.0", "10 or later"), []);
        assert_eq!(of("recalbox-9", "9.1-Pulstar").len(), 1);
    }

    #[test]
    fn a_format_that_the_device_cannot_read_is_noticed() {
        let onion = rules::get("onion").unwrap();
        assert_eq!(wrong_format(onion, "msdos"), None);
        let text = wrong_format(onion, "exfat").unwrap().text();
        assert_eq!(text, "The card is formatted as exfat. The device reads FAT32.");
    }

    #[test]
    fn a_card_is_recognised_with_its_version() {
        let onion = rules::get("onion").unwrap();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(recognise(dir.path(), onion), None);
        fixtures::write(dir.path(), ".tmp_update/onionVersion/version.txt", b"4.2.0");
        let found = recognise(dir.path(), onion).unwrap();
        assert_eq!(found.version.as_deref(), Some("4.2.0"));
    }
}
