//! Boot timeline.
//!
//! A tray utility is judged by how long it takes to become useful, so the
//! startup path records its own milestones instead of asking anyone to stopwatch
//! it. Marks are kept in memory (cheap, always on) and appended to
//! `%LOCALAPPDATA%\VOV\boot.log` when `VOV_BOOT_TRACE=1` (or `--boot-trace`) is
//! set; the file is truncated on the first mark of a run so it always describes
//! the launch that is running now.
//!
//! This is a diagnostic, not telemetry: nothing leaves the machine.

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static ORIGIN: OnceLock<Instant> = OnceLock::new();
static MARKS: Mutex<Vec<(u128, String)>> = Mutex::new(Vec::new());
/// Serializes the append itself. Without it the event loop, the read timer and
/// the window jobs interleaved half lines into boot.log, which made a timeline
/// read as if a task had taken nine minutes.
static LOG_WRITE: Mutex<()> = Mutex::new(());

fn trace_on() -> bool {
    std::env::var_os("VOV_BOOT_TRACE").is_some()
}

fn log_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|dir| dir.join("VOV").join("boot.log"))
}

/// Start the clock. Called once, before anything else in `run()`.
pub fn start() {
    let origin = ORIGIN.get_or_init(Instant::now);
    if trace_on() {
        if let Some(path) = log_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::remove_file(&path);
        }
    }
    let _ = origin;
    mark("run-start");
}

/// Record one milestone, in milliseconds since [start].
pub fn mark(name: &str) {
    let origin = ORIGIN.get_or_init(Instant::now);
    let ms = origin.elapsed().as_millis();
    if let Ok(mut marks) = MARKS.lock() {
        if marks.len() < 256 {
            marks.push((ms, name.to_string()));
        }
    }
    if !trace_on() {
        return;
    }
    let Some(path) = log_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(_guard) = LOG_WRITE.lock() else { return };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{ms}\t{name}");
    }
}

/// Record a milestone together with the thread that took it.
///
/// [mark] alone cannot answer the one question a window-lifecycle stall asks:
/// which thread is stuck and which thread is running something else meanwhile.
pub fn mark_t(name: &str) {
    let tid = format!("{:?}", std::thread::current().id());
    let tid = tid
        .strip_prefix("ThreadId(")
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or("?");
    mark(&format!("{name} @t{tid}"));
}

/// Every mark taken so far, in order. Used by `--report` style checks.
#[allow(dead_code)]
pub fn marks() -> Vec<(u128, String)> {
    MARKS.lock().map(|marks| marks.clone()).unwrap_or_default()
}
