//! Live read-only queries for MCHOSE A7 V3 (Report 0x4D) and legacy V2 mice
//! (inverted Feature Report 0x11 command 0x06).
//!
//! Protocol facts and admission gates live in `vov_core::protocols::mchose_a7`.

use std::time::{Duration, Instant};

use vov_core::protocols::mchose_a7;
use vov_core::protocols::Reading;

use crate::hid;

const V3_WINDOW_MS: u64 = 1_500;
const V3_MAX_READS: usize = 32;
const V2_ATTEMPT_GAP_MS: u64 = 120;
const V2_WINDOW_MS: u64 = 1_900;

/// Query one A7 V3 collection: one 64-byte Output Report 0x4D 01 01 00 00 09 00 00 08.
pub fn query_v3(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !mchose_a7::v3_is_candidate(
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
        return Err("E_MCHOSE_A7_V3: not an allowlisted A7 V3 3837:1018/1014 FF01:0001 collection with sole Report 4D and 64-byte I/O".to_string());
    }
    let device = hid::open(&info.path)?;
    device.write_report(&mchose_a7::v3_request())?;
    let deadline = Instant::now() + Duration::from_millis(V3_WINDOW_MS);
    let mut last = "no reply".to_string();
    for _ in 0..V3_MAX_READS {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(mchose_a7::V3_REPORT_LEN, step) {
            Ok(reply) => match mchose_a7::parse_v3(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!(
        "E_MCHOSE_A7_V3: no valid Report 4D power reply within {V3_WINDOW_MS} ms: {last}"
    ))
}

/// Query one legacy V2 mouse collection: only Feature Report 0x11 command 0x06,
/// re-asked up to four times per buffer length (21 and 65) within a 1.9 s budget.
pub fn query_v2(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !mchose_a7::v2_is_candidate(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        &info.product,
        info.feature_len,
        info.input_len,
        info.output_len,
        &info.path,
    ) {
        return Err("E_MCHOSE_V2: collection/product/feature capacity failed the MCHOSE V2 identity gate".to_string());
    }
    let device = hid::open(&info.path)?;
    let deadline = Instant::now() + Duration::from_millis(V2_WINDOW_MS);
    let mut last = "no reply".to_string();
    for buffer_len in mchose_a7::v2_buffer_order(info.feature_len) {
        let frame = mchose_a7::v2_request(buffer_len)
            .map_err(|error| format!("E_MCHOSE_V2: {}", error.text()))?;
        for _attempt in 0..mchose_a7::V2_ATTEMPTS {
            if Instant::now() >= deadline {
                break;
            }
            let sent = device.set_feature(&frame);
            if let Err(error) = sent {
                last = error;
                break;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining <= Duration::from_millis(V2_ATTEMPT_GAP_MS) {
                break;
            }
            std::thread::sleep(Duration::from_millis(V2_ATTEMPT_GAP_MS));
            match device.get_feature_id(mchose_a7::V2_REPORT_ID, buffer_len) {
                Ok(reply) => match mchose_a7::parse_v2(&reply, info.vid, info.pid) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last = error.text(),
                },
                Err(error) => last = error,
            }
        }
    }
    Err(format!(
        "E_MCHOSE_V2: no valid Feature 0x11/0x06 status reply within {V2_WINDOW_MS} ms: {last}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info_v3(product: &str, pid: u16, length: u16, ids: &[u8]) -> DeviceInfo {
        DeviceInfo {
            path: "not-a-device".to_string(),
            key: "group-a".to_string(),
            vid: mchose_a7::V3_VID,
            pid,
            product: product.to_string(),
            usage_page: mchose_a7::PAGE,
            usage: mchose_a7::USAGE,
            input_len: length,
            output_len: length,
            feature_len: 0,
            input_report_ids: ids.to_vec(),
            output_report_ids: ids.to_vec(),
        }
    }

    fn info_v2(vid: u16, pid: u16, product: &str, feature: u16, path: &str) -> DeviceInfo {
        DeviceInfo {
            path: path.to_string(),
            key: "group-a".to_string(),
            vid,
            pid,
            product: product.to_string(),
            usage_page: mchose_a7::PAGE,
            usage: mchose_a7::USAGE,
            input_len: 0,
            output_len: 0,
            feature_len: feature,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    #[test]
    fn v3_wrong_product_pid_lengths_or_report_ids_are_refused_before_io() {
        let good = "MCHOSE A7 V3 Pro";
        for bad in [
            info_v3("MCHOSE A5 V3 Ultra+(3955)", 0x1018, 64, &[0x4D]),
            info_v3("MCHOSE A7 V3 Pro", 0x1015, 64, &[0x4D]),
            info_v3(good, 0x1018, 63, &[0x4D]),
            info_v3(good, 0x1018, 64, &[0x00]),
            info_v3(good, 0x1018, 64, &[0x4D, 0x00]),
        ] {
            let error = query_v3(&bad).unwrap_err();
            assert!(error.starts_with("E_MCHOSE_A7_V3: not an allowlisted"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }

    #[test]
    fn v2_wrong_product_feature_length_or_a7_pro_topology_is_refused_before_io() {
        let path_pro = r"\\?\hid#vid_5253&pid_1021&mi_02&col02#8&unit&0000";
        for bad in [
            info_v2(0x3837, 0x100B, "MCHOSE G7", 65, "x"),
            info_v2(0x3837, 0x100B, "MCHOSE A7 V2 Ultra", 64, "x"),
            info_v2(0x3837, 0x1018, "MCHOSE A7 V3 Pro", 65, "x"),
            info_v2(0x5253, 0x1021, "MCHOSE M7", 65, path_pro),
            info_v2(0x5253, 0x1021, "MCHOSE A7 Pro", 65, r"\\?\hid#vid_5253&pid_1021&mi_02&col03#a"),
        ] {
            let error = query_v2(&bad).unwrap_err();
            assert!(error.starts_with("E_MCHOSE_V2: collection/product/"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }
}