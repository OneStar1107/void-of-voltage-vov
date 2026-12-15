//! Live single-step read for the SteelSeries A-tier 2.4G receivers (64-byte output).
//!
//! Flow (Octans run_feature_or_output_live / hid_query_tx_ctx): drain up to 32
//! stale input reports (8 ms each), write the fixed status query with
//! HidD_SetOutputReport first and overlapped WriteFile as the fallback, then
//! read up to 4 reports (150 ms each) and return the first one a parser accepts.
//! Only battery-status queries are ever sent.

use vov_core::protocols::steelseries as ss;
use vov_core::protocols::Reading;

use crate::hid;

const QUERY_ATTEMPTS: usize = 4;
const READ_TIMEOUT_MS: u32 = 150;

/// True when this collection belongs to one of the registered exact rows.
pub fn row_for(info: &hid::DeviceInfo) -> Option<&'static ss::Row> {
    if info.output_len < 64 {
        return None;
    }
    ss::row_for(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
    )
}

pub fn query(row: &ss::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 64 {
        return Err("E_STEELSERIES: collection has no 64-byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    // PROTO_F_DRAIN_FIRST: drop up to 32 stale reports before sending the query.
    for _ in 0..32 {
        match device.read_report(read_len, 8) {
            Ok(report) if !report.is_empty() => continue,
            _ => break,
        }
    }
    let frame = ss::request(row.variant, info.output_len as usize);
    if let Err(first_error) = device.set_output_report(&frame) {
        device.write_report(&frame).map_err(|second_error| {
            format!("E_STEELSERIES: write failed ({first_error}; {second_error})")
        })?;
    }
    let mut last_error = format!("E_STEELSERIES: {} did not answer", row.name);
    for _ in 0..QUERY_ATTEMPTS {
        match device.read_report(read_len, READ_TIMEOUT_MS) {
            Ok(reply) => match ss::parse(row.variant, &reply) {
                Ok(reading) => return Ok(reading),
                Err(error) => last_error = format!("E_STEELSERIES: {}", error.text()),
            },
            Err(error) => last_error = format!("E_STEELSERIES: {error}"),
        }
    }
    Err(last_error)
}
