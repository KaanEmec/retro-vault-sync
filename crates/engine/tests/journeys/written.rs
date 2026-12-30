//! What is inside the files that an export writes.

use crate::support::*;
use fixtures::{bytes, png, rom, tree};
use formats::rules;
use std::fs;
use tempfile::tempdir;

/// `export` looks for this computer's folders and for the person's name in every written file.
#[test]
fn no_target_gets_a_file_that_names_a_folder_of_this_computer_or_its_user() {
    let home = tempdir().unwrap();
    let orbit = home.path().join("ROMs/gba/Orbit.gba");
    let list = format!(
        "<gameList><game><path>{}</path><name>Orbit: One</name><desc>Around the moon.</desc>\
         </game></gameList>",
        orbit.display()
    );
    let discs = b"Harbour (Disc 1).chd\nHarbour (Disc 2).chd\n";
    let files = [
        ("ROMs/gba/Orbit.gba", rom::gba(1)),
        ("ROMs/nes/Salt.nes", rom::nes(2)),
        ("ROMs/psx/Harbour.m3u", discs.to_vec()),
        ("ROMs/psx/Harbour (Disc 1).chd", bytes(3, 4000)),
        ("ROMs/psx/Harbour (Disc 2).chd", bytes(4, 4000)),
        ("ROMs/arcade/orbitk.zip", fixtures::zip(&[("a.bin", b"a")])),
        ("ES-DE/gamelists/gba/gamelist.xml", list.into_bytes()),
        ("ES-DE/downloaded_media/gba/covers/Orbit.png", png(30, 40, [200, 0, 0])),
        ("ES-DE/downloaded_media/psx/covers/Harbour.png", png(30, 40, [0, 200, 0])),
        ("ES-DE/settings/es_settings.xml", Vec::new()),
    ];
    tree(home.path(), &files.each_ref().map(|(path, bytes)| (*path, &bytes[..])));
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));
    for target in rules::all() {
        let card = dir.path().join(&target.id);
        fs::create_dir(&card).unwrap();
        let report = export(&vault, &request(&vault, &target.id, &card));
        assert!(report.files_written >= 5, "{}: {}", target.id, report.files_written);
    }
}

/// NTFS refuses two of the characters, so every file of the disc gets another name.
#[test]
#[cfg(not(windows))]
fn the_cue_sheet_of_a_renamed_disc_names_the_renamed_tracks_and_comes_back_whole() {
    let home = tempdir().unwrap();
    let cue = "FILE \"Voyage: Home? (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    \
               INDEX 01 00:00:00\r\nFILE \"Voyage: Home? (Track 2).bin\" BINARY\r\n  \
               TRACK 02 AUDIO\r\n    INDEX 01 00:00:00\r\n";
    let files = [
        ("psx/Voyage: Home?.cue", cue.as_bytes().to_vec()),
        (
            "psx/Voyage: Home? (Track 1).bin",
            fixtures::disc::raw(&fixtures::disc::ps1(1, "SLUS_000.01"), 2),
        ),
        ("psx/Voyage: Home? (Track 2).bin", bytes(2, 2352)),
    ];
    tree(home.path(), &files.each_ref().map(|(path, bytes)| (*path, &bytes[..])));
    let (dir, vault) = new_vault();
    import(&vault, &read(home.path(), None));

    let card = dir.path().join("card");
    fs::create_dir(&card).unwrap();
    export(&vault, &request(&vault, "es-de-windows", &card));
    // ES-DE shows a folder with the name of its cue sheet as one game.
    let folder = card.join("ROMs/psx/Voyage_ Home_.cue");
    let written = fs::read_to_string(folder.join("Voyage_ Home_.cue")).unwrap();
    assert_eq!(written, cue.replace("Voyage: Home?", "Voyage_ Home_"));
    for file in ["Voyage_ Home_ (Track 1).bin", "Voyage_ Home_ (Track 2).bin"] {
        assert!(written.contains(&format!("FILE \"{file}\"")) && folder.join(file).is_file());
    }

    let (_dir, back) = new_vault();
    import(&back, &read(&card, None));
    let [ours, theirs] = [&vault, &back].map(|vault| games(vault).remove(0));
    assert_eq!((games(&back).len(), theirs.parts.len()), (1, 3));
    assert!(theirs.parts.iter().all(|part| part.file.is_some()), "{:?}", theirs.parts);
    assert_eq!(content(&ours), content(&theirs));
}
