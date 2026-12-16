//! The Windows 11 "Windows mode" drives the taskbar, and the band plus the tray
//! icons are painted once from that mode. A running app therefore has to hear
//! the system's own signal (WM_SETTINGCHANGE with `ImmersiveColorSet`) instead
//! of waiting for the next restart: without it the band and the icons keep the
//! old ink and disappear on the other background.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    RegisterDeviceNotificationW, TranslateMessage, UnregisterDeviceNotification,
    DEV_BROADCAST_DEVICEINTERFACE_W, DEVICE_NOTIFY_WINDOW_HANDLE, DBT_DEVICEARRIVAL,
    DBT_DEVICEREMOVECOMPLETE, DBT_DEVNODES_CHANGED, DBT_DEVTYP_DEVICEINTERFACE, HDEVNOTIFY, MSG,
    WNDCLASSW, WM_SETTINGCHANGE,
};

/// WM_DPICHANGED: Windows tells every top-level window when the monitor scale
/// changed (moving the display to another scaling level, or a scale change in
/// Settings). The band's host does not resize itself, so this is the signal used
/// to rebuild it.
const WM_DPICHANGED: u32 = 0x02E0;

/// WM_POWERBROADCAST: the machine slept, resumed, or changed its power source.
/// Resume is when every row's reading is stale by definition.
const WM_POWERBROADCAST: u32 = 0x0218;
/// PBT_APMRESUMEAUTOMATIC: the machine resumed without user input.
const PBT_APMRESUMEAUTOMATIC: u32 = 0x0012;
/// PBT_APMRESUMESUSPEND: the machine resumed because the user woke it.
const PBT_APMRESUMESUSPEND: u32 = 0x0007;
/// PBT_APMPOWERSTATUSCHANGE: the machine switched between battery and AC. A
/// device on a charging pad changes its bit when the *port* changes state, so
/// this is a real read trigger and not just a tray cosmetic.
const PBT_APMPOWERSTATUSCHANGE: u32 = 0x000A;

/// WM_DEVICECHANGE: a device node arrived or left. DBT_DEVNODES_CHANGED is
/// broadcast to every top-level window; the interface-level arrival/removal
/// payloads only reach a window that registered for the interface class, which
/// [pump] does for HID.
const WM_DEVICECHANGE: u32 = 0x0219;

/// {4D1E55B2-F16F-11CF-88CB-001111000030}: every HID collection belongs to this
/// interface class, so one registration covers a plugged mouse or keyboard.
const GUID_DEVINTERFACE_HID: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);

/// Let the device tree settle before reading: one plug produces several
/// broadcasts (node, interface, sometimes a volume), and a scan started halfway
/// through sees a half-attached device. 120 ms is the shortest window that still
/// collapses those into one read; the old 400 ms was paid by every plug, and it
/// is part of why a cable used to take about five seconds to show up.
const EVENT_DEBOUNCE_MS: u64 = 40;

/// A peripheral that was just plugged is *present* before it can *answer*: its
/// endpoint appears in the tree, then the first query misses while it boots. An
/// arrival is therefore re-read along a short ladder from the arrival, starting
/// at once: the first read usually lands while the endpoint is still coming up,
/// and the later rungs cover a device that needed a second to start answering.
/// The old ladder began at three seconds, so a plug that answered immediately
/// still waited three seconds plus the scan before the row changed.
const ARRIVAL_FOLLOW_UP_MS: [u64; 5] = [0, 150, 400, 900, 1_800];

/// One arrival may start at most this many follow-up reads (公开协议资料's
/// kMaxEventWakesPerStep). A device that keeps re-enumerating itself must not
/// turn the watcher into a scan loop. A ladder of six rungs inside seven seconds
/// is still one burst per plug, not a poll.
const EVENT_REFRESH_CAP: u32 = 5;

const CLASS: [u16; 14] = [
    b'V' as u16,
    b'o' as u16,
    b'v' as u16,
    b'T' as u16,
    b'h' as u16,
    b'e' as u16,
    b'm' as u16,
    b'e' as u16,
    b'W' as u16,
    b'a' as u16,
    b't' as u16,
    b'c' as u16,
    b'h' as u16,
    0,
];

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST: AtomicI64 = AtomicI64::new(0);
/// -1 unknown, 0 dark, 1 light: the last mode acted on, so a repeated broadcast
/// never repaints the same palette twice.
static MODE: AtomicI64 = AtomicI64::new(-1);
/// The taskbar scale (x1000) the band was built at; 0 until the first sample.
static LAST_DPI: AtomicI64 = AtomicI64::new(0);
/// One rebuild at a time: a scaling change produces several broadcasts.
static REBUILDING: AtomicBool = AtomicBool::new(false);
/// Device and power broadcasts go to one worker thread. A channel rather than a
/// flag: the thread blocks on it and costs nothing while nothing happens, and the
/// message itself says what the burst was (an arrival needs the follow-up reads,
/// a removal does not).
static EVENTS: OnceLock<Sender<DeviceEvent>> = OnceLock::new();
/// The HID notification registration the watcher window holds, released when the
/// message loop ends.
static DEVICE_NOTIFY: AtomicIsize = AtomicIsize::new(0);

/// What woke the reader, because the answers differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeviceEvent {
    /// A HID interface arrived: read now, and again while it boots.
    Arrived,
    /// A HID interface left: re-enumerate so its row stops claiming to be
    /// online.
    Removed,
    /// The node tree changed in a way Windows did not itemise, or the AC/battery
    /// state flipped. DBT_DEVNODES_CHANGED fires for all sorts of unrelated
    /// software nodes (Bluetooth housekeeping, phone beacons, ...), so this is
    /// served by the lightweight direct read: a full enumeration here used to
    /// cost ~600 ms several times a minute.
    Changed,
    /// The machine resumed from sleep: every persisted reading is stale.
    Resumed,
}

/// The taskbar follows `SystemUsesLightTheme` ("Windows mode"), not
/// `AppsUseLightTheme` ("App mode"): on Windows 11 the two can differ, and the
/// app-mode key would paint white ink onto a light taskbar.
pub fn system_uses_light() -> bool {
    read_dword("SystemUsesLightTheme")
        .or_else(|| read_dword("AppsUseLightTheme"))
        .map(|value| value == 1)
        .unwrap_or(true)
}

fn read_dword(name: &str) -> Option<u32> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_value::<u32, _>(name))
        .ok()
}

/// Start the watch window. Call once, after the tray exists.
pub fn start(app: AppHandle) {
    let _ = APP.set(app.clone());
    spawn_device_worker(app);
    std::thread::spawn(|| unsafe { pump() });
}

fn wide_text(pointer: *const u16) -> String {
    if pointer.is_null() {
        return String::new();
    }
    let mut units = Vec::new();
    let mut index = 0isize;
    unsafe {
        loop {
            let unit = *pointer.offset(index);
            if unit == 0 {
                break;
            }
            units.push(unit);
            index += 1;
            if index > 128 {
                break;
            }
        }
    }
    String::from_utf16_lossy(&units)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == crate::activity::WM_INPUT {
        // Only the RAW Input header is read; see activity.rs.
        crate::activity::on_wm_input(lp);
    }
    if msg == WM_DPICHANGED {
        watch_scale();
    }
    if msg == WM_DEVICECHANGE {
        // A plug is noticed here instead of at the next timer tick: without it a
        // device that was just attached waited up to a whole refresh interval
        // before it existed, which is the difference the vendor apps do not
        // have.
        let event = wp as u32;
        if event == DBT_DEVICEARRIVAL {
            signal(DeviceEvent::Arrived);
        } else if event == DBT_DEVICEREMOVECOMPLETE {
            signal(DeviceEvent::Removed);
        } else if event == DBT_DEVNODES_CHANGED {
            signal(DeviceEvent::Changed);
        }
    }
    if msg == WM_POWERBROADCAST {
        // Resume is the other half: a laptop that slept for an hour has no
        // reading younger than the sleep, so every charge claim is stale by the
        // time the screen comes back.
        let event = wp as u32;
        if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
            signal(DeviceEvent::Resumed);
        } else if event == PBT_APMPOWERSTATUSCHANGE {
            signal(DeviceEvent::Changed);
        }
    }
    if msg == WM_SETTINGCHANGE {
        // Only the payloads that matter are acted on. Reacting to every settings
        // change (icon changes, session events) made the watcher repaint the tray
        // in a loop, which is what froze the app.
        let area = wide_text(lp as *const u16);
        if area == "ImmersiveColorSet" {
            notify();
        } else if area == "WindowMetrics" {
            // A scaling change also arrives this way on some builds; the caller
            // compares the real scale, so a work-area move is a no-op.
            watch_scale();
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Rebuild the hosted band when the taskbar's real scale changed.
///
/// The first sample only records the baseline: the band that was just created is
/// already correct. A later change is debounced because one scaling change
/// produces several broadcasts, and rebuilding a WebView host is the expensive
/// part. Nothing here runs on the watcher thread: the rebuild goes through
/// `run_on_main_thread`, like every other window operation.
fn watch_scale() {
    let Some(app) = APP.get().cloned() else { return };
    let scale = crate::taskbar::taskbar_dpi_scale();
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let milli = (scale * 1000.0).round() as i64;
    let previous = LAST_DPI.swap(milli, Ordering::SeqCst);
    if previous == 0 || previous == milli {
        return;
    }
    if REBUILDING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(900));
        REBUILDING.store(false, Ordering::SeqCst);
        // Closing and re-creating a hosted WebView is a window operation, so it
        // goes through the event loop like every other one.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || crate::rebuild_taskbar_bands(&handle));
    });
}

fn notify() {
    let Some(app) = APP.get().cloned() else { return };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or(0);
    let previous = LAST.swap(now, Ordering::SeqCst);
    if now - previous < 250 {
        return;
    }
    let light = system_uses_light();
    let mode = if light { 1 } else { 0 };
    if MODE.swap(mode, Ordering::SeqCst) == mode {
        return;
    }
    let theme = if light { "light" } else { "dark" };
    let _ = app.emit("vov://theme", theme);
    // The native band paints its ink following the taskbar, so a Windows mode
    // flip has to reach it without a restart.
    crate::band_host::on_theme_changed(&app);
    std::thread::spawn(move || {
        let state = app.state::<crate::AppState>();
        let snapshot = match state.store.lock() {
            Ok(store) => store.snapshot().ok(),
            Err(_) => None,
        };
        if let Some(snapshot) = snapshot {
            // Tray and icon updates belong to the event loop; doing them on the
            // watcher thread risked a deadlock while a WebView was being built.
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                // Repaints the app icon and rebuilds the menu...
                crate::tray::refresh(&handle, &snapshot);
                // ...and re-draws every device icon from the new palette.
                crate::push_tray_devices(&handle, &snapshot);
            });
        }
    });
}

/// Hand one event to the worker. Never blocks: if the worker is in the middle of
/// a read the message queues behind it and the next loop sees it, which is the
/// debounce by construction.
fn signal(event: DeviceEvent) {
    let Some(sender) = EVENTS.get() else { return };
    // A closed receiver only happens while the process is going away; there is
    // nothing left to refresh then.
    let _ = sender.send(event);
}

/// Start the one thread that turns device and power broadcasts into reads.
///
/// It is created once and then blocks on the channel, so an idle machine pays
/// nothing for it, and a burst cannot spawn a second one. The debounce and the
/// arrival ladder both live here rather than in the window procedure: a read can
/// take a few hundred milliseconds, and a window procedure must not wait.
fn spawn_device_worker(app: AppHandle) {
    let (sender, receiver) = mpsc::channel::<DeviceEvent>();
    if EVENTS.set(sender).is_err() {
        return;
    }
    std::thread::spawn(move || {
        while let Ok(first) = receiver.recv() {
            let mut arrival = first == DeviceEvent::Arrived;
            let mut full = matches!(first, DeviceEvent::Arrived | DeviceEvent::Removed | DeviceEvent::Resumed);
            std::thread::sleep(std::time::Duration::from_millis(EVENT_DEBOUNCE_MS));
            // Drain the rest of the burst; the scan that follows sees the final
            // state and the burst costs one read, not one read per message.
            while let Ok(event) = receiver.try_recv() {
                arrival |= event == DeviceEvent::Arrived;
                full |= matches!(event, DeviceEvent::Arrived | DeviceEvent::Removed | DeviceEvent::Resumed);
            }
            // A full scan takes hundreds of milliseconds and may miss the first
            // answer while the endpoint is still coming up. The targeted probe
            // starts immediately and retries a few times, so the T7 GT changes
            // state on the first packet instead of on the scan ladder.
            crate::probe::kick_transition(&app);
            if !full {
                // A generic node-tree change (or an AC flip): re-read the rows
                // we know directly instead of re-enumerating every HID
                // collection and walking every vendor protocol again.
                read_tick(&app);
                continue;
            }
            read_now(&app);
            if !arrival {
                continue;
            }
            let mut elapsed = 0u64;
            let mut wakes = 0u32;
            for offset in ARRIVAL_FOLLOW_UP_MS {
                if wakes >= EVENT_REFRESH_CAP {
                    break;
                }
                wakes += 1;
                std::thread::sleep(std::time::Duration::from_millis(
                    offset.saturating_sub(elapsed),
                ));
                elapsed = offset;
                // The device that just arrived can take a second or two to
                // answer: keep the two prompt full scans, then poll the known
                // rows directly. Six full scans per plug were ~3.6 s of CPU.
                if wakes <= 2 {
                    read_now(&app);
                } else {
                    read_tick(&app);
                }
            }
        }
    });
}

/// One read, with the timer re-planned so the periodic loop does not fire on top
/// of it. Called from the worker thread: a protocol read never touches the UI
/// thread, and every surface update is raised from inside [crate::probe::discover].
fn read_now(app: &AppHandle) {
    match crate::probe::refresh_now(app) {
        Ok(_) => crate::refresh::mark_read(),
        Err(error) => eprintln!("E_DEVICE: read after a device change failed: {error}"),
    }
}

/// The light read for events that do not need re-enumeration.
fn read_tick(app: &AppHandle) {
    match crate::probe::refresh_tick(app) {
        Ok(()) => crate::refresh::mark_read(),
        Err(error) => eprintln!("E_DEVICE: light read after a device change failed: {error}"),
    }
}

unsafe fn pump() {
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
    wc.lpfnWndProc = Some(wnd_proc);
    wc.hInstance = instance;
    wc.lpszClassName = CLASS.as_ptr();
    if unsafe { RegisterClassW(&wc) } == 0 {
        eprintln!("E_THEME: class registration failed");
        return;
    }
    // A real (invisible) top-level window: message-only windows are skipped by
    // HWND_BROADCAST, which is how WM_SETTINGCHANGE is delivered.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            CLASS.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        eprintln!("E_THEME: watch window failed");
        return;
    }
    if !crate::activity::register(hwnd) {
        eprintln!("E_THEME: raw input activity registration failed; using global mouse fallback");
    }
    // DBT_DEVNODES_CHANGED reaches every top-level window, but the interface
    // payloads (which say *arrived* instead of just "something changed") need a
    // registration for the class. One HID registration covers every peripheral,
    // and the handle is released when the loop below ends.
    let mut filter: DEV_BROADCAST_DEVICEINTERFACE_W = unsafe { std::mem::zeroed() };
    filter.dbcc_size = std::mem::size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
    filter.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
    filter.dbcc_classguid = GUID_DEVINTERFACE_HID;
    let registration = unsafe {
        RegisterDeviceNotificationW(
            hwnd,
            &filter as *const _ as *const c_void,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )
    };
    if registration.is_null() {
        // Without it the window still hears DBT_DEVNODES_CHANGED, so a plug is
        // still noticed; only the arrival ladder is lost.
        eprintln!("E_THEME: HID notification registration failed");
    } else {
        DEVICE_NOTIFY.store(registration as isize, Ordering::SeqCst);
    }
    // Record the scale the first band was built at, so the first broadcast does
    // not tear it down for no reason.
    LAST_DPI.store(
        (crate::taskbar::taskbar_dpi_scale() * 1000.0).round() as i64,
        Ordering::SeqCst,
    );
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let registration = DEVICE_NOTIFY.swap(0, Ordering::SeqCst);
    if registration != 0 {
        unsafe { UnregisterDeviceNotification(registration as HDEVNOTIFY) };
    }
}