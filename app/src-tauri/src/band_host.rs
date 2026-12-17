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

use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW,
    MonitorFromWindow, ReleaseDC, ScreenToClient, SelectObject, ValidateRect, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
use windows_sys::Win32::UI::Input::Ime::{ImmAssociateContext, ImmGetContext, ImmReleaseContext};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, FindWindowW, GetClientRect,
    GetAncestor, GetCursorPos, GetTopWindow, GetWindow, GetWindowRect, IsWindow, IsWindowVisible,
    RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WindowFromPoint,
    UpdateLayeredWindow,
    GA_ROOT, GWLP_HWNDPARENT, HTTRANSPARENT, HWND_TOP, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW,
    SW_SHOWNOACTIVATE,
    ULW_ALPHA, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

use vov_band::{
    band_primary_indices, signature, Align, BandHit, BandModel, BandPartRow, Form, RingStyle, Side,
    Skin, State, Theme,
};
use vov_core::Snapshot;

/// Client height the band asks the host for, in DIPs.
///
/// This is the taskbar's **content strip**, not the taskbar: a Windows 11
/// taskbar is 48 DIP thick and reserves 8 DIP of breathing room above and
/// below, so every native taskbar button is 32 DIP tall. The band used to ask
/// for 54 DIP, which the host clamped to 48 *pixels* and anchored at the
/// taskbar's top edge (the plates sat 12px too high at 150%). Asking for the
/// strip itself and centring the window in the taskbar is the fix; the contract
/// is written down in docs/taskbar-band-contract.md.
pub(crate) const HEIGHT_DIP: f64 = 32.0;
/// The right-hand strip is sized for four plates (device cap 4).
pub(crate) const WIDTH_RIGHT_DIP: f64 = 480.0;
pub(crate) const WIDTH_LEFT_DIP: f64 = 543.0;
/// Distance between the taskbar's own edges and its content strip, in DIPs.
pub(crate) const TASKBAR_INSET_DIP: f64 = 8.0;
/// Optical gap between the right-side rail and the "show hidden icons" button,
/// in physical pixels. The owner asked for 2px after seeing a hard collision.
pub(crate) const RIGHT_GAP_PX: i32 = 2;
/// Narrowest free strip that still fits one chip (74 DIP slot + 12 DIP row
/// padding). Below this the band hides and leaves the space to the app buttons.
pub(crate) const MIN_STRIP_DIP: f64 = 88.0;
/// The taskbar's own rectangle and the last moment it moved. A mode change
/// animates the bar in or out; painting a strip onto a bar that is still
/// sliding is the flash the owner sees even when the fullscreen verdict is
/// already correct.
static BAR_LAST: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

/// Is the band's own patch of screen covered by something that is not the bar?
///
/// This is the safety net for the case the owner photographed: a fullscreen
/// video or game keeps our overlay above it (the band is an owned window of the
/// topmost taskbar, so it floats above every normal window). When the geometry
/// probe cannot produce a box, the 600 ms grace below would keep the last frame
/// up - which is exactly a strip drawn on top of the video. Ask the hit test
/// directly instead of trusting the frame.
fn band_rect_is_covered(rect: &RECT) -> bool {
    unsafe {
        let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let shell = FindWindowW(class.as_ptr(), std::ptr::null());
        let probe = POINT {
            x: (rect.left + rect.right) / 2,
            y: (rect.top + rect.bottom) / 2,
        };
        let hit = WindowFromPoint(probe);
        if hit.is_null() {
            return false;
        }
        let root = GetAncestor(hit, GA_ROOT);
        !root.is_null() && root != shell
    }
}

/// Is something else actually sitting on top of the bar?
///
/// Every other signal asks a proxy question: is the foreground window
/// fullscreen, does the shell think an app is fullscreen, is that window big
/// enough. Exclusive-fullscreen games break all of them - measured on the
/// owner's machine, the game replaced its window when it switched to exclusive
/// fullscreen, so the foreground handle no longer matched the window covering
/// the screen and the shell dropped back to "nothing special": both signals
/// said "not fullscreen" and the strip was painted over the game.
///
/// This asks the question the user cares about with one hit test: what is the
/// topmost window where the strip lives? If it is not the taskbar (or one of its
/// children), the bar is covered and the strip must not be drawn.
fn bar_is_covered(tb: &RECT, strip_left: i32, strip_right: i32) -> bool {
    unsafe {
        let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let shell = FindWindowW(class.as_ptr(), std::ptr::null());
        // Probe the middle of the strip's own patch of bar. The tray corner is
        // the wrong place to ask: Explorer's flyouts (overflow chevron, clock,
        // Start) are separate top-level XAML islands that come and go there, and
        // probing them reported "covered" for thirteen seconds straight while
        // the owner was only alt-tabbing between a video and a chat window.
        let probe = POINT {
            x: (strip_left + strip_right) / 2,
            y: (tb.top + tb.bottom) / 2,
        };
        let hit = WindowFromPoint(probe);
        if hit.is_null() {
            return false;
        }
        let root = GetAncestor(hit, GA_ROOT);
        if root.is_null() {
            return false;
        }
        root != shell
    }
}

static BAR_CHANGED_AT: AtomicU64 = AtomicU64::new(0);

/// True when the taskbar rectangle has not moved for `ms`.
fn bar_settled(ms: u64) -> bool {
    let changed = BAR_CHANGED_AT.load(Ordering::Relaxed);
    // Never blame the bar before it has been observed moving once: the first
    // frame after launch must not be a hold, or the strip blinks on startup.
    changed == 0 || crate::taskbar::now_ms() - (changed as i64) >= ms as i64
}

/// Remember the bar's rectangle, noting when it changed.
fn note_bar_rect(tb: &RECT) {
    let now_rect = (tb.left, tb.top, tb.right, tb.bottom);
    let mut last = match BAR_LAST.lock() {
        Ok(last) => last,
        Err(_) => return,
    };
    if *last != Some(now_rect) {
        *last = Some(now_rect);
        BAR_CHANGED_AT.store(crate::taskbar::now_ms() as u64, Ordering::Relaxed);
    }
}

/// How long the strip stays down after a fullscreen cover goes away, so a game's
/// own mode-change flash cannot make it blink. Hiding is immediate; coming back
/// is the only side that waits.
const FULLSCREEN_SETTLE_MS: u64 = 150;
/// A cover must last this long before the strip is un-drawn.
const COVER_DEBOUNCE_MS: i64 = 200;
/// How long the bar must hold still before the strip is painted onto it.
const BAR_SETTLE_MS: u64 = 250;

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

thread_local! {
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
    /// The taskbar had no room for the band (too many app buttons, a flyout
    /// layout pass, an auto-hidden bar). While true the chips are not painted
    /// and the hit rectangles are empty, so the hover label cannot fire over an
    /// app button the band no longer owns.
    hidden_for_space: bool,
    /// First moment the geometry could not be read. A transient miss must not
    /// blink the strip; only a sustained one hides it.
    miss_since: Option<i64>,
    /// When the bar started being covered. A cover that lasts only a frame or
    /// two (Explorer's Alt-Tab switcher, the overflow flyout, the clock) must not
    /// un-draw the strip: it is behind the cover anyway, and hiding it there is
    /// exactly the flicker the owner keeps seeing when switching windows.
    covered_since: Option<i64>,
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
#[derive(Clone)]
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

/// The same fingerprint, kept on disk across launches. A cold start with an
/// unchanged row (same skin, same devices, same readings) then skips glyph
/// shaping and rasterising: it reads a few tens of kilobytes and uploads them.
/// A different fingerprint, a different build or any doubt about the file is a
/// plain cache miss and the normal renderer runs.
const FRAME_CACHE_MAGIC: &[u8; 7] = b"VOVBAND";
const FRAME_CACHE_FORMAT: u32 = 1;
static DISK_FRAME: Mutex<Option<Option<CachedFrame>>> = Mutex::new(None);
static LAST_PERSISTED: AtomicU64 = AtomicU64::new(0);

fn frame_cache_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)?;
    Some(base.join("VOV").join("band-frame.cache"))
}

fn frame_digest(sig: u64, width: u32, height: u32) -> u64 {
    sig ^ ((width as u64).rotate_left(32)) ^ (height as u64).rotate_left(17)
}

fn encode_frame(sig: u64, width: u32, height: u32, pixels: &[u8], hits: &[BandHit]) -> Vec<u8> {
    let version = env!("VOV_RELEASE_VERSION").as_bytes();
    let mut out = Vec::with_capacity(64 + pixels.len());
    out.extend_from_slice(FRAME_CACHE_MAGIC);
    out.extend_from_slice(&FRAME_CACHE_FORMAT.to_le_bytes());
    out.extend_from_slice(&(version.len() as u16).to_le_bytes());
    out.extend_from_slice(version);
    out.extend_from_slice(&sig.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&(hits.len() as u32).to_le_bytes());
    for hit in hits {
        let id = hit.id.as_bytes();
        out.extend_from_slice(&(id.len() as u16).to_le_bytes());
        out.extend_from_slice(id);
        for value in [hit.x, hit.y, hit.w, hit.h] {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    out.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    out.extend_from_slice(pixels);
    out
}

fn decode_frame(bytes: &[u8]) -> Option<CachedFrame> {
    fn take<'a>(bytes: &'a [u8], at: &mut usize, n: usize) -> Option<&'a [u8]> {
        let end = at.checked_add(n)?;
        if end > bytes.len() {
            return None;
        }
        let slice = &bytes[*at..end];
        *at = end;
        Some(slice)
    }
    fn u16_at(bytes: &[u8], at: &mut usize) -> Option<u16> {
        Some(u16::from_le_bytes(take(bytes, at, 2)?.try_into().ok()?))
    }
    fn u32_at(bytes: &[u8], at: &mut usize) -> Option<u32> {
        Some(u32::from_le_bytes(take(bytes, at, 4)?.try_into().ok()?))
    }
    fn u64_at(bytes: &[u8], at: &mut usize) -> Option<u64> {
        Some(u64::from_le_bytes(take(bytes, at, 8)?.try_into().ok()?))
    }
    fn f64_at(bytes: &[u8], at: &mut usize) -> Option<f64> {
        Some(f64::from_le_bytes(take(bytes, at, 8)?.try_into().ok()?))
    }
    let mut at = 0usize;
    if take(bytes, &mut at, 7)? != FRAME_CACHE_MAGIC {
        return None;
    }
    if u32_at(bytes, &mut at)? != FRAME_CACHE_FORMAT {
        return None;
    }
    let version_len = u16_at(bytes, &mut at)? as usize;
    let version = take(bytes, &mut at, version_len)?;
    if version != env!("VOV_RELEASE_VERSION").as_bytes() {
        return None;
    }
    let sig = u64_at(bytes, &mut at)?;
    let width = u32_at(bytes, &mut at)?;
    let height = u32_at(bytes, &mut at)?;
    if width == 0 || height == 0 || width > 4096 || height > 1024 {
        return None;
    }
    let hit_count = u32_at(bytes, &mut at)?;
    if hit_count > 64 {
        return None;
    }
    let mut hits = Vec::with_capacity(hit_count as usize);
    for _ in 0..hit_count {
        let id_len = u16_at(bytes, &mut at)? as usize;
        if id_len > 256 {
            return None;
        }
        let id = String::from_utf8(take(bytes, &mut at, id_len)?.to_vec()).ok()?;
        hits.push(BandHit {
            id,
            x: f64_at(bytes, &mut at)?,
            y: f64_at(bytes, &mut at)?,
            w: f64_at(bytes, &mut at)?,
            h: f64_at(bytes, &mut at)?,
        });
    }
    let pixels_len = u32_at(bytes, &mut at)? as usize;
    let expected = width as usize * height as usize * 4;
    if pixels_len != expected {
        return None;
    }
    let pixels = take(bytes, &mut at, pixels_len)?.to_vec();
    if at != bytes.len() {
        return None;
    }
    Some(CachedFrame {
        sig,
        width,
        height,
        pixels,
        hits,
    })
}

/// Read the one saved frame once per process. A miss is remembered too, so a
/// cold process does not re-read the file on every paint.
fn disk_cache_lookup(sig: u64, width: u32, height: u32) -> Option<CachedFrame> {
    let mut slot = DISK_FRAME.lock().ok()?;
    if slot.is_none() {
        let loaded = frame_cache_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| decode_frame(&bytes));
        *slot = Some(loaded);
    }
    slot.as_ref()
        .and_then(|frame| frame.as_ref())
        .filter(|frame| frame.sig == sig && frame.width == width && frame.height == height)
        .cloned()
}

/// Save the frame after a real render, off the paint path. Skipped when the
/// same fingerprint was already written this run.
fn persist_frame(sig: u64, width: u32, height: u32, pixels: &[u8], hits: &[BandHit]) {
    let digest = frame_digest(sig, width, height);
    if LAST_PERSISTED.swap(digest, Ordering::AcqRel) == digest {
        return;
    }
    let Some(path) = frame_cache_path() else { return };
    let bytes = encode_frame(sig, width, height, pixels, hits);
    std::thread::spawn(move || {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &bytes).is_ok() {
            if std::fs::rename(&tmp, &path).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    });
}

fn taskbar_window() -> HWND {
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) }
}

/// Secondary taskbar windows (one per monitor that Windows draws a taskbar on),
/// sorted left-to-right so index 1..N is stable across calls.
fn secondary_taskbar_windows() -> Vec<HWND> {
    let class: Vec<u16> = "Shell_SecondaryTrayWnd\0".encode_utf16().collect();
    let mut list: Vec<(i32, HWND)> = Vec::new();
    let mut after: HWND = std::ptr::null_mut();
    loop {
        let hwnd = unsafe {
            FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), std::ptr::null())
        };
        if hwnd.is_null() {
            break;
        }
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
        list.push((rect.left, hwnd));
        after = hwnd;
    }
    list.sort_by_key(|(left, _)| *left);
    list.into_iter().map(|(_, hwnd)| hwnd).collect()
}

/// The real Explorer taskbar HWND for one band index: 0 is the primary taskbar,
/// N is the Nth secondary taskbar.
fn taskbar_window_for(index: i32) -> HWND {
    if index <= 0 {
        return taskbar_window();
    }
    secondary_taskbar_windows()
        .get(index as usize - 1)
        .copied()
        .unwrap_or(std::ptr::null_mut())
}

/// The taskbar HWND for the UIA sampler (0 when Explorer is not up).
pub(crate) fn taskbar_hwnd() -> isize {
    taskbar_window() as isize
}

fn child_class_rect(parent: HWND, class: &str) -> Option<RECT> {
    let wide: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { FindWindowExW(parent, std::ptr::null_mut(), wide.as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    Some(rect)
}

/// The band's box, in the taskbar's client coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BandBox {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    /// Screen-space region edges, kept for the evidence line.
    region_left: i32,
    region_right: i32,
    apps_left: i32,
    apps_right: i32,
    /// Left edge of the button right of the app group (Widgets on a
    /// left-aligned bar), when UIA saw one.
    apps_neighbor: Option<i32>,
    tray_left: i32,
    taskbar_top: i32,
    taskbar_h: i32,
    /// "taskbar" or "dock": which bar this box is anchored to.
    anchor: &'static str,
}

/// What one placement round decided.
///
/// The band has three ways of having no box, and they are not the same fact: an
/// auto-hidden taskbar is gone, a fullscreen app is still there but must not be
/// interrupted, and the app buttons won the free strip. Only the third one used
/// to exist, so a fullscreen window kept a bright strip painted over it. The
/// caller names the reason in the trace instead of logging "no free strip" for
/// all three.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Placement {
    Place(BandBox),
    /// A fullscreen window (or a fullscreen shell state) owns the screen.
    Fullscreen,
    /// The screen was covered a moment ago; wait for it to settle before
    /// drawing again, so a mode change cannot flash the strip.
    Settling,
    /// The taskbar is there but the strip is narrower than one chip.
    NoFreeStrip,
    /// No taskbar: Explorer is down, or the bar is auto-hidden.
    NoTaskbar,
}

/// The contract's horizontal rule, in device pixels, without touching Win32 so
/// it can be tested at 100% and 150%:
///
/// * side "left": from the taskbar's left content edge (8 DIP inset) to the
///   app-button group's left edge. The chips are flush with the group.
/// * side "right": from the app buttons (8 DIP inset) to TrayNotifyWnd's left
///   edge minus the optical gap. The owner asked for 2 physical px between the
///   rail and the "show hidden icons" button, not a hard collision. When
///   another taskbar button (Widgets on a left-aligned bar) sits between the app
///   group and the tray, that button is the boundary instead.
/// * A free strip narrower than one chip (88 DIP) is not painted at all: the
///   app buttons won the space, and an overlay must not sit on them. Between one
///   chip and four, fit_count paints fewer chips instead of clipping them.
fn contract_edges(
    side: &str,
    scale: f64,
    tb_left: i32,
    apps: &crate::apps_edge::AppsSpan,
    tray_left: i32,
    right_gap_px: i32,
) -> Option<(i32, i32)> {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let inset = (TASKBAR_INSET_DIP * scale).round() as i32;
    let gap = right_gap_px.max(0);
    let (left, right) = if side == "right" {
        let mut right = tray_left - gap;
        if let Some(neighbor) = apps.neighbor {
            // Nothing but the app group may sit left of this edge, so a strip
            // that ran all the way to the tray would draw over it: Widgets on a
            // left-aligned taskbar lives exactly there.
            if neighbor > apps.right && neighbor < right {
                right = neighbor - gap;
            }
        }
        (apps.right + inset, right)
    } else {
        (tb_left + inset, apps.left)
    };
    if right - left < (MIN_STRIP_DIP * scale) as i32 {
        return None;
    }
    Some((left, right))
}

/// The contract's one geometry rule, in device pixels.
///
/// * height: the taskbar's content strip, centred vertically.
/// * horizontal: see contract_edges; the chip edge is flush with the Windows
///   control it faces.
///
/// The hosted library measures its own slot (and leaves a 250 px hole before
/// the tray on this machine), so VOV positions its own window against the real
/// taskbar children instead. Everything here is a pure read of Win32 rects.
fn band_box(index: i32, side: &str, scale: f64, height_px: i32) -> Placement {
    // A fullscreen window leaves the taskbar exactly where it is, so none of the
    // rect checks below can see it. Ask the shell and the foreground window
    // instead (see fullscreen.rs); one 500 ms relayout round is the most a
    // fullscreen app that just started can overlap the strip. This check runs
    // first, before any bar is looked for: a game in front must lose the strip
    // even when the desk also runs a dock.
    if crate::fullscreen::active() {
        return Placement::Fullscreen;
    }
    // No wait-for-settle: the owner compared this against the taskbar's own
    // icons, which appear with the bar instead of a quarter second later. With
    // bar_is_covered the verdict is exact, so a delay here only makes the strip
    // lag behind the bar it rides on.
    match shell_box(index, side, scale, height_px) {
        ShellBar::Place(target) => return Placement::Place(target),
        // The Windows bar is there and simply full. Do not fall through to a
        // dock: the bar the owner is looking at is this one.
        ShellBar::NoFreeStrip => return Placement::NoFreeStrip,
        ShellBar::Settling => return Placement::Settling,
        ShellBar::Covered => return Placement::Fullscreen,
        ShellBar::Missing => {}
    }
    // The Windows bar is gone (auto-hidden, replaced by a dock, or Explorer is
    // rebuilding) and something bar-shaped sits at the bottom of the screen.
    if index == 0 {
    if let Some(bar) = crate::dock::find() {
        let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        if let Some((x, y, w, h)) = crate::dock::strip_box(
            &bar,
            side,
            scale,
            height_dip(height_px, scale),
            (screen_w, screen_h),
        ) {
            return Placement::Place(BandBox {
                x,
                y,
                w,
                h,
                region_left: x,
                region_right: x + w,
                apps_left: bar.left,
                apps_right: bar.right,
                apps_neighbor: None,
                tray_left: bar.right,
                taskbar_top: bar.top,
                taskbar_h: bar.bottom - bar.top,
                anchor: "dock",
            });
        }
    }
    }
    Placement::NoTaskbar
}

fn height_dip(height_px: i32, scale: f64) -> f64 {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    f64::from(height_px.max(1)) / scale
}

/// What the Windows taskbar itself can offer this round.
enum ShellBar {
    Place(BandBox),
    NoFreeStrip,
    /// The bar is there and has room, but it is still animating.
    Settling,
    /// Something else is on top of the bar (a fullscreen game or video).
    Covered,
    Missing,
}

/// The taskbar's box, in the taskbar's client coordinates.
///
/// * height: the taskbar's content strip, centred vertically.
/// * horizontal: see contract_edges; the chip edge is flush with the Windows
///   control it faces.
///
/// Everything here is a pure read of Win32 rects plus the UIA sample for a
/// left-aligned bar's app group.
fn shell_box(index: i32, side: &str, scale: f64, height_px: i32) -> ShellBar {
    let taskbar = taskbar_window_for(index);
    if taskbar.is_null() {
        return ShellBar::Missing;
    }
    let mut tb = RECT {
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
    if unsafe { GetWindowRect(taskbar, &mut tb) } == 0
        || unsafe { GetClientRect(taskbar, &mut client) } == 0
    {
        return ShellBar::Missing;
    }
    let taskbar_h = client.bottom - client.top;
    // An auto-hidden taskbar slides below the screen; the overlay must go with
    // it instead of floating over the desktop - and that is exactly the moment
    // a dock may take the strip's place (see dock.rs).
    let mut monitor_info: MONITORINFO = unsafe { std::mem::zeroed() };
    monitor_info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let monitor = unsafe { MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST) };
    let _ = unsafe { GetMonitorInfoW(monitor, &mut monitor_info) };
    let screen_h = if monitor_info.rcMonitor.bottom > monitor_info.rcMonitor.top {
        monitor_info.rcMonitor.bottom
    } else {
        unsafe { GetSystemMetrics(SM_CYSCREEN) }
    };
    if taskbar_h < 8 || tb.top >= screen_h - 2 || tb.bottom <= 0 || unsafe { IsWindowVisible(taskbar) } == 0 {
        return ShellBar::Missing;
    }
    note_bar_rect(&tb);
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let h = height_px.max(1).min(taskbar_h);

    let start = child_class_rect(taskbar, "Start");
    let rebar = child_class_rect(taskbar, "ReBarWindow32");
    let tray = child_class_rect(taskbar, "TrayNotifyWnd");

    let tray_left = tray.map(|rect| rect.left).unwrap_or(tb.right);
    let rebar_right = rebar
        .map(|rect| rect.right)
        .or_else(|| start.map(|rect| rect.right))
        .unwrap_or(tb.left);
    // The centered Windows taskbar puts Start + the app buttons in one centered
    // block, so the group's right edge is the mirror of Start's left edge:
    // group_right = taskbar_left + taskbar_right - Start.left. That is exact
    // (measured within 1 px on 2/3/4 buttons) and, unlike UIA, cannot wedge when
    // Explorer's accessibility provider stops answering.
    //
    // A left-aligned taskbar has no such symmetry: Start sits at the far left and
    // the group only starts after Search, Task View and Widgets. There the group
    // comes from UI Automation's TaskbarFrame children (apps_edge.rs). When that
    // sample is unknown or stale the strip is not drawn at all - the old ReBar
    // fallback was one to seven buttons short, which is what put chips on top of
    // the last app icon.
    let apps = if crate::taskbar::windows_taskbar_centered() {
        start.map(|rect| {
            let mirrored = tb.left + tb.right - rect.left + 1;
            crate::apps_edge::AppsSpan {
                left: rect.left,
                right: mirrored.min(tray_left).max(rebar_right.min(tray_left)),
                neighbor: None,
            }
        })
    } else {
        crate::apps_edge::cached()
    };
    let Some(apps) = apps else {
        return ShellBar::NoFreeStrip;
    };
    let Some((left, right)) = contract_edges(side, scale, tb.left, &apps, tray_left, RIGHT_GAP_PX) else {
        return ShellBar::NoFreeStrip;
    };
    // Direct question, asked where the strip actually goes: is anything else on
    // top of that patch of bar? This is the signal that catches exclusive
    // fullscreen, a window that is not the foreground one, and a game that
    // rebuilt its window on the mode switch.
    if bar_is_covered(&tb, left, right) {
        return ShellBar::Covered;
    }
    ShellBar::Place(BandBox {
        // Top-level window: both axes are screen coordinates.
        x: left,
        y: tb.top + (taskbar_h - h) / 2,
        w: right - left,
        h,
        region_left: left,
        region_right: right,
        apps_left: apps.left,
        apps_right: apps.right,
        apps_neighbor: apps.neighbor,
        tray_left: tray.map(|rect| rect.left).unwrap_or(tb.right),
        taskbar_top: tb.top,
        taskbar_h,
        anchor: "taskbar",
    })
}

/// Take the band off the screen and forget what it was showing.
///
/// The reason is not just for the log: a fullscreen window, an auto-hidden
/// taskbar and a strip with no room all end here, and a support report that
/// says "no free strip" for a fullscreen video sends the next reader to the
/// wrong place.
fn hide_band(index: i32, generation: u64, record: &BandState, reason: Placement) {
    if record.hidden_for_space {
        return;
    }
    let hwnd = record.hwnd as HWND;
    unsafe { ShowWindow(hwnd, 0) };
    update_state(generation, |record| {
        record.hidden_for_space = true;
        record.hits.clear();
        record.meta.clear();
    });
    if debug_on() {
        let why = match reason {
            Placement::Fullscreen => {
                if crate::fullscreen::active() {
                    "a fullscreen window owns the screen"
                } else {
                    "the screen was fullscreen a moment ago"
                }
            }
            Placement::Settling => "waiting for the screen to settle after fullscreen",
            Placement::NoTaskbar => "the taskbar is not where it should be",
            Placement::NoFreeStrip => "the app buttons left no free strip",
            Placement::Place(_) => "unreachable",
        };
        trace(&format!(
            "hide: idx={index} gen={generation} {why} ({})",
            crate::fullscreen::details_text()
        ));
    }
}

/// Move one band onto the contract box. Returns true when the window size
/// changed, so the caller knows the frame has to be rendered again.
fn place_band(index: i32, generation: u64) -> bool {
    let Some(record) = with_state(generation) else {
        return false;
    };
    let hwnd = record.hwnd as HWND;
    let scale = scale_for_index(index);
    let box_started = std::time::Instant::now();
    let target = match band_box(
        index,
        &record.side,
        scale,
        (record.height_dip * scale).round() as i32,
    ) {
        Placement::Place(target) => target,
        // Explorer is rebuilding the bar, the taskbar is auto-hidden, the
        // display went away, a fullscreen app owns the screen, or the app
        // buttons filled the free strip: an overlay must not float over a bar
        // that is not there, over a video the owner is watching, and it must not
        // leave hit rectangles over app buttons it no longer owns.
        // A fullscreen cover or a bar that is still animating must be honoured
        // at once. A geometry read that failed for one frame must not: the strip
        // is still where it belongs, and hiding it would be the blink.
        reason @ (Placement::NoFreeStrip | Placement::NoTaskbar) => {
            // Geometry could not be read, but the strip may still be floating
            // over a fullscreen video. Ask the hit test on the band's own rect:
            // if anything that is not the taskbar sits there, hide now.
            let mut own = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if unsafe { GetWindowRect(hwnd, &mut own) } != 0
                && own.right > own.left
                && band_rect_is_covered(&own)
            {
                hide_band(index, generation, &record, Placement::Fullscreen);
                return false;
            }
            let now = crate::taskbar::now_ms();
            let since = record.miss_since.unwrap_or(now);
            if record.miss_since.is_none() {
                update_state(generation, |record| record.miss_since = Some(now));
                if debug_on() {
                    trace(&format!(
                        "miss: idx={index} gen={generation} {reason:?} - keeping the frame for 600 ms"
                    ));
                }
                return false;
            }
            if now - since < 600 {
                return false;
            }
            hide_band(index, generation, &record, reason);
            return false;
        }
        // Covered by a fullscreen window or a shell flyout. Hiding is only
        // invisible-if-late: the strip sits behind the cover, so waiting 200 ms
        // costs nothing, while hiding instantly makes every Alt-Tab and every
        // tray flyout blink the strip.
        reason @ (Placement::Fullscreen | Placement::Settling) => {
            let now = crate::taskbar::now_ms();
            let since = record.covered_since.unwrap_or(now);
            if record.covered_since.is_none() {
                update_state(generation, |record| record.covered_since = Some(now));
            }
            if now - since < COVER_DEBOUNCE_MS {
                return false;
            }
            hide_band(index, generation, &record, reason);
            return false;
        }
        reason => {
            hide_band(index, generation, &record, reason);
            return false;
        }
    };
    let box_us = box_started.elapsed().as_micros();
    update_state(generation, |record| {
        record.hidden_for_space = false;
        record.miss_since = None;
        record.covered_since = None;
    });
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut outer) } == 0 {
        return false;
    }
    let current_w = outer.right - outer.left;
    let current_h = outer.bottom - outer.top;
    let visible = unsafe { IsWindowVisible(hwnd) } != 0;
    if visible
        && (outer.left - target.x).abs() <= 1
        && (outer.top - target.y).abs() <= 1
        && (current_w - target.w).abs() <= 1
        && (current_h - target.h).abs() <= 1
    {
        // Opening a taskbar flyout raises Shell_TrayWnd above every third-party
        // topmost overlay. Geometry alone would never notice, which is how the
        // chips stayed hidden in image 1 until the next layout change.
        let keep_started = std::time::Instant::now();
        keep_above_taskbar(hwnd, taskbar_window_for(index));
        if debug_on() {
            trace(&format!(
                "place-timing: idx={index} box={box_us}us keep={}us total={}us",
                keep_started.elapsed().as_micros(),
                box_started.elapsed().as_micros()
            ));
        }
        return false;
    }
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOP,
            target.x,
            target.y,
            target.w,
            target.h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        )
    };
    keep_above_taskbar(hwnd, taskbar_window_for(index));
    update_state(generation, |record| {
        record.scale = scale;
        record.width_dip = f64::from(target.w) / record.scale;
        record.height_dip = f64::from(target.h) / record.scale;
    });
    if debug_on() {
        trace(&format!(
            "place: idx={index} gen={generation} anchor={} region={}..{} apps={}..{} neighbor={:?} tray_left={} taskbar_top={} taskbar_h={} ({},{}) {}x{} dip={:.1}x{:.1}",
            target.anchor,
            target.region_left,
            target.region_right,
            target.apps_left,
            target.apps_right,
            target.apps_neighbor,
            target.tray_left,
            target.taskbar_top,
            target.taskbar_h,
            target.x,
            target.y,
            target.w,
            target.h,
            f64::from(target.w) / record.scale,
            f64::from(target.h) / record.scale
        ));
    }
    true
}

/// The z-order constant GetWindow uses to walk towards the bottom of the
/// desktop: the window below the one passed in.
const GW_HWNDNEXT: u32 = 2;

/// Keep the overlay directly above the taskbar, never above its flyouts.
///
/// Shell_TrayWnd is a topmost window itself. When Explorer opens one of its
/// flyouts (the tray overflow panel, Start, the calendar) it raises the whole
/// taskbar above third-party topmost windows, and a SetWindowPos done at
/// creation time is not enough: nothing put the band back. The old watchdog
/// only re-positioned when the geometry changed, so the chips stayed behind the
/// bar until the tray width happened to move.
///
/// Walking the z-order is cheap. When the taskbar sits above the band, insert
/// the band *below whatever sits directly above the taskbar*: that is exactly
/// "above the bar, below its flyout". The band never fights a menu for the top
/// spot, and a flyout that overlaps the strip still paints over the chips.
fn keep_above_taskbar(hwnd: HWND, tray: HWND) {
    if tray.is_null() || hwnd.is_null() || tray == hwnd {
        return;
    }
    // Walk DOWN from the top of the z-order and stop at whichever of the two
    // comes first. The band normally sits within the first ~20 windows, so this
    // is far cheaper than walking up from the band through every hidden IME and
    // helper window on the desktop (548 on this machine), which was enough to
    // show up in idle CPU when repeated every 500 ms.
    let mut cursor = unsafe { GetTopWindow(std::ptr::null_mut()) };
    let mut steps = 0;
    let mut covered = false;
    while !cursor.is_null() && steps < 10_000 {
        if cursor == hwnd {
            break;
        }
        if cursor == tray {
            covered = true;
            break;
        }
        cursor = unsafe { GetWindow(cursor, GW_HWNDNEXT) };
        steps += 1;
    }
    if !covered {
        return;
    }
    // Inserting after "whatever sits above the taskbar" is not enough: the
    // window above the bar can be a non-topmost IME helper, and a topmost window
    // inserted after it lands at the bottom of the topmost band, still below the
    // taskbar (measured: the band re-shown after the app buttons took the strip
    // stayed invisible). Raise to the top of the topmost band only when this
    // patch of taskbar is actually what a click would hit; a flyout or a
    // fullscreen window over the strip keeps the band below it.
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let point = POINT {
        x: (rect.left + rect.right) / 2,
        y: (rect.top + rect.bottom) / 2,
    };
    let under = unsafe { WindowFromPoint(point) };
    if under.is_null() {
        return;
    }
    // WindowFromPoint skips this click-through window, so `under` is the taskbar
    // (or one of its children) when the strip is clear, and the flyout / game
    // when something is deliberately on top of it.
    // The z-order walk above is proof enough. WindowFromPoint names only the
    // single topmost window at the band centre, which can be Explorer's
    // thumbnail preview, the overflow flyout, a jump list or VOV's own panel;
    // vetoing on it left the band hidden until another click changed the scene.
    let root = unsafe { GetAncestor(under, GA_ROOT) };
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
    if debug_on() {
        trace(&format!(
            "z-order: hwnd={:#x} raised above Shell_TrayWnd (under=#{} root=#{})",
            hwnd as usize, under as usize, root as usize
        ));
    }
}

/// Remove records whose HWND is gone. Owned windows are destroyed with their
/// owner, so an Explorer restart leaves a stale record; the caller schedules a
/// rebuild. Runs on the event loop (the DIBs are thread-local there).
pub(crate) fn reap_dead() -> usize {
    let mut dead: Vec<isize> = Vec::new();
    if let Ok(mut records) = STATE.lock() {
        records.retain(|record| {
            let alive = unsafe { IsWindow(record.hwnd as HWND) } != 0;
            if !alive {
                dead.push(record.hwnd);
            }
            alive
        });
    }
    for hwnd in &dead {
        release_dib(*hwnd);
    }
    dead.len()
}

static WATCHING: AtomicBool = AtomicBool::new(false);
static REVIVING: AtomicBool = AtomicBool::new(false);
static BURSTING: AtomicBool = AtomicBool::new(false);

/// Put every visible band on top right now. Safe from any thread: SetWindowPos
/// is a user32 call, and the band is a non-activating layered window. It never
/// paints or resizes.
pub(crate) fn raise_now() {
    let bands: Vec<isize> = STATE
        .lock()
        .map(|records| {
            records
                .iter()
                .filter(|record| !record.hidden_for_space)
                .map(|record| record.hwnd)
                .collect()
        })
        .unwrap_or_default();
    for hwnd in bands {
        let hwnd = hwnd as HWND;
        if unsafe { IsWindow(hwnd) } == 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
            continue;
        }
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

/// A click anywhere can make Explorer raise Shell_TrayWnd above the band during
/// its own animation. The 500 ms watchdog would show that as a 250–550 ms blink,
/// so a click starts a short 16 ms burst instead: the taskbar can only cover the
/// band between two bursts, normally one frame. Runs on its own thread, never in
/// the low-level hook callback, and stops itself after 800 ms.
pub(crate) fn start_raise_burst() {
    if BURSTING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let until = std::time::Instant::now() + Duration::from_millis(800);
        while std::time::Instant::now() < until {
            raise_now();
            std::thread::sleep(Duration::from_millis(16));
        }
        BURSTING.store(false, Ordering::SeqCst);
    });
}

/// Start the one placement watchdog: every 2 s on its own thread, put every
/// band back on its contract box and re-assert its z-order. A new app button
/// narrows the free strip, Explorer can move the window on any taskbar click,
/// and an owned band is destroyed when Explorer restarts; this is the cheap net
/// under all of them. It exits with the process.
///
/// Fullscreen transitions do not depend on this timer: the WinEvent watcher
/// hides and restores the band in one frame. The old 500 ms tick posted an
/// event-loop job twice a second even when the taskbar had not moved, which made
/// it the largest idle cost in the whole process.
pub(crate) fn start_watch(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("vov-band-watch".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_millis(2000));
            // Runs on this thread, not on Tauri's event loop: the geometry
            // check is pure Win32 + state, and posting it to the UI thread woke
            // the loop up twice a second for no gain. Only an actual geometry
            // change posts a repaint back to the loop.
            relayout(&app);
        });
    if let Err(error) = spawned {
        eprintln!("E_BAND: placement watchdog failed to start: {error}");
    }
}

/// Hide every band this instant, without deciding anything.
///
/// The strip is an owned window of the topmost taskbar, so it floats above
/// every normal window - including a borderless fullscreen video or game. Any
/// frame where our verdict is still "show" therefore paints chips on top of the
/// owner's video (photographed twice). The fix is to stop guessing: whenever the
/// scene may have changed, hide first and decide afterwards. One frame of
/// absence is invisible; one frame of chips on a video is not.
pub(crate) fn hide_all_now() {
    let bands: Vec<(i32, u64)> = STATE
        .lock()
        .map(|records| records.iter().map(|r| (r.index, r.generation)).collect())
        .unwrap_or_default();
    for (index, generation) in bands {
        let Some(record) = with_state(generation) else {
            continue;
        };
        if record.hidden_for_space {
            continue;
        }
        let hwnd = record.hwnd as HWND;
        unsafe { ShowWindow(hwnd, 0) };
        update_state(generation, |record| {
            record.hidden_for_space = true;
            record.hits.clear();
            record.meta.clear();
        });
        if debug_on() {
            trace(&format!("hide-now: idx={index} gen={generation} scene changed"));
        }
    }
}

/// Is any band currently off screen because the scene took its place?
///
/// The event watcher uses this to retry quickly while the strip is down: the
/// watchdog only re-places the band every six seconds, which is far too long to
/// wait after a fullscreen video closes. A strip that was hidden has to be able
/// to come back in a couple of frames, not "eventually".
pub(crate) fn any_hidden() -> bool {
    STATE
        .lock()
        .map(|records| records.iter().any(|record| record.hidden_for_space))
        .unwrap_or(false)
}

/// Re-assert the box on every band. Cheap (a handful of rect reads) and safe to
/// call from a short timer: it only calls SetWindowPos when something moved.
pub(crate) fn relayout(app: &AppHandle) {
    // An owned band dies with Shell_TrayWnd. Drop the stale record and rebuild
    // through the window gate; the reviving flag keeps a failing Explorer from
    // queueing one job per tick.
    let reaped = reap_dead();
    let target = app
        .state::<crate::AppState>()
        .store
        .lock()
        .map(|store| store.prefs().display_target.clone())
        .unwrap_or_else(|_| "primary".to_string());
    if (reaped > 0 || crate::taskbar::bands_mismatch(app, &target))
        && !REVIVING.swap(true, Ordering::SeqCst)
    {
        let _ = crate::uiop::defer_named(app, "band-revive", 200, |app| {
            let target = app
                .state::<crate::AppState>()
                .store
                .lock()
                .map(|store| store.prefs().display_target.clone())
                .unwrap_or_else(|_| "primary".to_string());
            let _ = crate::taskbar::setup_locked(app, &target);
            REVIVING.store(false, Ordering::SeqCst);
        });
    }
    let bands: Vec<(i32, u64)> = STATE
        .lock()
        .map(|records| {
            records
                .iter()
                .map(|record| (record.index, record.generation))
                .collect()
        })
        .unwrap_or_default();
    let mut repaint: Vec<i32> = Vec::new();
    for (index, generation) in bands {
        if place_band(index, generation) {
            // A band that was hidden for space has to upload again the moment it
            // is shown: the layered surface may have been resized or the frame
            // may belong to an older geometry.
            repaint.push(index);
        }
    }
    if !repaint.is_empty() {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            for index in repaint {
                paint_index(&handle, index, true);
            }
        });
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

/// Band indexes that currently have a host record.
pub(crate) fn indices() -> Vec<i32> {
    STATE
        .lock()
        .map(|records| records.iter().map(|record| record.index).collect())
        .unwrap_or_default()
}

/// Close every band whose taskbar index is not in `wanted`.
pub(crate) fn retain_indices(wanted: &[i32]) {
    let extra: Vec<(i32, u64)> = STATE
        .lock()
        .map(|records| {
            records
                .iter()
                .filter(|record| !wanted.contains(&record.index))
                .map(|record| (record.index, record.generation))
                .collect()
        })
        .unwrap_or_default();
    for (index, generation) in extra {
        teardown_generation(index, generation);
    }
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

/// Bumped whenever a band frame reaches the screen (hits may have moved).
static SURFACE_EPOCH: AtomicU64 = AtomicU64::new(0);

pub(crate) fn surface_epoch() -> u64 {
    SURFACE_EPOCH.load(Ordering::Relaxed)
}

/// The pointer in screen pixels. One Win32 call, no allocation.
pub(crate) fn cursor_pos() -> (i32, i32) {
    let mut point: POINT = unsafe { std::mem::zeroed() };
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return (i32::MIN, i32::MIN);
    }
    (point.x, point.y)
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

/// DPI scale of one taskbar's monitor. Secondary taskbars can run at a
/// different scale than the primary display; using the primary scale there
/// would mis-size and mis-position the strip.
fn scale_for_index(index: i32) -> f64 {
    let taskbar = taskbar_window_for(index);
    let dpi = if taskbar.is_null() { 0 } else { unsafe { GetDpiForWindow(taskbar) } };
    if dpi > 0 {
        let scale = dpi as f64 / 96.0;
        if scale.is_finite() && scale > 0.0 {
            return scale;
        }
    }
    current_scale()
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
            SURFACE_EPOCH.fetch_add(1, Ordering::Relaxed);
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
    // One physical device = one taskbar slot: filter hidden / chipShow rows,
    // group multi-part rows by vidpid + kind (same rule as app/ui/rp.js
    // bandScope), then map the primary row of every group below.
    let rows: Vec<BandPartRow> = snapshot
        .devices
        .iter()
        .map(|view| BandPartRow {
            id: view.device.id.clone(),
            vidpid: view.device.vidpid.clone(),
            kind: view.device.device_type.clone(),
            pct: view.device.battery.map(|battery| battery as f64),
            wired: view.state == "wired",
            wired_only: view.device.wired_only,
            hidden: view.device.hidden,
            chip_show: view.device.chip_show,
        })
        .collect();
    let mut devices = Vec::new();
    for index in band_primary_indices(&rows) {
        let view = &snapshot.devices[index];
        let wired = view.state == "wired";
        let Some(battery) = view.device.battery else {
            if !wired {
                continue;
            }
            // A wired-only row has no level. It still earns a chip: the
            // renderer draws ∞ + the plug badge + a full power rail instead.
            devices.push(vov_band::BandDevice {
                id: view.device.id.clone(),
                name: view.name_text.clone(),
                brand: view.device.brand.clone(),
                kind: view.device.device_type.clone(),
                pct: None,
                pct_text: "\u{221e}".to_string(),
                state: State::parse(&view.state),
                tip: tip_text(snapshot, view),
            });
            continue;
        };
        devices.push(vov_band::BandDevice {
            id: view.device.id.clone(),
            name: view.name_text.clone(),
            brand: view.device.brand.clone(),
            kind: view.device.device_type.clone(),
            pct: Some(battery as f64),
            // The digits only, exactly as the panel prints them ("82", "-"). A
            // projected level carries the approximation sign so a glance at the
            // taskbar never mistakes the curve for a measurement.
            pct_text: if view.est {
                format!("\u{2248}{}", view.pct)
            } else {
                view.pct.clone()
            },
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
    // 优先用 Rust 已经算好的完整文案：普通状态它就是状态词，长时间无应答时
    // 它带着「N 分钟前读数」。只取 state_key 的翻译会把后半句丢掉——设置页
    // 和页面侧都踩过同一个坑，这里是第三处。
    let state_word = if view.state_label.is_empty() {
        snapshot
            .i18n
            .get(&view.state_key)
            .cloned()
            .unwrap_or_default()
    } else {
        view.state_label.clone()
    };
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
    if view.state == "wired" {
        // Only "name · wired power" — ∞ is not a percentage and must never be
        // printed with a % sign.
        let parts = vec![view.name_text.clone(), state_word];
        return parts
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{00b7} ");
    }
    let unit = if view.pct == em_dash { "" } else { "%" };
    let level = if view.est {
        format!("\u{2248}{}{}", view.pct, unit)
    } else {
        format!("{}{}", view.pct, unit)
    };
    let mut parts = vec![view.name_text.clone(), level, state_word];
    if view.est {
        if let Some(word) = snapshot.i18n.get("trustEstimated") {
            parts.push(word.clone());
        }
    }
    parts.retain(|part| !part.is_empty());
    parts.join(" \u{00b7} ")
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
    let width_dip = desired_width_dip(&side);
    let height_dip = HEIGHT_DIP;
    let scale = scale_for_index(index);
    let width_px = (width_dip * scale).round().max(1.0) as i32;
    let height_px = (height_dip * scale).round().max(1.0) as i32;
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    // The taskbar is the owner. An owned window is always above its owner in the
    // z-order, so when Explorer raises Shell_TrayWnd on a Start/tray/app click the
    // band follows instead of being covered for 250–550 ms (the owner-visible
    // flicker). The cost is that Explorer destroys the owned window on restart;
    // reap_dead() notices and setup_locked() rebuilds it.
    let owner = taskbar_window_for(index);
    if owner.is_null() {
        return Err(format!("E_BAND: no taskbar exists for display index {index}"));
    }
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
            owner,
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
    // CreateWindowEx's owner is not always established across processes on
    // current Windows 11 builds (measured: GetWindow(GW_OWNER) came back 0 even
    // though the call passed Shell_TrayWnd). Setting GWLP_HWNDPARENT after
    // creation is the form DynamicRust/Fuyu use and it sticks. It is unsupported
    // to change owner later, so this is done exactly once, at creation.
    if !owner.is_null() {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner as isize) };
    }
    trace(&format!(
        "create-owner: hwnd={:#x} requested={:#x} actual={:#x}",
        hwnd as usize,
        owner as usize,
        unsafe { GetWindow(hwnd, 4) as usize }
    ));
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
        hidden_for_space: false,
        miss_since: None,
        covered_since: None,
        painted: false,
        first_frame_done: false,
        created_ms: boot_ms(),
        attach_ms: 0,
    };
    if let Ok(mut records) = STATE.lock() {
        records.push(record);
    }

    // A top-level, no-activate, click-through overlay owned by the taskbar — not
    // a child of it. Windows 11's taskbar paints its own composition over every
    // child window except the one slot the deskband host reserved; a child window
    // that fills the whole strip is therefore invisible outside that slot
    // (measured: a solid green child at 1359,12 stayed invisible; the same window
    // as a top-level overlay is visible). Ownership keeps the overlay above the
    // taskbar without a 500 ms re-raise flash. The overlay paints ink only, never
    // a plate, and passes every click through to the taskbar.
    update_state(generation, |record| {
        record.attached = true;
        record.attach_ms = boot_ms();
    });
    crate::boot::mark("band-attach");
    crate::note_band_attached();
    // place_band() shows the window itself (SetWindowPos with SWP_SHOWWINDOW) -
    // and it may also have decided to keep it hidden because a fullscreen app
    // owns the screen. The unconditional ShowWindow that used to sit here undid
    // that decision: measured at startup the band ended up visible at
    // (-32000,-32000), which also made IsWindowVisible lie to every sampler.
    place_band(index, generation);
    paint_index(app, index, false);
    keep_above_taskbar(hwnd, owner);
    trace_geometry(hwnd, "shown");
    trace(&format!(
        "create: idx={index} gen={generation} dip={width_dip:.1}x{height_dip:.1} scale={scale:.3}"
    ));
    Ok(())
}

fn teardown_generation(index: i32, generation: u64) {
    let _ = index;
    // The overlay is owned by Shell_TrayWnd: the record is the only place its
    // HWND lives, and Explorer may already have destroyed it.
    let hwnd = STATE.lock().ok().and_then(|records| {
        records
            .iter()
            .find(|record| record.generation == generation)
            .map(|record| record.hwnd)
    });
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
    // No room on the taskbar: the window is hidden and its rectangles are empty.
    // Uploading now would leave hover targets over app buttons the band does not
    // own, and the next placement repaints from the current snapshot anyway.
    if record.hidden_for_space {
        return;
    }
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

    let memory_cached = if cache_enabled() {
        CACHE.lock().ok().and_then(|cache| {
            cache.as_ref().and_then(|cached| {
                if cached.sig == sig && cached.width == width && cached.height == height {
                    Some(cached.clone())
                } else {
                    None
                }
            })
        })
    } else {
        None
    };
    let cached = if let Some(frame) = memory_cached {
        Some((frame.pixels, frame.hits))
    } else if cache_enabled() {
        // First paint of this process: the same frame saved by the last launch
        // is still valid when the fingerprint matches.
        match disk_cache_lookup(sig, width, height) {
            Some(frame) => {
                if let Ok(mut cache) = CACHE.lock() {
                    *cache = Some(frame.clone());
                }
                Some((frame.pixels, frame.hits))
            }
            None => None,
        }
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
                persist_frame(sig, frame.width, frame.height, &frame.pixels, &frame.hits);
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
                // The contract's evidence line: every hit rectangle in DIPs.
                // tests/shoot-band-matrix reads this to prove the chip row is
                // flush on its named edge (left edge for align=left, right edge
                // for align=right) and that the box itself is the region, not
                // the content width.
                let places: Vec<String> = frame
                    .hits
                    .iter()
                    .map(|hit| format!("{}=({:.1},{:.1},{:.1},{:.1})", hit.id, hit.x, hit.y, hit.w, hit.h))
                    .collect();
                trace(&format!(
                    "hits: idx={} box={:.1}x{:.1} [{}]",
                    record.index,
                    model.width_dip,
                    model.height_dip,
                    places.join(" ")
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
#[cfg(test)]
mod tests {
    use super::{contract_edges, RIGHT_GAP_PX};
    use crate::apps_edge::AppsSpan;

    // The real picture at 150% (measured on the owner's machine): Start
    // 1179..1248, the app group 1248..1314, TrayNotifyWnd starts at 2152, and
    // UIA puts the "show hidden icons" button's left border at 2151.
    fn span(left: i32, right: i32, neighbor: Option<i32>) -> AppsSpan {
        AppsSpan {
            left,
            right,
            neighbor,
        }
    }

    fn real_150(side: &str) -> Option<(i32, i32)> {
        contract_edges(side, 1.5, 0, &span(1179, 1314, Some(2151)), 2152, RIGHT_GAP_PX)
    }

    #[test]
    fn the_right_strip_keeps_a_two_pixel_gap_to_the_tray() {
        // 2152 (TrayNotifyWnd) - 2 px optical gap = 2150; the rail ink stops at
        // 2149, two pixels before the button's 2151 border.
        assert_eq!(real_150("right"), Some((1326, 2150)));
    }

    #[test]
    fn the_left_strip_is_flush_with_the_app_group() {
        // 8 DIP outer inset on the screen edge; 0 gap on the group edge.
        assert_eq!(real_150("left"), Some((12, 1179)));
    }

    /// The old rule only trusted Start's left edge when it sat more than 220 DIP
    /// from the screen edge, because on a left-aligned taskbar Start is at the
    /// far left. A left-aligned taskbar has no gap there at all, so that
    /// heuristic threw the real group edge away. UI Automation reports the group
    /// itself now, and the number is used as-is.
    #[test]
    fn a_left_aligned_taskbar_uses_the_measured_group_edge() {
        // Start 12..80, Task View 80..124, two app buttons 124..256. There is no
        // free space left of Start, so the left strip has nothing to paint, and
        // the right strip starts after the group rather than after Start.
        let left = contract_edges("left", 1.5, 0, &span(12, 256, None), 2400, RIGHT_GAP_PX);
        assert!(left.is_none(), "no room left of Start, got {left:?}");
        let right = contract_edges("right", 1.5, 0, &span(12, 256, None), 2400, RIGHT_GAP_PX);
        assert_eq!(right, Some((268, 2398)));
    }

    /// Widgets sits between the app group and the tray on a left-aligned bar.
    /// The strip must stop before it instead of drawing over it.
    #[test]
    fn a_button_right_of_the_group_becomes_the_right_boundary() {
        let edges = contract_edges("right", 1.5, 0, &span(12, 256, Some(2300)), 2400, RIGHT_GAP_PX);
        assert_eq!(edges, Some((268, 2298)));
    }

    #[test]
    fn a_strip_narrower_than_one_chip_is_not_painted() {
        let edges = contract_edges("right", 1.5, 0, &span(1179, 2001, None), 2000, RIGHT_GAP_PX);
        assert!(edges.is_none(), "an 86 px strip must be hidden, got {edges:?}");
    }

    #[test]
    fn a_90_dip_strip_still_fits_one_chip() {
        let edges = contract_edges("right", 1.5, 0, &span(1179, 2001, None), 2148, RIGHT_GAP_PX);
        assert_eq!(edges, Some((2013, 2146)));
    }

    #[test]
    fn a_100_percent_left_strip_keeps_only_the_outer_inset() {
        let edges = contract_edges("left", 1.0, 0, &span(700, 820, None), 1700, RIGHT_GAP_PX);
        assert_eq!(edges, Some((8, 700)));
    }
}
