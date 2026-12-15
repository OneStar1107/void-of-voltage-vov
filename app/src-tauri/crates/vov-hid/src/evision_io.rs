//! Live execution of the EVision / CHERRY power_info queries.

use std::time::Duration;

use vov_core::protocols::evision_kb::{self, Variant};
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let Some(variant) = evision_kb::variant_for(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        &info.product,
    ) else {
        return Err("E_EVISION: collection is not an admitted EVision row".to_string());
    };
    let (need_in, need_out) = evision_kb::min_reports(variant);
    if info.input_len < need_in || info.output_len < need_out {
        return Err(format!(
            "E_EVISION: collection has no {need_out}-byte output / {need_in}-byte input report"
        ));
    }
    match variant {
        Variant::Atk => query_atk(info),
        Variant::Cherry => query_cherry(info, true),
        Variant::CherryMx2s => query_cherry(info, false),
    }
}

/// ATK / VGN / KZZI / IQUNIX: 32-byte query, sequence 0 then 1.
fn query_atk(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    let out_len = (info.output_len as usize).max(32);
    let mut last_error = "E_EVISION: no reply".to_string();
    for seq in 0..2u8 {
        let frame = evision_kb::build_query(seq);
        let mut out = frame.to_vec();
        out.resize(out_len, 0);
        if let Err(error) = device.write_report(&out) {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(8));
        for _ in 0..5 {
            match device.read_report((info.input_len as usize).max(32), 150) {
                Ok(answer) => match evision_kb::parse(&answer, seq) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_EVISION: {}", error.text()),
                },
                Err(error) => {
                    last_error = error;
                    break;
                }
            }
        }
    }
    Err(last_error)
}

/// CHERRY MX 3.0S / MX 8.3 (`04 72 ...` then `04 20 ...` fallback) and
/// MX 2.0S (`04 20 ...` only). The report is Report 0x04 and the buffer is
/// clipped to the collection's declared output length (8 bytes on MX 3.0S).
fn query_cherry(info: &hid::DeviceInfo, evision_frame_first: bool) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    let out_len = (info.output_len as usize).min(64);
    let in_len = (info.input_len as usize).min(64);
    let mut last_error = "E_EVISION: no reply".to_string();
    let mut frames: Vec<([u8; 64], bool)> = Vec::new();
    if evision_frame_first {
        frames.push((evision_kb::build_cherry_query(), false));
    }
    frames.push((evision_kb::build_cherry_power_query(), true));
    for (frame, is_power_query) in frames {
        let out = frame[..out_len].to_vec();
        if let Err(error) = device.write_report(&out) {
            last_error = error;
            continue;
        }
        std::thread::sleep(Duration::from_millis(8));
        for _ in 0..5 {
            match device.read_report(in_len, 150) {
                Ok(answer) => {
                    let parsed = if is_power_query {
                        evision_kb::parse_cherry_power(&answer)
                    } else {
                        evision_kb::parse_cherry(&answer)
                    };
                    match parsed {
                        Ok(reading) => return Ok(reading),
                        Err(error) => last_error = format!("E_EVISION: {}", error.text()),
                    }
                }
                Err(error) => {
                    last_error = error;
                    break;
                }
            }
        }
    }
    Err(last_error)
}
