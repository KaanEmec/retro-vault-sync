//! The list of games, and changes to several games at once.

use crate::database;
use crate::error::{Result, refused};
use crate::game_lists::GameList;
use crate::state::App;
use engine::catalog::edits::Edit;
use engine::catalog::files::Status;
use engine::catalog::search::{Filter, Row, Sort};
use engine::import::Report;
use engine::manage;
use engine::reference::database_files;
use engine::vault::Vault;
use formats::arcade::has_sets;
use formats::model::{Field, MediaType};
use formats::systems;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Verified,
    Missing,
    Changed,
    Unknown,
}

impl From<Status> for FileStatus {
    fn from(status: Status) -> FileStatus {
        match status {
            Status::Available => FileStatus::Verified,
            Status::Missing => FileStatus::Missing,
            Status::Changed => FileStatus::Changed,
            Status::Unknown => FileStatus::Unknown,
        }
    }
}

impl From<FileStatus> for Status {
    fn from(status: FileStatus) -> Status {
        match status {
            FileStatus::Verified => Status::Available,
            FileStatus::Missing => Status::Missing,
            FileStatus::Changed => Status::Changed,
            FileStatus::Unknown => Status::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct System {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct SystemCount {
    #[serde(flatten)]
    pub system: System,
    pub games: u64,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub action: &'static str,
    pub games: u64,
}

#[derive(Debug, Serialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub games: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySummary {
    pub games: u64,
    pub bytes: u64,
    pub verified: u64,
    pub favorites: u64,
    pub problems: usize,
    pub systems: Vec<SystemCount>,
    pub tags: Vec<Tag>,
    pub game_lists: Vec<GameList>,
    pub regions: Vec<String>,
    pub game_database: bool,
    pub last_change: Option<Change>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    Title,
    System,
    Region,
    Bytes,
    Status,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameQuery {
    pub text: String,
    pub system: Option<String>,
    pub tag: Option<i64>,
    pub favorites: bool,
    pub region: Option<String>,
    pub status: Option<FileStatus>,
    pub missing_media: Option<MediaType>,
    pub edited: bool,
    pub import_id: Option<i64>,
    pub sort: SortKey,
    pub descending: bool,
}

#[derive(Debug, Serialize)]
pub struct GamePage {
    pub total: u64,
    pub bytes: u64,
    pub rows: Vec<GameRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRow {
    pub id: i64,
    pub title: String,
    pub version: Option<String>,
    /// Only where the title and the version don't tell the game from another one.
    pub file_name: Option<String>,
    pub system: String,
    pub favorite: bool,
    pub edited: bool,
    pub genre: Option<String>,
    pub tags: Vec<String>,
    pub region: Option<String>,
    pub bytes: u64,
    pub status: FileStatus,
    pub missing_disc: Option<u32>,
    pub media: Vec<MediaType>,
    /// Which set an arcade game is, by a list. `None` for other games, and while it wasn't
    /// looked up in any.
    pub arcade_set: Option<ArcadeSet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ArcadeSet {
    Content,
    Name,
    /// No list knows it.
    None,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovalPreview {
    pub games: u64,
    pub files: u64,
    pub bytes: u64,
    pub shared_files: u64,
}

impl From<manage::Removal> for RemovalPreview {
    fn from(removal: manage::Removal) -> RemovalPreview {
        RemovalPreview {
            games: removal.games,
            files: removal.files,
            bytes: removal.bytes,
            shared_files: removal.shared_files,
        }
    }
}

/// A system by its id, also when this version of the app doesn't know it.
pub fn system(id: &str) -> System {
    System { id: id.into(), name: systems::get(id).map_or(id, |system| system.name).into() }
}

fn by_name(name: &str) -> String {
    name.to_lowercase()
}

pub fn library_summary(app: &App) -> Result<LibrarySummary> {
    app.read(|vault| {
        let databases = database_files::in_order(vault, &database::path(app))?;
        let catalog = &vault.catalog;
        let totals = catalog.totals()?;
        let mut systems: Vec<SystemCount> = totals
            .iter()
            .map(|t| SystemCount { system: system(&t.system), games: t.games, bytes: t.bytes })
            .collect();
        systems.sort_by_cached_key(|count| by_name(&count.system.name));
        Ok(LibrarySummary {
            games: totals.iter().map(|t| t.games).sum(),
            bytes: totals.iter().map(|t| t.bytes).sum(),
            verified: totals.iter().map(|t| t.available).sum(),
            favorites: totals.iter().map(|t| t.favorites).sum(),
            problems: crate::attention::open_problems(vault)?,
            systems,
            tags: tags(catalog.tags()?),
            game_lists: catalog.game_lists()?.into_iter().map(GameList::from).collect(),
            regions: catalog.regions()?,
            game_database: !databases.is_empty(),
            last_change: last_change(vault)?.map(|(change, _)| change),
        })
    })
}

/// The last change to several games with its id. Others, such as one edited title, have no
/// Undo button.
fn last_change(vault: &Vault) -> Result<Option<(Change, i64)>> {
    let Some(change) = vault.catalog.last_change()? else { return Ok(None) };
    let action = match change.action.as_str() {
        "favorite" => "favorite",
        "tag" | "tags" | "delete_tag" => "tags",
        "system" => "system",
        // A run that only asked about titles changed no game.
        "database_details" if change.games > 0 => "details",
        "choose_for_games" => "choices",
        _ => return Ok(None),
    };
    Ok(Some((Change { action, games: change.games }, change.id)))
}

pub fn tags(tags: Vec<engine::catalog::tags::Tag>) -> Vec<Tag> {
    tags.into_iter().map(|tag| Tag { id: tag.id, name: tag.name, games: tag.games }).collect()
}

pub fn all_systems(_: &App) -> Result<Vec<System>> {
    let mut all: Vec<System> = systems::all().iter().map(|s| system(s.id)).collect();
    all.sort_by_cached_key(|system| by_name(&system.name));
    Ok(all)
}

pub fn filter(vault: &Vault, query: &GameQuery) -> Result<Filter> {
    Ok(Filter {
        text: query.text.clone(),
        system: query.system.clone(),
        region: query.region.clone(),
        status: query.status.map(Status::from),
        favorite: query.favorites,
        tag: query.tag.map(|id| vault.catalog.tag_name(id)).transpose()?,
        missing_media: query.missing_media,
        edited: query.edited,
        among: query.import_id.map(|id| added_by(vault, id)).transpose()?,
    })
}

/// The games that one import added.
fn added_by(vault: &Vault, import: i64) -> Result<Vec<i64>> {
    let (.., report) = vault.catalog.operation(import)?;
    let report: Report = report.and_then(|r| serde_json::from_value(r).ok()).unwrap_or_default();
    Ok(report.releases.into_iter().flat_map(|(first, last)| first..=last).collect())
}

fn sort(query: &GameQuery) -> Sort {
    match query.sort {
        SortKey::Title => Sort::Title,
        SortKey::System => Sort::System,
        SortKey::Region => Sort::Region,
        SortKey::Bytes => Sort::Size,
        SortKey::Status => Sort::Status,
    }
}

pub fn list_games(app: &App, query: GameQuery, offset: u64, limit: u64) -> Result<GamePage> {
    app.read(|vault| {
        let filter = filter(vault, &query)?;
        page(vault, &filter, sort(&query), query.descending, offset, limit)
    })
}

/// One page of the matching games.
pub fn page(
    vault: &Vault,
    filter: &Filter,
    sort: Sort,
    descending: bool,
    offset: u64,
    limit: u64,
) -> Result<GamePage> {
    let page = vault.catalog.list(filter, sort, descending, offset, limit)?;
    let incomplete: Vec<i64> =
        page.rows.iter().filter(|r| r.status == Status::Missing).map(|r| r.id).collect();
    let mut discs: HashMap<i64, Option<u32>> = vault
        .catalog
        .releases(&incomplete)?
        .iter()
        .map(|release| (release.id, release.missing_disc()))
        .collect();
    let arcade = page.rows.iter().filter(|r| has_sets(&r.system)).map(|r| r.id).collect();
    let arcade = arcade_sets(vault, arcade)?;
    let row = |row: Row| GameRow {
        arcade_set: arcade.get(&row.id).copied(),
        missing_disc: discs.remove(&row.id).flatten(),
        id: row.id,
        title: row.title,
        version: row.version,
        file_name: row.file_name,
        system: row.system,
        favorite: row.favorite,
        edited: row.edited,
        genre: Some(row.genre).filter(|genre| !genre.is_empty()),
        tags: row.tags,
        region: Some(row.region).filter(|region| !region.is_empty()),
        bytes: row.size,
        status: row.status.into(),
        media: row.media,
    };
    Ok(GamePage {
        total: page.total,
        bytes: page.bytes,
        rows: page.rows.into_iter().map(row).collect(),
    })
}

/// How each of these arcade games is known. One that wasn't looked up yet is left out.
pub fn arcade_sets(vault: &Vault, games: Vec<i64>) -> Result<HashMap<i64, ArcadeSet>> {
    let looked_up = vault.catalog.looked_up(&games)?;
    let mut sets: HashMap<i64, ArcadeSet> =
        looked_up.into_iter().map(|id| (id, ArcadeSet::None)).collect();
    for (id, found) in vault.catalog.matches(&games)? {
        sets.insert(id, if found.verified { ArcadeSet::Content } else { ArcadeSet::Name });
    }
    Ok(sets)
}

pub fn game_ids(app: &App, query: GameQuery) -> Result<Vec<i64>> {
    app.read(|vault| {
        Ok(vault.catalog.list_ids(&filter(vault, &query)?, sort(&query), query.descending)?)
    })
}

pub fn set_favorite(app: &App, game_ids: Vec<i64>, favorite: bool) -> Result<()> {
    let value = Edit::Set(favorite.to_string());
    app.change(|vault| Ok(vault.catalog.edit(&game_ids, Field::Favorite, &value)?))
}

pub fn tags_of(app: &App, game_ids: Vec<i64>) -> Result<Vec<Tag>> {
    app.read(|vault| Ok(tags(vault.catalog.tags_among(&game_ids)?)))
}

pub fn change_tags(
    app: &App,
    game_ids: Vec<i64>,
    add: Vec<String>,
    remove: Vec<String>,
) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.change_tags(&game_ids, &add, &remove)?))
}

pub fn rename_tag(app: &App, tag_id: i64, name: String) -> Result<()> {
    app.change(|vault| {
        let old = vault.catalog.tag_name(tag_id)?;
        Ok(vault.catalog.rename_tag(&old, &name)?)
    })
}

pub fn delete_tag(app: &App, tag_id: i64) -> Result<()> {
    app.change(|vault| Ok(vault.catalog.delete_tag(&vault.catalog.tag_name(tag_id)?)?))
}

pub fn change_system(app: &App, game_ids: Vec<i64>, system: String) -> Result<()> {
    app.change_files(|vault| Ok(manage::change_system(vault, &game_ids, &system)?))
}

pub fn undo_change(app: &App) -> Result<()> {
    let last = app.read(last_change)?;
    let (change, id) = last.ok_or_else(|| refused("This change can no longer be undone."))?;
    match change.action {
        "system" => app.change_files(|vault| Ok(manage::undo(vault, id)?)),
        _ => app.change(|vault| Ok(manage::undo(vault, id)?)),
    }
}

/// Takes back what came back from a destination before the review of its update. Refused once
/// another change came after it.
pub fn undo_changes_back(app: &App, change_id: i64) -> Result<()> {
    app.change(|vault| Ok(manage::undo(vault, change_id)?))
}

pub fn removal_preview(app: &App, game_ids: Vec<i64>) -> Result<RemovalPreview> {
    app.read(|vault| Ok(manage::preview_removal(vault, &game_ids)?.into()))
}

pub fn remove_games(app: &App, game_ids: Vec<i64>) -> Result<()> {
    app.change_files(|vault| Ok(manage::remove(vault, &game_ids)?))
}
