//! The Windows 11 "Windows mode" drives the taskbar, and the band plus the tray
//! icons are painted once from that mode. A running app therefore has to hear
//! the system's own signal (WM_SETTINGCHANGE with `ImmersiveColorSet`) instead
//! of waiting for the next restart: without it the band and the icons keep the
//! old ink and disappear on the other background.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::OnceLock;

use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
    TranslateMessage, MSG, WNDCLASSW, WM_SETTINGCHANGE,
};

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
    let _ = APP.set(app);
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
    if msg == WM_SETTINGCHANGE {
        // Only the colour payload matters. Reacting to every settings change
        // (window metrics, icon changes, session events) made the watcher
        // repaint the tray in a loop, which is what froze the app.
        if wide_text(lp as *const u16) == "ImmersiveColorSet" {
            notify();
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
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
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
