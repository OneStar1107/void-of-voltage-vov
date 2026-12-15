//! Live VGN kc2 wireless receiver query: one 64-byte Output Report B3 06,
//! answered by Input Report B4 06. No settings or other reports are sent.

use std::time::{Duration, Instant};

use vov_core::protocols::vgn_kc2;
use vov_core::protocols::Reading;

use crate::hid;

const READ_WINDOW_MS: u64 = 700;

/// Query one VGN kc2 receiver collection. The exact VID:PID row, FFC1:0001
/// collection, 64-byte input/output capacities and the documented interface
/// number must all match before the handle is opened.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let Some(row) = vgn_kc2::row_for(info.vid, info.pid, info.usage_page, info.usage) else {
        return Err("E_VGN_KC2: not a VGN kc2 receiver collection".to_string());
    };
    if info.input_len != vgn_kc2::REPORT_LEN || info.output_len != vgn_kc2::REPORT_LEN {
        return Err(format!(
            "E_VGN_KC2: {} needs 64-byte input and output reports (got {} / {})",
            row.name, info.input_len, info.output_len
        ));
    }
    if !vgn_kc2::interface_matches(row, &info.path) {
        return Err(format!(
            "E_VGN_KC2: {} is documented on interface {}, not this collection path",
            row.name, row.interface
        ));
    }
    let device = hid::open(&info.path)?;
    device.write_report(&vgn_kc2::request())?;
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(vgn_kc2::REPORT_BYTES, step) {
            Ok(reply) => match vgn_kc2::parse(&reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = error.text(),
            },
            Err(error) => last = error,
        }
    }
    Err(format!("E_VGN_KC2: {} did not answer: {last}", row.name))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info(pid: u16, page: u16, usage: u16, input: u16, output: u16, path: &str) -> DeviceInfo {
        DeviceInfo {
            path: path.to_string(),
            key: "group-a".to_string(),
            vid: vgn_kc2::VID,
            pid,
            product: "2.4G Receiver".to_string(),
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
    fn wrong_row_collection_lengths_or_interface_are_refused_before_any_io() {
        let path1 = r"\\?\hid#vid_391d&pid_1a20&mi_01&col01#a";
        for bad in [
            info(0x1A37, 0xFFC1, 1, 64, 64, path1),
            info(0x1A20, 0xFF01, 1, 64, 64, path1),
            info(0x1A20, 0xFFC1, 2, 64, 64, path1),
            info(0x1A20, 0xFFC1, 1, 65, 64, path1),
            info(0x1A20, 0xFFC1, 1, 64, 63, path1),
            info(0x1A20, 0xFFC1, 1, 64, 64, r"\\?\hid#vid_391d&pid_1a20&mi_00&col01#a"),
            info(0x1A3E, 0xFFC1, 1, 64, 64, r"\\?\hid#vid_391d&pid_1a3e&mi_01&col01#a"),
        ] {
            let error = query(&bad).unwrap_err();
            assert!(error.starts_with("E_VGN_KC2:"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }
}
