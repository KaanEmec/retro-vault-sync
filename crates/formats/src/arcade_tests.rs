use super::*;
use std::collections::BTreeSet;

/// The invented sets: a parent, a clone that shares two files with it, a BIOS set,
/// a device set and one CHD.
const SETS: &str = r#"<datafile><header><name>Invented</name><version>2</version></header>
<game name="orbitk" romof="orbbios">
  <description>Orbit Kite (World)</description>
  <rom name="shared1" size="1" crc="00000001"/>
  <rom name="shared2" size="2" crc="00000002"/>
  <rom name="parent.bin" size="3" crc="00000003"/>
  <rom name="boot.bin" merge="boot.bin" size="9" crc="00000009"/>
  <disk name="orbitk" sha1="aa"/>
  <device_ref name="orbsnd"/>
</game>
<game name="orbitkj" cloneof="orbitk" romof="orbitk">
  <description>Orbit Kite (Japan)</description>
  <rom name="shared1" merge="shared1" size="1" crc="00000001"/>
  <rom name="shared2" merge="shared2" size="2" crc="00000002"/>
  <rom name="japan.bin" size="4" crc="00000004"/>
  <rom name="boot.bin" merge="boot.bin" size="9" crc="00000009"/>
  <disk name="orbitk" merge="orbitk" sha1="aa"/>
  <device_ref name="orbsnd"/>
</game>
<game name="orbbios" isbios="yes"><description>Orbit BIOS</description>
  <rom name="boot.bin" size="9" crc="00000009"/></game>
<game name="orbsnd" isdevice="yes" runnable="no"><description>Orbit Sound</description>
  <rom name="sound.bin" size="5" crc="00000005"/></game>
</datafile>"#;

/// The same sets as an old DAT: no marks, no device references, clrmamepro text.
const OLD_SETS: &str = r#"clrmamepro ( name Old version 1 )
game ( name orbitk romof orbbios description "Orbit Kite"
  rom ( name shared1 size 1 crc 00000001 )
  rom ( name parent.bin size 3 crc 00000003 )
)
game ( name orbitkj cloneof orbitk romof orbitk description "Orbit Kite (J)"
  rom ( name shared1 size 1 crc 00000001 )
  rom ( name japan.bin size 4 crc 00000004 )
)
game ( name orbbios description "BIOS" rom ( name boot.bin size 9 crc 00000009 ) )
"#;

const STYLES: [Style; 4] = [Style::FullNonMerged, Style::NonMerged, Style::Split, Style::Merged];

fn sets() -> SetList {
    SetList::read(SETS.as_bytes()).unwrap()
}

fn entries(crcs: &[u32]) -> Vec<Entry> {
    // In the invented sets a file's size equals its CRC.
    let entry = |&crc: &u32| Entry { name: format!("{crc}"), size: crc.into(), crc32: crc };
    crcs.iter().map(entry).collect()
}

fn archives(needed: &Needed) -> Vec<(String, Why, Vec<String>)> {
    let archive = |a: &'_ Archive| {
        let mut roms: Vec<String> = a.roms.iter().map(|r| r.name.clone()).collect();
        roms.sort();
        (a.set.clone(), a.why, roms)
    };
    needed.archives.iter().map(archive).collect()
}

#[test]
fn the_files_of_a_clone_are_the_same_in_all_four_styles() {
    let list = sets();
    let files = |style| {
        let needed = list.needed_files("orbitkj", style).unwrap();
        let roms = needed.archives.iter().flat_map(|a| &a.roms).map(|r| r.crc32.unwrap());
        let disks: Vec<String> = needed.disks.iter().map(|d| d.path.clone()).collect();
        (roms.collect::<BTreeSet<u32>>(), disks)
    };
    for style in STYLES {
        assert_eq!(
            files(style),
            (BTreeSet::from([1, 2, 4, 5, 9]), vec!["orbitk/orbitk.chd".into()])
        );
    }
}

#[test]
fn each_style_places_the_files_in_its_own_archives() {
    let list = sets();
    let needed = |style| archives(&list.needed_files("orbitkj", style).unwrap());
    let zip = |set: &str, why, roms: &[&str]| {
        (set.to_string(), why, roms.iter().map(|r| r.to_string()).collect::<Vec<_>>())
    };
    let everything = ["boot.bin", "japan.bin", "shared1", "shared2", "sound.bin"];
    assert_eq!(needed(Style::FullNonMerged), [zip("orbitkj", Why::Game, &everything)]);
    assert_eq!(
        needed(Style::NonMerged),
        [zip("orbitkj", Why::Game, &everything[1..]), zip("orbbios", Why::Bios, &["boot.bin"])]
    );
    assert_eq!(
        needed(Style::Split),
        [
            zip("orbitkj", Why::Game, &["japan.bin"]),
            zip("orbitk", Why::Parent, &["shared1", "shared2"]),
            zip("orbbios", Why::Bios, &["boot.bin"]),
            zip("orbsnd", Why::Device, &["sound.bin"]),
        ]
    );
    assert_eq!(
        needed(Style::Merged),
        [
            zip("orbitk", Why::Game, &["japan.bin", "shared1", "shared2"]),
            zip("orbbios", Why::Bios, &["boot.bin"]),
            zip("orbsnd", Why::Device, &["sound.bin"]),
        ]
    );
}

#[test]
fn bios_and_device_sets_never_count_as_games() {
    let list = sets();
    assert_eq!(list.kind("orbitk"), Some(Kind::Game));
    assert_eq!(list.kind("orbitkj"), Some(Kind::Game));
    assert_eq!(list.kind("orbbios"), Some(Kind::Bios));
    assert_eq!(list.kind("orbsnd"), Some(Kind::Device));
    // A DAT that marks nothing: `romof` tells.
    let old = SetList::read(OLD_SETS.as_bytes()).unwrap();
    assert_eq!(old.kind("orbbios"), Some(Kind::Bios));
    assert_eq!(old.kind("orbitk"), Some(Kind::Game));
}

#[test]
fn a_dat_without_merge_marks_or_bios_entries_still_finds_parent_and_bios() {
    let old = SetList::read(OLD_SETS.as_bytes()).unwrap();
    let needed = old.needed_files("orbitkj", Style::Split).unwrap();
    let sets: Vec<_> =
        archives(&needed).into_iter().map(|(set, why, roms)| (set, why, roms.join(" "))).collect();
    let zip = |set: &str, why, roms: &str| (set.to_string(), why, roms.to_string());
    assert_eq!(
        sets,
        [
            zip("orbitkj", Why::Game, "japan.bin"),
            zip("orbitk", Why::Parent, "shared1"),
            zip("orbbios", Why::Bios, "boot.bin"),
        ]
    );
}

#[test]
fn an_archive_that_is_valid_for_two_versions_lists_both() {
    let lists = [SetList::read(OLD_SETS.as_bytes()).unwrap(), sets()];
    let found = identify(&lists, "orbitk", &entries(&[1, 2, 3]));
    let versions: Vec<_> = found.iter().map(|m| (m.list, m.style)).collect();
    assert_eq!(versions, [(0, Some(Style::NonMerged)), (1, Some(Style::NonMerged))]);
    assert_eq!(found[1].title, "Orbit Kite (World)");
}

#[test]
fn a_complete_set_ranks_before_an_incomplete_one() {
    let lists = [sets(), SetList::read(OLD_SETS.as_bytes()).unwrap()];
    let found = identify(&lists, "orbitk", &entries(&[1, 3]));
    assert_eq!((found[0].list, found[0].style), (1, Some(Style::NonMerged)));
    assert_eq!((found[1].style, found[1].present, found[1].expected), (None, 2, 3));
}

#[test]
fn the_style_of_an_archive_comes_from_its_members() {
    let list = [sets()];
    let style = |set, crcs: &[u32]| identify(&list, set, &entries(crcs))[0].style;
    assert_eq!(style("orbitkj", &[1, 2, 4, 5, 9]), Some(Style::FullNonMerged));
    assert_eq!(style("orbitkj", &[1, 2, 4, 5]), Some(Style::NonMerged));
    assert_eq!(style("orbitkj", &[4]), Some(Style::Split));
    assert_eq!(style("orbitk", &[1, 2, 3, 4]), Some(Style::Merged));
}

#[test]
fn an_archive_that_matches_nothing_is_unverified() {
    assert!(identify(&[sets()], "orbitk", &entries(&[77])).is_empty());
    assert!(identify(&[sets()], "nothing", &entries(&[1])).is_empty());
    assert!(identify(&[], "orbitk", &entries(&[1])).is_empty());
}

#[test]
fn a_parent_that_the_list_lacks_is_reported() {
    let text = r#"game ( name lonely cloneof gone romof gone description L
        rom ( name a merge a size 1 crc 00000001 ) )"#;
    let needed = SetList::read(text.as_bytes()).unwrap().needed_files("lonely", Style::Split);
    assert_eq!(needed.unwrap().unknown_sets, ["gone"]);
}

#[test]
fn set_names_that_would_leave_the_folder_and_loops_are_harmless() {
    let text = r#"game ( name "../evil" description E rom ( name a size 1 crc 00000001 ) )
        game ( name a cloneof b romof b description A disk ( name "../x" sha1 aa ) )
        game ( name b cloneof a romof a description B rom ( name r merge r size 1 crc 00000001 ) )"#;
    let list = SetList::read(text.as_bytes()).unwrap();
    assert_eq!(list.kind("../evil"), None);
    for style in STYLES {
        assert!(list.needed_files("a", style).unwrap().disks.is_empty());
        assert!(list.needed_files("b", style).is_some());
    }
}

#[test]
fn bios_and_device_names_are_known_without_a_list() {
    assert_eq!(known_dependency("awbios"), Some(Kind::Bios));
    assert_eq!(known_dependency("3c505"), Some(Kind::Device));
    assert_eq!(known_dependency("orbitk"), None);
}

#[test]
fn each_emulator_has_its_set_version_and_the_unknown_stay_unknown() {
    let version = |product, emulator| set_version(product, emulator).map(|v| v.version);
    assert_eq!(version("retroarch", "libretro/mame2003"), Some("0.78"));
    assert_eq!(version("es-de", "libretro/mame2010"), Some("0.139"));
    assert_eq!(version("knulli", "libretro/mame0139"), Some("0.139"));
    assert_eq!(version("batocera", "libretro/mame"), Some("0.289"));
    assert_eq!(version("recalbox", "libretro/mame"), Some("0.278 0.287"));
    assert_eq!(version("es-de", "libretro/mame"), Some("the build's own"));
    assert_eq!(version("es-de", "model2emu"), None);
    assert!(set_version("retrobat", "libretro/mame078plus").unwrap().moving);
    assert!(!set_version("any", "libretro/mame2000").unwrap().moving);
}

#[test]
fn every_dat_is_named_with_its_licence_and_none_is_shipped() {
    let sources = include_str!("../../../data/SOURCES.md");
    for line in VERSIONS.lines().skip(1) {
        let cells: Vec<&str> = line.split('\t').collect();
        if cells[5].is_empty() {
            continue;
        }
        assert!(!cells[6].is_empty(), "no licence: {line}");
        let row = sources.lines().find(|l| l.contains(cells[5]));
        assert!(row.is_some_and(|row| row.contains("| no |")), "not in SOURCES.md: {}", cells[5]);
    }
}
