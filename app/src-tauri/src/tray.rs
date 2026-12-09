//! The application tray icon: the panel toggle and the settings menu.
//!
//! The menu is rebuilt from the current snapshot whenever something it shows
//! changes (which surfaces are on, the type badge, a device's membership, the
//! taskbar side or alignment), so every check mark describes the state the app is
//! actually in instead of a copy taken at startup. The per-device icons the menu
//! controls are owned by traydev.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::json;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use vov_core::Snapshot;

use crate::AppState;

const TRAY_ID: &str = "vov-tray";
const SKINS: [(&str, &str); 3] = [
    ("void", "VOID"),
    ("aurora", "AURORA"),
    ("porcelain", "PORCELAIN"),
];
const FORMS: [(&str, &str); 4] = [
    ("chip", "formChip"),
    ("capsule", "formCapsule"),
    ("ring", "formRing"),
    ("dial", "formDial"),
];
/// The three display combinations, in menu order.
const SURFACES: [(&str, &str); 3] = [("both", "surfBoth"), ("taskbar", "surfTaskbar"), ("tray", "surfTray")];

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
    let mut signature = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        snapshot.lang,
        snapshot.prefs.skin,
        snapshot.prefs.surfaces,
        snapshot.prefs.tray_glyph,
        snapshot.widget.visible,
        crate::taskbar::current_side(),
        crate::taskbar::current_align(),
    );
    for view in snapshot.devices.iter().filter(|view| !view.device.hidden) {
        signature.push_str(&format!(
            "|{}:{}:{}:{}",
            view.device.id, view.name_text, view.device.chip_show, view.device.tray_show
        ));
    }
    signature
}

/// The latest snapshot, or None while the state lock is unavailable.
fn current(app: &AppHandle) -> Option<Snapshot> {
    let state = app.state::<AppState>();
    let store = state.store.lock().ok()?;
    store.snapshot().ok()
}

fn check(
    app: &AppHandle,
    id: &str,
    label: &str,
    on: bool,
) -> tauri::Result<CheckMenuItem<tauri::Wry>> {
    CheckMenuItem::with_id(app, id, label, true, on, None::<&str>)
}

/// Device names are user text, and a lone & would turn into a mnemonic.
fn plain(text: &str) -> String {
    text.replace('&', "&&")
}
fn build_menu(app: &AppHandle, snapshot: &Snapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let text = |key: &str| -> String {
        snapshot
            .i18n
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    };

    let open = MenuItemBuilder::with_id("open", text("panel")).build(app)?;
    let settings = MenuItemBuilder::with_id("settings", text("settingsTitle")).build(app)?;
    let quit = MenuItemBuilder::with_id("quit", format!("{} VOV", text("close"))).build(app)?;
    let all = MenuItemBuilder::with_id("show-all", text("showAllDevices")).build(app)?;
    let pinned = MenuItemBuilder::with_id("only-pinned", text("showPinned")).build(app)?;

    let mut skin_items = Vec::new();
    for (id, name) in SKINS {
        skin_items.push(check(
            app,
            &format!("skin:{id}"),
            name,
            snapshot.prefs.skin == id,
        )?);
    }
    let mut skin_menu = SubmenuBuilder::new(app, text("lookSkin"));
    for item in &skin_items {
        skin_menu = skin_menu.item(item);
    }
    let skins = skin_menu.build()?;

    let mut form_items = Vec::new();
    for (form, key) in FORMS {
        form_items.push(check(
            app,
            &format!("form:{form}"),
            &text(key),
            snapshot.prefs.tray_form == form,
        )?);
    }
    let mut form_menu = SubmenuBuilder::new(app, text("lookTray"));
    for item in &form_items {
        form_menu = form_menu.item(item);
    }
    let forms = form_menu.build()?;

    let side = crate::taskbar::current_side();
    let side_left = check(app, "side:left", &text("sideLeft"), side == "left")?;
    let side_right = check(app, "side:right", &text("sideRight"), side == "right")?;
    let sides = SubmenuBuilder::new(app, text("taskbarPos"))
        .item(&side_left)
        .item(&side_right)
        .build()?;

    let align = crate::taskbar::current_align();
    let align_left = check(app, "align:left", &text("alignLeft"), align == "left")?;
    let align_center = check(app, "align:center", &text("alignCenter"), align == "center")?;
    let align_right = check(app, "align:right", &text("alignRight"), align == "right")?;
    let aligns = SubmenuBuilder::new(app, text("alignLabel"))
        .item(&align_left)
        .item(&align_center)
        .item(&align_right)
        .build()?;

    let mut surface_items = Vec::new();
    for (value, key) in SURFACES {
        surface_items.push(check(
            app,
            &format!("surf:{value}"),
            &text(key),
            snapshot.prefs.surfaces == value,
        )?);
    }
    let mut surface_menu = SubmenuBuilder::new(app, text("shownIn"));
    for item in &surface_items {
        surface_menu = surface_menu.item(item);
    }
    let surfaces = surface_menu.build()?;

    let glyph = check(
        app,
        "tray-glyph",
        &text("trayGlyphLabel"),
        snapshot.prefs.tray_glyph,
    )?;
    // The desktop widget has no prefs key (its position and on/off state live in
    // the state store), so the tray menu is where it is switched from while the
    // settings window is closed.
    let widget = check(
        app,
        "widget",
        &text("navWidget"),
        snapshot.widget.visible,
    )?;

    let visible: Vec<_> = snapshot
        .devices
        .iter()
        .filter(|view| !view.device.hidden)
        .collect();
    let mut chip_items = Vec::new();
    let mut tray_items = Vec::new();
    for view in &visible {
        let label = plain(&format!("{} · {}", view.name_text, view.type_label));
        chip_items.push(check(
            app,
            &format!("chip:{}", view.device.id),
            &label,
            view.device.chip_show,
        )?);
        tray_items.push(check(
            app,
            &format!("tray:{}", view.device.id),
            &label,
            view.device.tray_show,
        )?);
    }
    let mut chip_menu = SubmenuBuilder::new(app, text("chipDevices"));
    for item in &chip_items {
        chip_menu = chip_menu.item(item);
    }
    let chips = chip_menu.build()?;
    let mut tray_menu = SubmenuBuilder::new(app, text("trayDevices"));
    for item in &tray_items {
        tray_menu = tray_menu.item(item);
    }
    let trays = tray_menu.build()?;

    MenuBuilder::new(app)
        .item(&open)
        .separator()
        .item(&skins)
        .item(&forms)
        .item(&sides)
        .item(&aligns)
        .separator()
        .item(&surfaces)
        .item(&glyph)
        .item(&chips)
        .item(&trays)
        .item(&widget)
        .separator()
        .item(&all)
        .item(&pinned)
        .separator()
        .item(&settings)
        .separator()
        .item(&quit)
        .build()
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => {
            if let Err(error) = crate::panel::show(app) {
                eprintln!("{error}");
            }
        }
        "settings" => {
            if let Err(error) = crate::panel::open_settings(app) {
                eprintln!("{error}");
            }
        }
        "widget" => crate::widget::toggle(app),
        "quit" => app.exit(0),
        "show-all" => {
            FILTER_PINNED.store(false, Ordering::SeqCst);
            let _ = app.emit("vov://panel-filter", false);
            if let Err(error) = crate::panel::show(app) {
                eprintln!("{error}");
            }
        }
        "only-pinned" => {
            FILTER_PINNED.store(true, Ordering::SeqCst);
            let _ = app.emit("vov://panel-filter", true);
            if let Err(error) = crate::panel::show(app) {
                eprintln!("{error}");
            }
        }
        "tray-glyph" => {
            if let Some(snapshot) = current(app) {
                let next = !snapshot.prefs.tray_glyph;
                if let Err(error) = crate::commands::set_pref_value(app, "trayGlyph", json!(next)) {
                    eprintln!("{error}");
                }
            }
        }
        _ => {
            if let Some(surface) = id.strip_prefix("surf:") {
                if let Err(error) = crate::commands::set_pref_value(app, "surfaces", json!(surface)) {
                    eprintln!("{error}");
                }
            } else if let Some(device) = id.strip_prefix("chip:") {
                toggle_surface(app, device, "chip");
            } else if let Some(device) = id.strip_prefix("tray:") {
                toggle_surface(app, device, "tray");
            } else if let Some(skin) = id.strip_prefix("skin:") {
                // Persist first (M4): the choice has to survive a restart.
                if let Err(error) = crate::commands::set_pref_value(app, "skin", json!(skin)) {
                    eprintln!("{error}");
                }
                crate::panel::switch(app, skin);
            } else if let Some(form) = id.strip_prefix("form:") {
                if let Err(error) = crate::commands::set_pref_value(app, "trayForm", json!(form)) {
                    eprintln!("{error}");
                }
            } else if let Some(side) = id.strip_prefix("side:") {
                switch_side(app, side);
            } else if let Some(align) = id.strip_prefix("align:") {
                set_align(app, align);
            }
        }
    }
}

fn toggle_surface(app: &AppHandle, device_id: &str, surface: &str) {
    let Some(snapshot) = current(app) else { return };
    let Some(view) = snapshot
        .devices
        .iter()
        .find(|view| view.device.id == device_id)
    else {
        return;
    };
    let on = if surface == "chip" {
        !view.device.chip_show
    } else {
        !view.device.tray_show
    };
    if let Err(error) = crate::commands::set_device_surface_value(app, device_id, surface, on) {
        eprintln!("{error}");
    }
}

fn set_align(app: &AppHandle, align: &str) {
    crate::taskbar::save_align(align);
    let _ = app.emit("vov://taskbar-align", align);
    if let Some(snapshot) = current(app) {
        refresh(app, &snapshot);
    }
}

fn switch_side(app: &AppHandle, side: &str) {
    crate::taskbar::save_side(side);
    // The right slot is anchored to the hidden-icons button: right-align the
    // content so the last chip touches the button instead of leaving a hole.
    crate::taskbar::save_align(if side == "right" { "right" } else { "left" });
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    app.exit(0);
}

/// The tray icon is the VOV mark at 24 px, the size Windows asks for on a
/// 150% taskbar; the ink follows the taskbar theme.
fn icon_for() -> Image<'static> {
    Image::new_owned(crate::app_logo::rgba(crate::traydev::taskbar_is_light()), 24, 24)
}
