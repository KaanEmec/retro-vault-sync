use super::*;
use crate::catalog::files::HashState;
use crate::catalog::releases::{NewPart, NewRelease, Role};
use crate::catalog::system::{SystemGroup, SystemUse};
use crate::testing::{details, game, part, put, vault, voyage};
use fixtures::{Snapshot, disc, write, zip};
use formats::model::Field;
use formats::rules;
use std::fs;

const EU_BIOS: &str = "32736f17079d0b2b7024407c39bd3050";

fn es_de() -> Option<&'static Target> {
    rules::get("es-de-linux")
}

/// Deletes a file of the vault, as a person would, and lets the check notice it.
fn lose(vault: &Vault, path: &str) -> i64 {
    fs::remove_file(vault.resolve(path).unwrap()).unwrap();
    let file = vault.catalog.file_at(path).unwrap().unwrap().id;
    vault.catalog.set_status(&[file], Status::Missing).unwrap();
    file
}

fn system_file(id: &str) -> Wanted {
    Wanted::SystemFile { id: id.into() }
}

#[test]
fn a_renamed_bios_with_the_right_content_is_accepted_and_another_one_refused() {
    let (dir, vault) = vault();
    for title in ["Voyage", "Harbour"] {
        vault.catalog.add_release(&game("psx", title)).unwrap();
    }
    let file = put(&vault, FileKind::Bios, "bios/psx/boot.bin", b"invented bios");
    let use_ = SystemUse {
        system: "psx".into(),
        emulator: String::new(),
        group: SystemGroup::Bios,
        name: "boot.bin".into(),
    };
    vault.catalog.add_system_use(file, &use_).unwrap();
    lose(&vault, "bios/psx/boot.bin");
    write(dir.path(), "found/renamed.dat", b"invented bios");
    write(dir.path(), "found/boot.bin", b"something else");
    let wanted = system_file(&vault.catalog.problems().unwrap()[0].id);
    let look = |name: &str| {
        check(&vault, es_de(), &wanted, &dir.path().join("found").join(name), &()).unwrap()
    };

    let wrong = look("boot.bin");
    assert_eq!(wrong.certainty, Certainty::Different);
    assert!(wrong.reason.contains("content"));
    let before = Snapshot::take(&vault.root().join("bios"));
    assert!(matches!(accept(&vault, es_de(), &[wrong], &()), Err(Error::Refused(_))));
    assert!(before.diff(&Snapshot::take(&vault.root().join("bios"))).is_empty());
    assert_eq!(vault.catalog.problems().unwrap().len(), 1);

    let right = look("renamed.dat");
    assert_eq!((right.certainty, right.games), (Certainty::Exact, 2));
    accept(&vault, es_de(), &[right], &()).unwrap();
    assert_eq!(vault.catalog.problems().unwrap(), []);
    assert_eq!(fs::read(vault.root().join("bios/psx/boot.bin")).unwrap(), b"invented bios");
}

#[test]
fn a_repacked_arcade_bios_is_known_by_the_chosen_list() {
    let (dir, vault) = vault();
    vault.catalog.add_release(&game("neogeo", "Orbit Kite")).unwrap();
    let boot = b"invented boot rom";
    write(dir.path(), "found/neogeo.zip", &zip(&[("boot.bin", boot)]));
    let dat = format!(
        r#"<datafile><game name="neogeo" isbios="yes"><description>Orbit BIOS</description>
        <rom name="boot.bin" size="{}" crc="{:08x}"/></game></datafile>"#,
        boot.len(),
        crc32fast::hash(boot)
    );
    write(dir.path(), "sets.dat", dat.as_bytes());
    let bios = || {
        let rows = system_files::rows(&vault, es_de()).unwrap();
        rows.into_iter().find(|row| row.name.ends_with("neogeo.zip")).unwrap()
    };
    let wanted = system_file(&bios().id);
    let look =
        || check(&vault, es_de(), &wanted, &dir.path().join("found/neogeo.zip"), &()).unwrap();
    assert_eq!(look().certainty, Certainty::Likely);
    vault.catalog.set_arcade_list(Some(&dir.path().join("sets.dat"))).unwrap();
    assert_eq!(look().certainty, Certainty::Exact);

    accept(&vault, es_de(), &[look()], &()).unwrap();
    assert_eq!(bios().condition, system_files::Condition::Verified);
    fs::remove_file(dir.path().join("sets.dat")).unwrap();
    assert_eq!(bios().condition, system_files::Condition::Unknown, "nothing knows it any more");
}

#[test]
fn one_bios_that_14_games_need_clears_one_problem_and_all_warnings() {
    let (dir, vault) = vault();
    for i in 0..14 {
        let values = [(Field::Title, format!("Voyage {i}")), (Field::Region, "Europe".into())];
        let values = values.each_ref().map(|(field, text)| (*field, text.as_str()));
        let new = NewRelease { details: details(None, &values), ..game("psx", "") };
        vault.catalog.add_release(&new).unwrap();
    }
    let problems = || system_files::problems(&vault, es_de().unwrap()).unwrap();
    assert_eq!((problems().len(), problems()[0].releases.len()), (1, 14));

    write(dir.path(), "other name.bin", b"invented");
    let path = dir.path().join("other name.bin");
    let mut candidate = Candidate::read(&path, scan::single(&path).unwrap(), &()).unwrap();
    // The digest of the real file, which these bytes don't have.
    for hash in candidate.hashes.iter_mut().filter(|hash| hash.algo == "md5") {
        assert_eq!(hash.state, HashState::Done);
        hash.value = Some(EU_BIOS.into());
    }
    let missing = missing(&vault, es_de(), &system_file(&problems()[0].id)).unwrap();
    let found = missing.compare(&candidate).unwrap();
    assert_eq!((found.certainty, found.games), (Certainty::Exact, 14));
    missing.fill(&vault, candidate, &()).unwrap();
    assert_eq!(problems(), []);
    let rows = system_files::rows(&vault, es_de()).unwrap();
    let row = rows.iter().find(|row| row.name == "scph5502.bin").unwrap();
    assert_eq!((row.condition, row.games), (system_files::Condition::Verified, 14));
    assert!(vault.root().join("bios/psx/scph5502.bin").is_file());
}

/// A game whose second disc nobody found.
fn incomplete(vault: &Vault) -> Wanted {
    let disc = |number: u32, file| NewPart {
        disc: Some(number),
        file,
        ..part(&format!("Voyage (Disc {number}).iso"), 0, Role::Disc)
    };
    let path = "roms/psx/Voyage/Voyage (Disc 1).iso";
    let first = put(vault, FileKind::Rom, path, &disc::ps1(1, "ABCD-12345"));
    let parts = vec![disc(1, Some(first)), disc(2, None)];
    let new = NewRelease { parts, ..game("psx", "Voyage") };
    let game_id = vault.catalog.add_release(&new).unwrap();
    Wanted::GameFile { game_id, name: "Voyage (Disc 2).iso".into() }
}

#[test]
fn a_missing_disc_completes_its_game() {
    let (dir, vault) = vault();
    let wanted = incomplete(&vault);
    write(dir.path(), "second.iso", &disc::ps1(2, "ABCD-54321"));
    let found = check(&vault, es_de(), &wanted, &dir.path().join("second.iso"), &()).unwrap();
    assert_eq!((found.certainty, found.games), (Certainty::Likely, 1));
    assert_eq!(vault.catalog.file_count().unwrap(), 1, "nothing is copied before a yes");
    accept(&vault, es_de(), &[found], &()).unwrap();
    assert_eq!(vault.catalog.problems().unwrap(), []);
    assert!(vault.root().join("roms/psx/Voyage/Voyage (Disc 2).iso").is_file());
}

#[test]
fn a_disc_that_cannot_be_the_missing_one_is_refused_with_the_reason() {
    let (dir, vault) = vault();
    let wanted = incomplete(&vault);
    write(dir.path(), "same.iso", &disc::ps1(1, "ABCD-12345"));
    write(dir.path(), "empty.iso", b"");
    write(dir.path(), "second.chd", b"another type");
    write(dir.path(), "n64.iso", &fixtures::rom::n64(1, fixtures::rom::N64Order::Big));
    for (name, reason) in [
        ("same.iso", "Voyage (Disc 1).iso"),
        ("empty.iso", "empty"),
        ("second.chd", "type"),
        ("n64.iso", "Nintendo 64"),
    ] {
        let found = check(&vault, es_de(), &wanted, &dir.path().join(name), &()).unwrap();
        assert_eq!(found.certainty, Certainty::Different, "{name}");
        assert!(found.reason.contains(reason), "{}", found.reason);
    }
}

#[test]
fn a_folder_is_searched_for_everything_that_is_missing() {
    let (dir, vault) = vault();
    let id = voyage(&vault);
    let wanted = incomplete(&vault);
    lose(&vault, "roms/psx/Voyage/D2/Night.bin");
    lose(&vault, "media/psx/covers/Voyage.png");
    write(dir.path(), "old/a/disc two.bin", b"D2/Night.bin");
    write(dir.path(), "old/b/front.png", b"Voyage.png");
    write(dir.path(), "old/voyage (disc 2).iso", &disc::ps1(2, "ABCD-54321"));
    write(dir.path(), "old/other.bin", b"not needed");
    let found = look_through(&vault, es_de(), &dir.path().join("old"), &()).unwrap();
    let summary: Vec<_> = found.iter().map(|m| (m.expected.as_str(), m.certainty)).collect();
    assert_eq!(
        summary,
        [
            ("media/psx/covers/Voyage.png", Certainty::Exact),
            ("roms/psx/Voyage/D2/Night.bin", Certainty::Exact),
            ("Voyage (Disc 2).iso", Certainty::Likely),
        ]
    );
    assert_eq!(found[2].wanted, wanted);
    accept(&vault, es_de(), &found, &()).unwrap();
    assert_eq!(vault.catalog.problems().unwrap(), []);
    let release = vault.catalog.releases(&[id]).unwrap().remove(0);
    assert_eq!(
        fs::read(vault.resolve(&release.media[0].file.path).unwrap()).unwrap(),
        b"Voyage.png"
    );
}

#[test]
fn one_wrong_file_stops_all_of_them() {
    let (dir, vault) = vault();
    let wanted = incomplete(&vault);
    let id = voyage(&vault);
    lose(&vault, "roms/psx/Voyage/D2/Night.bin");
    write(dir.path(), "night.bin", b"D2/Night.bin");
    write(dir.path(), "second.iso", &disc::ps1(2, "ABCD-54321"));
    let night = Wanted::GameFile { game_id: id, name: "D2/Night.bin".into() };
    let look = |wanted: &Wanted, name: &str| {
        check(&vault, es_de(), wanted, &dir.path().join(name), &()).unwrap()
    };
    let matches = [look(&wanted, "second.iso"), look(&night, "night.bin")];
    // The file changes between the answer and the yes.
    write(dir.path(), "night.bin", b"D2/Night.bix");
    assert!(accept(&vault, es_de(), &matches, &()).is_err());
    assert_eq!(vault.catalog.problems().unwrap().len(), 2);
}

#[test]
fn a_changed_file_can_get_its_old_content_back() {
    let (dir, vault) = vault();
    let file = put(&vault, FileKind::Rom, "roms/nes/Orbit.nes", b"original");
    let parts = vec![part("Orbit.nes", file, Role::Entry)];
    let game_id = vault.catalog.add_release(&NewRelease { parts, ..game("nes", "Orbit") }).unwrap();
    write(vault.root(), "roms/nes/Orbit.nes", b"damaged");
    vault.catalog.set_status(&[file], Status::Changed).unwrap();
    write(dir.path(), "copy.nes", b"original");
    let wanted = Wanted::GameFile { game_id, name: "Orbit.nes".into() };
    let found = check(&vault, None, &wanted, &dir.path().join("copy.nes"), &()).unwrap();
    accept(&vault, None, &[found], &()).unwrap();
    assert_eq!(fs::read(vault.root().join("roms/nes/Orbit.nes")).unwrap(), b"original");
    assert_eq!(vault.catalog.problems().unwrap(), []);
    let again = check(&vault, None, &wanted, &dir.path().join("copy.nes"), &());
    assert!(matches!(again, Err(Error::Refused(_))), "nothing is missing any more");
}

#[test]
fn a_name_that_leads_out_of_the_game_is_refused() {
    let (dir, vault) = vault();
    let outside = NewPart { file: None, ..part("../../escape.bin", 0, Role::Track) };
    let new = NewRelease { parts: vec![outside], ..game("psx", "Voyage") };
    let game_id = vault.catalog.add_release(&new).unwrap();
    write(dir.path(), "escape.bin", b"invented");
    let wanted = Wanted::GameFile { game_id, name: "../../escape.bin".into() };
    let found = check(&vault, None, &wanted, &dir.path().join("escape.bin"), &()).unwrap();
    assert_eq!(found.certainty, Certainty::Different);
}

#[test]
fn the_window_and_the_engine_name_what_is_missing_alike() {
    let wanted = Wanted::GameFile { game_id: 7, name: "Night.bin".into() };
    let text = serde_json::to_string(&wanted).unwrap();
    assert_eq!(text, r#"{"kind":"game_file","gameId":7,"name":"Night.bin"}"#);
}
