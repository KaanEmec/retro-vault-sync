//! Which games of a source an import takes. Systems, lists and single games are three views of
//! one selection: entry keys in [`Choices::picked`]. A game counts once, whatever view chose it,
//! and the games it needs come along by themselves.

use super::again::{self, Compared, ComparedGame};
use super::enrich::Limit;
use super::plan::{Choices, GroupChoice, title};
use super::source::{FoundGame, Source, volume};
use crate::Result;
use crate::catalog::releases::ReleaseKind;
use crate::catalog::sources::{self, Remembered};
use crate::vault::Vault;
use formats::detect::Found;
use formats::model::Field;
use serde::{Deserialize, Serialize};
use std::path::Path;

formats::named_enum! {
    /// Whether an import takes a game, and why.
    Take {
        Out = "out",
        /// Chosen by the person, or on the route Everything not left out.
        Chosen = "chosen",
        /// A game that is taken needs it, such as the parent of an arcade set.
        Along = "along",
        /// Chosen, but it stays in the source: the route adds no game, the import is limited to
        /// other games, or a list names it without its file and the vault doesn't have it.
        Stays = "stays",
    }
}

impl Take {
    pub fn is_taken(self) -> bool {
        matches!(self, Take::Chosen | Take::Along)
    }
}

formats::named_enum! {
    /// How a game of the source stands to the vault.
    Status {
        New = "new",
        InVault = "in_vault",
        /// The vault has a game of its system with the same title, but not its files.
        Familiar = "familiar",
    }
}

/// One game of the source, as the window lists, searches and ticks it. What an import takes
/// follows from [`Choices::picked`] in the plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRow {
    /// Its entry key, for [`Choices::picked`].
    pub id: String,
    /// The id of its group.
    pub group: String,
    pub title: String,
    pub region: Option<String>,
    /// The name of the file that is started.
    pub file: String,
    /// Of all its files.
    pub bytes: u64,
    pub status: Status,
    /// The game of the vault that it is.
    pub vault_game: Option<i64>,
}

/// For each game of the source, whether the import takes it. A game of a folder that is left
/// out isn't taken, also when it was chosen or another game needs it. `compared` is `None` for
/// a new vault.
pub(super) fn taken(source: &Source, choices: &Choices, compared: Option<&Compared>) -> Vec<Take> {
    let included: Vec<bool> = source.groups.iter().map(|group| choices.of(group).0).collect();
    let may_come = |index: usize| {
        let game = &source.games[index];
        let system = choices.of(&source.groups[game.group]).1;
        let release = in_vault(game, system, choices, compared.map(|c| &c.games[index]));
        may_take(choices, game, system, release)
    };
    // The route and the limit first, so that a game that stays brings nothing along.
    let came = |take: Take, index: usize| if may_come(index) { take } else { Take::Stays };
    let mut taken: Vec<Take> = (source.games.iter().enumerate())
        .map(|(index, game)| {
            let is_chosen = choices.picked.as_ref().is_none_or(|p| p.contains(game.key()));
            if included[game.group] && is_chosen { came(Take::Chosen, index) } else { Take::Out }
        })
        .collect();
    let mut open: Vec<usize> = (0..taken.len()).filter(|&i| taken[i] == Take::Chosen).collect();
    while let Some(index) = open.pop() {
        for &other in &source.games[index].needs {
            if taken[other] == Take::Out && included[source.games[other].group] {
                taken[other] = came(Take::Along, other);
                if taken[other] == Take::Along {
                    open.push(other);
                }
            }
        }
    }
    taken
}

/// Whether the route and the limit let a game in: `release` is the game of the vault that it
/// is. An entry without its file never comes in as a new game.
pub(super) fn may_take(
    choices: &Choices,
    game: &FoundGame,
    system: Option<&str>,
    release: Option<i64>,
) -> bool {
    in_limit(choices, system, release)
        && (release.is_some() || game.files().next().is_some() && !choices.no_new_games)
}

/// Whether an import started from a system or from games of the vault is about this game.
pub(super) fn in_limit(choices: &Choices, system: Option<&str>, release: Option<i64>) -> bool {
    match &choices.limit {
        None => true,
        Some(Limit::System(only)) => system == Some(only.as_str()),
        Some(Limit::Games(games)) => release.is_some_and(|id| games.contains(&id)),
    }
}

/// The game of the vault that a game of the source is, as far as a plan can tell: the one with
/// its files or entry, or else the one that the person accepted it as, as the copy decides.
pub(super) fn in_vault(
    game: &FoundGame,
    system: Option<&str>,
    choices: &Choices,
    known: Option<&ComparedGame>,
) -> Option<i64> {
    let by_files = known.and_then(|known| known.release(system));
    by_files.or_else(|| choices.matched.get(game.key()).copied())
}

/// How a game stands to the vault, with the console it gets. A game that the person accepted
/// as one of the vault is in it.
pub(super) fn status(
    game: &FoundGame,
    system: Option<&str>,
    choices: &Choices,
    known: Option<&ComparedGame>,
) -> Status {
    if in_vault(game, system, choices, known).is_some() {
        Status::InVault
    } else if known.is_some_and(|known| known.looks_familiar(system)) {
        Status::Familiar
    } else {
        Status::New
    }
}

/// The games of the source, in its order, for choosing them. BIOS and device sets of arcade
/// machines aren't listed: they come along with the games that need them. Nor are list entries
/// without their file that the vault doesn't have: Check matches offers them.
pub fn games(source: &Source, choices: &Choices, compared: Option<&Compared>) -> Vec<GameRow> {
    let of: Vec<_> = source.groups.iter().map(|group| choices.of(group)).collect();
    let mut rows = Vec::new();
    for (index, game) in source.games.iter().enumerate() {
        let system = of[game.group].1;
        let known = compared.map(|c| &c.games[index]);
        let status = status(game, system, choices, known);
        let is_unfiled = game.files().next().is_none();
        if game.kind == ReleaseKind::Needed || is_unfiled && status != Status::InVault {
            continue;
        }
        let region =
            game.entries[0].fields.get(&Field::Region).or(game.guesses.get(&Field::Region));
        rows.push(GameRow {
            id: game.key().to_string(),
            group: source.groups[game.group].id.clone(),
            title: title(game),
            region: region.cloned(),
            file: game.name.clone(),
            bytes: game.files().map(|(_, file)| file.size).sum(),
            status,
            vault_game: in_vault(game, system, choices, known),
        });
    }
    rows
}

/// Favourites or a custom collection of the source, with the keys of its games.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListRow {
    /// As [`super::plan::PlannedList::id`].
    pub id: String,
    /// Empty for the favourites.
    pub name: String,
    pub games: Vec<String>,
}

pub fn lists(source: &Source) -> Vec<ListRow> {
    let keys = |games: &[usize]| games.iter().map(|&g| source.games[g].key().to_string()).collect();
    let rows = source.lists.iter().map(|list| ListRow {
        id: list.id.clone(),
        name: list.name.clone(),
        games: keys(&list.games),
    });
    rows.collect()
}

/// Choices for a new import of a source: the answers for its folders and what the last import
/// of it left out. The usual choices for a source that the vault doesn't know.
pub fn remembered(source: &Source, vault: &Vault) -> Result<Choices> {
    let mut choices = Choices::default();
    let Some(id) = again::same_source(source, vault)? else { return Ok(choices) };
    let remembered = vault.catalog.remembered_choices(id)?;
    for group in source.groups.iter().filter(|group| group.system.is_none()) {
        if let Some(system) = remembered.folders.get(&group.id) {
            let (system, included) = (system.clone(), system.is_some());
            choices.groups.push(GroupChoice { id: group.id.clone(), system, included });
        }
    }
    choices.left_out = remembered.left_out;
    choices.artwork = remembered.artwork;
    choices.keep_unmatched = remembered.keep_unmatched;
    Ok(choices)
}

/// Which of the libraries that were recognised in a folder the vault imported last, so that the next
/// import of the folder starts with it.
pub fn imported_last(folder: &Path, found: &[Found], vault: &Vault) -> Result<Option<usize>> {
    let volume = volume(folder)?;
    let mut sources = vault.catalog.sources()?;
    sources.sort_by(|a, b| (&a.imported_at, a.id).cmp(&(&b.imported_at, b.id)));
    let index_of = |source: &sources::Source| {
        found.iter().position(|found| {
            source.product == found.product
                && source.volume.id == volume.id
                && Path::new(&source.root) == found.root
        })
    };
    Ok(sources.iter().rev().find_map(index_of))
}

/// What the next import of the source starts with. Games that the vault has aren't left out:
/// there is nothing to leave out of them. `before` is what the last import remembered.
pub(super) fn to_remember(
    source: &Source,
    choices: &Choices,
    taken: &[Take],
    compared: &Compared,
    before: Remembered,
) -> Remembered {
    // An answer for a folder that this import didn't need stays for the next one.
    let mut artwork = before.artwork;
    artwork.extend(choices.artwork.clone());
    let keep_unmatched = choices.keep_unmatched;
    let mut remembered = Remembered { artwork, keep_unmatched, ..Remembered::default() };
    // Media and details alone, or a limited import, choose no games, so what Only a part left
    // out last time stays left out (D-48).
    if choices.no_new_games || choices.limit.is_some() {
        remembered.left_out = before.left_out;
    }
    // Only answers to "Which system is this folder?". The window sends every folder, and a
    // folder that the source names comes in by itself next time, whatever was unticked now.
    let is_asked = |id: &str| source.groups.iter().any(|g| g.id == id && g.system.is_none());
    for group in choices.groups.iter().filter(|group| is_asked(&group.id)) {
        if !group.included {
            remembered.folders.insert(group.id.clone(), None);
        } else if let Some(system) = &group.system {
            remembered.folders.insert(group.id.clone(), Some(system.clone()));
        }
    }
    let of: Vec<_> = source.groups.iter().map(|group| choices.of(group)).collect();
    for (index, game) in source.games.iter().enumerate() {
        let (included, system) = of[game.group];
        let status = status(game, system, choices, compared.games.get(index));
        // A folder that is left out keeps all of its games out.
        if taken[index] == Take::Out && included && status != Status::InVault {
            remembered.left_out.insert(game.key().to_string());
        }
    }
    remembered
}
