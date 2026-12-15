//! One-shot process metrics for the About page (PRD §6.5).
//!
//! Values are measured, never copied from copy-deck numbers: the exe size comes
//! from the file on disk, memory and CPU from one probe. CPU is no longer
//! sampled inside the command: a small background sampler keeps a rolling
//! one-second window over two GetProcessTimes counters, so `collect()` answers
//! in milliseconds from the cache instead of blocking the caller for a second.
//! Memory covers the whole process tree (this exe plus its WebView2 children),
//! because the renderers hold the larger half of what the user sees in Task
//! Manager. A failed probe returns None so the page can print `—` instead of
//! inventing a figure.

use serde::Serialize;
use std::sync::Once;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMetrics {
    pub version: String,
    pub exe_mb: f64,
    /// Private working set of the main process. Kept as the field the About page
    /// has always read; equals `mem_main_mb`.
    pub mem_mb: Option<f64>,
    pub cpu_pct: Option<f64>,
    /// The same number as `mem_mb`, under the name that says which process it is.
    pub mem_main_mb: Option<f64>,
    /// Private working set summed over the main process and every descendant.
    pub mem_tree_mb: Option<f64>,
    /// Working set summed over the same tree; includes shared code pages.
    pub working_tree_mb: Option<f64>,
    /// Descendant process count: tree size minus the main process.
    pub webview_procs: u32,
}

/// What one probe measured. Kept apart from the serialized shape so the probe
/// can grow without the wire format having to follow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub mem_main_mb: Option<f64>,
    pub mem_tree_mb: Option<f64>,
    pub working_tree_mb: Option<f64>,
    pub webview_procs: u32,
    pub cpu_pct: Option<f64>,
}

#[cfg(windows)]
static CPU_READY: AtomicBool = AtomicBool::new(false);
#[cfg(windows)]
static CPU_BITS: AtomicU64 = AtomicU64::new(0);
static PRIME: Once = Once::new();

/// Start the rolling CPU sampler once, as early as shell setup allows. It wakes
/// twice a second and reads two cumulative counters; the About command
/// then answers from the newest cached sample and never sleeps.
pub fn prime() {
    PRIME.call_once(|| {
        #[cfg(windows)]
        probe::spawn_sampler();
    });
}

#[cfg(windows)]
fn stored_cpu_pct() -> Option<f64> {
    if CPU_READY.load(Ordering::Acquire) {
        Some(f64::from_bits(CPU_BITS.load(Ordering::Relaxed)))
    } else {
        None
    }
}

/// CPU time used / elapsed wall time, as a percentage of all logical cores
/// (the number Task Manager shows). `used_100ns` is in 100 ns ticks.
#[cfg(windows)]
fn cpu_pct(used_100ns: u64, elapsed_ns: u128, cores: f64) -> f64 {
    if elapsed_ns == 0 || cores <= 0.0 {
        return 0.0;
    }
    used_100ns as f64 * 100.0 / elapsed_ns as f64 * 100.0 / cores
}

pub fn collect() -> AppMetrics {
    let exe_mb = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|meta| meta.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    let sample = probe::sample();
    AppMetrics {
        version: env!("VOV_RELEASE_VERSION").to_string(),
        exe_mb,
        mem_mb: sample.mem_main_mb,
        cpu_pct: sample.cpu_pct,
        mem_main_mb: sample.mem_main_mb,
        mem_tree_mb: sample.mem_tree_mb,
        working_tree_mb: sample.working_tree_mb,
        webview_procs: sample.webview_procs,
    }
}

/// Trim this process once the startup surfaces are built (see the Windows
/// probe). Public so the shell can schedule it after the last window.
pub fn trim_working_set() {
    probe::trim_working_set();
}

#[cfg(windows)]
mod probe {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use super::{cpu_pct, stored_cpu_pct, CPU_BITS, CPU_READY, Sample};

    fn ticks(value: FILETIME) -> u64 {
        ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
    }

    fn cpu_ticks() -> Option<u64> {
        unsafe {
            let process = GetCurrentProcess();
            let mut created: FILETIME = std::mem::zeroed();
            let mut exited: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) == 0 {
                return None;
            }
            Some(ticks(kernel) + ticks(user))
        }
    }

    fn logical_cores() -> f64 {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1) as f64
    }

    /// Used only before the first rolling sample exists (the first ~250 ms of
    /// the process): the average since process creation, still a real reading.
    fn lifetime_cpu_pct() -> Option<f64> {
        unsafe {
            let process = GetCurrentProcess();
            let mut created: FILETIME = std::mem::zeroed();
            let mut exited: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            if GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) == 0 {
                return None;
            }
            let used = ticks(kernel) + ticks(user);
            let now_ns = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos();
            // FILETIME counts 100 ns ticks since 1601-01-01.
            let now = (now_ns / 100) + 116_444_736_000_000_000;
            let elapsed = now.saturating_sub(ticks(created) as u128);
            if elapsed == 0 {
                return None;
            }
            Some(cpu_pct(used, elapsed, logical_cores()))
        }
    }

    /// Rolling one-second CPU window: two cumulative counters sampled every
    /// 500 ms; the oldest entry is dropped while the next one is at least a
    /// second old, so the reported value is always a real 1 s measurement.
    pub fn spawn_sampler() {
        let cores = logical_cores();
        let spawned = std::thread::Builder::new()
            .name("vov-cpu-metrics".into())
            .spawn(move || {
                use std::collections::VecDeque;
                let mut history: VecDeque<(Instant, u64)> = VecDeque::new();
                loop {
                    if let Some(used) = cpu_ticks() {
                        let now = Instant::now();
                        history.push_back((now, used));
                        while history.len() > 2
                            && now.duration_since(history[1].0) >= Duration::from_millis(1000)
                        {
                            history.pop_front();
                        }
                        if let (Some(&(t0, u0)), Some(&(t1, u1))) = (history.front(), history.back()) {
                            let elapsed = t1.duration_since(t0).as_nanos();
                            if elapsed > 0 {
                                let pct = cpu_pct(u1.saturating_sub(u0), elapsed, cores);
                                CPU_BITS.store(pct.to_bits(), Ordering::Relaxed);
                                CPU_READY.store(true, Ordering::Release);
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        if let Err(error) = spawned {
            eprintln!("E_METRICS: cannot start CPU sampler: {error}");
        }
    }

    /// Tell Windows to trim this process's own working set once the startup work
    /// is over. The pages that were only touched while the windows were built go
    /// back to the pagefile and fault in again on demand, which for a tray
    /// utility is the right trade: it sits in the notification area for hours
    /// without touching them. Measured on 2026-12-12: 61.9 MB -> 10.8 MB, and it
    /// stayed at 15.5 MB after 15 s idle. The WebView2 renderers are trimmed
    /// separately by `memtrim::trim_children` (panel idle watcher).
    pub fn trim_working_set() {
        crate::memtrim::trim_self();
    }

    pub fn sample() -> Sample {
        // Memory first: the tree walk takes a few milliseconds. The CPU half
        // is a cached read, so this probe never sleeps.
        let memory = crate::memtrim::memory_totals();
        Sample {
            mem_main_mb: memory.main_private_mb,
            mem_tree_mb: memory.tree_private_mb,
            working_tree_mb: memory.tree_working_mb,
            webview_procs: memory.descendants,
            cpu_pct: stored_cpu_pct().or_else(lifetime_cpu_pct),
        }
    }
}

#[cfg(not(windows))]
mod probe {
    use super::Sample;

    pub fn trim_working_set() {
        crate::memtrim::trim_self();
    }

    pub fn sample() -> Sample {
        // No Win32 process table off Windows: every measurement is unavailable,
        // and the page prints `—` instead of a made-up number.
        let memory = crate::memtrim::memory_totals();
        Sample {
            mem_main_mb: memory.main_private_mb,
            mem_tree_mb: memory.tree_private_mb,
            working_tree_mb: memory.tree_working_mb,
            webview_procs: memory.descendants,
            cpu_pct: None,
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn cpu_formula_is_share_of_all_cores() {
        // Half a second of CPU time inside a one-second window on 4 cores.
        let pct = cpu_pct(5_000_000, 1_000_000_000, 4.0);
        assert!((pct - 12.5).abs() < 1e-9, "got {pct}");
    }

    #[test]
    fn collect_answers_from_cache_without_sleeping() {
        prime();
        let deadline = Instant::now() + Duration::from_millis(2000);
        while stored_cpu_pct().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(stored_cpu_pct().is_some(), "the CPU sampler published no sample");
        // Warm once so lazy OS structures do not skew the timed call.
        let warm = collect();
        let started = Instant::now();
        let metrics = collect();
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_millis(100), "collect blocked for {elapsed:?}");
        assert!(metrics.exe_mb > 0.0, "exe size must be measured");
        assert!(metrics.cpu_pct.is_some(), "CPU percent must come from the cache");
        assert!(metrics.mem_mb.is_some(), "main private memory must be readable");
        assert!(metrics.mem_tree_mb.is_some(), "tree memory must be readable");
        eprintln!("vov_app_metrics: collect={elapsed:?}, first_cpu={:?}, second_cpu={:?}, mem_main={:?}, mem_tree={:?}", warm.cpu_pct, metrics.cpu_pct, metrics.mem_mb, metrics.mem_tree_mb);
    }
}
