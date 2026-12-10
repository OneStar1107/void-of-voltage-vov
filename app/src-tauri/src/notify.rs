//! The notification engine.
//!
//! 0.7.0 shipped every notification *preference* and no engine behind them: the
//! "send a test notification" button rendered an in-app toast and nothing ever
//! watched a level, so a dying mouse never announced itself. This module is the
//! missing consumer. It runs after every read, decides from the fresh snapshot
//! whether a device crossed a line, and hands the toast to the tray (a real
//! Windows notification, so it is visible while the panel is closed).
//!
//! Rules, all from PRD D7 / section 6.5:
//!   * notifyEnabled is the master switch for low-battery alerts;
//!   * threshold decides what "low" means (the state machine already used it,
//!     this reads the same verdict instead of re-comparing numbers);
//!   * fullAlert optionally announces "full" once;
//!   * one alert per device per kind per six hours;
//!   * quiet hours mute the toast but still record the notification (the UI can
//!     show that it happened);
//!   * gameDefer scans nothing and shows nothing while a full-screen window
//!     owns the foreground, then catches up once when it goes away.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager};
use vov_core::rules;
use vov_core::Snapshot;

use crate::AppState;

/// "one alert per device per six hours" (PRD section 6.5).
const DEDUPE_MS: i64 = 6 * 60 * 60 * 1000;
/// How soon the read loop wakes while a full-screen app is in front: it has to
/// notice the exit quickly enough to deliver the catch-up, but must not scan.
const DEFERRED_WAKE_SECS: u64 = 20;

struct Policy {
    /// "low:<device>" / "full:<device>" -> the last time it was delivered.
    last: HashMap<String, i64>,
    /// Alerts found while a full-screen app was in front, delivered on exit.
    pending: Vec<(String, Option<String>)>,
}

fn policy() -> &'static Mutex<Policy> {
    static POLICY: OnceLock<Mutex<Policy>> = OnceLock::new();
    POLICY.get_or_init(|| {
        Mutex::new(Policy {
            last: HashMap::new(),
            pending: Vec::new(),
        })
    })
}

/// Seed the six-hour memory from the notifications that survived a restart, so
/// closing and reopening VOV does not re-announce the same low level.
pub fn seed(snapshot: &Snapshot) {
    let Ok(mut state) = policy().lock() else { return };
    // The notification log itself is not persisted (it is a UI list that dies
    // with the process), so the six-hour memory lives in its own small file.
    for (key, at) in load_alerts() {
        let entry = state.last.entry(key).or_insert(at);
        if at > *entry {
            *entry = at;
        }
    }
    // A caller that still has notifications in hand (tests, a future persisted
    // log) can seed the same map; the newest timestamp wins.
    for note in &snapshot.notifs {
        if !matches!(note.kind.as_str(), "low" | "full") {
            continue;
        }
        let key = key_of(&note.kind, note.dev.as_deref());
        let entry = state.last.entry(key).or_insert(note.t);
        if note.t > *entry {
            *entry = note.t;
        }
    }
}

/// Where the six-hour alert memory is kept. Small, human-readable, and not part
/// of the device state: a corrupt file only costs one possible duplicate alert.
fn alerts_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(
        std::path::PathBuf::from(base)
            .join("VOV")
            .join("notify-state.json"),
    )
}

fn load_alerts() -> HashMap<String, i64> {
    let Some(path) = alerts_path() else {
        return HashMap::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_alerts(map: &HashMap<String, i64>) {
    let Some(path) = alerts_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(map) {
        let _ = std::fs::write(path, text);
    }
}

fn key_of(kind: &str, device: Option<&str>) -> String {
    format!("{kind}:{}", device.unwrap_or("-"))
}

/// A real Windows toast, through the tray module (which owns the hidden window
/// Shell_NotifyIcon talks to).
pub fn show(title: &str, body: &str, device: Option<&str>) -> bool {
    crate::traydev::balloon(title, body, device)
}

/// Show one notification the user asked for directly (the settings test button
/// or the command-line verification hook). Unlike a scheduled alert this is not
/// deduplicated and quiet hours do not silence it: the user just pressed it.
pub fn send_manual(app: &AppHandle, kind: &str, device: Option<&str>) -> Result<(), String> {
    let notification = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "E_STATE_LOCK".to_string())?;
        store.notify(kind, device).map_err(|error| error.to_string())?
    };
    show(&notification.title, &notification.body, device);
    Ok(())
}

/// The read timer asks this before scanning: a full-screen game or presentation
/// is in front and the user asked VOV to stay out of the way.
pub fn read_is_deferred(app: &AppHandle) -> bool {
    if !game_defer_enabled(app) {
        return false;
    }
    fullscreen_active()
}

/// Whether there is an alert waiting for the read deferral to end.
pub fn has_pending() -> bool {
    policy().lock().map(|state| !state.pending.is_empty()).unwrap_or(false)
}

fn game_defer_enabled(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else { return false };
    store
        .snapshot()
        .map(|snapshot| snapshot.prefs.game_defer)
        .unwrap_or(false)
}

/// The single entry point from a read: probe::discover calls it with the
/// snapshot it just built, after the store lock is gone.
pub fn after_read(app: &AppHandle, snapshot: &Snapshot) {
    let prefs = &snapshot.prefs;
    let deferred = prefs.game_defer && fullscreen_active();

    if !prefs.notify_enabled {
        // Master off: nothing queued behind the switch survives, otherwise
        // turning alerts off and on again would spill old levels.
        if let Ok(mut state) = policy().lock() {
            state.pending.clear();
        }
        return;
    }

    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for view in &snapshot.devices {
        if view.device.hidden {
            continue;
        }
        let low = view.state == "low";
        // "Full" is the state machine's own verdict (100 %, not charging).
        // A device sitting on power at 100 % reads as charging in some paths,
        // so that pair is accepted too rather than only the Full enum.
        let full = view.state == "full"
            || (view.device.battery == Some(100) && view.state == "charging");
        if low {
            found.push(("low".to_string(), Some(view.device.id.clone())));
        }
        if full && prefs.full_alert {
            found.push(("full".to_string(), Some(view.device.id.clone())));
        }
    }

    if deferred {
        if let Ok(mut state) = policy().lock() {
            for candidate in found {
                if !state.pending.contains(&candidate) {
                    state.pending.push(candidate);
                }
            }
        }
        return;
    }

    let queued = match policy().lock() {
        Ok(mut state) => std::mem::take(&mut state.pending),
        Err(_) => Vec::new(),
    };
    // Queued first: they describe the moment the user asked about, even if the
    // catch-up read already moved the level.
    for (kind, device) in queued {
        deliver(app, &kind, device.as_deref());
    }
    for (kind, device) in found {
        deliver(app, &kind, device.as_deref());
    }
}

fn deliver(app: &AppHandle, kind: &str, device: Option<&str>) {
    let key = key_of(kind, device);
    let now = rules::now_millis();
    {
        let Ok(mut state) = policy().lock() else { return };
        if let Some(last) = state.last.get(&key) {
            if now.saturating_sub(*last) < DEDUPE_MS {
                return;
            }
        }
        state.last.insert(key, now);
        // Persist the memory before the toast is requested, so a crash between
        // the two does not re-announce the same level on the next launch.
        save_alerts(&state.last);
    }

    let notification = {
        let state = app.state::<AppState>();
        let Ok(mut store) = state.store.lock() else { return };
        match store.notify(kind, device) {
            Ok(notification) => notification,
            Err(error) => {
                eprintln!("E_NOTIFY: {kind}: {error}");
                return;
            }
        }
    };

    // Quiet hours: the store already recorded it with muted = true, and the
    // PRD says the toast is the only thing that goes quiet.
    if !notification.muted {
        if !show(&notification.title, &notification.body, device) {
            eprintln!("E_NOTIFY: the tray balloon was refused");
        }
    }

    // The settings page shows the notification log; push the new state without
    // repainting every surface (the read that triggered this already did).
    let snapshot = {
        let state = app.state::<AppState>();
        let Ok(store) = state.store.lock() else { return };
        store.snapshot().ok()
    };
    if let Some(snapshot) = snapshot {
        let _ = app.emit("vov://state", &snapshot);
    }
}

/// Whether the foreground window covers its monitor and is not the shell.
///
/// Deliberately structural instead of a process-name list: the PRD says "games
/// and presentations", which is any full-screen top-level window. Explorer's
/// desktop, the taskbar and VOV's own windows are excluded so a maximised
/// Explorer window or this app's own panel cannot pause the timer forever.
pub fn fullscreen_active() -> bool {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
    };

    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut class = [0u16; 96];
        let length = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..length.max(0) as usize]);
        if matches!(
            class.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "ForegroundStaging"
                | "MultitaskingViewFrame"
                | "XamlExplorerHostIslandWindow"
        ) {
            return false;
        }
        if IsIconic(hwnd) != 0 {
            return false;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return false;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let area = info.rcMonitor;
        rect.left <= area.left
            && rect.top <= area.top
            && rect.right >= area.right
            && rect.bottom >= area.bottom
    }
}

/// Wake interval while a read is deferred (exposed so the timer and the
/// notification engine cannot disagree about how often the exit is checked).
pub fn deferred_wake() -> std::time::Duration {
    std::time::Duration::from_secs(DEFERRED_WAKE_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedupe_key_separates_kinds_and_devices() {
        assert_ne!(key_of("low", Some("d1")), key_of("full", Some("d1")));
        assert_ne!(key_of("low", Some("d1")), key_of("low", Some("d2")));
        assert_eq!(key_of("low", None), "low:-");
    }
}
