//! What the app holds while it runs. There is no window in here, so tests use it as it is.

use crate::error::{Result, refused};
use crate::export::Planned;
use crate::import::Scan;
use crate::operations::Copy;
use engine::progress::Progress;
use engine::reference::database_files::Prepared;
use engine::vault::Vault;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Events reach the window at most this often.
pub const EVENT_PAUSE: Duration = Duration::from_millis(250);

pub struct Folders {
    /// Remembered vaults.
    pub config: PathBuf,
    /// The game database, and the database files that the person added.
    pub data: PathBuf,
    pub logs: PathBuf,
}

/// Gives an event and its payload to the window.
type Sender = dyn Fn(&str, Value) + Send + Sync;

pub struct App {
    pub folders: Folders,
    send: Box<Sender>,
    pub open: Mutex<Open>,
    /// Scan, file check or rebuild: work that one screen waits for.
    pub task: Job,
    /// The game database. It needs no vault, so it goes on beside everything else.
    pub download: Job,
    /// Full fingerprints after an import. The person doesn't wait for it.
    pub hashing: Job,
    /// The import or export that runs.
    pub copying: Mutex<Option<Arc<Copy>>>,
    /// The source and the export that are under review.
    pub scan: Mutex<Option<Arc<Scan>>>,
    pub planned: Mutex<Option<Arc<Planned>>>,
    /// A database file that was read, until the person adds it.
    pub database_file: Mutex<Option<Prepared>>,
    /// Chosen during the first import. The new vault remembers it then.
    pub arcade_list: Mutex<Option<PathBuf>>,
    /// The vaults, by name, that wait for their copies of the databases that earlier versions
    /// kept in the app's data folder.
    pub old_databases: Mutex<Vec<crate::database::WaitingVault>>,
    /// Goes up when the library changes or another vault opens.
    pub changes: AtomicU64,
    /// Goes up when the vault closes, so that work begun with it can tell.
    pub vaults: AtomicU64,
    /// Find artwork and details, which runs beside everything else.
    pub looking: crate::find::Looking,
}

/// The vault that the window shows, or why it doesn't open.
#[derive(Default)]
pub struct Open {
    pub vault: Option<Vault>,
    /// Set while the drive or folder is away, to open the vault again when it comes back.
    pub waiting: Option<PathBuf>,
    pub last_backup_check: Option<Instant>,
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl App {
    pub fn new(folders: Folders, send: impl Fn(&str, Value) + Send + Sync + 'static) -> App {
        App {
            folders,
            send: Box::new(send),
            open: Mutex::default(),
            task: Job::default(),
            download: Job::default(),
            hashing: Job::default(),
            copying: Mutex::default(),
            scan: Mutex::default(),
            planned: Mutex::default(),
            database_file: Mutex::default(),
            arcade_list: Mutex::default(),
            old_databases: Mutex::default(),
            changes: AtomicU64::new(0),
            vaults: AtomicU64::new(0),
            looking: Default::default(),
        }
    }

    pub fn emit(&self, event: &str, payload: &impl Serialize) {
        (self.send)(event, serde_json::to_value(payload).unwrap_or_default());
    }

    /// Something that lists show has changed.
    pub fn library_changed(&self) {
        self.changes.fetch_add(1, Ordering::Relaxed);
        self.emit("library-changed", &());
    }

    /// Copies of saves came or went. Game details show them, and no plan has them.
    pub fn saves_changed(&self) {
        self.emit("library-changed", &());
    }

    /// Short work with the open vault. Others wait meanwhile.
    pub fn read<T>(&self, work: impl FnOnce(&Vault) -> Result<T>) -> Result<T> {
        let open = lock(&self.open);
        let vault = open.vault.as_ref().ok_or_else(|| refused("No vault is open."))?;
        // Reading the catalog of a drive that is gone can end the app.
        vault.check_present()?;
        // Without its drive every file error means the same.
        work(vault).map_err(|error| match vault.check_present() {
            Err(gone) => gone.into(),
            Ok(()) => error,
        })
    }

    /// Like [`App::read`], for work that changes what lists show.
    pub fn change<T>(&self, work: impl FnOnce(&Vault) -> Result<T>) -> Result<T> {
        let value = self.read(work)?;
        self.library_changed();
        Ok(value)
    }

    /// Work that moves or removes files. It waits for nothing: a check or a copy that reads the
    /// same files has to end first.
    pub fn change_files<T>(&self, work: impl FnOnce(&Vault) -> Result<T>) -> Result<T> {
        let result = self.work_on_files(work)?;
        // Some of it may be done even when a later part failed.
        self.library_changed();
        result
    }

    /// Like [`App::change_files`], for copies of saves. No export holds them, so the one under
    /// review can still start.
    pub fn change_saves<T>(&self, work: impl FnOnce(&Vault) -> Result<T>) -> Result<T> {
        let result = self.work_on_files(work)?;
        self.saves_changed();
        result
    }

    fn work_on_files<T>(&self, work: impl FnOnce(&Vault) -> Result<T>) -> Result<Result<T>> {
        self.refuse_while_copying()?;
        let vault = self.vault()?;
        self.task.run("files", |_| work(&vault))
    }

    /// The open vault for long work or another thread.
    pub fn vault(&self) -> Result<Vault> {
        self.read(|vault| Ok(vault.handle()?))
    }

    /// Ends all work that uses the vault and closes it.
    pub fn close_vault(&self) {
        // First, so that nobody gets another handle. The vault can only be opened again when the
        // last one is gone.
        *lock(&self.open) = Open::default();
        self.task.stop();
        self.hashing.stop();
        self.looking.stop();
        self.wait_for_copy();
        *lock(&self.planned) = None;
        self.vaults.fetch_add(1, Ordering::SeqCst);
        self.changes.fetch_add(1, Ordering::Relaxed);
    }
}

/// Work that runs once at a time and can be stopped.
#[derive(Default)]
pub struct Job {
    running: Mutex<()>,
    /// Name and stop sign of the work that runs or waits to run.
    current: Mutex<Option<(&'static str, Arc<AtomicBool>)>>,
}

impl Job {
    /// Runs `work` with a stop sign. The same work again replaces what runs, such as a new
    /// scan. Different work is refused.
    pub fn run<T>(&self, name: &'static str, work: impl FnOnce(&AtomicBool) -> T) -> Result<T> {
        let stop = self.claim(name)?;
        Ok(self.run_claimed(stop, work))
    }

    /// The first half of [`Job::run`]: from now on the work counts as running, also before
    /// another thread begins it with [`Job::run_claimed`].
    pub fn claim(&self, name: &'static str) -> Result<Arc<AtomicBool>> {
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut current = lock(&self.current);
            if let Some((other, stop_other)) = &*current {
                if *other != name {
                    return Err(refused("Something else is running. Wait for it or stop it."));
                }
                stop_other.store(true, Ordering::Relaxed);
            }
            *current = Some((name, stop.clone()));
        }
        Ok(stop)
    }

    pub fn run_claimed<T>(&self, stop: Arc<AtomicBool>, work: impl FnOnce(&AtomicBool) -> T) -> T {
        let _running = lock(&self.running);
        let _turn = Turn { job: self, stop: stop.clone() };
        work(&stop)
    }

    pub fn is_running(&self) -> bool {
        lock(&self.current).is_some()
    }

    pub fn cancel(&self) {
        if let Some((_, stop)) = &*lock(&self.current) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Cancels and waits until nothing runs.
    pub fn stop(&self) {
        self.cancel();
        while self.is_running() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Frees the job at the end, also when its work panics.
struct Turn<'a> {
    job: &'a Job,
    stop: Arc<AtomicBool>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut current = lock(&self.job.current);
        if current.as_ref().is_some_and(|(_, now)| Arc::ptr_eq(now, &self.stop)) {
            *current = None;
        }
    }
}

/// `TaskProgress` of `types.ts`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgress {
    pub task: &'static str,
    pub done: u64,
    pub total: u64,
    pub current: String,
    pub systems: usize,
    pub games: usize,
    /// The console being read, when its folder names one.
    pub system: Option<String>,
}

/// Sends the progress of a task to the window.
pub struct TaskReporter<'a> {
    pub app: &'a App,
    pub task: &'static str,
    pub stop: &'a AtomicBool,
    pub last: Mutex<Option<Instant>>,
    pub found: Mutex<(usize, usize)>,
    pub system: Mutex<Option<String>>,
}

impl Progress for TaskReporter<'_> {
    fn report(&self, _stage: &str, done: u64, total: u64, current: &str) {
        let mut last = lock(&self.last);
        if last.is_some_and(|last| last.elapsed() < EVENT_PAUSE) {
            return;
        }
        *last = Some(Instant::now());
        let (systems, games) = *lock(&self.found);
        let current = current.to_string();
        let system = lock(&self.system).clone();
        let progress =
            TaskProgress { task: self.task, done, total, current, systems, games, system };
        self.app.emit("task-progress", &progress);
    }

    fn system(&self, system: &str) {
        *lock(&self.system) = Some(system.into());
        *lock(&self.last) = None;
        self.report("", 0, 0, "");
    }

    fn found(&self, systems: usize, games: usize) {
        *lock(&self.found) = (systems, games);
        // The next folder can take a while.
        *lock(&self.last) = None;
        self.report("", 0, 0, "");
    }

    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

impl App {
    /// The job that runs a task of this name.
    pub fn job(&self, task: &str) -> &Job {
        if task == "database" { &self.download } else { &self.task }
    }

    /// Runs work that a screen waits for, with its progress as events.
    pub fn run_task<T>(
        &self,
        task: &'static str,
        work: impl FnOnce(&TaskReporter) -> Result<T>,
    ) -> Result<T> {
        self.job(task).run(task, |stop| {
            work(&TaskReporter {
                app: self,
                task,
                stop,
                last: Mutex::default(),
                found: Mutex::default(),
                system: Mutex::default(),
            })
        })?
    }
}
