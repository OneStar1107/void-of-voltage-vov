//! Live execution of the single-query HyperX subset (GEN1 / GEN2 / HASTE2 / ALPHA2).

use std::time::{Duration, Instant};

use vov_core::protocols::hyperx::{self as hx};
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(row: &hx::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 52 {
        return Err("E_HYPERX: collection has no 52+ byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let frame = hx::request(row.variant, info.output_len as usize);
    let read_len = (info.input_len as usize).max(64);
    let mut last_error = "E_HYPERX: no reply".to_string();
    // HidD_SetOutputReport first, then an interrupt WriteFile (公开协议资料' order).
    for method in 0..2 {
        let sent = if method == 0 {
            device.set_output_report(&frame)
        } else {
            device.write_report(&frame)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        let deadline = Instant::now() + Duration::from_millis(650);
        while Instant::now() < deadline {
            let step = deadline.saturating_duration_since(Instant::now()).as_millis().clamp(20, 140) as u32;
            match device.read_report(read_len, step) {
                Ok(reply) => match hx::parse(row.variant, &reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = format!("E_HYPERX: {}", error.text()),
                },
                Err(error) => {
                    last_error = error;
                }
            }
        }
    }
    Err(last_error)
}

/// True when this collection can be queried by the HyperX simple subset.
pub fn supports(info: &hid::DeviceInfo) -> bool {
    info.output_len >= 52
        && hx::ROWS.iter().any(|row| hx::row_matches(row, info.vid, info.pid, info.usage_page, info.usage))
}

