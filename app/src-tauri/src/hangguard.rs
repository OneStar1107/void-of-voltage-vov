//! UI-thread watchdog.
//!
//! The taskbar band lives in this process as a child of Explorer's taskbar, so a
//! UI thread that never comes back also stops answering Explorer's synchronous
//! window messages: the owner sees the whole taskbar freeze, VOV's tray icon
//! disappears, and only killing vov.exe brings the bar back (measured
//! 2026-12-11: Application Hang 1002, explorer.exe Cross-process with
//! P6=vov.exe, then vov.exe AppHangB1 52 s later).
//!
//! A blocked WebView2 COM call or a cross-process window message has no timeout,
//! so no amount of care removes every way the UI thread can stall. This watchdog
//! is the last line: if the event loop has not answered for ~16 s, it records a
//! diagnostic line and exits the process, which is the same thing the owner had
//! to do by hand — except it happens before the taskbar is stuck for minutes.
//!
//! It only arms 45 s after startup (WebView2 creation and the first scan are
//! legitimately slow) and it never fires while the process is shutting down.

#![cfg(windows)]

use std::io::Write;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

fn log_path() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|dir| dir.join("VOV").join("hang.log"))
}

fn note(line: &str) {
    let Some(path) = log_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Keep the file small: a hang is rare, an unbounded log is not useful.
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 256 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let stamp = vov_core::rules::now_millis();
        let _ = writeln!(file, "{stamp}\t{line}");
    }
}

/// Ask the event loop to run one no-op closure and wait for it.
///
/// No timeout is used on the send side: `send_user_message` only posts, and on
/// the event loop it runs inline. A false answer (the event loop is gone) is
/// treated as "not a hang" so an ordinary shutdown never trips the guard.
fn ping(app: &AppHandle, wait: Duration) -> bool {
    let (tx, rx) = mpsc::channel();
    let handle = app.clone();
    if handle
        .run_on_main_thread(move || {
            let _ = tx.send(());
        })
        .is_err()
    {
        return true;
    }
    rx.recv_timeout(wait).is_ok()
}

fn diagnostic(app: &AppHandle) -> String {
    let labels: Vec<String> = app.webview_windows().keys().cloned().collect();
    format!(
        "pid={} windows={:?}",
        std::process::id(),
        labels
    )
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Cold start: WebView2 environment, band host, tooltip and the first HID
        // scan can all take seconds. A stall during boot is not this guard's job.
        std::thread::sleep(Duration::from_secs(45));
        loop {
            /* A window operation that has been running for this long is the
               hang, not a slow build: on 2026-12-12 the loop sat inside one
               WebView2 creation while its nested message pump kept answering the
               ping below, so the ping alone would never have caught it. */
            let stalled = crate::uiop::stall_ms();
            if stalled > 20_000 {
                note(&format!(
                    "E_UIOP_STALL: a window operation has been running for {stalled} ms; exiting so the desktop is released ({})",
                    diagnostic(&app)
                ));
                std::process::exit(70);
            }
            let started = Instant::now();
            if !ping(&app, Duration::from_secs(5)) {
                // One slow frame is not a hang: give the loop a second, longer
                // window before deciding. A machine that slept sees a huge
                // elapsed time and is not killed either.
                let woke = ping(&app, Duration::from_secs(11));
                if !woke && started.elapsed() < Duration::from_secs(90) {
                    note(&format!(
                        "E_HANG: UI thread did not answer for ~16 s; exiting so Explorer is released ({})",
                        diagnostic(&app)
                    ));
                    std::process::exit(70);
                }
                if !woke {
                    note("W_HANG: long silence matched a sleep/resume window; not exiting");
                }
            }
            // One probe every 15 seconds: each probe posts a message that wakes
            // the event loop, and an idle tray utility should not wake it
            // thousands of times a day for no reason. The 45 s warm-up and the
            // 5 s + 11 s two-stage ping keep the same hang verdict.
            std::thread::sleep(Duration::from_secs(15));
        }
    });
}