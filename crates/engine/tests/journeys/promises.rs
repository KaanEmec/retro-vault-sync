//! What the app promises about files that games share, files of others and names.

use crate::support::*;
use engine::catalog::edits::Edit;
use engine::catalog::files::{FileHash, HashState};
use engine::export::{Answer, State};
use fixtures::{Snapshot, png, rom, tree};
use formats::model::{Field, MediaType};
use std::fs;
use tempfile::tempdir;

/// Three games of two consoles need one file, and a fourth console needs another.
#[test]
fn a_system_file_that_several_games_need_is_in_the_vault_and_on_the_card_once() {
    let home = tempdir().unwrap();
    let boot = b"an invented boot file";
    tree(
        home.path(),
        &[
            ("system/batocera.conf", b""),
            ("roms/psx/Tide (USA).chd", &fixtures::disc::chd(1, b"CHT2", None)),
            ("roms/psx/Moss (USA).chd", &fixtures::disc::chd(2, b"CHT2", None)),
            ("roms/psx/Kelp (USA).chd", &fixtures::disc::chd(3, b"CHT2", None)),
            ("bios/scph5501.bin", boot),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    assert_eq!((games(&vault).len(), vault.catalog.file_count().unwrap()), (3, 4));

    for (target, place) in [("batocera", "bios/scph5501.bin"), ("onion", "BIOS/scph5501.bin")] {
        let card = tempdir().unwrap();
        let request = request(&vault, target, card.path());
        let plan = plan_export(&vault, &request);
        let planned = plan.files.iter().filter(|file| file.path.contains("scph")).count();
        assert_eq!(planned, 1, "{target}: its size counts once as well");
        export(&vault, &request);
        assert_eq!(fs::read(card.path().join(place)).unwrap(), boot);
        let folder = card.path().join(place).parent().unwrap().to_path_buf();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1, "{target}");
    }
}

/// The boot file of the GameCube is the same in two regions, and Batocera looks for it in the
/// folder of each. The vault keeps it once.
#[test]
fn a_system_file_goes_to_every_place_where_the_target_looks() {
    let home = tempdir().unwrap();
    tree(
        home.path(),
        &[
            ("system/batocera.conf", b""),
            ("roms/gc/Tide (USA).iso", &rom::gamecube(1)),
            ("roms/gc/Moss (Japan).iso", &rom::gamecube(2)),
            ("bios/GC/USA/IPL.bin", b"an invented boot file"),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let [(boot, _)] = &vault.catalog.system_files().unwrap()[..] else { panic!("one system file") };
    // The bytes are invented, so the digest that the lists know has to be said.
    let known = FileHash {
        scope: "raw".into(),
        algo: "md5".into(),
        state: HashState::Done,
        value: Some("b17148254a5799684c7d783206504926".into()),
        size: Some(boot.size),
    };
    vault.catalog.set_hashes(boot.id, &[known]).unwrap();

    let card = tempdir().unwrap();
    export(&vault, &request(&vault, "batocera", card.path()));
    for region in ["USA", "JAP"] {
        let there = fs::read(card.path().join(format!("bios/GC/{region}/IPL.bin")));
        assert_eq!(there.unwrap(), b"an invented boot file", "{region}");
    }
}

#[test]
fn a_cover_of_someone_else_stays_until_the_person_says_yes() {
    let home = tempdir().unwrap();
    let place = "ES-DE/downloaded_media/gba/covers/Orbit.png";
    tree(
        home.path(),
        &[
            ("ROMs/gba/Orbit.gba", &rom::gba(1)),
            ("ES-DE/gamelists/", b""),
            ("ES-DE/settings/es_settings.xml", b""),
            (place, &png(30, 40, [0, 90, 200])),
        ],
    );
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    let card = tempdir().unwrap();
    let theirs = png(50, 50, [200, 0, 0]);
    tree(card.path(), &[(place, &theirs)]);

    let mut request = request(&vault, "es-de-linux", card.path());
    let there = |answer: Option<Answer>| {
        request.answers.extend(answer.map(|answer| (place.to_string(), answer)));
        let plan = plan_export(&vault, &request);
        let cover = plan.files.iter().find(|file| file.path == place).unwrap();
        assert_eq!(cover.state, State::Conflicting, "the plan shows it either way");
        let report = export(&vault, &request);
        let kept: Vec<_> = report.skipped.iter().filter_map(|item| item.path.clone()).collect();
        (fs::read(card.path().join(place)).unwrap(), kept)
    };
    let mut there = there;
    assert_eq!(there(None), (theirs.clone(), vec![place.to_string()]));
    assert_eq!(there(Some(Answer::Keep)), (theirs, vec![place.to_string()]));
    assert_eq!(there(Some(Answer::Replace)), (png(30, 40, [0, 90, 200]), vec![]));
}

#[test]
fn a_new_title_renames_no_file_in_the_vault() {
    let home = tempdir().unwrap();
    fixtures::layout_a(home.path());
    let (_dir, vault) = new_vault();
    import(&vault, &read(home.path(), Some(&home.path().join("Alternates"))));
    let voyage = game(&vault, "Voyage & Tide");
    let files = |name: &str| Snapshot::take(&vault.root().join(name));
    let (roms, media) = (files("roms"), files("media"));
    for title in ["Another Name", "A/B: \"C\"?", "海"] {
        vault.catalog.edit(&[voyage.id], Field::Title, &Edit::Set(title.into())).unwrap();
        let now = game(&vault, title);
        assert_eq!((&now.parts, &now.media), (&voyage.parts, &voyage.media));
        assert!(roms.diff(&files("roms")).is_empty() && media.diff(&files("media")).is_empty());
    }
    // The export names the files as before, too.
    let card = tempdir().unwrap();
    export(&vault, &request(&vault, "es-de-linux", card.path()));
    assert!(card.path().join("ROMs/psx/Sea/Voyage.m3u/Voyage.m3u").is_file());
    assert_eq!(now_covers(&voyage), 2);
}

fn now_covers(game: &engine::catalog::releases::Release) -> usize {
    game.media.iter().filter(|media| media.kind == MediaType::Cover).count()
}
