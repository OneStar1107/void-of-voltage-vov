mod activity;
mod app_logo;
mod apps_edge;
mod autostart;
mod band_host;
mod boot;
mod commands;
mod diag;
mod dock;
mod displays;
mod elevation;
mod fullscreen;
mod instance;
mod menu;
mod notify;
mod adapt;
mod community;
mod probe;
mod metrics;
mod memtrim;
mod refresh;
mod theme;
mod tooltip;
mod panel;
mod pet;
mod taskbar;
mod tickets;
mod crashlog;
mod hangguard;
mod uiop;
mod updater;
mod widget;
mod brand_marks;
mod tray;
mod traydev;
mod traypromote;
mod type_marks;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::Manager;

use vov_core::StateStore;

pub struct AppState {
    pub store: Mutex<StateStore>,
}

/// The thread the event loop runs on. Band windows must be built and destroyed
/// there, so callers that may run on another thread post the work and wait.
static MAIN_THREAD: std::sync::OnceLock<std::thread::ThreadId> = std::sync::OnceLock::new();

pub fn is_main_thread() -> bool {
    MAIN_THREAD.get() == Some(&std::thread::current().id())
}

/// One taskbar attach at a time; a second request while the retry loop runs is
/// dropped instead of stacking threads.
static ATTACHING: AtomicBool = AtomicBool::new(false);
/// First real frame of the taskbar band. Window creation (WebView2) is the one
/// startup step that cannot overlap another WebView2 window, so the panel and
/// widget wait for this instead of a guessed number of milliseconds.
static BAND_PAINTED: AtomicBool = AtomicBool::new(false);
/// The band window exists and is parented into the taskbar. The widget may be
/// built as soon as this is true: waiting for the first *painted* frame made the
/// widget arrive a full second after the desktop, while the forced hook showed
/// that overlapping the band's page load costs nothing.
static BAND_ATTACHED: AtomicBool = AtomicBool::new(false);

pub fn band_painted() -> bool {
    BAND_PAINTED.load(Ordering::SeqCst)
}

pub fn note_band_painted() {
    BAND_PAINTED.store(true, Ordering::SeqCst);
}

pub fn band_attached() -> bool {
    BAND_ATTACHED.load(Ordering::SeqCst)
}

pub fn note_band_attached() {
    BAND_ATTACHED.store(true, Ordering::SeqCst);
}

fn wait_for_band_attached(max_ms: u64) -> u64 {
    let start = std::time::Instant::now();
    while !band_attached() && start.elapsed().as_millis() < max_ms as u128 {
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    start.elapsed().as_millis() as u64
}
/// Wait until the band has painted its first frame (or the budget runs out).
/// Returns how long the wait actually took, so a surface can add its own small
/// gap instead of repeating the whole delay.
fn wait_for_band_paint(max_ms: u64) -> u64 {
    let start = std::time::Instant::now();
    while !band_painted() && start.elapsed().as_millis() < max_ms as u128 {
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    start.elapsed().as_millis() as u64
}


/// The device set the tray is currently showing, so a pass only runs when the
/// icons it targets actually changed.
static TRAY_SET: Mutex<Option<String>> = Mutex::new(None);

/// Mirror every device the tray should show into its own tray icon.
///
/// Device icons are OFF after the 0.8.x migration (see `migrate_tray_devices`):
/// Windows' "Other system tray icons" page names every notifier after its
/// executable, so a per-device icon was indistinguishable from the application
/// icon. The per-device switch that turns one back on still works.
pub fn push_tray_devices(app: &tauri::AppHandle, snapshot: &vov_core::Snapshot) {
    let show_tray = snapshot.prefs.surfaces != "taskbar";
    let devices: Vec<traydev::TrayDevice> = if show_tray {
        snapshot
            .devices
            .iter()
            .filter(|view| !view.device.hidden && view.device.tray_show)
            .map(|view| traydev::TrayDevice {
                id: view.device.id.clone(),
                name: view.name_text.clone(),
                state: view.state_label.clone(),
                // A waiting device has no current level: the tray tooltip must
                // not print the stale one next to the state word.
                pct: if view.state == "connecting" {
                    None
                } else {
                    view.device.battery.map(|value| value as f64)
                },
                charging: view.state == "charging",
                wired: view.state == "wired",
                brand: view.brand_abbr.clone(),
                kind: view.device.device_type.clone(),
                badge: snapshot.prefs.tray_glyph,
                skin: snapshot.prefs.skin.clone(),
            })
            .collect()
    } else {
        Vec::new()
    };
    // The signature has to carry what a tooltip and an icon draw, not only the
    // ids: a device that falls asleep changes its state word and its level while
    // the set of ids stays the same, and an id-only signature then left the old
    // "正常" tooltip in the notification area until some other device appeared.
    //
    // It carries the skin, the taskbar theme and the type badge too: those three
    // change how the very same device icon is painted and nothing else, so they
    // have to repaint in place (same uID, NIM_MODIFY). Without them, switching
    // skins left the tray in the previous skin's frame until the next level
    // change, which is exactly what the owner asked to stop happening.
    let mode = if traydev::taskbar_is_light() { "light" } else { "dark" };
    let mut signature = format!(
        "{}|{}|{}",
        snapshot.prefs.skin, mode, snapshot.prefs.tray_glyph
    );
    for device in &devices {
        signature.push('|');
        signature.push_str(&format!(
            "{}~{}~{}",
            device.id,
            device.state,
            device.pct.map(|value| value.round() as i64).unwrap_or(-1)
        ));
    }
    let unchanged = TRAY_SET
        .lock()
        .map(|current| current.as_deref() == Some(signature.as_str()))
        .unwrap_or(false);
    if !unchanged {
        if let Ok(mut current) = TRAY_SET.lock() {
            *current = Some(signature);
        }
        traydev::sync(app, devices);
    }
}


/// Apply the two display preferences: which surface is shown, and whether the
/// taskbar band window exists. Safe to call after every state change.
pub fn apply_surfaces(app: &tauri::AppHandle, snapshot: &vov_core::Snapshot) {
    push_tray_devices(app, snapshot);
    if snapshot.prefs.surfaces == "tray" {
        taskbar::teardown(app);
    } else if !taskbar::present(app)
        || taskbar::bands_mismatch(app, &snapshot.prefs.display_target)
    {
        // Setup already runs on the event loop: attach the band right here
        // instead of posting a job to a retry thread and waiting for the next
        // loop turn (that hand-off was 15-20 ms of the first-frame time). The
        // threaded path stays for calls from anywhere else and as the fallback
        // when Explorer's taskbar is not ready yet.
        if crate::is_main_thread() && crate::uiop::stall_ms() == 0 {
            crate::boot::mark("band-attach-try:0");
            match taskbar::setup(app, &snapshot.prefs.display_target) {
                Ok(()) => {
                    crate::boot::mark("band-attached");
                    crate::note_band_attached();
                    taskbar::ensure_click_hook(app);
                }
                Err(error) => {
                    eprintln!("E_TASKBAR: direct attach failed, retrying: {error}");
                    spawn_taskbar_host(app.clone(), snapshot.prefs.display_target.clone());
                }
            }
        } else {
            // A preference change (dual screen, surfaces) can add or remove hosts;
            // setup is idempotent and closes the extras itself.
            spawn_taskbar_host(app.clone(), snapshot.prefs.display_target.clone());
        }
    }
}

/// Rebuild every hosted band after the display scale changed at run time.
///
/// A Windows scaling change moves the taskbar's real width, but the hosted
/// WebView keeps the size it was created with until it is torn down: the band
/// then clips in the middle of a chip. Explorer does not restart for a scaling
/// change, so nothing else recreates it. This is the one path that does.
pub fn rebuild_taskbar_bands(app: &tauri::AppHandle) {
    let target = app
        .state::<AppState>()
        .store
        .lock()
        .map(|store| store.prefs().display_target.clone())
        .unwrap_or_else(|_| "primary".to_string());
    taskbar::teardown(app);
    spawn_taskbar_host(app.clone(), target);
}

/// Attach the taskbar host off the setup path. The band is a native window now
/// (no WebView2 environment to collide with), but the attach still hits a
/// cross-process SetParent that has to wait for Explorer's layout, so it keeps
/// the same retry loop and the same "Explorer is not answering" skip.
fn spawn_taskbar_host(app: tauri::AppHandle, target: String) {
    if ATTACHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        for attempt in 0..12u32 {
            // Attach on the first tick: a band that appears 500 ms late is a band
            // that is not there when the desktop appears. The retry loop covers
            // the only real failure (a taskbar whose layout is not ready yet).
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(120 + u64::from(attempt) * 380));
            }
            crate::boot::mark(&format!("band-attach-try:{attempt}"));
            let main = app.clone();
            let target = target.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            if app
                .run_on_main_thread(move || {
                    // The low-level mouse hook is serviced by the thread that
                    // installs it, so it has to be this one (the event loop),
                    // not the retry thread.
                    let result = taskbar::setup(&main, &target);
                    if result.is_ok() {
                        taskbar::ensure_click_hook(&main);
                    }
                    let _ = tx.send(result);
                })
                .is_err()
            {
                return;
            }
            match rx.recv_timeout(std::time::Duration::from_secs(15)) {
                Ok(Ok(())) => {
                    crate::boot::mark("band-attached");
                    crate::note_band_attached();
                    ATTACHING.store(false, Ordering::SeqCst);
                    return;
                }
                Ok(Err(error)) => eprintln!("E_TASKBAR: attempt {attempt}: {error}"),
                Err(_) => eprintln!("E_TASKBAR: attempt {attempt}: timed out"),
            }
        }
        ATTACHING.store(false, Ordering::SeqCst);
        eprintln!("E_TASKBAR: giving up after retries");
    });
}

/// Command-line switches. They exist so a build can be verified from a terminal
/// (and so a user can drop a shortcut that opens one surface) without scripting a
/// click. Each one sets the same environment hook the development builds already
/// read, so there is still only one implementation behind each surface.
fn apply_cli() {
    for argument in std::env::args().skip(1) {
        // `--menu` opens the tray menu a moment after boot: the menu is otherwise
        // only reachable by right-clicking a tray icon, which a headless check
        // cannot do. Same hook as VOV_SHOW_MENU.
        if argument == "--menu" {
            std::env::set_var("VOV_SHOW_MENU", "1");
        }
        if let Some(value) = argument.strip_prefix("--panel=") {
            std::env::set_var("VOV_SHOW_PANEL", value);
        } else if argument == "--panel" {
            std::env::set_var("VOV_SHOW_PANEL", "1");
        } else if let Some(value) = argument.strip_prefix("--settings=") {
            std::env::set_var("VOV_SHOW_SETTINGS", "1");
            std::env::set_var("VOV_SETTINGS_PAGE", value);
        } else if argument == "--settings" {
            std::env::set_var("VOV_SHOW_SETTINGS", "1");
        } else if argument == "--adapt" {
            std::env::set_var("VOV_SHOW_ADAPT", "1");
        } else if let Some(value) = argument.strip_prefix("--unlinked-after=") {
            // 验证钩子：把「未连接 · N 分钟前读数」那一档的门槛临时缩到一个
            // 能等的时间（毫秒），否则要看文案得真等半小时。
            std::env::set_var("VOV_UNLINKED_AFTER_MS", value);
        } else if argument == "--t7-trace" {
            std::env::set_var("VOV_T7_TRACE", "1");
        } else if argument == "--read" {
            std::env::set_var("VOV_READ_NOW", "1");
        } else if let Some(value) = argument.strip_prefix("--skin-test=") {
            // Regression hook: switch the persisted skin through the exact path a
            // settings click uses, a moment after boot. Lets a widget/panel/menu
            // skin race be reproduced without driving the WebView with synthetic
            // clicks.
            if value == "void" || value == "aurora" || value == "porcelain" {
                std::env::set_var("VOV_SKIN_TEST", value);
            }
        } else if let Some(value) = argument.strip_prefix("--skin-click=") {
            // Regression hook: switch the skin from a worker thread, which is the
            // thread an IPC command runs on. --skin-test runs the same write on
            // the event loop, so it cannot reproduce an ordering that depends on
            // the command arriving from the IPC thread.
            if value
                .split(',')
                .all(|skin| skin == "void" || skin == "aurora" || skin == "porcelain")
            {
                std::env::set_var("VOV_SKIN_CLICK", value);
            }
        } else if argument == "--menu-cycle" {
            // Regression hook: open the menu, switch skin, open it again in the
            // same process (the stale-page case), then leave it up for a shot.
            std::env::set_var("VOV_SHOW_MENU", "1");
            std::env::set_var("VOV_MENU_CYCLE", "1");
        } else if argument == "--panel-sticky" {
            // Verification hook: keep the panel visible after it loses focus so a
            // terminal can screenshot the real window (see panel::build_now).
            std::env::set_var("VOV_PANEL_STICKY", "1");
        } else if let Some(value) = argument.strip_prefix("--panel-open-after=") {
            // Verification hook: open the panel this many ms after setup, so the
            // warm (prebuilt) open latency can be timed with boot marks.
            std::env::set_var("VOV_PANEL_OPEN_AFTER", value);
        } else if let Some(value) = argument.strip_prefix("--settings-open-after=") {
            // Verification hook: open settings this many ms after setup, so the
            // hidden-prewarmed open latency can be timed with boot marks.
            std::env::set_var("VOV_SETTINGS_OPEN_AFTER", value);
        } else if argument == "--boot-trace" {
            // Verification hook: write the startup milestones to
            // %LOCALAPPDATA%\VOV\boot.log so a cold start has numbers, not a
            // stopwatch held by hand.
            std::env::set_var("VOV_BOOT_TRACE", "1");
        } else if let Some(value) = argument.strip_prefix("--widget=") {
            std::env::set_var("VOV_SHOW_WIDGET", "1");
            std::env::set_var("VOV_WIDGET_FORM", value);
        } else if argument == "--widget" {
            std::env::set_var("VOV_SHOW_WIDGET", "1");
        } else if let Some(value) = argument.strip_prefix("--pet=") {
            std::env::set_var("VOV_WIDGET_PET", value);
        } else if let Some(value) = argument.strip_prefix("--notify-test=") {
            // Verification hook: send one real notification (low / full / test)
            // without waiting for a level to cross a line.
            std::env::set_var("VOV_NOTIFY_TEST", value);
        } else if argument == "--notify-test" {
            // Bare flag: prove every alert kind once (low / full / charge).
            // The `--notify-test=<kind>` form above still sends a single toast.
            std::env::set_var("VOV_NOTIFY_SELFTEST", "1");
        } else if argument == "--menu" {
            // Verification hook: open the tray menu at the cursor without a
            // right click, so a build can be checked from a terminal.
            std::env::set_var("VOV_SHOW_MENU", "1");
        } else if argument == "--autostart" {
            // Written into the Run key by autostart.rs: a launch from Windows
            // must never pop a window.
            std::env::set_var("VOV_AUTOSTART", "1");
        } else if argument == "--hover-debug" {
            // Verification hook: one line a second into %LOCALAPPDATA%\VOV\
            // hover.log saying whether the band reported its chips, which chip
            // the pointer is on and which chip a label names. A flag rather than
            // an environment variable because an elevated start is replaced by a
            // de-elevated copy built from the user's profile environment, which
            // does not carry the caller's variables.
            std::env::set_var("VOV_DEBUG_HOVER", "1");
        } else if argument == "--hover-test" {
            // Verification hook: show the native hover label with a fixed
            // payload a few seconds after boot (see setup). A flag, not an
            // environment variable, for the same de-elevation reason as
            // --hover-debug.
            std::env::set_var("VOV_HOVER_TEST", "1");
        } else if let Some(value) = argument.strip_prefix("--panel-idle=") {
            // Verification hook: shorten the 60 s panel idle window so the
            // close-and-rebuild path can be checked without a minute of sleep.
            if value.parse::<u64>().is_ok() {
                std::env::set_var("VOV_PANEL_IDLE_SECS", value);
            }
        } else if argument == "--disable-gpu" {
            // Low-memory mode: WebView2 keeps its GPU process otherwise. The
            // loader reads this variable when it creates the environment, so it
            // must be set before Tauri starts; the de-elevated copy re-parses
            // its command line, which is why a flag works through elevation.
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--disable-gpu");
        } else if let Some(value) = argument.strip_prefix("--dump-icons=") {
            // Verification hook: write the exact 32-bit bitmap of every tray icon
            // to a folder. The tray is painted off-screen, so this is the only way
            // to compare "what the icon looked like in the previous skin" with
            // "what it looks like now" without a screenshot of the notification
            // area, which is usually collapsed behind the overflow caret.
            std::env::set_var("VOV_DUMP_ICON", value);
        } else if let Some(value) = argument.strip_prefix("--taskbar-side=") {
            // Verification hook in the VOV_SHOW_MENU family: switch the band to
            // the other side through the same command the tray menu runs, so the
            // restart handoff can be checked from a terminal.
            if value == "left" || value == "right" {
                std::env::set_var("VOV_TASKBAR_SIDE_TEST", value);
            }
        } else if let Some(value) = argument.strip_prefix("--band-side=") {
            // The native band's name for the same switch: it reuses the exact
            // --taskbar-side command path (no second implementation).
            if value == "left" || value == "right" {
                std::env::set_var("VOV_TASKBAR_SIDE_TEST", value);
            }
        } else if let Some(value) = argument.strip_prefix("--band-align=") {
            // Verification hook: the tray menu's align switch without a click.
            // It writes the same taskbar-align.txt and repaints through the same
            // command, so a 3 x 3 screenshot matrix needs no menu automation.
            if matches!(value, "left" | "center" | "right") {
                std::env::set_var("VOV_TASKBAR_ALIGN_TEST", value);
            }
        } else if let Some(value) = argument.strip_prefix("--band-form=") {
            // View override, not a preference: the same VOV_TASKBAR_FORM the
            // page band read, so a skin/form screenshot needs no state write.
            if matches!(value, "chip" | "capsule" | "ring" | "dial") {
                std::env::set_var("VOV_TASKBAR_FORM", value);
            }
        } else if let Some(value) = argument.strip_prefix("--band-skin=") {
            // Only for a screenshot run: this writes the preference through the
            // same command the settings cards call, never a second store.
            if value == "void" || value == "aurora" || value == "porcelain" {
                std::env::set_var("VOV_SKIN_TEST", value);
            }
        } else if argument == "--band-debug" {
            // One line per band decision into %LOCALAPPDATA%\VOV\band.log:
            // window/client rects, scale, signature, cache hits, ImmGetContext.
            std::env::set_var("VOV_BAND_DEBUG", "1");
        } else if argument == "--band-no-cache" {
            // First-frame cache off, for an A/B boot measurement.
            std::env::set_var("VOV_BAND_NO_CACHE", "1");
        }
    }
}

/// PIDs passed by a restart (`--wait-for-pid=<pid>`): the replacement must not
/// touch WebView2 while the previous copy still owns a WebView2 environment,
/// because creating a second environment for the same user data folder fails
/// with ERROR_BUSY (0x800700AA) and Tauri treats that as a fatal setup error.
fn wait_for_pids() -> Vec<u32> {
    std::env::args()
        .filter_map(|argument| argument.strip_prefix("--wait-for-pid=").map(str::to_string))
        .filter_map(|value| value.parse::<u32>().ok())
        .collect()
}

#[cfg(windows)]
fn wait_for_process(pid: u32, timeout: std::time::Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        return;
    }
    unsafe {
        let _ = WaitForSingleObject(handle, timeout.as_millis() as u32);
        let _ = CloseHandle(handle);
    }
}

#[cfg(not(windows))]
fn wait_for_process(_pid: u32, _timeout: std::time::Duration) {}

/// Milliseconds a replacement waits for the previous copy to release the
/// single-instance name, when it was started with `--restart-wait=<ms>`.
fn restart_wait() -> u64 {
    std::env::args()
        .filter_map(|argument| argument.strip_prefix("--restart-wait=").map(str::to_string))
        .filter_map(|value| value.parse::<u64>().ok())
        .next()
        .unwrap_or(0)
}

fn de_elevated() -> bool {
    std::env::args().any(|argument| argument == "--deelevated")
}

/// Windows will not host the taskbar band from an elevated process, so a copy
/// started by the installer (or an elevated terminal) hands itself to a
/// medium-integrity replacement and exits. See `elevation`.
fn leave_elevation() -> bool {
    if de_elevated() || !elevation::is_elevated() {
        return false;
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("E_ELEVATION: cannot resolve the executable: {error}");
            return false;
        }
    };
    let forwarded: Vec<String> = std::env::args().skip(1).collect();
    match elevation::relaunch_unelevated(&exe, &forwarded) {
        Ok(pid) => {
            eprintln!("VOV: started a medium-integrity copy ({pid}); this elevated copy exits");
            true
        }
        Err(error) => {
            eprintln!("E_ELEVATION: could not leave the elevated context: {error}");
            false
        }
    }
}

/// `--report`: print the current device table with the standard codes and exit,
/// before the single-instance check and before WebView2. A verification hook in
/// the `--read` family: it lets a terminal prove what VOV now classifies without
/// screenshotting the band.
pub fn report_once() -> bool {
    if !std::env::args().any(|argument| argument == "--report") {
        return false;
    }
    match vov_core::StateStore::open_default().and_then(|store| store.snapshot()) {
        Ok(snapshot) => {
            for view in &snapshot.devices {
                let note = if view.standard.note.is_empty() {
                    String::new()
                } else {
                    format!("\t{}", view.standard.note)
                };
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}{}",
                    view.name_text,
                    view.device.conn,
                    view.state,
                    view.device.power.as_str(),
                    view.standard.code,
                    view.standard.label,
                    view.standard.detail,
                    note
                );
            }
        }
        Err(error) => eprintln!("E_REPORT: {error}"),
    }
    true
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    // First, so a panic during boot is recorded too.
    crashlog::install();
    boot::start();
    let _ = MAIN_THREAD.set(std::thread::current().id());
    apply_cli();
    boot::mark("cli-applied");
    boot::mark_process_age();
    if report_once() {
        return Ok(());
    }
    // The elevated context has to be left before the single-instance name is
    // taken, so the replacement is not rejected as a second copy.
    if leave_elevation() {
        return Ok(());
    }
    // One copy only: a second one would duplicate every surface and the band.
    // A restart hands the name over: the replacement waits for the old process
    // to exit instead of losing the race and quitting itself.
    let wait_ms = restart_wait();
    if wait_ms > 0 {
        if !instance::wait_until_available(std::time::Duration::from_millis(wait_ms)) {
            eprintln!("VOV is already running");
            return Ok(());
        }
    } else if instance::already_running() {
        eprintln!("VOV is already running");
        return Ok(());
    }
    boot::mark("instance-ok");
    // Enumerate the hardware while WebView2 is still starting. The scan is pure
    // Win32 I/O plus a few 200-900 ms protocol waits, so it overlaps the browser
    // boot instead of running after it; `probe::discover` consumes this result
    // when it is still fresh.
    probe::prefetch_start();
    // The previous copy has to be gone before WebView2 is initialised: two
    // environments over the same user data folder collide with ERROR_BUSY.
    let waiting = wait_for_pids();
    for pid in waiting {
        wait_for_process(pid, std::time::Duration::from_secs(15));
    }
    let mut store = StateStore::open_default()?;
    boot::mark("store-open");
    // UIA is only needed for a left-aligned Windows taskbar; a centered one can
    // derive the app group's right edge geometrically (mirror of Start), which
    // also cannot wedge when Explorer's accessibility provider stops answering.
    if !taskbar::windows_taskbar_centered() {
        apps_edge::start();
    }
    let offset_minutes = chrono::Local::now().offset().local_minus_utc() / 60;
    store.set_utc_offset_minutes(offset_minutes);
    tauri::Builder::default()
        .manage(AppState {
            store: Mutex::new(store),
        })
        .invoke_handler(tauri::generate_handler![
            commands::vov_bootstrap,
            commands::vov_snapshot,
            commands::vov_set_pref,
            commands::vov_reset_prefs,
            commands::vov_set_lang,
            commands::vov_pin,
            commands::vov_reorder,
            commands::vov_rename,
            commands::vov_hide,
            commands::vov_forget,
            commands::vov_set_battery,
            commands::vov_set_device,
            commands::vov_wizard_set,
            commands::vov_wizard_reset,
            commands::vov_wizard_next,
            commands::vov_wizard_back,
            commands::vov_add_log,
            commands::vov_refresh,
            commands::vov_taskbar_state,
            commands::vov_taskbar_side,
            commands::vov_taskbar_align,
            probe::vov_probe_scan,
            probe::vov_wizard_parse_capture,
            probe::vov_wizard_finish,
            commands::vov_history,
            commands::vov_log_text,
            commands::vov_diag_text,
            commands::vov_diag_snapshot,
            commands::vov_diag_begin,
            commands::vov_diag_stage,
            commands::vov_diag_finish,
            commands::vov_diag_cancel,
            commands::vov_diag_save,
            commands::vov_ticket_record,
            commands::vov_ticket_records,
            commands::vov_ticket_open,
            commands::vov_export_log,
                    commands::vov_panel_focus_target,
            commands::vov_panel_hide,
            commands::vov_panel_skin,
            commands::vov_taskbar_metrics,
            displays::vov_display_layout,
            commands::vov_set_device_surface,
            adapt::vov_adapt_candidates,
            adapt::vov_adapt_diagnostics,
            adapt::vov_adapt_prompt,
            adapt::vov_adapt_test,
            adapt::vov_adapt_list,
            adapt::vov_adapt_save,
            adapt::vov_adapt_remove,
            adapt::vov_adapt_share,
            adapt::vov_adapt_show,
            adapt::vov_adapt_ready,
            adapt::vov_adapt_close,
            commands::vov_alert_snooze,
            commands::vov_alert_mute,
            commands::vov_alert_clear,
            commands::vov_alert_actions,
            commands::vov_history48,
            commands::vov_set_low_threshold,
            commands::vov_settings_show,
            commands::vov_settings_hide,
            commands::vov_settings_page,
            commands::vov_settings_ready,
            commands::vov_ui_audit,
            commands::vov_settings_minimize,
            commands::vov_widget_show,
            commands::vov_widget_hide,
            commands::vov_widget_drag,
            commands::vov_widget_reset_position,
            commands::vov_pet_pick,
            commands::vov_pet_data,
            commands::vov_pet_clear,
            commands::vov_widget_open_panel,
            commands::vov_app_metrics,
            commands::vov_boot_mark,
            commands::vov_tooltip_show,
            commands::vov_tooltip_hide,
            menu::vov_menu_state,
            menu::vov_menu_close,
            menu::vov_menu_pick,
            commands::vov_update_check,
            commands::vov_update_apply,
            commands::vov_update_state,
        ])
        .setup(|app| {
            use tauri::Manager;
            boot::mark("setup-enter");
            // Rolling CPU sample for the About page: started before any window so
            // the first About read is already a cached millisecond answer.
            crate::metrics::prime();
            let snapshot = {
                let state = app.state::<AppState>();
                let store = state
                    .store
                    .lock()
                    .map_err(|_| std::io::Error::other("state lock poisoned"))?;
                store.snapshot()?
            };
            // The skin is a persisted preference (M4): the panel the user gets
            // is the one they last chose, not a fixed default.
            crate::panel::select_skin(&snapshot.prefs.skin);
            // Historical tray keys are removed BEFORE this run registers its
            // icon. When the pass ran after NIM_ADD, Explorer still had the
            // previous build's path stored for the same notifier and the pass
            // deleted the row it had just created.
            traypromote::prune_before_start();
            // Tray first (one native Shell_NotifyIcon call, no WebView2), then
            // hand the band to its retry thread. Everything below this point is
            // no longer between the process and the two visible surfaces.
            tray::setup(app.handle(), &snapshot)?;
            boot::mark("tray-ready");
            // Both surfaces read the same snapshot: the tray icons right away,
            // the taskbar band after the event loop is up (WebView2 refuses a
            // concurrent environment creation, so that attach retries).
            apply_surfaces(app.handle(), &snapshot);
            boot::mark("surfaces-scheduled");
            // Deferred: none of these decide whether the tray or the band exists.
            crate::notify::seed(&snapshot);
            let _ = autostart::reconcile(snapshot.prefs.autostart);
            theme::start(app.handle().clone());
            taskbar::ensure_click_hook(app.handle());
            // The panel is built once, for the selected skin only, a moment after
            // the tray and the band: four hidden webviews used to be created before
            // setup returned (one renderer each), and the panel is not needed until
            // someone clicks a chip. Deferring the build lets the band win the first
            // WebView2 slot, which is the surface the desktop is judged by.
            {
                let handle = app.handle().clone();
                let band_expected = snapshot.prefs.surfaces != "tray";
                std::thread::spawn(move || {
                    // A hidden panel is not a startup surface: let the band paint
                    // first, then build the panel one renderer later. Building it
                    // during the band's page load was competing for the same
                    // WebView2 composite/IO on the one core that was already busy.
                    let delay = if band_expected { wait_for_band_paint(1800) + 500 } else { 500 };
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        boot::mark("panel-prebuild-begin");
                        if let Err(error) = crate::panel::ensure_current(&target) {
                            eprintln!("{error}");
                        }
                        boot::mark("panel-prebuild-done");
                    });
                });
            }
            // The panel is built once and then stays hidden between uses. A
            // hidden WebView2 renderer still holds 60-100 MB; the watcher pages
            // the idle renderers out after 8 s and closes the panel after 60 s,
            // so the next open costs one build instead of an all-day renderer.
            crate::panel::start_idle_watch(app.handle());
            // One trim after the last startup surface is built (panel at 450 ms,
            // settings on demand): the pages touched only while those windows
            // were created go back to the pagefile, and a tray utility that then
            // sits idle for hours does not need them resident.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(7000));
                crate::metrics::trim_working_set();
                boot::mark("working-set-trimmed");
            });
            // Last line of defence: a stalled UI thread is what freezes
            // Explorer's taskbar, so it is watched and released from here.
            hangguard::start(app.handle());
            // Verification hook: show the native hover label with a fixed
            // payload, so a screenshot can prove the GDI pill without fighting
            // the real pointer. Off unless VOV_HOVER_TEST is set.
            if std::env::var_os("VOV_HOVER_TEST").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let log = |line: &str| {
                        use std::io::Write;
                        let path = std::env::current_exe()
                            .ok()
                            .and_then(|exe| exe.parent().map(|dir| dir.join("hover-test.log")))
                            .unwrap_or_else(|| std::path::PathBuf::from("hover-test.log"));
                        if let Ok(mut file) =
                            std::fs::OpenOptions::new().create(true).append(true).open(path)
                        {
                            let _ = writeln!(file, "{line}");
                        }
                    };
                    log("hook: thread started");
                    // The hover thread and the 4 s ensure job land after boot;
                    // wait past both so the label window exists.
                    std::thread::sleep(std::time::Duration::from_millis(7000));
                    log("hook: calling show");
                    let _ = tooltip::show(
                        &handle,
                        "hover-test",
                        "ROG 战刃 3 AP · 84% · 已休眠",
                        "asleep",
                        Some((1832, 1528)),
                    );
                    log("hook: show returned");
                    std::thread::sleep(std::time::Duration::from_secs(12));
                    tooltip::hide(&handle);
                });
            }
            // Verification hook: switch the persisted skin without a click, on
            // the same command path the settings cards call.
            if let Ok(skin) = std::env::var("VOV_SKIN_TEST") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2600));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        crate::boot::mark("skin-test-begin");
                        match crate::commands::set_pref_value(
                            &target,
                            "skin",
                            serde_json::json!(skin),
                        ) {
                            Ok(_) => crate::boot::mark("skin-test-done"),
                            Err(error) => eprintln!("E_SKIN_TEST: {error}"),
                        }
                    });
                });
            }
            // Verification hook: the settings card's write, from the thread an
            // IPC command runs on (see --skin-click).
            if let Ok(skins) = std::env::var("VOV_SKIN_CLICK") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    // A comma list switches several times in one process, which
                    // is the shape of the owner's report: the first switch must
                    // not be the only one that works.
                    for (index, skin) in skins.split(',').map(str::to_string).enumerate() {
                        // 600 ms apart after the first: faster than one full skin
                        // swap, so the jobs for two switches overlap on purpose.
                        let wait = if index == 0 { 2800 } else { 600 };
                        std::thread::sleep(std::time::Duration::from_millis(wait));
                        crate::boot::mark_t(&format!("skin-click-begin:{skin}"));
                        match crate::commands::set_pref_value(&handle, "skin", serde_json::json!(skin)) {
                            Ok(snapshot) => crate::boot::mark_t(&format!("skin-click-done:{}", snapshot.prefs.skin)),
                            Err(error) => eprintln!("E_SKIN_CLICK: {error}"),
                        }
                    }
                });
            }
            // Verification hook: run the tray menu's side switch without a click.
            if let Ok(side) = std::env::var("VOV_TASKBAR_SIDE_TEST") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = commands::vov_taskbar_side(target, side);
                    });
                });
            }
            // Verification hook: run the tray menu's align switch without a click.
            if let Ok(align) = std::env::var("VOV_TASKBAR_ALIGN_TEST") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = commands::vov_taskbar_align(target, align);
                    });
                });
            }
            // The one read timer. 0.6.0 stored refreshMin and never read it, so
            // a level only moved when 立即刷新 was pressed — and the six-state
            // machine never saw its second sample, which is why charging never
            // appeared. Started before any surface so the first wait is honest.
            refresh::start(app.handle());
            // Fetch the public community adapter pool in the background and
            // apply it without any developer action; no user data is uploaded.
            // The user explicitly requires this to be enabled by default.
            community::spawn_refresh(app.handle().clone());
            // One transparent window for chip hover labels; created after the
            // taskbar host has settled so the two WebView2 environments do not
            // race (ERROR_BUSY), then hidden until a chip asks for it.
            {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(4000));
                    let target = handle.clone();
                    crate::uiop::defer_named(&target, "tooltip-ensure", 0, |app| {
                        // The job already holds the window gate, so the builder
                        // must be the locked variant: calling the public
                        // ensure() here is what kept the label window from ever
                        // being created (0.9.2.3.8 - 0.9.3.0).
                        if let Err(error) = tooltip::ensure(app) {
                            eprintln!("{error}");
                        }
                    });
                });
            }

            // The first real scan: VOV now starts with what is actually attached
            // instead of the prototype's sample table. It runs off the setup path
            // because a protocol read can wait on a sleeping device.
            if std::env::var_os("VOV_READ_NOW").is_none() {
                let handle = app.handle().clone();
                // The first read starts with the app, not 1.2 s later: a cold
                // launch should show the real level as soon as the protocols
                // answer, and the tray/band already have a surface to paint into.
                // No delay at all now: `prefetch_start` began the scan while
                // WebView2 was booting, and `discover` waits for that one result
                // instead of scanning a second time.
                std::thread::spawn(move || {
                    if let Err(error) = probe::discover(&handle) {
                        eprintln!("E_DISCOVER: {error}");
                    }
                    // One follow-up pass: a Bluetooth device that was already
                    // connected before VOV started can still be missing from the
                    // first enumeration (measured 2026-12-11: the FlyDigi BS2 Pro
                    // appears about two seconds in, while the Xbox is already
                    // listed). Without this the row only showed up on the next
                    // five-minute read, so the band was missing a device the user
                    // was holding. A full pass costs a few hundred milliseconds.
                    std::thread::sleep(std::time::Duration::from_millis(2_500));
                    if let Err(error) = probe::discover(&handle) {
                        eprintln!("E_DISCOVER: {error}");
                    }
                });
            }

            // Verification hook: run one real read shortly after boot so a build
            // can be checked from the command line without clicking 立即刷新.
            if std::env::var_os("VOV_READ_NOW").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    match probe::refresh_now(&handle) {
                        Ok(snapshot) => {
                            for view in &snapshot.devices {
                                if let Some(value) = view.device.battery {
                                    eprintln!(
                                        "VOV_READ {} {} trust={} provider={}",
                                        view.device.id, value, view.device.trust, view.device.provider
                                    );
                                }
                            }
                        }
                        Err(error) => eprintln!("{error}"),
                    }
                });
            }

            if let Ok(value) = std::env::var("VOV_PANEL_OPEN_AFTER") {
                if let Ok(ms) = value.parse::<u64>() {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                        let target = handle.clone();
                        let _ = handle.run_on_main_thread(move || {
                            crate::boot::mark("panel-open-fired");
                            if let Err(error) = crate::panel::show(&target) {
                                eprintln!("{error}");
                            }
                        });
                    });
                }
            }
            if let Ok(value) = std::env::var("VOV_SETTINGS_OPEN_AFTER") {
                if let Ok(ms) = value.parse::<u64>() {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(ms));
                        let target = handle.clone();
                        let _ = handle.run_on_main_thread(move || {
                            crate::boot::mark("settings-open-fired");
                            if let Err(error) = crate::panel::open_settings(&target) {
                                eprintln!("{error}");
                            }
                        });
                    });
                }
            }
            if let Ok(value) = std::env::var("VOV_SHOW_PANEL") {
                let skin = if value.is_empty() || value == "1" {
                    "void"
                } else {
                    value.as_str()
                };
                let _ = panel::show_skin(app.handle(), skin);
            } else {
                panel::hide_all(app.handle());
            }

            // Verification hook: open the M4 settings window without waiting for a
            // click, so a build can be checked from the command line.
            if std::env::var_os("VOV_SHOW_SETTINGS").is_some() {
                if let Err(error) = panel::open_settings(app.handle()) {
                    eprintln!("{error}");
                }
            }

            // Verification hook: open the AI adaptation assistant window directly
            // (same path as the settings button). --adapt sets this variable.
            if std::env::var_os("VOV_SHOW_ADAPT").is_some() {
                if let Err(error) = adapt::open(app.handle()) {
                    eprintln!("{error}");
                }
            }

            // 启动后最小化到托盘. Off means a *manual* launch opens the panel
            // once; a launch from the Run key stays silent either way.
            let autostarted = std::env::var_os("VOV_AUTOSTART").is_some();
            let quiet = std::env::var_os("VOV_SHOW_PANEL").is_some()
                || std::env::var_os("VOV_SHOW_SETTINGS").is_some()
                || std::env::var_os("VOV_READ_NOW").is_some()
                || std::env::var_os("VOV_SHOW_WIDGET").is_some();
            if !snapshot.prefs.start_min && !autostarted && !quiet {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    let target = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let _ = panel::show(&target);
                    });
                });
            }

            // The launch update check: one quiet HTTPS GET to the public release
            // API, only while the preference is on. It reports a newer version;
            // it never installs without the user pressing the button.
            if snapshot.prefs.update_check_on_launch {
                updater::check_on_launch(app.handle());
            }

            // The single GUID tray notifier is registered above. Windows creates
            // its NotifyIconSettings row on NIM_ADD; this pass pins that row to
            // the visible taskbar (IsPromoted = 1) once Explorer has written it.
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(1600));
                traypromote::promote_app_icon();
            });

            // Verification hook: the skinned tray menu, opened at the cursor.
            menu::env_hook(app.handle());

            // Verification hook: one real Windows notification, so the toast
            // path can be checked from a terminal instead of waiting for a
            // battery to drop.
            // Verification hook: one real toast of every kind, so a build can
            // prove the low / full / charge path without waiting for a level.
            if std::env::var_os("VOV_NOTIFY_SELFTEST").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    if let Err(error) = crate::notify::selftest(&handle) {
                        eprintln!("E_NOTIFY_SELFTEST: {error}");
                    }
                });
            }

            if let Ok(kind) = std::env::var("VOV_NOTIFY_TEST") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    let kind = match kind.as_str() {
                        "low" | "full" | "test" => kind,
                        _ => "test".to_string(),
                    };
                    if let Err(error) = crate::notify::send_manual(&handle, &kind, None) {
                        eprintln!("E_NOTIFY_TEST: {error}");
                    }
                });
            }

            // Verification hook: run a pet import without driving the OS dialog.
            // A path written to %APPDATA%\VOV\pet-import.txt is imported once and
            // the marker is removed, so it can be used with app_launch (which
            // cannot pass environment variables).
            pet::import_marker(app.handle());

            // M5 widget: verification hooks first (a dev form/size override),
            // then the persisted on/off state.
            let mut widget_state = snapshot.clone();
            if let Some(next) = widget::env_overrides(app.handle()) {
                widget_state = next;
            }
            let forced = std::env::var_os("VOV_SHOW_WIDGET").is_some()
                || std::env::var_os("VOV_WIDGET_FORM").is_some();
            if forced {
                if let Err(error) = widget::set_visible(app.handle(), true) {
                    eprintln!("{error}");
                }
            } else if widget_state.widget.visible {
                // Off the setup path: WebView2 refuses a concurrent environment
                // creation, and the taskbar host is already racing for it. The
                // snapshot taken here is not carried into the build — the widget
                // reads the store when it actually builds, so a skin chosen in
                // the meantime is the one that appears.
                let handle = app.handle().clone();
                let band_expected = snapshot.prefs.surfaces != "tray";
                std::thread::spawn(move || {
                    // The widget is a visible startup surface too, but it is
                    // built after the band's first frame rather than on a fixed
                    // 1.2 s timer. In tray-only mode there is no band to wait for.
                    let delay = if band_expected { wait_for_band_attached(1800) + 30 } else { 600 };
                    std::thread::sleep(std::time::Duration::from_millis(delay));
                    crate::widget::apply_current(&handle);
                });
            }

            // M1 ships no product window. Set VOV_SHOW_DEV_WINDOW=1 to inspect
            // the data-layer harness at app/ui/index.html.
            if std::env::var_os("VOV_SHOW_DEV_WINDOW").is_some() {
                // No product window ships any more: the four startup windows are
                // gone and this harness page is built only when the hook asks.
                if app.get_webview_window("main").is_none() {
                    let _ = tauri::WebviewWindowBuilder::new(
                        app,
                        "main",
                        tauri::WebviewUrl::App("index.html".into()),
                    )
                    .title("Void Of Voltage")
                    .inner_size(960.0, 640.0)
                    .min_inner_size(720.0, 480.0)
                    .visible(false)
                    .build();
                }
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                }
            }
            boot::mark("setup-done");
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label().starts_with("panel") {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    // A skin swap retires the panels of the other skins and asks
                    // for this one close to be real. Every other close is the
                    // X/Esc path and only hides the panel.
                    if crate::panel::take_close_permission(window.label()) {
                        return;
                    }
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            if window.label() == "settings" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    crate::panel::note_settings_closed();
                    let _ = window.hide();
                }
            }
            if window.label() == crate::adapt::ADAPT_LABEL {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    crate::adapt::note_closed();
                    let _ = window.hide();
                }
            }
            if window.label() == crate::widget::LABEL {
                if let tauri::WindowEvent::Moved(position) = event {
                    crate::widget::on_moved(window.app_handle(), position.x, position.y);
                }
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}