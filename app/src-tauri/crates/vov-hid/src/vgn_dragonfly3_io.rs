//! Live execution of the VGN Dragonfly 3 SE / Pro read-only 55 30 battery query.
//!
//! Gates and byte layout live in `vov_core::protocols::vgn_dragonfly3`. No
//! online/configuration probe is ever sent.

use std::time::{Duration, Instant};

use vov_core::protocols::vgn_dragonfly3;
use vov_core::protocols::Reading;

use crate::hid;

const READ_WINDOW_MS: u64 = 1_000;
const MAX_READS: usize = 32;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let Some(name) = vgn_dragonfly3::row_for(info.vid, info.pid, info.usage_page, info.usage) else {
        return Err("E_VGN_DRAGONFLY3: not a VGN Dragonfly 3 SE/Pro 391D:1A01/1A03 FF01:0010 collection".to_string());
    };
    if !vgn_dragonfly3::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        &info.input_report_ids,
        &info.output_report_ids,
    ) {
        return Err(format!(
            "E_VGN_DRAGONFLY3: {name} needs 65/65-byte unnumbered input/output report(s) with sole report ID 0"
        ));
    }
    let device = hid::open(&info.path)?;
    device.write_report(&vgn_dragonfly3::request())?;
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last = "no reply".to_string();
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(vgn_dragonfly3::REPORT_BYTES as usize, step) {
            Ok(reply) => match vgn_dragonfly3::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_VGN_DRAGONFLY3: {name} did not answer: {last}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info(pid: u16, page: u16, usage: u16, input: u16, output: u16, ids: &[u8]) -> DeviceInfo {
        DeviceInfo {
            path: "not-a-device".to_string(),
            key: "group-a".to_string(),
            vid: vgn_dragonfly3::VID,
            pid,
            product: "Dragonfly 3 Pro".to_string(),
            usage_page: page,
            usage,
            input_len: input,
            output_len: output,
            feature_len: 0,
            input_report_ids: ids.to_vec(),
            output_report_ids: ids.to_vec(),
        }
    }

    #[test]
    fn wrong_pid_collection_ids_or_lengths_are_refused_before_any_io() {
        for bad in [
            info(0x1A20, 0xFF01, 0x0010, 65, 65, &[0]),
            info(0x1A01, 0xFF05, 0x0010, 65, 65, &[0]),
            info(0x1A01, 0xFF01, 0x0002, 65, 65, &[0]),
            info(0x1A01, 0xFF01, 0x0010, 64, 65, &[0]),
            info(0x1A01, 0xFF01, 0x0010, 65, 64, &[0]),
            info(0x1A01, 0xFF01, 0x0010, 65, 65, &[1]),
            info(0x1A01, 0xFF01, 0x0010, 65, 65, &[0, 1]),
        ] {
            let error = query(&bad).unwrap_err();
            assert!(error.starts_with("E_VGN_DRAGONFLY3:"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }
}