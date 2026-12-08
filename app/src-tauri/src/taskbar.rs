use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};

const HEIGHT_LOGICAL: f64 = 36.0;
const WIDTH_LOGICAL: f64 = 480.0;
const GAP: f64 = 6.0;
const MARGIN: f64 = 8.0;

type TaskbarRect = (i32, i32, i32, i32);

/// Build one taskbar band per monitor. The band sits above the Windows
/// taskbar, right-aligned, and never takes focus.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let monitors = app.available_monitors()?;
    let taskbar = taskbar_rect();
    for (index, monitor) in monitors.iter().enumerate() {
        let label = format!("taskbar-{index}");
        if app.get_webview_window(&label).is_some() {
            continue;
        }
        if let Err(error) = create(app, &label, monitor, taskbar) {
            eprintln!("E_TASKBAR: {label}: {error}");
        }
    }
    Ok(())
}

fn create(
    app: &AppHandle,
    label: &str,
    monitor: &Monitor,
    taskbar: Option<TaskbarRect>,
) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("taskbar.html".into()))
        .title("Void Of Voltage · Taskbar")
        .inner_size(WIDTH_LOGICAL, HEIGHT_LOGICAL)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()?;
    place(&window, monitor, taskbar, WIDTH_LOGICAL)?;
    window.show()?;
    Ok(())
}

fn place(
    window: &WebviewWindow,
    monitor: &Monitor,
    taskbar: Option<TaskbarRect>,
    width_logical: f64,
) -> tauri::Result<()> {
    let scale = monitor.scale_factor();
    let mpos = monitor.position();
    let msize = monitor.size();
    let width = (width_logical * scale).round().max(96.0) as u32;
    let height = (HEIGHT_LOGICAL * scale).round().max(24.0) as u32;
    let gap = (GAP * scale).round() as i32;
    let margin = (MARGIN * scale).round() as i32;
    let right = mpos.x + msize.width as i32;
    let x = right - width as i32 - margin;
    let y = match taskbar {
        Some((left, top, wid, bottom))
            if wid > mpos.x
                && left < right
                && bottom > mpos.y
                && top < mpos.y + msize.height as i32 =>
        {
            if top > mpos.y + msize.height as i32 / 2 {
                top - height as i32 - gap
            } else {
                bottom + gap
            }
        }
        _ => mpos.y + msize.height as i32 - height as i32 - margin,
    };
    window.set_size(PhysicalSize::new(width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok(())
}

/// Resize the band to its measured CSS width while keeping its right edge
/// and vertical anchor. Called by taskbar.js after each render.
pub fn fit(window: &WebviewWindow, width_logical: f64) -> Result<(), String> {
    if !width_logical.is_finite() {
        return Ok(());
    }
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let target = (width_logical.clamp(96.0, 620.0) * scale).round() as u32;
    let size = window.outer_size().map_err(|error| error.to_string())?;
    if size.width == target {
        return Ok(());
    }
    let position = window.outer_position().map_err(|error| error.to_string())?;
    let right = position.x + size.width as i32;
    window
        .set_size(PhysicalSize::new(target, size.height))
        .map_err(|error| error.to_string())?;
    window
        .set_position(PhysicalPosition::new(right - target as i32, position.y))
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn taskbar_rect() -> Option<TaskbarRect> {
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
    Some((rect.left, rect.top, rect.right, rect.bottom))
}
