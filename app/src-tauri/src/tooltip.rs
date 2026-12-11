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
const RECONCILE_TICK: Duration = Duration::from_millis(500);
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
/// inside `show` and by the reconcile pass.
static STAMP: AtomicU64 = AtomicU64::new(0);
/// True while the reconcile thread runs. It is started once per process and
/// does nothing at all while no band surface is registered, so an app whose band
/// was torn down pays one lock and an `is_empty` per tick.
static RECONCILING: AtomicBool = AtomicBool::new(false);
/// True while one reconcile job is queued on the event loop. A busy loop must
/// not turn every tick into another copy of the same decision.
static PENDING: AtomicBool = AtomicBool::new(false);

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

/// What the reconcile pass needs from the state: which chip, what is on screen
/// and how long it has been up. Copied out under the lock so the poll never
/// holds it.
struct Showing {
    id: String,
    text: String,
    state: String,
    since: Instant,
    stamp: u64,
}

fn showing() -> Option<Showing> {
    let state = visible();
    state.as_ref().map(|current| Showing {
        id: current.id.clone(),
        text: current.text.clone(),
        state: current.state.clone(),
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

/// Build the label window.
///
/// Call this only from inside a window job (`uiop::defer_named`), which already
/// holds the process-wide gate. It must not take the gate itself: the gate is
/// not re-entrant, so a job that also asked for it would be refused by itself
/// and the window would never be built. That is exactly how the hover label
/// disappeared between 0.9.2.3.8 and 0.9.3.0 — every attempt failed with
/// "another window operation is in flight" while the job holding the gate was
/// the one asking.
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
        crate::uiop::defer_named(app, "tooltip-ensure", 0, |app| {
            if let Err(error) = ensure(app) {
                eprintln!("{error}");
            }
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
    // The hover label sits on the taskbar, so it follows the *taskbar's* theme
    // (SystemUsesLightTheme), not the app theme that CSS's prefers-color-scheme
    // reports. The two can disagree — a dark app on a light taskbar is a normal
    // Windows combination — and a white label over a white bar is the case this
    // avoids.
    let theme = if crate::theme::system_uses_light() { "light" } else { "dark" };
    let _ = window.emit(
        "vov://tooltip-text",
        serde_json::json!({ "text": text, "state": state, "theme": theme }),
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
        // "full" is a real device state, not a missing one: leaving it out made
        // a headset at 100 % paint the neutral grey dot next to "满电", which
        // reads as "unknown" even though the row knew the answer.
        "ok" | "low" | "charging" | "full" | "asleep" | "unknown" => state,
        _ => "",
    };
    let _ = window.eval(format!(
        "(function(){{document.body.dataset.theme='{theme}';var t=document.getElementById('text');if(t)t.textContent={text_json};var d=document.getElementById('dot');if(d)d.className='d {state_class}';}})()"
    ));
    // A hide that landed while the window was being positioned and shown must
    // win: the label may only be on screen while the recorded appearance is
    // still this one. A newer appearance owns the window itself, so that case is
    // left alone instead of hiding the label the newer show just painted.
    // Retiring belongs to [reconcile], which is already running: it re-checks
    // this appearance on its next pass. All that is owed here is the case where
    // a hide landed while this window was being positioned and shown.
    if owner_stamp() != Some(stamp) {
        let _ = window.hide();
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

/// Make the label agree with the chip under the pointer, once.
///
/// This is the only place that decides "no label should be up", and it is a
/// level test: it needs no event, so it repairs every way an edge-driven path
/// can lose a step — a hook Windows dropped, a band rebuilt under a resting
/// pointer, a label window that was still being created when the pointer
/// arrived, and a pointer that was already on a chip when VOV started (no
/// crossing ever happened, so no show was ever requested).
pub fn reconcile(app: &AppHandle) {
    // Deciding is lock-and-pointer work, so it stays on this thread; every window
    // call belongs to the event loop, exactly as on the hook path. A pass that
    // found nothing to change posts nothing at all.
    let surface = crate::taskbar::has_surface();
    let under = if surface {
        crate::taskbar::hover_target()
    } else {
        None
    };
    // `VOV_DEBUG_HOVER=1` writes one line a second to %LOCALAPPDATA%\VOV\hover.log
    // so a hover that produces nothing can be told apart from a hit test that
    // finds no chip. Off by default: an always-on log is a disk write per tick.
    if std::env::var_os("VOV_DEBUG_HOVER").is_some() {
        debug_hover(surface, under.as_ref());
    }
    let (action, stamp) = decide(showing(), under.as_ref());
    let Some(action) = action else { return };
    if let Some(stamp) = stamp {
        // Re-check on the event loop as well: a newer appearance may own the
        // window by the time this job runs.
        if owner_stamp() != Some(stamp) {
            return;
        }
    }
    // One job in flight is enough. Without this a busy event loop would queue a
    // copy of the same decision on every tick, and every one of them would be a
    // no-op by the time it ran.
    if PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        PENDING.store(false, Ordering::SeqCst);
        match action {
            Action::Hide => hide(&app),
            Action::Show(id, tip, state, x, y) => {
                let _ = show(&app, &id, &tip, &state, Some((x, y)));
            }
        }
    });
}

/// Append one line to the hover log. Only called when `VOV_DEBUG_HOVER` is set,
/// by the debug pass and by the page's own trace command.
pub fn trace(message: &str) {
    use std::io::Write;
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("hover.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} page: {message}", crate::taskbar::now_ms());
    }
}

/// One line a second about what this pass saw. A developer hook, not telemetry:
/// it only runs when the environment asks for it and it never leaves the machine.
fn debug_hover(surface: bool, under: Option<&(String, String, String, i32, i32)>) {
    use std::io::Write;
    use std::sync::atomic::AtomicI64;
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = crate::taskbar::now_ms();
    // Only the pass that actually writes moves the clock. Storing on every call
    // would make the difference always one tick and the log would never appear
    // again after its first line.
    if now - LAST.load(Ordering::Relaxed) < 1000 {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    let path = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("VOV")
        .join("hover.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    let under = under
        .map(|(id, _, _, x, y)| format!("{id}@{x},{y}"))
        .unwrap_or_else(|| "-".to_string());
    let shown = showing().map(|s| s.id).unwrap_or_else(|| "-".to_string());
    let (bands, rects) = crate::taskbar::hit_counts();
    let _ = writeln!(
        file,
        "{now} surface={surface} bands={bands} rects={rects} under={under} shown={shown}"
    );
}

/// What a reconcile pass decided to do, if anything.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    Hide,
    Show(String, String, String, i32, i32),
}

/// The decision, pure: what the label and the pointer say about each other.
///
/// Split out so the whole rule can be tested without a window, a pointer, a chip
/// or an event loop — the three failures this thread exists for all come out of
/// this one table, not out of Windows.
fn decide(
    shown: Option<Showing>,
    under: Option<&(String, String, String, i32, i32)>,
) -> (Option<Action>, Option<u64>) {
    match (shown, under) {
        (None, None) => (None, None),
        // No label yet, but the pointer is on a chip: show it. This is the case a
        // crossing-only design loses — the pointer was already resting there.
        (None, Some((id, tip, state, x, y))) => (
            Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
            None,
        ),
        (Some(current), Some((id, tip, state, x, y))) => {
            let age = current.since.elapsed().as_millis() as u64;
            if !survives(&current.id, Some(id), age) {
                // Two different reasons, two different answers: the cap is a
                // retire (the next pass shows the chip again), while a pointer
                // that moved to another chip is a repaint for that chip.
                return if age >= MAX_VISIBLE_MS {
                    (Some(Action::Hide), Some(current.stamp))
                } else {
                    (
                        Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
                        Some(current.stamp),
                    )
                };
            }
            if current.text != *tip || current.state != *state {
                return (
                    Some(Action::Show(id.clone(), tip.clone(), state.clone(), *x, *y)),
                    Some(current.stamp),
                );
            }
            (None, None)
        }
        (Some(current), None) => (Some(Action::Hide), Some(current.stamp)),
    }
}

/// Start the one reconcile thread. Idempotent, cheap to call from setup: the
/// thread belongs to the process, not to a band generation.
pub fn start(app: &AppHandle) {
    if RECONCILING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(RECONCILE_TICK);
        reconcile(&app);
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
    // The label sits just above the chip. 10 logical px left a visible band of
    // empty wallpaper under the pill at 150 % scaling; 2 px keeps it off the
    // taskbar edge without that gap (user-marked red line in the 2026-12-11
    // screenshot).
    let gap = (2.0 * scale) as i32;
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
        assert!(!survives("rog", None, RECONCILE_TICK.as_millis() as u64));
        assert!(!survives(
            "rog",
            Some("xiberia"),
            RECONCILE_TICK.as_millis() as u64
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

    /// The pass has to be far below the cap, or a label would sit there long
    /// after it stopped being true.
    #[test]
    fn the_reconcile_tick_is_far_below_the_cap() {
        assert!(RECONCILE_TICK.as_millis() as u64 * 50 < MAX_VISIBLE_MS);
    }

    // ---- the reconcile table --------------------------------------------

    fn showing_now(id: &str, text: &str, state: &str, age_ms: u64) -> Showing {
        Showing {
            id: id.to_string(),
            text: text.to_string(),
            state: state.to_string(),
            since: Instant::now() - Duration::from_millis(age_ms),
            stamp: 7,
        }
    }

    fn chip(id: &str, text: &str, state: &str) -> (String, String, String, i32, i32) {
        (id.to_string(), text.to_string(), state.to_string(), 100, 900)
    }

    /// The failure the user hit: the pointer is already resting on a chip and no
    /// label is up. Nothing crossed, so a crossing-only design never asks; the
    /// reconcile table has to answer "show" every time until the label is there.
    #[test]
    fn a_pointer_already_on_a_chip_still_gets_a_label() {
        let under = chip("rog", "ROG 战刃 3 AP · 98% · 正常", "ok");
        let (action, _) = decide(None, Some(&under));
        assert!(matches!(action, Some(Action::Show(..))), "a resting pointer shows");
    }

    /// Off every chip: whatever is up comes down, with no mouse event involved.
    #[test]
    fn a_pointer_off_every_chip_takes_the_label_down() {
        let (action, stamp) = decide(Some(showing_now("rog", "x", "ok", 500)), None);
        assert_eq!(action, Some(Action::Hide));
        assert_eq!(stamp, Some(7));
    }

    /// Crossing into another chip repaints, and the new words on the same chip do
    /// too; identical words are not a reason to touch the window again.
    #[test]
    fn only_a_real_change_repaints() {
        let up = Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500));
        let same = chip("rog", "ROG · 98% · 正常", "ok");
        assert_eq!(decide(up, Some(&same)).0, None);

        let other = chip("xiberia", "T7 GT · 78% · 正常", "ok");
        assert!(matches!(
            decide(Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500)), Some(&other)).0,
            Some(Action::Show(..))
        ));

        let moved = chip("rog", "ROG · 97% · 正常", "ok");
        assert!(matches!(
            decide(Some(showing_now("rog", "ROG · 98% · 正常", "ok", 500)), Some(&moved)).0,
            Some(Action::Show(..))
        ));
    }

    /// The cap is enforced by the same pass, so a dropped hook cannot leave a
    /// label up for the rest of the session.
    #[test]
    fn the_cap_is_enforced_by_the_pass_itself() {
        let up = Some(showing_now("rog", "ROG · 98% · 正常", "ok", MAX_VISIBLE_MS));
        let under = chip("rog", "ROG · 98% · 正常", "ok");
        assert_eq!(decide(up, Some(&under)).0, Some(Action::Hide));
    }
}