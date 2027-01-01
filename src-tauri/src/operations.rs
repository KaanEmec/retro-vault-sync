//! Imports and exports while they copy, and as lines in Activity.
//!
//! One copy runs at a time, on its own thread and with its own handle to the vault.

use crate::error::{ApiError, Result, refused};
use crate::state::{App, EVENT_PAUSE, lock};
use crate::{export, import, log};
use engine::Error;
use engine::catalog::operations::{
    self as stored, OperationKind, OperationState, Reached, StopReason, Stopped,
};
use engine::export::journal;
use engine::progress::Progress;
use engine::vault::Vault;
use formats::detect;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Before this an estimate would jump up and down.
const ESTIMATE_AFTER: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Operation {
    pub id: i64,
    pub kind: OperationKind,
    pub state: OperationState,
    /// Last part of the source or destination.
    pub place: String,
    pub product_name: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub games: u64,
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub stage: Option<Stage>,
    pub system: Option<String>,
    pub last_file: Option<String>,
    pub seconds_left: Option<u64>,
    /// Why it was interrupted. `None` when nobody could note it, such as after a crash.
    pub stopped: Option<Stopped>,
    /// Of an import, in the order they are copied.
    pub systems: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Copying,
    Checking,
    Lists,
}

/// Unfinished copies that go when the person discards an operation.
#[derive(Debug, Serialize)]
pub struct DiscardPreview {
    pub files: usize,
    pub bytes: u64,
    pub places: Vec<PathBuf>,
    /// The destination isn't connected, so a copy may stay there.
    pub offline: bool,
}

/// The copy that runs. The engine reports to it and asks it whether to stop.
pub struct Copy {
    app: Arc<App>,
    /// The operation that copies now. The exports of several apps at one destination come one
    /// after another.
    id: AtomicI64,
    stop: AtomicBool,
    over: AtomicBool,
    /// Reading the catalog from the copying thread needs a second handle.
    vault: Mutex<Option<Vault>>,
    live: Mutex<Live>,
}

struct Live {
    reached: Reached,
    stage: Option<Stage>,
    system: Option<String>,
    /// Is `reached.last_file` as soon as the next file starts.
    checking: Option<String>,
    started: Option<Instant>,
    last_event: Option<Instant>,
}

impl App {
    pub fn is_copying(&self) -> bool {
        self.copy().is_some()
    }

    pub fn refuse_while_copying(&self) -> Result<()> {
        match self.is_copying() {
            true => Err(refused("An import or export is running. Wait for it or stop it first.")),
            false => Ok(()),
        }
    }

    fn copy(&self) -> Option<Arc<Copy>> {
        lock(&self.copying).clone().filter(|copy| !copy.over.load(Ordering::Acquire))
    }

    /// Stops a copy and waits until it has cleaned up.
    pub fn stop_copying(&self) {
        if let Some(copy) = self.copy() {
            copy.stop.store(true, Ordering::Relaxed);
        }
        self.wait_for_copy();
    }

    /// Until the thread of a copy has given back its vault.
    pub fn wait_for_copy(&self) {
        while lock(&self.copying).is_some() {
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Before the window goes: nothing is left half done, and removed pictures go to the
    /// computer's bin (D-119).
    pub fn shut_down(&self) {
        self.stop_copying();
        self.download.cancel();
        crate::vault::bin_removed_media(self);
        self.close_vault();
    }
}

/// Starts `work` and answers at once. `begin` gives the operation its number, and says how far it
/// came before.
pub fn start(
    app: &Arc<App>,
    begin: impl FnOnce(&Vault) -> Result<(i64, Reached)>,
    work: impl FnOnce(&Vault, i64, &Copy) -> Result<()> + Send + 'static,
) -> Result<Operation> {
    if !app.is_copying() {
        // The one before may still be giving back its vault.
        app.wait_for_copy();
    }
    let (vault, for_events) = (app.vault()?, app.vault()?);
    let copy = {
        let mut copying = lock(&app.copying);
        if copying.is_some() {
            return Err(refused("Another import or export is still running."));
        }
        let (id, reached) = begin(&vault)?;
        let copy = Arc::new(Copy {
            app: app.clone(),
            id: AtomicI64::new(id),
            stop: AtomicBool::new(false),
            over: AtomicBool::new(false),
            vault: Mutex::new(Some(for_events)),
            live: Mutex::new(Live::new(reached)),
        });
        copying.insert(copy).clone()
    };
    // Both would read from the same drives.
    app.hashing.cancel();
    let operation = find(app, &vault, copy.id());
    if let Ok(operation) = &operation {
        app.emit("operation", operation);
    }
    thread::spawn(move || {
        // Dropped last, so also when the work panics.
        let ended = Ended(copy.clone());
        let result = work(&vault, copy.id(), &copy);
        copy.finish(&vault, result);
        lock(&copy.vault).take();
        drop((copy, vault, ended));
    });
    operation
}

/// Continues an operation that was stopped.
pub fn go_on(
    app: &Arc<App>,
    operation: i64,
    work: impl FnOnce(&Vault, i64, &Copy) -> Result<()> + Send + 'static,
) -> Result<Operation> {
    let begin =
        |vault: &Vault| Ok((operation, vault.catalog.reached(operation)?.unwrap_or_default()));
    start(app, begin, work)
}

/// Lets the next copy start once this one has given back its vault.
struct Ended(Arc<Copy>);

impl Drop for Ended {
    fn drop(&mut self) {
        let copy = &self.0;
        // Work that panicked never came to `finish`.
        if !copy.over.load(Ordering::Acquire) {
            import::recognise_games(&copy.app);
        }
        lock(&copy.app.copying).take();
    }
}

impl Live {
    fn new(reached: Reached) -> Live {
        Live { reached, stage: None, system: None, checking: None, started: None, last_event: None }
    }
}

impl Copy {
    fn id(&self) -> i64 {
        self.id.load(Ordering::Acquire)
    }

    /// Goes on with the next export, which has this number: the one before is done.
    pub fn next(&self, vault: &Vault, id: i64, reached: Reached) {
        let mut live = lock(&self.live);
        let mut done = std::mem::replace(&mut *live, Live::new(reached)).reached;
        done.done = done.total;
        let before = self.id.swap(id, Ordering::AcqRel);
        drop(live);
        if let Err(error) = vault.catalog.set_reached(before, &done) {
            log::failure(&self.app, "noting how far a copy came", &error.into());
        }
        for id in [before, id] {
            if let Ok(operation) = find(&self.app, vault, id) {
                self.app.emit("operation", &operation);
            }
        }
    }

    fn finish(&self, vault: &Vault, result: Result<()>) {
        let mut live = lock(&self.live);
        if let Some(checked) = live.checking.take() {
            live.reached.last_file = Some(checked);
        }
        match &result {
            Ok(()) => live.reached.done = live.reached.total,
            Err(error) => live.reached.stopped = Some(why(vault, self.id(), error)),
        }
        if let Err(error) = vault.catalog.set_reached(self.id(), &live.reached) {
            log::failure(&self.app, "noting how far a copy came", &error.into());
        }
        drop(live);
        // Both before the copy counts as ended. An export planned in between would be refused,
        // because the library changed after its plan.
        self.app.changes.fetch_add(1, Ordering::Relaxed);
        import::recognise_games(&self.app);
        // From here on the catalog knows more than this copy.
        self.over.store(true, Ordering::Release);
        if let Err(error) = &result
            && error.kind != "cancelled"
        {
            log::failure(&self.app, "copying", error);
        }
        if let Ok(operation) = find(&self.app, vault, self.id()) {
            self.app.emit("operation", &operation);
        }
        self.app.emit("library-changed", &());
    }

    fn view(&self, live: &Live, stored: stored::Operation) -> Operation {
        let mut operation = view(stored, &live.reached);
        // One that goes on reads its source or its plan first. Until then the catalog says that
        // it was stopped.
        operation.state = OperationState::Running;
        operation.ended_at = None;
        operation.stopped = None;
        operation.stage = live.stage;
        operation.system = live.system.clone();
        operation.seconds_left = live.started.and_then(|started| {
            let (time, done) = (started.elapsed(), live.reached.done);
            let left = live.reached.total.saturating_sub(done) as f64;
            (time > ESTIMATE_AFTER && done > 0)
                .then_some((left * time.as_secs_f64() / done as f64) as u64)
        });
        operation
    }
}

impl Progress for Copy {
    fn report(&self, stage: &str, done: u64, total: u64, current: &str) {
        let stage = match stage {
            "copying" => Stage::Copying,
            "checking" => Stage::Checking,
            "lists" => Stage::Lists,
            // Still reading and comparing.
            _ => return,
        };
        let mut live = lock(&self.live);
        (live.reached.done, live.reached.total, live.stage) = (done, total, Some(stage));
        if live.checking.as_deref().is_some_and(|checked| checked != current) {
            live.reached.last_file = live.checking.take();
        }
        if stage == Stage::Checking {
            live.checking = Some(current.into());
        }
        if live.last_event.is_some_and(|last| last.elapsed() < EVENT_PAUSE) {
            return;
        }
        let is_first = live.last_event.replace(Instant::now()).is_none();
        live.started.get_or_insert_with(Instant::now);
        let handle = lock(&self.vault);
        let Some(vault) = &*handle else { return };
        let Ok((stored, ..)) = vault.catalog.operation(self.id()) else { return };
        let operation = self.view(&live, stored);
        if is_first {
            // So that a crash doesn't leave a line without numbers or with an old reason.
            live.reached.stopped = None;
            let _ = vault.catalog.set_reached(self.id(), &live.reached);
        }
        drop((handle, live));
        self.app.emit("operation", &operation);
    }

    fn system(&self, system: &str) {
        lock(&self.live).system = Some(system.into());
    }

    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Tells the reasons apart that ask for something else before the copy goes on.
pub(crate) fn why(vault: &Vault, id: i64, error: &ApiError) -> Stopped {
    let stopped = |reason, detail: String| Stopped { reason, detail };
    if error.kind == "cancelled" {
        return stopped(StopReason::Person, String::new());
    }
    if vault.check_present().is_err() {
        return stopped(StopReason::DriveGone, vault.root().display().to_string());
    }
    // An import reads from this place and an export writes to it.
    let place = vault.catalog.operation(id).map(|(stored, ..)| stored.place).unwrap_or_default();
    // Or to several, and then it is the one that is away.
    let away = journal::away(vault, id).ok().flatten();
    let place = away.map_or(place, |folder| folder.display().to_string());
    let is_gone = !Path::new(&place).try_exists().unwrap_or(false);
    match error.kind {
        _ if is_gone => stopped(StopReason::DriveGone, place),
        "destination_offline" => stopped(StopReason::DriveGone, place),
        "disk_full" => stopped(StopReason::DiskFull, error.message.clone()),
        "source_unreadable" | "source_folder_missing" => {
            stopped(StopReason::SourceChanged, error.message.clone())
        }
        _ => stopped(StopReason::Other, error.message.clone()),
    }
}

fn view(stored: stored::Operation, reached: &Reached) -> Operation {
    let place = Path::new(&stored.place).file_name();
    Operation {
        id: stored.id,
        kind: stored.kind,
        state: stored.state,
        place: place.map_or(stored.place.clone(), |name| name.to_string_lossy().into_owned()),
        product_name: detect::product_name(&stored.product).unwrap_or(&stored.product).into(),
        started_at: stored.started_at,
        ended_at: stored.ended_at,
        games: reached.games,
        done_bytes: reached.done,
        total_bytes: reached.total,
        stage: None,
        system: None,
        last_file: reached.last_file.clone(),
        seconds_left: None,
        stopped: reached.stopped.clone().filter(|_| stored.state == OperationState::Interrupted),
        systems: reached.systems.clone(),
    }
}

/// An operation with the numbers of the copy, if it is the one that runs.
fn with_numbers(app: &App, vault: &Vault, stored: stored::Operation) -> Result<Operation> {
    if let Some(copy) = app.copy().filter(|copy| copy.id() == stored.id) {
        return Ok(copy.view(&lock(&copy.live), stored));
    }
    let reached = vault.catalog.reached(stored.id)?.unwrap_or_default();
    Ok(view(stored, &reached))
}

pub fn find(app: &App, vault: &Vault, id: i64) -> Result<Operation> {
    with_numbers(app, vault, vault.catalog.operation(id)?.0)
}

pub fn operations(app: &App) -> Result<Vec<Operation>> {
    let vault = app.vault()?;
    vault.catalog.operations()?.into_iter().map(|one| with_numbers(app, &vault, one)).collect()
}

/// Answers when the copy has ended, so that a window can close right after.
pub fn stop_operation(app: &App, operation_id: i64) -> Result<()> {
    let runs = app.copy().is_some_and(|copy| copy.id() == operation_id);
    if runs {
        app.stop_copying();
    }
    Ok(())
}

pub fn continue_operation(app: &Arc<App>, operation_id: i64) -> Result<Operation> {
    let stored = app.read(|vault| Ok(vault.catalog.operation(operation_id)?.0))?;
    if stored.state != OperationState::Interrupted {
        return Err(refused("This import or export was not stopped."));
    }
    match kind(app, operation_id)? {
        OperationKind::Import => import::resume(app, operation_id),
        OperationKind::Export => export::resume(app, operation_id),
    }
}

pub fn discard_preview(app: &App, operation_id: i64) -> Result<DiscardPreview> {
    let vault = app.vault()?;
    match kind(app, operation_id)? {
        OperationKind::Import => {
            let found = engine::import::discard_preview(&vault, operation_id)?;
            Ok(DiscardPreview {
                files: found.files,
                bytes: found.bytes,
                places: found.places,
                offline: false,
            })
        }
        OperationKind::Export => export::unfinished(&vault, operation_id),
    }
}

pub fn discard_operation(app: &App, operation_id: i64) -> Result<()> {
    app.refuse_while_copying()?;
    let vault = app.vault()?;
    match kind(app, operation_id)? {
        OperationKind::Import => {
            engine::import::discard(&vault, operation_id)?;
        }
        OperationKind::Export => export::discard(&vault, operation_id)?,
    }
    app.emit("operation", &find(app, &vault, operation_id)?);
    Ok(())
}

fn kind(app: &App, id: i64) -> Result<OperationKind> {
    app.read(|vault| match vault.catalog.operation(id) {
        Ok((operation, ..)) => Ok(operation.kind),
        Err(Error::Invalid(_)) => {
            Err(ApiError::new("invalid", "This import or export is no longer listed."))
        }
        Err(error) => Err(error.into()),
    })
}
