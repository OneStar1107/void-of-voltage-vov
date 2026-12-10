//! Hover label for the taskbar band.
//!
//! The band window is a child of Shell_TrayWnd and is clipped to the taskbar
//! thickness, so a label cannot be painted above the chip inside it. This is one
//! shared transparent window, created at startup and hidden: the band asks for a
//! text, Rust places the window above the pointer and shows it.
//!
//! The hover itself is driven by a low-level mouse hook, and that hook cannot be
//! trusted to keep running: Windows silently removes a hook whose callback
//! outlives LowLevelHooksTimeout, and a label that waited for the next
//! WM_MOUSEMOVE to be retired would then stay on screen until VOV restarted.
//! Hiding therefore belongs to one watchdog that needs no mouse event at all.
//! While a label is up a thread proves every 200 ms that the pointer still rests
//! on the chip the label names, and retires it otherwise; a 30 s cap retires it
//! even then, so no sequence of events can make a label permanent. Show and hide
//! are the only two ways in or out, and both are idempotent.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl};

pub const LABEL: &str = "vov-tooltip";
const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 40.0;
/// How often the watchdog re-proves a visible label. Fast enough that a label
/// left behind by a dropped hook is gone before the owner misses it, slow enough
/// that a resting pointer costs a handful of screen-point hit tests a second.
const WATCHDOG_TICK: Duration = Duration::from_millis(200);
/// Hard ceiling on one appearance, measured from the moment it was shown and
/// never extended while the same chip stays hovered.
const MAX_VISIBLE_MS: u64 = 30_000;

/// The label that is up right now. It is the only state that allows the window
/// to be visible: `show` records it before the window appears and `hide` takes
/// it before the window disappears, so the two can never disagree for long.
struct Visible {
    /// The chip the label names. The watchdog compares this with the chip under
    /// the pointer, never the text, so a level update cannot defeat it.
    id: String,
    /// What is on screen, so a repeat show for the same chip is recognised and
    /// skipped instead of restarting the clock.
    text: String,
    /// The dot class that goes with `text`; a state change alone still has to
    /// repaint, and the state word is part of the text.
    state: String,
    /// When this appearance started. A show for the same chip keeps the old
    /// value, otherwise a page that re-reports its hits could keep a label alive
    /// forever; only a different chip starts a new appearance.
    since: Instant,
    /// Identifies this appearance. `show` re-checks it after touching the
    /// window, so a `hide` that landed meanwhile still wins.
    stamp: u64,
}

static VISIBLE: Mutex<Option<Visible>> = Mutex::new(None);
/// Bumped for every new appearance; used to tell one appearance from another
/// inside `show` and by the watchdog.
static STAMP: AtomicU64 = AtomicU64::new(0);
/// True while a watchdog thread is awake. A burst of shows starts one thread,
/// and the thread clears this itself before it retires, so an app with no label
/// up has no watchdog thread and polls nothing at all.
static WATCHING: AtomicBool = AtomicBool::new(false);

/// The shared state, recovered after a panic elsewhere: it is a plain `Option`,
/// so a poisoned lock cannot hold a half-written label.
fn visible() -> MutexGuard<'static, Option<Visible>> {
    VISIBLE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The appearance the state records, as a stamp; `None` means nothing is up.
fn owner_stamp() -> Option<u64> {
    let state = visible();
    state.as_ref().map(|current| current.stamp)
}

/// What the watchdog needs from the state: which chip and how long it has been
/// up. Copied out under the lock so the poll never holds it.
struct Showing {
    id: String,
    since: Instant,
    stamp: u64,
}

fn showing() -> Option<Showing> {
    let state = visible();
    state.as_ref().map(|current| Showing {
        id: current.id.clone(),
        since: current.since,
        stamp: current.stamp,
    })
}

/// Whether a label that has been up for `age_ms` may stay: it must still name
/// the chip under the pointer, and no label may outlive the safety cap.
///
/// Pure, so the rule is testable without a window, a pointer or a chip.
fn survives(shown_id: &str, cursor_chip_id: Option<&str>, age_ms: u64) -> bool {
    if age_ms >= MAX_VISIBLE_MS {
        return false;
    }
    cursor_chip_id == Some(shown_id)
}

/// Whether a show request names exactly the label that is already on screen.
/// Repeats are skipped: they must not restart the watchdog's clock, and they
/// must not spawn anything.
fn is_repeat(shown: Option<(&str, &str, &str)>, id: &str, text: &str, state: &str) -> bool {
    matches!(
        shown,
        Some((shown_id, shown_text, shown_state))
            if shown_id == id && shown_text == text && shown_state == state
    )
}

/// Whether the label is already about `id`, so a show for it repaints the same
/// appearance instead of starting a new one with a fresh 30 s cap.
fn same_chip(shown: Option<&str>, id: &str) -> bool {
    shown == Some(id)
}

pub fn ensure(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let window = tauri::WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::App("tooltip.html".into()),
    )
    .title("VOV tooltip")
    .inner_size(WIDTH, HEIGHT)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .closable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()
    .map_err(|error| format!("E_TOOLTIP: {error}"))?;
    let _ = window.set_ignore_cursor_events(true);
    Ok(())
}

/// Show the hover label for one chip.
///
/// `id` is the chip the label belongs to, not a text: the watchdog retires
/// the label when the pointer stops resting on that chip, so the identity has
/// to come from the band's hit table rather than from the words on screen.
pub fn show(
    app: &AppHandle,
    id: &str,
    text: &str,
    state: &str,
    anchor: Option<(i32, i32)>,
) -> Result<(), String> {
    // Building a webview while the taskbar host is still creating its own is
    // what produces WebView2's ERROR_BUSY; the window is created on the event
    // loop after startup and this early hover simply waits for the next one.
    if app.get_webview_window(LABEL).is_none() {
        let app = app.clone();
        let _ = app.clone().run_on_main_thread(move || {
            let _ = ensure(&app);
        });
        return Ok(());
    }
    // One appearance per chip. The band re-reports its hit rectangles on every
    // render and a resting pointer keeps crossing that bookkeeping again, so the
    // same chip can arrive here many times a second; folding those into a no-op
    // is what keeps the 30 s cap honest and keeps threads from piling up.
    let stamp = {
        let mut record = visible();
        let on_screen = record.as_ref().map(|current| {
            (
                current.id.as_str(),
                current.text.as_str(),
                current.state.as_str(),
            )
        });
        if is_repeat(on_screen, id, text, state) {
            return Ok(());
        }
        let stamp = STAMP.fetch_add(1, Ordering::SeqCst) + 1;
        let shown_id = record.as_ref().map(|current| current.id.as_str());
        if same_chip(shown_id, id) {
            // Same chip, new words: still one appearance, so the clock keeps
            // running and the cap expires it instead of being reset forever.
            if let Some(current) = record.as_mut() {
                current.text = text.to_string();
                current.state = state.to_string();
                current.stamp = stamp;
            }
        } else {
            *record = Some(Visible {
                id: id.to_string(),
                text: text.to_string(),
                state: state.to_string(),
                since: Instant::now(),
                stamp,
            });
        }
        stamp
    };
    let window = app
        .get_webview_window(LABEL)
        .ok_or_else(|| "E_TOOLTIP: window is missing".to_string())?;
    let cursor = match anchor {
        Some((x, y)) => PhysicalPosition::new(x as f64, y as f64),
        None => window
            .cursor_position()
            .unwrap_or(PhysicalPosition::new(0.0, 0.0)),
    };
    if let Err(error) = place(&window, cursor) {
        retire_if_ours(app, stamp);
        return Err(error);
    }
    let _ = window.emit(
        "vov://tooltip-text",
        serde_json::json!({ "text": text, "state": state }),
    );
    if let Err(error) = window.show() {
        retire_if_ours(app, stamp);
        return Err(format!("E_TOOLTIP: {error}"));
    }
    let _ = window.set_always_on_top(true);
    // Do not rely on the event alone: a tooltip window that has just been
    // created/loaded can miss the emit, leaving the default "—" on screen. The
    // DOM write is idempotent and lands after the window is up.
    let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let state_class = match state {
        "ok" | "low" | "charging" | "asleep" | "unknown" => state,
        _ => "",
    };
    let _ = window.eval(format!(
        "(function(){{var t=document.getElementById('text');if(t)t.textContent={text_json};var d=document.getElementById('dot');if(d)d.className='d {state_class}';}})()"
    ));
    // A hide that landed while the window was being positioned and shown must
    // win: the label may only be on screen while the recorded appearance is
    // still this one. A newer appearance owns the window itself, so that case is
    // left alone instead of hiding the label the newer show just painted.
    match owner_stamp() {
        Some(current) if current == stamp => watch(app),
        Some(_) => {}
        None => {
            let _ = window.hide();
        }
    }
    Ok(())
}

/// Hide the label and stop the watchdog.
///
/// Safe from any thread and after the window is destroyed: the state is taken
/// first, which is the cancellation the watchdog obeys, and the window call is
/// skipped when the window no longer exists.
pub fn hide(app: &AppHandle) {
    // Taking the appearance is the whole cancellation: the watchdog finds
    // nothing to watch on its next tick and its loop retires, and a show that
    // lands after this records a new appearance and starts a fresh watch.
    {
        let mut record = visible();
        record.take();
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

/// True while a label is up. The click path reads it so the far more common
/// press with nothing to retire does not post a main-thread job at all.
pub fn is_visible() -> bool {
    visible().is_some()
}

/// Start the watchdog that owns hiding, or let the one that is running take the
/// new appearance. `show` calls it last, once the window is up; the thread
/// exits as soon as nothing is visible, so an idle app runs no poll at all.
fn watch(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        while showing().is_some() {
            std::thread::sleep(WATCHDOG_TICK);
            // Re-read after the sleep: the label may have been retired or
            // replaced meanwhile, and a replacement starts its own clock.
            let Some(shown) = showing() else { break };
            // The chip under the pointer, read straight from the band's hit
            // table: this works with no mouse event and with the hook gone.
            let chip = crate::taskbar::cursor_hover_id();
            let age = shown.since.elapsed().as_millis() as u64;
            if survives(&shown.id, chip.as_deref(), age) {
                continue;
            }
            retire_if_ours(&app, shown.stamp);
        }
        // Nothing is up. Only after clearing the flag may a show start a thread
        // again, so look once more for a label that appeared while this thread
        // was retiring; taking the flag back is what keeps that label watched.
        WATCHING.store(false, Ordering::SeqCst);
        if showing().is_none() || WATCHING.swap(true, Ordering::SeqCst) {
            return;
        }
    });
}

/// Retire the appearance `stamp`, but only while it is still the recorded one: a
/// newer show may have painted the next chip in the microseconds since the
/// decision, and that label belongs to the pointer now.
fn retire_if_ours(app: &AppHandle, stamp: u64) {
    if owner_stamp() == Some(stamp) {
        hide(app);
    }
}

/// Put the window above (or below, when there is no room) the anchor, clamped to
/// the monitor's work area. Extracted so `show` can undo a failed show.
fn place(
    window: &tauri::WebviewWindow<tauri::Wry>,
    cursor: PhysicalPosition<f64>,
) -> Result<(), String> {
    let size = window.outer_size().unwrap_or_default();
    let scale = window.scale_factor().unwrap_or(1.0);
    let monitors = window.available_monitors().unwrap_or_default();
    let monitor = monitors
        .into_iter()
        .find(|monitor| {
            let area = monitor.work_area();
            let left = area.position.x as f64;
            let top = area.position.y as f64;
            cursor.x >= left
                && cursor.x < left + area.size.width as f64
                && cursor.y >= top
                && cursor.y < top + area.size.height as f64
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let area = monitor.work_area();
    let left = area.position.x as i32;
    let top = area.position.y as i32;
    let right = left + area.size.width as i32;
    let bottom = top + area.size.height as i32;
    let gap = (10.0 * scale) as i32;
    let x = cursor.x as i32 - size.width as i32 / 2;
    let mut y = cursor.y as i32 - size.height as i32 - gap;
    if y < top {
        y = cursor.y as i32 + (18.0 * scale) as i32;
    }
    let y = y.clamp(top, (bottom - size.height as i32).max(top));
    let x = x.clamp(left, (right - size.width as i32).max(left));
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|error| format!("E_TOOLTIP: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Under the cap, on the same chip: the label stays while the pointer rests
    /// there, which is the whole reason the old 6 s timer went away.
    #[test]
    fn a_label_follows_the_chip_under_the_pointer() {
        assert!(survives("rog", Some("rog"), 0));
        assert!(survives("rog", Some("rog"), 1_000));
        assert!(survives("rog", Some("rog"), MAX_VISIBLE_MS - 1));
    }

    /// Off that chip, or off every chip, or Windows cannot report the pointer:
    /// the label is retired on the next tick. Nothing here needs a mouse event.
    #[test]
    fn a_label_retires_when_its_chip_is_no_longer_under_the_pointer() {
        assert!(!survives("rog", None, WATCHDOG_TICK.as_millis() as u64));
        assert!(!survives(
            "rog",
            Some("xiberia"),
            WATCHDOG_TICK.as_millis() as u64
        ));
    }

    /// The cap fires on the same chip too. That is the guarantee a label can
    /// never be permanent, even when the hook that would report a mouse move has
    /// been dropped by Windows.
    #[test]
    fn the_safety_cap_retires_even_a_resting_pointer() {
        assert!(!survives("rog", Some("rog"), MAX_VISIBLE_MS));
        assert!(!survives("rog", Some("rog"), MAX_VISIBLE_MS + 3_600_000));
    }

    /// A repeat show for the same chip, words and state is a no-op: it must not
    /// restart the clock, because a reset clock is what used to keep the label
    /// alive for as long as the page kept re-reporting its hits.
    #[test]
    fn a_repeat_show_is_recognised() {
        let up = Some(("rog", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(is_repeat(up, "rog", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(!is_repeat(up, "rog", "ROG 战刃 3 AP · 97%", "ok"));
        assert!(!is_repeat(up, "rog", "ROG 战刃 3 AP · 98%", "charging"));
        assert!(!is_repeat(up, "xiberia", "ROG 战刃 3 AP · 98%", "ok"));
        assert!(!is_repeat(None, "rog", "ROG 战刃 3 AP · 98%", "ok"));
    }

    /// A level update on the chip that is already up is one appearance, not a
    /// new one, so the cap still expires it.
    #[test]
    fn a_level_update_on_the_same_chip_keeps_the_appearance() {
        assert!(same_chip(Some("rog"), "rog"));
        assert!(!is_repeat(
            Some(("rog", "ROG 战刃 3 AP · 98%", "ok")),
            "rog",
            "ROG 战刃 3 AP · 97%",
            "ok"
        ));
        assert!(!same_chip(Some("rog"), "xiberia"));
        assert!(!same_chip(None, "rog"));
    }

    /// The tick has to be far below the cap, or a label would sit there long
    /// after it stopped being true.
    #[test]
    fn the_watchdog_ticks_far_faster_than_the_cap() {
        assert!(WATCHDOG_TICK.as_millis() as u64 * 50 < MAX_VISIBLE_MS);
    }
}
