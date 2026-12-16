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
//!   * every alert has its own switch: notifyEnabled covers "low", fullAlert
//!     covers "full", chargeAlert covers "charge". They used to share the
//!     low-battery switch, which meant "also alert when full" could not be
//!     turned on without turning low-battery alerts on as well;
//!   * threshold decides what "low" means (the state machine already used it,
//!     this reads the same verdict instead of re-comparing numbers);
//!   * the charge alert is one per charge session: it fires on the transition
//!     into Charging / FullOnPower from a known not-on-power verdict, so a device
//!     that stays plugged in never repeats and the six-hour rule does not apply;
//!   * one "low" / "full" alert per device per kind per six hours;
//!   * quiet hours mute the toast but still record the notification (the UI can
//!     show that it happened);
//!   * gameDefer scans nothing and shows nothing while a full-screen window
//!     owns the foreground, then catches up once when it goes away.
//!
//! Delivery is proven, not assumed: show() waits for the tray thread to answer
//! Shell_NotifyIcon, so a refused toast is reported instead of looking sent.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use vov_core::rules;
use vov_core::{DeviceState, DeviceView, Prefs, Snapshot};

use crate::AppState;

/// "one alert per device per kind per six hours" (PRD section 6.5). The charge
/// alert is deliberately outside it: its per-device power memory already makes
/// it once per charge session.
const DEDUPE_MS: i64 = 6 * 60 * 60 * 1000;
/// How soon the read loop wakes while a full-screen app is in front: it has to
/// notice the exit quickly enough to deliver the catch-up, but must not scan.
const DEFERRED_WAKE_SECS: u64 = 20;
/// Spacing between the self-test toasts. Windows keeps one balloon per notifier
/// and a second one arriving immediately replaces the first, so a self-test that
/// fired all three at once would only ever show the last.
const SELFTEST_GAP_MS: u64 = 900;

/// One alert a read decided to raise.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Alert {
    /// "low", "full" or "charge".
    kind: &'static str,
    device: String,
}

impl Alert {
    fn key(&self) -> String {
        key_of(self.kind, Some(self.device.as_str()))
    }
}

struct Policy {
    /// "low:<device>" / "full:<device>" -> the last time it was delivered.
    last: HashMap<String, i64>,
    /// Alerts found while a full-screen app was in front, delivered on exit.
    pending: Vec<Alert>,
    /// The last honest "on power" verdict per device, for the charge alert.
    ///
    /// Absent means "no verdict seen yet". A read that cannot tell the power
    /// state leaves the entry alone instead of forgetting it, so a receiver that
    /// drops offline and comes back on the same cable is not a new charge
    /// session.
    power: HashMap<String, bool>,
    /// Device ids with a pending "remind me later" deadline for low alerts.
    snooze_until: HashMap<String, i64>,
    /// Device ids whose low alerts stay muted until the device is on power.
    muted_until_charge: HashSet<String>,
}

fn policy() -> &'static Mutex<Policy> {
    static POLICY: OnceLock<Mutex<Policy>> = OnceLock::new();
    POLICY.get_or_init(|| {
        Mutex::new(Policy {
            last: HashMap::new(),
            pending: Vec::new(),
            power: HashMap::new(),
            snooze_until: HashMap::new(),
            muted_until_charge: HashSet::new(),
        })
    })
}

/// On-disk envelope for alert memory. `version` distinguishes it from the old
/// flat `{"low:<id>": timestamp}` map, which is still accepted when loading.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedPolicy {
    version: u8,
    #[serde(default)]
    last: HashMap<String, i64>,
    #[serde(default)]
    snooze_until: HashMap<String, i64>,
    #[serde(default)]
    muted_until_charge: HashSet<String>,
}

impl Default for SavedPolicy {
    fn default() -> Self {
        Self {
            version: 2,
            last: HashMap::new(),
            snooze_until: HashMap::new(),
            muted_until_charge: HashSet::new(),
        }
    }
}

/// The public, serializable view of one device's alert actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertActionState {
    pub snooze_until: Option<i64>,
    pub muted_until_charge: bool,
}

/// Seed the six-hour memory from the notifications that survived a restart, so
/// closing and reopening VOV does not re-announce the same low level.
pub fn seed(snapshot: &Snapshot) {
    let Ok(mut state) = policy().lock() else { return };
    // The notification log itself is not persisted (it is a UI list that dies
    // with the process), so the six-hour memory lives in its own small file.
    let saved = load_policy();
    for (key, at) in saved.last {
        let entry = state.last.entry(key).or_insert(at);
        if at > *entry {
            *entry = at;
        }
    }
    let now = rules::now_millis();
    for (id, until) in saved.snooze_until {
        if until > now {
            let entry = state.snooze_until.entry(id).or_insert(until);
            if until > *entry {
                *entry = until;
            }
        }
    }
    for id in saved.muted_until_charge {
        state.muted_until_charge.insert(id);
    }
    // A caller that still has notifications in hand (tests, a future persisted
    // log) can seed the same map; the newest timestamp wins. "charge" is not in
    // this map: it is per session, not per six hours.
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

fn load_policy() -> SavedPolicy {
    let Some(path) = alerts_path() else {
        return SavedPolicy::default();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return SavedPolicy::default();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return SavedPolicy::default();
    };
    if value.get("version").and_then(serde_json::Value::as_u64) == Some(2) {
        return serde_json::from_value::<SavedPolicy>(value).unwrap_or_default();
    }
    // Legacy flat map: preserve the six-hour memory across upgrade.
    match serde_json::from_value::<HashMap<String, i64>>(value) {
        Ok(last) => SavedPolicy {
            last,
            ..SavedPolicy::default()
        },
        Err(_) => SavedPolicy::default(),
    }
}

fn save_policy(state: &Policy) {
    let Some(path) = alerts_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let saved = SavedPolicy {
        version: 2,
        last: state.last.clone(),
        snooze_until: state.snooze_until.clone(),
        muted_until_charge: state.muted_until_charge.clone(),
    };
    if let Ok(text) = serde_json::to_string(&saved) {
        let _ = std::fs::write(path, text);
    }
}

fn key_of(kind: &str, device: Option<&str>) -> String {
    format!("{kind}:{}", device.unwrap_or("-"))
}

/// Whether a key may fire again. A missing entry has never been delivered.
fn is_due(last: Option<i64>, now: i64, window_ms: i64) -> bool {
    match last {
        Some(at) => now.saturating_sub(at) >= window_ms,
        None => true,
    }
}

/// Whether a low-battery alert may fire now. Mute-until-charge always wins;
/// an active snooze holds it back, while an expired snooze makes exactly this
/// check due even when the six-hour dedupe window has not elapsed yet.
fn low_alert_due(
    last: Option<i64>,
    snooze_until: Option<i64>,
    muted_until_charge: bool,
    now_ms: i64,
) -> bool {
    if muted_until_charge {
        return false;
    }
    match snooze_until {
        Some(until) if now_ms < until => false,
        Some(_) => true,
        None => is_due(last, now_ms, DEDUPE_MS),
    }
}

/// A low candidate respects the snapshot's special states (unlinked, asleep,
/// charging) while also evaluating the per-device threshold directly. The
/// store already builds `view.state` with that override; this fallback keeps
/// the rule pure and testable for snapshots constructed by a caller.
fn low_candidate(view: &DeviceView, prefs: &Prefs) -> bool {
    if view.state == "low" {
        return true;
    }
    if view.state != "ok" {
        return false;
    }
    rules::state_of(&view.device, prefs.low_threshold_for(&view.device.id)) == DeviceState::Low
}

fn snooze_deadline(now_ms: i64, minutes: i64) -> Result<i64, String> {
    if !(1..=24 * 60).contains(&minutes) {
        return Err("E_NOTIFY_SNOOZE_RANGE".to_string());
    }
    Ok(now_ms.saturating_add(minutes.saturating_mul(60_000)))
}

/// Which preference switch owns one alert kind.
///
/// The two switches were once one, so this is also the record of that split:
/// "full" answers to fullAlert and "charge" to chargeAlert, and neither is
/// silenced by turning the low-battery alert off.
fn alert_enabled(kind: &str, prefs: &Prefs) -> bool {
    match kind {
        "low" => prefs.notify_enabled,
        "full" => prefs.full_alert,
        "charge" => prefs.charge_alert,
        _ => false,
    }
}

/// The power verdict as a three-way answer: on power, not on power, cannot tell.
///
/// "offline" and "unknown" answer None on purpose. The power machine freezes the
/// last verdict instead of discarding it when a device stops answering, and the
/// charge memory has to freeze with it or a sleeping receiver would look like a
/// new charge session every time it wakes up.
fn on_power(power: &str) -> Option<bool> {
    match power {
        "charging" | "fullOnPower" => Some(true),
        "poweredIdle" | "unplugged" => Some(false),
        _ => None,
    }
}

/// Whether this read is the moment the charge alert should fire.
///
/// A transition needs evidence of the previous verdict, so the first sighting of
/// a device only records it: opening VOV while a mouse is already charging is
/// not "started charging".
fn charge_transition(previous: Option<bool>, now: Option<bool>) -> bool {
    matches!((previous, now), (Some(false), Some(true)))
}

/// "Full" is the state machine's own verdict (100 %, not charging). A device
/// sitting on power at 100 % reads as charging in some paths, so that pair is
/// accepted too rather than only the Full enum.
fn is_full(view: &DeviceView) -> bool {
    view.state == "full" || (view.device.battery == Some(100) && view.state == "charging")
}

/// Combine the alerts held back while a full-screen app was in front with the
/// ones this read found.
///
/// Queued first: they describe the moment the user asked about, even if the
/// catch-up read already moved the level. One entry per kind+device, and only
/// kinds the live preferences still allow - turning a switch off must not leak
/// an alert that was queued before it.
fn merge_queue(queued: Vec<Alert>, found: Vec<Alert>, prefs: &Prefs) -> Vec<Alert> {
    let mut plan: Vec<Alert> = Vec::new();
    for alert in queued.into_iter().chain(found) {
        if !alert_enabled(alert.kind, prefs) {
            continue;
        }
        if plan.iter().any(|kept| kept == &alert) {
            continue;
        }
        plan.push(alert);
    }
    plan
}

/// A real Windows toast, through the tray module (which owns the hidden window
/// Shell_NotifyIcon talks to).
///
/// The bool is the shell's answer, so a toast the tray thread could not register
/// is reported instead of assumed sent.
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
    if !show(&notification.title, &notification.body, device) {
        return Err("E_NOTIFY: the shell refused the toast".to_string());
    }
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

    if !(prefs.notify_enabled || prefs.full_alert || prefs.charge_alert) {
        // Every switch off: nothing queued behind them survives, otherwise
        // turning an alert off and on again would spill old levels.
        if let Ok(mut state) = policy().lock() {
            state.pending.clear();
        }
        return;
    }

    let deferred = prefs.game_defer && fullscreen_active();
    let plan = {
        let Ok(mut state) = policy().lock() else { return };
        let mut found: Vec<Alert> = Vec::new();
        let mut actions_changed = false;
        for view in &snapshot.devices {
            if view.device.hidden {
                continue;
            }
            let id = &view.device.id;
            if alert_enabled("low", prefs) && low_candidate(view, prefs) {
                found.push(Alert {
                    kind: "low",
                    device: id.clone(),
                });
            }
            if alert_enabled("full", prefs) && is_full(view) {
                found.push(Alert {
                    kind: "full",
                    device: id.clone(),
                });
            }
            // A read that cannot tell the power state leaves the memory alone.
            if let Some(power) = on_power(&view.power) {
                let previous = state.power.insert(id.clone(), power);
                if power {
                    // Reaching power resolves both low-alert actions and re-arms
                    // the low dedupe window for the next discharge session.
                    if state.muted_until_charge.remove(id) {
                        actions_changed = true;
                    }
                    if state.snooze_until.remove(id).is_some() {
                        actions_changed = true;
                    }
                    if state.last.remove(&key_of("low", Some(id))).is_some() {
                        actions_changed = true;
                    }
                }
                if alert_enabled("charge", prefs) && charge_transition(previous, Some(power)) {
                    found.push(Alert {
                        kind: "charge",
                        device: id.clone(),
                    });
                }
            }
        }

        if actions_changed {
            save_policy(&state);
        }

        if deferred {
            for candidate in found {
                if !state.pending.contains(&candidate) {
                    state.pending.push(candidate);
                }
            }
            return;
        }
        let queued = std::mem::take(&mut state.pending);
        merge_queue(queued, found, prefs)
    };

    for alert in plan {
        deliver(app, &alert);
    }
}

fn deliver(app: &AppHandle, alert: &Alert) {
    let now = rules::now_millis();
    {
        let Ok(mut state) = policy().lock() else { return };
        // The charge alert is one per charge session, so it does not consult the
        // six-hour map: the power memory already guarantees one toast per
        // transition.
        if alert.kind == "low" {
            let snooze_until = state.snooze_until.get(&alert.device).copied();
            let muted = state.muted_until_charge.contains(&alert.device);
            if !low_alert_due(
                state.last.get(&alert.key()).copied(),
                snooze_until,
                muted,
                now,
            ) {
                return;
            }
            if snooze_until.is_some() {
                state.snooze_until.remove(&alert.device);
            }
            state.last.insert(alert.key(), now);
            // Persist the memory before the toast is requested, so a crash
            // between the two does not re-announce the same level next launch.
            save_policy(&state);
        } else if alert.kind != "charge" {
            if !is_due(state.last.get(&alert.key()).copied(), now, DEDUPE_MS) {
                return;
            }
            state.last.insert(alert.key(), now);
            save_policy(&state);
        }
    }

    let notification = {
        let state = app.state::<AppState>();
        let Ok(mut store) = state.store.lock() else { return };
        match store.notify(alert.kind, Some(alert.device.as_str())) {
            Ok(notification) => notification,
            Err(error) => {
                eprintln!("E_NOTIFY: {}: {error}", alert.kind);
                return;
            }
        }
    };

    // Quiet hours: the store already recorded it with muted = true, and the PRD
    // says the toast is the only thing that goes quiet.
    if !notification.muted
        && !show(
            &notification.title,
            &notification.body,
            Some(alert.device.as_str()),
        )
    {
        eprintln!("E_NOTIFY: the shell refused the {} toast", alert.kind);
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
        crate::band_host::refresh(app);
    }
}

fn device_exists(app: &AppHandle, device_id: &str) -> Result<(), String> {
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK".to_string())?;
    if store.by_id(device_id).is_none() {
        return Err("E_DEVICE_NOT_FOUND".to_string());
    }
    Ok(())
}

/// Remind again about one device's low battery after `minutes` (1..=1440).
/// This is an IPC-ready action: the UI can wrap it in a Tauri command.
pub fn snooze_device(app: &AppHandle, device_id: &str, minutes: i64) -> Result<i64, String> {
    let deadline = snooze_deadline(rules::now_millis(), minutes)?;
    device_exists(app, device_id)?;
    let mut state = policy().lock().map_err(|_| "E_NOTIFY_LOCK".to_string())?;
    state.muted_until_charge.remove(device_id);
    state.snooze_until.insert(device_id.to_string(), deadline);
    save_policy(&state);
    Ok(deadline)
}

/// Suppress low-battery alerts for one device until it is observed on power.
pub fn mute_device_until_charge(app: &AppHandle, device_id: &str) -> Result<(), String> {
    device_exists(app, device_id)?;
    let mut state = policy().lock().map_err(|_| "E_NOTIFY_LOCK".to_string())?;
    state.snooze_until.remove(device_id);
    state.muted_until_charge.insert(device_id.to_string());
    save_policy(&state);
    Ok(())
}

/// Cancel both snooze and mute-until-charge for a device.
pub fn clear_device_actions(app: &AppHandle, device_id: &str) -> Result<(), String> {
    device_exists(app, device_id)?;
    let mut state = policy().lock().map_err(|_| "E_NOTIFY_LOCK".to_string())?;
    let changed = state.snooze_until.remove(device_id).is_some()
        || state.muted_until_charge.remove(device_id);
    if changed {
        save_policy(&state);
    }
    Ok(())
}

/// Current per-device low-alert actions for an IPC/snapshot bridge.
pub fn alert_actions(device_id: &str) -> AlertActionState {
    let Ok(state) = policy().lock() else {
        return AlertActionState::default();
    };
    AlertActionState {
        snooze_until: state.snooze_until.get(device_id).copied(),
        muted_until_charge: state.muted_until_charge.contains(device_id),
    }
}

/// Show one real toast per alert kind, for the hidden --notify-test flag.
///
/// Outside every rule a scheduled alert follows: no six-hour memory, no quiet
/// hours, no preference gate. Its whole purpose is to prove the delivery path
/// from a terminal, so it reports what the shell answered instead of assuming
/// the toast appeared. The sentences come from the same builders a real alert
/// uses, with a plausible level for each kind.
pub fn selftest(app: &AppHandle) -> Result<(), String> {
    // One real device when there is one, so the sample reads like the machine it
    // runs on; the fallback name covers a machine with nothing attached.
    let sample = {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| "E_STATE_LOCK".to_string())?;
        let snapshot = store.snapshot().map_err(|error| error.to_string())?;
        snapshot
            .devices
            .iter()
            .find(|view| !view.device.hidden)
            .map(|view| {
                (
                    view.device.id.clone(),
                    view.device.name.zh.clone(),
                    view.device.name.en.clone(),
                    view.device.battery,
                )
            })
    };
    let (device_id, name_zh, name_en, battery) = match sample {
        Some((id, zh, en, level)) => (Some(id), zh, en, level),
        None => (
            None,
            "示例设备".to_string(),
            "Sample device".to_string(),
            None,
        ),
    };

    let mut refused: Vec<&str> = Vec::new();
    let plan: [(&str, i32); 3] = [
        ("low", 12),
        ("full", 100),
        ("charge", battery.unwrap_or(55)),
    ];
    for (index, &(kind, level)) in plan.iter().enumerate() {
        if index > 0 {
            // One balloon per notifier at a time: without the gap the second
            // toast replaces the first and the test proves less than it claims.
            std::thread::sleep(std::time::Duration::from_millis(SELFTEST_GAP_MS));
        }
        let notification = {
            let state = app.state::<AppState>();
            let mut store = state.store.lock().map_err(|_| "E_STATE_LOCK".to_string())?;
            store
                .record_notification(
                    kind,
                    device_id.as_deref(),
                    Some((name_zh.as_str(), name_en.as_str())),
                    Some(level),
                )
                .map_err(|error| error.to_string())?
        };
        if !show(&notification.title, &notification.body, device_id.as_deref()) {
            refused.push(kind);
        }
    }

    if refused.is_empty() {
        Ok(())
    } else {
        Err(format!("E_NOTIFY_SELFTEST: refused {refused:?}"))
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

    /// The shipped defaults, parsed through the same path the app uses. A field
    /// added to Prefs and forgotten in app/data/prefs.default.json (or the other
    /// way round) fails here instead of at runtime.
    fn defaults() -> Prefs {
        let raw = include_str!("../../data/prefs.default.json");
        let value: serde_json::Value =
            serde_json::from_str(raw).expect("prefs.default.json is valid JSON");
        let defaults = value.get("defaults").expect("defaults object exists");
        Prefs::from_defaults_json(defaults).expect("defaults match the Rust Prefs struct")
    }

    fn alert(kind: &'static str, device: &str) -> Alert {
        Alert {
            kind,
            device: device.to_string(),
        }
    }

    #[test]
    fn dedupe_key_separates_kinds_and_devices() {
        assert_ne!(key_of("low", Some("d1")), key_of("full", Some("d1")));
        assert_ne!(key_of("low", Some("d1")), key_of("low", Some("d2")));
        assert_ne!(key_of("charge", Some("d1")), key_of("low", Some("d1")));
        assert_eq!(key_of("low", None), "low:-");
    }

    #[test]
    fn six_hour_window_is_per_key() {
        let now = 10 * DEDUPE_MS;
        assert!(is_due(None, now, DEDUPE_MS));
        assert!(!is_due(Some(now - DEDUPE_MS + 1), now, DEDUPE_MS));
        assert!(is_due(Some(now - DEDUPE_MS), now, DEDUPE_MS));
        // A clock that moved backwards must not re-announce anything.
        assert!(!is_due(Some(now + DEDUPE_MS), now, DEDUPE_MS));
    }

    #[test]
    fn quiet_hours_cross_midnight() {
        let mut prefs = defaults();
        prefs.dnd_enabled = true;
        prefs.dnd_from = "23:00".to_string();
        prefs.dnd_to = "08:00".to_string();
        assert!(rules::in_dnd(&prefs, 23 * 60), "the start minute is inside");
        assert!(rules::in_dnd(&prefs, 23 * 60 + 30));
        assert!(rules::in_dnd(&prefs, 0));
        assert!(rules::in_dnd(&prefs, 7 * 60 + 59));
        assert!(!rules::in_dnd(&prefs, 8 * 60), "the end minute is outside");
        assert!(!rules::in_dnd(&prefs, 12 * 60));
        assert!(!rules::in_dnd(&prefs, 22 * 60 + 59));
    }

    #[test]
    fn quiet_hours_within_one_day() {
        let mut prefs = defaults();
        prefs.dnd_enabled = true;
        prefs.dnd_from = "09:00".to_string();
        prefs.dnd_to = "17:00".to_string();
        assert!(!rules::in_dnd(&prefs, 8 * 60 + 59));
        assert!(rules::in_dnd(&prefs, 9 * 60));
        assert!(rules::in_dnd(&prefs, 16 * 60 + 59));
        assert!(!rules::in_dnd(&prefs, 17 * 60));
        prefs.dnd_enabled = false;
        assert!(!rules::in_dnd(&prefs, 12 * 60));
    }

    #[test]
    fn each_alert_answers_to_its_own_switch() {
        let mut prefs = defaults();
        assert!(alert_enabled("low", &prefs));
        assert!(!alert_enabled("full", &prefs), "fullAlert ships off");
        assert!(alert_enabled("charge", &prefs), "chargeAlert ships on");

        prefs.notify_enabled = false;
        assert!(!alert_enabled("low", &prefs));
        assert!(alert_enabled("charge", &prefs));

        prefs.full_alert = true;
        prefs.charge_alert = false;
        assert!(alert_enabled("full", &prefs));
        assert!(!alert_enabled("charge", &prefs));
        assert!(!alert_enabled("test", &prefs), "a manual toast has no switch");
    }

    #[test]
    fn queued_alerts_flush_once_and_keep_their_order() {
        let mut prefs = defaults();
        prefs.full_alert = true;
        prefs.notify_enabled = false;
        let queued = vec![alert("low", "d1"), alert("charge", "d2")];
        let found = vec![alert("low", "d1"), alert("full", "d3")];
        let plan = merge_queue(queued, found, &prefs);
        // The queued "low" is dropped because the switch went off while it
        // waited; the rest keeps queued-before-found order and drops the repeat.
        assert_eq!(plan, vec![alert("charge", "d2"), alert("full", "d3")]);
    }

    #[test]
    fn queued_alerts_never_duplicate_a_fresh_one() {
        let prefs = defaults();
        let queued = vec![alert("charge", "d1"), alert("charge", "d1")];
        let found = vec![alert("charge", "d1")];
        assert_eq!(
            merge_queue(queued, found, &prefs),
            vec![alert("charge", "d1")]
        );
    }

    #[test]
    fn charge_fires_only_on_a_transition() {
        // First sighting learns the verdict instead of announcing it: opening VOV
        // on a mouse that is already charging is not a new charge session.
        assert!(!charge_transition(None, Some(true)));
        // Staying on power never repeats.
        assert!(!charge_transition(Some(true), Some(true)));
        // Plugged in.
        assert!(charge_transition(Some(false), Some(true)));
        // Unplugged, or still unplugged, says nothing.
        assert!(!charge_transition(Some(true), Some(false)));
        assert!(!charge_transition(Some(false), Some(false)));
        // A read that cannot tell changes nothing.
        assert!(!charge_transition(Some(true), None));
        assert!(!charge_transition(None, None));
    }

    #[test]
    fn power_verdicts_map_to_on_power() {
        assert_eq!(on_power("charging"), Some(true));
        assert_eq!(on_power("fullOnPower"), Some(true));
        assert_eq!(on_power("poweredIdle"), Some(false));
        assert_eq!(on_power("unplugged"), Some(false));
        // Freeze the memory rather than forgetting it: an offline receiver that
        // comes back charging must not look like a new session.
        assert_eq!(on_power("offline"), None);
        assert_eq!(on_power("unknown"), None);
    }

    #[test]
    fn per_device_low_threshold_overrides_the_global_value() {
        let mut prefs = defaults();
        assert_eq!(prefs.low_threshold_for("d1"), prefs.threshold());
        prefs
            .set_low_threshold_override("d1", Some(35))
            .expect("valid override");
        assert_eq!(prefs.low_threshold_for("d1"), 35);
        assert_eq!(prefs.low_threshold_for("d2"), prefs.threshold());
        assert!(prefs.set_low_threshold_override("d1", Some(51)).is_err());
        assert!(prefs.set_low_threshold_override("d1", Some(4)).is_err());
        prefs
            .set_low_threshold_override("d1", None)
            .expect("clear override");
        assert_eq!(prefs.low_threshold_for("d1"), prefs.threshold());
    }

    #[test]
    fn snooze_and_mute_hold_low_alerts_until_their_gate_opens() {
        let now = 1_700_000_000_000i64;
        let previous = now - 60_000;
        // Inside the six-hour window a plain repeat is suppressed.
        assert!(!low_alert_due(Some(previous), None, false, now));
        // Snooze suppresses until its deadline, then wins over the six-hour map.
        assert!(!low_alert_due(Some(previous), Some(now + 10 * 60_000), false, now));
        assert!(low_alert_due(Some(previous), Some(now), false, now));
        // Mute-until-charge suppresses even an expired snooze / old dedupe.
        assert!(!low_alert_due(Some(previous), Some(now - 1), true, now));
        assert!(!low_alert_due(None, None, true, now));
        assert_eq!(snooze_deadline(now, 20).expect("valid"), now + 20 * 60_000);
        assert!(snooze_deadline(now, 0).is_err());
        assert!(snooze_deadline(now, 24 * 60 + 1).is_err());
    }
}
