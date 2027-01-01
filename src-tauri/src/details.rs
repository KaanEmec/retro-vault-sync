//! One game with everything that belongs to it.

use crate::database;
use crate::error::{ApiError, Result};
use crate::library::{self, ArcadeSet, FileStatus, Tag};
use crate::state::App;
use crate::system_files::{self, SystemFileRow};
use engine::catalog::edits::Edit;
use engine::catalog::files::Status;
use engine::catalog::matches::Match;
use engine::catalog::questions::QuestionState;
use engine::catalog::releases::{Media, Part, Release, Role};
use engine::catalog::saves::SaveCopy;
use engine::catalog::sources::Source;
use engine::import::recognise;
use engine::locate::Wanted;
use engine::media;
use engine::online_sources::SITES;
use engine::vault::Vault;
use formats::arcade::has_sets;
use formats::detect;
use formats::model::{Field, MediaType, Provided, SourceEntry};
use formats::names;
use formats::paths::file_name;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Details the screen always shows, also without a value.
const CORE_FIELDS: [Field; 5] =
    [Field::Genre, Field::ReleaseDate, Field::Players, Field::Developer, Field::Publisher];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDetails {
    pub id: i64,
    pub title: String,
    pub system: String,
    pub favorite: bool,
    pub edited: bool,
    pub region: Option<String>,
    pub bytes: u64,
    pub status: FileStatus,
    pub missing_disc: Option<u32>,
    pub tags: Vec<Tag>,
    pub issue: Option<GameIssue>,
    pub recognised: Option<Recognised>,
    pub arcade_set: Option<ArcadeSet>,
    pub fields: Vec<FieldValue>,
    pub other_fields: Vec<SourceField>,
    pub media: Vec<MediaFile>,
    pub files: Vec<GameFile>,
    pub system_files: Vec<SystemFileRow>,
    /// Copies of its saves that came from devices and sources, the latest backup first.
    pub saves: Vec<SaveCopy>,
}

/// The entry of a list that the game was recognised as.
#[derive(Debug, PartialEq, Serialize)]
pub struct Recognised {
    pub database: String,
    pub list: String,
    pub version: String,
    /// What was compared: `sha1`, `md5`, `crc32`, `serial` or `name`.
    pub by: String,
    /// Every byte is that of the entry. A name or serial number alone never says so.
    pub verified: bool,
    /// What the entry says otherwise than the game: its title, region or revision.
    pub differs: Vec<KnownValue>,
    /// What an arcade game lacks that is known by its name only, when a list can tell.
    pub lacks: Option<Lacks>,
}

/// The files of an arcade set that its archive lacks, by the names in the list.
#[derive(Debug, PartialEq, Serialize)]
pub struct Lacks {
    pub missing: Vec<String>,
    /// There with other content.
    pub other: Vec<String>,
    /// The parent set that has the other missing files.
    pub parent: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct KnownValue {
    pub field: Field,
    pub value: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "fix", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum GameIssue {
    Locate { target: Wanted },
    Compare { problem_id: String },
    Review { question_id: i64 },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldValue {
    pub field: Field,
    pub value: Option<String>,
    pub original: Option<String>,
    pub edited: bool,
    pub source: Option<String>,
    /// The game database whose value the person took instead of the original.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_from: Option<String>,
    /// The site that gave the original to the source, and when, for a scraper's cache.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provided: Option<Provided>,
}

#[derive(Debug, Serialize)]
pub struct SourceField {
    pub name: String,
    pub value: String,
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFile {
    pub id: Option<i64>,
    pub name: String,
    pub path: String,
    pub role: Role,
    pub disc: Option<u32>,
    pub bytes: u64,
    pub status: FileStatus,
    pub checked_at: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFile {
    pub id: i64,
    pub file_id: i64,
    pub kind: MediaType,
    pub name: String,
    pub bytes: u64,
    pub main: bool,
    pub status: FileStatus,
    pub region: Option<String>,
    pub language: Option<String>,
    pub disc: Option<u32>,
    pub source: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DetailChanges {
    pub set: HashMap<Field, Option<String>>,
    pub revert: Vec<Field>,
}

pub fn game_details(app: &App, game_id: i64) -> Result<GameDetails> {
    app.read(|vault| details(app, vault, game_id))
}

pub fn save_details(app: &App, game_id: i64, changes: DetailChanges) -> Result<GameDetails> {
    let set =
        changes.set.into_iter().map(|(field, value)| (field, value.map_or(Edit::Clear, Edit::Set)));
    let revert = changes.revert.into_iter().map(|field| (field, Edit::UseOriginal));
    let edits: Vec<(Field, Edit)> = set.chain(revert).collect();
    app.change(|vault| {
        vault.catalog.edit_details(game_id, &edits)?;
        details(app, vault, game_id)
    })
}

pub fn set_main_media(app: &App, media_id: i64, kind: MediaType) -> Result<GameDetails> {
    app.change(|vault| {
        let game = vault.catalog.choose_main_media(media_id, kind)?;
        details(app, vault, game)
    })
}

pub fn add_media(app: &App, game_id: i64, kind: MediaType, path: PathBuf) -> Result<GameDetails> {
    // A video can take a while to copy, and the list stays usable meanwhile.
    media::add(&app.vault()?, game_id, kind, &path, &())?;
    app.change(|vault| details(app, vault, game_id))
}

fn details(app: &App, vault: &Vault, id: i64) -> Result<GameDetails> {
    vault.catalog.read(|| Ok(collect(app, vault, id)))?
}

fn collect(app: &App, vault: &Vault, id: i64) -> Result<GameDetails> {
    let catalog = &vault.catalog;
    let game = catalog.releases(&[id])?.pop();
    let gone = || ApiError::new("invalid", "This game is no longer in the vault.");
    let game = game.ok_or_else(gone)?;
    let sources: HashMap<i64, String> =
        catalog.sources()?.iter().map(|source| (source.id, source_name(source))).collect();
    let name_of = |source: Option<i64>| sources.get(&source?).cloned();
    let records = catalog.records(id)?;
    // The catalog keeps no source for each file. With one source there is no doubt.
    let origins: BTreeSet<i64> = records.iter().map(|(source, _)| *source).collect();
    let origin = if origins.len() == 1 { name_of(origins.first().copied()) } else { None };
    let text = |field| game.shown(field).map(String::from);
    let status = game_status(&game.parts);
    Ok(GameDetails {
        id,
        title: game.title().into(),
        system: game.system.clone(),
        favorite: game.shown(Field::Favorite) == Some("true"),
        edited: game.fields.iter().any(|(f, value)| *f != Field::Favorite && value.is_personal()),
        region: text(Field::Region),
        bytes: game.parts.iter().filter_map(|part| part.file.as_ref()).map(|f| f.size).sum(),
        status: status.into(),
        missing_disc: game.missing_disc(),
        tags: library::tags(catalog.tags_among(&[id])?),
        issue: issue(vault, &game, status)?,
        arcade_set: match has_sets(&game.system) {
            true => library::arcade_sets(vault, vec![id])?.remove(&id),
            false => None,
        },
        recognised: match catalog.matches(&[id])?.remove(&id) {
            Some(found) => Some(Recognised {
                differs: differences(&game, &found),
                lacks: lacks(app, vault, &game, &found)?,
                database: found.database,
                list: found.list,
                version: found.version,
                by: found.algo,
                verified: found.verified,
            }),
            None => None,
        },
        fields: fields(
            &game,
            &name_of,
            &records,
            &catalog.database_values(id)?,
            &catalog.said_values(id)?,
        ),
        other_fields: records
            .iter()
            .flat_map(|(source, record)| record.extra.iter().map(move |extra| (source, extra)))
            .map(|(source, (name, value))| SourceField {
                name: name.clone(),
                value: value.clone(),
                source: name_of(Some(*source)).unwrap_or_default(),
            })
            .collect(),
        media: game.media.iter().map(|media| media_file(media, name_of(media.source))).collect(),
        files: game.parts.iter().map(|part| game_file(part, origin.clone())).collect(),
        system_files: system_files::of_system(vault, &game.system)?,
        saves: vault.catalog.save_copies(game.id)?,
    })
}

/// An entry is named like a file: `Star Hopper (Europe) (Rev 1)`. An arcade entry is a set name,
/// which says none of this.
fn differences(game: &Release, found: &Match) -> Vec<KnownValue> {
    let is_arcade = found.database == "arcade";
    let mut known = names::parse(&format!("{}.rom", found.entry), is_arcade).fields();
    [Field::Title, Field::Region, Field::Revision]
        .into_iter()
        .filter_map(|field| Some(KnownValue { field, value: known.remove(&field)? }))
        .filter(|known| game.shown(known.field) != Some(&known.value))
        .collect()
}

/// What the archive of an arcade game lacks that is known by its name only.
fn lacks(app: &App, vault: &Vault, game: &Release, found: &Match) -> Result<Option<Lacks>> {
    if found.verified || !has_sets(&game.system) {
        return Ok(None);
    }
    let differences = recognise::set_differences(vault, &database::of(app, vault)?, game)?;
    Ok(differences.map(|found| Lacks {
        missing: found.missing,
        other: found.other,
        parent: found.parent,
    }))
}

/// The worst condition among the parts, as in the list.
fn game_status(parts: &[Part]) -> Status {
    parts.iter().map(part_status).max().unwrap_or(Status::Unknown)
}

fn part_status(part: &Part) -> Status {
    part.file.as_ref().map_or(Status::Missing, |file| file.status)
}

fn issue(vault: &Vault, game: &Release, status: Status) -> Result<Option<GameIssue>> {
    let part = game.parts.iter().find(|part| part_status(part) == status);
    Ok(match (status, part) {
        (Status::Missing, Some(part)) => Some(GameIssue::Locate {
            target: Wanted::GameFile { game_id: game.id, name: part.name.clone() },
        }),
        (Status::Changed, Some(Part { file: Some(file), .. })) => {
            Some(GameIssue::Compare { problem_id: format!("file:{}", file.id) })
        }
        (Status::Unknown, _) => {
            let open = vault.catalog.questions(QuestionState::Open)?;
            let question = open.iter().find(|question| question.release == Some(game.id));
            question.map(|question| GameIssue::Review { question_id: question.id })
        }
        _ => None,
    })
}

fn fields(
    game: &Release,
    name_of: &dyn Fn(Option<i64>) -> Option<String>,
    records: &[(i64, SourceEntry)],
    databases: &BTreeMap<Field, Vec<(String, String)>>,
    said: &[(Field, String, String)],
) -> Vec<FieldValue> {
    let mut names: Vec<Field> = CORE_FIELDS.to_vec();
    names.extend(game.fields.keys().filter(|field| !CORE_FIELDS.contains(field)));
    let value = |field: Field| {
        let value = game.fields.get(&field).cloned().unwrap_or_default();
        let mut of_source = records.iter().filter(|(source, _)| Some(*source) == value.source);
        let provided = of_source.find_map(|(_, record)| record.provided.get(&field));
        let database = databases.get(&field).and_then(|values| values.first());
        let database = database.map(|(database, _)| database.clone());
        let edited = value.edited.as_ref().filter(|_| !value.cleared);
        let taken = said.iter().find(|(of, _, said)| *of == field && Some(said) == edited);
        FieldValue {
            // A scraper's cache names its site and day; otherwise the database that filled it in.
            provided: (provided.cloned().filter(|_| value.imported.is_some()))
                .or_else(|| database.map(|by| Provided { by, ..Default::default() })),
            field,
            taken_from: taken.map(|(_, database, _)| database.clone()),
            value: value.shown().map(String::from),
            edited: value.is_personal(),
            source: name_of(value.source).filter(|_| value.imported.is_some()),
            original: value.imported,
        }
    };
    names.into_iter().map(value).collect()
}

fn game_file(part: &Part, source: Option<String>) -> GameFile {
    let file = part.file.as_ref();
    GameFile {
        id: file.map(|file| file.id),
        // The whole name, because it is also how a missing part is located.
        name: part.name.clone(),
        path: file.map_or(&part.name, |file| &file.path).clone(),
        role: part.role,
        disc: part.disc,
        bytes: file.map_or(0, |file| file.size),
        status: part_status(part).into(),
        checked_at: file.and_then(|file| file.checked_at.clone()),
        source: source.filter(|_| file.is_some()),
    }
}

fn media_file(media: &Media, source: Option<String>) -> MediaFile {
    MediaFile {
        id: media.id,
        file_id: media.file.id,
        kind: media.kind,
        name: file_name(&media.file.path).into(),
        bytes: media.file.size,
        main: media.is_main,
        status: media.file.status.into(),
        region: media.region.clone(),
        language: media.language.clone(),
        disc: media.disc,
        source,
    }
}

/// Such as `OLD CARD · ES-DE`.
pub fn source_name(source: &Source) -> String {
    let place = Path::new(&source.root).file_name().unwrap_or_default().to_string_lossy();
    let site = SITES.iter().find(|site| site.id == source.product).map(|site| site.name);
    let product = detect::product_name(&source.product).or(site).unwrap_or(&source.product);
    if place.is_empty() { product.into() } else { format!("{place} · {product}") }
}
