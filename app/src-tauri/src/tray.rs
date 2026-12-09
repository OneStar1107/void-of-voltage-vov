//! The application tray icon: left click toggles the panel, right click opens a
//! deliberately short menu (read now / start with Windows / settings / quit).
//!
//! Every setting VOV has lives in the settings window; the tray only keeps the
//! actions that matter while that window is closed. Each check mark is rebuilt
//! from real state, never from a copy taken at startup.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::json;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;
use vov_core::Snapshot;

const TRAY_ID: &str = "vov-tray";

static FILTER_PINNED: AtomicBool = AtomicBool::new(false);
/// State the menu was last built from; a different value rebuilds it.
static MENU_SIG: OnceLock<Mutex<String>> = OnceLock::new();

fn menu_sig() -> &'static Mutex<String> {
    MENU_SIG.get_or_init(|| Mutex::new(String::new()))
}

pub fn filter_pinned() -> bool {
    FILTER_PINNED.load(Ordering::SeqCst)
}

pub fn setup(app: &AppHandle, snapshot: &Snapshot) -> tauri::Result<()> {
    let menu = build_menu(app, snapshot)?;
    remember_signature(snapshot);
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_for())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                crate::panel::toggle(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
        .build(app)?;
    Ok(())
}

/// Redraw the icon after every state change, and rebuild the menu
/// when anything it displays has moved.
pub fn refresh(app: &AppHandle, snapshot: &Snapshot) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    let _ = tray.set_icon(Some(icon_for()));
    let signature = signature(snapshot);
    let stale = menu_sig()
        .lock()
        .map(|current| *current != signature)
        .unwrap_or(true);
    if !stale {
        return;
    }
    match build_menu(app, snapshot) {
        Ok(menu) => {
            if tray.set_menu(Some(menu)).is_ok() {
                remember_signature(snapshot);
            }
        }
        Err(error) => eprintln!("E_TRAY_MENU: {error}"),
    }
}

fn remember_signature(snapshot: &Snapshot) {
    if let Ok(mut current) = menu_sig().lock() {
        *current = signature(snapshot);
    }
}

/// Everything the menu renders, so a rebuild only happens when it would differ.
fn signature(snapshot: &Snapshot) -> String {
    // The trimmed menu only shows the language of its labels and whether the app
    // is registered to start with Windows, so only those two can make it stale.
    format!(
        "{}|{}|{}|{}",
        snapshot.lang,
        crate::autostart::read(),
        crate::taskbar::current_side(),
        crate::taskbar::current_align()
    )
}


fn check(
    app: &AppHandle,
    id: &str,
    label: &str,
    on: bool,
) -> tauri::Result<CheckMenuItem<tauri::Wry>> {
    CheckMenuItem::with_id(app, id, label, true, on, None::<&str>)
}

/// The tray menu is deliberately short: everything that is a *setting* lives in
/// the settings window (which is one gesture away), and only the actions that
/// matter while that window is closed stay here.
fn build_menu(app: &AppHandle, snapshot: &Snapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let text = |key: &str| -> String {
        snapshot
            .i18n
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    };

    let refresh = MenuItemBuilder::with_id("refresh", text("ctxRefresh")).build(app)?;
    // Side and alignment have no other entry point (the settings window has no
    // taskbar page), so they stay here as one submenu.
    let side = crate::taskbar::current_side();
    let align = crate::taskbar::current_align();
    let side_left = check(app, "side:left", &text("sideLeft"), side == "left")?;
    let side_right = check(app, "side:right", &text("sideRight"), side == "right")?;
    let align_left = check(app, "align:left", &text("alignLeft"), align == "left")?;
    let align_center = check(app, "align:center", &text("alignCenter"), align == "center")?;
    let align_right = check(app, "align:right", &text("alignRight"), align == "right")?;
    let taskbar = SubmenuBuilder::new(app, text("taskbarPos"))
        .item(&side_left)
        .item(&side_right)
        .separator()
        .item(&align_left)
        .item(&align_center)
        .item(&align_right)
        .build()?;
    let autostart = check(
        app,
        "autostart",
        &text("genAutostart"),
        crate::autostart::read(),
    )?;
    let settings = MenuItemBuilder::with_id("settings", text("settingsTitle")).build(app)?;
    let quit = MenuItemBuilder::with_id("quit", text("quitApp")).build(app)?;

    MenuBuilder::new(app)
        .item(&refresh)
        .item(&autostart)
        .item(&taskbar)
        .separator()
        .item(&settings)
        .item(&quit)
        .build()
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "refresh" => {
            if let Err(error) = crate::probe::refresh_now(app) {
                eprintln!("{error}");
            }
        }
        "autostart" => {
            let next = !crate::autostart::read();
            if let Err(error) = crate::commands::set_pref_value(app, "autostart", json!(next)) {
                eprintln!("{error}");
            }
        }
        "settings" => {
            if let Err(error) = crate::panel::open_settings(app) {
                eprintln!("{error}");
            }
        }
        "quit" => app.exit(0),
        _ => {
            if let Some(side) = id.strip_prefix("side:") {
                if let Err(error) = crate::commands::vov_taskbar_side(app.clone(), side.to_string()) {
                    eprintln!("{error}");
                }
            } else if let Some(align) = id.strip_prefix("align:") {
                if let Err(error) =
                    crate::commands::vov_taskbar_align(app.clone(), align.to_string())
                {
                    eprintln!("{error}");
                }
            }
        }
    }
}



/// The tray icon is the VOV mark at 24 px, the size Windows asks for on a
/// 150% taskbar; the ink follows the taskbar theme.
fn icon_for() -> Image<'static> {
    Image::new_owned(crate::app_logo::rgba(crate::traydev::taskbar_is_light()), 24, 24)
}