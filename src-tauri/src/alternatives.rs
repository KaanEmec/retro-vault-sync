//! A game's alternatives of one kind of picture or one detail: the person chooses the one in use
//! and removes those they don't want, for one game or for ticked games (J22.8, D-101, D-111).
//! A removed picture keeps its file in the vault.

use crate::details::source_name;
use crate::error::{Result, refused};
use crate::state::App;
use engine::catalog::alternatives::{Among, ForGames};
use engine::import::enrich::Kind;
use engine::manage;
use engine::media;
use engine::vault::Vault;
use formats::model::{Field, Provided};
use formats::read::skyscraper_cache;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Which picture or value is meant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pick {
    /// A picture, video or manual of the game, by its media id.
    Media(i64),
    /// A detail's value.
    Value(String),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alternative {
    pub pick: Pick,
    /// The detail's text, or the file name of a picture.
    pub value: String,
    /// For a picture, its file, as `pictureUrl` takes it.
    pub file_id: Option<i64>,
    /// The one the game uses.
    pub current: bool,
    /// The person chose it: a main picture they picked, or their own value of a detail.
    pub chosen: bool,
    /// The library it came from. `None` for the person's own value or a database's.
    pub source: Option<String>,
    /// The site that gave it to the library and when, or the game database that gave it.
    pub provided: Option<Provided>,
    pub region: Option<String>,
    /// Width and height of a picture.
    pub size: Option<[u32; 2]>,
    /// Skyscraper may have made the picture smaller (D-102).
    pub made_smaller: bool,
}

/// A source or region that ticked games have something from.
#[derive(Debug, Serialize)]
pub struct ChoiceOption {
    pub among: Among,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct ChoiceGame {
    pub id: i64,
    pub title: String,
}

/// What choosing for ticked games does, before or after.
#[derive(Debug, Serialize)]
pub struct ChoiceCounts {
    /// The games that use another one, by name.
    pub changes: Vec<ChoiceGame>,
    /// Games that use it already.
    pub already: u64,
    /// Games where the person chose one themselves. They stay as they are.
    pub own: u64,
    /// Games that have none from it.
    pub none: u64,
    /// The change that `undo_alternative` takes back, once it is made.
    pub change: Option<i64>,
}

/// A game's alternatives after a choice or a removal, and the change that `undo_alternative`
/// takes back. `None` when nothing changed.
#[derive(Debug, Serialize)]
pub struct Chosen {
    pub alternatives: Vec<Alternative>,
    pub change: Option<i64>,
}

/// Changes that Undo of this screen takes back.
const UNDONE_HERE: [&str; 5] =
    ["main_media", "choose_value", "remove_media", "remove_value", "choose_for_games"];

pub fn alternatives(app: &App, game_id: i64, kind: Kind) -> Result<Vec<Alternative>> {
    app.read(|vault| list(vault, game_id, kind))
}

/// How many values each detail of a game has, for those with more than one.
pub fn value_counts(app: &App, game_id: i64) -> Result<BTreeMap<Field, usize>> {
    app.read(|vault| {
        let game = vault.catalog.releases(&[game_id])?.pop();
        let game = game.ok_or_else(|| refused("This game is no longer in the vault."))?;
        let mut counts = BTreeMap::new();
        for &field in game.fields.keys() {
            let found = vault.catalog.value_alternatives(game_id, field)?.len();
            if found > 1 {
                counts.insert(field, found);
            }
        }
        Ok(counts)
    })
}

/// Uses a picture or a value. A value other than the imported one becomes the person's own.
pub fn choose_alternative(app: &App, game_id: i64, kind: Kind, pick: Pick) -> Result<Chosen> {
    app.change(|vault| {
        let before = last_change(vault)?;
        match (kind, &pick) {
            (Kind::Media(kind), Pick::Media(media)) => {
                of_game(vault, game_id, *media)?;
                vault.catalog.choose_main_media(*media, kind)?;
            }
            (Kind::Detail(field), Pick::Value(value)) => {
                vault.catalog.choose_value(game_id, field, value)?
            }
            _ => return Err(mismatch()),
        }
        chosen(vault, game_id, kind, before)
    })
}

/// Removes a picture from the game, keeping its file in the vault, or a value from a detail's
/// alternatives. No import brings it back. Undo does.
pub fn remove_alternative(app: &App, game_id: i64, kind: Kind, pick: Pick) -> Result<Chosen> {
    app.change(|vault| {
        let before = last_change(vault)?;
        match (kind, &pick) {
            (Kind::Media(_), Pick::Media(media)) => {
                of_game(vault, game_id, *media)?;
                vault.catalog.remove_media(*media)?;
            }
            (Kind::Detail(field), Pick::Value(value)) => {
                vault.catalog.remove_value(game_id, field, value)?
            }
            _ => return Err(mismatch()),
        }
        chosen(vault, game_id, kind, before)
    })
}

fn last_change(vault: &Vault) -> Result<Option<i64>> {
    Ok(vault.catalog.last_change()?.map(|change| change.id))
}

/// The alternatives, with the change that was just made, if one was.
fn chosen(vault: &Vault, game_id: i64, kind: Kind, before: Option<i64>) -> Result<Chosen> {
    let change = last_change(vault)?.filter(|change| Some(*change) != before);
    Ok(Chosen { alternatives: list(vault, game_id, kind)?, change })
}

/// Takes back a choice or removal of this screen, also one for ticked games, while it is the
/// last change.
pub fn undo_alternative(app: &App, change: i64) -> Result<()> {
    app.change(|vault| {
        let last = vault.catalog.last_change()?;
        let last =
            last.filter(|last| last.id == change && UNDONE_HERE.contains(&last.action.as_str()));
        let last = last.ok_or_else(|| refused("This change can no longer be undone."))?;
        Ok(manage::undo(vault, last.id)?)
    })
}

/// The libraries, and for pictures the regions, that ticked games have something of the kind
/// from.
pub fn choice_options(app: &App, game_ids: Vec<i64>, kind: Kind) -> Result<Vec<ChoiceOption>> {
    app.read(|vault| {
        let catalog = &vault.catalog;
        let mut sources = BTreeSet::new();
        let mut regions = BTreeSet::new();
        match kind {
            Kind::Media(kind) => {
                for game in catalog.releases(&game_ids)? {
                    for media in game.media.iter().filter(|media| media.kind == kind) {
                        sources.extend(media.source);
                        regions.extend(media.region.clone());
                    }
                }
            }
            Kind::Detail(field) => {
                for &game in &game_ids {
                    let records = catalog.records(game)?;
                    let giving = records.iter().filter(|(_, r)| r.fields.contains_key(&field));
                    sources.extend(giving.map(|(source, _)| *source));
                }
            }
        }
        let names = source_names(vault)?;
        let named = sources.into_iter().filter_map(|source| {
            Some(ChoiceOption { among: Among::Source(source), name: names.get(&source)?.clone() })
        });
        let by_region = regions
            .into_iter()
            .map(|region| ChoiceOption { name: region.clone(), among: Among::Region(region) });
        Ok(named.chain(by_region).collect())
    })
}

pub fn preview_choice(
    app: &App,
    game_ids: Vec<i64>,
    kind: Kind,
    among: Among,
) -> Result<ChoiceCounts> {
    app.read(|vault| {
        let counts = match (kind, &among) {
            (Kind::Media(kind), _) => vault.catalog.preview_media_for(&game_ids, kind, &among)?,
            (Kind::Detail(field), Among::Source(source)) => {
                vault.catalog.preview_values_for(&game_ids, field, *source)?
            }
            (Kind::Detail(_), Among::Region(_)) => return Err(mismatch()),
        };
        let change = last_change(vault)?.filter(|_| !counts.changes.is_empty());
        Ok(ChoiceCounts { change, ..choice_counts(vault, counts)? })
    })
}

/// Uses the picture or value of `among` for the ticked games, as one change that
/// `undo_alternative` takes back. It is no rule that later imports follow.
pub fn apply_choice(
    app: &App,
    game_ids: Vec<i64>,
    kind: Kind,
    among: Among,
) -> Result<ChoiceCounts> {
    app.change(|vault| {
        let counts = match (kind, &among) {
            (Kind::Media(kind), _) => vault.catalog.choose_media_for(&game_ids, kind, &among)?,
            (Kind::Detail(field), Among::Source(source)) => {
                vault.catalog.choose_values_for(&game_ids, field, *source)?
            }
            (Kind::Detail(_), Among::Region(_)) => return Err(mismatch()),
        };
        let change = last_change(vault)?.filter(|_| !counts.changes.is_empty());
        Ok(ChoiceCounts { change, ..choice_counts(vault, counts)? })
    })
}

fn list(vault: &Vault, game_id: i64, kind: Kind) -> Result<Vec<Alternative>> {
    let catalog = &vault.catalog;
    let sources = catalog.sources()?;
    let names = source_names(vault)?;
    let name_of = |source: Option<i64>| names.get(&source?).cloned();
    match kind {
        Kind::Detail(field) => {
            let personal = catalog.field(game_id, field)?.is_personal();
            let values = catalog.value_alternatives(game_id, field)?;
            Ok(values
                .into_iter()
                .map(|found| Alternative {
                    pick: Pick::Value(found.value.clone()),
                    chosen: found.current && personal,
                    value: found.value,
                    file_id: None,
                    current: found.current,
                    source: name_of(found.source),
                    provided: found.provided,
                    region: None,
                    size: None,
                    made_smaller: false,
                })
                .collect())
        }
        Kind::Media(kind) => {
            let game = catalog.releases(&[game_id])?.pop();
            let game = game.ok_or_else(|| refused("This game is no longer in the vault."))?;
            let is_cache = |source: Option<i64>| {
                let product = sources.iter().find(|s| Some(s.id) == source).map(|s| &s.product);
                product.is_some_and(|product| product == skyscraper_cache::PRODUCT)
            };
            let of_kind = game.media.iter().filter(|media| media.kind == kind);
            Ok(of_kind
                .map(|media| {
                    let path = vault.resolve(&media.file.path).ok();
                    Alternative {
                        pick: Pick::Media(media.id),
                        value: formats::paths::file_name(&media.file.path).into(),
                        file_id: Some(media.file.id),
                        current: media.is_main,
                        chosen: media.is_main && media.chosen,
                        source: name_of(media.source),
                        provided: None,
                        region: media.region.clone(),
                        size: path.and_then(|path| media::size(&path)).map(<[u32; 2]>::from),
                        made_smaller: is_cache(media.source)
                            && skyscraper_cache::may_shrink(media.kind),
                    }
                })
                .collect())
        }
    }
}

fn source_names(vault: &Vault) -> Result<HashMap<i64, String>> {
    Ok(vault.catalog.sources()?.iter().map(|source| (source.id, source_name(source))).collect())
}

fn choice_counts(vault: &Vault, counts: ForGames) -> Result<ChoiceCounts> {
    let games = vault.catalog.releases(&counts.changes)?;
    Ok(ChoiceCounts {
        changes: games
            .iter()
            .map(|game| ChoiceGame { id: game.id, title: game.title().into() })
            .collect(),
        already: counts.already.len() as u64,
        own: counts.own.len() as u64,
        none: counts.none.len() as u64,
        change: None,
    })
}

/// A media id of another game is refused, so that a screen can't change a game it doesn't show.
fn of_game(vault: &Vault, game_id: i64, media: i64) -> Result<()> {
    let game = vault.catalog.releases(&[game_id])?.pop();
    match game.is_some_and(|game| game.media.iter().any(|m| m.id == media)) {
        true => Ok(()),
        false => Err(refused("This picture is no longer with this game.")),
    }
}

fn mismatch() -> crate::error::ApiError {
    refused("This choice doesn't fit the kind.")
}
