//! Live execution of the HECATE headset battery query.
//!
//! Sends exactly one read-only status+battery report (`<rid> 35 BB 01 00`
//! zero-padded to 64 bytes) and reads until a documented reply parses. The
//! LED-channel wake (`ED 01`), firmware, EQ, lighting and feature writes are
//! never emitted here.

use std::time::{Duration, Instant};

use vov_core::protocols::hecate_audio::{self, Row};
use vov_core::protocols::Reading;

use crate::hid;

/// How long one query waits for a HECATE status reply.
pub const READ_BUDGET_MS: u64 = 450;

/// Runtime gate shared with scan and the wake probe. Returns an error before
/// any handle is opened when the exact row, page/usage, 64-byte reports or the
/// descriptor-proven report id do not all match.
pub fn admit(row: &Row, info: &hid::DeviceInfo) -> Result<(), String> {
    if info.vid != hecate_audio::VID
        || info.pid != row.pid
        || info.usage_page != hecate_audio::PAGE
        || info.usage != hecate_audio::USAGE
    {
        return Err("E_HECATE: collection does not match the exact HECATE row".to_string());
    }
    if info.input_len < hecate_audio::REPORT_LEN as u16
        || info.output_len < hecate_audio::REPORT_LEN as u16
    {
        return Err("E_HECATE: collection has no 64-byte input/output report".to_string());
    }
    if !hecate_audio::report_ids_match(row, &info.input_report_ids, &info.output_report_ids) {
        return Err(format!(
            "E_HECATE: collection does not declare report id 0x{:02X} in both directions",
            row.report_id
        ));
    }
    Ok(())
}

pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    admit(row, info)?;
    let device = hid::open(&info.path)?;
    let base = hecate_audio::build_query(row);
    let out_len = (info.output_len as usize).max(base.len());
    let mut frame = vec![0u8; out_len];
    frame[..base.len()].copy_from_slice(&base);
    // Interrupt OUT first (the receiver's documented channel), with the
    // control-transfer output report only as a transport fallback.
    if let Err(error) = device.write_report(&frame) {
        if let Err(fallback) = device.set_output_report(&frame) {
            return Err(format!("E_HECATE: query write failed: {error}; {fallback}"));
        }
    }
    let deadline = Instant::now() + Duration::from_millis(READ_BUDGET_MS);
    let mut last_error = "E_HECATE: no battery reply".to_string();
    for _ in 0..8 {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .map(|left| left.as_millis() as u32)
            .unwrap_or(0);
        if remaining == 0 {
            break;
        }
        match device.read_report((info.input_len as usize).max(64), remaining.max(20)) {
            Ok(answer) => match hecate_audio::parse(row, &answer) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = format!("E_HECATE: {}", error.text()),
            },
            Err(error) => {
                last_error = format!("E_HECATE: {error}");
                break;
            }
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: r"\\?\hid#vid_35bb&pid_a00b&mi_03&col03#test".to_string(),
            key: "group-a".to_string(),
            vid: hecate_audio::VID,
            pid: 0xA00B,
            product: "HECATE G5 Max".to_string(),
            usage_page: hecate_audio::PAGE,
            usage: hecate_audio::USAGE,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            input_report_ids: vec![0xD0],
            output_report_ids: vec![0xD0],
        }
    }

    #[test]
    fn collection_admission_refuses_the_other_ff02_collection_before_open() {
        let g5 = hecate_audio::row_for_pid(0xA00B).unwrap();
        assert!(admit(g5, &info()).is_ok());
        let mut other = info();
        other.input_report_ids = vec![0x02];
        other.output_report_ids = vec![0x02];
        assert!(admit(g5, &other).is_err());
        assert!(query(g5, &other).is_err(), "must fail before opening any handle");
        let mut wrong = info();
        wrong.usage_page = 0xFF01;
        wrong.output_len = 32;
        assert!(admit(g5, &wrong).is_err());
        let wired = hecate_audio::row_for_pid(0xA211).unwrap();
        assert!(admit(wired, &info()).is_err());
        let mut wired_ok = info();
        wired_ok.pid = 0xA211;
        wired_ok.input_report_ids = vec![0xE0];
        wired_ok.output_report_ids = vec![0xE0];
        assert!(admit(wired, &wired_ok).is_ok());
        let mut missing_proof = wired_ok.clone();
        missing_proof.input_report_ids.clear();
        assert!(admit(wired, &missing_proof).is_err());
    }
}
