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

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::AppHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, GetDC, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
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

#[derive(Clone)]
pub struct TrayDevice {
    pub id: String,
    pub label: String,
    pub pct: Option<f64>,
    pub charging: bool,
    pub brand: String,
}

struct Command {
    devices: Vec<TrayDevice>,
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
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(Command { devices });
        return;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe { run(rx) });
    let _ = SENDER.set(tx);
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(Command { devices });
    }
}

const HOST_CLASS: [u16; 11] = [
    b'V' as u16, b'o' as u16, b'v' as u16, b'T' as u16, b'r' as u16, b'a' as u16, b'y' as u16,
    b'D' as u16, b'e' as u16, b'v' as u16, 0,
];

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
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
    let mut live: Vec<(String, u32)> = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(cmd) => unsafe { apply(hwnd, &cmd.devices, &mut live) },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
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

unsafe fn apply(hwnd: HWND, devices: &[TrayDevice], live: &mut Vec<(String, u32)>) {
    let mut keep: Vec<(String, u32)> = Vec::new();
    for (index, device) in devices.iter().enumerate() {
        let existing = live.iter().find(|(id, _)| id == &device.id).map(|(_, uid)| *uid);
        let uid = existing.unwrap_or(0x5100 + index as u32);
        let action = if existing.is_some() { NIM_MODIFY } else { NIM_ADD };
        let icon = unsafe { draw_icon(device.pct, device.charging, &device.brand) };
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = uid;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK_MSG;
        data.hIcon = icon;
        write_wide(&mut data.szTip, &tip_text(device));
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
    if let Ok(mut guard) = slots().lock() {
        *guard = keep
            .iter()
            .map(|(id, uid)| (*uid, id.clone()))
            .collect::<Vec<(u32, String)>>();
    }
}

fn tip_text(device: &TrayDevice) -> String {
    match device.pct {
        Some(value) => format!("{} - {:.0}%", device.label, value),
        None => format!("{} - --", device.label),
    }
}

fn write_wide(target: &mut [u16], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let take = encoded.len().min(target.len().saturating_sub(1));
    target[..take].copy_from_slice(&encoded[..take]);
    target[take] = 0;
}

/// How the charge fills the mark. The user asked for the colour to read
/// left-to-right rather than bottom-up, so `Horizontal` is the default; the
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
}

/// Dark taskbar (the default): white ink, the chips' dark-theme level colours.
const DARK_TASKBAR: Palette = Palette {
    ink: [0xF2, 0xF4, 0xF7, 0xFF],
    low: [0xFF, 0x5A, 0x6E, 0xFF],
    mid: [0xF5, 0xC5, 0x42, 0xFF],
    high: [0x37, 0xD6, 0x7A, 0xFF],
};

/// Light taskbar: near-black ink and the chips' light-theme level colours, so
/// the same shapes keep their contrast instead of washing out.
const LIGHT_TASKBAR: Palette = Palette {
    ink: [0x1D, 0x1D, 0x1F, 0xFF],
    low: [0xD9, 0x3A, 0x4A, 0xFF],
    mid: [0xB8, 0x83, 0x00, 0xFF],
    high: [0x1F, 0xA4, 0x63, 0xFF],
};

/// Same low-battery threshold the core applies to the chips (prefs default 20).
const LOW_THRESHOLD: f64 = 20.0;
/// Above this share the charge reads as healthy.
const MID_THRESHOLD: f64 = 50.0;

/// Whether the Windows app theme is light, which is what the taskbar follows.
fn taskbar_is_light() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|value| value == 1)
        .unwrap_or(false)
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

/// Which mask to draw and where to put it.
///
/// Charging shrinks the mark to the 18 px tracing and drops it into the lower
/// left, so the bolt floats in the empty top-right corner instead of sitting on
/// top of the logo. Idle keeps the mark as large as the canvas allows.
fn layout(canvas: i32, charging: bool) -> (u8, i32, i32) {
    match (canvas, charging) {
        (24, false) => (crate::brand_marks::ART_24, 1, 1),
        (24, true) => (crate::brand_marks::ART_CHARGING, 0, 5),
        (32, false) => (crate::brand_marks::ART_32, 2, 2),
        _ => (crate::brand_marks::ART_CHARGING, 0, 10),
    }
}

unsafe fn draw_icon(
    pct: Option<f64>,
    charging: bool,
    brand: &str,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let size = tray_canvas_px();
    let palette = palette();
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let level = level_color(pct, palette);
    let (art, x0, y0) = layout(size, charging);

    if let Some(sprite) = crate::brand_marks::sprite_for(brand, art) {
        draw_mark(&mut pixels, size, &sprite, level, pct, x0, y0, palette.ink);
    }
    if charging {
        if let Some(bolt) = crate::brand_marks::bolt_for(size as u8) {
            blit_solid(&mut pixels, size, &bolt, size - bolt.px as i32, 0, palette.high);
        }
    }

    unsafe { make_hicon(size, pixels) }
}

/// The icon is the progress bar: the whole mark stays white and the charged
/// share is filled along the `FILL` axis in the level colour, so the size of the
/// coloured part is the percentage and no separate bar is needed.
fn draw_mark(
    pixels: &mut [u8],
    size: i32,
    sprite: &crate::brand_marks::Sprite,
    level: Option<[u8; 4]>,
    pct: Option<f64>,
    x0: i32,
    y0: i32,
    ink: [u8; 4],
) {
    let art = sprite.px as i32;
    let charged = pct.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    for y in 0..art {
        for x in 0..art {
            let coverage = sprite.alpha[(y * art + x) as usize];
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

/// Paint a mask in one colour at an explicit origin (used for the bolt).
fn blit_solid(
    pixels: &mut [u8],
    size: i32,
    sprite: &crate::brand_marks::Sprite,
    x0: i32,
    y0: i32,
    color: [u8; 4],
) {
    let art = sprite.px as i32;
    for y in 0..art {
        for x in 0..art {
            let coverage = sprite.alpha[(y * art + x) as usize];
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