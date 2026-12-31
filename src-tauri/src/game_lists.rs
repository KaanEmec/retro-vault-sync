//! The person's game lists: by hand in their own order, or by rule in title order (D-71), and the
//! collections of imported sources that wait for a yes or a no.

use crate::details::source_name;
use crate::error::{Result, refused};
use crate::library::{FileStatus, GamePage, GameQuery, filter, page};
use crate::state::App;
use crate::system_files::GameRef;
use engine::catalog::game_lists;
use engine::catalog::search::{Filter, Sort};
use engine::vault::Vault;
use formats::model::MediaType;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::Ordering;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameList {
    pub id: i64,
    pub name: String,
    /// `None` for a list by hand.
    pub rule: Option<ListRule>,
    /// Games of a list by hand. A list by rule is counted when it is opened.
    pub games: Option<u64>,
    /// This version can't read its rule.
    pub broken: bool,
}

/// The search and filters of a list by rule. The tag is kept by its name.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListRule {
    pub text: String,
    pub system: Option<String>,
    pub region: Option<String>,
    pub status: Option<FileStatus>,
    pub favorites: bool,
    pub tag: Option<String>,
    pub missing_media: Option<MediaType>,
    pub edited: bool,
}

/// A collection of an imported source, offered as a list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListOffer {
    pub source_id: i64,
    /// Such as `OLD CARD · ES-DE`.
    pub source: String,
    pub name: String,
    /// Its games in the vault, in its order.
    pub games: Vec<GameRef>,
    /// Entries that lead to no game of the vault.
    pub unresolved: Vec<String>,
}

impl From<game_lists::GameList> for GameList {
    fn from(list: game_lists::GameList) -> GameList {
        let rule = list.rule.map(|rule| ListRule {
            text: rule.text,
            system: rule.system,
            region: rule.region,
            status: rule.status.map(FileStatus::from),
            favorites: rule.favorite,
            tag: rule.tag,
            missing_media: rule.missing_media,
            edited: rule.edited,
        });
        GameList { id: list.id, name: list.name, rule, games: list.games, broken: list.broken }
    }
}

/// Makes a list by hand with these games, or by rule with the search and filters of `rule`.
pub fn new_game_list(
    app: &App,
    name: String,
    rule: Option<GameQuery>,
    game_ids: Vec<i64>,
) -> Result<i64> {
    if rule.is_some() && !game_ids.is_empty() {
        return Err(refused("A list by rule finds its games itself."));
    }
    app.change(|vault| {
        let rule = rule.map(|query| filter(vault, &query)).transpose()?;
        let catalog = &vault.catalog;
        Ok(catalog.batch(|| {
            let list = catalog.new_list(&name, rule.as_ref())?;
            if rule.is_none() {
                catalog.add_to_list(list, &game_ids)?;
            }
            Ok(list)
        })?)
    })
}

pub fn rename_game_list(app: &App, list_id: i64, name: String) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.rename_list(list_id, &name)?))
}

/// Deletes the list only. Its games and their tags stay.
pub fn delete_game_list(app: &App, list_id: i64) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.delete_list(list_id)?))
}

/// Adds games at the end of a list by hand. A game that is in it keeps its place.
pub fn add_to_game_list(app: &App, list_id: i64, game_ids: Vec<i64>) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.add_to_list(list_id, &game_ids)?))
}

/// Puts a game of a list by hand at place `to`, counted from 0. Its number of games stays, so
/// the window isn't told and needn't load anything again. A plan from before is outdated.
pub fn move_in_game_list(app: &App, list_id: i64, game_id: i64, to: u64) -> Result<()> {
    app.read(|vault| Ok(vault.catalog.move_in_list(list_id, game_id, to)?))?;
    app.changes.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

pub fn remove_from_game_list(app: &App, list_id: i64, game_ids: Vec<i64>) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.remove_from_list(list_id, &game_ids)?))
}

/// A page of the games of a list in its order.
pub fn game_list_games(app: &App, list_id: i64, offset: u64, limit: u64) -> Result<GamePage> {
    app.read(|vault| {
        let rule = vault.catalog.game_lists()?.into_iter().find(|list| list.id == list_id);
        if let Some(rule) = rule.and_then(|list| list.rule) {
            return page(vault, &rule, Sort::Title, false, offset, limit);
        }
        let ids = vault.catalog.list_games(list_id)?;
        let all = page(vault, &among(ids.clone()), Sort::Title, false, 0, 0)?;
        let shown: Vec<i64> = ids.into_iter().skip(offset as usize).take(limit as usize).collect();
        Ok(GamePage { rows: in_order(vault, &shown)?, ..all })
    })
}

/// The collections that sources had and the person hasn't answered yet.
pub fn list_offers(app: &App) -> Result<Vec<ListOffer>> {
    app.read(|vault| {
        let sources = vault.catalog.sources()?;
        let mut offers = Vec::new();
        for offer in vault.catalog.list_offers()? {
            let source = sources.iter().find(|source| source.id == offer.source);
            let games = in_order(vault, &offer.games)?;
            offers.push(ListOffer {
                source_id: offer.source,
                source: source.map(source_name).unwrap_or(offer.product),
                name: offer.name,
                games: games
                    .into_iter()
                    .map(|row| GameRef { id: row.id, title: row.title, system: row.system })
                    .collect(),
                unresolved: offer.unresolved,
            });
        }
        Ok(offers)
    })
}

/// Makes a list by hand of the collection, named `list_name`.
pub fn accept_list_offer(
    app: &App,
    source_id: i64,
    name: String,
    list_name: String,
) -> Result<i64> {
    app.change(|vault| Ok(vault.catalog.accept_offer(source_id, &name, &list_name)?))
}

/// Offers it again only when the source has it with other games (D-72).
pub fn decline_list_offer(app: &App, source_id: i64, name: String) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.decline_offer(source_id, &name)?))
}

fn among(ids: Vec<i64>) -> Filter {
    Filter { among: Some(ids), ..Filter::default() }
}

/// The rows of these games in this order.
fn in_order(vault: &Vault, ids: &[i64]) -> Result<Vec<crate::library::GameRow>> {
    let place: HashMap<i64, usize> = ids.iter().enumerate().map(|(at, id)| (*id, at)).collect();
    let mut rows = page(vault, &among(ids.to_vec()), Sort::Title, false, 0, ids.len() as u64)?.rows;
    rows.sort_by_key(|row| place.get(&row.id).copied());
    Ok(rows)
}
