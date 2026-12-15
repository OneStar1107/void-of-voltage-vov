//! Live execution of the Sony INZONE H5 / H9 II / Buds battery GET.
//!
//! Everything sent goes through `sony_inzone::request`: one 64-byte Sony HCI
//! BATTERY_INFO GET on Report 0x02 with a fresh transaction id. There is no
//! settings, pairing, firmware, LED or ANC command in this path.

use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};

use vov_core::protocols::sony_inzone as sony;

use crate::hid;

/// How long to listen for the matching BATTERY_INFO reply. myfinder waits up
/// to 1000 ms per GET, X-Battery 800 ms; receivers answer from the 2.4G link,
/// so a silent headset must not stall the scan longer than that.
const REPLY_WINDOW_MS: u64 = 800;
const MAX_READS: usize = 32;

/// Nothing has used transaction 0 or 1 yet: the first id this hands out is 2.
static TRANSACTION: AtomicU16 = AtomicU16::new(1);

/// Next query transaction id: 0 is reserved and 1 belongs to unsolicited
/// receiver pushes. Wraps back to 2 after 0xFFFF.
fn next_transaction(counter: &AtomicU16) -> u16 {
    loop {
        let next = counter.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if next >= 2 {
            return next;
        }
    }
}

/// Wait for a reply whose transaction id, header, envelope and checksum match
/// this GET. Other transactions' answers and receiver notifications are read
/// and skipped; silence or a non-timeout I/O error ends the wait with an error.
fn read_reply(
    tid: u16,
    model: sony::Model,
    mut read: impl FnMut(u32) -> Result<Vec<u8>, String>,
    mut now: impl FnMut() -> Instant,
) -> Result<sony::Status, String> {
    let deadline = now() + Duration::from_millis(REPLY_WINDOW_MS);
    let mut last_error: Option<String> = None;
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match read(step) {
            Ok(report) => match sony::parse(&report, tid, model) {
                Ok(status) => return Ok(status),
                Err(error) => last_error = Some(error.text()),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    return Err(error);
                }
            }
        }
    }
    Err(match last_error {
        Some(detail) => format!("E_SONY_INZONE: no matching Sony HCI battery reply ({detail})"),
        None => "E_SONY_INZONE: no matching Sony HCI battery reply".to_string(),
    })
}

/// Ask one validated Sony INZONE FF04 collection for its BATTERY_INFO. The
/// caller must have already required exactly one eligible collection per
/// receiver (scan and `probe_id` do this before calling).
pub fn query(model: sony::Model, info: &hid::DeviceInfo) -> Result<sony::Status, String> {
    if sony::model_for_collection(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
        info.input_len,
        info.output_len,
    ) != Some(model)
    {
        return Err("E_SONY_INZONE: not a validated Sony INZONE FF04 collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let tid = next_transaction(&TRANSACTION);
    let frame = sony::request(tid).map_err(|error| format!("E_SONY_INZONE: {}", error.text()))?;
    // WriteFile is the normal output-report path; HidD_SetOutputReport is the
    // same fallback the other 64-byte query protocols use.
    if let Err(write_error) = device.write_report(&frame) {
        if let Err(control_error) = device.set_output_report(&frame) {
            return Err(format!("E_SONY_INZONE: {write_error}; {control_error}"));
        }
    }
    read_reply(
        tid,
        model,
        |timeout| device.read_report(sony::REPORT_LEN, timeout),
        Instant::now,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use vov_core::protocols::parse_hex;

    const BUDS_BOTH: &str = "02 12 04 FF 0F 00 96 C3 14 04 10 01 00 00 64 00 64 FF 61 AA";
    const H5_CHARGING: &str = "02 0E 04 FF 0B 00 96 C3 14 04 A0 01 00 01 64 77";

    fn capture(hex: &str) -> Vec<u8> {
        let mut report = vec![0u8; sony::REPORT_LEN];
        let bytes = parse_hex(hex).expect("hex capture");
        report[..bytes.len()].copy_from_slice(&bytes);
        report
    }

    fn resign(sample: &str, tid: u16) -> Vec<u8> {
        let mut report = capture(sample);
        report[11..13].copy_from_slice(&tid.to_le_bytes());
        let end = usize::from(report[1]) + 1;
        let sum = report[5..end]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        report[end] = sum;
        report
    }

    #[test]
    fn transaction_ids_skip_reserved_values_and_wrap_after_ffff() {
        let counter = AtomicU16::new(u16::MAX - 1);
        assert_eq!(next_transaction(&counter), u16::MAX);
        assert_eq!(next_transaction(&counter), 2);
        assert_eq!(next_transaction(&counter), 3);
        let fresh = AtomicU16::new(1);
        assert_eq!(next_transaction(&fresh), 2);
    }

    #[test]
    fn a_matching_reply_is_taken_after_foreign_transactions_are_skipped() {
        let frames = vec![
            resign(BUDS_BOTH, 1), // unsolicited push (tid 1)
            resign(BUDS_BOTH, 6), // stale answer to an older query
            resign(BUDS_BOTH, 7), // current answer
        ];
        let mut reads = 0usize;
        let status = read_reply(
            7,
            sony::Model::Buds,
            |_timeout| {
                let report = frames[reads].clone();
                reads += 1;
                Ok(report)
            },
            Instant::now,
        )
        .expect("matching reply");
        assert_eq!(reads, 3);
        assert_eq!(status.left.map(|unit| unit.level), Some(Some(100)));
        assert_eq!(status.right.map(|unit| unit.level), Some(Some(100)));
        assert_eq!(status.case.map(|unit| unit.level), Some(Some(97)));
    }

    #[test]
    fn silence_or_foreign_frames_only_end_in_an_error_after_a_bounded_wait() {
        let foreign = resign(H5_CHARGING, 1);
        let mut reads = 0usize;
        let error = read_reply(
            7,
            sony::Model::H5,
            |_timeout| {
                reads += 1;
                Ok(foreign.clone())
            },
            Instant::now,
        )
        .expect_err("foreign tids must not be accepted");
        assert!(error.contains("no matching Sony HCI battery reply"));
        assert_eq!(reads, MAX_READS);

        let mut silent = 0usize;
        let error = read_reply(
            7,
            sony::Model::H5,
            |_timeout| {
                silent += 1;
                Err("E_HID: the device did not answer".to_string())
            },
            Instant::now,
        )
        .expect_err("silence has no reading");
        assert!(error.contains("no matching Sony HCI battery reply"));
        assert_eq!(silent, MAX_READS);
    }

    #[test]
    fn a_non_timeout_read_error_is_returned_immediately() {
        let mut reads = 0usize;
        let error = read_reply(
            7,
            sony::Model::H9II,
            |_timeout| {
                reads += 1;
                Err("E_HID: read failed (os 5)".to_string())
            },
            Instant::now,
        )
        .expect_err("I/O failure must surface");
        assert_eq!(error, "E_HID: read failed (os 5)");
        assert_eq!(reads, 1);
    }

    #[test]
    fn query_refuses_a_non_sony_collection_before_opening_any_device() {
        let info = hid::DeviceInfo {
            path: String::new(),
            key: String::new(),
            vid: 0x1234,
            pid: 0x0EBF,
            product: String::new(),
            usage_page: sony::PAGE,
            usage: 1,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        };
        let error = query(sony::Model::H5, &info).expect_err("not a Sony collection");
        assert!(error.starts_with("E_SONY_INZONE:"));
    }
}
