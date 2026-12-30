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
use engine::progress::Progress;
use engine::vault::Vault;
use formats::detect;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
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
    stop: AtomicBool,
    over: AtomicBool,
    /// Reading the catalog from the copying thread needs a second handle.
    vault: Mutex<Option<Vault>>,
    live: Mutex<Live>,
}

struct Live {
    /// A new copy gets it once the source is compared again.
    id: Option<i64>,
    newest_before: i64,
    reached: Reached,
    stage: Option<Stage>,
    system: Option<String>,
    /// Is `reached.last_file` as soon as the next file starts.
    checking: Option<String>,
    started: Option<Instant>,
    last_event: Option<Instant>,
    /// Of a new copy. Gets the first answer: the operation, or why it didn't start.
    waiting: Option<Sender<Result<Operation>>>,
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

    /// Tells a copy to stop, also one that has no number yet.
    pub fn cancel_copy(&self) {
        if let Some(copy) = self.copy() {
            copy.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Stops a copy and waits until it has cleaned up.
    pub fn stop_copying(&self) {
        self.cancel_copy();
        self.wait_for_copy();
    }

    /// Until the thread of a copy has given back its vault.
    pub fn wait_for_copy(&self) {
        while lock(&self.copying).is_some() {
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Before the window goes: nothing is left half done.
    pub fn shut_down(&self) {
        self.stop_copying();
        self.download.cancel();
        self.close_vault();
    }
}

/// Starts `work`. `continued` is the operation that goes on, and it answers at once. A new one
/// answers as soon as it has a number, or with the reason why it can't start.
pub fn start(
    app: &Arc<App>,
    continued: Option<i64>,
    work: impl FnOnce(&Vault, &Copy) -> Result<()> + Send + 'static,
) -> Result<Operation> {
    if !app.is_copying() {
        // The one before may still be giving back its vault.
        app.wait_for_copy();
    }
    let vault = app.vault()?;
    let newest = vault.catalog.operations()?.first().map_or(0, |newest| newest.id);
    let reached = match continued {
        Some(id) => vault.catalog.reached(id)?.unwrap_or_default(),
        None => Reached::default(),
    };
    let (sender, answer) = channel();
    let copy = Arc::new(Copy {
        app: app.clone(),
        stop: AtomicBool::new(false),
        over: AtomicBool::new(false),
        vault: Mutex::new(Some(app.vault()?)),
        live: Mutex::new(Live {
            id: continued,
            newest_before: newest,
            reached,
            stage: None,
            system: None,
            checking: None,
            started: None,
            last_event: None,
            waiting: continued.is_none().then_some(sender),
        }),
    });
    {
        let mut copying = lock(&app.copying);
        if copying.is_some() {
            return Err(refused("Another import or export is still running."));
        }
        *copying = Some(copy.clone());
    }
    // Both would read from the same drives.
    app.hashing.cancel();
    let goes_on = continued.map(|id| find(app, &vault, id)).transpose();
    if let Ok(Some(operation)) = &goes_on {
        app.emit("operation", operation);
    }
    thread::spawn(move || {
        // Dropped last, so also when the work panics.
        let ended = Ended(copy.app.clone());
        let result = work(&vault, &copy);
        copy.finish(&vault, result);
        lock(&copy.vault).take();
        drop((copy, vault, ended));
    });
    if let Some(operation) = goes_on? {
        return Ok(operation);
    }
    answer.recv().unwrap_or_else(|_| Err(refused("The copy ended unexpectedly.")))
}

/// Lets the next copy start once this one has given back its vault.
struct Ended(Arc<App>);

impl Drop for Ended {
    fn drop(&mut self) {
        lock(&self.0.copying).take();
        import::recognise_games(&self.0);
    }
}

impl Copy {
    /// Tells how much there is to do, before the first file.
    pub fn expect_games(&self, games: u64) {
        lock(&self.live).reached.games = games;
    }

    fn finish(&self, vault: &Vault, result: Result<()>) {
        let mut live = lock(&self.live);
        if let Some(checked) = live.checking.take() {
            live.reached.last_file = Some(checked);
        }
        if live.id.is_none() {
            live.id = newest_after(vault, live.newest_before);
        }
        let (id, waiting) = (live.id, live.waiting.take());
        match &result {
            Ok(()) => live.reached.done = live.reached.total,
            Err(error) => {
                live.reached.stopped = id.map(|id| why(vault, id, error));
            }
        }
        if let Some(id) = id
            && let Err(error) = vault.catalog.set_reached(id, &live.reached)
        {
            log::failure(&self.app, "noting how far a copy came", &error.into());
        }
        drop(live);
        // From here on the catalog knows more than this copy.
        self.over.store(true, Ordering::Release);
        if let Err(error) = &result
            && error.kind != "cancelled"
        {
            log::failure(&self.app, "copying", error);
        }
        let operation = id.map(|id| find(&self.app, vault, id));
        if let Some(Ok(operation)) = &operation {
            self.app.emit("operation", operation);
        }
        if let Some(waiting) = waiting {
            // It ended before the first file: refused, or there was nothing left to copy.
            let _ = waiting.send(match (result, operation) {
                (Err(error), _) => Err(error),
                (Ok(()), Some(operation)) => operation,
                (Ok(()), None) => Err(refused("There was nothing to copy.")),
            });
        }
        self.app.library_changed();
    }

    fn view(&self, live: &Live, stored: stored::Operation) -> Operation {
        let mut operation = view(stored, &live.reached);
        // Until everything is compared, the catalog still says that it was stopped.
        operation.state = OperationState::Running;
        operation.ended_at = None;
        operation.stopped = None;
        operation.stage = live.stage;
        operation.system = live.system.clone();
        operation.seconds_left = live.started.and_then(|started| {
            let (time, done) = (started.elapsed(), live.reached.done);
            let left = live.reached.total.saturating_sub(done) as f64;
            (time > ESTIMATE_AFTER && done > 0)
                .then(|| (left * time.as_secs_f64() / done as f64) as u64)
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
        live.last_event = Some(Instant::now());
        live.started.get_or_insert_with(Instant::now);
        let handle = lock(&self.vault);
        let Some(vault) = &*handle else { return };
        if live.id.is_none() {
            live.id = newest_after(vault, live.newest_before);
        }
        let Some(id) = live.id else { return };
        let Ok((stored, ..)) = vault.catalog.operation(id) else { return };
        let operation = self.view(&live, stored);
        if live.waiting.is_some() || live.reached.stopped.is_some() {
            // So that a crash doesn't leave a line without numbers or with an old reason.
            live.reached.stopped = None;
            let _ = vault.catalog.set_reached(id, &live.reached);
        }
        if let Some(waiting) = live.waiting.take() {
            let _ = waiting.send(Ok(operation.clone()));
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

fn newest_after(vault: &Vault, before: i64) -> Option<i64> {
    let newest = vault.catalog.operations().ok()?.first()?.id;
    (newest > before).then_some(newest)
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
    }
}

/// An operation with the numbers of the copy, if it is the one that runs.
fn with_numbers(app: &App, vault: &Vault, stored: stored::Operation) -> Result<Operation> {
    if let Some(copy) = app.copy() {
        let live = lock(&copy.live);
        if live.id == Some(stored.id) {
            return Ok(copy.view(&live, stored));
        }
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
    let runs = app.copy().is_some_and(|copy| lock(&copy.live).id == Some(operation_id));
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
