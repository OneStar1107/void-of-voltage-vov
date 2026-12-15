//! Rapoo 24AE passive input readers — zero writes.
//!
//! The three Rapoo families in `vov_core::protocols::rapoo` only push input
//! reports; there is no request to send. The reference implementation keeps
//! its handle open between polls because Windows queues reports for an open
//! handle and drops them when it is closed. We do the same: one read-only
//! handle per collection lives in a process-wide cache, every poll drains the
//! queue and keeps the newest valid reading, and the first open listens for at
//! most 1500 ms for a heartbeat. Handles are closed when the collection is no
//! longer enumerated (reap) or when the path's family changed.
//!
//! Zero-write proof: the handle is opened with `hid::open_read` (GENERIC_READ
//! only, the OS refuses writes on it) and this module calls no device write
//! API, no feature read and no output report. A unit test pins that property.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use vov_core::protocols::rapoo::{self, Family};
use vov_core::protocols::Reading;

use crate::hid;

/// How long the first open for a path waits for a pushed report.
pub const FIRST_LISTEN_MS: u64 = 1500;
/// A later poll only drains what Windows has already queued.
const DRAIN_TIMEOUT_MS: u32 = 1;
const MAX_DRAIN: usize = 256;

struct Cached {
    device: hid::Device,
    family: Family,
    /// The newest valid pushed reading and when the module drained it.
    latest: Option<(Reading, Instant)>,
}

fn cache() -> &'static Mutex<HashMap<String, Cached>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Cached>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drop cached handles for collections that are no longer enumerated.
pub fn reap<'a>(present: impl IntoIterator<Item = &'a str>) {
    let present: HashSet<&str> = present.into_iter().collect();
    if let Ok(mut handles) = cache().lock() {
        handles.retain(|path, _| present.contains(path.as_str()));
    }
}

fn parse_into(newest: &mut Option<Reading>, family: Family, frame: &[u8]) {
    if let Ok(reading) = rapoo::parse(family, frame) {
        *newest = Some(reading);
    }
}

/// Drain reports already queued on an open handle. A later invalid frame
/// never wipes an earlier valid one; the newest valid reading wins.
fn drain_with(mut read: impl FnMut(u32) -> Option<Vec<u8>>, family: Family) -> Option<Reading> {
    let mut newest = None;
    for _ in 0..MAX_DRAIN {
        match read(DRAIN_TIMEOUT_MS) {
            Some(frame) => parse_into(&mut newest, family, &frame),
            None => break,
        }
    }
    newest
}

/// First open: wait up to `wait_ms` for a valid pushed report, ignoring
/// unrelated input reports the collection also carries.
fn listen(device: &hid::Device, family: Family, input_len: usize, wait_ms: u64) -> Option<Reading> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    let mut newest = None;
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remaining = (deadline - now).as_millis().clamp(1, u32::MAX as u128) as u32;
        match device.read_report(input_len, remaining) {
            Ok(frame) => parse_into(&mut newest, family, &frame),
            Err(_) => break,
        }
        if newest.is_some() {
            // Keep the newest queued frame rather than the first old one.
            if let Some(newer) = drain_with(|timeout| device.read_report(input_len, timeout).ok(), family) {
                newest = Some(newer);
            }
            break;
        }
    }
    newest
}

/// Poll one Rapoo collection passively. The first call for a path opens a
/// read-only handle and waits up to [FIRST_LISTEN_MS] for a pushed report;
/// later calls reuse that open handle and drain its queue. Returns `None`
/// when no (valid) report was queued this poll.
pub fn poll(info: &hid::DeviceInfo, family: Family) -> Option<Reading> {
    let input_len = info.input_len as usize;
    if input_len == 0 {
        return None;
    }
    let mut handles = cache().lock().ok()?;
    let existing_family = handles.get(&info.path).map(|entry| entry.family);
    if existing_family == Some(family) {
        let entry = handles.get_mut(&info.path)?;
        let reading = drain_with(|timeout| entry.device.read_report(input_len, timeout).ok(), family);
        if let Some(fresh) = &reading {
            entry.latest = Some((fresh.clone(), Instant::now()));
        }
        return reading;
    }
    if existing_family.is_some() {
        handles.remove(&info.path);
    }
    let device = hid::open_read(&info.path).ok()?;
    let reading = listen(&device, family, input_len, FIRST_LISTEN_MS);
    let latest = reading.as_ref().map(|fresh| (fresh.clone(), Instant::now()));
    handles.insert(
        info.path.clone(),
        Cached { device, family, latest },
    );
    reading
}

/// The latest valid pushed reading for this path, if it was drained within
/// `max_age`. The wake watcher uses this to ride out the ~3 s push cadence:
/// the value is still the last real answer and carries no new timestamp.
pub fn last_within(path: &str, max_age: Duration) -> Option<Reading> {
    let handles = cache().lock().ok()?;
    let entry = handles.get(path)?;
    let (reading, at) = entry.latest.as_ref()?;
    (at.elapsed() <= max_age).then(|| reading.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame07(level: u8, state: u8) -> Vec<u8> {
        let mut frame = vec![0u8; 19];
        frame[0] = 0x07;
        frame[7] = state;
        frame[8] = level;
        frame
    }

    #[test]
    fn drain_keeps_the_newest_valid_frame_and_ignores_junk() {
        let mut queue = vec![
            frame07(68, 1),
            vec![0x07, 0x00, 0x00],
            frame07(71, 2),
            vec![0xBB; 7],
        ];
        let reading = drain_with(
            |_| if queue.is_empty() { None } else { Some(queue.remove(0)) },
            Family::Nrf54L,
        )
        .expect("a valid frame was queued");
        assert_eq!(reading.battery, 71);
        assert_eq!(reading.charging, Some(true));
    }

    #[test]
    fn drain_stops_on_an_empty_queue() {
        let mut calls = 0;
        assert!(drain_with(|_| { calls += 1; None }, Family::Nrf54L).is_none());
        assert_eq!(calls, 1);
    }

    #[test]
    fn drain_is_bounded_when_reports_keep_arriving() {
        let mut calls = 0;
        let reading = drain_with(
            |_| { calls += 1; Some(frame07(50, 1)) },
            Family::Nrf54L,
        )
        .expect("bounded drain still returns the newest reading");
        assert_eq!(reading.battery, 50);
        assert_eq!(calls, MAX_DRAIN);
    }

    #[test]
    fn the_passive_reader_never_reaches_a_write_api() {
        // The needle is assembled at run time so this test's own literal is
        // not what `include_str!` sees.
        let source = include_str!("rapoo_io.rs");
        let names: [&[&str]; 6] = [
            &["write", "report"],
            &["set", "feature"],
            &["set", "output", "report"],
            &["set", "output"],
            &["get", "feature"],
            &["write", "file"],
        ];
        for parts in names {
            let needle = parts.join("_");
            assert!(!source.contains(&needle), "rapoo_io.rs must stay read-only; found {needle}");
        }
        assert!(source.contains("open_read("), "the passive reader uses the read-only handle");
        assert!(source.contains("FIRST_LISTEN_MS"), "the bounded first listen is present");
    }
}
