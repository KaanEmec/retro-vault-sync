//! What the destination won't show, and what is left to do, before and after an export.

use super::layout::split_type;
use super::media::Choice;
use super::place::{Notice, Part};
use super::warnings::{Cause, Checks};
use super::{Plan, PlannedFile, Reason, State, What};
use crate::Result;
use crate::catalog::Catalog;
use crate::catalog::releases::Release;
use formats::model::{ExportGame, Field, MediaType};
use formats::paths::file_name;
use formats::players;
use formats::rules::Target;
use formats::write::{Kept, kept};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const MOST_STEPS: usize = 3;

formats::named_enum! {
    /// In the order of the report: what the person did comes first.
    LossKind {
        /// The person's own edit, which the target has no place for.
        Edit = "edit",
        Field = "field",
        Media = "media",
        /// More pictures of a kind than the target takes.
        Alternate = "alternate",
        /// Kept, but not exactly.
        Changed = "changed",
        /// Fields of the old library that the app doesn't know.
        Unknown = "unknown",
    }
}

/// One thing that the destination won't show, for all games together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loss {
    pub kind: LossKind,
    pub field: Option<Field>,
    pub media: Option<MediaType>,
    pub games: usize,
    pub example: Option<Example>,
    /// What changes, for [`LossKind::Changed`], and the names of the fields, for
    /// [`LossKind::Unknown`].
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub title: String,
    pub vault: String,
    /// What is shown there instead. Empty when nothing is.
    pub destination: String,
}

/// The cover of a game that has several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChosenCover {
    pub release: i64,
    pub title: String,
    /// Path in the vault.
    pub cover: String,
    pub out_of: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The game, if it is about one.
    pub title: Option<String>,
    /// Below the export root or the whole path, if it is about one file.
    pub path: Option<String>,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

/// Media that the person left out this time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeftOut {
    pub media: MediaType,
    pub files: usize,
}

/// Kept in the catalog with its export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub target: String,
    pub target_name: String,
    pub root: PathBuf,
    /// What lies apart from the root.
    #[serde(default)]
    pub folders: BTreeMap<Part, PathBuf>,
    /// Chosen games that are at the destination.
    pub games: usize,
    pub games_added: usize,
    pub files_written: usize,
    pub files_updated: usize,
    pub files_identical: usize,
    pub losses: Vec<Loss>,
    pub covers: Vec<ChosenCover>,
    pub skipped: Vec<Item>,
    pub left_out: Vec<LeftOut>,
    pub renamed: Vec<Renamed>,
    pub failed: Vec<Item>,
    /// What the lists couldn't take as it is, and files that were removed: a path and a text.
    pub notes: Vec<(String, String)>,
    pub checks: Checks,
    pub notices: Vec<Notice>,
    /// What to do at the destination, three at most.
    pub steps: Vec<String>,
    /// For "Games not showing up?".
    pub help: Vec<String>,
}

impl Loss {
    pub fn text(&self) -> String {
        let count = self.games;
        let field = |name: fn(Field) -> [&'static str; 2]| {
            self.field.map_or("detail", |field| name(field)[usize::from(count != 1)])
        };
        let media = self.media.map_or("file".into(), |kind| kind.as_str().replace('_', " "));
        let (games, have) = if count == 1 { ("game", "has") } else { ("games", "have") };
        match self.kind {
            LossKind::Edit => format!("{count} edited {} won't show.", field(noun)),
            LossKind::Field => format!("{count} {} won't show.", field(noun)),
            LossKind::Media => format!("{count} {games} {have} a {media} that won't show."),
            LossKind::Alternate => {
                format!("{count} {games} {have} more than one {media}. Only the main one shows.")
            }
            LossKind::Changed => {
                let is_certain = self.example.as_ref().is_some_and(|e| !e.destination.is_empty());
                let verb = match (is_certain, count) {
                    (false, _) => "may change",
                    (true, 1) => "changes",
                    (true, _) => "change",
                };
                let detail = self.detail.iter().map(|detail| format!(": {detail}"));
                format!("{count} {} {verb}{}.", field(noun), detail.collect::<String>())
            }
            LossKind::Unknown => {
                let names = self.detail.as_deref().unwrap_or_default();
                format!(
                    "{count} {games} {have} fields that only the old library knows. They stay in \
                     the vault: {names}."
                )
            }
        }
    }
}

/// For one and for several.
fn noun(field: Field) -> [&'static str; 2] {
    match field {
        Field::Title => ["title", "titles"],
        Field::SortTitle => ["sort title", "sort titles"],
        Field::AltTitles => ["other title", "other titles"],
        Field::Description => ["description", "descriptions"],
        Field::Developer => ["developer", "developers"],
        Field::Publisher => ["publisher", "publishers"],
        Field::Genre => ["genre", "genres"],
        Field::Series => ["series", "series"],
        Field::Players => ["number of players", "numbers of players"],
        Field::ReleaseDate => ["release date", "release dates"],
        Field::Rating => ["rating", "ratings"],
        Field::AgeRating => ["age rating", "age ratings"],
        Field::Region => ["region", "regions"],
        Field::Language => ["language", "languages"],
        Field::Revision => ["revision", "revisions"],
        Field::Favorite => ["favorite", "favorites"],
        Field::Hidden => ["hidden mark", "hidden marks"],
        Field::Completed => ["completed mark", "completed marks"],
        Field::KidGame => ["mark for children", "marks for children"],
        Field::Broken => ["mark for broken games", "marks for broken games"],
        Field::PlayCount => ["play count", "play counts"],
        Field::PlayTime => ["play time", "play times"],
        Field::LastPlayed => ["last played date", "last played dates"],
        Field::Emulator => ["emulator choice", "emulator choices"],
        Field::Core => ["core choice", "core choices"],
    }
}

/// Collects losses game by game.
#[derive(Default)]
pub(super) struct Losses {
    found: BTreeMap<(LossKind, Option<Field>, Option<MediaType>), Loss>,
    pub covers: Vec<ChosenCover>,
    /// Names of fields that the app doesn't know.
    unknown: BTreeSet<String>,
}

/// More field names than this say nothing more.
const MOST_NAMES: usize = 8;

impl Losses {
    /// `listed` is the game as the lists get it. Its file name shows where no title does.
    pub fn add(
        &mut self,
        target: &Target,
        release: &Release,
        listed: &ExportGame,
        choices: &[Choice],
        without: &[MediaType],
    ) {
        for (&field, value) in &release.fields {
            // `false` and an empty value show nothing in the vault either.
            let Some(shown) = value.shown().filter(|v| !v.is_empty() && *v != "false") else {
                continue;
            };
            // Without them, launchers show the file's name and sort by the title.
            let name = split_type(file_name(&listed.entry)).0;
            let is_same = match field {
                Field::Title => shown == name,
                Field::SortTitle => shown == release.title(),
                _ => false,
            };
            if is_same {
                continue;
            }
            let rule = target.field(field);
            let (kind, instead) = match rule.map_or(Kept::Nothing, |_| kept(target, listed, field))
            {
                Kept::Same => continue,
                Kept::As(instead) => (LossKind::Changed, instead),
                Kept::Perhaps => (LossKind::Changed, String::new()),
                Kept::Nothing => {
                    let instead = if field == Field::Title { name } else { "" };
                    let kind = if value.is_personal() { LossKind::Edit } else { LossKind::Field };
                    (kind, instead.to_string())
                }
            };
            let detail = rule.filter(|_| kind == LossKind::Changed);
            let detail = detail.and_then(|rule| rule.changed.as_ref());
            self.count(kind, Some(field), None, detail).get_or_insert_with(|| Example {
                title: release.title().into(),
                vault: shown.into(),
                destination: instead,
            });
        }
        let kinds: BTreeSet<MediaType> = release.media.iter().map(|media| media.kind).collect();
        for kind in kinds.into_iter().filter(|kind| !without.contains(kind)) {
            let Some(choice) = choices.iter().find(|choice| choice.kind == kind) else {
                self.count(LossKind::Media, None, Some(kind), None);
                continue;
            };
            let out_of = release.media.iter().filter(|media| media.kind == kind).count();
            if out_of < 2 {
                continue;
            }
            self.count(LossKind::Alternate, None, Some(kind), None);
            if kind == MediaType::Cover {
                self.covers.push(ChosenCover {
                    release: release.id,
                    title: release.title().into(),
                    cover: choice.path.clone(),
                    out_of,
                });
            }
        }
    }

    pub fn add_unknown(&mut self, release: &Release, names: &[String]) {
        if let Some(name) = names.first() {
            self.count(LossKind::Unknown, None, None, None).get_or_insert_with(|| Example {
                title: release.title().into(),
                vault: name.clone(),
                destination: String::new(),
            });
            self.unknown.extend(names.iter().map(|name| name.trim_start_matches('@').to_string()));
        }
    }

    fn count(
        &mut self,
        kind: LossKind,
        field: Option<Field>,
        media: Option<MediaType>,
        detail: Option<&String>,
    ) -> &mut Option<Example> {
        let loss = self.found.entry((kind, field, media)).or_insert_with(|| Loss {
            kind,
            field,
            media,
            games: 0,
            example: None,
            detail: detail.cloned(),
        });
        loss.games += 1;
        &mut loss.example
    }

    pub fn finish(mut self) -> (Vec<Loss>, Vec<ChosenCover>) {
        let mut names: Vec<String> = self.unknown.into_iter().collect();
        if names.len() > MOST_NAMES {
            let more = names.split_off(MOST_NAMES - 1).len();
            names.push(format!("and {more} more"));
        }
        if let Some(unknown) = self.found.get_mut(&(LossKind::Unknown, None, None)) {
            unknown.detail = Some(names.join(", "));
        }
        (self.found.into_values().collect(), self.covers)
    }
}

impl Report {
    /// What the plan is going to do. The writer corrects it with what really happened.
    pub fn new(plan: &Plan) -> Report {
        let title = |file: &PlannedFile| Some(plan.games[file.game?].title.clone());
        let stays = |file: &&PlannedFile| {
            matches!(file.state, State::Excluded | State::Conflicting)
                && !plan.is_written(file)
                && file.reason != Some(Reason::LeftOut)
        };
        let files = plan.files.iter().filter(stays).filter_map(|file| {
            let reason = file.reason.clone()?;
            Some(Item { title: title(file), path: Some(plan.places.shown(&file.path)), reason })
        });
        let games = plan.games.iter().filter_map(|game| {
            let reason = game.excluded.clone()?;
            Some(Item { title: Some(game.title.clone()), path: None, reason })
        });
        let mut left_out: BTreeMap<MediaType, usize> = BTreeMap::new();
        for file in plan.files.iter().filter(|file| file.reason == Some(Reason::LeftOut)) {
            if let What::Media(kind) = file.what {
                *left_out.entry(kind).or_default() += 1;
            }
        }
        let renamed = plan.files.iter().filter_map(|file| {
            let to = file_name(&file.path).to_string();
            Some(Renamed { from: file.renamed_from.clone()?, to })
        });
        let (steps, help) = steps(plan);
        let written = plan.files.iter().filter(|file| plan.is_written(file));
        let (new, updated): (Vec<_>, Vec<_>) = written.partition(|file| file.state == State::New);
        Report {
            target: plan.target.id.clone(),
            target_name: plan.target.name.clone(),
            root: plan.request.root.clone(),
            folders: plan.request.folders.clone(),
            games: plan.included().count(),
            games_added: plan.included().filter(|game| game.is_new).count(),
            files_written: new.len(),
            files_updated: updated.len(),
            files_identical: plan.count(State::Identical),
            losses: plan.losses.clone(),
            covers: plan.covers.clone(),
            skipped: games.chain(files).collect(),
            left_out: left_out.into_iter().map(|(media, files)| LeftOut { media, files }).collect(),
            renamed: renamed.collect(),
            failed: Vec::new(),
            notes: plan.notes.clone(),
            checks: plan.checks.clone(),
            notices: plan.notices.clone(),
            steps,
            help,
        }
    }

    /// The report of an export that was stored, also after a restart.
    pub fn open(catalog: &Catalog, operation: i64) -> Result<Option<Report>> {
        let (_, _, report) = catalog.operation(operation)?;
        // While it runs there may be nothing yet.
        Ok(report.and_then(|report| serde_json::from_value(report).ok()))
    }

    /// What the person has to know before anything else.
    pub fn first_line(&self) -> Option<String> {
        self.notices.contains(&Notice::OnlyGames).then(|| Notice::OnlyGames.text())
    }

    /// Text for a bug report, without titles, file names and paths.
    pub fn without_names(&self) -> String {
        let mut lines = vec![
            format!("{} ({})", self.target_name, self.target),
            format!("{} games, {} of them new", self.games, self.games_added),
            format!(
                "Files: {} written, {} updated, {} already there",
                self.files_written, self.files_updated, self.files_identical
            ),
        ];
        lines.extend(self.losses.iter().map(Loss::text));
        lines.extend(
            self.left_out.iter().map(|left| format!("Left out: {} {}", left.files, left.media)),
        );
        for (what, items) in [("Skipped", &self.skipped), ("Failed", &self.failed)] {
            let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
            for item in items {
                *reasons.entry(item.reason.name()).or_default() += 1;
            }
            lines.extend(reasons.iter().map(|(name, count)| format!("{what}: {count} {name}")));
        }
        lines.push(format!("Renamed: {}", self.renamed.len()));
        lines.push(format!("Notes about files: {}", self.notes.len()));
        for warning in &self.checks.warnings {
            // The name of an arcade set is the name of a game.
            let has_name = matches!(warning.cause, Cause::ArcadeSet | Cause::Playlist);
            let text = if has_name { warning.cause.as_str() } else { &warning.text };
            lines.push(format!(
                "Warning ({}): {} games, {text}",
                warning.system,
                warning.games.len()
            ));
        }
        lines.join("\n")
    }
}

/// The target's own steps, then what its emulators need. What is too much goes to the help.
fn steps(plan: &Plan) -> (Vec<String>, Vec<String>) {
    let systems: BTreeSet<&str> = plan.included().map(|game| game.system.as_str()).collect();
    let mut steps = plan.target.steps.clone();
    if plan.files.iter().any(|file| file.what == What::List && plan.is_written(file)) {
        steps.extend(plan.target.list_steps.iter().cloned());
    }
    for step in systems.into_iter().filter_map(players::install_step) {
        if !steps.iter().any(|known| known == step) {
            steps.push(step.to_string());
        }
    }
    let more = steps.split_off(steps.len().min(MOST_STEPS));
    (steps, plan.target.help.iter().cloned().chain(more).collect())
}

#[cfg(test)]
mod tests;
