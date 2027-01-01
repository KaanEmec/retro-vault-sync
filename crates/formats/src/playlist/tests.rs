use super::*;

const SNES: &str = "Nintendo - Super Nintendo Entertainment System";

fn target(product: &str) -> Target {
    toml::from_str(&format!(
        "id = \"test\"\nname = \"Test\"\nproduct = \"{product}\"\nwriter = \"playlist\"\nruns_on = []\n\
         version = \"\"\nsources = []\nfolders = \"test\"\n[roms]\npath = \"ROMs/{{folder}}\""
    ))
    .unwrap()
}

fn game(entry: &str, title: &str) -> ExportGame {
    let fields = [(Field::Title, title.to_string())].into();
    ExportGame { entry: entry.into(), fields, ..ExportGame::default() }
}

/// Written twice, to check that the second time changes nothing.
fn write(product: &str, root: &str, games: &[ExportGame], existing: Option<&str>) -> String {
    let games: Vec<&ExportGame> = games.iter().collect();
    let render = |existing| render(&target(product), root, "snes", SNES, &games, existing).unwrap();
    let list = render(existing.map(str::as_bytes));
    assert_eq!(render(Some(&list)), list);
    String::from_utf8(list).unwrap()
}

#[test]
fn retroarch_write_gives_the_documented_playlist() {
    let otter = game("Star Otter (USA).sfc", "Star Otter (USA)");
    let expected = r#"{
  "version": "1.5",
  "default_core_path": "",
  "default_core_name": "",
  "label_display_mode": 0,
  "right_thumbnail_mode": 0,
  "left_thumbnail_mode": 0,
  "thumbnail_match_mode": 0,
  "sort_mode": 0,
  "items": [
    {
      "path": "/storage/emulated/0/ROMs/snes/Star Otter (USA).sfc",
      "label": "Star Otter (USA)",
      "core_path": "DETECT",
      "core_name": "DETECT",
      "crc32": "00000000|crc",
      "db_name": "Nintendo - Super Nintendo Entertainment System.lpl"
    }
  ]
}"#;
    assert_eq!(write("retroarch", "/storage/emulated/0/", &[otter], None), expected);
}

#[test]
fn retroarch_write_uses_the_devices_paths_and_not_ours() {
    let games = [game("Sea/Voyage.m3u", "Voyage & Tide"), game("Sea/Voyage.m3u", "Again")];
    let first = |root: &str| {
        let list = read(write("retroarch", root, &games, None).as_bytes()).unwrap();
        assert_eq!(list["items"].as_array().unwrap().len(), 1);
        list["items"][0]["path"].as_str().unwrap().to_string()
    };
    assert_eq!(first("/storage/1A2B-3C4D"), "/storage/1A2B-3C4D/ROMs/snes/Sea/Voyage.m3u");
    assert_eq!(first(r"R:\"), r"R:\ROMs\snes\Sea\Voyage.m3u");
    assert_eq!(first(r"C:\Games"), r"C:\Games\ROMs\snes\Sea\Voyage.m3u");
    assert_eq!(first(r"\\nas\games"), r"\\nas\games\ROMs\snes\Sea\Voyage.m3u");
}

#[test]
fn retroarch_write_keeps_what_only_the_playlist_has() {
    let old = r#"{ "version": "1.4", "default_core_name": "A", "view_sort_mode": 2, "items": [
 {"path": "c:/games/roms/SNES/otter.sfc", "label": "otter", "core_path": "a.dll", "core_name": "A", "crc32": "1A2B3C4D|crc", "db_name": "x.lpl", "entry_slot": 3},
 {"path": "C:\\Games\\snes\\pack.zip#Lamp Quest.sfc", "label": "Lamp Quest"},
 {"path": ""}, 7 ] }"#;
    let otter = [game("Otter.sfc", "Star Otter")];
    let new = write("retroarch", r"C:\Games", &otter, Some(old));
    let mut expected = read(old.as_bytes()).unwrap();
    expected["items"][0]["label"] = json!("Star Otter");
    expected["items"][0]["db_name"] = json!(format!("{SNES}.lpl"));
    assert_eq!(read(new.as_bytes()).unwrap(), expected);
}

#[test]
fn retroarch_write_without_news_leaves_the_file_as_it_is() {
    let old = format!(
        "\u{feff}{{\"items\":[{{\"label\":\"My name\",\"path\":\"/r/ROMs/snes/V.sfc\",\"db_name\":\"{SNES}.lpl\"}}]}}\r\n"
    );
    assert_eq!(write("retroarch", "/r", &[game("V.sfc", "")], Some(&old)), old);
    // Only a new item needs the file name as its label.
    let new = write("retroarch", "/r", &[game("Sea/V.2.sfc", "")], None);
    assert!(new.contains(r#""label": "V.2""#));
}

#[test]
fn the_old_format_is_read_and_becomes_json() {
    let old = "/r/ROMs/snes/V.sfc\r\nVoyage\r\nDETECT\r\nDETECT\r\n00000000|crc\r\nx.lpl\r\n\
               default_core_path = \"/cores/a.so\"\r\ndefault_core_name = \"1\"\r\n\
               label_display_mode = \"3\"\r\nthumbnail_mode = \"4|2\"\r\nsort_mode = \"0\"\r\n";
    let list = read(old.as_bytes()).unwrap();
    assert_eq!(list["default_core_path"], "/cores/a.so");
    assert_eq!(list["default_core_name"], "1");
    assert_eq!(list["label_display_mode"], 3);
    assert_eq!(
        (&list["right_thumbnail_mode"], &list["left_thumbnail_mode"]),
        (&json!(4), &json!(2))
    );
    let item = json!({"path": "/r/ROMs/snes/V.sfc", "label": "Voyage", "core_path": "DETECT",
        "core_name": "DETECT", "crc32": "00000000|crc", "db_name": "x.lpl"});
    assert_eq!(list["items"], json!([item]));

    let new = write("retroarch", "/r", &[game("Lamp.sfc", "Lamp")], Some(old));
    let new = read(new.as_bytes()).unwrap();
    assert_eq!(new["items"][0], item);
    assert_eq!(new["items"][1]["label"], "Lamp");
}

#[test]
fn a_file_that_is_no_playlist_is_an_error() {
    let read = |bytes: &[u8]| read(bytes).unwrap_err();
    assert!(matches!(read(b"#RZIPv\x01#abc"), PlaylistError::Compressed));
    assert!(matches!(read(b"{\"items\": ["), PlaylistError::Json(_)));
    assert!(matches!(read(b"{\"items\": 1}"), PlaylistError::NotAPlaylist));
    assert!(matches!(read(b"[]"), PlaylistError::NotAPlaylist));
    assert!(matches!(read(b"one\ntwo\nthree\nfour\nfive\nsix\n"), PlaylistError::NotAPlaylist));
    assert!(matches!(read(b"{\"\xe9\": 1}"), PlaylistError::Encoding));
}

#[test]
fn a_picture_is_named_after_the_label_with_replaced_characters() {
    assert_eq!(thumbnail_name("Star Otter & Friends"), "Star Otter _ Friends");
    assert_eq!(thumbnail_name("A&*/:`\"<>?\\|B's, É!"), "A___________B's, É!");
    // Two labels can share one picture.
    assert_eq!(thumbnail_name("A&B"), thumbnail_name("A?B"));
}

#[test]
fn retroarch_family_lakka_paths_are_below_storage() {
    let list = write("lakka", "/storage", &[game("V.sfc", "V")], None);
    assert!(list.contains(r#""path": "/storage/ROMs/snes/V.sfc""#));
}

#[test]
fn retroarch_family_ludo_lists_are_tab_separated() {
    let games = [game("V.sfc", "Voyage"), game("L.sfc", "Lamp \"Quest\"\t2")];
    let old = "/r/ROMs/snes/V.sfc\tvoyage\t1a2b3c4d\n/r/other.sfc\tOther\t0\n";
    let expected = "/r/ROMs/snes/V.sfc\tVoyage\t1a2b3c4d\n/r/other.sfc\tOther\t0\n\
                    /r/ROMs/snes/L.sfc\t\"Lamp \"\"Quest\"\" 2\"\t0\n";
    assert_eq!(write("ludo", "/r", &games, Some(old)), expected);
    let broken = render(&target("ludo"), "/r", "snes", SNES, &[], Some(b"no tabs"));
    assert!(matches!(broken, Err(PlaylistError::NotAPlaylist)));
}

#[test]
fn ludo_finds_pictures_by_the_name_with_its_quotes() {
    // `scrubIllegalChars` in Ludo's `thumbnail.go`.
    assert_eq!(ludo_thumbnail_name("A&B*C/D:E`F<G>H?I|J\"K\\L"), "A_B_C_D_E_F_G_H_I_J\"K\\L");
}
