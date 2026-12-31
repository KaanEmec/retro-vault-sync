use super::*;
use crate::catalog::files::{FileKind, Status, StoredFile};
use crate::catalog::releases::ReleaseKind;
use Role::{Descriptor, Disc, Entry, Member, Patch, Playlist, Sidecar, Track};
use std::collections::BTreeMap;

/// `(name, role, disc)` below `roms/psx/<folder>/`. The first part is launched.
fn release(folder: &str, parts: &[(&str, Role, u32)]) -> Release {
    let parts = parts.iter().enumerate().map(|(index, &(name, role, disc))| Part {
        name: name.into(),
        file: Some(StoredFile {
            id: index as i64,
            path: ["roms/psx", folder, name]
                .iter()
                .filter(|p| !p.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join("/"),
            kind: FileKind::Rom,
            size: 1,
            mtime: 0,
            sha256: None,
            status: Status::Available,
            checked_at: None,
        }),
        role,
        is_entry: index == 0 && role != Member,
        disc: (disc > 0).then_some(disc),
    });
    Release {
        id: 1,
        game: 1,
        system: "psx".into(),
        kind: ReleaseKind::Game,
        added_at: String::new(),
        fields: BTreeMap::new(),
        parts: parts.collect(),
        media: Vec::new(),
        tags: Vec::new(),
    }
}

fn paths(placed: &Placed) -> Vec<&str> {
    placed.files.iter().map(|(_, path)| path.as_str()).collect()
}

fn two_discs() -> Release {
    release(
        "Voyage",
        &[
            ("Voyage.m3u", Playlist, 0),
            ("D1/Day.cue", Descriptor, 1),
            ("D1/Day.bin", Track, 1),
            ("D2/Night.cue", Descriptor, 2),
            ("D2/Night.bin", Track, 2),
        ],
    )
}

#[test]
fn a_playlist_and_its_discs_follow_the_layout_of_the_target() {
    for (layout, playlist, disc) in [
        (DiscLayout::Beside, "Voyage.m3u", "Voyage/D1/Day.cue"),
        (DiscLayout::Hidden, "Voyage.m3u", ".multi-disc/Voyage/D1/Day.cue"),
        (DiscLayout::FolderAsFile, "Voyage.m3u/Voyage.m3u", "Voyage.m3u/D1/Day.cue"),
        (DiscLayout::OwnFolder, "Voyage/Voyage.m3u", "Voyage/D1/Day.cue"),
        (DiscLayout::OneFolder, "Voyage/Voyage.m3u", "Voyage/D1/Day.cue"),
    ] {
        let placed = place(&two_discs(), layout, true);
        assert_eq!(placed.entry, playlist, "{layout:?}");
        assert_eq!(paths(&placed)[..2], [playlist, disc], "{layout:?}");
    }
}

/// RomM takes each file beside the others for a game of its own.
#[test]
fn only_a_game_with_several_files_gets_a_folder_where_a_folder_is_one_game() {
    let parts = [("Orbit.gba", Entry, 0), ("Orbit.ips", Patch, 0)];
    let placed = place(&release("", &parts), DiscLayout::OneFolder, true);
    assert_eq!(placed.entry, "Orbit/Orbit.gba");
    assert_eq!(paths(&placed), ["Orbit/Orbit.gba", "Orbit/Orbit.ips"]);
    let placed = place(&release("", &parts), DiscLayout::OwnFolder, true);
    assert_eq!(paths(&placed), ["Orbit.gba", "Orbit.ips"]);

    let parts = [("Tide.gdi", Descriptor, 1), ("track01.bin", Track, 1)];
    let placed = place(&release("", &parts), DiscLayout::OneFolder, true);
    assert_eq!(paths(&placed), ["Tide/Tide.gdi", "Tide/track01.bin"]);
    let single = place(&release("", &parts[..1]), DiscLayout::OneFolder, true);
    assert_eq!(paths(&single), ["Tide.gdi"]);
}

#[test]
fn the_folder_for_discs_on_another_device_is_not_put_into_the_new_one() {
    let from = |folder: &str, disc: &str| {
        let discs = [1, 2].map(|number| format!("{folder}/{disc} {number}).chd"));
        let parts = [("Voyage.m3u", Playlist, 0), (&discs[0], Disc, 1), (&discs[1], Disc, 2)];
        release("Voyage", &parts)
    };
    for (folder, disc, layout, expected) in [
        (".multi-disc", "Voyage (Disc", DiscLayout::Hidden, ".multi-disc/Voyage (Disc 1).chd"),
        (".multi-disc", "Voyage (Disc", DiscLayout::Beside, "Voyage/Voyage (Disc 1).chd"),
        ("Voyage", "Voyage (Disc", DiscLayout::Beside, "Voyage/Voyage (Disc 1).chd"),
        ("Voyage", "Voyage (Disc", DiscLayout::Hidden, ".multi-disc/Voyage (Disc 1).chd"),
        // Another game may have a `(Disc 1).chd` as well.
        ("Voyage", "(Disc", DiscLayout::Hidden, ".multi-disc/Voyage/(Disc 1).chd"),
        ("a/b", "(Disc", DiscLayout::OwnFolder, "Voyage/(Disc 1).chd"),
    ] {
        let placed = place(&from(folder, disc), layout, true);
        assert_eq!(paths(&placed)[1], expected, "{folder} {layout:?}");
    }
}

#[test]
fn a_second_game_with_the_same_file_name_keeps_the_number_it_has_in_the_vault() {
    let mut single = release("", &[("Flight.gba", Entry, 0)]);
    single.parts[0].file.as_mut().unwrap().path = "roms/gba/Flight (2).gba".into();
    let placed = place(&single, DiscLayout::Beside, true);
    assert_eq!((placed.entry.as_str(), paths(&placed)), ("Flight (2).gba", vec!["Flight (2).gba"]));
    assert_eq!(placed.renamed_from.as_deref(), Some("Flight.gba"));

    let parts = [("Voyage.m3u", Playlist, 0), ("Voyage (Disc 1).chd", Disc, 1)];
    let second = release("Voyage (2)", &parts);
    for (layout, expected) in [
        (DiscLayout::Beside, ["Voyage (2).m3u", "Voyage (2)/Voyage (Disc 1).chd"]),
        (DiscLayout::Hidden, ["Voyage (2).m3u", ".multi-disc/Voyage (2)/Voyage (Disc 1).chd"]),
        (DiscLayout::OwnFolder, ["Voyage (2)/Voyage (2).m3u", "Voyage (2)/Voyage (Disc 1).chd"]),
    ] {
        assert_eq!(paths(&place(&second, layout, true)), expected);
    }
    let own = release("Voyage (2)", &[("Voyage (2).m3u", Playlist, 0), parts[1]]);
    assert_eq!(place(&own, DiscLayout::Beside, true).entry, "Voyage (2).m3u");
    // The vault spells accents in its own way, and the game's name stays as it was.
    let accented = "Poke\u{301}mon.m3u";
    let mut third = release("Pok\u{e9}mon (2)", &[(accented, Playlist, 0)]);
    let file = third.parts[0].file.as_mut().unwrap();
    file.path = file.path.replace("e\u{301}", "\u{e9}");
    let placed = place(&third, DiscLayout::Beside, true);
    assert_eq!(placed.entry, "Poke\u{301}mon (2).m3u");
    // Emulators look for these by their exact names.
    let mut set = release("orbitk (2)", &[("orbitk.zip", Entry, 0)]);
    set.system = "arcade".into();
    assert_eq!(place(&set, DiscLayout::Beside, true).entry, "orbitk.zip");
}

#[test]
fn discs_without_a_playlist_get_one_where_the_target_shows_it() {
    let discs = [("Voyage (Disc 1).chd", Entry, 1), ("Voyage (Disc 2).chd", Disc, 2)];
    let placed = place(&release("", &discs), DiscLayout::Hidden, true);
    assert_eq!(placed.entry, "Voyage.m3u");
    assert_eq!(placed.playlist, Some(("Voyage.m3u".into(), vec![0, 1])));
    assert_eq!(
        paths(&placed),
        [".multi-disc/Voyage (Disc 1).chd", ".multi-disc/Voyage (Disc 2).chd"]
    );
    let placed = place(&release("", &discs), DiscLayout::Hidden, false);
    assert_eq!((placed.entry.as_str(), placed.playlist), ("Voyage (Disc 1).chd", None));
    assert_eq!(placed.single_discs, ["Voyage (Disc 1).chd", "Voyage (Disc 2).chd"]);
}

#[test]
fn a_cue_sheet_with_a_name_that_says_nothing_takes_the_name_of_its_folder() {
    let game = release("Paper Tide", &[("disc.cue", Entry, 0), ("track01.bin", Track, 0)]);
    let placed = place(&game, DiscLayout::Beside, true);
    assert_eq!(paths(&placed), ["Paper Tide.cue", "Paper Tide/track01.bin"]);
}

#[test]
fn a_cartridge_with_companions_never_gets_a_folder() {
    let game = release("", &[("Orbit.sfc", Entry, 0), ("Orbit.msu", Sidecar, 0)]);
    for layout in [DiscLayout::Beside, DiscLayout::FolderAsFile, DiscLayout::OwnFolder] {
        assert_eq!(paths(&place(&game, layout, true)), ["Orbit.sfc", "Orbit.msu"]);
    }
}

#[test]
fn an_installed_game_keeps_every_name_in_its_folder() {
    let files =
        [("Lantern Bay.dos/GAME.EXE", Member, 0), ("Lantern Bay.dos/DATA/A.DAT", Member, 0)];
    let placed = place(&release("", &files), DiscLayout::OwnFolder, true);
    assert_eq!(placed.entry, "Lantern Bay.dos");
    assert_eq!(paths(&placed), ["Lantern Bay.dos/GAME.EXE", "Lantern Bay.dos/DATA/A.DAT"]);
    assert!(placed.locked);
}

#[test]
fn an_arcade_set_keeps_its_disks_in_the_folder_beside_it() {
    let files = [("orbitk.zip", Entry, 0), ("orbitk/disk.chd", Member, 0)];
    for vault_folder in ["", "orbitk (2)"] {
        let mut set = release(vault_folder, &files);
        set.system = "arcade".into();
        let placed = place(&set, DiscLayout::FolderAsFile, true);
        assert_eq!(placed.entry, "orbitk.zip");
        assert_eq!(paths(&placed), ["orbitk.zip", "orbitk/disk.chd"]);
    }
}

#[test]
fn a_playlist_names_its_discs_where_they_are_now() {
    let moved = [
        ("Voyage.m3u", "Voyage.m3u"),
        ("D1/Day.cue", ".multi-disc/Voyage/D1/Day.cue"),
        ("D2/Night.cue", ".multi-disc/Voyage/D2/Night.cue"),
    ];
    let old = b"D1/Day.cue\nC:/Games/night.cue\n../elsewhere/Lost.cue\n";
    let (text, unknown) = rewrite(old, 0, &moved).unwrap();
    assert_eq!(
        String::from_utf8(text).unwrap(),
        ".multi-disc/Voyage/D1/Day.cue\n.multi-disc/Voyage/D2/Night.cue\n../elsewhere/Lost.cue\n"
    );
    assert_eq!(unknown, ["../elsewhere/Lost.cue"]);
}

#[test]
fn a_disc_that_is_not_there_keeps_its_name_and_not_the_folders_of_another_computer() {
    let list = ["/Users/ada/Secret Folder/Voyage (Disc 3).chd", r"C:\Users\ada\disks.zip#four.adf"];
    let moved = [("Voyage.m3u", "Voyage.m3u"), ("Voyage (Disc 1).chd", "Voyage (Disc 1).chd")];
    let old = format!("Voyage (Disc 1).chd\n{}\n{}\n", list[0], list[1]);
    let (text, unknown) = rewrite(old.as_bytes(), 0, &moved).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert_eq!(text, "Voyage (Disc 1).chd\nVoyage (Disc 3).chd\ndisks.zip#four.adf\n");
    assert_eq!(unknown.len(), 2, "both are still reported");

    let cue =
        b"FILE \"/Users/ada/Night.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n";
    let (text, _) = rewrite(cue, 0, &[("Night.cue", "Night.cue")]).unwrap();
    assert!(text.starts_with(b"FILE \"Night.bin\" BINARY"));
}

#[test]
fn relative_paths_climb_only_as_far_as_they_must() {
    assert_eq!(relative("", "a/b.cue"), "a/b.cue");
    assert_eq!(relative("a", "a/b.cue"), "b.cue");
    assert_eq!(relative("a/c", "a/b.cue"), "../b.cue");
    assert_eq!(resolve("a/c", "../b.cue").as_deref(), Some("a/b.cue"));
    assert_eq!(resolve("a", "../../b.cue"), None);
}

#[test]
fn a_game_keeps_the_folders_above_it_as_far_as_the_target_looks() {
    let target = |id: &str| formats::rules::get(id).unwrap();
    let voyage = release("", &[("Voyage (Europe).chd", Entry, 0)]);
    for (id, had, expected) in [
        ("es-de-linux", "Sea/Old", "Sea/Old"),
        ("knulli", "Sea/Old", "Sea"),
        ("onion", "Sea/Old", ""),
        ("muos", "Sea/Old", ""),
        // The game's own folder, which each target places by itself.
        ("batocera", "Sea/Voyage", "Sea"),
        ("batocera", "Voyage (Europe)", ""),
        ("batocera", "Sea/.multi-disc", ""),
        ("batocera", "", ""),
    ] {
        let folder = subfolder(target(id), &voyage, had);
        assert_eq!(reachable(target(id), &folder, "Voyage.chd"), expected, "{id}: {had}");
    }
    // The game's own folder counts as well.
    assert_eq!(reachable(target("knulli"), "Sea/Old", "Voyage/Voyage.cue"), "");
    assert_eq!(reachable(target("batocera"), "Sea/Old", "Voyage/Voyage.cue"), "Sea/Old");
    let mut set = release("", &[("orbitk.zip", Entry, 0)]);
    set.system = "arcade".into();
    assert_eq!(subfolder(target("batocera"), &set, "Shooters"), "", "sets find each other");

    let discs = [("Voyage.m3u", Playlist, 0), ("Voyage (Disc 1).chd", Disc, 1)];
    let mut placed = place(&release("Voyage", &discs), DiscLayout::FolderAsFile, true);
    placed.move_into("Sea");
    assert_eq!(placed.entry, "Sea/Voyage.m3u/Voyage.m3u");
    let expected = ["Sea/Voyage.m3u/Voyage.m3u", "Sea/Voyage.m3u/Voyage (Disc 1).chd"];
    assert_eq!(paths(&placed), expected);
}
