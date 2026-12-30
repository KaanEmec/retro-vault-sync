//! What an import would do, worked out from a source that was read already. Changing a choice
//! takes no new scan.

use super::again::Compared;
use super::enrich::{Kind, Limit, Look, Overwrite, Rule, Settle};
use super::selection::{self, Status, Take};
use super::source::{FoundGame, Group, Request, Source, SourceFile};
use crate::Result;
use crate::catalog::releases::{ReleaseKind, Role};
use crate::drive::{Drive, Space, check_apart, size_on_drive};
use crate::identify::types;
use crate::system_files::FoundSystemFile;
use formats::model::{Field, MediaType, Note};
use formats::paths::file_name;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

const EXAMPLES: usize = 3;
/// Used until a drive for the vault is chosen.
const USUAL_BLOCK: u64 = 4096;

/// What the person decided. A group that isn't mentioned is imported as it was found.
/// [`selection::remembered`] gives those of the last import of the same source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    pub groups: Vec<GroupChoice>,
    pub include_videos: bool,
    /// Games of the source that the person accepted as a game of the vault, by entry key. They
    /// aren't added, and bring only what another edition may give.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub matched: BTreeMap<String, i64>,
    /// The route "Media and details for games I have": no game is added.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_new_games: bool,
    /// Set when the import starts from a system or from selected games of the vault.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Limit>,
    /// What may replace media and details of games that the vault has.
    #[serde(default, skip_serializing_if = "Overwrite::is_usual")]
    pub overwrite: Overwrite,
    /// Only a part: the games that the person chose, by entry key, changed with
    /// [`Choices::pick`], and empty when the person takes that route. `None` takes every game
    /// of the included groups, also those in `left_out` (D-48).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<BTreeSet<String>>,
    /// Games that the last import of the source left out, by entry key. Only a part starts with
    /// them unticked; Everything takes them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub left_out: BTreeSet<String>,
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
        Choices {
            groups: Vec::new(),
            include_videos: true,
            matched: BTreeMap::new(),
            no_new_games: false,
            limit: None,
            overwrite: Overwrite::default(),
            picked: None,
            left_out: BTreeSet::new(),
        }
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
        (self.include_videos || kind != MediaType::Video)
            && self.overwrite.rule(Kind::Media(kind)) != Rule::Skip
    }

    /// BIOS files and settings come along unless the import brings only media and details.
    pub(super) fn takes_system_files(&self) -> bool {
        !self.no_new_games && self.limit.is_none()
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
    /// Games of included groups that stay in the source: the route adds no game, the import is
    /// limited to other games, or a list names them without a file and the vault doesn't have
    /// them.
    pub staying_games: usize,
    /// Taken games that the vault may have, with other files. They come in as games of their
    /// own unless Check matches accepts them.
    pub familiar_games: usize,
    /// Titles of the games that come along because a taken game needs them, such as the
    /// parent and the BIOS of an arcade set.
    pub along: Vec<String>,
    pub lists: Vec<PlannedList>,
    /// Files whose copy in the vault is missing or changed. They are put back.
    pub restored: Vec<PathBuf>,
    pub media: Vec<MediaTotal>,
    /// The BIOS files and settings that come along: all of them, or with Only a part those of
    /// the systems of the taken games.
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
    /// For each game of the source, by its position.
    pub(super) taken: Vec<Take>,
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
    /// Those that the import takes. Fewer than `games` is a partial tick.
    pub chosen: usize,
    pub existing_games: usize,
    /// Of all its games' files that the vault doesn't have.
    pub bytes: u64,
    pub examples: Vec<String>,
    /// Some of its games are taken and it has no console. Answer it, or leave it out.
    pub question: bool,
}

/// Favourites or a custom collection of the source.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedList {
    /// For [`selection::Pick::List`] and [`selection::GameFilter`].
    pub id: String,
    /// The collection's name. Empty for the favourites.
    pub name: String,
    pub games: usize,
    /// Those that the import takes. Fewer than `games` is a partial tick.
    pub chosen: usize,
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

/// Refuses a vault that overlaps the source, because a source is never written to. Reads no
/// file of the source, so it can run after every change of the choices.
pub fn plan(source: &Source, choices: &Choices, goal: &Goal) -> Result<ImportPlan> {
    choices.overwrite.check()?;
    if let Some(vault) = goal.vault {
        check_source(&source.request, vault)?;
    }
    let block = goal.space.map_or(USUAL_BLOCK, |space| space.block);
    let mut plan = empty(source, choices, goal);
    plan.taken = selection::taken(source, choices, goal.compared);
    let of: Vec<_> = source.groups.iter().map(|group| choices.of(group)).collect();
    // By the text of the paths, which hashes much faster than their parts.
    let mut counted = HashSet::new();
    let mut needed = HashSet::new();
    let mut game_bytes = 0;
    let mut systems = HashSet::new();
    let mut needed_names = HashSet::new();
    let mut is_any_taken = false;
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

    let mut brings_details = false;
    let answers = choices.overwrite.answers();
    for (index, game) in source.games.iter().enumerate() {
        let known = goal.compared.map(|compared| &compared.games[index]);
        let group = &mut plan.groups[game.group];
        let system = of[game.group].1;
        let status = selection::status(game, system, choices, known);
        let is_known = status == Status::InVault;
        let is_matched = choices.matched.contains_key(game.key());
        let take = plan.taken[index];
        // BIOS and device sets come along, but nobody plays them.
        let counts = usize::from(game.kind != ReleaseKind::Needed);
        group.games += counts;
        group.existing_games += counts * usize::from(is_known);
        if counts > 0 && group.examples.len() < EXAMPLES {
            group.examples.push(game.name.clone());
        }
        for (position, (_, file)) in game.files().enumerate() {
            if is_matched || known.is_some_and(|known| known.parts[position]) {
                continue;
            }
            let size = size_on_drive(file.size, block);
            if counted.insert(file.path.as_os_str()) {
                group.bytes += size;
            }
            // Media and details alone copy no game file.
            if take.is_taken() && !choices.no_new_games && needed.insert(file.path.as_os_str()) {
                game_bytes += size;
            }
        }
        if take == Take::Out {
            plan.left_out_games += counts;
            left_out.extend(game.files().map(|(_, file)| &file.path));
            continue;
        }
        if take == Take::Stays {
            plan.staying_games += counts;
            continue;
        }
        // The rules judge against what the game of the vault has. A game that the person
        // accepted in Check matches isn't compared: it counts as having nothing, and like
        // another edition it gives only its description.
        let release = selection::in_vault(game, system, choices, known);
        let had = release.and_then(|id| goal.compared?.media.get(&id));
        let settle = Settle { overwrite: &choices.overwrite, answers: &answers, game: game.key() };
        // Kinds that the choices leave out still count, for the window to show their size.
        let is_placed = |kind: MediaType| {
            let had = had.and_then(|had| had.get(&kind)).copied();
            !is_known || settle.takes_media(kind, had.unwrap_or_default())
        };
        if is_known && !brings_details {
            let compared =
                known.and_then(|known| known.looks.iter().find(|(id, _)| Some(*id) == release));
            brings_details = match compared {
                Some((_, looks)) => settle.brings_details(looks, false),
                None => {
                    let gives = game.entries[0].fields.contains_key(&Field::Description);
                    gives && settle.brings_details(&[(Field::Description, Look::Fill)], true)
                }
            };
        }
        group.chosen += counts;
        group.question |= system.is_none();
        is_any_taken = true;
        systems.extend(system);
        systems.extend(cartridge_console(game));
        // An arcade set names the BIOS archives it needs. They can lie among the system files.
        let missing = game.parts.iter().filter(|p| p.file.is_none() && p.role == Role::Member);
        needed_names.extend(missing.map(|part| file_name(&part.name).to_lowercase()));
        if take == Take::Along && !is_known {
            plan.along.push(title(game));
        }
        plan.existing_games += counts * usize::from(is_known);
        plan.new_games += counts * usize::from(!is_known);
        plan.familiar_games += counts * usize::from(status == Status::Familiar);
        plan.changed_games += counts * usize::from(known.is_some_and(|known| known.is_changed));
        if !choices.no_new_games {
            game.files().for_each(|(_, file)| note_lost(&file.path));
        }
        for picture in game.media.iter().filter(|picture| is_placed(picture.kind)) {
            if choices.takes(picture.kind) {
                note_lost(&picture.file.path);
            }
            if seen_media.insert(picture.file.path.as_os_str()) {
                add_media(&picture.file, picture.kind);
            }
        }
    }
    for loose in &source.loose {
        let is_wanted = is_wanted(choices, &plan.taken, loose.game);
        if choices.takes(loose.kind) && is_wanted {
            note_lost(&loose.file.path);
        }
        if is_wanted && seen_media.insert(loose.file.path.as_os_str()) {
            add_media(&loose.file, loose.kind);
        }
    }
    plan.lists = source
        .lists
        .iter()
        .map(|list| {
            let chosen = list.games.iter().filter(|&&game| plan.taken[game].is_taken());
            PlannedList {
                id: list.id.clone(),
                name: list.name.clone(),
                games: list.games.len(),
                chosen: chosen.count(),
            }
        })
        .collect();

    // Only a part brings the system files that its games need, and the settings once it takes
    // a game. A file whose system isn't known stays out. Media and details alone, or a limited
    // import, bring none.
    let takes_all = choices.picked.is_none();
    let takes_any = choices.takes_system_files();
    let is_needed = |file: &&FoundSystemFile| {
        file.uses.iter().any(|one| systems.contains(one.system.as_str()))
            || needed_names.contains(&file_name(&file.path.to_string_lossy()).to_lowercase())
    };
    let files =
        source.system.files.iter().filter(|file| takes_any && (takes_all || is_needed(file)));
    let files: Vec<_> = files.map(|file| (&file.path, file.size)).collect();
    let settings =
        source.system.settings.iter().filter(|_| takes_any && (takes_all || is_any_taken));
    let settings: Vec<_> = settings.map(|one| (&one.path, one.size)).collect();
    plan.system_files = files.iter().map(|(path, _)| path.to_path_buf()).collect();
    plan.settings = settings.iter().map(|(path, _)| path.to_path_buf()).collect();
    let mut system_bytes = 0;
    for (path, size) in files.into_iter().chain(settings) {
        note_lost(path);
        if !goal.compared.is_some_and(|known| known.files.contains(path)) {
            system_bytes += size_on_drive(size, block);
        }
    }

    plan.restored = restored.into_iter().collect();
    plan.media = media.into_values().collect();
    plan.excluded = excluded(source, &left_out);
    let pictures = plan.media.iter().filter(|m| choices.takes(m.kind));
    plan.needed_bytes = game_bytes + pictures.clone().map(|m| m.bytes).sum::<u64>() + system_bytes;
    plan.missing_bytes = plan.needed_bytes.saturating_sub(plan.free_bytes.unwrap_or(u64::MAX));
    // Such as a folder whose files were all BIOS files.
    plan.groups.retain(|group| group.games > 0 || group.bytes > 0);
    let has_news = plan.new_games + plan.changed_games + plan.restored.len() > 0
        || pictures.count() > 0
        || system_bytes > 0
        || brings_details;
    plan.blockers = [
        (plan.vault_path.is_none(), Blocker::NoVault),
        (plan.groups.iter().any(|group| group.question), Blocker::Question),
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
/// belong to, and with Only a part when it may belong to any. Artwork that fits no game also
/// stays out of an import of media and details alone, or a limited one, because nobody could
/// say which game of the vault it is for.
pub(super) fn is_wanted(choices: &Choices, taken: &[Take], game: Option<usize>) -> bool {
    match game {
        Some(game) => taken[game].is_taken(),
        None => choices.picked.is_none() && choices.limit.is_none() && !choices.no_new_games,
    }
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
            chosen: 0,
            existing_games: 0,
            bytes: 0,
            examples: Vec::new(),
            question: false,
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
        staying_games: 0,
        familiar_games: 0,
        along: Vec::new(),
        lists: Vec::new(),
        restored: Vec::new(),
        media: Vec::new(),
        system_files: Vec::new(),
        settings: Vec::new(),
        excluded: Vec::new(),
        saves: saves(source),
        notes: other_notes(source),
        vault_path: goal.vault.map(Path::to_path_buf),
        needed_bytes: 0,
        free_bytes: goal.space.map(|space| space.free),
        missing_bytes: 0,
        blockers: Vec::new(),
        taken: Vec::new(),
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

/// The console of a cartridge type, such as `fds` for a Famicom Disk System game in the folder
/// of NES games. Discs and archives say nothing by their type, so a zipped `.fds` game brings
/// only the system files of its folder's console.
fn cartridge_console(game: &FoundGame) -> Option<&'static str> {
    let entry = game.parts.iter().find(|part| part.is_entry).or(game.parts.first())?;
    let file_type = types::type_of(&entry.name);
    types::is_cartridge(&file_type).then(|| types::consoles(&file_type).first().copied())?
}

/// The name a person knows the game by.
pub(super) fn title(game: &FoundGame) -> String {
    let title = formats::model::Field::Title;
    let known = game.entries[0].fields.get(&title).or_else(|| game.guesses.get(&title));
    known.cloned().unwrap_or_else(|| game.name.clone())
}
