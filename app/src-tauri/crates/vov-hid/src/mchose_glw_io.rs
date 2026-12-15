//! Live execution of the MCHOSE G87 V2 GLW read-only configuration query.
//!
//! Facts and bounds live in `vov_core::protocols::mchose_glw`. Only the three
//! allowlisted read commands can be built; nothing here writes a profile,
//! configuration slot or setting.

use std::time::{Duration, Instant};

use vov_core::protocols::mchose_glw;
use vov_core::protocols::Reading;

use crate::hid;

const READ_WINDOW_MS: u64 = 1_000;

/// One request/response exchange bounded by a 1 s window. A frame that does
/// not echo the requested command/length/offset is ignored while the window
/// runs; a failed write is reported immediately and never retried.
fn exchange(device: &hid::Device, command: u8, offset: u16, length: u8) -> Result<Vec<u8>, String> {
    let frame = mchose_glw::request(command, offset, length)
        .map_err(|error| format!("E_MCHOSE_GLW: {}", error.text()))?;
    device.write_report(&frame)?;
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(mchose_glw::REPORT_BYTES as usize, step) {
            Ok(reply) => match mchose_glw::parse_reply(&reply, command, offset, length) {
                Ok(data) => return Ok(data.to_vec()),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!(
        "E_MCHOSE_GLW: command {command:02X} offset {offset} length {length} got no valid reply: {last}"
    ))
}

/// Query the exact MCHOSE G87 V2 2.4G GLW collection: base (04), then the
/// active profile block in two segments (05 at 64*profile length 56, then at
/// 64*profile+56 length 8). No next profile is guessed if the base read fails.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !mchose_glw::is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        &info.product,
    ) {
        return Err("E_MCHOSE_GLW: not the exact MCHOSE G87 V2 2.4G 0001:0000 65-byte collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let base = exchange(&device, mchose_glw::CMD_BASE, 0, mchose_glw::BASE_LEN)?;
    let profile = mchose_glw::active_profile(&base)
        .map_err(|error| format!("E_MCHOSE_GLW: {}", error.text()))?;
    let offset = u16::from(profile) * mchose_glw::PROFILE_STRIDE;
    let mut config = exchange(&device, mchose_glw::CMD_CONFIG, offset, mchose_glw::CONFIG_LEN)?;
    let tail = exchange(
        &device,
        mchose_glw::CMD_CONFIG,
        offset + u16::from(mchose_glw::CONFIG_LEN),
        mchose_glw::TAIL_LEN,
    )?;
    config.extend_from_slice(&tail);
    mchose_glw::parse_battery(&config).map_err(|error| format!("E_MCHOSE_GLW: {}", error.text()))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info(product: &str, page: u16, usage: u16, input: u16, output: u16) -> DeviceInfo {
        DeviceInfo {
            path: "not-a-device".to_string(),
            key: "k".to_string(),
            vid: mchose_glw::VID,
            pid: mchose_glw::PID,
            product: product.to_string(),
            usage_page: page,
            usage,
            input_len: input,
            output_len: output,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    #[test]
    fn wrong_product_collection_or_lengths_are_refused_before_any_io() {
        for bad in [
            info("MCHOSE G75 V2 2.4G", 1, 0, 65, 65),
            info("MCHOSE K99 V3 2.4G", 1, 0, 65, 65),
            info(mchose_glw::PRODUCT, 0xFF31, 0x0074, 65, 65),
            info(mchose_glw::PRODUCT, 1, 6, 65, 65),
            info(mchose_glw::PRODUCT, 1, 0, 64, 65),
            info(mchose_glw::PRODUCT, 1, 0, 65, 64),
        ] {
            let error = query(&bad).unwrap_err();
            assert!(error.starts_with("E_MCHOSE_GLW: not the exact"), "{error}");
        }
    }
}
