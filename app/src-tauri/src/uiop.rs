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

    /// Every defer_named(..) call body in one source file.
    ///
    /// The gate is not re-entrant, so a job that calls a builder taking the gate
    /// again is always refused by itself. That is not hypothetical: the hover label
    /// window was never created between 0.9.2.3.8 and 0.9.3.0 because the startup
    /// job and show()s retry both called tooltip::ensure from inside a job. The
    /// shapes below are checked so the same mistake cannot come back unnoticed.
    fn deferred_bodies(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        for (start, _) in text.match_indices("defer_named(") {
            let Some(open) = text[start..].find('(').map(|offset| start + offset) else {
                continue;
            };
            let mut depth = 0i32;
            for (offset, ch) in text[open..].char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            out.push(&text[start..open + offset + 1]);
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// Function bodies that take the window gate, by name.
    ///
    /// Derived from the source rather than listed by hand: a builder that starts
    /// taking the gate becomes gated here on its own, so the check below cannot
    /// go stale the way a hard-coded name list would.
    fn gated_functions(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0usize;
        while let Some(found) = text[at..].find("fn ") {
            let start = at + found;
            let after = start + 3;
            let Some(open_paren_rel) = text[after..].find('(') else { break };
            let name = text[after..after + open_paren_rel].trim();
            let open_paren = after + open_paren_rel;
            // Signature may contain parentheses (none do today, but balance it).
            let mut depth = 0i32;
            let mut open_brace = None;
            for (offset, ch) in text[open_paren..].char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    '{' if depth == 0 => {
                        open_brace = Some(open_paren + offset);
                        break;
                    }
                    _ => {}
                }
            }
            let Some(open_brace) = open_brace else { break };
            let mut depth = 0i32;
            let mut end_brace = None;
            for (offset, ch) in text[open_brace..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end_brace = Some(open_brace + offset);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(end_brace) = end_brace else { break };
            let body = &text[open_brace..=end_brace];
            if body.contains("uiop::enter(") && !name.is_empty() && !name.contains(' ') {
                out.push(name.to_string());
            }
            at = end_brace + 1;
        }
        out
    }

    #[test]
    fn a_window_job_never_calls_a_gate_taking_builder() {
        let sources: [(&str, &str); 7] = [
            ("lib.rs", include_str!("lib.rs")),
            ("tooltip.rs", include_str!("tooltip.rs")),
            ("panel.rs", include_str!("panel.rs")),
            ("widget.rs", include_str!("widget.rs")),
            ("menu.rs", include_str!("menu.rs")),
            ("taskbar.rs", include_str!("taskbar.rs")),
            ("commands.rs", include_str!("commands.rs")),
        ];
        let mut gated: Vec<String> = Vec::new();
        for (_, text) in sources {
            for name in gated_functions(text) {
                if !gated.contains(&name) {
                    gated.push(name);
                }
            }
        }
        // The gate is real: setup/teardown take it, so the check is not vacuous.
        assert!(gated.iter().any(|name| name == "setup"), "setup should be gated");
        assert!(gated.iter().any(|name| name == "teardown"), "teardown should be gated");

        for (name, text) in sources {
            for body in deferred_bodies(text) {
                for call in &gated {
                    let needle = format!("::{call}(");
                    assert!(
                        !body.contains(&needle),
                        "{name}: a deferred window job calls {call}, which takes the gate again; the job already holds it, so use the *_locked variant:\n{body}"
                    );
                }
            }
        }
    }
}