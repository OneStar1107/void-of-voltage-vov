//! The native taskbar band.
//!
//! The band used to be a transparent WebView2 page hosted by
//! tauri-plugin-deskband11lib. It is now one WS_POPUP layered child window per
//! taskbar, attached with deskband11lib::TaskbarContentHost directly, painted
//! with UpdateLayeredWindow from the frame vov-band renders.
//!
//! Everything window-shaped lives here so taskbar.rs keeps owning only the
//! preference files, the placement metrics and the global hook:
//!
//! * one window + one host per real taskbar (primary and secondary),
//! * the frame cache (last BandFrame + signature + pixel size), which lets a
//!   recreated window show the previous pixels before the renderer runs again,
//! * hover hit-testing against the frame's own hit rectangles,
//! * IME unbinding for the band window (the panel and settings keep theirs).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use deskband11lib::{
    HostEvent, TaskbarContentHost, TaskbarContentHostOptions, TaskbarContentPlacement,
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    ScreenToClient, SelectObject, ValidateRect, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::Ime::{ImmAssociateContext, ImmGetContext, ImmReleaseContext};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetWindowRect,
    IsWindow, RegisterClassW, ShowWindow, UpdateLayeredWindow, HTTRANSPARENT,
    MA_NOACTIVATE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST,
    WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_POPUP,
};

use vov_band::{
    signature, Align, BandHit, BandModel, Form, RingStyle, Side, Skin, State, Theme,
};
use vov_core::Snapshot;

/// Client height the band asks the host for, in DIPs.
pub(crate) const HEIGHT_DIP: f64 = 54.0;
/// The right-hand strip is sized for four plates (device cap 4).
pub(crate) const WIDTH_RIGHT_DIP: f64 = 420.0;
pub(crate) const WIDTH_LEFT_DIP: f64 = 543.0;

/// Class name of the band window, UTF-16, NUL terminated.
const CLASS: &[u16] = &[
    b'V' as u16,
    b'o' as u16,
    b'v' as u16,
    b'B' as u16,
    b'a' as u16,
    b'n' as u16,
    b'd' as u16,
    b'H' as u16,
    b'o' as u16,
    b's' as u16,
    b't' as u16,
    0,
];

/// A live host, kept on the thread that created it: TaskbarContentHost is
/// !Send, and its events are delivered from this thread's message loop.
struct HostSlot {
    index: i32,
    generation: u64,
    hwnd: isize,
    host: TaskbarContentHost,
}

thread_local! {
    static HOSTS: RefCell<Vec<HostSlot>> = const { RefCell::new(Vec::new()) };
    static DIBS: RefCell<Vec<(isize, Dib)>> = const { RefCell::new(Vec::new()) };
}

/// Geometry shared with the mouse hook and the tooltip watchdog. Written on the
/// event loop, read from the hook worker; every read copies what it needs and
/// drops the lock before walking rectangles.
#[derive(Clone)]
struct BandState {
    index: i32,
    generation: u64,
    hwnd: isize,
    scale: f64,
    width_dip: f64,
    height_dip: f64,
    /// Client rectangles in DIPs, from the frame that is actually on screen.
    hits: Vec<BandHit>,
    /// id -> (tip, state) for the chips in hits, from the same model.
    meta: Vec<(String, String, String)>,
    /// The side this window was created for ("left"/"right").
    side: String,
    attached: bool,
    /// Something has been uploaded to this window (possibly before attaching).
    painted: bool,
    /// The visible-first-frame mark has been written.
    first_frame_done: bool,
    /// When the window was created, in process-boot milliseconds.
    created_ms: u128,
    attach_ms: u128,
}

static STATE: Mutex<Vec<BandState>> = Mutex::new(Vec::new());
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
/// One paint pass queued on the event loop. Many state writes often land in the
/// same millisecond; only the first one posts, and the run re-reads the store so
/// it always paints the newest snapshot.
static REFRESH_QUEUED: AtomicBool = AtomicBool::new(false);
/// Attempts spent on a band that fails to attach, so a hung Explorer does not
/// leave a retry loop running forever.
static ATTACH_FAILS: AtomicU64 = AtomicU64::new(0);

struct CachedFrame {
    sig: u64,
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    hits: Vec<BandHit>,
}

/// The first-frame cache. A recreated band shows the previous pixels
/// immediately, and a re-render that would produce the same fingerprint is
/// skipped entirely.
static CACHE: Mutex<Option<CachedFrame>> = Mutex::new(None);

/// The last geometry the host actually gave us, per side. A recreated band
/// (Explorer restart, DPI change) has to ask for the size the previous one had:
/// during a shell restart the taskbar is still being measured, so asking "how
/// much free room is there now" answered 160 DIPs for a strip that settles at
/// 328 and the recreated band stayed narrow.
static LAST_GEOMETRY: Mutex<Option<(String, f64, f64)>> = Mutex::new(None);

fn remembered_geometry(side: &str) -> Option<(f64, f64)> {
    LAST_GEOMETRY
        .lock()
        .ok()
        .and_then(|last| {
            last.as_ref().and_then(|(last_side, width, height)| {
                (last_side == side && *width > 80.0 && *height > 8.0)
                    .then_some((*width, *height))
            })
        })
}

fn remember_geometry(side: &str, width_dip: f64, height_dip: f64) {
    if !width_dip.is_finite() || width_dip <= 0.0 || height_dip <= 0.0 {
        return;
    }
    if let Ok(mut last) = LAST_GEOMETRY.lock() {
        *last = Some((side.to_string(), width_dip, height_dip));
    }
}

fn cache_enabled() -> bool {
    std::env::var_os("VOV_BAND_NO_CACHE").is_none()
}


fn debug_on() -> bool {
    std::env::var_os("VOV_BAND_DEBUG").is_some()
}

/// One line into %LOCALAPPDATA%\VOV\band.log. Only called when --band-debug
/// set the environment: this is a developer hook, never telemetry.
fn trace(message: &str) {
    if !debug_on() {
        return;
    }
    use std::io::Write;
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("band.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "{}\t{message}", crate::taskbar::now_ms());
    }
}

fn boot_ms() -> u128 {
    // The boot clock is the closest thing the app has to "ms since process
    // start": its origin is taken before the Tauri builder.
    crate::boot::elapsed_ms()
}

/// A band owned by this index.
pub(crate) fn has_band(index: i32) -> bool {
    STATE
        .lock()
        .map(|records| records.iter().any(|record| record.index == index))
        .unwrap_or(false)
}

/// How many band windows exist (one per taskbar).
pub(crate) fn count() -> usize {
    STATE.lock().map(|records| records.len()).unwrap_or(0)
}

/// True while at least one band window exists.
pub(crate) fn present() -> bool {
    count() > 0
}

/// Width of the band actually on screen, in DIPs; the settings previews draw
/// their row in the same box the taskbar does.
pub(crate) fn width_dip() -> Option<f64> {
    STATE
        .lock()
        .ok()
        .and_then(|records| records.first().map(|record| record.width_dip))
        .filter(|width| width.is_finite() && *width > 0.0)
}

/// True while at least one band has chip rectangles the pointer can land on.
pub(crate) fn has_surface() -> bool {
    STATE
        .lock()
        .map(|records| records.iter().any(|record| !record.hits.is_empty()))
        .unwrap_or(false)
}

/// (bands with chips, band windows) - the hover debug line and the tooltip
/// watchdog use the first as "there is anything to hover at all".
pub(crate) fn hit_counts() -> (usize, usize) {
    let Ok(records) = STATE.lock() else {
        return (0, 0);
    };
    (
        records.iter().filter(|record| !record.hits.is_empty()).count(),
        records.len(),
    )
}

/// The chip under a screen point: id, hover sentence, state and the label
/// anchor (the chip's top centre in screen pixels).
///
/// The conversion is Windows' own ScreenToClient on the band HWND, so DPI and
/// a child window inside Shell_TrayWnd both come out right. Runs on the hook
/// worker without ever touching the event loop.
pub(crate) fn hit_at(x: i32, y: i32) -> Option<(String, String, String, i32, i32)> {
    let records: Vec<BandState> = STATE.lock().map(|records| records.clone()).unwrap_or_default();
    hit_at_in(&records, x, y)
}

fn hit_at_in(records: &[BandState], x: i32, y: i32) -> Option<(String, String, String, i32, i32)> {
    for record in records {
        if record.hwnd == 0 || record.hits.is_empty() {
            continue;
        }
        let scale = record.scale.max(0.1);
        let mut local = POINT { x, y };
        if unsafe { ScreenToClient(record.hwnd as HWND, &mut local) } == 0 {
            continue;
        }
        let cx = local.x as f64 / scale;
        let cy = local.y as f64 / scale;
        for hit in &record.hits {
            if cx < hit.x || cx > hit.x + hit.w || cy < hit.y || cy > hit.y + hit.h {
                continue;
            }
            let (tip, state) = record
                .meta
                .iter()
                .find(|(id, _, _)| id == &hit.id)
                .map(|(_, tip, state)| (tip.clone(), state.clone()))
                .unwrap_or_default();
            let anchor_x = x - ((cx - (hit.x + hit.w / 2.0)) * scale).round() as i32;
            let anchor_y = y - (cy * scale).round() as i32;
            if debug_on() {
                trace(&format!(
                    "hover band={} cursor=({x},{y}) client=({cx:.1},{cy:.1}) scale={scale:.3} hit={}",
                    record.index,
                    hit.id.chars().take(24).collect::<String>()
                ));
            }
            return Some((hit.id.clone(), tip, state, anchor_x, anchor_y));
        }
    }
    None
}

/// The chip under the pointer right now. The tooltip reconcile pass polls this.
pub(crate) fn hover_target() -> Option<(String, String, String, i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return None;
    }
    hit_at(point.x, point.y)
}

/// The side the band should use: the debug override first, then the saved file.
fn side() -> String {
    std::env::var("VOV_TASKBAR_SIDE")
        .ok()
        .filter(|side| side == "left" || side == "right")
        .unwrap_or_else(|| crate::taskbar::current_side())
}

/// The width the band should ask the host for, in DIPs.
pub(crate) fn desired_width_dip(side: &str) -> f64 {
    let available = crate::taskbar::available_width_logical();
    if side == "right" {
        WIDTH_RIGHT_DIP.min(available.max(160.0))
    } else {
        available.clamp(220.0, 1200.0)
    }
}

fn current_scale() -> f64 {
    let scale = crate::taskbar::taskbar_dpi_scale();
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn register_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = instance;
        wc.lpszClassName = CLASS.as_ptr();
        if RegisterClassW(&wc) == 0 {
            // A second setup pass after teardown hits this path: the class is
            // still registered, and RegisterClassW reports 0 with that error.
            eprintln!("E_BAND: window class registration failed");
            return false;
        }
        true
    })
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        // The band only paints and reports hover: every pointer event has to go
        // to the taskbar button under it, never to this window.
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            unsafe { ValidateRect(hwnd, std::ptr::null()) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// One frame's backing store: a top-down 32bpp DIB section selected into a
/// memory DC. Recreated only when the frame's pixel size changes.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Dib {
    fn new(width: u32, height: u32) -> Option<Dib> {
        if width == 0 || height == 0 {
            return None;
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width as i32;
            info.bmiHeader.biHeight = -(height as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = 0; // BI_RGB
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                screen,
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                std::ptr::null_mut(),
                0,
            );
            ReleaseDC(std::ptr::null_mut(), screen);
            if bitmap.is_null() || bits.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                DeleteObject(bitmap as HGDIOBJ);
                return None;
            }
            let old = SelectObject(dc, bitmap as HGDIOBJ);
            Some(Dib {
                dc,
                bitmap,
                old,
                bits: bits.cast::<u8>(),
                width,
                height,
            })
        }
    }

    fn copy_from(&mut self, pixels: &[u8]) -> bool {
        let need = self.width as usize * self.height as usize * 4;
        if pixels.len() != need || self.bits.is_null() {
            return false;
        }
        unsafe { std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.bits, need) };
        true
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

/// Upload one frame to a layered window. pptDst is null: the host owns where the
/// window is, we only ever replace its pixels.
fn upload(hwnd: HWND, pixels: &[u8], width: u32, height: u32, reuse: bool) -> Result<(), String> {
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    if screen.is_null() {
        return Err("E_BAND: no screen DC".to_string());
    }
    let blended = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let size = SIZE {
        cx: width as i32,
        cy: height as i32,
    };
    let source = POINT { x: 0, y: 0 };
    let mut result = Err("E_BAND: no DIB".to_string());
    DIBS.with_borrow_mut(|slot| {
        let needs_new = !reuse
            || !matches!(slot.iter().find(|(id, _)| *id == hwnd as isize), Some((_, dib)) if dib.width == width && dib.height == height);
        if needs_new {
            if let Some(position) = slot.iter().position(|(id, _)| *id == hwnd as isize) {
                slot.remove(position);
            }
            match Dib::new(width, height) {
                Some(dib) => slot.push((hwnd as isize, dib)),
                None => return,
            }
        }
        let Some((_, dib)) = slot.iter_mut().find(|(id, _)| *id == hwnd as isize) else {
            return;
        };
        if !dib.copy_from(pixels) {
            result = Err("E_BAND: frame size does not match the DIB".to_string());
            return;
        }
        let ok = unsafe {
            UpdateLayeredWindow(
                hwnd,
                screen,
                std::ptr::null(),
                &size,
                dib.dc,
                &source,
                0,
                &blended,
                ULW_ALPHA,
            )
        };
        result = if ok != 0 {
            Ok(())
        } else {
            Err(format!(
                "E_BAND: UpdateLayeredWindow failed ({})",
                std::io::Error::last_os_error()
            ))
        };
    });
    unsafe { ReleaseDC(std::ptr::null_mut(), screen) };
    result
}

fn release_dib(hwnd: isize) {
    DIBS.with_borrow_mut(|slot| {
        slot.retain(|(id, _)| *id != hwnd);
    });
}

/// IME off for the band window only. The panel and the settings window keep
/// their input method because their search boxes need it.
fn unbind_ime(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let before = unsafe { ImmGetContext(hwnd) };
    if debug_on() {
        trace(&format!(
            "ime: before hwnd={:#x} himc={:?}",
            hwnd as usize, before
        ));
    }
    unsafe { ImmAssociateContext(hwnd, std::ptr::null_mut()) };
    let after = unsafe { ImmGetContext(hwnd) };
    if debug_on() {
        trace(&format!(
            "ime: after hwnd={:#x} himc={:?} (null is the proof)",
            hwnd as usize, after
        ));
    }
    if !after.is_null() {
        unsafe { ImmReleaseContext(hwnd, after) };
    }
    if !before.is_null() && before != after {
        unsafe { ImmReleaseContext(hwnd, before) };
    }
}

fn trace_geometry(hwnd: HWND, label: &str) {
    if !debug_on() {
        return;
    }
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetWindowRect(hwnd, &mut outer);
        GetClientRect(hwnd, &mut client);
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    trace(&format!(
        "{label}: hwnd={:#x} outer=({},{} {}x{}) client={}x{} dpi={dpi} scale={:.3}",
        hwnd as usize,
        outer.left,
        outer.top,
        outer.right - outer.left,
        outer.bottom - outer.top,
        client.right - client.left,
        client.bottom - client.top,
        f64::from(dpi) / 96.0
    ));
}

fn update_state(generation: u64, change: impl FnOnce(&mut BandState)) {
    if let Ok(mut records) = STATE.lock() {
        if let Some(record) = records.iter_mut().find(|record| record.generation == generation) {
            change(record);
        }
    }
}

fn with_state(generation: u64) -> Option<BandState> {
    STATE
        .lock()
        .ok()
        .and_then(|records| records.iter().find(|record| record.generation == generation).cloned())
}

fn snapshot_of(app: &AppHandle) -> Option<Snapshot> {
    let state = app.state::<crate::AppState>();
    state.store.lock().ok().and_then(|store| store.snapshot().ok())
}

/// Build the renderer's model from one snapshot and one band's geometry.
fn build_model(snapshot: &Snapshot, width_dip: f64, height_dip: f64, scale: f64) -> BandModel {
    let prefs = &snapshot.prefs;
    let skin = Skin::parse(&prefs.skin);
    // The debug form override is a view switch, not a preference write.
    let form = match std::env::var("VOV_TASKBAR_FORM").ok().as_deref() {
        Some(form @ ("chip" | "capsule" | "ring" | "dial")) => Form::parse(form),
        _ => Form::parse(&prefs.tray_form),
    };
    let theme = if crate::theme::system_uses_light() {
        Theme::Light
    } else {
        Theme::Dark
    };
    let side = Side::parse(&side());
    let align = Align::parse(&crate::taskbar::current_align());
    let ring = if prefs.ring_style == "segmented" {
        RingStyle::Segmented
    } else {
        RingStyle::Continuous
    };
    let mut devices = Vec::new();
    for view in &snapshot.devices {
        if view.device.hidden || !view.device.chip_show {
            continue;
        }
        let Some(battery) = view.device.battery else {
            continue;
        };
        devices.push(vov_band::BandDevice {
            id: view.device.id.clone(),
            name: view.name_text.clone(),
            brand: view.device.brand.clone(),
            kind: view.device.device_type.clone(),
            pct: Some(battery as f64),
            // The digits only, exactly as the panel prints them ("82", "-").
            pct_text: view.pct.clone(),
            state: State::parse(&view.state),
            tip: tip_text(snapshot, view),
        });
    }
    BandModel {
        skin,
        form,
        theme,
        side,
        align,
        ring,
        reduce_motion: prefs.reduce_motion,
        scale,
        width_dip,
        height_dip,
        empty_text: snapshot.i18n.get("noDevices").cloned().unwrap_or_default(),
        devices,
    }
}

/// The band's tip contract (the old page's tipText, line for line): a connecting device says what it is
/// doing and what the last real level was, everything else name/level/state.
fn tip_text(snapshot: &Snapshot, view: &vov_core::DeviceView) -> String {
    let state_word = snapshot
        .i18n
        .get(&view.state_key)
        .cloned()
        .unwrap_or_default();
    let em_dash = "\u{2014}";
    if view.state == "connecting" {
        let mut parts = vec![view.name_text.clone(), state_word];
        if view.pct != em_dash {
            let last = snapshot
                .i18n
                .get("lastPct")
                .map(|text| text.replace("{n}", &view.pct))
                .unwrap_or_else(|| format!("last {}%", view.pct));
            parts.push(last);
        }
        parts.retain(|part| !part.is_empty());
        return parts.join(" \u{00b7} ");
    }
    let unit = if view.pct == em_dash { "" } else { "%" };
    format!(
        "{} \u{00b7} {}{} \u{00b7} {}",
        view.name_text, view.pct, unit, state_word
    )
}

/// Create the band for one taskbar, inside a window-gate job.
pub(crate) fn create_locked(app: &AppHandle, index: i32) -> Result<(), String> {
    if has_band(index) {
        return Ok(());
    }
    if !register_class() {
        return Err("E_BAND: the band class is not registered".to_string());
    }
    let generation = NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
    let side = side();
    // A recreated band asks for the size it had; a first launch asks the
    // taskbar how much room there is.
    let (width_dip, height_dip) =
        remembered_geometry(&side).unwrap_or_else(|| (desired_width_dip(&side), HEIGHT_DIP));
    let scale = current_scale();
    let width_px = (width_dip * scale).round().max(1.0) as i32;
    let height_px = (height_dip * scale).round().max(1.0) as i32;
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    // Created off-screen: it is shown once while still a top-level window (the
    // deskband contract), and this keeps that moment invisible.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            CLASS.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            -32000,
            -32000,
            width_px,
            height_px,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err(format!(
            "E_BAND: CreateWindowExW failed ({})",
            std::io::Error::last_os_error()
        ));
    }
    crate::boot::mark("band-window");
    trace_geometry(hwnd, "created");
    unbind_ime(hwnd);

    let record = BandState {
        index,
        generation,
        hwnd: hwnd as isize,
        scale,
        width_dip,
        height_dip,
        side: side.clone(),
        hits: Vec::new(),
        meta: Vec::new(),
        attached: false,
        painted: false,
        first_frame_done: false,
        created_ms: boot_ms(),
        attach_ms: 0,
    };
    if let Ok(mut records) = STATE.lock() {
        records.push(record);
    }

    let placement = if side == "right" {
        TaskbarContentPlacement::BeforeNotificationArea
    } else {
        TaskbarContentPlacement::LeftEdge
    };
    let options = TaskbarContentHostOptions {
        preferred_width: Some(width_dip * scale),
        preferred_height: Some(height_dip * scale),
        preferred_monitor_identity: Some(index),
        placement: Some(placement),
        animate_layout_changes: Some(false),
        // The band's geometry only moves when the taskbar does. Six seconds is
        // the old band's interval; the host is native now, so it can stay.
        layout_refresh_interval: Some(Duration::from_millis(6000)),
        allow_fixed_slot_resize: Some(true),
        track_taskbar_buttons: Some(true),
        track_notification_area: Some(true),
        ..Default::default()
    };
    let host = match TaskbarContentHost::new(hwnd as isize, &options) {
        Ok(host) => host,
        Err(error) => {
            unsafe { DestroyWindow(hwnd) };
            if let Ok(mut records) = STATE.lock() {
                records.retain(|record| record.generation != generation);
            }
            return Err(format!("E_BAND: host creation failed: {error}"));
        }
    };
    {
        let app = app.clone();
        host.set_event_handler(move |event| {
            on_host_event(&app, index, generation, hwnd as isize, event)
        });
    }
    HOSTS.with_borrow_mut(|hosts| {
        hosts.push(HostSlot {
            index,
            generation,
            hwnd: hwnd as isize,
            host,
        })
    });

    // First paint while the window is still a top-level window: the cache can
    // answer it, and the window is shown after that.
    paint_index(app, index, false);
    unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    trace_geometry(hwnd, "shown");
    if let Err(error) = host_attach(index, generation) {
        return Err(error);
    }
    trace(&format!(
        "create: idx={index} gen={generation} dip={width_dip:.1}x{height_dip:.1} scale={scale:.3}"
    ));
    Ok(())
}

fn host_attach(index: i32, generation: u64) -> Result<(), String> {
    let result = HOSTS.with_borrow(|hosts| {
        hosts
            .iter()
            .find(|slot| slot.index == index && slot.generation == generation)
            .map(|slot| slot.host.attach_when_layout_ready())
    });
    match result {
        Some(Ok(())) => Ok(()),
        Some(Err(error)) => Err(format!("E_BAND: attach failed: {error}")),
        None => Err("E_BAND: attach: no host".to_string()),
    }
}

fn on_host_event(app: &AppHandle, index: i32, generation: u64, hwnd: isize, event: &HostEvent) {
    match event {
        HostEvent::Attached => {
            crate::boot::mark("band-attach");
            let scale = unsafe { GetDpiForWindow(hwnd as HWND) } as f64 / 96.0;
            update_state(generation, |record| {
                record.attached = true;
                record.attach_ms = boot_ms();
                if scale.is_finite() && scale > 0.0 {
                    record.scale = scale;
                }
            });
            crate::note_band_attached();
            trace_geometry(hwnd as HWND, "attached");
            trace(&format!("attach: idx={index} gen={generation}"));
            // Reparenting runs Explorer's own window setup; re-assert the IME
            // dissociation here as well, and log the context so the proof is
            // after the window is really inside the taskbar.
            unbind_ime(hwnd as HWND);
            // The window was reparented: re-upload what it already had so the
            // pixels are guaranteed to survive the parent change.
            paint_index(app, index, true);
        }
        HostEvent::ContentBoundsChanged {
            max_width,
            width,
            height,
        } => {
            let width = *width;
            let height = *height;
            let max_width = *max_width;
            let scale = unsafe { GetDpiForWindow(hwnd as HWND) } as f64 / 96.0;
            let scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                current_scale()
            };
            if debug_on() {
                trace(&format!(
                    "bounds: idx={index} gen={generation} {width:.1}x{height:.1} max_width={max_width:.1} scale={scale:.3}"
                ));
            }
            let side = with_state(generation).map(|record| record.side);
            update_state(generation, |record| {
                record.scale = scale;
                if width.is_finite() && width > 0.0 {
                    record.width_dip = width / scale;
                }
                if height.is_finite() && height > 0.0 {
                    record.height_dip = height / scale;
                }
            });
            if let (Some(side), true, true) = (side, width > 0.0, height > 0.0) {
                remember_geometry(&side, width / scale, height / scale);
            }
            paint_index(app, index, false);
        }
        HostEvent::TaskbarEdgeChanged(edge) => {
            trace(&format!("edge: idx={index} gen={generation} {edge:?}"));
            // A vertical taskbar swaps the box the row lives in; the geometry
            // arrives through ContentBoundsChanged, this just makes sure the
            // current frame is re-uploaded after the move.
            paint_index(app, index, true);
        }
        HostEvent::TaskbarWindowRecreationRequired => {
            schedule_recreate(app, index, generation, 300);
        }
        HostEvent::AttachFailed(error) => {
            eprintln!("E_BAND: attach failed for {index}/{generation}: {error}");
            trace(&format!("attach-failed: idx={index} gen={generation}: {error}"));
            // Give up after a bounded number of recreations: a hung Explorer
            // must not leave a retry loop running for the life of the process.
            if ATTACH_FAILS.fetch_add(1, Ordering::SeqCst) >= 15 {
                eprintln!("E_BAND: giving up on the taskbar after 15 attach failures");
                return;
            }
            schedule_recreate(app, index, generation, 700);
        }
        HostEvent::LayoutError(error) => {
            eprintln!("E_BAND: layout error: {error}");
            trace(&format!("layout-error: idx={index} gen={generation}: {error}"));
        }
        other => {
            trace(&format!("event: idx={index} gen={generation} {other:?}"));
        }
    }
}

/// Recreate a band on a later turn, inside the window gate.
///
/// Two turns on purpose: destroy and create never share one turn (the rule the
/// WebView windows needed). The old host is closed and its window destroyed in
/// this job; a second job, 220 ms later, creates the replacement.
fn schedule_recreate(app: &AppHandle, index: i32, generation: u64, delay_ms: u64) {
    crate::uiop::defer_named(app, "band-recreate", delay_ms, move |app| {
        if with_state(generation).is_none() {
            return;
        }
        trace(&format!("recreate: idx={index} gen={generation}"));
        teardown_generation(index, generation);
        crate::uiop::defer_named(app, "band-create", 220, move |app| {
            if has_band(index) {
                return;
            }
            match create_locked(app, index) {
                Ok(()) => ATTACH_FAILS.store(0, Ordering::SeqCst),
                Err(error) => {
                    eprintln!("E_BAND: recreate failed: {error}");
                    crate::boot::mark("band-recreate-failed");
                    // Hand the retry to the one attach loop the app already has
                    // (bounded attempts, Explorer-hung guard) instead of growing
                    // a second one here.
                    crate::respawn_bands(app);
                }
            }
        });
    });
}

fn teardown_generation(index: i32, generation: u64) {
    let hwnd = HOSTS.with_borrow_mut(|hosts| {
        let position = hosts
            .iter()
            .position(|slot| slot.index == index && slot.generation == generation);
        let slot = position.map(|position| hosts.remove(position));
        slot.map(|slot| slot.hwnd)
    });
    // Dropping the host detaches the window from the taskbar and restores its
    // original parent/style. Then the window itself goes.
    if let Some(hwnd) = hwnd {
        release_dib(hwnd);
        unsafe {
            if IsWindow(hwnd as HWND) != 0 {
                DestroyWindow(hwnd as HWND);
            }
        }
    }
    if let Ok(mut records) = STATE.lock() {
        records.retain(|record| record.generation != generation);
    }
}

/// Tear down every band (the window-gate body used by taskbar::teardown_locked).
pub(crate) fn teardown_locked(_app: &AppHandle) {
    crate::boot::mark("band-teardown");
    let slots = HOSTS.with_borrow_mut(|hosts| hosts.drain(..).collect::<Vec<_>>());
    drop(slots);
    let records: Vec<BandState> = STATE
        .lock()
        .map(|mut records| records.drain(..).collect())
        .unwrap_or_default();
    for record in records {
        release_dib(record.hwnd);
        unsafe {
            if IsWindow(record.hwnd as HWND) != 0 {
                DestroyWindow(record.hwnd as HWND);
            }
        }
    }
    // The cache survives a rebuild on purpose: a side switch or a DPI change
    // often keeps the same pixel size, and the new window shows the old frame
    // before the renderer runs again.
}

/// Close every band whose taskbar index is above the preference (dual screen off).
pub(crate) fn trim_above(max_index: i32) {
    let extra: Vec<(i32, u64)> = STATE
        .lock()
        .map(|records| {
            records
                .iter()
                .filter(|record| record.index > max_index)
                .map(|record| (record.index, record.generation))
                .collect()
        })
        .unwrap_or_default();
    for (index, generation) in extra {
        teardown_generation(index, generation);
    }
}

/// Queue one paint pass. Called wherever the app emits vov://state, and after a
/// theme/skin/form/align/side/lang/reduce-motion change. Coalesced: the pass
/// re-reads the store, so it always paints the newest snapshot.
pub fn refresh(app: &AppHandle) {
    if !present() {
        return;
    }
    if REFRESH_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let posted = app.run_on_main_thread(move || {
        REFRESH_QUEUED.store(false, Ordering::SeqCst);
        paint_all(&handle, false);
    });
    if posted.is_err() {
        REFRESH_QUEUED.store(false, Ordering::SeqCst);
    }
}

/// The Windows mode changed: the band's ink follows the taskbar.
pub fn on_theme_changed(app: &AppHandle) {
    refresh(app);
}

/// Paint one band now. force re-uploads the frame that is already known (after
/// a reparent or a move) instead of trusting it to still be on screen.
fn paint_index(app: &AppHandle, index: i32, force: bool) {
    let Some(record) = STATE
        .lock()
        .ok()
        .and_then(|records| records.iter().find(|record| record.index == index).cloned())
    else {
        return;
    };
    let Some(snapshot) = snapshot_of(app) else {
        return;
    };
    paint_record(&snapshot, &record, force);
}

fn paint_all(app: &AppHandle, force: bool) {
    let records: Vec<BandState> = STATE
        .lock()
        .map(|records| records.clone())
        .unwrap_or_default();
    if records.is_empty() {
        return;
    }
    let Some(snapshot) = snapshot_of(app) else {
        return;
    };
    for record in records {
        paint_record(&snapshot, &record, force);
    }
}

fn paint_record(snapshot: &Snapshot, record: &BandState, force: bool) {
    let width_dip = if record.width_dip.is_finite() && record.width_dip > 0.0 {
        record.width_dip
    } else {
        desired_width_dip(&side())
    };
    let height_dip = if record.height_dip.is_finite() && record.height_dip > 0.0 {
        record.height_dip
    } else {
        HEIGHT_DIP
    };
    let model = build_model(snapshot, width_dip, height_dip, record.scale);
    let sig = signature(&model);
    let width = (model.width_dip * model.scale).round().max(1.0) as u32;
    let height = (model.height_dip * model.scale).round().max(1.0) as u32;
    let hwnd = record.hwnd as HWND;
    if debug_on() {
        trace(&format!(
            "model: idx={} sig={sig:016x} dip={:.2}x{:.2} px={width}x{height} scale={:.3} devices={} attached={} painted={} force={force}",
            record.index,
            model.width_dip,
            model.height_dip,
            model.scale,
            model.devices.len(),
            record.attached,
            record.painted
        ));
    }

    let cached = if cache_enabled() {
        CACHE.lock().ok().and_then(|cache| {
            cache.as_ref().and_then(|cached| {
                if cached.sig == sig && cached.width == width && cached.height == height {
                    Some((cached.pixels.clone(), cached.hits.clone()))
                } else {
                    None
                }
            })
        })
    } else {
        None
    };

    if let Some((pixels, hits)) = cached {
        if !record.painted || force {
            let started = Instant::now();
            match upload(hwnd, &pixels, width, height, record.painted) {
                Ok(()) => {
                    let upload_ms = started.elapsed().as_millis();
                    let was_painted = record.painted;
                    note_painted(record.generation, &model, &hits);
                    if !was_painted {
                        crate::boot::mark("band-cache-hit");
                        trace(&format!(
                            "cache-hit: idx={} sig={sig:016x} px={width}x{height} upload={upload_ms}ms",
                            record.index
                        ));
                    }
                    first_frame(record, true, 0, upload_ms);
                }
                Err(error) => {
                    eprintln!("{error} (cached frame)");
                    trace(&format!("upload-failed: idx={} {error}", record.index));
                }
            }
        }
        return;
    }

    let render_started = Instant::now();
    let frame = vov_band::render(&model);
    let render_ms = render_started.elapsed().as_millis();
    let upload_started = Instant::now();
    match upload(hwnd, &frame.pixels, frame.width, frame.height, record.painted) {
        Ok(()) => {
            let upload_ms = upload_started.elapsed().as_millis();
            if cache_enabled() {
                if let Ok(mut cache) = CACHE.lock() {
                    *cache = Some(CachedFrame {
                        sig,
                        width: frame.width,
                        height: frame.height,
                        pixels: frame.pixels.clone(),
                        hits: frame.hits.clone(),
                    });
                }
            }
            note_painted(record.generation, &model, &frame.hits);
            if debug_on() {
                trace(&format!(
                    "render: idx={} sig={sig:016x} {}x{} render={render_ms}ms upload={upload_ms}ms hits={} empty={}",
                    record.index,
                    frame.width,
                    frame.height,
                    frame.hits.len(),
                    frame.empty
                ));
            }
            first_frame(record, false, render_ms, upload_ms);
        }
        Err(error) => {
            eprintln!("{error}");
            trace(&format!("upload-failed: idx={} {error}", record.index));
        }
    }
}

fn note_painted(generation: u64, model: &BandModel, hits: &[BandHit]) {
    let meta: Vec<(String, String, String)> = model
        .devices
        .iter()
        .map(|device| {
            (
                device.id.clone(),
                device.tip.clone(),
                device.state.key().to_string(),
            )
        })
        .collect();
    update_state(generation, |record| {
        record.hits = hits.to_vec();
        record.meta = meta;
        record.painted = true;
    });
}

/// The process's first frame that is actually inside the taskbar.
fn first_frame(record: &BandState, from_cache: bool, render_ms: u128, upload_ms: u128) {
    if record.first_frame_done || !record.attached {
        return;
    }
    crate::note_band_painted();
    crate::boot::mark("band-first-frame");
    update_state(record.generation, |record| record.first_frame_done = true);
    trace(&format!(
        "first-frame: idx={} cache={from_cache} created_at={}ms attach_at={}ms render={render_ms}ms upload={upload_ms}ms",
        record.index, record.created_ms, record.attach_ms
    ));
}

