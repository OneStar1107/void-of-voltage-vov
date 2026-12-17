use std::sync::{Mutex, MutexGuard};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use vov_core::diag::{DiagHints, DiagSession, TicketRecord, TicketResult};
use vov_core::{HistoryPoint, Lang, Snapshot, StateStore};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

fn lock<'a>(state: &'a State<'_, AppState>) -> CmdResult<std::sync::MutexGuard<'a, StateStore>> {
    state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())
}

/// One surface update at a time - but not the state lock.
///
/// This work is serialized on purpose: two writes that both rebuild the tray
/// menu or move a window would fight over it. It must never be serialized behind
/// the state lock though. Applying a skin builds a WebView and Tauri posts that
/// build to the event loop, so holding the store while it ran froze every other
/// IPC call (and the mouse with it) until the window came up.
static SURFACES: Mutex<()> = Mutex::new(());

fn surfaces_lock() -> MutexGuard<'static, ()> {
    SURFACES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Turn a finished write into the snapshot every surface renders.
///
/// The caller still owns the state lock, so it is taken by value and released
/// here before any UI work: the command only owns the state change and the read.
fn finish(app: &AppHandle, store: MutexGuard<'_, StateStore>) -> CmdResult<Snapshot> {
    let snapshot = store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    drop(store);
    apply_snapshot(app, &snapshot);
    Ok(snapshot)
}

/// Let every surface follow one snapshot. Runs without the state lock.
fn apply_snapshot(app: &AppHandle, snapshot: &Snapshot) {
    let _guard = surfaces_lock();
    let _ = app.emit("vov://state", snapshot);
    crate::tray::refresh(app, snapshot);
    // The native taskbar band reads the store again when this pass runs, so a
    // skin, form, language, reduce-motion or device change reaches the taskbar
    // without a rebuild (and without a polling timer: the band is frame-still
    // until something here changes).
    crate::band_host::refresh(app);
    // The display surfaces follow the snapshot too: a device can be switched
    // off for the tray (or the whole tray switched off) in the same gesture.
    crate::apply_surfaces(app, snapshot);
    // The widget follows the same snapshot: form, size, filter, lock,
    // click-through, the animation switch and the on/off state.
    crate::widget::apply(app, snapshot);
    // A skin write has to move the panel (and an open settings window) now.
    // apply_pref_skin returns at once when the current skin already is the
    // wanted one, so this single call cannot rebuild anything twice.
    crate::panel::apply_pref_skin(app, &snapshot.prefs.skin);
}

#[tauri::command]
pub fn vov_bootstrap(state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let store = lock(&state)?;
    store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))
}

#[tauri::command]
pub fn vov_snapshot(state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let store = lock(&state)?;
    store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))
}

/// Shared preference write used by commands and the tray menu.
pub fn set_pref_value(app: &AppHandle, key: &str, value: Value) -> CmdResult<Snapshot> {
    // "Start with Windows" is not just a preference: the Run key has to match it
    // before the value is written, otherwise the switch would lie until reboot.
    if key == "autostart" {
        let wanted = value.as_bool().unwrap_or(false);
        let actual = crate::autostart::apply(wanted).map_err(|error| error.to_string())?;
        if actual != wanted {
            return Err("E_AUTOSTART: the Run key did not take the new value".to_string());
        }
    }
    let state = app.state::<AppState>();
    let mut store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    store
        .set_pref(key, &value)
        .map_err(|error| format!("E_PREF: {error}"))?;
    // The read cadence is live: shortening the interval has to be felt now, not
    // after the current wait. This never blocks (the timer re-plans itself).
    if matches!(
        key,
        "refreshMin" | "chargeBoost" | "sleepBackoff" | "updateCheckOnLaunch"
    ) {
        crate::refresh::reconfigure();
    }
    finish(app, store)
}

/// What the 外观 page shows for the taskbar band: the persisted side and
/// alignment, read from the same files the band itself reads.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarState {
    pub side: String,
    pub align: String,
}

#[tauri::command]
pub fn vov_taskbar_state() -> TaskbarState {
    TaskbarState {
        side: crate::taskbar::current_side(),
        align: crate::taskbar::current_align(),
    }
}

/// Show the hover label for a taskbar chip. The label is its own transparent
/// window because the band is clipped to the taskbar and cannot paint above it.
///
/// The page supplies words but no chip id, so the chip under the pointer is used:
/// it is the only chip a label anchored at the pointer can belong to, and the
/// tooltip's watchdog compares the label against that same id. With no chip under
/// the pointer there is nothing to label, and a label already up is retired
/// instead of being left for the watchdog to puzzle over.
#[tauri::command]
pub fn vov_tooltip_show(app: AppHandle, text: String, state: String) -> CmdResult<()> {
    match crate::taskbar::cursor_hover_id() {
        Some(id) => crate::tooltip::show(&app, &id, &text, &state, None),
        None => {
            crate::tooltip::hide(&app);
            Ok(())
        }
    }
}

#[tauri::command]
pub fn vov_tooltip_hide(app: AppHandle) -> CmdResult<()> {
    crate::tooltip::hide(&app);
    Ok(())
}

/// Where the taskbar band sits.
///
/// The side is part of the hosted window's URL and of its placement, so the band
/// is torn down and attached again. This used to restart the process: the old
/// copy still owned the single-instance name and the WebView2 environment, so
/// the replacement quit while the old copy exited - the app disappeared, which
/// the owner saw as a crash after clicking the side switch.
#[tauri::command]
pub fn vov_taskbar_side(app: AppHandle, side: String) -> CmdResult<()> {
    if side != "left" && side != "right" {
        return Err("E_TASKBAR: side must be left or right".to_string());
    }
    crate::taskbar::save_side(&side);
    // A right strip is right-aligned by definition and the saved file is
    // rewritten here, not just clamped at read time. A left strip keeps the
    // alignment the owner already chose (right when there is no file yet, which
    // puts the chips next to Start - image 3); centre/left remain available
    // there through the menu.
    crate::taskbar::normalize_align();
    let target = app
        .state::<crate::AppState>()
        .store
        .lock()
        .map(|store| store.prefs().display_target.clone())
        .unwrap_or_else(|_| "primary".to_string());
    rebuild_band(&app, target)?;
    // The settings preview and the panel read the side from Rust; give them the
    // new value without waiting for the next state event.
    let _ = app.emit("vov://taskbar-side", &side);
    Ok(())
}

/// Destroy every hosted band and attach them again from the saved side.
fn rebuild_band(app: &AppHandle, target: String) -> CmdResult<()> {
    let run = move |app: &AppHandle| -> Result<(), String> {
        crate::taskbar::teardown(app);
        /* Attach the replacement on a later turn. Destroying the old host and
           creating the new one in the same event-loop turn is the destroy-then-
           create order that wedges WebView2, and the band is the surface the app
           is judged by. The side/align preference is already saved, so the new
           host reads the same values the command just wrote. */
        crate::uiop::defer_named(app, "band-setup", 300, move |app| {
            // setup_locked, not setup: the job already holds the window gate.
            if let Err(error) = crate::taskbar::setup_locked(app, &target) {
                eprintln!("E_TASKBAR: {error}");
            }
            crate::taskbar::ensure_click_hook(app);
        });
        Ok(())
    };
    if crate::is_main_thread() {
        return run(app).map_err(|error| format!("E_TASKBAR: {error}"));
    }
    // Off the event loop: post the window work and wait for the result, so the
    // menu reports a real outcome instead of a click that did nothing.
    let handle = app.clone();
    let app_for_work = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    handle
        .run_on_main_thread(move || {
            let _ = tx.send(run(&app_for_work));
        })
        .map_err(|_| "E_TASKBAR: the event loop is gone".to_string())?;
    match rx.recv_timeout(std::time::Duration::from_secs(8)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(format!("E_TASKBAR: {error}")),
        Err(_) => Err("E_TASKBAR: the band rebuild did not finish".to_string()),
    }
}

/// Alignment of the chips inside the band. Takes effect on the running band.
#[tauri::command]
pub fn vov_taskbar_align(app: AppHandle, align: String) -> CmdResult<Snapshot> {
    if align != "left" && align != "center" && align != "right" {
        return Err("E_TASKBAR: align must be left, center or right".to_string());
    }
    if crate::taskbar::current_side() == "right" && align != "right" {
        return Err("E_TASKBAR: the right strip can only be right-aligned".to_string());
    }
    crate::taskbar::save_align(&align);
    let _ = app.emit("vov://taskbar-align", &align);
    // The alignment is part of the frame signature, so the native band only has
    // to repaint - no window rebuild.
    crate::band_host::refresh(&app);
    let state = app.state::<AppState>();
    let store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    let snapshot = store
        .snapshot()
        .map_err(|error| format!("E_SNAPSHOT: {error}"))?;
    drop(store);
    crate::tray::refresh(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn vov_set_pref(app: AppHandle, key: String, value: Value) -> CmdResult<Snapshot> {
    set_pref_value(&app, &key, value)
}

/// Shared per-device surface write used by the command and the tray menu.
pub fn set_device_surface_value(
    app: &AppHandle,
    id: &str,
    surface: &str,
    on: bool,
) -> CmdResult<Snapshot> {
    let state = app.state::<AppState>();
    let mut store = state
        .store
        .lock()
        .map_err(|_| "E_STATE_LOCK: state lock poisoned".to_string())?;
    store
        .set_surface(id, surface, on)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(app, store)
}

#[tauri::command]
pub fn vov_set_device_surface(
    app: AppHandle,
    id: String,
    surface: String,
    on: bool,
) -> CmdResult<Snapshot> {
    set_device_surface_value(&app, &id, &surface, on)
}

#[tauri::command]
pub fn vov_panel_skin() -> String {
    crate::panel::current_skin().to_string()
}

#[tauri::command]
pub fn vov_taskbar_metrics() -> CmdResult<crate::taskbar::TaskbarMetrics> {
    crate::taskbar::metrics()
}

#[tauri::command]
pub fn vov_reset_prefs(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .reset_prefs()
        .map_err(|error| format!("E_PREF: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_set_lang(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .set_lang(&lang)
        .map_err(|error| format!("E_PREF: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    on: bool,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .pin(&id, on)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

/// Put the device rows in the order the panel dragged them into. The order is
/// the single source of truth for every surface: it is serialized as the device
/// list, so the next launch reads the same order back.
#[tauri::command]
pub fn vov_reorder(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .reorder(&ids)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .rename(&id, &name)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_hide(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    on: bool,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .hide(&id, on)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_forget(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .forget(&id)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_set_battery(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    battery: Option<i32>,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .set_battery(&id, battery)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_set_device(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .set_device(&id, &patch)
        .map_err(|error| format!("E_DEVICE: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_wizard_set(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .wizard_set(&patch)
        .map_err(|error| format!("E_WIZARD: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_wizard_reset(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .wizard_reset()
        .map_err(|error| format!("E_WIZARD: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_wizard_next(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .wizard_next()
        .map_err(|error| format!("E_WIZARD: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_wizard_back(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .wizard_back()
        .map_err(|error| format!("E_WIZARD: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub fn vov_add_log(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    zh: String,
    en: String,
) -> CmdResult<Snapshot> {
    let mut store = lock(&state)?;
    store
        .add_log(&kind, &zh, &en)
        .map_err(|error| format!("E_LOG: {error}"))?;
    finish(&app, store)
}

#[tauri::command]
pub async fn vov_refresh(app: AppHandle) -> CmdResult<Snapshot> {
    // M6: a real scan of the attached endpoints, folded into the rows that own
    // them. A device that answers nothing keeps its last value instead of a zero.
    // The scan talks to hardware and waits for answers, so it runs off the UI
    // thread; the store lock is only taken once the scan is done.
    let result = tauri::async_runtime::spawn_blocking(move || crate::probe::refresh_now(&app))
        .await
        .map_err(|error| format!("E_READ: {error}"))?;
    // A manual read resets the timer so the scheduled one does not fire straight
    // after it; the next automatic read is a full interval away.
    crate::refresh::mark_read();
    result
}

/// Check GitHub for a newer release. `auto` is the launch check: report only.
#[tauri::command]
pub fn vov_update_check(app: AppHandle, auto: Option<bool>) -> crate::updater::UpdateStatus {
    crate::updater::check(&app, auto.unwrap_or(false));
    crate::updater::status()
}

/// Download and install what the last check found, then restart into it.
#[tauri::command]
pub fn vov_update_apply(app: AppHandle) -> crate::updater::UpdateStatus {
    crate::updater::apply(&app);
    crate::updater::status()
}

#[tauri::command]
pub fn vov_update_state() -> crate::updater::UpdateStatus {
    crate::updater::status()
}

#[tauri::command]
pub fn vov_history(
    state: State<'_, AppState>,
    device_id: String,
    days: Option<usize>,
) -> CmdResult<Vec<HistoryPoint>> {
    let store = lock(&state)?;
    store
        .history(&device_id, days.unwrap_or(14))
        .map_err(|error| format!("E_HISTORY: {error}"))
}

#[tauri::command]
pub fn vov_log_text(state: State<'_, AppState>, lang: Option<String>) -> CmdResult<String> {
    let store = lock(&state)?;
    Ok(store.log_text_lang(Lang::parse(lang.as_deref().unwrap_or("zh"))))
}

/// Legacy diagnostic text command kept as an alias of the unified snapshot.
#[tauri::command]
pub fn vov_diag_text(state: State<'_, AppState>) -> CmdResult<String> {
    crate::diag::snapshot(&state, None)
        .map(|session| session.report)
        .map_err(|error| format!("E_DIAG: {error}"))
}

#[tauri::command]
pub fn vov_diag_snapshot(
    state: State<'_, AppState>,
    hints: Option<DiagHints>,
) -> CmdResult<DiagSession> {
    crate::diag::snapshot(&state, hints)
}

#[tauri::command]
pub fn vov_diag_begin(
    state: State<'_, AppState>,
    hints: Option<DiagHints>,
) -> CmdResult<DiagSession> {
    crate::diag::begin(&state, hints)
}

#[tauri::command]
pub fn vov_diag_stage(
    state: State<'_, AppState>,
    session_id: String,
    stage: String,
    skipped: bool,
    ref_pct: Option<u8>,
) -> CmdResult<DiagSession> {
    crate::diag::stage(&state, &session_id, &stage, skipped, ref_pct)
}

#[tauri::command]
pub fn vov_diag_finish(
    state: State<'_, AppState>,
    session_id: String,
) -> CmdResult<DiagSession> {
    crate::diag::finish(&state, &session_id)
}

#[tauri::command]
pub fn vov_diag_cancel(session_id: String) -> CmdResult<()> {
    crate::diag::cancel(&session_id)
}

#[tauri::command]
pub fn vov_diag_save(
    state: State<'_, AppState>,
    text: String,
    file_name: String,
) -> CmdResult<String> {
    crate::diag::save(&state, &text, &file_name)
}

#[tauri::command]
pub fn vov_ticket_record(
    state: State<'_, AppState>,
    kind: String,
    title: String,
    channel: String,
) -> CmdResult<TicketResult> {
    crate::tickets::record(&state, &kind, &title, &channel)
}

#[tauri::command]
pub fn vov_ticket_records(state: State<'_, AppState>) -> CmdResult<Vec<TicketRecord>> {
    crate::tickets::records(&state)
}

#[tauri::command]
pub fn vov_ticket_open(url: String) -> CmdResult<()> {
    crate::tickets::open(&url)
}

#[tauri::command]
pub fn vov_export_log(state: State<'_, AppState>) -> CmdResult<String> {
    let mut store = lock(&state)?;
    store
        .export_log()
        .map(|path| path.display().to_string())
        .map_err(|error| format!("E_EXPORT: {error}"))
}

#[tauri::command]
pub fn vov_settings_show(app: AppHandle) -> CmdResult<()> {
    crate::panel::open_settings(&app)
}

#[tauri::command]
pub fn vov_widget_show(app: AppHandle) -> CmdResult<()> {
    crate::widget::set_visible(&app, true)
}

#[tauri::command]
pub fn vov_widget_hide(app: AppHandle) -> CmdResult<()> {
    crate::widget::set_visible(&app, false)
}

#[tauri::command]
pub fn vov_pet_pick(app: AppHandle, window: WebviewWindow) -> CmdResult<Snapshot> {
    let parent = window.hwnd().map(|hwnd| hwnd.0 as isize).unwrap_or(0);
    crate::pet::pick(&app, parent)
}

#[tauri::command]
pub fn vov_pet_data(app: AppHandle) -> CmdResult<String> {
    crate::pet::data_url(&app)
}

#[tauri::command]
pub fn vov_pet_clear(app: AppHandle) -> CmdResult<Snapshot> {
    crate::pet::clear(&app)
}

#[tauri::command]
pub fn vov_widget_reset_position(app: AppHandle) -> CmdResult<()> {
    crate::widget::reset_position(&app)
}

#[tauri::command]
pub fn vov_widget_drag(app: AppHandle) {
    crate::widget::drag(app, false);
}

/// A click without a drag on the card opens the panel, the same gesture the
/// taskbar chips use.
#[tauri::command]
pub fn vov_widget_open_panel(app: AppHandle) -> CmdResult<()> {
    crate::panel::show(&app)
}

#[tauri::command]
pub fn vov_settings_hide(app: AppHandle) -> CmdResult<()> {
    crate::panel::close_settings(&app);
    Ok(())
}

/// The settings page reports its own section and origin.
///
/// The shell needs both to swap the skin document in place: the section so the
/// owner stays where they were, the origin so the navigation goes to the exact
/// address the asset protocol serves (it is not the same string on every
/// platform, and guessing it was the old ERR_INVALID_URL bug).
#[tauri::command]
pub fn vov_settings_page(window: tauri::WebviewWindow, page: String, origin: String) {
    crate::panel::note_settings_page(window.label(), &page, &origin);
}

/// Layout audit sink (dev harness, see app/ui/audit.js).
///
/// The page only runs its audit when opened with ?audit=1, and only the CLI
/// test hook does that. Each report is one JSON line in ui-audit.log, so a
/// sweep over the three skins can be diffed and re-read later.
#[tauri::command]
pub fn vov_ui_audit(data: String) {
    use std::io::Write as _;
    static AUDIT_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|base| std::path::PathBuf::from(base).join("VOV")) else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let _guard = AUDIT_WRITE.lock();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("ui-audit.log"))
    {
        let _ = writeln!(file, "{data}");
    }
}

/// First paint of the settings page. Only recorded under --boot-trace; it is
/// how a skin switch is measured end to end.
#[tauri::command]
pub fn vov_settings_ready(window: tauri::WebviewWindow, at: Option<u64>, state: Option<String>) {
    crate::panel::note_settings_ready(window.app_handle());
    crate::boot::mark_t(&format!(
        "settings-ready:{} page={}ms state={}",
        window.label(),
        at.unwrap_or(0),
        state.unwrap_or_default()
    ));
}

/// Minimize the settings window to the taskbar: the VOV taskbar button stays
/// visible while minimized, and only closing (the X, Esc, or Alt+F4) hides the
/// window and removes that button.
#[tauri::command]
pub fn vov_settings_minimize(app: AppHandle) -> CmdResult<()> {
    crate::panel::minimize_settings(&app);
    Ok(())
}

#[tauri::command]
pub fn vov_app_metrics() -> crate::metrics::AppMetrics {
    crate::metrics::collect()
}

/// First-paint milestone from a hosted page (the taskbar band calls it after its
/// first frame). Only the boot trace writes it to disk, so this costs one IPC at
/// startup and nothing afterwards.
#[tauri::command]
pub fn vov_boot_mark(name: String, at: Option<u64>) {
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if safe == "band-paint" {
        crate::note_band_painted();
    }
    match at {
        Some(ms) => crate::boot::mark(&format!("page:{safe} @{ms}ms")),
        None => crate::boot::mark(&format!("page:{safe}")),
    }
}

#[tauri::command]
pub fn vov_panel_hide(app: AppHandle) -> CmdResult<()> {
    crate::panel::hide(&app)
}

#[tauri::command]
pub fn vov_panel_focus_target() -> Option<String> {
    crate::panel::focus_target()
}

#[tauri::command]
pub fn vov_alert_snooze(app: AppHandle, device_id: String, minutes: i64) -> CmdResult<i64> {
    crate::notify::snooze_device(&app, &device_id, minutes)
}

#[tauri::command]
pub fn vov_alert_mute(app: AppHandle, device_id: String) -> CmdResult<()> {
    crate::notify::mute_device_until_charge(&app, &device_id)
}

#[tauri::command]
pub fn vov_alert_clear(app: AppHandle, device_id: String) -> CmdResult<()> {
    crate::notify::clear_device_actions(&app, &device_id)
}

#[tauri::command]
pub fn vov_alert_actions(device_id: String) -> crate::notify::AlertActionState {
    crate::notify::alert_actions(&device_id)
}

#[tauri::command]
pub fn vov_history48(state: State<'_, AppState>, device_id: String) -> CmdResult<Vec<vov_core::model::History48Point>> {
    let store = lock(&state)?;
    store.history48(&device_id).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn vov_set_low_threshold(state: State<'_, AppState>, device_id: String, threshold: Option<i64>) -> CmdResult<()> {
    let mut store = lock(&state)?;
    store.set_low_threshold(&device_id, threshold).map_err(|error| error.to_string())?;
    store.save().map_err(|error| error.to_string())
}
