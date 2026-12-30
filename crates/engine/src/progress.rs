use crate::{Error, Result};
use std::time::Duration;

/// How long work reports back and learns that it should stop. The window implements it
/// with events, tests with `()`.
pub trait Progress: Sync {
    /// `done` of `total` bytes or items, and what is being worked on.
    fn report(&self, _stage: &str, _done: u64, _total: u64, _current: &str) {}
    /// The console whose files are copied from here on.
    fn system(&self, _system: &str) {}
    /// What the scan of a source found so far.
    fn found(&self, _systems: usize, _games: usize) {}
    fn cancelled(&self) -> bool {
        false
    }
    fn check(&self) -> Result<()> {
        if self.cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }
}

impl Progress for () {}

/// Time left for work that has gone on for `elapsed`. `None` until that says something: the
/// first files are often tiny lists, or come from a cache.
pub fn seconds_left(elapsed: Duration, done: u64, total: u64) -> Option<u64> {
    if elapsed < Duration::from_secs(5) || done == 0 || done < total / 100 {
        return None;
    }
    let left = total.saturating_sub(done) as f64;
    Some((elapsed.as_secs_f64() * left / done as f64).ceil() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_appears_once_it_is_reliable() {
        let after = |seconds, done| seconds_left(Duration::from_secs(seconds), done, 1000);
        assert_eq!(after(2, 500), None);
        assert_eq!(after(60, 5), None);
        assert_eq!(after(10, 250), Some(30));
        assert_eq!(after(40, 1000), Some(0));
    }
}
