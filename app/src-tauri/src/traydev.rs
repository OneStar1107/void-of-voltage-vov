//! One taskbar tray icon per device (independent implementation).
//!
//! A webview embedded with SetParent(Shell_TrayWnd) is a child window: Explorer
//! never treats it as a tray member, so it can only sit left of the caret and
//! the caret never moves for it. A real Shell_NotifyIcon entry is laid out by
//! Explorer itself, so every device that gets an icon pushes the caret left.
//!
//! The icon is drawn here from a block sprite and a 3x5 pixel font: no image
//! decoder, no font engine, no third-party asset.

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
    PeekMessageW, RegisterClassW, TranslateMessage, ICONINFO, MSG, PM_REMOVE, WNDCLASSW, WM_APP,
};

const ICON_PX: i32 = 32;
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

const GHOST: [&str; 12] = [
    "....####....",
    "..########..",
    ".##########.",
    "############",
    "##.##..##.##",
    "##.##..##.##",
    "############",
    "############",
    "############",
    "############",
    "#.##.##.##.#",
    "#..#..#..#..",
];

const DIGITS: [[&str; 5]; 10] = [
    ["111", "101", "101", "101", "111"],
    ["010", "110", "010", "010", "111"],
    ["111", "001", "111", "100", "111"],
    ["111", "001", "111", "001", "111"],
    ["101", "101", "111", "001", "001"],
    ["111", "100", "111", "001", "111"],
    ["111", "100", "111", "101", "111"],
    ["111", "001", "001", "001", "001"],
    ["111", "101", "111", "101", "111"],
    ["111", "101", "111", "001", "111"],
];

const WHITE: [u8; 4] = [0xF2, 0xF4, 0xF7, 0xFF];
const RED: [u8; 4] = [0x46, 0x2D, 0xFF, 0xFF];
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

unsafe fn draw_icon(
    pct: Option<f64>,
    charging: bool,
    tint: &str,
    brand: &str,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let size = ICON_PX;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let mark = brand_color(tint);

    let art = crate::brand_marks::mark_for(brand);
    for (row, line) in art.iter().enumerate() {
        for (col, ch) in line.bytes().enumerate() {
            if ch == b'#' {
                put(&mut pixels, size, col as i32, row as i32 + 7, mark);
            }
        }
    }
    for (dx, dy) in [(12, 19), (13, 20), (12, 21)] {
        put(&mut pixels, size, dx, dy, RED);
    }

    let text = match pct {
        Some(value) => format!("{:.0}", value.clamp(0.0, 100.0)),
        None => "--".to_string(),
    };
    let scale = 2;
    let advance = 4 * scale;
    let total = advance * text.chars().count() as i32 - scale;
    let mut x = (size - 1 - total).max(15);
    for ch in text.chars() {
        if let Some(digit) = ch.to_digit(10) {
            let glyph = DIGITS[digit as usize];
            for (line_index, row) in glyph.iter().enumerate() {
                for (col, bit) in row.bytes().enumerate() {
                    if bit == b'1' {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                put(
                                    &mut pixels,
                                    size,
                                    x + col as i32 * scale + sx,
                                    8 + line_index as i32 * scale + sy,
                                    if charging { GREEN } else { WHITE },
                                );
                            }
                        }
                    }
                }
            }
        }
        x += advance;
    }

    let bar = match pct {
        Some(value) => ((value.clamp(0.0, 100.0) / 100.0) * (size - 6) as f64) as i32,
        None => 0,
    };
    for bx in 3..(size - 3) {
        put(&mut pixels, size, bx, 27, DIM);
    }
    for bx in 3..(3 + bar) {
        put(&mut pixels, size, bx, 27, if charging { GREEN } else { WHITE });
    }

    unsafe { make_hicon(size, pixels) }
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
