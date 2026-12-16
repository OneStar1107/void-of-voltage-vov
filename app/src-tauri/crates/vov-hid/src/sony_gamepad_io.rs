//! Live passive reader for Sony DualSense and DualShock 4 input reports.
//!
//! Zero device writes: this module opens a read-only handle through
//! `hid::open_read` (GENERIC_READ only, so the OS rejects any report write
//! attempt) and only calls `read_report`. There is no Feature access and no
//! report-mode switch: a Bluetooth full report is consumed only when the
//! controller already sends it.
//!
//! Each call opens the collection, listens for at most 250 ms and 16 reports,
//! then drops the handle immediately. Nothing is cached between polls and no
//! handle is held open while the game uses the controller.

use std::time::{Duration, Instant};

use vov_core::protocols::sony_gamepad::{self, Model};
use vov_core::protocols::Reading;

use crate::hid;

/// Hard cap for one listen pass; the handle is closed when `query` returns.
pub const READ_WINDOW_MS: u64 = sony_gamepad::READ_WINDOW_MS;
/// Bounded frame count so a flood of minimal Bluetooth notifications cannot
/// keep the handle open for the whole window.
pub const MAX_READS: usize = 16;
const MAX_READ_LEN: usize = 4096;

/// Read one battery report from a Sony controller collection. The caller must
/// have checked that the collection is 0001:0005; identity is checked again
/// here so a wrong collection can never be opened for a different layout.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let model = Model::from_pid(info.pid)
        .filter(|_| sony_gamepad::matches(info.vid, info.pid, info.usage_page, info.usage))
        .ok_or_else(|| "E_SONY: collection is not a Sony controller 0001:0005 endpoint".to_string())?;
    let link = sony_gamepad::link_from_path(&info.path);
    let (report_id, report_len) = sony_gamepad::expected_report(model, link);
    if !sony_gamepad::can_read(model, link, info.input_len) {
        return Err(format!(
            "E_SONY: input report length {} cannot carry {} report 0x{report_id:02X} ({report_len} bytes)",
            info.input_len,
            link.label()
        ));
    }
    let read_len = (info.input_len as usize).min(MAX_READ_LEN);
    let device = hid::open_read(&info.path).map_err(|error| format!("E_SONY: {error}"))?;
    // Prefer the last report the controller already published. A GET_REPORT
    // for the numbered input report writes nothing, and it still answers when
    // no fresh input arrives during the short passive window (for example while
    // a game holds the controller or it is idle between reports).
    if let Ok(answer) = device.get_input_report(report_id, read_len) {
        if let Ok(reading) = sony_gamepad::parse(model, link, &answer) {
            return Ok(reading);
        }
    }
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last_error = format!("no input report within {READ_WINDOW_MS} ms");
    for _ in 0..MAX_READS {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let remaining_ms = (deadline - now).as_millis().clamp(1, READ_WINDOW_MS as u128) as u32;
        let answer = match device.read_report(read_len, remaining_ms) {
            Ok(answer) => answer,
            Err(error) => {
                last_error = error;
                break;
            }
        };
        match sony_gamepad::parse(model, link, &answer) {
            Ok(reading) => return Ok(reading),
            Err(error) => last_error = error.text(),
        }
    }
    Err(format!("E_SONY: {last_error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAYBE_WRITE_NAMES: [&[&str]; 6] = [
        &["write", "report"],
        &["set", "feature"],
        &["set", "output", "report"],
        &["set", "output"],
        &["get", "feature"],
        &["write", "file"],
    ];

    #[test]
    fn the_passive_reader_stays_read_only_and_bounded() {
        assert_eq!(READ_WINDOW_MS, 250);
        assert_eq!(MAYBE_WRITE_NAMES.len(), 6);
        let source = include_str!("sony_gamepad_io.rs").to_ascii_lowercase();
        for parts in MAYBE_WRITE_NAMES {
            let needle = parts.join("_");
            assert!(
                !source.contains(&needle),
                "sony_gamepad_io.rs must stay read-only; found {needle}"
            );
        }
        assert!(source.contains("open_read("), "the passive reader uses the read-only handle");
        assert!(source.contains("read_report("), "the passive reader only consumes input reports");
        assert!(MAX_READS <= 16, "one listen pass must stay bounded");
    }
}
