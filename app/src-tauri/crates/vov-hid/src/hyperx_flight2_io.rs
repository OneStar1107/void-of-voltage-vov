//! Passive HyperX Cloud Flight 2 input reader — read-only handle, zero commands.
//!
//! Windows queues pushed reports on an open HID handle and drops them when the
//! handle is closed or its ring overflows. This dongle emits a ~70 Hz 45 02
//! heartbeat, so a poll-only reader is not enough: one persistent read-only
//! handle per collection is owned by a bounded background drain loop. Every
//! queued frame is discarded or folded into the passive state machine; only the
//! initial link open and input reads are ever used.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use vov_core::protocols::hyperx_flight2::{self as f2, Change};
use vov_core::protocols::Reading;

use crate::hid;

const TAG: &str = "E_HYPERX_FLIGHT2: ";
/// First observation waits briefly for a state frame; heartbeats do not count.
pub const FIRST_LISTEN_MS: u64 = 120;
const READ_TIMEOUT_MS: u32 = 250;
const DRAIN_TIMEOUT_MS: u32 = 1;
const MAX_DRAIN: usize = 256;
const MAX_FAST_ERRORS: u32 = 10;
const STALE_AFTER: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub reading: Reading,
    /// Wall-clock time of the last battery-level push; charge-only events do
    /// not move it, so an old measurement is not republished as a fresh one.
    pub measured_at_ms: Option<u64>,
}

#[derive(Default)]
struct Shared {
    state: f2::State,
    measured_at_ms: Option<u64>,
    error: Option<String>,
}

struct Slot {
    stop: AtomicBool,
    alive: AtomicBool,
    last_seen: Mutex<Instant>,
    shared: Mutex<Shared>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Slot>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Slot>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u64 {
    vov_core::rules::now_millis().max(0) as u64
}

/// Fold one frame into the shared state and record when a level was measured.
fn ingest(shared: &Mutex<Shared>, frame: &[u8], at_ms: u64) -> Change {
    let mut guard = lock(shared);
    let change = guard.state.apply(frame);
    match change {
        Change::Level => guard.measured_at_ms = Some(at_ms),
        Change::Power(false) => guard.measured_at_ms = None,
        _ => {}
    }
    change
}

/// Consume already-queued input reports up to `limit`. Non-blocking reads are
/// supplied by the caller so a burst of heartbeats can be drained in one pass.
fn drain_queued<R, I>(mut read: R, mut ingest_frame: I, limit: usize) -> usize
where
    R: FnMut() -> Option<Vec<u8>>,
    I: FnMut(&[u8]),
{
    let mut consumed = 0usize;
    while consumed < limit {
        let Some(frame) = read() else { break };
        consumed += 1;
        ingest_frame(&frame);
    }
    consumed
}

fn reader_loop(slot: Arc<Slot>, device: hid::Device, read_len: usize) {
    let mut fast_errors = 0u32;
    while !slot.stop.load(Ordering::Relaxed) && lock(&slot.last_seen).elapsed() < STALE_AFTER {
        match device.read_report(read_len, READ_TIMEOUT_MS) {
            Ok(frame) => {
                fast_errors = 0;
                let at_ms = now_ms();
                let _ = ingest(&slot.shared, &frame, at_ms);
                // Drain any backlog without waiting, so a scheduling pause cannot
                // let the 70 Hz heartbeat flood the Windows input ring.
                let _ = drain_queued(
                    || device.read_report(read_len, DRAIN_TIMEOUT_MS).ok(),
                    |next| {
                        let _ = ingest(&slot.shared, next, now_ms());
                    },
                    MAX_DRAIN,
                );
            }
            Err(error) => {
                if error.contains("did not answer") {
                    fast_errors = 0;
                    continue;
                }
                fast_errors += 1;
                if fast_errors >= MAX_FAST_ERRORS {
                    lock(&slot.shared).error = Some(format!("{TAG}{error}"));
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    slot.alive.store(false, Ordering::Relaxed);
}

fn ensure_slot(info: &hid::DeviceInfo) -> Result<(Arc<Slot>, bool), String> {
    let mut entries = lock(registry());
    if let Some(existing) = entries.get(&info.path).cloned() {
        if existing.alive.load(Ordering::Relaxed) {
            *lock(&existing.last_seen) = Instant::now();
            return Ok((existing, false));
        }
    }
    entries.remove(&info.path);
    let device = hid::open_read(&info.path).map_err(|error| format!("{TAG}{error}"))?;
    let slot = Arc::new(Slot {
        stop: AtomicBool::new(false),
        alive: AtomicBool::new(true),
        last_seen: Mutex::new(Instant::now()),
        shared: Mutex::new(Shared::default()),
    });
    entries.insert(info.path.clone(), slot.clone());
    drop(entries);
    let read_len = (info.input_len as usize).max(f2::REPORT_LEN);
    let worker = slot.clone();
    let path = info.path.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("vov-hyperx-flight2".to_string())
        .spawn(move || reader_loop(worker, device, read_len))
    {
        slot.stop.store(true, Ordering::Relaxed);
        slot.alive.store(false, Ordering::Relaxed);
        lock(registry()).remove(&path);
        return Err(format!("{TAG}cannot start read-only listener: {error}"));
    }
    Ok((slot, true))
}

fn snapshot(slot: &Slot) -> Result<Option<Observation>, String> {
    let shared = lock(&slot.shared);
    if let Some(error) = &shared.error {
        return Err(error.clone());
    }
    Ok(shared.state.reading().map(|reading| Observation {
        reading,
        measured_at_ms: shared.measured_at_ms,
    }))
}

/// Observe one gated Cloud Flight 2 collection. The first call starts the
/// persistent read-only drain thread and waits at most FIRST_LISTEN_MS for a
/// real state frame; later calls reuse it and return the reconstructed state.
/// A silent receiver (no level frame yet) is Ok(None), never an invented value.
pub fn observe(info: &hid::DeviceInfo) -> Result<Option<Observation>, String> {
    if !f2::eligible(info.vid, info.pid, info.usage_page, info.usage, info.input_len) {
        return Err(format!(
            "{TAG}not the FF90:FF00 vendor collection with a 64-byte input report"
        ));
    }
    let (slot, created) = ensure_slot(info)?;
    if created {
        let deadline = Instant::now() + Duration::from_millis(FIRST_LISTEN_MS);
        loop {
            if let Some(observation) = snapshot(&slot)? {
                return Ok(Some(observation));
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    snapshot(&slot)
}

/// Stop listener threads for collections that disappeared from enumeration.
pub fn reap<'a>(present: impl IntoIterator<Item = &'a str>) {
    let present: HashSet<&str> = present.into_iter().collect();
    let mut entries = lock(registry());
    entries.retain(|path, slot| {
        let keep = present.contains(path.as_str());
        if !keep {
            slot.stop.store(true, Ordering::Relaxed);
        }
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heartbeat(seq: u8) -> Vec<u8> {
        let mut frame = vec![0u8; 64];
        frame[0] = 0x45;
        frame[1] = 0x02;
        frame[2] = seq;
        frame
    }

    #[test]
    fn drain_queued_consumes_a_full_heartbeat_burst_and_applies_real_state() {
        let mut frames: Vec<Vec<u8>> = (0..230).map(heartbeat).collect();
        let mut level = vec![0u8; 64];
        level[0] = 0xFB;
        level[1] = 0x13;
        level[2] = 0x00;
        level[3] = 73;
        frames.push(level);
        frames.push(vec![0xFB, 0x09, 0x01]);
        frames.extend((0..24).map(heartbeat));
        assert_eq!(frames.len(), 256);

        let shared = Mutex::new(Shared::default());
        let consumed = drain_queued(
            || { if frames.is_empty() { None } else { Some(frames.remove(0)) } },
            |frame| { let _ = ingest(&shared, frame, 1_234); },
            MAX_DRAIN,
        );
        assert_eq!(consumed, 256, "one drain pass clears a 70 Hz backlog of 256 reports");
        let reading = lock(&shared).state.reading().expect("real state frame survived the burst");
        assert_eq!(reading.battery, 73);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(lock(&shared).measured_at_ms, Some(1_234));
    }

    #[test]
    fn drain_queued_is_bounded_when_reports_keep_arriving() {
        let mut calls = 0usize;
        let shared = Mutex::new(Shared::default());
        let consumed = drain_queued(
            || { calls += 1; Some(heartbeat(0)) },
            |frame| { let _ = ingest(&shared, frame, 999); },
            MAX_DRAIN,
        );
        assert_eq!(consumed, MAX_DRAIN);
        assert_eq!(calls, MAX_DRAIN);
    }

    #[test]
    fn only_a_level_frame_updates_the_measurement_timestamp() {
        let shared = Mutex::new(Shared::default());
        assert_eq!(ingest(&shared, &heartbeat(1), 111), Change::Heartbeat);
        assert_eq!(lock(&shared).measured_at_ms, None);
        let level = [0xFB, 0x13, 0x00, 91];
        assert_eq!(ingest(&shared, &level, 222), Change::Level);
        assert_eq!(lock(&shared).measured_at_ms, Some(222));
        assert_eq!(ingest(&shared, &[0xFB, 0x09, 0x01], 333), Change::Charging(true));
        assert_eq!(lock(&shared).measured_at_ms, Some(222), "charge push is not a new level sample");
        assert_eq!(ingest(&shared, &[0xFB, 0x0A, 0x00], 444), Change::Power(false));
        assert_eq!(lock(&shared).measured_at_ms, None);
        assert!(lock(&shared).state.reading().is_none());
    }

    #[test]
    fn a_wrong_collection_is_rejected_before_any_open() {
        let mut info = hid::DeviceInfo::default();
        info.vid = f2::VID;
        info.pid = f2::PID;
        info.usage_page = f2::PAGE;
        info.usage = f2::USAGE;
        info.input_len = f2::REPORT_LEN as u16 - 1;
        info.path = r"\\?\hid#vid_03f0&pid_0ac1#missing".to_string();
        let error = observe(&info).expect_err("short report must not open");
        assert!(error.contains("FF90:FF00"));
    }

    #[test]
    fn the_passive_reader_has_no_write_api_and_has_a_persistent_drain_loop() {
        // The needles are assembled at run time so this test's source is not itself a match.
        let source = include_str!("hyperx_flight2_io.rs");
        let forbidden: [&[&str]; 6] = [
            &["write", "report"],
            &["set", "feature"],
            &["set", "output", "report"],
            &["set", "output"],
            &["get", "feature"],
            &["write", "file"],
        ];
        for parts in forbidden {
            let needle = parts.join("_");
            assert!(!source.contains(&needle), "hyperx_flight2_io.rs must stay read-only; found {needle}");
        }
        assert!(source.contains("hid::open_read("), "the passive reader uses the read-only handle");
        assert!(source.contains("thread::Builder::new()"), "one background drain thread is started");
        assert!(source.contains("drain_queued("), "queued frames are drained without waiting");
        assert!(source.contains("DRAIN_TIMEOUT_MS"), "the queue drain is non-blocking");
        assert!(source.contains("FIRST_LISTEN_MS"), "the bounded first listen is present");
    }
}
