//! The list of games: search, filters, sorting and pages.

use super::files::Status;
use super::releases::{Release, ReleaseKind};
use super::{CHUNK, Catalog, id_list, to_json};
use crate::Result;
use crate::export::Scope;
use formats::model::{Field, MediaType};
use rusqlite::{ToSql, named_params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Which games to list. Everything that is set must hold. A game list by rule keeps one as
/// JSON, without `among`. A stored rule with a field that is unknown now fails to read rather
/// than match more games, so rename a field only with a migration of `game_lists.rule`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    /// Beginnings of words in titles, versions, file names, genres, tags, system ids and system
    /// names.
    pub text: String,
    pub system: Option<String>,
    pub region: Option<String>,
    pub status: Option<Status>,
    pub favorite: bool,
    pub tag: Option<String>,
    /// Games without any file of this kind.
    pub missing_media: Option<MediaType>,
    /// Games with a detail the person changed. A favourite mark alone doesn't count.
    pub edited: bool,
    /// Only these, such as the games of the last import or the ticked ones.
    #[serde(skip)]
    pub among: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Title,
    System,
    Region,
    Size,
    Status,
}

/// What a row of the list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i64,
    pub system: String,
    pub title: String,
    pub version: Option<String>,
    /// Where another game of the console has the same title and the same version, or neither has
    /// one. Upper and lower case count as the same.
    pub file_name: Option<String>,
    pub region: String,
    pub genre: String,
    pub favorite: bool,
    pub edited: bool,
    /// Bytes of the game's own files.
    pub size: u64,
    /// The worst condition among the game's files. Media don't count.
    pub status: Status,
    /// Kinds of media the game has.
    pub media: Vec<MediaType>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub rows: Vec<Row>,
    /// Games on all pages.
    pub total: u64,
    /// Bytes of the games on all pages.
    pub bytes: u64,
    /// Matching games per system, also of the systems that `Filter::system` leaves out.
    pub systems: Vec<(String, u64)>,
}

/// The games of one system.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemTotal {
    pub system: String,
    pub games: u64,
    pub bytes: u64,
    /// Games whose files all passed their last check.
    pub available: u64,
    pub favorites: u64,
}

const WHERE: &str = "
  (:region IS NULL OR instr('; ' || region || '; ', '; ' || :region || '; '))
  AND (:status IS NULL OR status = :status)
  AND (NOT :favorite OR favorite)
  AND (NOT :edited OR edited)
  AND (:media IS NULL OR media & :media = 0)
  AND (:tag IS NULL OR release_id IN (
    SELECT release_id FROM release_tags JOIN tags ON id = tag_id WHERE name = :tag))
  AND (:among IS NULL OR release_id IN (SELECT value FROM json_each(:among)))
  AND (:text IS NULL OR release_id IN (SELECT rowid FROM search WHERE search MATCH :text))";

impl Sort {
    fn columns(self, reverse: bool) -> String {
        let column = match self {
            Sort::Title => "sort_key",
            Sort::System => "system",
            Sort::Region => "region",
            Sort::Size => "size",
            Sort::Status => "status",
        };
        let direction = if reverse { "DESC" } else { "ASC" };
        // The id last, so that games with the same title never change places between pages.
        format!("{column} {direction}, sort_key, release_id")
    }
}

impl Catalog {
    /// One page of the list, with the number of matches in total and per system.
    pub fn list(
        &self,
        filter: &Filter,
        sort: Sort,
        reverse: bool,
        offset: u64,
        limit: u64,
    ) -> Result<Page> {
        self.read(|| {
            let systems = self.query(
                filter,
                &format!(
                    "SELECT system, count(*), sum(size) FROM listing WHERE {WHERE} GROUP BY system"
                ),
                &[],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?, r.get::<_, u64>(2)?)),
            )?;
            let (total, bytes) = systems
                .iter()
                .filter(|(system, ..)| filter.system.as_ref().is_none_or(|s| s == system))
                .fold((0, 0), |(total, bytes), (_, games, size)| (total + games, bytes + size));
            let systems = systems.into_iter().map(|(system, games, _)| (system, games)).collect();
            let order = sort.columns(reverse);
            let mut rows = self.query(
                filter,
                // Sorting only ids first keeps pages at the end of a long list quick.
                &format!(
                    "SELECT * FROM listing WHERE release_id IN (
                       SELECT release_id FROM listing
                       WHERE (:system IS NULL OR system = :system) AND {WHERE}
                       ORDER BY {order} LIMIT :limit OFFSET :offset)
                     ORDER BY {order}",
                ),
                &[(":system", &filter.system), (":limit", &limit), (":offset", &offset)],
                row,
            )?;
            self.add_tags(&mut rows)?;
            self.add_versions(&mut rows)?;
            Ok(Page { rows, total, bytes, systems })
        })
    }

    /// Ids of all matching games in list order, for selecting them.
    pub fn list_ids(&self, filter: &Filter, sort: Sort, reverse: bool) -> Result<Vec<i64>> {
        self.query(
            filter,
            &format!(
                "SELECT release_id FROM listing
                 WHERE (:system IS NULL OR system = :system) AND {WHERE} ORDER BY {}",
                sort.columns(reverse)
            ),
            &[(":system", &filter.system)],
            |r| r.get(0),
        )
    }

    /// Every system with games, by id.
    pub fn totals(&self) -> Result<Vec<SystemTotal>> {
        self.rows(
            "SELECT system, count(*), sum(size), sum(status = ?1), sum(favorite)
             FROM listing GROUP BY system",
            [Status::Available as i64],
            |r| {
                Ok(SystemTotal {
                    system: r.get(0)?,
                    games: r.get(1)?,
                    bytes: r.get(2)?,
                    available: r.get(3)?,
                    favorites: r.get(4)?,
                })
            },
        )
    }

    /// How many games of `systems` a scope holds, and the bytes of their files and of their main
    /// media of these kinds, on a drive with this block size. Games with a missing file don't
    /// count.
    pub fn size_of(
        &self,
        scope: &Scope,
        systems: &[String],
        kinds: &[MediaType],
        block: u64,
    ) -> Result<(u64, u64)> {
        // Looking into one text is quicker than a list for each of 800,000 rows.
        let kinds: String = kinds.iter().map(|kind| format!(";{kind};")).collect();
        let sums = self.rows(
            "WITH chosen AS MATERIALIZED (
               SELECT release_id, (size + :block - 1) / :block AS blocks FROM listing
               WHERE status <> :missing AND system IN (SELECT value FROM json_each(:within))
                 AND (system IN (SELECT value FROM json_each(:whole))
                   OR release_id IN (SELECT value FROM json_each(:added)))
                 AND release_id NOT IN (SELECT value FROM json_each(:removed)))
             SELECT count(*), :block * (coalesce(sum(blocks), 0) + (
               SELECT coalesce(sum((media.size + :block - 1) / :block), 0)
               FROM chosen CROSS JOIN listing_media AS media USING (release_id)
               WHERE instr(:kinds, ';' || kind || ';')))
             FROM chosen",
            named_params! {
                ":missing": Status::Missing as i64, ":within": to_json(&systems)?,
                ":whole": to_json(&scope.systems)?, ":added": id_list(&scope.added),
                ":removed": id_list(&scope.removed), ":kinds": kinds,
                ":block": block,
            },
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(sums.into_iter().next().unwrap_or_default())
    }

    /// Regions that occur in the vault, for the filter.
    pub fn regions(&self) -> Result<Vec<String>> {
        let values: Vec<String> =
            self.rows("SELECT DISTINCT region FROM listing", [], |r| r.get(0))?;
        let mut regions: Vec<String> =
            values.iter().flat_map(|v| v.split("; ")).map(String::from).collect();
        regions.retain(|region| !region.is_empty());
        regions.sort();
        regions.dedup();
        Ok(regions)
    }

    fn query<T>(
        &self,
        filter: &Filter,
        sql: &str,
        more: &[(&str, &dyn ToSql)],
        map: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>> {
        let status = filter.status.map(|s| s as i64);
        let media = filter.missing_media.map(media_bit);
        let among = filter.among.as_deref().map(id_list);
        let text = search_terms(&filter.text);
        let mut params: Vec<(&str, &dyn ToSql)> = named_params! {
            ":region": filter.region, ":status": status, ":favorite": filter.favorite,
            ":edited": filter.edited, ":media": media, ":tag": filter.tag,
            ":among": among, ":text": text,
        }
        .to_vec();
        params.extend(more);
        self.rows(sql, params.as_slice(), map)
    }

    fn add_tags(&self, rows: &mut [Row]) -> Result<()> {
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        let mut tags: HashMap<i64, Vec<String>> = HashMap::new();
        for (release, tag) in self.tags_of(&id_list(&ids))? {
            tags.entry(release).or_default().push(tag);
        }
        for row in rows {
            row.tags = tags.remove(&row.id).unwrap_or_default();
        }
        Ok(())
    }

    fn add_versions(&self, rows: &mut [Row]) -> Result<()> {
        let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
        let alike: Vec<(i64, String, String)> = self.rows(
            "SELECT release_id, system, title FROM listing
             WHERE (system, title COLLATE NOCASE) IN (
               SELECT system, title FROM listing
               WHERE release_id IN (SELECT value FROM json_each(?1)))",
            [id_list(&ids)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let all: Vec<i64> = alike.iter().map(|(id, ..)| *id).collect();
        let versions: HashMap<i64, String> = self
            .rows(
                "SELECT release_id, ifnull(edited, imported) FROM release_fields
                 WHERE release_id IN (SELECT value FROM json_each(?1)) AND field = ?2
                   AND NOT cleared AND ifnull(edited, imported) <> ''",
                [&id_list(&all), Field::Revision.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
            .into_iter()
            .collect();
        let mut same: HashMap<_, Vec<i64>> = HashMap::new();
        for (id, system, title) in alike {
            let version = versions.get(&id).map(|version| version.to_ascii_lowercase());
            same.entry((system, title.to_ascii_lowercase(), version)).or_default().push(id);
        }
        let same: Vec<i64> = same.into_values().filter(|ids| ids.len() > 1).flatten().collect();
        let mut names: HashMap<i64, String> = self
            .rows(
                "SELECT release_id, name FROM release_files
                 WHERE release_id IN (SELECT value FROM json_each(?1)) AND is_entry",
                [id_list(&same)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
            .into_iter()
            .collect();
        for row in rows {
            row.version = versions.get(&row.id).cloned();
            row.file_name = names.remove(&row.id);
        }
        Ok(())
    }

    /// Builds the list and the search index again from the rest of the catalog.
    pub fn rebuild_search(&self) -> Result<()> {
        self.batch(|| {
            self.db.execute_batch(
                "DROP TABLE IF EXISTS listing_media; DROP TABLE IF EXISTS listing;
                 DROP TABLE IF EXISTS search;",
            )?;
            self.db.execute_batch(include_str!("search.sql"))?;
            self.touch_listing(&self.all_releases()?);
            Ok(())
        })
    }

    /// Up to 1.5 the search index had no versions. Adds those that the vault has, once.
    pub(crate) fn search_versions(&self) -> Result<()> {
        const DONE: &str = "versions_searched";
        if self.meta(DONE)?.is_some() {
            return Ok(());
        }
        self.batch(|| {
            let with_version: Vec<i64> = self.rows(
                "SELECT release_id FROM release_fields WHERE field = ?1",
                [Field::Revision.as_str()],
                |r| r.get(0),
            )?;
            self.touch_listing(&with_version);
            self.set_meta(DONE, "true")
        })
    }

    /// Brings the rows of these releases up to date. `batch` calls it before it commits.
    pub(super) fn refresh_listing(&self, releases: &[i64]) -> Result<()> {
        for chunk in releases.chunks(CHUNK) {
            self.execute(
                "DELETE FROM listing WHERE release_id IN (SELECT value FROM json_each(?1))",
                [id_list(chunk)],
            )?;
            for release in self.releases(chunk)? {
                if release.kind != ReleaseKind::Needed {
                    self.insert_listing(&release)?;
                }
            }
            self.execute(
                "INSERT INTO listing_media
                 SELECT media.release_id, media.kind, files.size
                 FROM media JOIN files ON files.id = media.file_id JOIN listing USING (release_id)
                 WHERE media.is_main AND release_id IN (SELECT value FROM json_each(?1))",
                [id_list(chunk)],
            )?;
        }
        Ok(())
    }

    fn insert_listing(&self, release: &Release) -> Result<()> {
        let text = |field| release.shown(field).unwrap_or_default();
        let title = release.title();
        let sort_title = release.shown(Field::SortTitle);
        let edited =
            release.fields.iter().any(|(f, value)| *f != Field::Favorite && value.is_personal());
        let size: u64 = release.parts.iter().filter_map(|p| p.file.as_ref()).map(|f| f.size).sum();
        let status = release
            .parts
            .iter()
            .map(|p| p.file.as_ref().map_or(Status::Missing, |f| f.status))
            .max()
            .unwrap_or(Status::Unknown);
        let media = release.media.iter().fold(0, |bits, m| bits | media_bit(m.kind));
        self.execute(
            "INSERT INTO listing (release_id, system, title, sort_key, region, genre, favorite,
               edited, size, status, media)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            (
                release.id,
                &release.system,
                title,
                sort_key(sort_title.unwrap_or(title)),
                text(Field::Region),
                text(Field::Genre),
                text(Field::Favorite) == "true",
                edited,
                size,
                status as i64,
                media,
            ),
        )?;
        let system = formats::systems::get(&release.system)
            .map_or(String::new(), |s| format!("{}\n{}", s.name, s.mark));
        let files: Vec<&str> = release.parts.iter().map(|p| p.name.as_str()).collect();
        self.execute(
            "INSERT INTO search (rowid, title, other_titles, files, genre, tags, system)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                release.id,
                title,
                [sort_title.unwrap_or_default(), text(Field::AltTitles), text(Field::Revision)]
                    .join("\n"),
                files.join("\n"),
                text(Field::Genre),
                release.tags.join("\n"),
                format!("{}\n{}", release.system, system),
            ),
        )?;
        Ok(())
    }
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let status: usize = r.get("status")?;
    let media: i64 = r.get("media")?;
    Ok(Row {
        id: r.get("release_id")?,
        system: r.get("system")?,
        title: r.get("title")?,
        version: None,
        file_name: None,
        region: r.get("region")?,
        genre: r.get("genre")?,
        favorite: r.get("favorite")?,
        edited: r.get("edited")?,
        size: r.get("size")?,
        status: Status::ALL.get(status).copied().unwrap_or(Status::Unknown),
        media: MediaType::ALL.iter().copied().filter(|&m| media & media_bit(m) != 0).collect(),
        tags: Vec::new(),
    })
}

fn media_bit(kind: MediaType) -> i64 {
    1 << kind as i64
}

/// Without case and accents, so that `Élan` stands near `Elan`.
fn sort_key(title: &str) -> String {
    title.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// The search words as an FTS5 query, or `None` for no search. Each one is quoted, because
/// `-`, `*` and `AND` in a title are plain text.
fn search_terms(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests;
