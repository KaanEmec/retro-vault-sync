//! Where each product keeps its games, lists and settings. Most of it comes from the rule file.

use crate::{rules, systems};
use std::path::{Path, PathBuf};

pub(super) struct Layout {
    /// The export root of the product. For RetroPie this is the home folder.
    pub home: PathBuf,
    /// The root of the whole card, where `/opt` and `/etc` are. RetroPie only.
    pub disk: Option<PathBuf>,
    /// Folders below `home` that may hold system folders. The first is the product's own.
    pub roms: Vec<String>,
    /// The only system folder to read.
    pub only: Option<String>,
    /// List file in the system folder.
    pub list: &'static str,
    /// Other places of the list, relative to `home` or `disk`, in the order the program looks.
    pub other_lists: Vec<(PathBuf, String)>,
    pub pending: Vec<String>,
    pub bios: Option<PathBuf>,
    /// Saved games lie beside the games.
    pub saves_beside: bool,
    pub folders: Option<&'static systems::FolderSet>,
}

/// Game folders besides the one in the rule file: a second card, a USB drive or a copy of the
/// whole share.
fn other_roms(product: &str) -> &'static [&'static str] {
    match product {
        "arkos" | "darkos" => &["roms", "roms2"],
        "amberelec" | "emuelec" => &["roms"],
        "rocknix" => &["games-internal/roms"],
        _ => &[],
    }
}

/// The home folder of a Pi card that was chosen as a whole, and how many users have one.
fn pi_home(root: &Path) -> (PathBuf, usize) {
    if root.join("RetroPie/roms").is_dir() {
        return (root.to_path_buf(), 1);
    }
    let users = super::files::sorted(&root.join("home"));
    let homes: Vec<PathBuf> = users
        .iter()
        .map(|user| root.join("home").join(user))
        .filter(|home| home.join("RetroPie/roms").is_dir())
        .collect();
    (homes.first().cloned().unwrap_or_else(|| root.to_path_buf()), homes.len())
}

impl Layout {
    /// Also returns the number of RetroPie users found.
    pub fn of(product: &str, root: &Path) -> (Layout, usize) {
        // Classic EmulationStation has no rule file, as nothing is exported to it.
        let rule = rules::get(match product {
            "emulationstation" => "retropie",
            // Its versions differ in the lists only.
            "recalbox" => "recalbox-10.1",
            id => id,
        });
        let retropie = matches!(product, "retropie" | "emulationstation");
        let (home, users) = match retropie {
            true => pi_home(root),
            false => (root.to_path_buf(), 1),
        };
        let disk = retropie.then(|| {
            let holds = |folder: &&Path| folder.join("opt/retropie").is_dir();
            home.ancestors().take(3).find(holds).unwrap_or(&home).to_path_buf()
        });

        let template = rule.map_or("roms/{folder}", |rule| rule.roms.path.as_str());
        let own = template.strip_suffix("{folder}").unwrap_or_default().trim_end_matches('/');
        let mut roms = vec![own.to_string()];
        roms.extend(other_roms(product).iter().map(|r| r.to_string()));
        if product == "emulationstation" {
            roms = vec!["roms".into()];
        }
        // A share's `roms` folder can be chosen alone, as on a drive of games.
        if product == "recalbox" && !home.join(own).is_dir() {
            roms = vec![String::new()];
        }

        let mut other_lists = Vec::new();
        for list in rule.iter().flat_map(|rule| &rule.lists) {
            if !list.starts_with(template) {
                other_lists.push((home.clone(), list.clone()));
            }
        }
        if let Some(disk) = &disk {
            for place in ["opt/retropie/configs/all", "etc"] {
                let list = format!("{place}/emulationstation/gamelists/{{folder}}/gamelist.xml");
                other_lists.push((disk.clone(), list));
            }
        }
        let layout = Layout {
            disk,
            roms,
            only: None,
            list: "gamelist.xml",
            other_lists,
            pending: rule.map_or_else(Vec::new, |rule| rule.pending_edits.clone()),
            bios: rule.and_then(|rule| rule.bios.as_ref()).map(|bios| home.join(bios)),
            saves_beside: rule.is_some_and(|rule| {
                rule.saves.iter().any(|saves| saves == template) && product != "emulationstation"
            }),
            folders: systems::folders(rule.map_or("retropie", |rule| &rule.folders)),
            home,
        };
        (layout, users)
    }

    /// The system folders lie directly in `root`, or it is one of them.
    pub fn for_copy(&mut self, root: &Path) {
        self.home = root.to_path_buf();
        self.roms = vec![String::new()];
        self.bios = Some(root.join("bios"));
        if root.join(self.list).is_file()
            && let (Some(parent), Some(name)) = (root.parent(), root.file_name())
        {
            self.home = parent.to_path_buf();
            self.only = Some(name.to_string_lossy().into_owned());
            self.bios = None;
        }
    }

    /// Where `~` leads in a list.
    pub fn tilde(&self, product: &str) -> PathBuf {
        match product {
            "batocera" | "knulli" => self.home.join("system"),
            _ => self.home.clone(),
        }
    }
}
