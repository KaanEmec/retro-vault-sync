//! Every command that the window can call. `src/lib/api.ts` lists the same ones, and
//! `src/lib/types.ts` the shapes of their answers.
//!
//! The work is in plain functions that need no window, so that tests can call them. Each runs
//! on a thread of its own, because a slow drive must not hold the window.

use crate::alternatives::{Alternative, ChoiceCounts, ChoiceOption, Chosen, Pick};
use crate::attention::{Answer, Attention, CheckResult};
use crate::computer::{self, AppInfo, NewVersion};
use crate::database::{
    BetterDetails, Database, DatabaseChange, DatabaseFile, DatabaseKnown, DatabaseSource,
    FilledDetails, GameDatabase, WaitingVault,
};
use crate::destinations::{Destination, Drive, ExportTarget, KnownPlace, Remembered};
use crate::details::{DetailChanges, GameDetails};
use crate::error::{Result, refused};
use crate::export::{ExportFolder, ExportPlan, ExportRequest, ExportTotal, PlannedFiles};
use crate::find::{FoundChoice, FoundGame, LookupRequest, LookupSetup, LookupStatus, OnlineSource};
use crate::game_lists::ListOffer;
use crate::import::{ImportChoices, ImportPlan, ScanRequest};
use crate::library::{GamePage, GameQuery, LibrarySummary, RemovalPreview, System, Tag};
use crate::log;
use crate::operations::{DiscardPreview, Operation};
use crate::report::Report;
use crate::review::{ImportCollection, ImportMatch, ImportQuestion};
use crate::state::App;
use crate::system_files::{GameRef, SystemFileDetails, SystemFileRow};
use crate::vault::{VaultInfo, VaultState, VaultStorage};
use engine::catalog::alternatives::Among;
use engine::export::State as PlannedFileState;
use engine::export::place::Part;
use engine::import::ImportUndo;
use engine::import::enrich::Kind;
use engine::import::plan::GroupChoice;
use engine::locate::{Match, Wanted};
use formats::model::{Field, MediaType};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::State;

/// Writes for each function `module::name(app, arguments…)` the command of the same name.
macro_rules! commands {
    ($($module:ident { $($name:ident($($arg:ident: $type:ty),*) -> $answer:ty;)+ })+) => {
        $($(
            #[tauri::command]
            async fn $name(app: State<'_, Arc<App>>, $($arg: $type),*) -> Result<$answer> {
                run(app.inner(), stringify!($name), move |app| {
                    crate::$module::$name(app, $($arg),*)
                })
                .await
            }
        )+)+

        pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
            // The system's own dialogs need the window itself.
            tauri::generate_handler![
                computer::pick_folder,
                computer::pick_file,
                computer::pick_save_file,
                $($($name),+),+
            ]
        }

        #[cfg(test)]
        const NAMES: &[&str] =
            &["pick_folder", "pick_file", "pick_save_file", $($(stringify!($name)),+),+];
    };
}

async fn run<T: Send + 'static>(
    app: &Arc<App>,
    name: &'static str,
    work: impl FnOnce(&Arc<App>) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let result = work(&app);
        if let Err(error) = &result
            && !matches!(error.kind, "refused" | "other_card" | "cancelled")
        {
            log::failure(&app, name, error);
        }
        result
    });
    done.await.unwrap_or_else(|_| Err(refused("Something went wrong inside the app.")))
}

commands! {
    arcade {
        choose_arcade_list(path: Option<PathBuf>) -> ();
    }
    computer {
        app_info() -> AppInfo;
        check_new_version() -> NewVersion;
        show_new_version() -> ();
        show_file(file_id: i64) -> ();
        show_folder(path: PathBuf) -> ();
        open_file(file_id: i64) -> ();
    }
    log {
        show_logs() -> ();
    }
    vault {
        open_last_vault() -> VaultState;
        open_vault(path: PathBuf) -> VaultState;
        create_vault(path: PathBuf) -> VaultState;
        locate_moved_vault(path: PathBuf) -> VaultState;
        recent_vaults() -> Vec<VaultInfo>;
        restore_backup(vault_path: PathBuf, backup_id: String) -> VaultState;
        vault_storage() -> VaultStorage;
        rebuild_search() -> ();
        export_json(path: PathBuf) -> ();
    }
    library {
        library_summary() -> LibrarySummary;
        all_systems() -> Vec<System>;
        list_games(query: GameQuery, offset: u64, limit: u64) -> GamePage;
        game_ids(query: GameQuery) -> Vec<i64>;
        set_favorite(game_ids: Vec<i64>, favorite: bool) -> ();
        tags_of(game_ids: Vec<i64>) -> Vec<Tag>;
        change_tags(game_ids: Vec<i64>, add: Vec<String>, remove: Vec<String>) -> ();
        rename_tag(tag_id: i64, name: String) -> ();
        delete_tag(tag_id: i64) -> ();
        change_system(game_ids: Vec<i64>, system: String) -> ();
        undo_change() -> ();
        undo_changes_back(change_id: i64) -> ();
        removal_preview(game_ids: Vec<i64>) -> RemovalPreview;
        remove_games(game_ids: Vec<i64>) -> ();
    }
    game_lists {
        new_game_list(name: String, rule: Option<GameQuery>, game_ids: Vec<i64>) -> i64;
        rename_game_list(list_id: i64, name: String) -> ();
        delete_game_list(list_id: i64) -> ();
        add_to_game_list(list_id: i64, game_ids: Vec<i64>) -> ();
        move_in_game_list(list_id: i64, game_id: i64, to: u64) -> ();
        remove_from_game_list(list_id: i64, game_ids: Vec<i64>) -> ();
        game_list_games(list_id: i64, offset: u64, limit: u64) -> GamePage;
        list_offers() -> Vec<ListOffer>;
        accept_list_offer(source_id: i64, name: String, list_name: String) -> i64;
        decline_list_offer(source_id: i64, name: String) -> ();
    }
    details {
        game_details(game_id: i64) -> GameDetails;
        save_details(game_id: i64, changes: DetailChanges) -> GameDetails;
        set_main_media(media_id: i64, kind: MediaType) -> GameDetails;
        add_media(game_id: i64, kind: MediaType, path: PathBuf) -> GameDetails;
    }
    alternatives {
        alternatives(game_id: i64, kind: Kind) -> Vec<Alternative>;
        value_counts(game_id: i64) -> BTreeMap<Field, usize>;
        choose_alternative(game_id: i64, kind: Kind, pick: Pick) -> Chosen;
        remove_alternative(game_id: i64, kind: Kind, pick: Pick) -> Chosen;
        undo_alternative(change: i64) -> ();
        choice_options(game_ids: Vec<i64>, kind: Kind) -> Vec<ChoiceOption>;
        preview_choice(game_ids: Vec<i64>, kind: Kind, among: Among) -> ChoiceCounts;
        apply_choice(game_ids: Vec<i64>, kind: Kind, among: Among) -> ();
    }
    system_files {
        system_files(export_target: Option<String>) -> Vec<SystemFileRow>;
        system_file_details(id: String, export_target: Option<String>) -> SystemFileDetails;
        system_file_games(id: String, export_target: Option<String>) -> Vec<GameRef>;
        check_file(target: Wanted, path: PathBuf, export_target: Option<String>) -> Match;
        find_missing_files(folder: PathBuf, export_target: Option<String>) -> Vec<Match>;
        accept_files(matches: Vec<Match>, export_target: Option<String>) -> ();
    }
    import {
        scan_source(request: ScanRequest) -> ImportPlan;
        cancel_task(task: String) -> ();
        plan_import(scan_id: String, choices: ImportChoices) -> ImportPlan;
        start_import(scan_id: String, choices: ImportChoices) -> Operation;
        skyscraper_cache() -> Option<PathBuf>;
    }
    review {
        import_games(scan_id: String, groups: Vec<GroupChoice>) -> ImportCollection;
        import_matches(scan_id: String, groups: Vec<GroupChoice>) -> Vec<ImportMatch>;
        import_questions(scan_id: String, choices: ImportChoices) -> Vec<ImportQuestion>;
        undo_import_preview(operation_id: i64) -> ImportUndo;
        undo_import(preview: ImportUndo) -> ();
    }
    destinations {
        drives() -> Vec<Drive>;
        inspect_destination(path: PathBuf) -> Destination;
        export_targets() -> Vec<ExportTarget>;
        remembered_destinations() -> Vec<Remembered>;
        remember_destination(operation_id: i64, name: String) -> i64;
        recognise_destination(path: PathBuf) -> KnownPlace;
        move_destination_here(destination_id: i64, path: PathBuf) -> Vec<PathBuf>;
        move_destination_to_export(destination_id: i64, operation_id: i64) -> ();
        destinations_waiting() -> usize;
        forget_destination(destination_id: i64) -> ();
        add_destination_app(destination_id: i64, operation_id: i64) -> ();
    }
    export {
        export_folders(target_id: String, path: PathBuf, chosen: Option<BTreeMap<Part, PathBuf>>)
            -> Vec<ExportFolder>;
        export_total(request: ExportRequest) -> ExportTotal;
        plan_export(request: ExportRequest) -> ExportPlan;
        plan_update(destination_id: i64) -> ExportPlan;
        planned_files(plan_id: String, state: PlannedFileState, offset: usize, limit: usize)
            -> PlannedFiles;
        warning_games(plan_id: String, warning_id: String) -> Vec<i64>;
        start_export(plan_id: String) -> Operation;
    }
    operations {
        operations() -> Vec<Operation>;
        stop_operation(operation_id: i64) -> ();
        continue_operation(operation_id: i64) -> Operation;
        discard_preview(operation_id: i64) -> DiscardPreview;
        discard_operation(operation_id: i64) -> ();
    }
    saves {
        undo_save_backup(backup_id: i64) -> ();
        remove_save_copy(copy_id: i64) -> ();
        set_save_states(destination_id: i64, states: bool) -> ();
    }
    report {
        report(operation_id: i64) -> Report;
        save_report(operation_id: i64, path: PathBuf, anonymous: bool) -> ();
    }
    attention {
        attention(include_ignored: bool) -> Attention;
        answer_problems(problem_ids: Vec<String>, answer: Answer) -> ();
        settle_questions() -> usize;
        answer_questions(question_ids: Vec<i64>, answer: Answer, game_id: Option<i64>) -> ();
        artwork_preview(question_ids: Vec<i64>) -> RemovalPreview;
        delete_artwork(question_ids: Vec<i64>) -> ();
        undo_answers() -> ();
        check_files(quick: bool) -> CheckResult;
    }
    find {
        lookup_setup(game_ids: Vec<i64>) -> LookupSetup;
        online_sources() -> Vec<OnlineSource>;
        answer_online_source(site: String, allow: bool) -> ();
        start_lookup(request: LookupRequest) -> LookupStatus;
        lookup_status() -> Option<LookupStatus>;
        stop_lookup() -> ();
        continue_lookup() -> LookupStatus;
        lookup_results() -> Vec<FoundGame>;
        choose_found(game_id: i64, choice: FoundChoice) -> ();
        undo_lookup() -> ();
    }
    database {
        game_database() -> GameDatabase;
        download_game_database() -> ();
        use_game_database_file(path: PathBuf) -> ();
        databases() -> Vec<Database>;
        check_databases() -> Vec<Database>;
        set_database_order(ids: Vec<String>) -> ();
        remove_database(id: String) -> ();
        database_changes() -> Vec<DatabaseChange>;
        databases_waiting() -> Vec<WaitingVault>;
        stop_waiting_for(id: String) -> ();
        read_database_file(path: PathBuf) -> DatabaseFile;
        add_database_file(systems: BTreeMap<String, Option<String>>, replaces: Option<String>)
            -> String;
        database_known(id: String) -> DatabaseKnown;
        forget_database_file() -> ();
        fill_details() -> FilledDetails;
        undo_fill(change: i64) -> ();
        find_better_details() -> BetterDetails;
        database_sources() -> Vec<DatabaseSource>;
        download_database(source: String) -> DatabaseFile;
        open_database_page(source: String) -> ();
        credits() -> Value;
    }
}

#[cfg(test)]
mod tests {
    use super::NAMES;
    use std::collections::BTreeSet;

    /// The names that `api.ts` calls are taken from its `invoke('…')`.
    #[test]
    fn the_window_and_rust_know_the_same_commands() {
        let api = include_str!("../../src/lib/api.ts");
        let called: BTreeSet<&str> =
            api.split("invoke('").skip(1).filter_map(|rest| rest.split('\'').next()).collect();
        assert_eq!(called, NAMES.iter().copied().collect());
    }

    #[test]
    fn every_method_of_the_border_has_its_command() {
        let api = include_str!("../../src/lib/api.ts");
        let interface = api.split("export interface Api {").nth(1).unwrap();
        let interface = interface.split("\n}\n").next().unwrap();
        // These listen to events, such as `onLookup`, or build an address.
        let is_event = |name: &str| {
            name.strip_prefix("on").is_some_and(|rest| rest.starts_with(char::is_uppercase))
        };
        let is_command = |name: &&str| !is_event(name) && !name.ends_with("ictureUrl");
        let methods = interface.lines().filter_map(|line| {
            let name = line.strip_prefix("  ")?.split_once('(')?.0;
            name.chars().all(char::is_alphanumeric).then_some(name)
        });
        let mut snake = BTreeSet::new();
        for method in methods.filter(is_command) {
            let parts = method.chars().map(|c| match c.is_uppercase() {
                true => format!("_{}", c.to_lowercase()),
                false => c.to_string(),
            });
            snake.insert(parts.collect::<String>());
        }
        assert_eq!(snake, NAMES.iter().map(|name| name.to_string()).collect());
    }
}
