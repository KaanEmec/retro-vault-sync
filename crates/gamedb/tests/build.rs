use std::fs;
use std::path::Path;

use gamedb::{Error, build, compress, sha256};
use rusqlite::Connection;

fn write(folder: &Path, file: &str, content: &[u8]) {
    let path = folder.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn dat(name: &str, game: &str) -> Vec<u8> {
    format!(
        "<datafile><header><name>{name}</name><version>1</version></header><surprise/>
         <game name=\"{game}\"><url>https://example.invalid/get</url><rom name=\"a\" size=\"1\" crc=\"00000001\"/></game>
         </datafile>"
    )
    .into_bytes()
}

/// One invented list of every kind, one of them zipped as a daily pack is.
fn lists(folder: &Path) {
    write(folder, "redump/psx.dat", &dat("Sony - PlayStation", "Comet Quest (USA)"));
    let mut zip = zip::ZipWriter::new(fs::File::create(folder.join("redump/ss.zip")).unwrap());
    zip.start_file("Sega - Saturn.dat", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut zip, &dat("Sega - Saturn", "Nebula (Japan)")).unwrap();
    zip.finish().unwrap();
    let headered = dat("Nintendo - Nintendo Entertainment System (Headered)", "Star Hopper (USA)");
    write(folder, "no-intro/nes.dat", &headered);
    write(folder, "no-intro/new.dat", &dat("Nobody - Knows This", "Lost (USA)"));
    write(
        folder,
        "mame/snes.xml",
        br#"<softwarelist name="snes" description="Cartridges"><software name="hop"><description>Hop (Europe)</description>
            <part name="c"><dataarea name="rom"><rom name="h" size="2" crc="00000002"/></dataarea></part></software></softwarelist>"#,
    );
    write(folder, "mame/version.txt", b"mame9999\n");
}

fn column<T: rusqlite::types::FromSql>(db: &Connection, sql: &str) -> Vec<T> {
    let mut query = db.prepare(sql).unwrap();
    query.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
}

#[test]
fn the_same_lists_give_the_same_bytes() {
    let folder = tempfile::tempdir().unwrap();
    lists(&folder.path().join("in"));
    let digests: Vec<(String, String)> = ["a", "b"]
        .iter()
        .map(|run| {
            let database = folder.path().join(run);
            let compressed = folder.path().join(format!("{run}.gz"));
            build(&folder.path().join("in"), &database).unwrap();
            compress(&database, &compressed).unwrap();
            (sha256(&database).unwrap(), sha256(&compressed).unwrap())
        })
        .collect();
    assert_eq!(digests[0], digests[1]);
}

#[test]
fn every_list_keeps_its_console_version_and_the_terms_that_allow_passing_it_on() {
    let folder = tempfile::tempdir().unwrap();
    lists(&folder.path().join("in"));
    let database = folder.path().join("games.sqlite");
    let summary = build(&folder.path().join("in"), &database).unwrap();
    assert_eq!(summary.lists, 4);
    assert_eq!(summary.skipped, ["no-intro: Nobody - Knows This"]);
    let games: Vec<_> = summary.games.iter().map(|(s, n)| (s.as_str(), *n)).collect();
    assert_eq!(games, [("nes", 1), ("psx", 1), ("saturn", 1), ("snes", 1)]);
    let db = Connection::open(&database).unwrap();
    let rows: Vec<String> =
        column(&db, "SELECT source || ' ' || name || ' ' || version FROM lists ORDER BY id");
    assert_eq!(rows[0], "mame snes mame9999");
    let notices: Vec<String> = column(&db, "SELECT notice FROM lists");
    assert!(notices.iter().all(|n| n.len() > 20), "{notices:?}");
}

#[test]
fn the_database_holds_names_and_fingerprints_and_nothing_else() {
    let folder = tempfile::tempdir().unwrap();
    lists(&folder.path().join("in"));
    let database = folder.path().join("games.sqlite");
    build(&folder.path().join("in"), &database).unwrap();
    let db = Connection::open(&database).unwrap();
    let columns: Vec<String> = column(
        &db,
        "SELECT t.name || ':' || group_concat(c.name, ',') FROM sqlite_schema t, pragma_table_info(t.name) c
         WHERE t.type = 'table' GROUP BY t.name ORDER BY t.name",
    );
    assert_eq!(
        columns,
        [
            "entries:id,list_id,name,title,region,revision,serial,parent,name_key",
            "files:entry_id,size,crc32,md5,sha1,sheet,bad",
            "lists:id,source,name,version,date,notice,system",
            "serials:serial,entry_id",
        ]
    );
    assert!(!fs::read(&database).unwrap().windows(15).any(|w| w == b"example.invalid"));
}

#[test]
fn a_bad_list_or_a_source_without_terms_stops_the_build_and_keeps_the_old_database() {
    let folder = tempfile::tempdir().unwrap();
    let input = folder.path().join("in");
    let database = folder.path().join("games.sqlite");
    fs::write(&database, b"old").unwrap();
    write(&input, "redump/bomb.dat", br#"<!DOCTYPE datafile [<!ENTITY a "aa">]><datafile/>"#);
    assert!(matches!(build(&input, &database), Err(Error::List(..))));
    fs::remove_dir_all(&input).unwrap();
    write(&input, "tosec/x.dat", &dat("Sony - PlayStation", "X"));
    assert!(matches!(build(&input, &database), Err(Error::NoTerms(_))));
    assert_eq!(fs::read(&database).unwrap(), b"old");
}

#[test]
fn every_console_in_the_list_table_is_one_the_vault_knows() {
    let systems: Vec<&str> = include_str!("../../../data/systems.tsv")
        .lines()
        .filter_map(|l| l.split('\t').next())
        .collect();
    for line in include_str!("../../../data/gamedb/lists.tsv").lines().skip(1) {
        let system = line.split('\t').nth(2).unwrap();
        assert!(systems.contains(&system), "{line}");
    }
}
