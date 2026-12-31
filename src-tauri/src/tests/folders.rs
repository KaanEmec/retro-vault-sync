//! Exports with a folder of their own for the pictures and the game lists.

use super::*;
use crate::destinations::inspect_destination;
use crate::export::{
    Blocker, ConflictAnswer, ExportFolder, ExportRequest, export_folders, plan_export,
    planned_files, start_export,
};
use crate::operations::{continue_operation, discard_preview, stop_operation};
use crate::report::report;
use crate::tests::copying::everything;
use engine::catalog::operations::StopReason;
use engine::export::place::Part;
use engine::export::{Answer, State};
use std::collections::BTreeMap;

const COVER: &str = "ES-DE/downloaded_media/gba/covers/Orbit (USA).png";

fn split(desk: &Desk) -> ExportRequest {
    for folder in ["card", "pictures", "lists"] {
        std::fs::create_dir_all(desk.path(folder)).unwrap();
    }
    let mut request = everything(desk, "es-de-linux", "card");
    request.folders =
        [(Part::Pictures, desk.path("pictures")), (Part::Lists, desk.path("lists"))].into();
    let warnings = plan_export(&desk.app, request.clone()).unwrap().warnings;
    request.accepted_risks = warnings.into_iter().map(|warning| warning.id).collect();
    request
}

fn folders(desk: &Desk, target: &str, chosen: &[(Part, &str)]) -> Vec<ExportFolder> {
    let chosen = chosen.iter().map(|(part, folder)| (*part, desk.path(folder))).collect();
    export_folders(&desk.app, target.into(), desk.path("card"), Some(chosen)).unwrap()
}

#[test]
fn a_launcher_says_which_folders_can_lie_apart_and_what_is_wrong_with_one() {
    let desk = Desk::with_games();
    split(&desk);
    std::fs::create_dir_all(desk.path("home/ES-DE/downloaded_media")).unwrap();
    assert!(folders(&desk, "onion", &[]).is_empty());
    let usual = folders(&desk, "es-de-linux", &[]);
    assert!(usual.iter().all(|one| !one.is_apart && one.problem.is_none()), "{usual:?}");

    let chosen = [(Part::Pictures, "home"), (Part::Lists, "source/ES-DE")];
    let found = folders(&desk, "es-de-linux", &chosen);
    let [_, pictures, lists] = &found[..] else { panic!("{found:?}") };
    assert_eq!(pictures.path, Some(desk.path("home/ES-DE/downloaded_media")));
    assert!(pictures.is_apart && pictures.problem.is_none() && pictures.free_bytes.is_some());
    assert_eq!(lists.problem, Some("in_source"));
    let away = &folders(&desk, "es-de-linux", &[(Part::Lists, "away")])[2];
    assert_eq!((away.problem, away.free_bytes), (Some("offline"), None));

    let unknown = export_folders(&desk.app, "nothing".into(), desk.path("card"), None);
    assert_eq!(unknown.unwrap_err().kind, "invalid");
}

#[test]
fn an_export_into_three_folders_names_the_real_ones() {
    let desk = Desk::with_games();
    let mut request = split(&desk);
    let real = desk.path("pictures/gba/covers/Orbit (USA).png");
    fixtures::write(&desk.path("pictures"), "gba/covers/Orbit (USA).png", b"theirs");
    let plan = plan_export(&desk.app, request.clone()).unwrap();
    assert!(matches!(plan.blockers[..], [Blocker::Conflicts { files: 1 }]), "{:?}", plan.blockers);
    let conflict = &plan.conflicts[0];
    assert_eq!((conflict.path.as_str(), Path::new(&conflict.place)), (COVER, &*real));

    request.answers = vec![ConflictAnswer { path: COVER.into(), answer: Answer::Keep }];
    let plan = plan_export(&desk.app, request).unwrap();
    let new = planned_files(&desk.app, plan.id.clone(), State::New, 0, 99).unwrap().rows;
    let list = desk.path("lists/gba/gamelist.xml");
    assert!(new.iter().any(|file| Path::new(&file.path) == list));
    assert!(new.iter().any(|file| file.path == "ROMs/gba/Orbit (USA).gba"));
    let id = start_export(&desk.app, plan.id).unwrap().id;
    is_done(&desk.finished(id));
    assert!(list.is_file() && desk.path("card/ROMs/gba/Orbit (USA).gba").is_file());
    assert_eq!(std::fs::read(&real).unwrap(), b"theirs");

    let done = report(&desk.app, id).unwrap();
    let folders: BTreeMap<_, _> =
        [(Part::Pictures, desk.path("pictures")), (Part::Lists, desk.path("lists"))].into();
    assert_eq!(done.folders, folders);
    assert_eq!(done.request.unwrap().folders, folders, "for the same export again");
    crate::report::save_report(&desk.app, id, desk.path("report.txt"), false).unwrap();
    let text = std::fs::read_to_string(desk.path("report.txt")).unwrap();
    let line = format!("Folder of the game lists: {}", desk.path("lists").display());
    assert!(text.contains(&line), "{text}");
}

#[test]
fn a_stopped_export_names_the_folder_that_is_away() {
    let desk = Desk::new();
    copying::many_games(&desk.path("source"));
    desk.import("source", Some("vault"));
    let plan = plan_export(&desk.app, split(&desk)).unwrap();
    let id = start_export(&desk.app, plan.id).unwrap().id;
    stop_operation(&desk.app, id).unwrap();
    assert_eq!(desk.finished(id).state, OperationState::Interrupted);
    std::fs::rename(desk.path("lists"), desk.path("gone")).unwrap();

    let preview = discard_preview(&desk.app, id).unwrap();
    assert!(preview.offline && preview.places.contains(&desk.path("lists")), "{preview:?}");
    continue_operation(&desk.app, id).unwrap();
    let stopped = desk.finished(id).stopped.unwrap();
    assert_eq!(stopped.reason, StopReason::DriveGone);
    assert_eq!(Path::new(&stopped.detail), desk.path("lists"));

    std::fs::rename(desk.path("gone"), desk.path("lists")).unwrap();
    continue_operation(&desk.app, id).unwrap();
    is_done(&desk.finished(id));
}

#[test]
fn a_coinops_pack_is_named_as_ready_made_before_a_format_is_chosen() {
    let desk = Desk::with_games();
    let pack = desk.path("My CoinOPS");
    let files: [(&str, &[u8]); 3] =
        [("settings.conf", b""), ("collections/Main/menu.txt", b""), ("layouts/a/b.xml", b"")];
    fixtures::tree(&pack, &files);
    let found = inspect_destination(&desk.app, pack).unwrap();
    assert_eq!((found.problem, found.detected.is_none()), (Some("ready_made"), true));
}
