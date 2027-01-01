//! Turns what the window asks for into the engine's request and back.

use super::ExportRequest;
use crate::arcade::{self, ArcadeList};
use crate::error::Result;
use crate::state::App;
use engine::Error;
use engine::export::Request;
use engine::export::apps::{self, Together};
use engine::export::plan::plan;
use engine::progress::Progress;
use engine::vault::Vault;
use formats::arcade::has_sets;
use formats::model::MediaType;
use std::path::{Path, PathBuf};

/// Plans the apps of the requests together. A list of arcade sets only helps with warnings, so an
/// export goes on without one that can't be read any more.
pub fn make_plans(
    app: &App,
    vault: &Vault,
    requests: &[ExportRequest],
    progress: &dyn Progress,
) -> Result<(Together, ArcadeList)> {
    let has_arcade = vault.catalog.totals()?.iter().any(|total| has_sets(&total.system));
    let path = if has_arcade { arcade::chosen(app)? } else { None };
    let list = ArcadeList { readable: path.is_some(), path: path.clone() };
    let make = |list: Option<PathBuf>| {
        let requests: Vec<Request> =
            requests.iter().map(|request| engine_request(request, list.clone())).collect();
        match <[Request; 1]>::try_from(requests) {
            Ok([request]) => plan(vault, request, progress).map(Together::from),
            Err(requests) => apps::plan(vault, requests, progress),
        }
    };
    match make(path.clone()) {
        Err(error) if path.is_some_and(|path| is_about(&error, &path)) => {
            Ok((make(None)?, ArcadeList { readable: false, ..list }))
        }
        plans => Ok((plans?, list)),
    }
}

fn is_about(error: &Error, list: &Path) -> bool {
    match error {
        Error::Io { path, .. } => path == list,
        Error::Invalid(text) => text.starts_with(&*list.to_string_lossy()),
        _ => false,
    }
}

pub fn engine_request(request: &ExportRequest, arcade_list: Option<PathBuf>) -> Request {
    let is_left_out = |kind: &MediaType| !request.media.contains(kind);
    Request {
        target: request.target_id.clone(),
        root: request.path.clone(),
        folders: request.folders.clone(),
        root_on_device: request.device_root.clone(),
        launch_command: request.launch_command.clone(),
        scope: request.scope.clone(),
        without: MediaType::ALL.iter().copied().filter(is_left_out).collect(),
        database_names: request.database_names,
        answers: request.answers.iter().map(|a| (a.path.clone(), a.answer.clone())).collect(),
        arcade_list,
        update: request.update.clone(),
        game_lists: request.game_lists.clone(),
        switch_on_lists: request.switch_on_lists,
        // Only a remembered destination has them, and the window has none yet.
        emulators: Default::default(),
    }
}

/// What the person chose for an earlier export. Conflicts, risks and switching lists on are asked
/// about again, because the destination has changed since.
pub fn choices(request: Request) -> ExportRequest {
    let is_included = |kind: &MediaType| !request.without.contains(kind);
    ExportRequest {
        media: MediaType::ALL.iter().copied().filter(is_included).collect(),
        path: request.root,
        folders: request.folders,
        target_id: request.target,
        device_root: request.root_on_device,
        launch_command: request.launch_command,
        scope: request.scope,
        database_names: request.database_names,
        answers: Vec::new(),
        accepted_risks: Vec::new(),
        // Doing it again is a one-time export, and a yes to remove games counts once.
        update: None,
        game_lists: request.game_lists,
        // It changes the launcher's settings, so it is asked again.
        switch_on_lists: false,
        apps: Vec::new(),
    }
}
