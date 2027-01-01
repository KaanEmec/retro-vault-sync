//! Whole imports of invented libraries, from detection to the vault.

mod arcade_import;
mod arcade_sets;
mod arcade_versions;
mod import_again;
mod import_choice;
mod import_copy;
mod import_enrich;
mod import_names;
mod import_plan;
mod import_repair;
mod import_safety;
mod leftovers;
mod match_certainty;
mod openemu_lutris;
mod recognise;
mod removed_pictures;
mod skyscraper_cache;

use super::plan::GroupChoice;
use super::*;
use crate::catalog::releases::Release;
use crate::progress::Progress;
use crate::reference::Reference;
use crate::vault::Vault;
use formats::arcade::SetList;
use formats::detect::detect;
use std::path::Path;

fn read_with(chosen: &Path, media: Option<&Path>, arcade: &[SetList]) -> Source {
    let request = Request {
        chosen: chosen.into(),
        found: detect(chosen).remove(0),
        media: media.map(Path::to_path_buf),
    };
    let reference = Reference::none();
    Source::read(request, Lists { reference: &reference, arcade }, &()).unwrap()
}

fn read(chosen: &Path) -> Source {
    read_with(chosen, None, &[])
}

/// Layout A with its second folder of covers.
fn layout_a(root: &Path) -> Source {
    fixtures::layout_a(root);
    read_a(root)
}

fn read_a(root: &Path) -> Source {
    read_with(root, Some(&root.join("Alternates")), &[])
}

fn planned(source: &Source, choices: &Choices, vault: Option<&Vault>) -> ImportPlan {
    let compared = vault.map(|vault| compare(source, vault, &()).unwrap());
    let goal =
        Goal { vault: vault.map(Vault::root), compared: compared.as_ref(), ..Goal::default() };
    plan(source, choices, &goal).unwrap()
}

fn import(vault: &Vault, source: &Source) -> Report {
    start(vault, source, &Choices::default(), &()).unwrap()
}

/// Choices that also bring artwork whose game isn't there.
fn keeping() -> Choices {
    Choices { keep_unmatched: true, ..Choices::default() }
}

/// Imports with them.
fn import_keeping(vault: &Vault, source: &Source) -> Report {
    start(vault, source, &keeping(), &()).unwrap()
}

fn start(
    vault: &Vault,
    source: &Source,
    choices: &Choices,
    progress: &dyn Progress,
) -> crate::Result<Report> {
    let reference = Reference::none();
    run(vault, source, choices, &reference, begin(vault, source, choices)?, progress)
}

/// Choices with the rule "Ask me" for every kind of media and detail of games in the vault.
fn asking() -> Choices {
    Choices {
        overwrite: Overwrite { all: Rule::Ask, ..Overwrite::default() },
        ..Choices::default()
    }
}

/// Imports with the rule "Ask me".
fn import_asking(vault: &Vault, source: &Source) -> Report {
    start(vault, source, &asking(), &()).unwrap()
}

/// Puts a folder that wasn't recognised under a console.
fn as_console(id: &str, system: &str) -> Choices {
    let group = GroupChoice { id: id.into(), system: Some(system.into()), included: true };
    Choices { groups: vec![group], ..Choices::default() }
}

fn releases(vault: &Vault) -> Vec<Release> {
    vault.catalog.releases(&vault.catalog.all_releases().unwrap()).unwrap()
}

fn titles(vault: &Vault) -> Vec<String> {
    let mut titles: Vec<String> = releases(vault).iter().map(|r| r.title().to_string()).collect();
    titles.sort();
    titles
}

/// Cancels at the report with this number, or panics there like a crash.
struct StopAt {
    left: std::sync::atomic::AtomicI64,
    crash: bool,
}

impl StopAt {
    fn new(report: i64, crash: bool) -> StopAt {
        StopAt { left: report.into(), crash }
    }
}

impl Progress for StopAt {
    fn report(&self, _: &str, _: u64, _: u64, _: &str) {
        let left = self.left.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        assert!(!self.crash || left > 0, "crash");
    }
    fn cancelled(&self) -> bool {
        self.left.load(std::sync::atomic::Ordering::Relaxed) <= 0
    }
}
