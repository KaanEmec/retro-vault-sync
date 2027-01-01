//! What an import would do, worked out from a source that was read already. Changing a choice
//! takes no new scan.

use super::again::Compared;
use super::enrich::{Effects, Kind, Limit, Look, Overwrite, Rule, Settle, beside_only, is_counter};
use super::layout::given;
use super::match_certainty::{self, Candidate, Verdict, takes_from_another_edition};
use super::selection::{self, Status, Take};
use super::source::{FoundGame, FoundMedia, Group, Request, Source, SourceFile};
use crate::Result;
use crate::catalog::releases::{ReleaseKind, Role};
use crate::drive::{Drive, Space, check_apart, size_on_drive};
use crate::identify::types;
use crate::system_files::FoundSystemFile;
use formats::model::{Field, MediaType, Note, UnnamedArtwork};
use formats::paths::file_name;
use formats::systems;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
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
    /// Only a part: the games that the person ticked, by entry key. `None` takes every game of
    /// the included groups, also those in `left_out` (D-48).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<BTreeSet<String>>,
    /// Games that the last import of the source left out, by entry key. Only a part starts with
    /// them unticked; Everything takes them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub left_out: BTreeSet<String>,
    /// Accepted matches that Check matches showed as the very same file, by entry key. Only
    /// these bring all their details, and only while the file still is the same, so that an
    /// import never brings more than the person saw. Set when the import starts.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub same_files: BTreeSet<String>,
    /// Save states stay at the source: only battery saves and memory cards are copied.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leave_states: bool,
    /// What the pictures show in a folder whose name doesn't say it, by [`artwork_id`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub artwork: BTreeMap<String, MediaType>,
    /// Artwork whose game is neither in the source nor in the vault comes along and waits for
    /// it in Needs attention. Otherwise it stays at the source and asks nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_unmatched: bool,
}

/// `MAME/Artwork1`: the console as the source names it, and its folder.
pub(super) fn artwork_id(folder: &UnnamedArtwork) -> String {
    format!("{}/{}", folder.folder, folder.name)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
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
            same_files: BTreeSet::new(),
            leave_states: false,
            artwork: BTreeMap::new(),
            keep_unmatched: false,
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

    /// What a picture comes in as: the person's answer for its folder, or what the source says.
    pub(super) fn kind(&self, source: &Source, picture: &FoundMedia) -> MediaType {
        let folder = picture.unnamed.map(|index| artwork_id(&source.library.unnamed[index]));
        let answer = folder.and_then(|id| self.artwork.get(&id));
        answer.copied().unwrap_or(picture.kind)
    }

    /// BIOS files and settings come along unless the import brings only media and details.
    pub(super) fn takes_system_files(&self) -> bool {
        !self.no_new_games && self.limit.is_none()
    }
}

formats::named_enum! {
    /// Why an import can't start yet.
    Blocker {
        /// A group has no console, or a folder of artwork no kind.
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
    /// Games that stay because the vault doesn't have them, on the route without new games or
    /// as list entries without their file. Within the limit.
    pub not_in_vault: usize,
    /// Titles of the games that come along because a taken game needs them, such as the
    /// parent and the BIOS of an arcade set.
    pub along: Vec<String>,
    /// What the rules would do to the games of the vault.
    pub effects: Effects,
    /// Every kind that the taken games have, with the number of games of the vault where it
    /// differs. For the rule of each kind.
    pub kinds: Vec<(Kind, KindCount)>,
    pub lists: Vec<PlannedList>,
    /// Files whose copy in the vault is missing or changed. They are put back.
    pub restored: Vec<PathBuf>,
    pub media: Vec<MediaTotal>,
    /// Folders whose pictures can show anything, if the taken games have some of them.
    pub artwork: Vec<PlannedArtwork>,
    /// Artwork whose game isn't there, whatever [`Choices::keep_unmatched`] says. None of it is
    /// in the vault, as far as samples tell.
    pub unmatched: Unmatched,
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
    /// Whether the artwork without a sure game comes along, by its position in `Source::loose`.
    pub(super) loose: Vec<bool>,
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

/// What the import does with one kind of media or one detail, as the choices stand.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct KindCount {
    /// Games of the vault that have it otherwise than the source, whatever the rule.
    pub differ: usize,
    /// The media files or values that come in, also those of new games. One that only waits for
    /// an answer doesn't count.
    pub planned: usize,
    /// The size of the planned media files themselves. A drive may need more for them.
    pub bytes: u64,
    /// Games whose value or main file changes.
    pub replaced: usize,
    /// Personal edits and chosen main files that stay although the rule says Overwrite.
    pub kept: usize,
    /// Differences under the rule Ask, and those of them without an answer.
    pub questions: usize,
    pub unanswered: usize,
}

/// Favourites or a custom collection of the source.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedList {
    /// For [`selection::Pick::List`].
    pub id: String,
    /// The collection's name. Empty for the favourites.
    pub name: String,
    pub games: usize,
    /// Those that the import takes. Fewer than `games` is a partial tick.
    pub chosen: usize,
}

/// A folder of artwork that the launcher only numbers, such as `Artwork1` of HyperSpin. One
/// answer is for all of its pictures.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedArtwork {
    /// For [`Choices::artwork`].
    pub id: String,
    /// The console as the source names it.
    pub folder: String,
    pub name: String,
    /// Pictures of the games that the import takes.
    pub files: usize,
    pub examples: Vec<ArtworkExample>,
    /// The person's answer.
    pub kind: Option<MediaType>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArtworkExample {
    /// Its position in [`Source::pictures`].
    pub picture: usize,
    /// The game that it belongs to.
    pub game: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaTotal {
    pub kind: MediaType,
    pub files: usize,
    pub bytes: u64,
}

/// Artwork whose game isn't there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Unmatched {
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
    /// How many of them the vault holds a copy of after the import.
    #[serde(default, rename = "inVault")]
    pub in_vault: usize,
    /// Places that may hold saves too, and whose files stay there: nothing settles what they
    /// hold, or they are links or can't be read.
    #[serde(default, rename = "leftOut")]
    pub left_out: Vec<String>,
    /// How many of them are save states.
    #[serde(default)]
    pub states: usize,
    /// How many save states stay there, because the person said so.
    #[serde(default, rename = "statesLeft")]
    pub states_left: usize,
    /// What the copies take, without the states when they stay there.
    #[serde(default)]
    pub bytes: u64,
}

/// Where the games would go.
#[derive(Debug, Clone, Default)]
pub struct Goal<'a> {
    /// `None` until a folder is chosen.
    pub vault: Option<&'a Path>,
    pub space: Option<Space>,
    /// `None` for a new vault.
    pub compared: Option<&'a Compared>,
    /// What Check matches showed, from [`match_certainty::candidates`]: how a game that the
    /// person accepted stands to its game of the vault. Without it such a game counts as
    /// having nothing and gives only its description.
    pub candidates: Option<&'a [Candidate]>,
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
    let (mut seen_media, mut seen_unmatched) = (HashSet::new(), HashSet::new());
    let is_lost = |path: &PathBuf| goal.compared.is_some_and(|known| known.lost.contains_key(path));
    let mut restored = BTreeSet::new();
    let mut note_lost = |path: &PathBuf| {
        if is_lost(path) {
            restored.insert(path.clone());
        }
    };

    let mut brings_details = false;
    let mut kinds: BTreeMap<Kind, KindCount> = BTreeMap::new();
    // A file counts once, however many games get it.
    let mut planned_media = HashSet::new();
    let mut count_planned = |kinds: &mut BTreeMap<Kind, KindCount>, file, kind| {
        let SourceFile { path, size, .. }: &SourceFile = file;
        let is_held = goal.compared.is_some_and(|known| known.files.contains(path));
        if choices.takes(kind) && !is_held && planned_media.insert(path.as_os_str()) {
            let count = kinds.entry(Kind::Media(kind)).or_default();
            count.planned += 1;
            count.bytes += size;
        }
    };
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
        let release = selection::in_vault(game, system, choices, known);
        if take == Take::Stays {
            plan.staying_games += counts;
            if selection::in_limit(choices, system, release) {
                plan.not_in_vault += counts * usize::from(status == Status::New);
                // Media and details alone leave them to Check matches.
                let waits = choices.no_new_games && status == Status::Familiar;
                plan.familiar_games += counts * usize::from(waits);
            }
            continue;
        }
        // The rules judge against what the game of the vault has. A game that the person
        // accepted in Check matches is judged as Check matches showed it: like another edition
        // it gives only its description, unless it is the very file (D-52).
        let compared =
            known.and_then(|known| known.looks.iter().find(|(id, _)| Some(*id) == release));
        let accepted = match (compared, release, goal.candidates) {
            (None, Some(release), Some(candidates)) => {
                let found = match_certainty::accepted(candidates, index, release);
                found.and_then(|(candidate, found)| {
                    let (looks, had) =
                        (candidate.looks.get(&release)?, candidate.had.get(&release)?);
                    Some((looks, had, found.verdict == Verdict::SameFile))
                })
            }
            _ => None,
        };
        let had = match accepted {
            Some((_, had, _)) => Some(had),
            None => release.and_then(|id| goal.compared?.media.get(&id)),
        };
        let settle = Settle { overwrite: &choices.overwrite, answers: &answers, game: game.key() };
        // Kinds that the choices leave out still count, for the window to show their size.
        let is_placed = |kind: MediaType| {
            let had = had.and_then(|had| had.get(&kind)).copied();
            !is_known || settle.takes_media(kind, had.unwrap_or_default())
        };
        let fields = || game.entries.iter().flat_map(|entry| entry.fields.keys().copied());
        for field in fields().filter(|field| !is_counter(*field)) {
            kinds.entry(Kind::Detail(field)).or_default();
        }
        for picture in &game.media {
            kinds.entry(Kind::Media(choices.kind(source, picture))).or_default();
        }
        // Pictures that come along only to be asked about.
        let mut asked = HashSet::new();
        if is_known {
            let gives = |field: Field, same: bool| same || takes_from_another_edition(field);
            let (looks, is_other_edition): (Cow<[(Field, Look)]>, bool) = match (compared, accepted)
            {
                (Some((_, looks)), _) => (Cow::Borrowed(looks), false),
                (None, Some((looks, _, same))) => (
                    looks.iter().filter(|(field, _)| gives(*field, same)).copied().collect(),
                    !same,
                ),
                // Not compared: it counts as having nothing.
                (None, None) => {
                    let fields: BTreeSet<Field> = fields().filter(|f| gives(*f, false)).collect();
                    (fields.into_iter().map(|field| (field, Look::Fill)).collect(), true)
                }
            };
            for (field, look) in looks.iter() {
                if matches!(look, Look::Differs { .. }) && !is_counter(*field) {
                    kinds.entry(Kind::Detail(*field)).or_default().differ += 1;
                }
            }
            let effects = &mut plan.effects;
            brings_details |= settle.count_details(&looks, is_other_edition, effects, &mut kinds);
            let mut seen = HashSet::new();
            for picture in &game.media {
                let kind = choices.kind(source, picture);
                let had = had.and_then(|had| had.get(&kind)).copied().unwrap_or_default();
                let is_held = goal.compared.is_some_and(|c| c.files.contains(&picture.file.path));
                if !had.any || is_held {
                    continue;
                }
                let is_first = seen.insert(kind);
                if is_first || settle.asks_media(kind, had) {
                    // One that only comes beside differs from nothing.
                    let beside = beside_only(picture, had);
                    if is_first {
                        let count = kinds.entry(Kind::Media(kind)).or_default();
                        count.differ += usize::from(!beside);
                        settle.count_media(kind, had, beside, effects, count);
                    }
                    if !beside && settle.asks_media(kind, had) {
                        asked.insert(&picture.file.path);
                    }
                }
            }
        } else {
            let takes = |field: &Field| choices.overwrite.rule(Kind::Detail(*field)) != Rule::Skip;
            for field in given(game).filter(takes) {
                kinds.entry(Kind::Detail(field)).or_default().planned += 1;
            }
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
        let pictures = game.media.iter().map(|picture| (picture, choices.kind(source, picture)));
        let comes = |(picture, kind): &(&FoundMedia, MediaType)| {
            is_placed(*kind) || is_lost(&picture.file.path)
        };
        for (picture, kind) in pictures.filter(comes) {
            if choices.takes(kind) {
                note_lost(&picture.file.path);
            }
            if seen_media.insert(picture.file.path.as_os_str()) {
                add_media(&picture.file, kind);
            }
            if !asked.contains(&picture.file.path) {
                count_planned(&mut kinds, &picture.file, kind);
            }
        }
    }
    for loose in &source.loose {
        let (path, kind) = (&loose.file.path, loose.kind);
        let mut comes = is_wanted(choices, &plan.taken, loose.game);
        let owners = goal.compared.and_then(|known| known.owners.get(path));
        if let Some(owners) = owners.filter(|_| comes) {
            // Nothing would use a second cover with Fill gaps.
            let settle = Settle { overwrite: &choices.overwrite, answers: &answers, game: "" };
            comes = owners.iter().any(|release| {
                let had = goal.compared.and_then(|known| known.media.get(release)?.get(&kind));
                settle.takes_media(kind, had.copied().unwrap_or_default())
            });
        } else if comes && loose.is_missing {
            comes = choices.keep_unmatched;
            let is_held = goal.compared.is_some_and(|known| known.files.contains(path));
            if choices.takes(kind) && !is_held && seen_unmatched.insert(path.as_os_str()) {
                plan.unmatched.files += 1;
                plan.unmatched.bytes += size_on_drive(loose.file.size, block);
            }
        }
        plan.loose.push(comes);
        // Without a game it waits in Needs attention.
        if comes && owners.is_some() {
            count_planned(&mut kinds, &loose.file, kind);
        }
        if choices.takes(kind) && comes {
            note_lost(path);
        }
        if comes && seen_media.insert(path.as_os_str()) {
            add_media(&loose.file, kind);
        }
    }
    plan.artwork = artwork(source, choices, &plan.taken);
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
            || file
                .path
                .file_name()
                .is_some_and(|name| needed_names.contains(&name.to_string_lossy().to_lowercase()))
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

    // No rule is offered for how often a game was played.
    kinds.retain(|kind, _| !matches!(kind, Kind::Detail(field) if is_counter(*field)));
    plan.kinds = kinds.into_iter().collect();
    plan.restored = restored.into_iter().collect();
    plan.media = media.into_values().collect();
    plan.excluded = excluded(source, &left_out);
    let pictures = plan.media.iter().filter(|m| choices.takes(m.kind));
    let save_bytes = plan.saves.as_ref().map_or(0, |saves| saves.bytes);
    plan.needed_bytes =
        game_bytes + pictures.clone().map(|m| m.bytes).sum::<u64>() + system_bytes + save_bytes;
    plan.missing_bytes = plan.needed_bytes.saturating_sub(plan.free_bytes.unwrap_or(u64::MAX));
    // Such as a folder whose files were all BIOS files.
    plan.groups.retain(|group| group.games > 0 || group.bytes > 0);
    let has_news = plan.new_games + plan.changed_games + plan.restored.len() > 0
        || pictures.count() > 0
        || system_bytes > 0
        || brings_details
        // A save that was played on keeps its name and mostly its size, so only the copy finds
        // out whether one is new.
        || plan.saves.as_ref().is_some_and(|saves| saves.files > saves.states_left)
            && choices.picked.as_ref().is_none_or(|picked| !picked.is_empty());
    let has_question = plan.groups.iter().any(|group| group.question)
        || plan.artwork.iter().any(|artwork| artwork.kind.is_none());
    plan.blockers = [
        (plan.vault_path.is_none(), Blocker::NoVault),
        (has_question, Blocker::Question),
        (plan.missing_bytes > 0, Blocker::Space),
        (!has_news, Blocker::NothingNew),
    ]
    .into_iter()
    .filter_map(|(applies, blocker)| applies.then_some(blocker))
    .collect();
    Ok(plan)
}

/// The folders whose pictures the taken games have, in the order of the source. There are none when
/// every kind of picture is skipped, because no answer changes anything then.
fn artwork(source: &Source, choices: &Choices, taken: &[Take]) -> Vec<PlannedArtwork> {
    let is_picture = |kind: &&MediaType| !matches!(kind, MediaType::Video | MediaType::Manual);
    if !MediaType::ALL.iter().filter(is_picture).any(|kind| choices.takes(*kind)) {
        return Vec::new();
    }
    let folders = source.library.unnamed.iter().map(|folder| {
        let id = artwork_id(folder);
        PlannedArtwork {
            kind: choices.artwork.get(&id).copied(),
            id,
            folder: folder.folder.clone(),
            name: folder.name.clone(),
            files: 0,
            examples: Vec::new(),
        }
    });
    let mut folders: Vec<PlannedArtwork> = folders.collect();
    let all = source.games.iter().zip(taken);
    let all = all.flat_map(|(game, take)| game.media.iter().map(move |media| (game, take, media)));
    for (picture, (game, take, media)) in all.enumerate() {
        let Some(folder) = media.unnamed.filter(|_| take.is_taken()) else { continue };
        let folder = &mut folders[folder];
        folder.files += 1;
        if folder.examples.len() < EXAMPLES {
            folder.examples.push(ArtworkExample { picture, game: title(game) });
        }
    }
    folders.retain(|folder| folder.files > 0);
    folders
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
fn is_wanted(choices: &Choices, taken: &[Take], game: Option<usize>) -> bool {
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
        not_in_vault: 0,
        along: Vec::new(),
        effects: Effects::default(),
        kinds: Vec::new(),
        lists: Vec::new(),
        restored: Vec::new(),
        media: Vec::new(),
        artwork: Vec::new(),
        unmatched: Unmatched::default(),
        system_files: Vec::new(),
        settings: Vec::new(),
        excluded: Vec::new(),
        saves: saves(source, choices),
        notes: other_notes(source),
        vault_path: goal.vault.map(Path::to_path_buf),
        needed_bytes: 0,
        free_bytes: goal.space.map(|space| space.free),
        missing_bytes: 0,
        blockers: Vec::new(),
        taken: Vec::new(),
        loose: Vec::new(),
    }
}

pub(super) fn saves(source: &Source, choices: &Choices) -> Option<Saves> {
    let root = PathBuf::from(source.root());
    if source.saves.is_empty() && source.saves_left.is_empty() {
        return None;
    }
    let mut place = source.saves.first().map_or(Some(&*root), |first| first.parent())?;
    while !source.saves.iter().all(|save| save.starts_with(place)) {
        place = place.parent()?;
    }
    let (mut states, mut states_left, mut bytes) = (0, 0, 0);
    for (path, size) in source.saves.iter().zip(&source.save_sizes) {
        let is_state = super::saves::is_state(&super::saves::below(&root, path));
        states += usize::from(is_state);
        if is_state && choices.leave_states {
            states_left += 1;
        } else {
            bytes += size;
        }
    }
    let (files, place) = (source.saves.len(), place.into());
    let left_out = source.saves_left.clone();
    Some(Saves { files, place, in_vault: 0, states, states_left, bytes, left_out })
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
