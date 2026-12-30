//! Exports to a temporary folder that counts as a FAT32 card.

use super::consoles::follow;
use super::journal::begin;
use super::place::Look;
use super::places::{OnDrive, Places};
use super::plan::build;
use super::report::Report;
use super::write::run;
use super::{Answer, Plan, PlannedFile, Request, Scope};
use crate::Result;
use crate::catalog::files::FileKind;
use crate::catalog::releases::{NewRelease, Role};
use crate::drive::{Space, identity};
use crate::progress::Progress;
use crate::testing::{game, part, put};
use crate::vault::Vault;
use formats::rules;
use std::path::Path;

pub const ROOM: u64 = 64 << 30;

pub fn whole(target: &str, root: &Path, systems: &[&str]) -> Request {
    Request {
        target: target.into(),
        root: root.to_path_buf(),
        scope: Scope {
            systems: systems.iter().map(|system| system.to_string()).collect(),
            ..Scope::default()
        },
        ..Request::default()
    }
}

pub fn look(request: &Request, file_system: &str) -> Look {
    let target = rules::get(&request.target).unwrap();
    let mut places = Places::new(request, target).unwrap();
    let (mut notices, mut blockers) = (Vec::new(), Vec::new());
    let on_drive = |folder: &Path| OnDrive {
        identity: identity(folder).unwrap(),
        file_system: file_system.into(),
        space: Space { total: ROOM, free: ROOM, block: 32 << 10 },
    };
    Look {
        target: follow(&mut places, target, &mut notices, &mut blockers),
        drives: places.folders().map(on_drive).collect(),
        places,
        launcher_version: None,
        notices,
        blockers,
    }
}

pub fn planned(vault: &Vault, request: &Request) -> Plan {
    build(vault, request.clone(), look(request, "msdos"), &()).unwrap()
}

/// Says yes to replacing the file that the plan shows for this path.
pub fn replace(vault: &Vault, request: &mut Request, path: &str) {
    let shown = file(&planned(vault, request), path).shown.clone().unwrap();
    request.answers.insert(path.into(), Answer::Replace { shown });
}

/// The same request with a root that the target's devices have, for lists with whole paths, and
/// a command for a target that starts the games itself.
pub fn on_device(vault: &Vault, request: Request) -> Request {
    let roots = [r"D:\Games", "/storage/1A2B-3C4D", "/home/ada"];
    let command = Some("/usr/bin/retroarch -L {core} {file}".to_string());
    let with = |root: &str| Request {
        root_on_device: Some(root.into()),
        launch_command: command.clone(),
        ..request.clone()
    };
    let mut requests = roots.into_iter().map(with);
    requests.find(|request| planned(vault, request).blockers.is_empty()).unwrap_or(request.clone())
}

/// A game of one file, named after its title.
pub fn single(vault: &Vault, system: &str, title: &str, kind: &str) -> i64 {
    vault.catalog.add_release(&one_file(vault, system, title, kind)).unwrap()
}

pub fn one_file(vault: &Vault, system: &str, title: &str, kind: &str) -> NewRelease {
    let name = format!("{title}.{kind}");
    let bytes = format!("{system} {title}");
    let file = put(vault, FileKind::Rom, &format!("roms/{system}/{name}"), bytes.as_bytes());
    NewRelease { parts: vec![part(&name, file, Role::Entry)], ..game(system, title) }
}

pub fn file<'a>(plan: &'a Plan, path: &str) -> &'a PlannedFile {
    let found = plan.files.iter().find(|file| file.path == path);
    found.unwrap_or_else(|| panic!("{path} isn't among {:#?}", paths(plan)))
}

pub fn paths(plan: &Plan) -> Vec<&str> {
    plan.files.iter().map(|file| file.path.as_str()).collect()
}

pub fn write(vault: &Vault, plan: Plan, progress: &dyn Progress) -> Result<(i64, Report)> {
    let operation = begin(vault, &plan)?;
    Ok((operation, run(vault, plan, operation, progress)?))
}

/// The vault as the app finds it when it starts again.
pub fn restarted(vault: Vault) -> Vault {
    let place = vault.root().to_path_buf();
    drop(vault);
    Vault::open(&place).unwrap()
}
