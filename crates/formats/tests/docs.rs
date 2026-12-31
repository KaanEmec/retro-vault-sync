//! The public pages. The device pages are made from the rule files, so they can't drift:
//! `UPDATE_DOCS=1 cargo test -p formats --test docs` writes them again.

use formats::rules::{self, Target, Writer};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: &str = "<!-- Made from data/rules/. Don't edit. \
                      Run: UPDATE_DOCS=1 cargo test -p formats --test docs -->\n";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// File name and title of the page a target belongs on. It follows from the rule file, so a
/// new target lands on a page without a change here.
fn family(target: &Target) -> (&'static str, &'static str) {
    let card = target.runs_on.iter().any(|host| host == "card");
    match target.writer {
        _ if target.runs_on.iter().any(|host| host == "server") => ("servers", "Servers"),
        Writer::Gamelist if card => ("emulationstation-firmware", "EmulationStation firmware"),
        Writer::Gamelist => ("es-frontends", "EmulationStation frontends on computers and phones"),
        Writer::Playlist => ("playlists", "Players with playlists"),
        Writer::ImgsFolder => ("handheld-firmware", "Handheld firmware with picture folders"),
        Writer::Minui => ("minui", "MinUI and its relatives"),
        Writer::Muos => ("muos", "muOS"),
        Writer::Hyperspin | Writer::Retrofe => ("cabinets", "Launchers for arcade cabinets"),
        Writer::Folders if target.product == "hyperspin-2" => {
            ("cabinets", "Launchers for arcade cabinets")
        }
        Writer::Folders => ("folders", "Plain folders"),
        Writer::SteamRomManager => ("steam", "Steam"),
        Writer::Launchbox => ("launchbox", "LaunchBox"),
        Writer::AttractMode => ("attract-mode", "Attract-Mode"),
        Writer::Pegasus => ("pegasus", "Pegasus"),
    }
}

fn hosts(target: &Target) -> String {
    let name = |host: &String| match host.as_str() {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        "android" => "Android",
        "card" => "a device's card or drive",
        "server" => "a server",
        other => panic!("no name for the host {other}"),
    };
    target.runs_on.iter().map(name).collect::<Vec<_>>().join(", ")
}

fn tried(target: &Target) -> String {
    match &target.tried {
        None => "Not tried".into(),
        Some(t) => format!("Tried: version {} on {}, {}", t.version, t.device, t.date),
    }
}

/// The heading's link target, as Markdown viewers make it.
fn anchor(heading: &str) -> String {
    let kept = |c: &char| c.is_alphanumeric() || [' ', '-', '_'].contains(c);
    heading.trim().to_lowercase().chars().filter(kept).collect::<String>().replace(' ', "-")
}

fn list(page: &mut String, heading: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    page.push_str(&format!("\n### {heading}\n\n"));
    items.iter().for_each(|item| page.push_str(&format!("- {item}\n")));
}

fn section(target: &Target) -> String {
    let id = &target.id;
    let mut page = format!(
        "\n## {}\n\n{}. Runs on: {}. Rules taken from version: {}. \
         [Rule file](../../data/rules/{id}.toml).\n",
        target.name,
        tried(target),
        hosts(target),
        target.version,
    );
    list(&mut page, "Before you export", &target.before);
    list(&mut page, "After the export", &target.steps);
    list(&mut page, "After new titles", &target.list_steps);
    if target.steps.is_empty() && target.list_steps.is_empty() {
        page.push_str("\n### After the export\n\nThe rules name no step for this target.\n");
    }
    list(&mut page, "Games not showing up?", &target.help);
    let lists = &target.game_lists;
    let game_lists = match (&lists.path, &lists.none) {
        (Some(path), _) => format!("Each one goes to `{path}`, with the games that are there."),
        (None, why) => why.clone().unwrap_or_default(),
    };
    page.push_str(&format!("\n### Game lists\n\n{game_lists}\n"));
    list(&mut page, "Not established", &target.not_established);
    page
}

/// Every generated page, by its path from the repository root.
fn pages() -> BTreeMap<String, String> {
    let mut targets: Vec<&Target> = rules::all().iter().collect();
    targets.sort_by_key(|t| (family(t), t.name.to_lowercase()));
    let count = match targets.iter().filter(|t| t.tried.is_some()).count() {
        0 => "None of them has".into(),
        n => format!("{n} of them have"),
    };

    let mut overview = format!(
        "{HEADER}\n# Supported devices and frontends\n\n\
         The app has rules to export to {} targets. {count} been tried on the real \
         thing. A target that is not tried follows the public sources in its rule file, and \
         nobody has checked it on a device. Select a name for the steps left to you.\n",
        targets.len(),
    );
    let mut pages = BTreeMap::new();
    let mut current = "";
    for target in targets {
        let (file, title) = family(target);
        if file != current {
            current = file;
            overview.push_str(&format!(
                "\n## [{title}](devices/{file}.md)\n\n\
                 | Target | Runs on | Rules from version | Tried |\n| --- | --- | --- | --- |\n"
            ));
        }
        overview.push_str(&format!(
            "| [{}](devices/{file}.md#{}) | {} | {} | {} |\n",
            target.name,
            anchor(&target.name),
            hosts(target),
            target.version,
            tried(target),
        ));
        pages
            .entry(format!("docs/devices/{file}.md"))
            .or_insert_with(|| {
                format!("{HEADER}\n# {title}\n\n[All supported devices](../devices.md)\n")
            })
            .push_str(&section(target));
    }
    pages.insert("docs/devices.md".into(), overview);
    pages
}

/// The Markdown files in a folder and below, or the file itself.
fn markdown(path: &Path, found: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            markdown(&entry.unwrap().path(), found);
        }
    } else if path.extension().is_some_and(|e| e == "md") {
        found.push(path.into());
    }
}

fn page_path(file: &Path) -> String {
    format!("docs/devices/{}", file.file_name().unwrap().to_string_lossy())
}

#[test]
fn the_device_pages_equal_the_rule_files() {
    let pages = pages();
    let mut written = Vec::new();
    markdown(&root().join("docs/devices"), &mut written);
    if std::env::var_os("UPDATE_DOCS").is_some() {
        fs::create_dir_all(root().join("docs/devices")).unwrap();
        for (path, text) in &pages {
            fs::write(root().join(path), text).unwrap();
        }
        let left_over = written.iter().filter(|old| !pages.contains_key(&page_path(old)));
        left_over.for_each(|old| fs::remove_file(old).unwrap());
        return;
    }
    let again = "run UPDATE_DOCS=1 cargo test -p formats --test docs";
    for (path, text) in &pages {
        let on_disk = fs::read_to_string(root().join(path)).unwrap_or_default();
        assert_eq!(&on_disk.replace("\r\n", "\n"), text, "{path} is out of date: {again}");
    }
    for old in written {
        let path = page_path(&old);
        assert!(pages.contains_key(&path), "{path} is left over: {again}");
    }
}

/// The targets of the inline links, without web addresses.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("](")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(link, _)| link))
        .filter(|link| !link.starts_with("https://") && !link.starts_with("http://"))
}

#[test]
fn every_relative_link_on_the_pages_resolves() {
    let mut files = Vec::new();
    for start in ["README.md", "docs", "data"] {
        markdown(&root().join(start), &mut files);
    }
    let mut broken = Vec::new();
    for file in &files {
        for link in links(&fs::read_to_string(file).unwrap()) {
            let (path, heading) = link.split_once('#').unwrap_or((link, ""));
            let target = match path {
                "" => file.clone(),
                _ => file.parent().unwrap().join(path),
            };
            let found = target.exists()
                && (heading.is_empty()
                    || fs::read_to_string(&target).unwrap_or_default().lines().any(|line| {
                        line.starts_with('#') && anchor(line.trim_start_matches('#')) == heading
                    }));
            if !found {
                broken.push(format!("{}: {link}", file.display()));
            }
        }
    }
    assert!(files.len() > 3, "the pages are missing");
    assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}
