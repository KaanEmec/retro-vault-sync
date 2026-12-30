//! The whole way of a library, with the JSON that the window sends and gets.

use super::*;
use crate::{details, export, import, library, operations, report, vault};
use fixtures::Snapshot;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{from_value, json};

fn sent<T: DeserializeOwned>(value: Value) -> T {
    from_value(value).unwrap()
}

fn got<T: Serialize>(answer: crate::error::Result<T>) -> Value {
    serde_json::to_value(answer.unwrap()).unwrap()
}

#[test]
fn a_library_is_imported_edited_and_exported() {
    let desk = Desk::new();
    let app = &desk.app;
    let (source, card) = (desk.path("source"), desk.path("card"));
    layout_a(&source);
    std::fs::create_dir(&card).unwrap();
    let before = Snapshot::take(&source);

    assert_eq!(got(vault::open_last_vault(app)), json!({ "state": "none" }));
    assert_eq!(got(vault::create_vault(app, desk.path("vault")))["state"], "open");
    let request = json!({ "path": source, "mediaPath": null });
    let plan = got(import::scan_source(app, sent(request)));
    assert_eq!((&plan["newGames"], &plan["source"]["product"]), (&json!(1), &json!("es-de")));
    assert_eq!(plan["blockers"], json!([]));
    let scan: String = sent(plan["scanId"].clone());
    let started = got(import::start_import(app, scan, sent(plan["choices"].clone())));
    let import = started["id"].as_i64().unwrap();
    is_done(&desk.finished(import));

    let query = json!({
        "text": "voyage", "system": "psx", "tag": null, "favorites": true, "region": null,
        "status": "verified", "missingMedia": null, "edited": false, "importId": import,
        "sort": "title", "descending": false,
    });
    let page = got(library::list_games(app, sent(query), 0, 50));
    assert_eq!((&page["total"], &page["rows"][0]["title"]), (&json!(1), &json!("Voyage & Tide")));
    assert_eq!(page["rows"][0]["media"], json!(["cover"]));

    let game = page["rows"][0]["id"].as_i64().unwrap();
    let changes = json!({ "set": { "title": "Voyage, my way", "rating": null }, "revert": [] });
    let edited = got(details::save_details(app, game, sent(changes)));
    assert_eq!((&edited["title"], &edited["edited"]), (&json!("Voyage, my way"), &json!(true)));
    let rating = json!({
        "field": "rating", "value": null, "original": "0.8", "edited": true,
        "source": "source · ES-DE",
    });
    assert!(edited["fields"].as_array().unwrap().contains(&rating), "{}", edited["fields"]);
    let extra =
        json!({ "name": "x-fixture", "value": "keep this field", "source": "source · ES-DE" });
    assert!(edited["otherFields"].as_array().unwrap().contains(&extra), "{edited}");

    let mut request = json!({
        "path": card, "targetId": "es-de-linux", "answers": [], "acceptedRisks": [],
        "scope": { "systems": ["psx"], "added": [], "removed": [] }, "media": ["cover"],
    });
    let plan = got(export::plan_export(app, sent(request.clone())));
    assert_eq!(plan["outcome"], "blocked");
    let risk = &plan["blockers"][0];
    assert_eq!((&risk["cause"], &risk["id"]), (&json!("risk"), &plan["warnings"][0]["id"]));
    request["acceptedRisks"] = json!([risk["id"]]);
    let plan = got(export::plan_export(app, sent(request)));
    assert_eq!((&plan["blockers"], &plan["newGames"]), (&json!([]), &json!(1)));
    let started = got(export::start_export(app, sent(plan["id"].clone())));
    let id = started["id"].as_i64().unwrap();
    is_done(&desk.finished(id));

    let list = std::fs::read_to_string(card.join("ES-DE/gamelists/psx/gamelist.xml")).unwrap();
    assert!(list.contains("Voyage, my way"), "{list}");
    let launched = list.split("<path>").nth(1).unwrap().split("</path>").next().unwrap();
    assert!(card.join("ROMs/psx").join(launched).exists(), "{launched}");
    let report = got(report::report(app, id));
    assert_eq!((&report["gamesAdded"], &report["root"]), (&json!(1), &json!(card)));
    assert_eq!(report["failed"], json!([]));
    assert_eq!(report["filesWritten"], plan["files"]["new"]);
    let all = got(operations::operations(app));
    let kinds: Vec<&Value> = all.as_array().unwrap().iter().map(|one| &one["kind"]).collect();
    assert_eq!(kinds, ["export", "import"]);
    assert!(before.diff(&Snapshot::take(&source)).is_empty());
}
