//! The commands without a window, with a real vault in a temporary folder and invented games.

mod arcade;
mod copying;
mod database;
mod end_to_end;
mod folders;
mod game_lists;
mod library;
mod shapes;
mod vault;
mod wizard;

use crate::import::{ImportChoices, ImportPlan, ScanRequest, scan_source, start_import};
use crate::library::{GameQuery, SortKey};
use crate::operations::{Operation, operations};
use crate::state::{App, Folders, lock};
use engine::catalog::operations::OperationState;
use fixtures::{layout_a, png, rom, tree};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// One test opens a program that the whole computer sees as RetroArch. The others that write for
/// RetroArch, which refuses while it is open, wait for each other.
pub fn one_with_retroarch() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    lock(&ONE)
}

/// Runs at an event, inside the work that sends it.
type Hook = Box<dyn Fn(&App, &str, &Value) + Send>;

pub struct Desk {
    pub dir: TempDir,
    pub app: Arc<App>,
    events: Arc<Mutex<Vec<(String, Value)>>>,
    hook: Arc<Mutex<Option<Hook>>>,
}

impl Desk {
    /// The app after its first start.
    pub fn new() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let place = |name: &str| dir.path().join("app").join(name);
        let folders = Folders { config: place("config"), data: place("data"), logs: place("logs") };
        let events = Arc::new(Mutex::new(Vec::new()));
        let hook: Arc<Mutex<Option<Hook>>> = Arc::default();
        let itself: Arc<OnceLock<Weak<App>>> = Arc::default();
        let (log, run, of) = (events.clone(), hook.clone(), itself.clone());
        let app = Arc::new(App::new(folders, move |name, payload| {
            lock(&log).push((name.to_string(), payload.clone()));
            // Out of its place while it runs, so that the events it sends don't wait for it.
            let Some(hook) = lock(&run).take() else { return };
            if let Some(app) = of.get().and_then(Weak::upgrade) {
                hook(&app, name, &payload);
            }
            lock(&run).get_or_insert(hook);
        }));
        itself.set(Arc::downgrade(&app)).unwrap();
        Desk { dir, app, events, hook }
    }

    /// Runs `hook` at every event from now on.
    pub fn on_event(&self, hook: impl Fn(&App, &str, &Value) + Send + 'static) {
        *lock(&self.hook) = Some(Box::new(hook));
    }

    /// With the small library of [`library`] imported.
    pub fn with_games() -> Desk {
        let desk = Desk::new();
        library(&desk.path("source"));
        desk.import("source", Some("vault"));
        desk
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn scan(&self, source: &str) -> ImportPlan {
        scan_source(&self.app, request(&self.path(source))).unwrap()
    }

    /// Scans, starts and waits for the end.
    pub fn import(&self, source: &str, new_vault: Option<&str>) -> Operation {
        let plan = self.scan(source);
        let choices =
            ImportChoices { new_vault_path: new_vault.map(|name| self.path(name)), ..plan.choices };
        let started = start_import(&self.app, plan.scan_id, choices).unwrap();
        self.finished(started.id)
    }

    /// Waits until nothing is copied and no file is read in the background.
    pub fn finished(&self, id: i64) -> Operation {
        self.wait(|| !self.app.is_copying());
        sleep(Duration::from_millis(50));
        self.wait(|| !self.app.hashing.is_running());
        operations(&self.app).unwrap().into_iter().find(|one| one.id == id).unwrap()
    }

    pub fn wait(&self, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(20), "it takes too long");
            sleep(Duration::from_millis(5));
        }
    }

    pub fn events(&self, name: &str) -> Vec<Value> {
        let events = lock(&self.events);
        events.iter().filter(|(event, _)| event == name).map(|(_, value)| value.clone()).collect()
    }

    pub fn event_names(&self) -> Vec<String> {
        lock(&self.events).iter().map(|(name, _)| name.clone()).collect()
    }
}

/// ES-DE with a PlayStation game on two discs, its covers, and two small games.
pub fn library(root: &Path) {
    layout_a(root);
    tree(
        root,
        &[
            ("ROMs/gba/Orbit (USA).gba", &rom::gba(1)),
            ("ROMs/gba/Kite (Europe).gba", &rom::gba(2)),
            ("ES-DE/downloaded_media/gba/covers/Orbit (USA).png", &png(600, 800, [90, 20, 40])),
            ("ES-DE/downloaded_media/gba/screenshots/Orbit (USA).png", &png(240, 160, [1, 2, 3])),
        ],
    );
}

pub fn request(path: &Path) -> ScanRequest {
    ScanRequest { path: path.into(), media_path: None, folders: Default::default() }
}

pub fn every_game() -> GameQuery {
    GameQuery {
        text: String::new(),
        system: None,
        tag: None,
        favorites: false,
        region: None,
        status: None,
        missing_media: None,
        edited: false,
        import_id: None,
        sort: SortKey::Title,
        descending: false,
    }
}

pub fn is_done(operation: &Operation) {
    assert_eq!(operation.state, OperationState::Done, "{operation:?}");
}
