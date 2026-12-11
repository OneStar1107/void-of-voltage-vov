//! One-shot process metrics for the About page (PRD §6.5).
//!
//! Values are measured, never copied from copy-deck numbers: the exe size comes
//! from the file on disk, memory from GetProcessMemoryInfo, CPU from two
//! GetProcessTimes samples 250 ms apart. A failed probe returns None so the page
//! can print `—` instead of inventing a figure.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMetrics {
    pub version: String,
    pub exe_mb: f64,
    pub mem_mb: Option<f64>,
    pub cpu_pct: Option<f64>,
}

pub fn collect() -> AppMetrics {
    let exe_mb = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|meta| meta.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    let (mem_mb, cpu_pct) = probe::sample();
    AppMetrics {
        version: env!("VOV_RELEASE_VERSION").to_string(),
        exe_mb,
        mem_mb,
        cpu_pct,
    }
}

#[cfg(windows)]
mod probe {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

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

    pub fn sample() -> (Option<f64>, Option<f64>) {
        let memory = unsafe {
            let process = GetCurrentProcess();
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if GetProcessMemoryInfo(process, &mut counters, counters.cb) != 0 {
                Some(counters.WorkingSetSize as f64 / (1024.0 * 1024.0))
            } else {
                None
            }
        };

        let Some(before) = cpu_ticks() else {
            return (memory, None);
        };
        let started = Instant::now();
        std::thread::sleep(Duration::from_millis(250));
        let Some(after) = cpu_ticks() else {
            return (memory, None);
        };
        let elapsed = started.elapsed().as_nanos().max(1) as f64;
        let used = after.saturating_sub(before) as f64 * 100.0; // 100 ns ticks
        (memory, Some(used / elapsed * 100.0))
    }
}

#[cfg(not(windows))]
mod probe {
    pub fn sample() -> (Option<f64>, Option<f64>) {
        (None, None)
    }
}
