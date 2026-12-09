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
    /// Localized device name, shown in the hover tooltip.
    pub name: String,
    /// Localized state word ("正常" / "充电中" / "—"), from the same snapshot the
    /// panel renders, so the tooltip never invents its own vocabulary.
    pub state: String,
    pub pct: Option<f64>,
    pub charging: bool,
    pub brand: String,
    /// `device.type` — mouse, keyboard, headset, gamepad or receiver.
    pub kind: String,
    /// Whether the type badge is drawn (the user's `trayGlyph` preference).
    pub badge: bool,
    /// Current skin id: void | aurora | porcelain. Drives the icon's frame.
    pub skin: String,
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
        let icon = unsafe {
            draw_icon(
                device.pct,
                device.charging,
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
    if let Ok(mut guard) = slots().lock() {
        *guard = keep
            .iter()
            .map(|(id, uid)| (*uid, id.clone()))
            .collect::<Vec<(u32, String)>>();
    }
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
}

/// Dark taskbar (the default): white ink, the chips' dark-theme level colours.
const DARK_TASKBAR: Palette = Palette {
    ink: [0xF2, 0xF4, 0xF7, 0xFF],
    low: [0xFF, 0x5A, 0x6E, 0xFF],
    mid: [0xF5, 0xC5, 0x42, 0xFF],
    high: [0x37, 0xD6, 0x7A, 0xFF],
    bolt: [0x7F, 0xD8, 0xFF, 0xFF],
};

/// Light taskbar: near-black ink and the chips' light-theme level colours, so
/// the same shapes keep their contrast instead of washing out.
const LIGHT_TASKBAR: Palette = Palette {
    ink: [0x1D, 0x1D, 0x1F, 0xFF],
    low: [0xD9, 0x3A, 0x4A, 0xFF],
    mid: [0xB8, 0x83, 0x00, 0xFF],
    high: [0x1F, 0xA4, 0x63, 0xFF],
    bolt: [0x1B, 0x6F, 0xA8, 0xFF],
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
    brand: &str,
    kind: &str,
    badge_wanted: bool,
    skin: &str,
) -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    let size = tray_canvas_px();
    let palette = palette();
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let level = level_color(pct, palette);
    let layout = layout(size, charging, badge_wanted);

    // The frame is part of the skin, drawn under the mark so it only shows at
    // the icon's edge: VOID has none (the filled mark is the whole reading),
    // AURORA gets a hairline halo that fills clockwise, PORCELAIN a printed
    // double-ring seal.
    draw_skin_frame(&mut pixels, size, skin, level, pct, palette.ink);

    if let Some((mask, art)) = mask_for(brand, layout.art) {
        draw_mark(&mut pixels, size, &mask, art, level, pct, layout.x, layout.y, palette.ink);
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
            blit_solid(&mut pixels, size, badge.alpha, px, 0, 0, palette.ink);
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
            // Printed seal: two concentric rules, no coloured arc.
            ring_segment(pixels, size, 10.3 * scale, 0.65 * scale, ink, 360.0, 170);
            ring_segment(pixels, size, 11.2 * scale, 0.45 * scale, ink, 360.0, 90);
        }
        _ => {}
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