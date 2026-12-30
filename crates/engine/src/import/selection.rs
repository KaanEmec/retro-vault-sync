//! Which games of a source an import takes. Systems, lists and single games are three views of
//! one selection: entry keys in [`Choices::picked`]. A game counts once, whatever view chose it,
//! and the games it needs come along by themselves.

use super::again::{self, Compared, ComparedGame};
use super::enrich::Limit;
use super::plan::{Choices, GroupChoice, title};
use super::source::{FoundGame, Source};
use crate::Result;
use crate::catalog::releases::ReleaseKind;
use crate::catalog::sources::Remembered;
use crate::vault::Vault;
use formats::model::Field;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// What a change of the selection is about.
#[derive(Debug, Clone, Copy)]
pub enum Pick<'a> {
    /// Every game of the source: Select everything.
    Everything,
    /// The games of a group, by its id.
    System(&'a str),
    /// The games of a list from every system, by the list's id.
    List(&'a str),
    /// Games by entry key, such as all that a search shows.
    Games(&'a [String]),
}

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

/// What the Games view shows. Everything narrows, nothing selects.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameFilter {
    /// Words that the title or the file name holds, in any case.
    pub text: String,
    /// The id of a group.
    pub group: Option<String>,
    /// The id of a list.
    pub list: Option<String>,
    pub new_only: bool,
}

/// One line of the Games view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRow {
    /// Its entry key, for [`Pick::Games`].
    pub key: String,
    pub title: String,
    /// The id of its group.
    pub group: String,
    pub system: Option<String>,
    pub region: Option<String>,
    /// Of all its files.
    pub bytes: u64,
    pub status: Status,
    pub take: Take,
}

impl Choices {
    /// Starts Only a part. When the last import of the source left games out, the others are
    /// ticked and those aren't. Otherwise nothing is ticked.
    pub fn only_a_part(&mut self, source: &Source) {
        let keys = source.games.iter().map(FoundGame::key);
        let kept = keys.filter(|key| !self.left_out.is_empty() && !self.left_out.contains(*key));
        self.picked = Some(kept.map(str::to_string).collect());
    }

    /// Adds games to the selection of Only a part, or takes them out with `on` false. The first
    /// change starts it with [`Choices::only_a_part`]. A game that a taken one needs still comes
    /// along.
    pub fn pick(&mut self, source: &Source, pick: Pick, on: bool) {
        if self.picked.is_none() {
            self.only_a_part(source);
        }
        let games = &source.games;
        let keys: Vec<&str> = match pick {
            Pick::Everything => games.iter().map(FoundGame::key).collect(),
            Pick::System(id) => {
                let of_group = |game: &&FoundGame| source.groups[game.group].id == id;
                games.iter().filter(of_group).map(FoundGame::key).collect()
            }
            Pick::List(id) => match source.lists.iter().find(|list| list.id == id) {
                Some(list) => list.games.iter().map(|&index| games[index].key()).collect(),
                None => Vec::new(),
            },
            Pick::Games(keys) => keys.iter().map(String::as_str).collect(),
        };
        let picked = self.picked.get_or_insert_default();
        for key in keys {
            if on {
                picked.insert(key.to_string());
            } else {
                picked.remove(key);
            }
        }
    }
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

/// The games that the filter shows, in the order of the source. BIOS and device sets of arcade
/// machines aren't shown: they come along with the games that need them.
pub fn games(
    source: &Source,
    choices: &Choices,
    compared: Option<&Compared>,
    filter: &GameFilter,
) -> Vec<GameRow> {
    let taken = taken(source, choices, compared);
    let of: Vec<_> = source.groups.iter().map(|group| choices.of(group)).collect();
    let list: Option<HashSet<usize>> = filter.list.as_ref().map(|id| {
        let list = source.lists.iter().find(|list| list.id == *id);
        list.map(|list| list.games.iter().copied().collect()).unwrap_or_default()
    });
    let text = filter.text.to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut rows = Vec::new();
    for (index, game) in source.games.iter().enumerate() {
        let group = &source.groups[game.group];
        if game.kind == ReleaseKind::Needed
            || filter.group.as_ref().is_some_and(|id| *id != group.id)
            || list.as_ref().is_some_and(|list| !list.contains(&index))
        {
            continue;
        }
        let system = of[game.group].1;
        let status = status(game, system, choices, compared.map(|c| &c.games[index]));
        // An entry without its file is matched in Check matches, not chosen here.
        let is_unfiled = game.files().next().is_none();
        if filter.new_only && status != Status::New || is_unfiled && status != Status::InVault {
            continue;
        }
        let title = title(game);
        if !words.is_empty() {
            let known = format!("{} {}", title.to_lowercase(), game.name.to_lowercase());
            if !words.iter().all(|word| known.contains(word)) {
                continue;
            }
        }
        let region =
            game.entries[0].fields.get(&Field::Region).or(game.guesses.get(&Field::Region));
        rows.push(GameRow {
            key: game.key().to_string(),
            title,
            group: group.id.clone(),
            system: system.map(str::to_string),
            region: region.cloned(),
            bytes: game.files().map(|(_, file)| file.size).sum(),
            status,
            take: taken[index],
        });
    }
    rows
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
    Ok(choices)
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
    let mut remembered = Remembered::default();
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
