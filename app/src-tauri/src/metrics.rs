//! One-shot process metrics for the About page (PRD §6.5).
//!
//! Values are measured, never copied from copy-deck numbers: the exe size comes
//! from the file on disk, memory and CPU from one probe. CPU comes from two
//! GetProcessTimes samples one second apart, divided by the logical core count;
//! memory now covers the whole process tree (this exe plus its WebView2
//! children), because the renderers hold the larger half of what the user sees
//! in Task Manager. A failed probe returns None so the page can print `—`
//! instead of inventing a figure.

use serde::Serialize;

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
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use super::Sample;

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
        // Memory first: the tree walk takes a few milliseconds, and it must stay
        // outside the CPU window, otherwise the enumeration would be charged to
        // the app as CPU. Both numbers come from this one probe, so there is
        // still exactly one sleep in the call.
        let memory = crate::memtrim::memory_totals();
        let mut sample = Sample {
            mem_main_mb: memory.main_private_mb,
            mem_tree_mb: memory.tree_private_mb,
            working_tree_mb: memory.tree_working_mb,
            webview_procs: memory.descendants,
            cpu_pct: None,
        };

        let Some(before) = cpu_ticks() else {
            return sample;
        };
        // A full second, and a share of the whole machine rather than of one
        // core: that is the number Task Manager shows and the number the user
        // compares against. A 250 ms sample of the main process jittered by a
        // tenth of a percent on an idle tray app even when nothing was running.
        let started = Instant::now();
        std::thread::sleep(Duration::from_millis(1000));
        let Some(after) = cpu_ticks() else {
            return sample;
        };
        let elapsed = started.elapsed().as_nanos().max(1) as f64;
        let used = after.saturating_sub(before) as f64 * 100.0; // 100 ns ticks
        let cores = std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1) as f64;
        sample.cpu_pct = Some(used / elapsed * 100.0 / cores);
        sample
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
