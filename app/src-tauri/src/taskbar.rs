use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow};
use tauri_plugin_deskband11lib::{
    HostEvent, TaskbarContentHostOptions, TaskbarContentPlacement, TaskbarWindowController,
    taskbar_window_builder,
};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect,
};

/// Every band window label starts with this; `present` and `teardown` rely on it.
const BASE_LABEL: &str = "taskbar-";
const WIDTH_LOGICAL_RIGHT: f64 = 220.0;
const WIDTH_LOGICAL_LEFT: f64 = 543.0;
const HEIGHT_LOGICAL: f64 = 54.0;

#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn height(self) -> i32 {
        self.bottom - self.top
    }
    fn overlaps(self, monitor: &Monitor) -> bool {
        let position = monitor.position();
        let size = monitor.size();
        self.right > position.x
            && self.left < position.x + size.width as i32
            && self.bottom > position.y
            && self.top < position.y + size.height as i32
    }
}

#[derive(Clone, Copy)]
struct Taskbar {
    hwnd: HWND,
    rect: Rect,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarMetrics {
    /// Horizontal space between the taskbar app list and the tray, in CSS px.
    pub available: f64,
    /// Taskbar height in CSS px.
    pub height: f64,
    /// "light" or "dark", read from Windows personalization.
    pub theme: String,
    /// Width of the band window itself: the limit the band actually lays out in.
    pub band_width: f64,
    /// "left" or "right": which side of the taskbar the band sits on.
    pub side: String,
}

#[derive(Clone, serde::Deserialize)]
pub struct TaskbarHit {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy)]
struct HitSurface {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f64,
}

static CLICK_APP: OnceLock<AppHandle> = OnceLock::new();
static HITS: OnceLock<Mutex<HashMap<String, Vec<TaskbarHit>>>> = OnceLock::new();
static SURFACES: OnceLock<Mutex<HashMap<String, HitSurface>>> = OnceLock::new();

fn hits() -> &'static Mutex<HashMap<String, Vec<TaskbarHit>>> {
    HITS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn surfaces() -> &'static Mutex<HashMap<String, HitSurface>> {
    SURFACES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn set_hits(label: &str, next: Vec<TaskbarHit>) {
    if let Ok(mut map) = hits().lock() {
        map.insert(label.to_string(), next);
    }
}

pub fn set_surface(label: &str, x: i32, y: i32, w: i32, h: i32, scale: f64) {
    if let Ok(mut map) = surfaces().lock() {
        map.insert(
            label.to_string(),
            HitSurface {
                x,
                y,
                w,
                h,
                scale: scale.max(0.1),
            },
        );
    }
}

#[repr(C)]
struct MsllHookStruct {
    x: i32,
    y: i32,
    mouse_data: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

const WH_MOUSE_LL: i32 = 14;
const WM_LBUTTONDOWN: usize = 0x0201;
const WM_LBUTTONUP: usize = 0x0202;

/// The widget grip has to swallow both the press and its release, otherwise the
/// desktop or the window below it would see half a gesture.
static GRIP_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn mouse_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let info = unsafe { &*(lparam as *const MsllHookStruct) };
        if wparam == WM_LBUTTONDOWN {
            if crate::widget::handle_global_click(info.x, info.y) {
                GRIP_DOWN.store(true, std::sync::atomic::Ordering::SeqCst);
                return 1;
            }
        } else if wparam == WM_LBUTTONUP {
            if GRIP_DOWN.swap(false, std::sync::atomic::Ordering::SeqCst) {
                crate::widget::grip_released();
                return 1;
            }
            on_global_click(info.x, info.y);
        }
    }
    unsafe { CallNextHookEx(0, code, wparam, lparam) }
}

fn on_global_click(x: i32, y: i32) {
    let Ok(surfaces) = surfaces().lock() else { return };
    let Ok(hits) = hits().lock() else { return };
    for (label, surface) in surfaces.iter() {
        if x < surface.x || x >= surface.x + surface.w || y < surface.y || y >= surface.y + surface.h {
            continue;
        }
        let cx = (x - surface.x) as f64 / surface.scale;
        let cy = (y - surface.y) as f64 / surface.scale;
        if let Some(list) = hits.get(label) {
            if let Some(hit) = list.iter().find(|hit| {
                cx >= hit.x && cx <= hit.x + hit.w && cy >= hit.y && cy <= hit.y + hit.h
            }) {
                let id = hit.id.clone();
                if let Some(app) = CLICK_APP.get() {
                    let app = app.clone();
                    let anchor_x = x;
                    let _ = app.clone().run_on_main_thread(move || {
                        let _ = crate::panel::show_for_at(&app, &id, Some(anchor_x));
                    });
                }
                return;
            }
        }
    }
}

/// Install the one global mouse hook the app uses. Idempotent: the taskbar host
/// and the desktop widget both need it, and the hook must not be installed
/// twice (each install would add a second callback).
pub(crate) fn ensure_click_hook(app: &AppHandle) {
    static HOOKED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if HOOKED.get().is_some() {
        return;
    }
    HOOKED.set(()).ok();
    let _ = CLICK_APP.set(app.clone());
    unsafe {
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), std::ptr::null_mut(), 0);
        if hook == 0 {
            eprintln!("E_TASKBAR: mouse hook install failed");
        }
    }
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowsHookExW(
        id_hook: i32,
        callback: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        module: *mut c_void,
        thread_id: u32,
    ) -> isize;
    fn CallNextHookEx(hook: isize, code: i32, wparam: usize, lparam: isize) -> isize;
}

/// Host one webview window per real taskbar. Deskband11Lib owns the native
/// child-window hosting, alignment and Explorer-restart recreation; VOV only
/// supplies the web content and its slot width.
pub fn setup(app: &AppHandle) -> Result<(), String> {
    let secondary_count = secondary_taskbar_count();
    let mut failures: Vec<String> = Vec::new();
    for index in 0..=secondary_count {
        let base_label = format!("{BASE_LABEL}{index}");
        if app.get_webview_window(&base_label).is_some() {
            continue;
        }
        let side = std::env::var("VOV_TASKBAR_SIDE")
            .ok()
            .or_else(read_side)
            .unwrap_or_else(|| "left".to_string());
        let width = if side == "right" { WIDTH_LOGICAL_RIGHT } else { WIDTH_LOGICAL_LEFT };
        let align = read_align().unwrap_or_else(|| "left".to_string());
        let placement = if side == "right" {
            TaskbarContentPlacement::BeforeNotificationArea
        } else {
            TaskbarContentPlacement::LeftEdge
        };
        let url = match std::env::var("VOV_TASKBAR_FORM").ok().as_deref() {
            Some(form @ ("chip" | "capsule" | "ring" | "dial")) => {
                format!("taskbar.html?form={form}&side={side}&align={align}")
            }
            _ => format!("taskbar.html?side={side}&align={align}"),
        };
        let options = TaskbarContentHostOptions {
            preferred_width: Some(width),
            preferred_height: Some(HEIGHT_LOGICAL),
            preferred_monitor_identity: Some(index),
            placement: Some(placement),
            animate_layout_changes: Some(false),
            // The host re-reads the taskbar layout on this tick. 250 ms kept a
            // transparent child WebView repainting four times a second and cost
            // ~7% of a core while nothing changed; one second is enough for a
            // band whose own geometry only moves when the taskbar does.
            layout_refresh_interval: Some(Duration::from_millis(2000)),
            allow_fixed_slot_resize: Some(true),
            track_taskbar_buttons: Some(true),
            track_notification_area: Some(true),
            ..Default::default()
        };
        let base_label_for_window = base_label.clone();
        let url_for_window = url.clone();
        let controller = TaskbarWindowController::new(app, base_label, move |app, label| {
            let builder = taskbar_window_builder(
                app,
                label,
                WebviewUrl::App(url_for_window.clone().into()),
            )
            .inner_size(width, HEIGHT_LOGICAL)
            .transparent(true)
            .focusable(false);
            builder.build()
        })
        .options(options)
        .on_event(move |window, event| {
            if let (Ok(position), Ok(size), Ok(scale)) = (
                window.outer_position(),
                window.outer_size(),
                window.scale_factor(),
            ) {
                set_surface(
                    window.label(),
                    position.x,
                    position.y,
                    size.width as i32,
                    size.height as i32,
                    scale,
                );
            }
            if let HostEvent::ContentBoundsChanged { width, .. } = event {
                let _ = window.eval(format!(
                    "window.__vovTaskbarWidth={width};window.dispatchEvent(new Event('vov-taskbar-bounds'));"
                ));
            }
        });
        if let Err(error) = controller.start() {
            eprintln!("E_TASKBAR: {base_label_for_window}: {error}");
            // A half-created host window would make the next attempt skip this
            // label, so close it and let the retry build a clean one.
            if let Some(window) = app.get_webview_window(&base_label_for_window) {
                let _ = window.close();
            }
            failures.push(format!("{base_label_for_window}: {error}"));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

pub fn save_align(align: &str) {
    let path = align_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, align);
}

fn read_align() -> Option<String> {
    std::fs::read_to_string(align_path())
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| value == "left" || value == "center" || value == "right")
}

fn align_path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("taskbar-align.txt")
}

/// The side the band is placed on ("left" or "right").
pub fn current_side() -> String {
    read_side().unwrap_or_else(|| "left".to_string())
}

/// The alignment the band currently uses.
pub fn current_align() -> String {
    read_align().unwrap_or_else(|| "left".to_string())
}

/// True while at least one taskbar band window exists.
pub fn present(app: &AppHandle) -> bool {
    app.webview_windows()
        .keys()
        .any(|label| label.starts_with(BASE_LABEL))
}

/// Close every taskbar band window. Explorer drops the host with them; the next
/// attach rebuilds it, which is what the "tray only" preference needs.
pub fn teardown(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(BASE_LABEL) {
            let _ = window.close();
        }
    }
}

pub fn save_side(side: &str) {
    let path = side_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, side);
}

fn read_side() -> Option<String> {
    std::fs::read_to_string(side_path())
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| value == "left" || value == "right")
}

fn side_path() -> std::path::PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("taskbar-side.txt")
}

fn secondary_taskbar_count() -> i32 {
    let class: Vec<u16> = "Shell_SecondaryTrayWnd\0".encode_utf16().collect();
    let mut count = 0;
    let mut after: HWND = std::ptr::null_mut();
    loop {
        let hwnd = unsafe { FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), std::ptr::null()) };
        if hwnd.is_null() {
            break;
        }
        count += 1;
        after = hwnd;
    }
    count
}

/// Metrics used by taskbar.js to choose how many slots fit before +N.
pub fn metrics(window: &WebviewWindow) -> Result<TaskbarMetrics, String> {
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let monitor = window
        .current_monitor()
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "E_TASKBAR: no current monitor".to_string())?;
    let fallback_width = monitor.size().width as f64 / scale - 16.0;
    let (available, height) = match taskbar() {
        Some(taskbar) if taskbar.rect.overlaps(&monitor) => {
            let tray_left = child_rect(taskbar.hwnd, "TrayNotifyWnd")
                .map(|rect| rect.left)
                .unwrap_or(taskbar.rect.right - (220.0 * scale) as i32);
            let apps_right = child_rect(taskbar.hwnd, "MSTaskSwWClass")
                .or_else(|| child_rect(taskbar.hwnd, "ReBarWindow32"))
                .map(|rect| rect.right)
                .unwrap_or(taskbar.rect.left);
            let available = ((tray_left - apps_right) as f64 / scale - 12.0).max(80.0);
            (available, taskbar.rect.height() as f64 / scale)
        }
        _ => (fallback_width.max(80.0), HEIGHT_LOGICAL),
    };
    let side = read_side().unwrap_or_else(|| "left".to_string());
    let band_width = if side == "right" {
        WIDTH_LOGICAL_RIGHT
    } else {
        WIDTH_LOGICAL_LEFT
    };
    Ok(TaskbarMetrics {
        available,
        height,
        theme: theme(),
        band_width,
        side,
    })
}

fn taskbar() -> Option<Taskbar> {
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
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
    Some(Taskbar {
        hwnd,
        rect: Rect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
    })
}

fn child_rect(parent: HWND, class: &str) -> Option<Rect> {
    let class: Vec<u16> = class.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe {
        FindWindowExW(
            parent,
            std::ptr::null_mut(),
            class.as_ptr(),
            std::ptr::null(),
        )
    };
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
    Some(Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

fn theme() -> String {
    if crate::theme::system_uses_light() {
        "light".to_string()
    } else {
        "dark".to_string()
    }
}
