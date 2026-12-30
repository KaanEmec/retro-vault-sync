use super::*;

fn beetle(region: &'static str) -> Vec<Need> {
    needs(&Query {
        system: "psx",
        target: "retroarch",
        emulator: Some("libretro/mednafen_psx"),
        region,
        ..Query::default()
    })
}

fn required(needs: &[Need]) -> Vec<&str> {
    let required = needs.iter().filter(|n| n.level == Level::Required);
    required.flat_map(|n| &n.files).map(|f| f.path.as_str()).collect()
}

fn found(name: &str, md5: &str) -> Found {
    Found { name: name.into(), md5: md5.into(), ..Found::default() }
}

/// Published checksum of the European PlayStation BIOS.
const EU: &str = "32736f17079d0b2b7024407c39bd3050";

#[test]
fn a_european_game_on_beetle_psx_asks_only_for_the_european_file() {
    assert_eq!(required(&beetle("Europe")), ["scph5502.bin"]);
    let all = beetle("Europe").into_iter().flat_map(|n| n.files);
    assert!(all.into_iter().all(|f| f.path != "scph5500.bin" && f.path != "scph5501.bin"));
}

#[test]
fn a_renamed_file_with_the_right_hash_satisfies_it() {
    let need = &beetle("Europe")[0];
    let have = [found("something else.bin", &EU.to_uppercase())];
    assert_eq!(check(need, &have), State::Satisfied { file: 0, found: 0 });
    let known = recognise(&have[0]);
    assert!(known.iter().any(|k| k.system == "psx" && k.path == "scph5502.bin"));
}

#[test]
fn an_unknown_region_is_asked_about_instead_of_guessed() {
    for region in ["", "Korea"] {
        let need = &beetle(region)[0];
        assert!(need.ask_region);
        assert_eq!(need.files.len(), 3);
        assert_eq!(check(need, &[]), State::AskRegion);
    }
}

#[test]
fn missing_and_different_bytes_are_told_apart() {
    let need = &beetle("Europe")[0];
    assert_eq!(check(need, &[]), State::Missing);
    let wrong = [found("scph5502.bin", "00000000000000000000000000000000")];
    assert_eq!(check(need, &wrong), State::DifferentBytes { file: 0, found: 0 });
    let unhashed = [found("SCPH5502.BIN", "")];
    assert_eq!(check(need, &unhashed), State::Unverified { file: 0, found: 0 });
}

#[test]
fn a_mega_drive_cartridge_never_asks_for_a_sega_cd_bios() {
    let targets = ["retroarch", "es-de", "batocera", "knulli", "retrobat", "recalbox"];
    let emulators = [None, Some("libretro/genesis_plus_gx"), Some("libretro/picodrive")];
    for system in ["megadrive", "genesis"] {
        for target in targets {
            for emulator in emulators {
                let query = Query { system, target, emulator, ..Query::default() };
                let files = needs(&query).into_iter().flat_map(|n| n.files);
                for file in files {
                    let path = file.path.to_ascii_lowercase();
                    assert!(!path.contains("bios_cd"), "{target} {emulator:?} {path}");
                }
            }
        }
    }
}

#[test]
fn a_sega_cd_game_asks_for_the_file_of_its_region() {
    let query = Query {
        system: "segacd",
        target: "es-de",
        emulator: Some("libretro/genesis_plus_gx"),
        region: "USA",
        ..Query::default()
    };
    assert_eq!(required(&needs(&query)), ["bios_CD_U.bin"]);
}

#[test]
fn batocera_and_knulli_lists_alone_never_lead_to_missing() {
    let systems: std::collections::BTreeSet<&str> = rows().iter().map(|r| r.system).collect();
    for target in ["batocera", "knulli"] {
        let mut listed = 0;
        for &system in &systems {
            for region in ["", "Europe"] {
                for need in needs(&Query { system, target, region, ..Query::default() }) {
                    listed += 1;
                    assert_ne!(check(&need, &[]), State::Missing, "{target} {system}");
                }
            }
        }
        assert!(listed > 100);
    }
}

#[test]
fn a_distribution_gets_the_file_where_and_as_it_wants_it() {
    let query = Query {
        system: "psx",
        target: "recalbox",
        emulator: Some("duckstation"),
        region: "Japan",
        ..Query::default()
    };
    let need = &needs(&query)[0];
    assert_eq!(need.level, Level::Required);
    assert!(need.files.iter().any(|f| f.path == "scph5500.bin"));
    // Standalone DuckStation takes any of several images, not all of them.
    assert!(need.files.len() > 1 && need.files.iter().all(|f| f.path != "scph5501.bin"));
}

#[test]
fn one_of_several_alternatives_is_enough_for_3do() {
    let query = Query {
        system: "3do",
        target: "retroarch",
        emulator: Some("libretro/opera"),
        ..Query::default()
    };
    let needs = needs(&query);
    let boot = needs.iter().find(|n| n.level == Level::Required).unwrap();
    assert!(boot.files.len() > 3);
}

#[test]
fn dsi_files_are_only_asked_for_in_dsi_mode() {
    let paths = |mode| {
        let emulator = Some("libretro/melondsds");
        let query = Query { system: "nds", target: "es-de", emulator, mode, ..Query::default() };
        let needs = needs(&query);
        required(&needs).iter().map(|p| p.to_string()).collect::<Vec<_>>()
    };
    assert!(paths("").is_empty());
    for name in ["dsi_bios7.bin", "dsi_bios9.bin", "dsi_firmware.bin", "dsi_nand.bin"] {
        assert!(paths("dsi").contains(&name.to_string()), "{name}");
    }
}

#[test]
fn the_lynx_boot_file_is_never_called_missing_or_ready() {
    let emulator = Some("libretro/handy");
    let query = Query { system: "atarilynx", target: "es-de", emulator, ..Query::default() };
    assert_eq!(check(&needs(&query)[0], &[]), State::NotKnown);
}

#[test]
fn a_repacked_arcade_bios_archive_with_the_same_members_still_matches() {
    let list = SetList::read(
        r#"<datafile><game name="neogeo" isbios="yes"><description>Invented BIOS</description>
          <rom name="a.rom" size="1" crc="0000000a"/><rom name="b.rom" size="1" crc="0000000b"/>
          <rom name="lost.rom" size="1" status="nodump"/></game></datafile>"#
            .as_bytes(),
    )
    .unwrap();
    let mut needs = needs(&Query {
        system: "neogeo",
        target: "es-de",
        emulator: Some("libretro/geolith"),
        ..Query::default()
    });
    let holds = |need: &Need| need.files.iter().any(|f| f.path == "neogeo.zip");
    let at = needs.iter().position(holds).unwrap();
    let repacked = |crcs: &[u32]| Found {
        name: "neogeo.zip".into(),
        md5: "00000000000000000000000000000000".into(),
        members: crcs.iter().map(|&c| Member { crc32: Some(c), ..Member::default() }).collect(),
        ..Found::default()
    };
    // Without a list an archive with another hash is unverified, not wrong.
    let unverified = State::Unverified { file: 0, found: 0 };
    assert_eq!(check(&needs[at], &[repacked(&[10, 11])]), unverified);
    add_members(&mut needs, &list);
    assert_eq!(check(&needs[at], &[repacked(&[11, 10])]), State::Satisfied { file: 0, found: 0 });
    assert_eq!(check(&needs[at], &[repacked(&[10])]), unverified);
}

#[test]
fn an_arcade_list_changes_nothing_for_archives_it_does_not_hold() {
    let list = SetList::read("<datafile></datafile>".as_bytes()).unwrap();
    for (system, target) in [("neogeo", "batocera"), ("pc60", "batocera"), ("psx", "es-de")] {
        let before = needs(&Query { system, target, ..Query::default() });
        let mut after = before.clone();
        add_members(&mut after, &list);
        assert_eq!(after, before, "{system}");
    }
}

#[test]
fn archives_listed_with_member_hashes_match_by_their_members() {
    let row = rows().iter().find(|r| !r.member.is_empty() && !r.md5.is_empty()).unwrap();
    let query = Query { system: row.system, target: row.list, ..Query::default() };
    let needs = needs(&query);
    let need = needs.iter().find(|n| n.files.iter().any(|f| f.path == row.path)).unwrap();
    let file = need.files.iter().find(|f| f.path == row.path).unwrap();
    let have =
        Found { name: "renamed.zip".into(), members: file.members.clone(), ..Found::default() };
    assert!(matches!(check(need, &[have]), State::Satisfied { .. }));
}

#[test]
fn the_data_holds_names_sizes_and_hashes_only() {
    let hex =
        |text: &str, length| text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit());
    assert_eq!(rows().len(), DATA.lines().count() - 1);
    for row in rows() {
        assert!(row.md5.split_whitespace().all(|m| hex(m, 32)), "{}", row.path);
        assert!(row.sha1.is_empty() || hex(row.sha1, 40), "{}", row.path);
        assert!(!row.path.split('/').any(|part| part == ".."), "{}", row.path);
    }
}

#[test]
fn an_unknown_emulator_makes_nothing_certain() {
    let query = Query { system: "psx", target: "recalbox", ..Query::default() };
    let needs = needs(&query);
    assert!(!needs.is_empty());
    assert!(needs.iter().all(|n| n.level == Level::Unstated));
}

#[test]
fn a_file_with_a_known_name_is_found_by_its_place_first() {
    assert!(could_be("SCPH5502.BIN", 1));
    assert!(could_be("renamed.bin", 524288));
    assert!(!could_be("Voyage.bin", 7));
    let systems = |path| named(path).iter().map(|known| known.system).collect::<Vec<_>>();
    assert!(systems("scph5502.bin").contains(&"psx"));
    assert!(systems("PS/scph5502.bin").contains(&"psx"));
    assert!(named("dc/dc_boot.bin").iter().all(|known| known.path == "dc/dc_boot.bin"));
    assert_eq!(systems("Voyage.bin"), [""; 0]);
}
