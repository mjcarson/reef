//! A freed peak is given back by a trim, under glibc's malloc tuned as reef-serve tunes it (C213)
//!
//! A test of its own process, with no harness: [`tune_malloc`] must run before any thread starts,
//! and a resident figure is this test's alone only in a process of its own.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
use reef_service::malloc::{keep_trimming, resident, trim};
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use reef_service::semantic::tune_malloc;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use std::hint::black_box;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use std::time::Duration;

/// The least a peak must leave resident before a trim, so the test shows glibc keeping it
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const PEAK_KEPT: u64 = 128 << 20;

/// The most a trim may leave above where the process stood before the peak: the top of the
/// peak's arena, which glibc never trims, at most one 64 MiB heap, and a little more
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const LEFT_AT_MOST: u64 = 72 << 20;

/// One server-like peak on a thread of its own: a million small strings, as a commit's tests'
/// reach makes, and two hundred buffers of 64 KiB to 1 MiB, as blobs read are, all freed as the
/// thread ends
///
/// # Arguments
///
/// * `survivors` - How many small allocations outlive the peak, made last so they sit at the top
///   of its arena, as a cache's would
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn peak(survivors: usize) -> Vec<Vec<u8>> {
    std::thread::spawn(move || {
        // the pairs, each two names
        let pairs: Vec<(String, String)> = (0..1_000_000)
            .map(|i| (format!("tests/case_{i}::name"), format!("crate::module::item_{i}")))
            .collect();
        // the buffers, each a power of two from 64 KiB to 1 MiB
        let buffers: Vec<Vec<u8>> = (0..200).map(|i| vec![i as u8; (64 << 10) << (i % 5)]).collect();
        black_box((&pairs, &buffers));
        // what outlives the peak, made after it
        (0..survivors).map(|i| vec![1u8; 512 + i % 512]).collect()
    })
    .join()
    .expect("the peak's thread panicked")
}

/// Runs each case, panicking at the first that fails
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn run() {
    // SAFETY: this process has started no thread yet
    unsafe { tune_malloc() };
    let start = resident().expect("/proc/self/status names this process's resident memory");
    // a peak with nothing after it: the lifted trim threshold keeps it whole
    black_box(peak(0));
    let held = resident().unwrap();
    assert!(held >= start + PEAK_KEPT, "tuned glibc gave the peak back unasked: {start} then {held}");
    // one trim gives it back
    let trimmed = trim();
    assert!(
        trimmed.after <= start + LEFT_AT_MOST,
        "a trim left {} of a peak from {start}",
        trimmed.after
    );
    println!("a peak: {start} B, then {held} B, then {} B after a trim", trimmed.after);
    // a peak beneath allocations still live, which glibc's own trimming never reaches
    let start = resident().unwrap();
    let kept = peak(2000);
    let held = resident().unwrap();
    assert!(held >= start + PEAK_KEPT, "the pinned peak wasn't kept: {start} then {held}");
    // the trimmer's thread gives it back within a few of its rounds
    keep_trimming(Duration::from_millis(100))
        .expect("the trimmer's thread starts")
        .expect("glibc's malloc has a trimmer");
    std::thread::sleep(Duration::from_millis(600));
    let after = resident().unwrap();
    assert!(after <= start + LEFT_AT_MOST, "the trimmer left {after} of a peak from {start}");
    println!("a pinned peak: {start} B, then {held} B, then {after} B with the trimmer");
    black_box(kept);
}

/// Runs the test where glibc's malloc is the allocator, and passes elsewhere
fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    run();
    println!("test a_freed_peak_is_given_back ... ok");
}
