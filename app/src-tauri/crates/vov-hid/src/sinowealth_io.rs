//! Live execution of the Sinowealth 65-byte feature protocol.

use std::time::Duration;

use vov_core::protocols::sinowealth;
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let flen = info.feature_len as usize;
    if flen < 64 || flen > 128 {
        return Err("E_SINO: collection has no 64-byte feature report".to_string());
    }
    let device = hid::open(&info.path)?;
    let frame = sinowealth::feature_write_frame(flen);
    device.set_feature(&frame)?;
    std::thread::sleep(Duration::from_millis(90));
    let answer = device.get_feature(flen.max(64))?;
    sinowealth::parse(&answer).map_err(|error| format!("E_SINO: {}", error.text()))
}
