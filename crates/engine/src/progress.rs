use crate::{Error, Result};

/// How long work reports back and learns that it should stop. The window implements it
/// with events, tests with `()`.
pub trait Progress: Sync {
    /// `done` of `total` bytes or items, and what is being worked on.
    fn report(&self, _stage: &str, _done: u64, _total: u64, _current: &str) {}
    fn cancelled(&self) -> bool {
        false
    }
    fn check(&self) -> Result<()> {
        if self.cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }
}

impl Progress for () {}
