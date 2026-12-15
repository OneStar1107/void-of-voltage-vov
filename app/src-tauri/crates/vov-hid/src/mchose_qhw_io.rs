//! Live execution of the MCHOSE QHW read-only battery query.
//!
//! The byte layout and gates live in `vov_core::protocols::mchose_qhw`. One
//! request is written, padded to the actual output report length; reads use the
//! actual input report length. No write/setting command exists in this module.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use vov_core::protocols::mchose_qhw;
use vov_core::protocols::Reading;

use crate::hid;

const READ_WINDOW_MS: u64 = 1_000;
const MAX_READS: usize = 32;
static NEXT_SEQUENCE: AtomicU8 = AtomicU8::new(0);

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !mchose_qhw::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        &info.product,
        info.input_len,
        info.output_len,
        &info.input_report_ids,
        &info.output_report_ids,
    ) {
        return Err(
            "E_MCHOSE_QHW: not an allowlisted MCHOSE QHW 3837:1015 FF80:0001 collection with report ID 4D".to_string(),
        );
    }
    let device = hid::open(&info.path)?;
    let sequence = NEXT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let frame = mchose_qhw::request(sequence, info.output_len)
        .map_err(|error| format!("E_MCHOSE_QHW: {}", error.text()))?;
    device.write_report(&frame)?;
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last = "no reply".to_string();
    for _ in 0..MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(info.input_len as usize, step) {
            Ok(reply) => match mchose_qhw::parse_reply(&reply, sequence) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!(
        "E_MCHOSE_QHW: sequence {sequence} got no valid reply within {READ_WINDOW_MS} ms: {last}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info(product: &str, page: u16, usage: u16, input: u16, output: u16, ids: &[u8]) -> DeviceInfo {
        DeviceInfo {
            path: "not-a-device".to_string(),
            key: "group-a".to_string(),
            vid: mchose_qhw::VID,
            pid: mchose_qhw::PID,
            product: product.to_string(),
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
    fn wrong_product_collection_ids_or_lengths_are_refused_before_any_io() {
        let good = "MCHOSE G98 V3 2.4G";
        for bad in [
            info("MCHOSE K99 V3 2.4G", 0xFF80, 1, 32, 16, &[0x4D]),
            info(good, 0xFF31, 1, 32, 16, &[0x4D]),
            info(good, 0xFF80, 2, 32, 16, &[0x4D]),
            info(good, 0xFF80, 1, 10, 16, &[0x4D]),
            info(good, 0xFF80, 1, 32, 8, &[0x4D]),
            info(good, 0xFF80, 1, 32, 16, &[0x00]),
            info(good, 0xFF80, 1, 32, 16, &[0x4D, 0x00]),
        ] {
            let error = query(&bad).unwrap_err();
            assert!(error.starts_with("E_MCHOSE_QHW: not an allowlisted"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }
}