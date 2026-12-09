//! One taskbar tray icon per device (independent implementation).
//!
//! A webview embedded with SetParent(Shell_TrayWnd) is a child window: Explorer
//! never treats it as a tray member, so it can only sit left of the caret and
//! the caret never moves for it. A real Shell_NotifyIcon entry is laid out by
//! Explorer itself, so every device that gets an icon pushes the caret left.
//!
//! The icon is composed here from the embedded brand masks in
//! `assets/tray/brand-marks.bin` (see `brand_marks`) plus a level bar: no image
//! decoder, no font engine, no third-party asset at runtime. Windows paints tray
//! icons at `SM_CXSMICON` (24 px at 150% scaling), so two canvases are compiled
//! in and the one that matches is used, which keeps the mark at 1:1 pixels
//! instead of letting the shell resample it.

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
    /// Brand accent colour as #RRGGBB, so the mark carries brand identity
    /// until per-brand art lands.
    pub tint: String,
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
        let icon = unsafe { draw_icon(device.pct, device.charging, &device.tint, &device.brand) };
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

const WHITE: [u8; 4] = [0xF2, 0xF4, 0xF7, 0xFF];
const GREEN: [u8; 4] = [0x7E, 0xE0, 0xA6, 0xFF];
const DIM: [u8; 4] = [0x5C, 0x64, 0x6E, 0xFF];

fn put(pixels: &mut [u8], size: i32, x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= size || y >= size {
        return;
    }
    let index = ((y * size + x) * 4) as usize;
    pixels[index..index + 4].copy_from_slice(&color);
}

fn brand_color(hex: &str) -> [u8; 4] {
    let raw = hex.trim().trim_start_matches('#');
    if raw.len() >= 6 {
        let red = u8::from_str_radix(&raw[0..2], 16).unwrap_or(0xF2);
        let green = u8::from_str_radix(&raw[2..4], 16).unwrap_or(0xF4);
        let blue = u8::from_str_radix(&raw[4..6], 16).unwrap_or(0xF7);
        // Lift very dark brand colours so the mark stays visible on the dark
        // taskbar the same way the chip does in the panel.
        let lift = |value: u8| -> u8 { value.max(0x6A) };
        return [lift(blue), lift(green), lift(red), 0xFF];
    }
    WHITE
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

unsafe fn draw_icon(
    pct: Option<f64>,
    charging: bool,
    tint: &str,
    brand: &str,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let size = tray_canvas_px();
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let mark = brand_color(tint);

    match crate::brand_marks::sprite_for(brand, size as u8) {
        Some(sprite) => blit(&mut pixels, size, &sprite, mark),
        None => draw_battery(&mut pixels, size, mark),
    }
    draw_level(&mut pixels, size, pct, charging);

    unsafe { make_hicon(size, pixels) }
}

/// Blend one brand mask into the canvas, horizontally centred in the band above
/// the level bar. Colour is premultiplied by coverage so antialiased edges stay
/// clean against whatever the taskbar paints behind the icon.
fn blit(pixels: &mut [u8], size: i32, sprite: &crate::brand_marks::Sprite, color: [u8; 4]) {
    let art = sprite.px as i32;
    let x0 = (size - art) / 2;
    let y0 = 1;
    for y in 0..art {
        for x in 0..art {
            let coverage = sprite.alpha[(y * art + x) as usize];
            if coverage == 0 {
                continue;
            }
            let alpha = coverage as u32;
            let tinted = [
                ((color[0] as u32 * alpha) / 255) as u8,
                ((color[1] as u32 * alpha) / 255) as u8,
                ((color[2] as u32 * alpha) / 255) as u8,
                coverage,
            ];
            put(pixels, size, x0 + x, y0 + y, tinted);
        }
    }
}

/// Neutral battery for a brand the table has no mark for: outline plus nub, sized
/// to the same box a real mark occupies.
fn draw_battery(pixels: &mut [u8], size: i32, color: [u8; 4]) {
    let stroke = 2;
    let art = if size >= 32 { 28 } else { 20 };
    let x0 = (size - art) / 2 + 1;
    let y0 = 1;
    let body_w = art - 4 - stroke;
    let body_h = art - 2;
    let x1 = x0 + body_w;
    let y1 = y0 + body_h;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let on_edge = x < x0 + stroke || x > x1 - stroke || y < y0 + stroke || y > y1 - stroke;
            if on_edge {
                put(pixels, size, x, y, color);
            }
        }
    }
    let nub_h = body_h / 3;
    let nub_top = y0 + body_h / 2 - nub_h / 2;
    for y in nub_top..=(nub_top + nub_h) {
        for x in (x1 + 1)..=(x1 + 2).min(size - 1) {
            put(pixels, size, x, y, color);
        }
    }
}

/// Battery level as a bar under the mark: a dim track always, the filled part in
/// white, or green while charging. A device whose level cannot be read keeps the
/// empty track, and the tooltip says `--` instead of inventing a number.
fn draw_level(pixels: &mut [u8], size: i32, pct: Option<f64>, charging: bool) {
    let x0 = 2;
    let x1 = size - 3;
    let y = size - 3;
    for x in x0..=x1 {
        for dy in 0..2 {
            put(pixels, size, x, y + dy, DIM);
        }
    }
    let Some(value) = pct else {
        return;
    };
    let width = ((value.clamp(0.0, 100.0) / 100.0) * (x1 - x0 + 1) as f64).round() as i32;
    let color = if charging { GREEN } else { WHITE };
    for x in x0..(x0 + width).min(x1 + 1) {
        for dy in 0..2 {
            put(pixels, size, x, y + dy, color);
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
