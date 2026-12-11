//! One window operation at a time.
//!
//! WebView2 creates and tears down a window asynchronously and, while it waits,
//! the event loop runs a nested message pump. Any task that was posted to the
//! loop can therefore execute inside another window being created. On
//! 2026-12-12 that is exactly what wedged the UI thread for good: a skin write
//! posted "build the AURORA panel", and the settings window's reconcile task ran
//! inside that build's pump, closed the settings WebView2 in the middle of the
//! creation, and neither COM call ever came back. The app stopped answering
//! clicks, the tray included, and only Task Manager could end it.
//!
//! This module makes that ordering impossible: every create and every close runs
//! as a job that holds one process-wide permit, and a job that finds the permit
//! taken re-posts itself instead of running. Jobs are also the place where a
//! stalled call is visible (stall_ms), so the watchdog can end a process whose
//! UI thread is stuck inside WebView2 even while that nested pump keeps
//! answering pings.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tauri::AppHandle;

static BUSY: AtomicBool = AtomicBool::new(false);
/// Wall clock of the running job, or 0 when the gate is free.
static OP_STARTED_MS: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) struct Permit;

impl Drop for Permit {
    fn drop(&mut self) {
        OP_STARTED_MS.store(0, Ordering::SeqCst);
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// Take the window gate, or report that another window operation holds it.
pub(crate) fn enter() -> Option<Permit> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return None;
    }
    OP_STARTED_MS.store(now_ms(), Ordering::SeqCst);
    Some(Permit)
}

pub(crate) fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// Milliseconds the operation in flight has been running, or 0 when the gate is
/// free. A creation that takes seconds is normal on a cold start; one that takes
/// tens of seconds is the hang this module exists to make visible.
pub(crate) fn stall_ms() -> u64 {
    let started = OP_STARTED_MS.load(Ordering::SeqCst);
    if started == 0 {
        return 0;
    }
    now_ms().saturating_sub(started)
}

/// Run the job on the event loop, once no other window operation is in flight.
pub(crate) fn defer(app: &AppHandle, delay_ms: u64, job: impl FnOnce(&AppHandle) + Send + 'static) {
    defer_named(app, "window-op", delay_ms, job)
}

/// The same with a name, so a stall names the operation the owner waited on.
pub(crate) fn defer_named(
    app: &AppHandle,
    name: &str,
    delay_ms: u64,
    job: impl FnOnce(&AppHandle) + Send + 'static,
) {
    schedule(app.clone(), name.to_string(), delay_ms, Box::new(job), 0);
}

type Job = Box<dyn FnOnce(&AppHandle) + Send + 'static>;

fn schedule(app: AppHandle, name: String, delay_ms: u64, job: Job, attempt: u32) {
    /* A minute of retries is far longer than any legitimate WebView2 operation:
       a window still being created after that is the hang, not a slow build.
       Dropping the job leaves a logged trace instead of a queue that grows
       forever behind a stuck gate. */
    if attempt > 600 {
        eprintln!("E_UIOP: {name}: the window gate stayed busy for more than a minute; dropping it");
        return;
    }
    std::thread::spawn(move || {
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        let mut job = Some(job);
        let retry_app = app.clone();
        let retry_name = name.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(run) = job.take() else { return };
            match enter() {
                Some(_permit) => run(&retry_app),
                None => schedule(retry_app, retry_name, 120, run, attempt + 1),
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::{busy, enter, stall_ms};

    /* The gate is the whole fix for the 2026-12-12 freeze: a second window
       operation must be refused while one is running, not queued behind it in
       the same pump. */
    #[test]
    fn a_second_window_operation_is_refused_while_one_runs() {
        assert!(!busy());
        let first = enter().expect("the gate starts free");
        assert!(busy(), "the running operation owns the gate");
        assert!(enter().is_none(), "a nested operation must not enter");
        assert!(stall_ms() < 60_000);
        drop(first);
        assert!(!busy(), "the gate is released with the permit");
        assert_eq!(stall_ms(), 0);
        assert!(enter().is_some(), "the next operation may run");
    }
}
