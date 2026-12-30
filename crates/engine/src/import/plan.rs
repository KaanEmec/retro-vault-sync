//! What an import would do, worked out from a source that was read already. Changing a choice
//! takes no new scan.

use super::again::Compared;
use super::source::{FoundGame, Group, Request, Source, SourceFile};
use crate::Result;
use crate::catalog::releases::ReleaseKind;
use crate::drive::{Drive, Space, check_apart, size_on_drive};
use formats::model::{MediaType, Note};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

const EXAMPLES: usize = 3;
/// Used until a drive for the vault is chosen.
const USUAL_BLOCK: u64 = 4096;

/// What the person decided. A group that isn't mentioned is imported as it was found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    pub groups: Vec<GroupChoice>,
    pub include_videos: bool,
    /// Games of the source that the person accepted as a game of the vault, by entry key. They
    /// aren't added, and bring only what another edition may give.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub matched: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupChoice {
    pub id: String,
    pub system: Option<String>,
    pub included: bool,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices { groups: Vec::new(), include_videos: true, matched: BTreeMap::new() }
    }
}

impl Choices {
    /// Whether the games of a group are wanted, and the console they get.
    pub(super) fn of<'a>(&'a self, group: &'a Group) -> (bool, Option<&'a str>) {
        let (included, system) = match self.groups.iter().find(|choice| choice.id == group.id) {
            Some(choice) => (choice.included, choice.system.as_deref()),
            None => (true, group.system.as_deref()),
        };
        // It becomes a folder name in the vault, so only known ones count.
        (included, system.filter(|id| systems::get(id).is_some()))
    }

    pub(super) fn takes(&self, kind: MediaType) -> bool {
        self.include_videos || kind != MediaType::Video
    }
}

formats::named_enum! {
    /// Why an import can't start yet.
    Blocker {
        /// A group has no console.
        Question = "question",
        Space = "space",
        NoVault = "no_vault",
        NothingNew = "nothing_new",
    }
}

formats::named_enum! {
    Reason {
        /// Settings that can hold a password.
        Login = "login",
        UnknownType = "unknown_type",
        Unreadable = "unreadable",
        LeftOut = "left_out",
        /// Files that unlock encrypted games. They never travel.
        Key = "key",
    }
}

#[derive(Debug, Clone)]
pub struct ImportPlan {
    pub source: Origin,
    pub choices: Choices,
    pub groups: Vec<PlannedGroup>,
    pub new_games: usize,
    pub existing_games: usize,
    /// Those of the existing games that the source describes differently than last time.
    pub changed_games: usize,
    pub left_out_games: usize,
    /// Files whose copy in the vault is missing or changed. They are put back.
    pub restored: Vec<PathBuf>,
    pub media: Vec<MediaTotal>,
    pub system_files: Vec<PathBuf>,
    pub settings: Vec<PathBuf>,
    pub excluded: Vec<Excluded>,
    /// They are never copied.
    pub saves: Option<Saves>,
    pub notes: Vec<Note>,
    pub vault_path: Option<PathBuf>,
    pub needed_bytes: u64,
    /// `None` until there is a drive to ask, or when it doesn't answer.
    pub free_bytes: Option<u64>,
    pub missing_bytes: u64,
    pub blockers: Vec<Blocker>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub path: PathBuf,
    pub product: String,
    pub product_name: String,
    pub version: Option<String>,
    pub evidence: Vec<String>,
}

/// Games of one folder and one console.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedGroup {
    pub id: String,
    pub folder: String,
    pub system: Option<String>,
    pub suggestion: Option<String>,
    /// What the console or the suggestion comes from, for the person.
    pub reason: Option<String>,
    pub included: bool,
    pub games: usize,
    pub existing_games: usize,
    pub bytes: u64,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaTotal {
    pub kind: MediaType,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Excluded {
    pub reason: Reason,
    pub files: usize,
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Saves {
    pub files: usize,
    /// The folder that holds all of them.
    pub place: PathBuf,
}

/// Where the games would go.
#[derive(Debug, Clone, Default)]
pub struct Goal<'a> {
    /// `None` until a folder is chosen.
    pub vault: Option<&'a Path>,
    pub space: Option<Space>,
    /// `None` for a new vault.
    pub compared: Option<&'a Compared>,
}

/// Refuses a vault that overlaps the source, because a source is never written to.
pub fn plan(source: &Source, choices: &Choices, goal: &Goal) -> Result<ImportPlan> {
    if let Some(vault) = goal.vault {
        check_source(&source.request, vault)?;
    }
    let block = goal.space.map_or(USUAL_BLOCK, |space| space.block);
    let mut plan = empty(source, choices, goal);
    let mut counted = HashSet::new();
    let mut media: BTreeMap<MediaType, MediaTotal> = BTreeMap::new();
    let mut left_out = Vec::new();
    let mut add_media = |file: &SourceFile, kind: MediaType| {
        if !goal.compared.is_some_and(|known| known.files.contains(&file.path)) {
            let total = media.entry(kind).or_insert(MediaTotal { kind, files: 0, bytes: 0 });
            total.files += 1;
            total.bytes += size_on_drive(file.size, block);
        }
    };
    let mut seen_media = HashSet::new();
    let is_lost = |path: &PathBuf| goal.compared.is_some_and(|known| known.lost.contains_key(path));
    let mut restored = BTreeSet::new();
    let mut note_lost = |path: &PathBuf| {
        if is_lost(path) {
            restored.insert(path.clone());
        }
    };

    for (index, game) in source.games.iter().enumerate() {
        let known = goal.compared.map(|compared| &compared.games[index]);
        let group = &mut plan.groups[game.group];
        let (is_included, system) = choices.of(&source.groups[game.group]);
        let is_matched = choices.matched.contains_key(game.key());
        let is_known = is_matched || known.is_some_and(|known| known.is_in_vault(system));
        // BIOS and device sets come along, but nobody plays them.
        let counts = usize::from(game.kind != ReleaseKind::Needed);
        group.games += counts;
        group.existing_games += counts * usize::from(is_known);
        if counts > 0 && group.examples.len() < EXAMPLES {
            group.examples.push(game.name.clone());
        }
        for (position, (_, file)) in game.files().enumerate() {
            let is_stored = is_matched || known.is_some_and(|known| known.parts[position]);
            if !is_stored && counted.insert(&file.path) {
                group.bytes += size_on_drive(file.size, block);
            }
        }
        if !is_included {
            plan.left_out_games += counts;
            left_out.extend(game.files().map(|(_, file)| &file.path));
            continue;
        }
        plan.existing_games += counts * usize::from(is_known);
        plan.new_games += counts * usize::from(!is_known);
        plan.changed_games += counts * usize::from(known.is_some_and(|known| known.is_changed));
        game.files().for_each(|(_, file)| note_lost(&file.path));
        for picture in game.media.iter().filter(|picture| choices.takes(picture.kind)) {
            note_lost(&picture.file.path);
        }
        for picture in &game.media {
            if seen_media.insert(&picture.file.path) {
                add_media(&picture.file, picture.kind);
            }
        }
    }
    for loose in &source.loose {
        if choices.takes(loose.kind) && is_wanted(source, choices, loose.game) {
            note_lost(&loose.file.path);
        }
        if is_wanted(source, choices, loose.game) && seen_media.insert(&loose.file.path) {
            add_media(&loose.file, loose.kind);
        }
    }

    let system = &source.system;
    let settings = system
        .settings
        .iter()
        .map(|one| (&one.path, std::fs::metadata(&one.path).map_or(0, |about| about.len())));
    let mut system_bytes = 0;
    for (path, size) in system.files.iter().map(|file| (&file.path, file.size)).chain(settings) {
        note_lost(path);
        if !goal.compared.is_some_and(|known| known.files.contains(path)) {
            system_bytes += size_on_drive(size, block);
        }
    }

    plan.restored = restored.into_iter().collect();
    plan.media = media.into_values().collect();
    plan.excluded = excluded(source, &left_out);
    let games = plan.groups.iter().filter(|group| group.included).map(|group| group.bytes);
    let pictures = plan.media.iter().filter(|m| choices.takes(m.kind));
    plan.needed_bytes =
        games.sum::<u64>() + pictures.clone().map(|m| m.bytes).sum::<u64>() + system_bytes;
    plan.missing_bytes = plan.needed_bytes.saturating_sub(plan.free_bytes.unwrap_or(u64::MAX));
    // Such as a folder whose files were all BIOS files.
    plan.groups.retain(|group| group.games > 0 || group.bytes > 0);
    let has_news = plan.new_games + plan.changed_games + plan.restored.len() > 0
        || pictures.count() > 0
        || system_bytes > 0;
    let is_open = |group: &PlannedGroup| group.included && group.system.is_none();
    plan.blockers = [
        (plan.vault_path.is_none(), Blocker::NoVault),
        (plan.groups.iter().any(is_open), Blocker::Question),
        (plan.missing_bytes > 0, Blocker::Space),
        (!has_news, Blocker::NothingNew),
    ]
    .into_iter()
    .filter_map(|(applies, blocker)| applies.then_some(blocker))
    .collect();
    Ok(plan)
}

pub(super) fn check_source(request: &Request, vault: &Path) -> Result<()> {
    let mut protected = vec![request.chosen.clone(), request.found.root.clone()];
    protected.extend(request.media.clone());
    protected.extend(request.found.moved.values().cloned());
    protected.retain(|folder| !folder.as_os_str().is_empty());
    // The home folder is the root of some launchers. A vault may lie there as well.
    protected.retain(|folder| *folder == request.chosen || !vault.starts_with(folder));
    check_apart(vault, &protected)
}

/// Whether artwork without a sure game comes along. It stays out with the game it may
/// belong to.
pub(super) fn is_wanted(source: &Source, choices: &Choices, game: Option<usize>) -> bool {
    game.is_none_or(|game| choices.of(&source.groups[source.games[game].group]).0)
}

fn empty(source: &Source, choices: &Choices, goal: &Goal) -> ImportPlan {
    let found = &source.request.found;
    let groups = source.groups.iter().map(|group| {
        let (included, system) = choices.of(group);
        PlannedGroup {
            id: group.id.clone(),
            folder: group.folder.clone(),
            system: system.map(str::to_string),
            suggestion: group.suggestion.clone(),
            reason: group.reason.clone(),
            included,
            games: 0,
            existing_games: 0,
            bytes: 0,
            examples: Vec::new(),
        }
    });
    ImportPlan {
        source: Origin {
            path: source.request.chosen.clone(),
            product: found.product.clone(),
            product_name: found.name.clone(),
            version: found.version.clone(),
            evidence: found.evidence.clone(),
        },
        choices: choices.clone(),
        groups: groups.collect(),
        new_games: 0,
        existing_games: 0,
        changed_games: 0,
        left_out_games: 0,
        restored: Vec::new(),
        media: Vec::new(),
        system_files: source.system.files.iter().map(|file| file.path.clone()).collect(),
        settings: source.system.settings.iter().map(|one| one.path.clone()).collect(),
        excluded: Vec::new(),
        saves: saves(source),
        notes: other_notes(source),
        vault_path: goal.vault.map(Path::to_path_buf),
        needed_bytes: 0,
        free_bytes: goal.space.map(|space| space.free),
        missing_bytes: 0,
        blockers: Vec::new(),
    }
}

pub(super) fn saves(source: &Source) -> Option<Saves> {
    let (first, rest) = source.saves.split_first()?;
    let mut place = first.parent()?;
    while !rest.iter().all(|save| save.starts_with(place)) {
        place = place.parent()?;
    }
    Some(Saves { files: source.saves.len(), place: place.into() })
}

/// Notes that `saves` and `excluded` don't cover, and those about logins: the vault goes on
/// saying which settings it doesn't have.
pub(super) fn other_notes(source: &Source) -> Vec<Note> {
    let covered = ["save-beside-game", "unreadable", "key-file"];
    all_notes(source).filter(|n| !covered.contains(&n.code.as_str())).cloned().collect()
}

fn all_notes(source: &Source) -> impl Iterator<Item = &Note> {
    source.notes.iter().chain(&source.system.left_out)
}

fn excluded(source: &Source, left_out: &[&PathBuf]) -> Vec<Excluded> {
    let noted = |code: &str| -> Vec<&PathBuf> {
        all_notes(source).filter(|n| n.code == code).filter_map(|n| n.path.as_ref()).collect()
    };
    let all = [
        (Reason::UnknownType, source.unknown.iter().collect()),
        (Reason::Unreadable, noted("unreadable")),
        (Reason::Login, noted("login")),
        (Reason::Key, noted("key-file")),
        (Reason::LeftOut, left_out.to_vec()),
    ];
    let mut excluded = Vec::new();
    for (reason, files) in all.into_iter().filter(|(_, files)| !files.is_empty()) {
        let name = |path: &&PathBuf| Some(path.file_name()?.to_string_lossy().into_owned());
        let examples = files.iter().filter_map(name).take(EXAMPLES).collect();
        excluded.push(Excluded { reason, files: files.len(), examples });
    }
    excluded
}

/// A drive for the first vault: enough room, not the source's own, and rather one that
/// stays connected. `None` when no drive has room.
pub fn suggest_drive<'a>(needed: u64, drives: &'a [Drive], source: &Path) -> Option<&'a Drive> {
    let holds_source = |drive: &Drive| {
        let holding = drives.iter().filter(|other| source.starts_with(&other.mount));
        holding.max_by_key(|other| other.mount.as_os_str().len()) == Some(drive)
    };
    drives.iter().filter(|drive| drive.space.is_some_and(|space| space.free > needed)).max_by_key(
        |drive| {
            let is_fixed = !drive.removable && !drive.network;
            (is_fixed, !holds_source(drive), drive.space.map(|space| space.free))
        },
    )
}

/// The name a person knows the game by.
pub(super) fn title(game: &FoundGame) -> String {
    let title = formats::model::Field::Title;
    let known = game.entries[0].fields.get(&title).or_else(|| game.guesses.get(&title));
    known.cloned().unwrap_or_else(|| game.name.clone())
}
