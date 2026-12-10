//! glibc's malloc made to give back what it frees, so a server's resident memory follows what it
//! holds rather than every peak it once reached (C213)
//!
//! - **glibc keeps what a thread frees.** Each thread allocates from an arena, and an arena gives
//!   memory back only from its top, once that passes the trim threshold. A peak freed beneath an
//!   allocation still live stays resident, and once [`crate::semantic::tune_malloc`] lifts the
//!   threshold for candle, so does every other peak. Each arena keeps its own, so a server's
//!   resident memory climbs to the sum of its threads' peaks: on europa, 0.35 to 2.7 GiB a run,
//!   most of it swapped out unused (note `candle-malloc`).
//! - **A server trims on a timer** ([`keep_trimming`]). Every [`TRIM_EVERY`], `malloc_trim` gives
//!   back every whole free page of every arena, so a peak stays resident for at most that long.
//!   Between trims candle reuses its freed buffers as the tuning meant, so an embedding pass
//!   faults its buffers in again once a trim: 78 faults a window over reef/central's corpus,
//!   where it took 39 untrimmed.
//! - **A trim keeps the main heap's top pad** ([`crate::semantic::TOP_PAD`]), as glibc's own
//!   trimming does. Trimmed to nothing, the main heap faulted on nearly every candle op after:
//!   34 million faults embedding that corpus, where keeping the pad took 119 thousand.
//! - **An arena's top is never trimmed.** glibc's `malloc_trim` gives back the free pages within
//!   each thread's arena but not those at its top, and the tuning stops glibc shrinking it, so
//!   each arena may keep what its last heap touched, at most 64 MiB.
//! - **A trim that gave back much is logged**, with the resident memory left, which is what the
//!   server truly holds. reef-app's log shows it; reef-serve sets up no tracing subscriber, so
//!   its trims say nothing.
//! - **Where glibc's malloc isn't the allocator,** there is nothing to trim, and no thread starts.

use std::thread::JoinHandle;
use std::time::Duration;

/// How often a server gives back the free memory its arenas hold
pub const TRIM_EVERY: Duration = Duration::from_secs(30);

/// The least a trim must give back to be logged, so an idle server's trims say nothing
const LOGGED_FROM: u64 = 16 << 20;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
unsafe extern "C" {
    /// Gives every whole free page of every arena back to the system, answering 1 if it gave any
    fn malloc_trim(pad: usize) -> i32;
}

/// What one trim did: the process's resident memory before it and after it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trimmed {
    /// The resident bytes before the trim
    pub before: u64,
    /// The resident bytes after it
    pub after: u64,
}

impl Trimmed {
    /// The bytes the trim gave back, or none if resident memory grew while it ran
    pub fn given_back(&self) -> u64 {
        self.before.saturating_sub(self.after)
    }
}

/// The process's resident memory in bytes, read from `/proc/self/status`, if it can be read
pub fn resident() -> Option<u64> {
    // the kernel's own count of this process's resident pages, in kB
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("VmRSS:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Gives back the whole pages of free memory glibc's arenas hold, but the main heap's top pad,
/// answering the resident memory before and after
///
/// Any thread may call it at any time: glibc locks each arena as it trims it. Where glibc's
/// malloc isn't the allocator it gives back nothing.
pub fn trim() -> Trimmed {
    // what the process held before, freed memory and all
    let before = resident().unwrap_or(0);
    // the main heap's top pad kept, so its next growth isn't faulted in op by op
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim takes each arena's lock before it trims it, so it races no allocation
    unsafe {
        malloc_trim(crate::semantic::TOP_PAD)
    };
    // what it holds once the free pages are given back
    let after = resident().unwrap_or(0);
    Trimmed { before, after }
}

/// Starts a thread that trims every `every` for as long as the process runs, logging each trim
/// that gave back at least 16 MiB
///
/// Answers `None` where glibc's malloc isn't the allocator, so there is nothing to trim. Start
/// it after [`crate::semantic::tune_malloc`], which must run before any thread does.
///
/// # Arguments
///
/// * `every` - How long to wait between trims
pub fn keep_trimming(every: Duration) -> std::io::Result<Option<JoinHandle<()>>> {
    // only glibc's malloc keeps what it frees this way
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        return Ok(None);
    }
    let trimmer = std::thread::Builder::new()
        .name("reef-trim".to_string())
        .spawn(move || {
            loop {
                // a peak since the last trim stays resident at most this long
                std::thread::sleep(every);
                let trimmed = trim();
                // an idle server's trims give back little, and say nothing
                if trimmed.given_back() >= LOGGED_FROM {
                    tracing::info!(
                        given_back_mib = trimmed.given_back() >> 20,
                        resident_mib = trimmed.after >> 20,
                        "gave freed memory back to the system"
                    );
                }
            }
        })?;
    Ok(Some(trimmer))
}
