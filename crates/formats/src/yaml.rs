//! YAML files, loaded with a limit. The library copies what an alias stands for each time, so a few
//! lines can ask for more memory than the computer has.

use std::collections::HashMap;
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::{ScanError, Yaml, YamlLoader};

/// Values plus their characters, with every alias written out. Real settings have some thousands.
const MAX_SIZE: usize = 1_000_000;
/// Loading, copying and dropping go through nested values by recursion.
const MAX_DEPTH: usize = 64;

/// The first document of a file, `BadValue` when there is none. The error says why it can't be used.
pub(crate) fn load(text: &str) -> Result<Yaml, String> {
    let text = text.trim_start_matches('\u{feff}');
    check(text)?;
    let documents = YamlLoader::load_from_str(text).map_err(|problem| reason(&problem))?;
    Ok(documents.into_iter().next().unwrap_or(Yaml::BadValue))
}

#[derive(Clone, Copy)]
struct Node {
    anchor: usize,
    size: usize,
    /// Levels below it.
    depth: usize,
}

/// Counts what the loader would hold, without holding it.
fn check(text: &str) -> Result<(), String> {
    let mut parser = Parser::new_from_str(text);
    let mut open: Vec<Node> = Vec::new();
    let mut anchors: HashMap<usize, Node> = HashMap::new();
    let mut held = 0;
    loop {
        let (event, _) = parser.next_token().map_err(|problem| reason(&problem))?;
        let node = match event {
            Event::StreamEnd => return Ok(()),
            Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _) => {
                open.push(Node { anchor, size: 1, depth: 1 });
                None
            }
            Event::SequenceEnd | Event::MappingEnd => open.pop(),
            Event::Scalar(text, _, anchor, _) => {
                Some(Node { anchor, size: 1 + text.len(), depth: 0 })
            }
            // An alias inside its own anchor stands for nothing yet.
            Event::Alias(id) => Some(match anchors.get(&id) {
                Some(node) => Node { anchor: 0, ..*node },
                None => Node { anchor: 0, size: 1, depth: 0 },
            }),
            _ => None,
        };
        let mut depth = open.len();
        if let Some(node) = node {
            depth += node.depth;
            // The loader keeps a copy of every value with an anchor.
            held += node.size;
            if node.anchor > 0 {
                held += node.size;
                anchors.insert(node.anchor, node);
            }
            if let Some(parent) = open.last_mut() {
                parent.size += node.size;
                parent.depth = parent.depth.max(node.depth + 1);
            }
        }
        if held > MAX_SIZE || depth > MAX_DEPTH {
            return Err("it is too large or too deeply nested for a settings file, \
                        with its aliases written out"
                .into());
        }
    }
}

fn reason(problem: &ScanError) -> String {
    match problem.info().strip_suffix(": duplicated key in mapping") {
        // The library writes the key as `String("scan")`.
        Some(key) => {
            let key = key.split_once('(').map_or(key, |(_, key)| key.trim_end_matches(')'));
            format!("it has {} twice in one place", key.trim_matches('"'))
        }
        None => problem.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_with_aliases_are_read() {
        let read = load("\u{feff}a: &x [1, two]\nb: *x\nc: {d: *x}\n").unwrap();
        assert_eq!(read["b"], read["a"]);
        assert_eq!(read["c"]["d"][1].as_str(), Some("two"));
        assert_eq!(load("# nothing\n"), Ok(Yaml::BadValue));
        assert_eq!(load("a: 1\n---\nb: 2\n").unwrap()["a"].as_i64(), Some(1));
    }

    #[test]
    fn a_small_file_that_grows_without_end_is_refused() {
        let ten = |name: &str| vec![format!("*{name}"); 10].join(", ");
        let mut levels = "a0: &a0 [x]\n".to_string();
        for level in 1..60 {
            levels += &format!("a{level}: &a{level} [{}]\n", ten(&format!("a{}", level - 1)));
        }
        // One long text, and no alias inside another.
        let long = format!("a: &a {}\nb: [{}]\n", "x".repeat(20_000), vec!["*a"; 100].join(", "));
        // Every anchor keeps a copy of all that is in it.
        let kept = format!("{}{}\n", (0..60).map(|n| format!("&a{n} [")).collect::<String>(), {
            "x".repeat(20_000) + &"]".repeat(60)
        });
        for text in [levels, long, kept] {
            assert!(text.len() < 32_000);
            assert!(load(&text).unwrap_err().contains("too large"));
        }
    }

    #[test]
    fn a_file_that_is_nested_too_deeply_is_refused() {
        let mut chain = "a0: &a0 [x]\n".to_string();
        for level in 1..100 {
            chain += &format!("a{level}: &a{level} [*a{}]\n", level - 1);
        }
        for text in [format!("{}x", "- ".repeat(50_000)), "[".repeat(200), chain] {
            assert!(load(&text).unwrap_err().contains("too deeply nested"));
        }
    }

    #[test]
    fn a_key_that_is_there_twice_is_named_in_plain_words() {
        for (text, key) in [("scan: 1\nscan: 2\n", "scan"), ("64: a\n64: b\n", "64")] {
            assert_eq!(load(text), Err(format!("it has {key} twice in one place")));
        }
    }
}
