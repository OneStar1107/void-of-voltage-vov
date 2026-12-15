//! Live read-only execution for ASUS ROG direct / SpeedNova mice.
//!
//! Only the single battery query `00 12 07` + zeros to 65 bytes (unnumbered
//! report id 0) or `03 12 07` + zeros to 64 bytes (report id 3) from
//! `asus_rog_mouse::query` is ever written. There is no DPI, lighting,
//! polling-rate, profile or firmware frame in this path.

use std::time::{Duration, Instant};

use vov_core::protocols::asus_rog_mouse as mouse;
use vov_core::protocols::{Error, Reading};

use crate::hid;

/// Reference readers wait 200-300 ms per read with up to 8 reads; one bounded
/// 700 ms window covers the slow first answer after a reconnect.
const REPLY_WINDOW_MS: u64 = 700;
/// Upper bound on input reads inside one window.
const MAX_READS: usize = 12;
/// Stale input reports discarded before the query, bounded.
const DRAIN_READS: usize = 8;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn send(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(write_error) => device.set_output_report(frame).map_err(|control_error| {
            format!("E_ASUS_ROG_MOUSE: {write_error}; {control_error}")
        }),
    }
}

/// Wait for one matching battery reply. A valid reading returns Ok; a
/// well-formed no-reading answer (FF AA, all-zero, 0 %) stops the wait at
/// once; unrelated/foreign reports are skipped, bounded by the window and
/// MAX_READS. Non-timeout I/O errors surface immediately.
fn wait_reply<T>(
    mut read: impl FnMut(u32) -> Result<Vec<u8>, String>,
    mut now: impl FnMut() -> Instant,
    wait: Duration,
    mut parse: impl FnMut(&[u8]) -> Result<T, Error>,
) -> Result<T, String> {
    let deadline = now() + wait;
    let mut last_error = "E_ASUS_ROG_MOUSE: no reply".to_string();
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match read(step) {
            Ok(reply) => match parse(&reply) {
                Ok(value) => return Ok(value),
                Err(error @ Error::NoReading(_)) => {
                    return Err(format!("E_ASUS_ROG_MOUSE: {}", error.text()))
                }
                Err(error) => last_error = format!("E_ASUS_ROG_MOUSE: {}", error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
    Err(last_error)
}

/// Query one exact ASUS ROG mouse collection. Refuses a collection that does
/// not pass [mouse::collection_matches] before opening a handle.
pub fn query(row: &mouse::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !mouse::collection_matches(
        row,
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
        info.input_len,
        info.output_len,
    ) {
        return Err(
            "E_ASUS_ROG_MOUSE: not a documented ASUS ROG FF01:0001 mouse collection".to_string(),
        );
    }
    let device = hid::open(&info.path)?;
    let read_len = match row.layout {
        mouse::Layout::Unnumbered65 => mouse::LEN_UNNUMBERED,
        mouse::Layout::Numbered64 => mouse::LEN_NUMBERED,
    };
    drain_stale(&device, read_len);
    let frame = mouse::query(row);
    send(&device, &frame)?;
    wait_reply(
        |timeout| device.read_report(read_len, timeout),
        Instant::now,
        Duration::from_millis(REPLY_WINDOW_MS),
        |reply| mouse::parse(row, reply),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(pid: u16, iface: u8, page: u16, in_len: u16, out_len: u16) -> hid::DeviceInfo {
        hid::DeviceInfo {
            vid: 0x0B05,
            pid,
            usage_page: page,
            usage: 0x0001,
            input_len: in_len,
            output_len: out_len,
            feature_len: 0,
            product: "ROG mouse".to_string(),
            path: format!(r"\\?\hid#vid_0b05&pid_{pid:04x}&mi_{iface:02x}&col03#test"),
            ..Default::default()
        }
    }

    fn fill(total: usize, prefix: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; total];
        out[..prefix.len()].copy_from_slice(prefix);
        out
    }

    #[test]
    fn query_refuses_wrong_interface_page_or_length_before_opening_a_device() {
        // Wired rows: MI_00, FF01:0001, 65/65.
        for pid in [0x1B63u16, 0x1B16] {
            let row = mouse::row_for(pid).unwrap();
            for bad in [
                info(pid, 2, 0xFF01, 65, 65),
                info(pid, 0, 0xFF00, 65, 65),
                info(pid, 0, 0xFF01, 64, 64),
                info(pid, 0, 0xFF01, 65, 64),
                info(0x1ACE, 0, 0xFF01, 65, 65),
            ] {
                assert!(query(row, &bad).unwrap_err().starts_with("E_ASUS_ROG_MOUSE"));
            }
        }
        // Harpe II Ace on MI_02; Gladius IV Ace on MI_03: neither may cross.
        let harpe = mouse::row_for(0x1AD0).unwrap();
        for bad in [
            info(0x1AD0, 3, 0xFF01, 64, 64),
            info(0x1AD0, 2, 0xFF01, 65, 65),
            info(0x1AD0, 2, 0xFF00, 64, 64),
            info(0x1ACE, 2, 0xFF01, 64, 64),
        ] {
            assert!(query(harpe, &bad).unwrap_err().starts_with("E_ASUS_ROG_MOUSE"));
        }
        let gladius = mouse::row_for(0x1DBF).unwrap();
        for bad in [
            info(0x1DBF, 2, 0xFF01, 64, 64),
            info(0x1DBF, 3, 0xFF01, 65, 65),
            info(0x1ACE, 2, 0xFF01, 64, 64),
        ] {
            assert!(query(gladius, &bad).unwrap_err().starts_with("E_ASUS_ROG_MOUSE"));
        }
    }

    #[test]
    fn wait_skips_stale_reports_then_accepts_the_numbered_answer() {
        let stale = fill(64, &[0x03, 0x12, 0x09, 0, 0, 0x32]);
        let answer = fill(64, &[0x03, 0x12, 0x07, 0, 0, 53, 0, 0, 0x0E, 0xFD, 0x01]);
        let frames = [stale, answer];
        let row = mouse::row_for(0x1AD0).unwrap();
        let mut reads = 0usize;
        let reading = wait_reply(
            |_timeout| {
                let reply = frames[reads].clone();
                reads += 1;
                Ok(reply)
            },
            Instant::now,
            Duration::from_millis(500),
            |reply| mouse::parse(row, reply),
        )
        .expect("answer after a skipped report");
        assert_eq!(reads, 2);
        assert_eq!(reading.battery, 53);
        assert_eq!(reading.charging, Some(true));
    }

    #[test]
    fn wait_returns_ff_aa_immediately_and_bounds_silence_and_foreign_traffic() {
        let row = mouse::row_for(0x1AD0).unwrap();
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Ok(fill(64, &[0x03, 0xFF, 0xAA]))
            },
            Instant::now,
            Duration::from_millis(500),
            |reply| mouse::parse(row, reply),
        )
        .unwrap_err();
        assert!(error.contains("FF AA"));
        assert_eq!(reads, 1);

        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Ok(fill(64, &[0x03, 0x12, 0x09]))
            },
            Instant::now,
            Duration::from_millis(500),
            |reply| mouse::parse(row, reply),
        )
        .unwrap_err();
        assert!(error.contains("E_ASUS_ROG_MOUSE"));
        assert!(reads <= MAX_READS && reads > 0);

        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Err("E_HID: the device did not answer".to_string())
            },
            Instant::now,
            Duration::from_millis(500),
            |reply| mouse::parse(row, reply),
        )
        .unwrap_err();
        assert!(error.contains("E_ASUS_ROG_MOUSE"));
        assert!(reads <= MAX_READS && reads > 0);
    }

    #[test]
    fn timeout_limits_are_checked_with_a_short_window() {
        let row = mouse::row_for(0x1B63).unwrap();
        let start = Instant::now();
        let error = wait_reply(
            |_timeout| {
                std::thread::sleep(Duration::from_millis(3));
                Err("E_HID: the device did not answer".to_string())
            },
            Instant::now,
            Duration::from_millis(25),
            |reply| mouse::parse(row, reply),
        )
        .unwrap_err();
        assert!(error.contains("E_ASUS_ROG_MOUSE"));
        assert!(start.elapsed() < Duration::from_millis(400));
    }

    #[test]
    fn a_non_timeout_read_error_surfaces_immediately() {
        let row = mouse::row_for(0x1B63).unwrap();
        let mut reads = 0usize;
        let error = wait_reply(
            |_timeout| {
                reads += 1;
                Err("E_HID: read failed (os 5)".to_string())
            },
            Instant::now,
            Duration::from_millis(500),
            |reply| mouse::parse(row, reply),
        )
        .unwrap_err();
        assert_eq!(error, "E_HID: read failed (os 5)");
        assert_eq!(reads, 1);
    }
}
