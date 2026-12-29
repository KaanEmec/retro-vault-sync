use super::*;

const LINUX: &str = include_str!("../../../../data/rules/es-de-linux.toml");

fn mistake(from: &str, to: &str) -> String {
    assert!(LINUX.contains(from), "{from} is not in the file");
    let text = LINUX.replacen(from, to, 1);
    Target::parse("es-de-linux", &text).unwrap_err().to_string()
}

#[test]
fn every_rule_file_loads() {
    assert!(!all().is_empty());
    assert!(get("es-de-linux").is_some());
    assert!(get("no-such-target").is_none());
}

#[test]
fn a_mistake_names_the_file_and_the_problem() {
    for (from, to, problem) in [
        ("version =", "versoin =", "versoin"),
        ("discs = ", "disks = ", "disks"),
        ("id = \"es-de-linux\"", "id = \"es-de\"", "id is"),
        ("steps = [", "steps = [\"a\", \"b\", \"c\", ", "more than three steps"),
        ("\"map\", ", "", "map needs either a slot"),
        ("ROMs/{folder}", "ROMs/{foldr}", "{foldr}"),
        ("ROMs/{folder}", "/ROMs/{folder}", "must be relative"),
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
