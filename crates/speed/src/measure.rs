//! Times work, compares it with its limit and prints the results.

use crate::Result;
use engine::export::destination::drive_of;
use std::path::Path;
use std::time::{Duration, Instant};

/// Prints each result as soon as it is there.
pub struct Results {
    /// What took longer than its limit.
    pub slow: Vec<&'static str>,
}

impl Results {
    pub fn new() -> Results {
        println!(
            "\n{:<44}{:>6}{:>10}{:>10}{:>10}{:>10}{:>10}",
            "ms", "runs", "first", "median", "p95", "limit", "peak MB"
        );
        Results { slow: Vec::new() }
    }

    /// Runs `work` several times and keeps the times. Returns what the last run gave.
    pub fn time<T>(
        &mut self,
        name: &'static str,
        limit: u64,
        runs: usize,
        mut work: impl FnMut(usize) -> Result<T>,
    ) -> Result<T> {
        let mut times = Vec::new();
        let mut last = None;
        for run in 0..runs {
            // An open vault has to close before the next run can open it.
            drop(last.take());
            let start = Instant::now();
            last = Some(work(run)?);
            times.push(start.elapsed());
        }
        self.add(name, limit, times);
        last.ok_or_else(|| "no runs".into())
    }

    /// The times in the order they were taken. The first run meets cold caches.
    fn add(&mut self, name: &'static str, limit: u64, mut times: Vec<Duration>) {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        let first = ms(times[0]);
        times.sort();
        let at = |percent: usize| ms(times[(times.len() * percent).div_ceil(100) - 1]);
        let (runs, median, p95) = (times.len(), at(50), at(95));
        let memory = peak_memory().map_or("?".into(), |megabytes| megabytes.to_string());
        println!(
            "{name:<44}{runs:>6}{first:>10.1}{median:>10.1}{p95:>10.1}{limit:>10}{memory:>10}"
        );
        if median > limit as f64 {
            self.slow.push(name);
        }
    }
}

pub fn print_computer(folder: &Path) -> Result<()> {
    let threads = std::thread::available_parallelism()?;
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    println!("computer: {} ({os} {arch}, {threads} threads)", processor());
    let drive = drive_of(folder)?;
    println!("drive: {} {}", drive.file_system, drive.source);
    println!("SQLite: {}", rusqlite::version());
    Ok(())
}

fn processor() -> String {
    let name = if cfg!(target_os = "macos") {
        let asked =
            std::process::Command::new("sysctl").args(["-n", "machdep.cpu.brand_string"]).output();
        asked.ok().and_then(|answer| String::from_utf8(answer.stdout).ok())
    } else if cfg!(windows) {
        std::env::var("PROCESSOR_IDENTIFIER").ok()
    } else {
        let about = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let line = about.lines().find(|line| line.starts_with("model name"));
        line.and_then(|line| line.split(": ").nth(1)).map(String::from)
    };
    name.map_or("unknown processor".into(), |name| name.trim().to_string())
}

/// The most memory this process has used so far, in MB. Only Unix tells.
fn peak_memory() -> Option<u64> {
    #[cfg(unix)]
    {
        // Safety: the system fills the struct, which holds only numbers.
        let used = unsafe {
            let mut used: libc::rusage = std::mem::zeroed();
            (libc::getrusage(libc::RUSAGE_SELF, &mut used) == 0).then_some(used.ru_maxrss as u64)
        }?;
        // macOS counts bytes, Linux counts kilobytes.
        Some(if cfg!(target_os = "macos") { used >> 20 } else { used >> 10 })
    }
    #[cfg(not(unix))]
    None
}
