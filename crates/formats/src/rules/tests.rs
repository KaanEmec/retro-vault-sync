use super::*;
use crate::gamelist;
use crate::model::ExportGame;
use std::collections::BTreeSet;

const LINUX: &str = include_str!("../../../../data/rules/es-de-linux.toml");

fn target(id: &str) -> &'static Target {
    get(id).unwrap_or_else(|| panic!("no rule file for {id}"))
}

#[test]
fn every_rule_file_loads() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/rules");
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let id = path.file_stem().unwrap().to_str().unwrap().to_string();
        let parsed = Target::parse(&id, &std::fs::read_to_string(&path).unwrap());
        assert!(parsed.is_ok(), "{}", parsed.unwrap_err());
        ids.push(id);
    }
    ids.sort();
    assert_eq!(all().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ids);
    assert!(get("no-such-target").is_none());
}

#[test]
fn every_target_starts_untried() {
    assert!(all().iter().all(|t| t.tried.is_none()));
}

fn mistake(from: &str, to: &str) -> String {
    assert!(LINUX.contains(from), "{from} is not in the file");
    let text = LINUX.replacen(from, to, 1);
    Target::parse("es-de-linux", &text).unwrap_err().to_string()
}

#[test]
fn a_mistake_names_the_file_and_the_problem() {
    for (from, to, problem) in [
        ("version =", "versoin =", "versoin"),
        ("discs = ", "disks = ", "disks"),
        ("path = ", "paht = ", "paht"),
        ("title = ", "titel = ", "titel"),
        ("[\"cover\"]", "[\"covre\"]", "covre"),
        ("id = \"es-de-linux\"", "id = \"es-de\"", "id is"),
        ("steps = [", "steps = [\"a\", \"b\", \"c\", ", "more than three steps"),
        ("\"map\", ", "", "map needs either a slot"),
        ("\"map\", ", "\"map\", \"cover\", ", "cover needs either a slot"),
        ("ROMs/{folder}", "ROMs/{foldr}", "{foldr}"),
        ("ROMs/{folder}", "/ROMs/{folder}", "must be relative"),
        ("ROMs/{folder}", "../ROMs/{folder}", "must be relative"),
        ("sources = [", "sources = [\"notes.md\", ", "notes.md"),
        ("lists =", "file_systems = [\"FAT16\"]\nlists =", "FAT16"),
        ("[fields]", "[options]\nlist_path = \"x\"\n\n[fields]", "list_path"),
    ] {
        let error = mistake(from, to);
        assert!(error.starts_with("es-de-linux.toml: "), "{error}");
        assert!(error.contains(problem), "{error} should name {problem}");
    }
}

#[test]
fn a_missing_source_names_the_file() {
    let start = LINUX.find("sources = [").unwrap();
    let end = start + LINUX[start..].find("\n]").unwrap() + 2;
    let text = format!("{}sources = []{}", &LINUX[..start], &LINUX[end..]);
    let error = Target::parse("es-de-linux", &text).unwrap_err().to_string();
    assert_eq!(error, "es-de-linux.toml: no source link");
}

#[test]
fn es_de_keeps_lists_and_artwork_outside_the_games() {
    let es_de = target("es-de-linux");
    assert_eq!(es_de.roms.path, "ROMs/{folder}");
    assert_eq!(es_de.roms.discs, DiscLayout::FolderAsFile);
    assert_eq!(es_de.lists, ["ES-DE/gamelists/{folder}/gamelist.xml"]);
    let cover = es_de.media.iter().find(|slot| slot.from == [MediaType::Cover]).unwrap();
    assert_eq!(cover.path, "ES-DE/downloaded_media/{folder}/covers/{dir}{stem}.{ext}");
    assert_eq!(es_de.steps, ["Start ES-DE again."]);
}

#[test]
fn the_same_library_differs_only_in_folders_and_file_types_on_each_desktop() {
    let linux = target("es-de-linux");
    for id in ["es-de-windows", "es-de-macos"] {
        let other = target(id);
        assert_eq!(other.folders, id);
        assert_eq!(other.roms.path, linux.roms.path);
        assert_eq!(other.lists, linux.lists);
        let paths = |t: &Target| t.media.iter().map(|s| s.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(other), paths(linux));
    }
}

#[test]
fn an_android_gallery_skips_the_artwork_and_only_that() {
    assert_eq!(target("es-de-android").create, ["ES-DE/downloaded_media/.nomedia"]);
    assert_eq!(target("retroarch-android").create, ["RetroArch/thumbnails/.nomedia"]);
}

#[test]
fn emudeck_has_its_artwork_in_another_folder_on_each_system() {
    let root = |id: &str, root: &str| target(id).media.iter().all(|s| s.path.starts_with(root));
    assert!(root("emudeck", "Emulation/tools/downloaded_media/"));
    assert!(root("emudeck-windows", "Emulation/storage/downloaded_media/"));
}

#[test]
fn console_folders_lie_where_each_handheld_looks() {
    for id in ["arkos", "darkos", "amberelec", "emuelec"] {
        assert_eq!(target(id).roms.path, "{folder}", "{id}");
        assert_eq!(target(id).bios.as_deref(), Some("bios"), "{id}");
    }
    assert_eq!(target("rocknix").roms.path, "roms/{folder}");
    assert_eq!(target("rocknix").bios.as_deref(), Some("roms/bios"));
}

#[test]
fn a_console_folder_that_also_holds_saves_says_so() {
    for id in ["arkos", "darkos", "amberelec", "emuelec", "rocknix", "retropie"] {
        assert!(target(id).saves.contains(&target(id).roms.path), "{id}");
    }
    assert_eq!(target("batocera").saves, ["saves"]);
}

#[test]
fn an_older_list_in_the_settings_folder_is_not_hidden_by_a_new_one() {
    for id in ["batocera", "knulli", "retrobat", "retropie"] {
        assert_eq!(target(id).lists.len(), 2, "{id}");
    }
}

/// Edits wait in `recovery` until the frontend quits. On the other firmwares that folder
/// is on a partition the card doesn't show, so the person is told.
#[test]
fn pending_edits_are_found_or_the_person_is_told() {
    for id in ["batocera", "knulli", "retrobat"] {
        assert!(target(id).pending_edits[0].ends_with("/recovery/{folder}"), "{id}");
    }
    for id in ["arkos", "darkos", "rocknix", "amberelec", "emuelec"] {
        assert!(target(id).pending_edits.is_empty(), "{id}");
        assert!(target(id).before.iter().any(|b| b.contains("can't be seen")), "{id}");
    }
}

#[test]
fn knulli_reads_one_folder_deep() {
    assert_eq!(target("knulli").roms.max_depth, Some(1));
}

#[test]
fn a_launcher_that_lists_every_disc_is_told_to_hide_them() {
    let hides: Vec<&str> =
        all().iter().filter(|t| t.roms.hide_discs).map(|t| t.id.as_str()).collect();
    assert_eq!(hides, ["amberelec", "arkos", "darkos", "retropie"]);
}

#[test]
fn lakka_and_ludo_have_their_own_folders_and_lists() {
    let lakka = target("lakka");
    assert_eq!(lakka.options["device-root"], "/storage");
    assert_eq!(lakka.lists, ["playlists/{libretro}.lpl"]);
    let ludo = target("ludo");
    assert_eq!(ludo.lists, [".local/share/ludo/playlists/{libretro}.csv"]);
    assert_eq!(ludo.media.len(), 1);
    assert_eq!(ludo.media[0].from[0], MediaType::Cover);
}

#[test]
fn everything_unknown_about_emuelec_is_said() {
    assert!(target("emuelec").not_established.len() >= 3);
}

mod artwork_rules {
    use super::*;

    #[test]
    fn a_reader_knows_which_names_do_not_tell_what_a_picture_shows() {
        for id in ["batocera", "knulli", "retrobat", "retropie", "arkos", "rocknix"] {
            let guessed: Vec<&str> =
                target(id).media.iter().filter(|s| s.guessed).map(|s| s.name.as_str()).collect();
            assert_eq!(guessed, ["image", "thumbnail", "marquee"], "{id}");
        }
        assert!(target("es-de-linux").media.iter().all(|slot| !slot.guessed));
    }

    #[test]
    fn a_logo_goes_to_what_most_launchers_call_marquee() {
        for (id, slot) in [("es-de-linux", "marquees"), ("batocera", "marquee")] {
            let logo = target(id).media.iter().find(|s| s.from == [MediaType::Logo]).unwrap();
            assert_eq!(logo.name, slot);
            assert!(target(id).media_not_kept.contains(&MediaType::Marquee), "{id}");
        }
    }

    #[test]
    fn a_composite_wins_the_main_picture_and_a_screenshot_fills_it_otherwise() {
        for id in ["batocera", "retropie", "arkos"] {
            assert_eq!(target(id).media[0].from, [MediaType::Mix, MediaType::Screenshot], "{id}");
        }
    }

    #[test]
    fn retroarch_gets_png_named_after_the_title() {
        for target in all().iter().filter(|t| t.product == "retroarch") {
            for slot in &target.media {
                assert_eq!(slot.formats, ["png"], "{}", target.id);
                assert!(slot.path.ends_with("/{title}.png"), "{}", target.id);
                assert_eq!(slot.max.map(|[width, _]| width), Some(512), "{}", target.id);
            }
        }
    }

    /// Flat names would let two games called `Orbit` in different subfolders share a picture.
    #[test]
    fn games_with_the_same_file_name_get_different_pictures() {
        for target in all().iter().filter(|t| t.writer == Writer::Gamelist) {
            for slot in &target.media {
                assert!(slot.path.contains("{dir}{stem}"), "{} {}", target.id, slot.name);
            }
        }
    }

    #[test]
    fn videos_and_manuals_go_only_where_the_research_table_says() {
        let has = |id: &str, kind| target(id).media.iter().any(|s| s.from.contains(&kind));
        for (id, video, manual) in [
            ("es-de-android", true, true),
            ("batocera", true, true),
            ("knulli", true, true),
            ("retrobat", true, true),
            ("retropie", true, false),
            ("arkos", true, false),
            ("darkos", true, false),
            ("retroarch-linux", false, false),
        ] {
            assert_eq!(has(id, MediaType::Video), video, "{id}");
            assert_eq!(has(id, MediaType::Manual), manual, "{id}");
        }
    }

    #[test]
    fn plain_folders_keep_every_kind_under_the_vault_names() {
        let plain = target("folders");
        assert!(plain.media_not_kept.is_empty());
        for slot in &plain.media {
            assert_eq!(slot.name, slot.from[0].folder());
        }
    }

    #[test]
    fn a_second_slot_of_one_kind_never_writes_the_same_file() {
        for target in all() {
            let paths: BTreeSet<&str> = target.media.iter().map(|s| s.path.as_str()).collect();
            assert_eq!(paths.len(), target.media.len(), "{}", target.id);
        }
    }
}

/// Which details each product keeps. The first group of rows is the table "Fields that
/// survive" of the research, the rest comes from the tag tables of the same sources.
mod kept_fields {
    use super::*;
    use Field::*;

    const EMULATIONSTATION: &[Field] = &[
        Title,
        Description,
        ReleaseDate,
        Genre,
        Players,
        Rating,
        Favorite,
        PlayCount, // the table
        Developer,
        Publisher,
        Hidden,
        KidGame,
        LastPlayed,
    ];
    const BATOCERA: &[Field] = &[SortTitle, Series, Region, Language, PlayTime];

    fn expected(product: &str) -> BTreeSet<Field> {
        let more: &[&[Field]] = match product {
            "es-de" | "emudeck" | "retrodeck" => {
                &[EMULATIONSTATION, &[SortTitle, Completed, Broken, PlayTime, Emulator]]
            }
            "batocera" | "retrobat" => &[EMULATIONSTATION, BATOCERA, &[Emulator, Core]],
            // KNULLI's own release branch has `sortname` commented out in MetaData.cpp.
            "knulli" => &[EMULATIONSTATION, &BATOCERA[1..], &[Emulator, Core]],
            // The emulator is chosen on the system partition, which a card doesn't show.
            "rocknix" | "amberelec" | "emuelec" => &[EMULATIONSTATION, BATOCERA],
            "retropie" => &[EMULATIONSTATION, &[SortTitle]],
            "arkos" | "darkos" => &[EMULATIONSTATION, &[Emulator, Core]],
            // The table also names favourites and play counts. RetroArch has them in
            // `content_favorites.lpl` and `.lrtl` files, which belong to the device.
            "retroarch" | "lakka" | "ludo" => &[&[Title]],
            "folders" => &[],
            _ => panic!("{product} has no row"),
        };
        more.iter().copied().flatten().copied().collect()
    }

    #[test]
    fn they_are_those_of_the_research() {
        // The small handhelds have their own table in `tests/handheld_rules.rs`.
        let own = [Writer::Gamelist, Writer::Playlist, Writer::Folders];
        for target in all().iter().filter(|t| own.contains(&t.writer)) {
            let kept: BTreeSet<Field> = target.fields.keys().copied().collect();
            assert_eq!(kept, expected(&target.product), "{}", target.id);
        }
    }

    #[test]
    fn each_has_a_name_in_the_target() {
        for target in all() {
            assert!(target.fields.values().all(|rule| !rule.name.is_empty()), "{}", target.id);
        }
    }

    #[test]
    fn a_change_is_named_for_the_report() {
        let changed = |id: &str, field| target(id).field(field).unwrap().changed.as_deref();
        assert_eq!(changed("es-de-linux", Rating), Some("rating in tenths"));
        assert_eq!(changed("es-de-linux", Players), None);
        for id in ["retropie", "arkos"] {
            assert_eq!(changed(id, Players), Some("only the highest number"), "{id}");
        }
        for target in all().iter().filter(|t| t.writer == Writer::Gamelist) {
            assert!(target.fields[&ReleaseDate].changed.is_some(), "{}", target.id);
        }
    }

    #[test]
    fn play_time_has_its_own_name_in_each_family() {
        assert_eq!(target("es-de-linux").fields[&PlayTime].name, "playtime");
        assert_eq!(target("batocera").fields[&PlayTime].name, "gametime");
    }

    #[test]
    fn an_emulator_choice_goes_where_the_launcher_reads_it() {
        let file = |id: &str| target(id).fields[&Emulator].file.as_deref();
        assert_eq!(file("batocera"), Some("system/batocera.conf"));
        assert_eq!(file("knulli"), Some("system/knulli.conf"));
        assert_eq!(file("retrobat"), None);
        assert_eq!(file("arkos"), None);
    }

    fn sample(field: Field) -> &'static str {
        match field {
            Players => "1-4",
            Rating => "0.86",
            ReleaseDate => "1998-10-03",
            LastPlayed => "1998-10-03T12:30:00",
            PlayCount | PlayTime => "7",
            Favorite | Hidden | Completed | KidGame | Broken => "true",
            _ => "Moss",
        }
    }

    /// Guards against a name in a rule file that the list writer doesn't know.
    #[test]
    fn every_kept_detail_and_picture_tag_reaches_the_game_list() {
        for target in all().iter().filter(|t| t.writer == Writer::Gamelist) {
            let path = |slot: &MediaSlot| {
                let path = slot.path.replace("{folder}", "psx").replace("{dir}", "");
                path.replace("{stem}", "Voyage").replace("{ext}", &slot.formats[0])
            };
            let game = ExportGame {
                entry: "Voyage.chd".into(),
                fields: Field::ALL.iter().map(|&f| (f, sample(f).to_string())).collect(),
                media: target.media.iter().map(|slot| (slot.from[0], path(slot))).collect(),
                ..ExportGame::default()
            };
            let list = gamelist::render(target, "psx", &[&game], None).unwrap();
            let list = String::from_utf8(list).unwrap();
            for rule in target.fields.values() {
                let written = list.contains(&format!("<{}>", rule.name));
                assert_eq!(written, rule.file.is_none(), "{} {}", target.id, rule.name);
            }
            // ES-DE finds pictures by file name, so its list names none.
            let by_tag = target.fields.values().all(|rule| rule.name != "altemulator");
            for slot in &target.media {
                let written = list.contains(&format!("<{}>", slot.name));
                assert_eq!(written, by_tag, "{} {}", target.id, slot.name);
            }
        }
    }
}
