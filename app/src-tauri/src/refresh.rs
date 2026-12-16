//! The read timer: one clock for the whole app.
//!
//! On 0.6.0 `refreshMin` was a stored preference that **nothing read**. The only
//! reads were the startup scan and a manual 立即刷新, which is exactly the report
//! "the vendor app already shows a lower level, VOV still shows the old one until
//! I press refresh" — and it is also why charging never appeared: the six-state
//! machine needs a second sample a minute later, and a second sample never came.
//!
//! This module owns the only timer. It wakes on `refreshMin`, leans on
//! `chargeBoost` while a device is on power (the minute a level moves fastest),
//! backs off while everything is asleep, and re-plans itself the moment a
//! preference or a manual read touches the clock.

use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::AppState;

/// Bumped by every reconfigure so a sleeping loop re-plans immediately. The
/// generation lives under one mutex with its condvar: a wake-up can never slip
/// through the gap between "check the generation" and "go to sleep", and the
/// loop sleeps until its real deadline instead of polling once a second.
static WAKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();

fn wake() -> &'static (Mutex<u64>, Condvar) {
    WAKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

fn current_generation() -> u64 {
    match wake().0.lock() {
        Ok(generation) => *generation,
        Err(poisoned) => *poisoned.into_inner(),
    }
}

fn bump_generation() {
    {
        let (lock, condvar) = wake();
        let mut generation = match lock.lock() {
            Ok(generation) => generation,
            Err(poisoned) => poisoned.into_inner(),
        };
        *generation = generation.wrapping_add(1);
        condvar.notify_all();
    }
}
/// When the loop last finished a read. Seeded at startup so the first wait
/// starts from "just read" instead of firing a second scan on top of the
/// startup one.
static LAST: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();

fn last() -> &'static Mutex<Option<Instant>> {
    LAST.get_or_init(|| Mutex::new(None))
}

fn mark_now() {
    if let Ok(mut slot) = last().lock() {
        *slot = Some(Instant::now());
    }
}

/// Start the loop. Idempotent: the shell calls it once from `setup`.
pub fn start(app: &AppHandle) {
    if STARTED.set(()).is_err() {
        return;
    }
    let handle = app.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("vov-refresh-clock".into())
        .spawn(move || {
            mark_now();
            loop {
                let generation = current_generation();
                let wait = wait_for(&handle);
                if !sleep_interruptible(wait, generation) {
                    continue;
                }
                read_once(&handle);
            }
        })
    {
        eprintln!("E_REFRESH: timer thread failed to start: {error}");
    }
}

/// A preference that changes the cadence (or a manual read) calls this: the
/// sleeping loop wakes, recomputes and either reads now or waits the new span.
pub fn reconfigure() {
    bump_generation();
}

/// Called after a read that did not come from this loop (立即刷新, the tray menu,
/// a probe): the next tick is measured from now, not from the previous one.
pub fn mark_read() {
    mark_now();
    bump_generation();
}

fn read_once(app: &AppHandle) {
    // Full-screen game / presentation: the user asked VOV to stay out of the
    // way, so this tick reads nothing and the clock is not reset. The loop wakes
    // again in a few seconds to notice the exit, then reads once and lets the
    // notification engine deliver everything that was queued meanwhile.
    if crate::notify::read_is_deferred(app) {
        return;
    }
    // A protocol read can wait on a sleeping device; nothing here touches the UI
    // thread, and the store lock is only taken after the scan is done.
    if let Err(error) = crate::probe::refresh_tick(app) {
        eprintln!("E_REFRESH: {error}");
    }
    mark_now();
}

fn wait_for(app: &AppHandle) -> Duration {
    // Deferred or holding an alert: short wake-ups, no scan until the foreground
    // stops being a full-screen app.
    if crate::notify::read_is_deferred(app) || crate::notify::has_pending() {
        return crate::notify::deferred_wake();
    }
    let target = Duration::from_secs(interval_secs(app));
    let elapsed = last()
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .map(|at| at.elapsed())
        .unwrap_or(Duration::ZERO);
    target.saturating_sub(elapsed)
}

/// How long the next read should wait, from the live preferences.
fn interval_secs(app: &AppHandle) -> u64 {
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else {
        return 300;
    };
    let snapshot = match store.snapshot() {
        Ok(snapshot) => snapshot,
        Err(_) => return 300,
    };
    drop(store);

    let minutes = snapshot.prefs.refresh_min.clamp(1, 60) as u64;
    let mut secs = minutes * 60;

    let charging = snapshot
        .devices
        .iter()
        .any(|view| matches!(view.state.as_str(), "charging" | "fullOnPower"));
    if snapshot.prefs.charge_boost && charging {
        // On power the level is a moving target, and a docked device can answer
        // in seconds; one minute keeps the row honest without a busy loop.
        secs = secs.min(60);
    } else if snapshot.prefs.sleep_backoff
        && !snapshot.devices.is_empty()
        && snapshot
            .devices
            .iter()
            .all(|view| matches!(view.state.as_str(), "asleep" | "unknown" | "offline"))
    {
        // Nothing is answering: twice the interval, capped at an hour, so an
        // idle machine stays at zero frames.
        secs = (secs * 2).min(3600);
    }
    secs
}

/// Sleep until the deadline, but give up early when the cadence changed.
///
/// Waits on the condvar for the whole remaining span: zero wake-ups while the
/// timer counts down. A reconfigure bumps the generation under the same mutex,
/// so the wake-up cannot be lost between the check and the wait.
fn sleep_interruptible(wait: Duration, generation: u64) -> bool {
    let (lock, condvar) = wake();
    let mut current = match lock.lock() {
        Ok(current) => current,
        Err(poisoned) => poisoned.into_inner(),
    };
    if *current != generation {
        return false;
    }
    let deadline = Instant::now() + wait;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline.saturating_duration_since(now);
        let (next, _) = match condvar.wait_timeout(current, remaining) {
            Ok(pair) => pair,
            Err(poisoned) => poisoned.into_inner(),
        };
        current = next;
        if *current != generation {
            return false;
        }
    }
}