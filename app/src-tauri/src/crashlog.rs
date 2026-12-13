//! A local record of the last time this process died of a panic.
//!
//! The owner reported "it blinks a few times and then VOV quits" with nothing to
//! read afterwards: a windowed release build has no console, `hang.log` only
//! covers the watchdog's own exits, and a panic inside an `extern \"system\"`
//! callback aborts the process without a message anywhere the owner can find.
//! This hook writes one line before the default handler runs, so the next
//! occurrence is a fact instead of a guess.
//!
//! Local file only: no telemetry, no network, no user data beyond the panic text
//! and the source location it already contains.

#![cfg(windows)]

use std::io::Write;

fn path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|dir| dir.join("VOV").join("crash.log"))
}

fn note(line: &str) {
    let Some(path) = path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // A panic loop must not fill the disk: one file, rotated at 64 KiB.
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 64 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let stamp = vov_core::rules::now_millis();
        let _ = writeln!(file, "{stamp}\tpid={}\t{line}", std::process::id());
    }
}

/// Install the recorder. Call once, as early as possible in `run`.
pub fn install() {
    // A hook that is already installed (tests, a second call) is kept and
    // chained, never replaced: losing the previous handler loses evidence.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_else(|| "unknown location".to_string());
        note(&format!("PANIC at {at}: {info}"));
        previous(info);
    }));
}
