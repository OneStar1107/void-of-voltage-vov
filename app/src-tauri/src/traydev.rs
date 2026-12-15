//! One taskbar tray icon per device (independent implementation).
//!
//! A webview embedded with SetParent(Shell_TrayWnd) is a child window: Explorer
//! never treats it as a tray member, so it can only sit left of the caret and
//! the caret never moves for it. A real Shell_NotifyIcon entry is laid out by
//! Explorer itself, so every device that gets an icon pushes the caret left.
//!
//! The icon is the brand mark itself, used as the progress bar: the silhouette
//! stays white and the charged share is filled bottom-up in the level colour,
//! with a bolt in the corner while charging. No image decoder, no font engine,
//! no third-party asset at runtime. Windows paints tray icons at
//! `SM_CXSMICON` (24 px at 150% scaling), so two canvases are compiled in and
//! the one that matches is used, which keeps the mark at 1:1 pixels instead of
//! letting the shell resample it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIIF_NONE, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIS_HIDDEN, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DispatchMessageW,
    GetSystemMetrics, PeekMessageW, RegisterClassW, TranslateMessage, ICONINFO, MSG, PM_REMOVE,
    SM_CXSMICON, WNDCLASSW, WM_APP,
};

/// Tray canvas for a standard taskbar (Windows asks for 24 px at 150% scaling).
const ICON_24: i32 = 24;
/// Tray canvas for taskbars that ask for a larger small icon.
const ICON_32: i32 = 32;
const CALLBACK_MSG: u32 = WM_APP + 1;
const WM_LBUTTONUP: usize = 0x0202;
const WM_RBUTTONUP: usize = 0x0205;

/// The one and only application tray notifier. A fixed GUID makes Windows 11
/// bind it to one stable NotifyIconSettings row (instead of a hash of the
/// executable path), so "Other system tray icons" shows exactly one VOV entry
/// and its promoted state survives upgrades.
const APP_TRAY_UID: u32 = 0x5000;
pub const APP_TRAY_GUID_STRING: &str = "{9C3E1A52-7B64-4D0E-9A41-7C0F3F5B2D11}";
const APP_TRAY_GUID: GUID = GUID::from_u128(0x9C3E1A52_7B64_4D0E_9A41_7C0F3F5B2D11);

#[derive(Clone)]
pub struct TrayDevice {
    pub id: String,
    /// Localized device name, shown in the hover tooltip.
    pub name: String,
    /// Localized state word ("正常" / "充电中" / "—"), from the same snapshot the
    /// panel renders, so the tooltip never invents its own vocabulary.
    pub state: String,
    pub pct: Option<f64>,
    /// USB-powered only: tooltip says the state once, never "—".
    pub wired: bool,
    pub charging: bool,
    pub brand: String,
    /// `device.type` — mouse, keyboard, headset, gamepad or receiver.
    pub kind: String,
    /// Whether the type badge is drawn (the user's `trayGlyph` preference).
    pub badge: bool,
    /// Current skin id: void | aurora | porcelain. Drives the icon's frame.
    pub skin: String,
}

enum Command {
    Devices(Vec<TrayDevice>),
    /// A real Windows notification. It borrows an existing device icon when
    /// there is one, so the toast carries that brand mark; with every device
    /// icon switched off it falls back to one hidden app icon.
    Balloon {
        title: String,
        body: String,
        device: Option<String>,
        /// Answered with the shell's verdict once the notification icon has been
        /// asked, so the caller learns whether the toast was registered instead
        /// of only that the message was queued.
        ack: Sender<bool>,
    },
    RefreshIcon,
}

static SENDER: OnceLock<Sender<Command>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
static SLOTS: OnceLock<Mutex<Vec<(u32, String)>>> = OnceLock::new();

fn slots() -> &'static Mutex<Vec<(u32, String)>> {
    SLOTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Push the current device list to the tray. Safe to call from any thread.
pub fn sync(app: &AppHandle, devices: Vec<TrayDevice>) {
    let _ = APP.set(app.clone());
    let Some(tx) = sender() else { return };
    let _ = tx.send(Command::Devices(devices));
}

/// Start the single application tray icon without registering any device
/// icons. Safe to call more than once.
pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = sender();
}

/// Repaint the application icon after the taskbar theme changed. The GUID
/// identity stays the same, so Windows updates it in place.
pub fn refresh_app_icon() {
    if let Some(tx) = sender() {
        let _ = tx.send(Command::RefreshIcon);
    }
}

/// The tray thread's command channel, started on first use.
///
/// Device icons and toasts share it, so a toast that arrives before the first
/// device sync (a very early alert, the settings test button) starts the thread
/// itself instead of being dropped.
fn sender() -> Option<&'static Sender<Command>> {
    if let Some(tx) = SENDER.get() {
        return Some(tx);
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe { run(rx) });
    let _ = SENDER.set(tx);
    SENDER.get()
}

/// How long a caller waits for the tray thread to answer.
///
/// One toast is a single Shell_NotifyIcon call on that thread (a few
/// milliseconds). The bound exists so a thread that stopped pumping messages
/// cannot hang the caller, which may be the IPC thread.
const TOAST_ACK: Duration = Duration::from_millis(500);

/// Show one Windows notification through the same hidden window the device icons
/// live on.
///
/// Returns what the shell answered. A notification is not "sent" because the
/// message was queued: the notifier that carries it has to exist and accept
/// NIF_INFO, and this is the only place that can observe both.
pub fn balloon(title: &str, body: &str, device: Option<&str>) -> bool {
    let Some(tx) = sender() else { return false };
    let (ack, wait) = channel();
    let queued = tx.send(Command::Balloon {
        title: title.to_string(),
        body: body.to_string(),
        device: device.map(|value| value.to_string()),
        ack,
    });
    if queued.is_err() {
        return false;
    }
    wait.recv_timeout(TOAST_ACK).unwrap_or(false)
}

const HOST_CLASS: [u16; 11] = [
    b'V' as u16, b'o' as u16, b'v' as u16, b'T' as u16, b'r' as u16, b'a' as u16, b'y' as u16,
    b'D' as u16, b'e' as u16, b'v' as u16, 0,
];

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == CALLBACK_MSG && (wp as u32 == APP_TRAY_UID || wp == 0) {
        let Some(app) = APP.get().cloned() else {
            return 0;
        };
        match lp as usize {
            WM_LBUTTONUP => {
                let _ = app.clone().run_on_main_thread(move || {
                    crate::panel::toggle(&app);
                });
                return 0;
            }
            WM_RBUTTONUP => {
                let _ = app.clone().run_on_main_thread(move || {
                    let _ = crate::menu::popup(&app);
                });
                return 0;
            }
            _ => {}
        }
    }
    if msg == CALLBACK_MSG && (lp as usize) == WM_LBUTTONUP {
        let uid = wp as u32;
        let target = slots()
            .lock()
            .ok()
            .and_then(|guard| guard.iter().find(|(slot, _)| *slot == uid).map(|(_, id)| id.clone()));
        if let (Some(app), Some(device_id)) = (APP.get(), target) {
            let app = app.clone();
            let _ = app.clone().run_on_main_thread(move || {
                let _ = crate::panel::show_for_at(&app, &device_id, None);
            });
        }
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe fn run(rx: std::sync::mpsc::Receiver<Command>) {
    let hwnd = unsafe { create_host_window() };
    if hwnd.is_null() {
        eprintln!("E_TRAYDEV: host window failed");
        return;
    }
    unsafe { add_app_icon(hwnd) };
    let mut live: Vec<(String, u32)> = Vec::new();
    let mut last_prune = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(Command::Devices(devices)) => unsafe { apply(hwnd, &devices, &mut live) },
            Ok(Command::Balloon {
                title,
                body,
                device,
                ack,
            }) => {
                let shown = unsafe { show_balloon(hwnd, &live, &title, &body, device.as_deref()) };
                let _ = ack.send(shown);
            }
            Ok(Command::RefreshIcon) => unsafe { add_app_icon(hwnd); },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // Windows recreates a NotifyIconSettings row whenever a device icon is
        // added or modified. Drop those rows continuously so Windows' "Other
        // system tray icons" page only ever lists the one GUID application
        // entry; the live device icons remain in the overflow tray.
        if last_prune.elapsed() >= Duration::from_millis(800) {
            last_prune = Instant::now();
            crate::traypromote::prune_after_sync(&[]);
        }
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

unsafe fn create_host_window() -> HWND {
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
    wc.lpfnWndProc = Some(wnd_proc);
    wc.hInstance = instance;
    wc.lpszClassName = HOST_CLASS.as_ptr();
    unsafe { RegisterClassW(&wc) };
    unsafe {
        CreateWindowExW(
            0,
            HOST_CLASS.as_ptr(),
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
    }
}

/// Number of tray UIDs the per-device icons live in.
///
/// `traypromote.rs` prunes Windows "other system tray icons" entries only inside
/// this exact window, so the range is a contract between the two modules.
const UID_BASE: u32 = 0x5100;
const UID_SPAN: u32 = 0x100;

/// Stable tray UID for a device id, so a device keeps one slot in the
/// notification area instead of one slot per position in the list.
///
/// FNV-1a over the UTF-8 bytes, folded into the device UID window. The value is
/// a pure function of the id: reordering, adding or removing a device never
/// moves another device's icon.
fn uid_for(id: &str) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for byte in id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    UID_BASE + hash % UID_SPAN
}

/// First UID at or after `start`, wrapping inside the window, that no live icon
/// uses yet, so two ids that hash to the same slot still get their own icon.
fn free_uid(start: u32, taken: &[u32]) -> u32 {
    let offset = start.wrapping_sub(UID_BASE) % UID_SPAN;
    for step in 0..UID_SPAN {
        let candidate = UID_BASE + (offset + step) % UID_SPAN;
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    // More devices than the window holds: keep the hashed slot rather than
    // panicking or leaving the icon out.
    start
}

unsafe fn apply(hwnd: HWND, devices: &[TrayDevice], live: &mut Vec<(String, u32)>) {
    let mut keep: Vec<(String, u32)> = Vec::new();
    // UIDs already spoken for. Icons of devices that are gone still hold their
    // slot until the delete pass below runs, and handing that UID to a new
    // device would make the delete remove the icon just added.
    let mut taken: Vec<u32> = live.iter().map(|(_, uid)| *uid).collect();
    for device in devices.iter() {
        let existing = live.iter().find(|(id, _)| id == &device.id).map(|(_, uid)| *uid);
        let uid = match existing {
            Some(uid) => uid,
            None => {
                let uid = free_uid(uid_for(&device.id), &taken);
                taken.push(uid);
                uid
            }
        };
        let action = if existing.is_some() { NIM_MODIFY } else { NIM_ADD };
        let icon = unsafe {
            draw_icon(
                device.pct,
                device.charging,
                device.wired,
                &device.brand,
                &device.kind,
                device.badge,
                &device.skin,
            )
        };
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = uid;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK_MSG;
        data.hIcon = icon;
        set_tip(&mut data, &tip_text(device));
        let ok = unsafe { Shell_NotifyIconW(action, &data) } != 0;
        if !ok {
            eprintln!("E_TRAYDEV: notify {} failed", device.id);
        }
        unsafe {
            if !icon.is_null() {
                DestroyIcon(icon);
            }
        }
        keep.push((device.id.clone(), uid));
    }
    for (id, uid) in live.iter() {
        if keep.iter().any(|(kept, _)| kept == id) {
            continue;
        }
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = *uid;
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }
    *live = keep.clone();
    // Windows keeps one NotifyIconSettings row per (executable, uID) notifier,
    // including rows of icons that no longer exist. Dropping the orphans here is
    // what stops the tray settings page from growing a row for every device that
    // ever had a different id. Every live uID and the toast notifier are kept, so
    // the owner's placement of a live icon survives a restart.
    let mut live_uids: Vec<u32> = keep.iter().map(|(_, uid)| *uid).collect();
    live_uids.push(BALLOON_UID);
    crate::traypromote::prune_after_sync(&live_uids);
    if let Ok(mut guard) = slots().lock() {
        *guard = keep
            .iter()
            .map(|(id, uid)| (*uid, id.clone()))
            .collect::<Vec<(u32, String)>>();
    }
}


/// UID of the hidden fallback notifier.
///
/// Inside the device window (0x5100..=0x51FF) on purpose. traypromote treats
/// every other uID of this executable as the application icon and promotes it
/// onto the taskbar, and a second visible "Void Of Voltage" icon next to the real
/// one is exactly the duplicate the 0.8.x cleanup removed. The same range also
/// means traypromote prunes this notifier's saved settings row on every launch,
/// which costs nothing: the row is recreated when the icon is registered again,
/// and this notifier is meant to stay hidden, never to be placed.
const BALLOON_UID: u32 = 0x51FE;
/// Whether this session's fallback notifier was registered successfully. Set only
/// after Shell_NotifyIcon accepted it, and cleared again when it refuses a toast,
/// so one failure cannot disable delivery for the rest of the session.
static BALLOON_ADDED: AtomicBool = AtomicBool::new(false);

/// Show a Windows notification on the tray thread.
///
/// Windows only shows a balloon/notification for a notifier that exists, so the
/// toast borrows the icon of the device it is about (the user then sees the same
/// brand mark the tray shows). When every device icon is switched off there is
/// no notifier to borrow, and the app registers one hidden icon of its own.
unsafe fn show_balloon(
    hwnd: HWND,
    live: &[(String, u32)],
    title: &str,
    body: &str,
    device: Option<&str>,
) -> bool {
    let _ = (live, device);
    // Always use the single GUID application icon as the balloon owner. Using
    // or registering any other notifier here would make Windows persist a
    // second VOV row in "Other system tray icons".
    unsafe { toast_app(hwnd, title, body) }
}

/// One NIF_INFO update on the GUID application notifier.
unsafe fn toast_app(hwnd: HWND, title: &str, body: &str) -> bool {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = APP_TRAY_UID;
    data.uFlags = NIF_INFO | NIF_GUID;
    data.guidItem = APP_TRAY_GUID;
    data.dwInfoFlags = NIIF_NONE;
    write_wide(&mut data.szInfoTitle, title);
    write_wide(&mut data.szInfo, body);
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0;
    if !ok {
        eprintln!("E_TRAYDEV: GUID application notifier refused the toast");
    }
    ok
}

/// One NIF_INFO update on an existing notifier. Returns the shell's answer.
unsafe fn toast(hwnd: HWND, uid: u32, title: &str, body: &str) -> bool {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = uid;
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_NONE;
    write_wide(&mut data.szInfoTitle, title);
    write_wide(&mut data.szInfo, body);
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } != 0;
    if !ok {
        eprintln!("E_TRAYDEV: notification refused for uid {uid}");
        if uid == BALLOON_UID {
            // The notifier is gone. Clear the marker so the next toast registers
            // a fresh hidden icon instead of failing for the rest of the session.
            BALLOON_ADDED.store(false, Ordering::SeqCst);
        }
    }
    ok
}

/// Register the hidden fallback notifier, once per session, and only after the
/// shell accepted it.
unsafe fn ensure_balloon_notifier(hwnd: HWND) -> bool {
    if BALLOON_ADDED.load(Ordering::SeqCst) {
        return true;
    }
    let icon = unsafe { app_icon_hicon() };
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = BALLOON_UID;
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_STATE;
    data.uCallbackMessage = CALLBACK_MSG;
    data.hIcon = icon;
    // Hidden: the icon is a notifier for toasts, not another slot in the
    // notification area the user has to manage.
    data.dwState = NIS_HIDDEN;
    data.dwStateMask = NIS_HIDDEN;
    set_tip(&mut data, "Void Of Voltage");
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
    if ok {
        BALLOON_ADDED.store(true, Ordering::SeqCst);
    } else {
        eprintln!("E_TRAYDEV: hidden notifier add failed");
    }
    unsafe {
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
    ok
}

/// Register or repaint the single GUID-identified application icon.
unsafe fn add_app_icon(hwnd: HWND) -> bool {
    let icon = unsafe { app_icon_hicon() };
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = APP_TRAY_UID;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_GUID;
    data.uCallbackMessage = CALLBACK_MSG;
    data.hIcon = icon;
    data.guidItem = APP_TRAY_GUID;
    set_tip(&mut data, "Void Of Voltage · 外设电量");
    let mut action = NIM_ADD;
    let mut ok = unsafe { Shell_NotifyIconW(action, &data) } != 0;
    if !ok {
        action = NIM_MODIFY;
        ok = unsafe { Shell_NotifyIconW(action, &data) } != 0;
    }
    if !ok {
        eprintln!("E_TRAYDEV: application icon registration failed");
    }
    unsafe {
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
    ok
}

/// Copy text into one of NOTIFYICONDATAW's fixed UTF-16 buffers, zero-filling
/// it first so a shorter body cannot inherit a stale tail.
fn write_wide(buffer: &mut [u16], text: &str) {
    for unit in buffer.iter_mut() {
        *unit = 0;
    }
    let limit = buffer.len().saturating_sub(1);
    let mut written = 0usize;
    for unit in text.encode_utf16() {
        if written >= limit {
            break;
        }
        buffer[written] = unit;
        written += 1;
    }
}

/// The app mark as an HICON, with the ink of the taskbar it will be drawn on.
unsafe fn app_icon_hicon() -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let rgba = crate::app_logo::rgba(crate::traydev::taskbar_is_light());
    let mut bgra = rgba;
    // app_logo stores RGBA; the DIB below is BGRA.
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    unsafe { make_hicon(ICON_24, bgra) }
}

/// The hover text of one device icon: "名字 · 82% · 充电中".
///
/// The level is the same number the chip and the panel show, and an unread
/// device keeps the em dash instead of a fake 0% (PRD hard rule 2).
fn tip_text(device: &TrayDevice) -> String {
    let level = match device.pct {
        Some(value) => format!("{}%", value.round() as i64),
        None => "—".to_string(),
    };
    let state = device.state.trim();
    if device.wired {
        return if state.is_empty() {
            device.name.trim().to_string()
        } else {
            format!("{} · {}", device.name.trim(), state)
        };
    }
    if state.is_empty() {
        format!("{} · {level}", device.name.trim())
    } else {
        format!("{} · {level} · {state}", device.name.trim())
    }
}

/// Copy a tip into NOTIFYICONDATAW.szTip, which is a fixed 128 UTF-16 buffer.
///
/// Truncation is by code unit with one unit reserved for the NUL, so a name that
/// does not fit is cut instead of writing past the buffer. The buffer is
/// zero-filled first so no stale tail survives a shorter tip.
fn set_tip(data: &mut NOTIFYICONDATAW, text: &str) {
    let capacity = data.szTip.len();
    if capacity == 0 {
        return;
    }
    for unit in data.szTip.iter_mut() {
        *unit = 0;
    }
    let limit = capacity - 1;
    let mut written = 0usize;
    for unit in text.encode_utf16() {
        if written >= limit {
            break;
        }
        data.szTip[written] = unit;
        written += 1;
    }
}

/// How the charge fills the mark. The user asked for the colour to read
/// left-to-right rather than bottom-up, so Horizontal is the default; the
/// other two are kept because the right answer depends on the glyph.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // only the selected mode is constructed; the others are the comparison set
enum FillMode {
    /// Left edge to right edge.
    Horizontal,
    /// Bottom edge upwards, like a battery column.
    Vertical,
    /// Clockwise sweep from twelve o'clock.
    Angular,
}

/// Colours for one taskbar theme. The taskbar follows the Windows app theme, and
/// a white mark simply disappears on a light taskbar, so the ink and the level
/// colours are chosen per theme instead of assuming dark.
struct Palette {
    /// The mark's base colour: the whole silhouette when nothing is charged.
    ink: [u8; 4],
    /// Charge band: at or below the low threshold.
    low: [u8; 4],
    /// Charge band: healthy but not full.
    mid: [u8; 4],
    /// Charge band: plenty left.
    high: [u8; 4],
    /// Charging bolt: azure on the dark taskbar, a deeper mix on the light one.
    bolt: [u8; 4],
    /// Wired-only power: the cold accent the taskbar band uses (full fill).
    wired: [u8; 4],
}

/// Dark taskbar (the default): white ink, the chips' dark-theme level colours.
const DARK_TASKBAR: Palette = Palette {
    ink: [0xF2, 0xF4, 0xF7, 0xFF],
    low: [0xFF, 0x5A, 0x6E, 0xFF],
    mid: [0xF5, 0xC5, 0x42, 0xFF],
    high: [0x37, 0xD6, 0x7A, 0xFF],
    bolt: [0x7F, 0xD8, 0xFF, 0xFF],
    wired: [0x66, 0xE0, 0xCF, 0xFF],
};

/// Light taskbar: near-black ink and the chips' light-theme level colours, so
/// the same shapes keep their contrast instead of washing out.
const LIGHT_TASKBAR: Palette = Palette {
    ink: [0x1D, 0x1D, 0x1F, 0xFF],
    // 0.8.0: the old light level colours (0xD93A4A / 0xB88300 / 0x1FA463) sat
    // at 4.07 / 3.04 / 2.89 : 1 on a #F3F3F3 taskbar — the yellow and green
    // were unreadable at 16-24 px. These three clear 4.5 : 1 against a white
    // bar (5.87 / 6.16 / 5.39) and 5.29 / 5.55 / 4.86 against #F3F3F3, and
    // match the band's own light tokens in vov-band.css.
    low: [0xC4, 0x1E, 0x32, 0xFF],
    mid: [0x8A, 0x56, 0x00, 0xFF],
    high: [0x1B, 0x6F, 0xA8, 0xFF],
    bolt: [0x1B, 0x6F, 0xA8, 0xFF],
    wired: [0x0B, 0x7A, 0x70, 0xFF],
};

/// Same low-battery threshold the core applies to the chips (prefs default 20).
const LOW_THRESHOLD: f64 = 20.0;
/// Above this share the charge reads as healthy.
const MID_THRESHOLD: f64 = 50.0;

/// Whether the Windows mode is light, which is what the taskbar follows.
pub(crate) fn taskbar_is_light() -> bool {
    crate::theme::system_uses_light()
}

fn palette() -> &'static Palette {
    if taskbar_is_light() {
        &LIGHT_TASKBAR
    } else {
        &DARK_TASKBAR
    }
}
/// Charge fills the mark left-to-right (see `FillMode`).
const FILL: FillMode = FillMode::Horizontal;

/// Write one pixel. The DIB is BGRA, while the palette constants above are the
/// RGB the design uses, so the channels are swapped here once instead of the
/// constants carrying a colour nobody can read.
fn put(pixels: &mut [u8], size: i32, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= size || y >= size {
        return;
    }
    let index = ((y * size + x) * 4) as usize;
    pixels[index] = color[2];
    pixels[index + 1] = color[1];
    pixels[index + 2] = color[0];
    pixels[index + 3] = color[3];
}

/// Paint one coverage pixel, premultiplied, so antialiased edges stay clean
/// against whatever the taskbar draws behind the icon.
fn blend(pixels: &mut [u8], size: i32, x: i32, y: i32, color: [u8; 4], coverage: u8) {
    let alpha = coverage as u32;
    put(
        pixels,
        size,
        x,
        y,
        [
            ((color[0] as u32 * alpha) / 255) as u8,
            ((color[1] as u32 * alpha) / 255) as u8,
            ((color[2] as u32 * alpha) / 255) as u8,
            coverage,
        ],
    );
}

/// Colour of the charged share: red at or below the low threshold, yellow while
/// it is only half full, green once there is plenty left. A device whose level
/// cannot be read has no charged share at all.
fn level_color(pct: Option<f64>, palette: &Palette) -> Option<[u8; 4]> {
    let value = pct?;
    if value <= LOW_THRESHOLD {
        Some(palette.low)
    } else if value <= MID_THRESHOLD {
        Some(palette.mid)
    } else {
        Some(palette.high)
    }
}

/// Pick the canvas whose mark size matches what the shell paints, so the shell
/// never has to resample our pixels.
fn tray_canvas_px() -> i32 {
    let metric = unsafe { GetSystemMetrics(SM_CXSMICON) };
    if metric >= 28 {
        ICON_32
    } else {
        ICON_24
    }
}

/// Where the mark, the bolt and the type badge go on one canvas.
struct Layout {
    /// Box the mark mask was rendered at.
    art: u8,
    x: i32,
    y: i32,
    /// Badge box in pixels, 0 when this canvas draws no badge.
    badge: u8,
    /// Bolt box in pixels, always drawn in the top-right corner.
    bolt: i32,
}

/// One shared grid for the idle and the charging icon, which is what the user
/// asked for after seeing the two states side by side: same size, same place.
///
/// The mark drops to 20 px (32 px canvas) and the two 13 px badges share the top
/// band — the type badge on the left, the charging bolt on the right, opposite
/// corners exactly as requested. Nothing moves when a device starts charging; the
/// bolt simply appears.
///
/// With the badge switched off the old mark-only layout is kept (and the mark
/// still shrinks while charging, so the bolt has a corner of its own).
fn layout(canvas: i32, charging: bool, want_badge: bool) -> Layout {
    match (canvas, want_badge) {
        (32, true) => Layout {
            art: MARK_WITH_BADGE_32,
            x: 6,
            y: 12,
            badge: BADGE_32,
            bolt: 13,
        },
        (_, true) => Layout {
            art: MARK_WITH_BADGE_24,
            x: 4,
            y: 9,
            badge: BADGE_24,
            bolt: 10,
        },
        (32, false) if charging => Layout {
            art: crate::brand_marks::ART_CHARGING,
            x: 0,
            y: 10,
            badge: 0,
            bolt: crate::brand_marks::BOLT_32 as i32,
        },
        (32, false) => Layout {
            art: crate::brand_marks::ART_32,
            x: 2,
            y: 2,
            badge: 0,
            bolt: crate::brand_marks::BOLT_32 as i32,
        },
        (_, false) if charging => Layout {
            art: crate::brand_marks::ART_CHARGING,
            x: 0,
            y: 5,
            badge: 0,
            bolt: crate::brand_marks::BOLT_24 as i32,
        },
        _ => Layout {
            art: crate::brand_marks::ART_24,
            x: 1,
            y: 1,
            badge: 0,
            bolt: crate::brand_marks::BOLT_24 as i32,
        },
    }
}

/// Mark box beside the badge, on the 32 px canvas. The table has no 20 px mask,
/// so the 22 px one is resampled once per draw; the marks are bold enough to
/// survive it and nothing is stretched at paint time.
const MARK_WITH_BADGE_32: u8 = 20;
/// Mark box beside the badge, on the 24 px canvas (from the 18 px mask).
const MARK_WITH_BADGE_24: u8 = 15;
/// Badge box on the 32 px canvas: big enough that the five types stay apart.
const BADGE_32: u8 = 13;
/// Badge box on the 24 px canvas.
const BADGE_24: u8 = 10;

unsafe fn draw_icon(
    pct: Option<f64>,
    charging: bool,
    wired: bool,
    brand: &str,
    kind: &str,
    badge_wanted: bool,
    skin: &str,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let size = tray_canvas_px();
    let palette = palette();
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    // Wired-only is not a percentage: the device icon paints a full mark in
    // the cold wired accent (and a full skin frame/rail), never an empty or
    // 0% battery. Tooltip and panel carry the same state.
    let pct = if wired { Some(100.0) } else { pct };
    let level = if wired { Some(palette.wired) } else { level_color(pct, palette) };
    let layout = layout(size, charging, badge_wanted);

    // The frame is part of the skin, drawn under the mark so it only shows at
    // the icon's edge: VOID has none (the filled mark is the whole reading) and
    // AURORA gets a hairline halo that fills clockwise.
    draw_skin_frame(&mut pixels, size, skin, level, pct, palette.ink);

    if let Some((mask, art)) = mask_for(brand, layout.art) {
        draw_mark(&mut pixels, size, &mask, art, level, pct, layout.x, layout.y, palette.ink);
    }
    // PORCELAIN is printed over the mark instead: its rule and charge rail have
    // to stay visible where the artwork is solid, and a frame drawn underneath a
    // 22 px mark is a frame nobody sees once Windows resamples to 16 px.
    if skin == "porcelain" {
        porcelain_print(&mut pixels, size, level, pct, palette.ink);
    }
    if charging {
        if let Some(bolt) = crate::brand_marks::bolt_for(size as u8) {
            let want = layout.bolt;
            let mask = if bolt.px as i32 == want {
                bolt.alpha.to_vec()
            } else {
                resample(bolt.alpha, bolt.px as i32, want)
            };
            blit_solid(
                &mut pixels,
                size,
                &mask,
                want,
                size - want,
                0,
                palette.bolt,
            );
        }
    }
    if layout.badge > 0 {
        if let Some(badge) = crate::type_marks::sprite_for(kind, layout.badge) {
            let px = badge.px as i32;
            // Left corner, opposite the charging bolt on the right.
            blit_solid(&mut pixels, size, badge.alpha, px, 0, 0, if wired { palette.wired } else { palette.ink });
        }
    }

    if let Ok(dir) = std::env::var("VOV_DUMP_ICON") {
        let name = format!(
            "{}-{}-{}",
            brand.to_ascii_lowercase(),
            kind,
            if charging { "charging" } else { "idle" }
        );
        dump_icon(&dir, &name, size, &pixels);
    }

    unsafe { make_hicon(size, pixels) }
}


/// Distance-to-radius coverage, used to paint the per-skin frame.
fn ring_segment(
    pixels: &mut [u8],
    size: i32,
    radius: f32,
    thickness: f32,
    color: [u8; 4],
    sweep_deg: f32,
    alpha: u8,
) {
    let center = size as f32 / 2.0;
    let reach = (radius + thickness).ceil() as i32 + 1;
    let start = (center as i32 - reach).max(0);
    let end = (center as i32 + reach).min(size - 1);
    for y in start..=end {
        for x in start..=end {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let edge = (thickness / 2.0 + 0.5 - (distance - radius).abs()).clamp(0.0, 1.0);
            if edge <= 0.0 {
                continue;
            }
            if sweep_deg < 359.5 {
                let angle = dy.atan2(dx).to_degrees();
                let from_top = (angle + 90.0).rem_euclid(360.0);
                if from_top > sweep_deg {
                    continue;
                }
            }
            let coverage = (edge * alpha as f32).round().clamp(0.0, 255.0) as u8;
            blend(pixels, size, x, y, color, coverage);
        }
    }
}

/// A skin's tray frame. Drawn before the mark, so the mark keeps its silhouette
/// and the frame reads as a rim.
fn draw_skin_frame(
    pixels: &mut [u8],
    size: i32,
    skin: &str,
    level: Option<[u8; 4]>,
    pct: Option<f64>,
    ink: [u8; 4],
) {
    let scale = size as f32 / 24.0;
    match skin {
        "aurora" => {
            // A faint full ring plus a clockwise hairline arc: the AURORA band
            // uses the same single-colour arc, so the tray and the bar agree.
            ring_segment(pixels, size, 10.6 * scale, 0.9 * scale, ink, 360.0, 46);
            let sweep = pct.unwrap_or(0.0).clamp(0.0, 100.0) as f32 * 3.6;
            if sweep > 0.5 {
                ring_segment(
                    pixels,
                    size,
                    10.6 * scale,
                    1.1 * scale,
                    level.unwrap_or(ink),
                    sweep,
                    255,
                );
            }
        }
        "porcelain" => {
            // Nothing here: the printed plate is drawn on top of the mark by
            // porcelain_print. Two thin rings behind the mark were the one
            // shape AURORA already owns, which is why the skins looked alike.
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// PORCELAIN: a printed plate
// ---------------------------------------------------------------------------
//
// PORCELAIN is paper and print, so its tray icon is the opposite of AURORA's
// halo: hard, axis-aligned rules, square corners, and no antialiased curve
// anywhere. Every edge below is written with `put` instead of `blend`, so a
// line is either ink or paper. That is what keeps the frame alive when Windows
// resamples the 24 px canvas to 16 px: a full-coverage 1 px rule keeps about two
// thirds of its ink, while the 0.45-coverage hairline of the old double ring
// simply disappeared.
//
// The plate carries the reading, in the same order the skin uses everywhere:
// a double-rule frame, and a charge rail printed across the bottom of the plate
// from left to right in the level colour.

/// One printed plate's pixel grid at the current canvas size.
struct PrintBox {
    /// Inset from the canvas edge to the outer rule.
    outer: i32,
    /// Thickness of the outer rule: one pixel at 24, two at 32.
    thick: i32,
    /// Inset of the second rule, which is also the left edge of the rail.
    inner: i32,
    /// Right and bottom edge of the second rule.
    inner1: i32,
    /// First row of the charge rail.
    rail_top: i32,
    /// Height of the charge rail.
    rail_h: i32,
    /// Arm length of the corner ticks of the blank form.
    arm: i32,
}

/// Grid of the printed plate. Every number is derived from the canvas size, so
/// the 24 px and the 32 px icon are one drawing rather than two hand-tuned
/// tables.
fn print_box(size: i32) -> PrintBox {
    let scale = size as f32 / 24.0;
    let outer = ((1.2 * scale).round() as i32).max(1);
    let thick = if size >= 32 { 2 } else { 1 };
    let gap = (scale.round() as i32).max(1);
    let inner = outer + thick + gap;
    let inner1 = size - 1 - inner;
    let rail_h = ((1.8 * scale).round() as i32).max(2);
    PrintBox {
        outer,
        thick,
        inner,
        inner1,
        rail_top: inner1 - rail_h + 1,
        rail_h,
        arm: ((3.0 * scale).round() as i32).max(2),
    }
}

/// Print the PORCELAIN plate over the mark: the double rule, the charge rail
/// that doubles as the bottom rule, and the two forms that are not a plain
/// reading (unknown and full).
fn porcelain_print(
    pixels: &mut [u8],
    size: i32,
    level: Option<[u8; 4]>,
    pct: Option<f64>,
    ink: [u8; 4],
) {
    let plate = print_box(size);
    let far = size - 1 - plate.outer;
    for step in 0..plate.thick {
        for x in plate.outer..=far {
            put(pixels, size, x, plate.outer + step, ink);
            put(pixels, size, x, far - step, ink);
        }
        for y in plate.outer..=far {
            put(pixels, size, plate.outer + step, y, ink);
            put(pixels, size, far - step, y, ink);
        }
    }

    let Some(share) = pct else {
        // Unreadable: an open form. Four corner ticks stand where the second
        // rule would run and no rail is printed at all, so "no reading" is a
        // blank form instead of a bar that happens to be empty.
        for (x, y, dx, dy) in [
            (plate.inner, plate.inner, 1, 1),
            (plate.inner1, plate.inner, -1, 1),
            (plate.inner, plate.inner1, 1, -1),
            (plate.inner1, plate.inner1, -1, -1),
        ] {
            for step in 0..plate.arm {
                put(pixels, size, x + dx * step, y, ink);
                put(pixels, size, x, y + dy * step, ink);
            }
        }
        return;
    };

    // A full device is sealed: the second rule takes the level colour, so 100%
    // is a closed print and not just a rail that reached the end.
    let edge = match level {
        Some(colour) if share >= 99.5 => colour,
        _ => ink,
    };
    for x in plate.inner..=plate.inner1 {
        put(pixels, size, x, plate.inner, edge);
    }
    for y in plate.inner..plate.rail_top {
        put(pixels, size, plate.inner, y, edge);
        put(pixels, size, plate.inner1, y, edge);
    }

    // Charge rail: an ink track printed from the left in the level colour. The
    // share is rounded rather than truncated, so 99% still reaches the end.
    let span = plate.inner1 - plate.inner + 1;
    let lit = (span as f64 * share.clamp(0.0, 100.0) / 100.0).round() as i32;
    for y in plate.rail_top..plate.rail_top + plate.rail_h {
        for x in plate.inner..=plate.inner1 {
            put(pixels, size, x, y, ink);
        }
    }
    if let Some(colour) = level {
        // At 0% the rail would carry no colour at all, which is the picture the
        // blank form already uses. A short level tick marks the zero stop, so an
        // empty device and an unread one stay apart.
        let width = if lit > 0 {
            lit
        } else {
            ((span as f32 * 0.16).round() as i32).max(2)
        };
        for y in plate.rail_top..plate.rail_top + plate.rail_h {
            for x in plate.inner..plate.inner + width {
                put(pixels, size, x, y, colour);
            }
        }
    }
}

/// Development aid: with VOV_DUMP_ICON=<dir> set, every drawn icon is also
/// written there as a 32-bit BMP. The tray is drawn off-screen, so this is the
/// only way to inspect the exact pixels Windows shows without a screenshot of a
/// taskbar that may be hidden or covered.
fn dump_icon(dir: &str, name: &str, size: i32, pixels: &[u8]) {
    let _ = std::fs::create_dir_all(dir);
    let stride = size as usize * 4;
    let image_bytes = stride * size as usize;
    let mut out = Vec::with_capacity(54 + image_bytes);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + image_bytes) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    for value in [0u32, image_bytes as u32, 2835, 2835, 0, 0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    // BMP rows run bottom-up, and the pixels are already BGRA.
    for row in (0..size).rev() {
        let start = row as usize * stride;
        out.extend_from_slice(&pixels[start..start + stride]);
    }
    let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
    if let Err(error) = std::fs::write(&path, out) {
        eprintln!("E_TRAYDUMP: {}: {error}", path.display());
    }
}

/// The mark mask at `art` px. The table holds 18, 22 and 28 px masks; the 20 px
/// box the badge layout asks for is resampled from the 22 px one, so no new mask
/// has to be generated (and nothing is stretched at paint time).
fn mask_for(brand: &str, art: u8) -> Option<(Vec<u8>, i32)> {
    if let Some(sprite) = crate::brand_marks::sprite_for(brand, art) {
        return Some((sprite.alpha.to_vec(), sprite.px as i32));
    }
    let source = [
        crate::brand_marks::ART_CHARGING,
        crate::brand_marks::ART_24,
        crate::brand_marks::ART_32,
    ]
    .into_iter()
    .find(|size| *size > art)?;
    let sprite = crate::brand_marks::sprite_for(brand, source)?;
    let scaled = resample(sprite.alpha, sprite.px as i32, art as i32);
    Some((scaled, art as i32))
}

/// Bilinear resample of a square coverage mask.
fn resample(source: &[u8], from: i32, to: i32) -> Vec<u8> {
    let mut out = vec![0u8; (to * to) as usize];
    let ratio = from as f32 / to as f32;
    for y in 0..to {
        for x in 0..to {
            let fx = ((x as f32 + 0.5) * ratio - 0.5).clamp(0.0, (from - 1) as f32);
            let fy = ((y as f32 + 0.5) * ratio - 0.5).clamp(0.0, (from - 1) as f32);
            let x0 = fx.floor() as i32;
            let y0 = fy.floor() as i32;
            let x1 = (x0 + 1).min(from - 1);
            let y1 = (y0 + 1).min(from - 1);
            let tx = fx - x0 as f32;
            let ty = fy - y0 as f32;
            let at = |px: i32, py: i32| source[(py * from + px) as usize] as f32;
            let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
            let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
            out[(y * to + x) as usize] = (top * (1.0 - ty) + bottom * ty).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// The icon is the progress bar: the whole mark stays white and the charged
/// share is filled along the `FILL` axis in the level colour, so the size of the
/// coloured part is the percentage and no separate bar is needed.
#[allow(clippy::too_many_arguments)]
fn draw_mark(
    pixels: &mut [u8],
    size: i32,
    mask: &[u8],
    art: i32,
    level: Option<[u8; 4]>,
    pct: Option<f64>,
    x0: i32,
    y0: i32,
    ink: [u8; 4],
) {
    let charged = pct.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    for y in 0..art {
        for x in 0..art {
            let coverage = mask[(y * art + x) as usize];
            if coverage == 0 {
                continue;
            }
            let color = match level {
                Some(color) if position(FILL, art, x, y) <= charged => color,
                _ => ink,
            };
            blend(pixels, size, x0 + x, y0 + y, color, coverage);
        }
    }
}

/// Where a pixel sits on the fill axis, 0 at the empty end and 1 at the full end.
fn position(mode: FillMode, art: i32, x: i32, y: i32) -> f64 {
    match mode {
        FillMode::Horizontal => (x + 1) as f64 / art as f64,
        FillMode::Vertical => (art - y) as f64 / art as f64,
        FillMode::Angular => {
            let half = art as f64 / 2.0;
            let dx = x as f64 + 0.5 - half;
            let dy = y as f64 + 0.5 - half;
            // atan2 measured from twelve o'clock, normalised to 0..1 clockwise.
            let angle = dx.atan2(-dy);
            let turns = if angle < 0.0 { angle + std::f64::consts::TAU } else { angle };
            turns / std::f64::consts::TAU
        }
    }
}

/// Paint a mask in one colour at an explicit origin (the charging bolt and the
/// device-type badge).
fn blit_solid(
    pixels: &mut [u8],
    size: i32,
    mask: &[u8],
    art: i32,
    x0: i32,
    y0: i32,
    color: [u8; 4],
) {
    for y in 0..art {
        for x in 0..art {
            let coverage = mask[(y * art + x) as usize];
            if coverage == 0 {
                continue;
            }
            blend(pixels, size, x0 + x, y0 + y, color, coverage);
        }
    }
}

unsafe fn make_hicon(
    size: i32,
    pixels: Vec<u8>,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let hdc: HDC = unsafe { GetDC(std::ptr::null_mut()) };
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB as u32;
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let color: HBITMAP =
        unsafe { CreateDIBSection(hdc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0) };
    if !bits.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len()) };
    }
    // 1bpp mask: bit set means "leave the screen alone". Without it Windows
    // ignores the colour bitmap's alpha and the icon draws as an empty box,
    // which is exactly what the first build did.
    let stride = ((size + 31) / 32 * 4) as usize;
    let mut mask_bits = vec![0u8; stride * size as usize];
    for y in 0..size {
        for x in 0..size {
            let alpha = pixels[((y * size + x) * 4 + 3) as usize];
            if alpha == 0 {
                let index = y as usize * stride + (x / 8) as usize;
                mask_bits[index] |= 0x80 >> (x % 8);
            }
        }
    }
    let mask: HBITMAP = unsafe {
        CreateBitmap(size, size, 1, 1, mask_bits.as_ptr() as *const std::ffi::c_void)
    };
    unsafe { ReleaseDC(std::ptr::null_mut(), hdc) };
    let mut icon_info: ICONINFO = unsafe { std::mem::zeroed() };
    icon_info.fIcon = 1;
    icon_info.hbmColor = color;
    icon_info.hbmMask = mask;
    let icon = unsafe { CreateIconIndirect(&icon_info) };
    if icon.is_null() {
        eprintln!("E_TRAYDEV: CreateIconIndirect failed");
    }
    unsafe {
        DeleteObject(color as HGDIOBJ);
        DeleteObject(mask as HGDIOBJ);
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_window(uid: u32) -> bool {
        (UID_BASE..UID_BASE + UID_SPAN).contains(&uid)
    }

    /// RGB of one pixel. The canvas itself is BGRA for the DIB, so the channels
    /// are swapped back here instead of in every assertion.
    fn rgb_at(pixels: &[u8], size: i32, x: i32, y: i32) -> [u8; 3] {
        let index = ((y * size + x) * 4) as usize;
        [pixels[index + 2], pixels[index + 1], pixels[index]]
    }

    fn alpha_at(pixels: &[u8], size: i32, x: i32, y: i32) -> u8 {
        pixels[((y * size + x) * 4 + 3) as usize]
    }

    #[test]
    fn uid_is_stable_for_the_same_id() {
        assert_eq!(uid_for("hid:0B05:1ACE"), uid_for("hid:0B05:1ACE"));
        assert_eq!(uid_for(""), uid_for(""));
    }

    #[test]
    fn uid_stays_inside_the_device_window() {
        for id in [
            "",
            "a",
            "hid:0B05:1ACE",
            "ROG 夜魔 X",
            "a-very-long-device-identifier-that-keeps-going-for-a-while",
        ] {
            assert!(in_window(uid_for(id)), "{id} fell outside 0x5100..=0x51FF");
        }
    }

    #[test]
    fn shipped_device_ids_land_on_separate_slots() {
        let ids = [
            "hid:0B05:1ACE",
            "hid:0B05:1A72",
            "hid:36F9:F009",
            "hid:17EF:6042",
            "bt:0C:02:54:00:00:01",
            "hid:046D:C539",
            "hid:3434:0280",
            "hid:1B1C:1B49",
        ];
        let mut slots: Vec<u32> = ids.iter().map(|id| uid_for(id)).collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), ids.len(), "two shipped device ids collide");
    }

    #[test]
    fn a_taken_slot_probes_to_the_next_one() {
        let start = UID_BASE + 0x40;
        let taken = [start, UID_BASE + 0x41];
        assert_eq!(free_uid(start, &taken), UID_BASE + 0x42);
    }

    #[test]
    fn probing_wraps_inside_the_window() {
        let start = UID_BASE + UID_SPAN - 1;
        assert_eq!(free_uid(start, &[start]), UID_BASE);
    }

    #[test]
    fn a_full_window_backs_off_to_the_hashed_slot() {
        let taken: Vec<u32> = (0..UID_SPAN).map(|offset| UID_BASE + offset).collect();
        assert_eq!(free_uid(UID_BASE + 7, &taken), UID_BASE + 7);
    }

    #[test]
    fn the_plate_fits_both_canvases() {
        for size in [24, 32] {
            let plate = print_box(size);
            assert!(plate.outer >= 1, "no paper margin at {size} px");
            assert!(
                plate.inner > plate.outer,
                "no gap between the rules at {size} px"
            );
            assert!(
                plate.inner1 > plate.inner,
                "second rule has no width at {size} px"
            );
            assert!(
                plate.rail_h >= 2,
                "rail thinner than two pixels at {size} px"
            );
            assert!(
                plate.rail_top > plate.inner,
                "the rail swallows the plate at {size} px"
            );
            assert!(
                plate.inner1 < size - plate.outer,
                "rule outside the canvas at {size} px"
            );
        }
    }

    #[test]
    fn a_reading_prints_the_frame_and_the_rail() {
        let size = 24;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let ink = [0xF2, 0xF4, 0xF7, 0xFF];
        let level = [0x37, 0xD6, 0x7A, 0xFF];
        porcelain_print(&mut pixels, size, Some(level), Some(62.0), ink);
        let plate = print_box(size);

        // Frame on every edge, paper on the canvas edge.
        assert_eq!(alpha_at(&pixels, size, 1, 1), 255);
        assert_eq!(alpha_at(&pixels, size, 22, 1), 255);
        assert_eq!(alpha_at(&pixels, size, 1, 22), 255);
        assert_eq!(alpha_at(&pixels, size, 0, 0), 0);

        // The rail is printed across the whole plate, in the level colour only
        // as far as the share reaches.
        let rail = plate.rail_top;
        assert_eq!(alpha_at(&pixels, size, plate.inner, rail), 255);
        assert_eq!(alpha_at(&pixels, size, plate.inner1, rail), 255);
        assert_eq!(
            rgb_at(&pixels, size, plate.inner, rail),
            [level[0], level[1], level[2]]
        );
        assert_eq!(
            rgb_at(&pixels, size, plate.inner1, rail),
            [ink[0], ink[1], ink[2]]
        );
    }

    #[test]
    fn an_unreadable_level_prints_no_rail() {
        let size = 24;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let ink = [0xF2, 0xF4, 0xF7, 0xFF];
        porcelain_print(&mut pixels, size, None, None, ink);
        let plate = print_box(size);

        // The blank form: a corner tick is printed, the rail row is empty.
        assert_eq!(alpha_at(&pixels, size, plate.inner, plate.inner), 255);
        assert_eq!(alpha_at(&pixels, size, plate.inner + 3, plate.rail_top), 0);
        assert_eq!(alpha_at(&pixels, size, plate.inner1 - 1, plate.rail_top), 0);
    }

    #[test]
    fn an_empty_level_marks_the_zero_stop() {
        let size = 24;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let ink = [0xF2, 0xF4, 0xF7, 0xFF];
        let level = [0xFF, 0x5A, 0x6E, 0xFF];
        porcelain_print(&mut pixels, size, Some(level), Some(0.0), ink);
        let plate = print_box(size);

        // 0% is a real reading, so it keeps the rail and starts with a tick.
        assert_eq!(
            rgb_at(&pixels, size, plate.inner, plate.rail_top),
            [level[0], level[1], level[2]]
        );
        assert_eq!(
            rgb_at(&pixels, size, plate.inner1, plate.rail_top),
            [ink[0], ink[1], ink[2]]
        );
    }

    #[test]
    fn a_full_level_seals_the_second_rule() {
        let size = 24;
        let mut pixels = vec![0u8; (size * size * 4) as usize];
        let ink = [0x1D, 0x1D, 0x1F, 0xFF];
        let level = [0x1F, 0xA4, 0x63, 0xFF];
        porcelain_print(&mut pixels, size, Some(level), Some(100.0), ink);
        let plate = print_box(size);

        // The top of the second rule carries the level colour at 100%.
        assert_eq!(
            rgb_at(&pixels, size, plate.inner + 4, plate.inner),
            [level[0], level[1], level[2]]
        );
        // ...and the rail reaches the far edge of the plate.
        assert_eq!(
            rgb_at(&pixels, size, plate.inner1, plate.rail_top),
            [level[0], level[1], level[2]]
        );
    }
}
