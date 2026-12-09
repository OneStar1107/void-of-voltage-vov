use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter};
use vov_core::Snapshot;

const TRAY_ID: &str = "vov-tray";
static FILTER_PINNED: AtomicBool = AtomicBool::new(false);

pub fn filter_pinned() -> bool {
    FILTER_PINNED.load(Ordering::SeqCst)
}

pub fn setup(app: &AppHandle, snapshot: &Snapshot) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", label(snapshot, "panel")).build(app)?;
    let all = MenuItemBuilder::with_id("show-all", label(snapshot, "all")).build(app)?;
    let pinned =
        MenuItemBuilder::with_id("only-pinned", label(snapshot, "pinnedSection")).build(app)?;
    let quit =
        MenuItemBuilder::with_id("quit", format!("{} VOV", label(snapshot, "close"))).build(app)?;
    let void_skin = MenuItemBuilder::with_id("skin:void", "VOID").build(app)?;
    let aurora_skin = MenuItemBuilder::with_id("skin:aurora", "AURORA").build(app)?;
    let porcelain_skin = MenuItemBuilder::with_id("skin:porcelain", "PORCELAIN").build(app)?;
    let skins = SubmenuBuilder::new(app, "皮肤")
        .item(&void_skin)
        .item(&aurora_skin)
        .item(&porcelain_skin)
        .build()?;
    let form_chip =
        MenuItemBuilder::with_id("form:chip", label(snapshot, "formChip")).build(app)?;
    let form_capsule =
        MenuItemBuilder::with_id("form:capsule", label(snapshot, "formCapsule")).build(app)?;
    let form_ring =
        MenuItemBuilder::with_id("form:ring", label(snapshot, "formRing")).build(app)?;
    let form_dial =
        MenuItemBuilder::with_id("form:dial", label(snapshot, "formDial")).build(app)?;
    let forms = SubmenuBuilder::new(app, "任务栏形态")
        .item(&form_chip)
        .item(&form_capsule)
        .item(&form_ring)
        .item(&form_dial)
        .build()?;
    let side_left = MenuItemBuilder::with_id("side:left", "任务栏左侧 · 全部设备").build(app)?;
    let side_right = MenuItemBuilder::with_id("side:right", "任务栏右侧 · 3 台 + N").build(app)?;
    let sides = SubmenuBuilder::new(app, "任务栏位置")
        .item(&side_left)
        .item(&side_right)
        .build()?;
    let align_left = MenuItemBuilder::with_id("align:left", "左对齐").build(app)?;
    let align_center = MenuItemBuilder::with_id("align:center", "居中").build(app)?;
    let align_right = MenuItemBuilder::with_id("align:right", "右对齐").build(app)?;
    let aligns = SubmenuBuilder::new(app, "内容对齐")
        .item(&align_left)
        .item(&align_center)
        .item(&align_right)
        .build()?;
    let menu = MenuBuilder::new(app)
        .item(&open)
        .item(&skins)
        .item(&forms)
        .item(&sides)
        .item(&aligns)
        .separator()
        .item(&all)
        .item(&pinned)
        .separator()
        .item(&quit)
        .build()?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_for(snapshot))
        .tooltip(tooltip(snapshot))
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
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                if let Err(error) = crate::panel::show(app) {
                    eprintln!("{error}");
                }
            }
            "skin:void" => crate::panel::switch(app, "void"),
            "skin:aurora" => crate::panel::switch(app, "aurora"),
            "skin:porcelain" => crate::panel::switch(app, "porcelain"),
            "form:chip" => set_taskbar_form(app, "chip"),
            "form:capsule" => set_taskbar_form(app, "capsule"),
            "form:ring" => set_taskbar_form(app, "ring"),
            "form:dial" => set_taskbar_form(app, "dial"),
            "side:left" => switch_side(app, "left"),
            "side:right" => switch_side(app, "right"),
            "align:left" => set_align(app, "left"),
            "align:center" => set_align(app, "center"),
            "align:right" => set_align(app, "right"),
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
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Redraw the icon and tooltip after every state change.
pub fn refresh(app: &AppHandle, snapshot: &Snapshot) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon_for(snapshot)));
        let _ = tray.set_tooltip(Some(tooltip(snapshot)));
    }
}

fn set_align(app: &AppHandle, align: &str) {
    crate::taskbar::save_align(align);
    let _ = app.emit("vov://taskbar-align", align);
}

fn switch_side(app: &AppHandle, side: &str) {
    crate::taskbar::save_side(side);
    // The right slot is anchored to the hidden-icons button: right-align the content
    // so the last chip touches the button instead of leaving a 90px hole.
    crate::taskbar::save_align(if side == "right" { "right" } else { "left" });
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    app.exit(0);
}

fn set_taskbar_form(app: &AppHandle, form: &str) {
    if let Err(error) = crate::commands::set_pref_value(app, "trayForm", serde_json::json!(form)) {
        eprintln!("{error}");
    }
}

fn label(snapshot: &Snapshot, key: &str) -> String {
    snapshot
        .i18n
        .get(key)
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

fn lowest(snapshot: &Snapshot) -> Option<&vov_core::DeviceView> {
    snapshot
        .devices
        .iter()
        .filter(|view| !view.device.hidden)
        .filter(|view| view.device.battery.is_some())
        .filter(|view| view.state != "unknown" && view.state != "asleep")
        .min_by_key(|view| view.device.battery.unwrap_or(101))
}

fn first_visible(snapshot: &Snapshot) -> Option<&vov_core::DeviceView> {
    snapshot.devices.iter().find(|view| !view.device.hidden)
}

fn tooltip(snapshot: &Snapshot) -> String {
    let device = lowest(snapshot).or_else(|| first_visible(snapshot));
    let Some(device) = device else {
        return label(snapshot, "noDevices");
    };
    let pct = if device.pct == "\u{2014}" {
        device.pct.clone()
    } else {
        format!("{}%", device.pct)
    };
    let read = if snapshot.last_read > 0 {
        chrono::DateTime::from_timestamp(snapshot.last_read, 0)
            .map(|time| {
                time.with_timezone(&chrono::Local)
                    .format("%H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "\u{2014}".to_string())
    } else {
        "\u{2014}".to_string()
    };
    format!(
        "{} · {} · {}\n{}: {}",
        device.name_text,
        pct,
        device.state_label,
        label(snapshot, "lastRead"),
        read
    )
}

fn icon_for(snapshot: &Snapshot) -> Image<'static> {
    let device = lowest(snapshot);
    let level = device
        .and_then(|view| view.device.battery)
        .map(|value| value as u32);
    let state = device.map(|view| view.state.as_str()).unwrap_or("unknown");
    Image::new_owned(draw_icon(level, state), 32, 32)
}

fn color_for(state: &str) -> [u8; 3] {
    match state {
        "low" => [0xff, 0x4d, 0x5e],
        "charging" | "full" => [0x37, 0xd6, 0x7a],
        "asleep" | "unknown" => [0x8a, 0x8a, 0x93],
        _ => [0xf2, 0xf2, 0xf5],
    }
}

/// Draw a 32x32 ring; 2x supersampling keeps the circle readable at tray size.
fn draw_icon(level: Option<u32>, state: &str) -> Vec<u8> {
    const S: usize = 64;
    const OUT: usize = 32;
    const RADIUS: f32 = 24.0;
    const THICKNESS: f32 = 4.0;
    let foreground = color_for(state);
    let background = [0x3a, 0x3a, 0x42];
    let ratio = level.unwrap_or(0) as f32 / 100.0;
    let mut hi = vec![0f32; S * S * 4];

    for y in 0..S {
        for x in 0..S {
            let dx = x as f32 + 0.5 - S as f32 / 2.0;
            let dy = y as f32 + 0.5 - S as f32 / 2.0;
            let distance = (dx * dx + dy * dy).sqrt();
            let edge = (THICKNESS - (distance - RADIUS).abs()).clamp(0.0, 1.0);
            if edge <= 0.0 {
                continue;
            }
            let angle = (dy.atan2(dx) + PI / 2.0).rem_euclid(TAU) / TAU;
            let color = if level.is_some() && angle <= ratio {
                foreground
            } else {
                background
            };
            let index = (y * S + x) * 4;
            hi[index] = color[0] as f32;
            hi[index + 1] = color[1] as f32;
            hi[index + 2] = color[2] as f32;
            hi[index + 3] = 255.0 * edge;
        }
    }

    let mut out = vec![0u8; OUT * OUT * 4];
    for y in 0..OUT {
        for x in 0..OUT {
            let mut red = 0f32;
            let mut green = 0f32;
            let mut blue = 0f32;
            let mut alpha = 0f32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let index = ((y * 2 + sy) * S + (x * 2 + sx)) * 4;
                    let a = hi[index + 3] / 255.0;
                    red += hi[index] * a;
                    green += hi[index + 1] * a;
                    blue += hi[index + 2] * a;
                    alpha += hi[index + 3];
                }
            }
            let index = (y * OUT + x) * 4;
            let alpha = alpha / 4.0;
            if alpha > 0.0 {
                let weight = (alpha / 255.0) * 4.0;
                out[index] = (red / weight).clamp(0.0, 255.0) as u8;
                out[index + 1] = (green / weight).clamp(0.0, 255.0) as u8;
                out[index + 2] = (blue / weight).clamp(0.0, 255.0) as u8;
                out[index + 3] = alpha as u8;
            }
        }
    }
    out
}
