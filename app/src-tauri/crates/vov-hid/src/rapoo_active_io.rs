//! Rapoo 24AE GEN1_BA active battery query — one read-only 0xBA report.
//!
//! Facts: Octans `engine/family_request.c` (`octans_proto_build_rapoo_gen1_ba`,
//! `octans_proto_rapoo_gen1_target`, the VAR_RAPOO_GEN1_BA branch) and
//! X-Battery `rapoo_legacy.rs` (24AE:1851) / `rapoo_office.rs` (24AE:1870).
//! This module sends only the battery query (`BA <target> AA`, zero padding);
//! no setting, DPI, polling-rate, pairing or firmware byte is ever sent. The
//! reply parser lives in vov-core with the rest of the wire layout.

use std::thread::sleep;
use std::time::{Duration, Instant};

use vov_core::protocols::rapoo::{self, Family, Row};
use vov_core::protocols::Reading;

use crate::hid;

const REPLY_WINDOW_MS: u64 = 650;
const POLL_GAP_MS: u64 = 20;
const DRAIN_READS: usize = 8;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

/// WriteFile is the interrupt/output path X-Battery's legacy reader uses;
/// HidD_SetOutputReport is the control transfer its office reader uses.
fn write_query(device: &hid::Device, request: &[u8]) -> Result<(), String> {
    match device.write_report(request) {
        Ok(()) => Ok(()),
        Err(write_error) => device
            .set_output_report(request)
            .map_err(|control_error| format!("{write_error}; {control_error}")),
    }
}

/// After one query, look for the 0xBA reply on GET_INPUT_REPORT and in the
/// input queue (where Octans also accepts the BB status push). Non-matching
/// reports are ignored until the bounded window closes.
fn wait_for_reply(device: &hid::Device, input_len: usize, window: Duration) -> Option<Reading> {
    let deadline = Instant::now() + window;
    loop {
        if let Ok(reply) = device.get_input_report(rapoo::GEN1_INPUT_ID, input_len) {
            if let Ok(reading) = rapoo::parse_gen1_ba(&reply) {
                return Some(reading);
            }
        }
        if let Ok(frame) = device.read_report(input_len, 15) {
            if let Ok(reading) = rapoo::parse_gen1_ba(&frame) {
                return Some(reading);
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_millis(POLL_GAP_MS));
    }
}

/// Query one exact row registered as Family::Gen1Ba (FF00:000E). The request
/// length is the collection's OutputReportByteLength (32 for 24AE:1870, 33
/// for the 33-byte rows, 64 where Octans lists 64). If a 32-byte write is
/// refused, or is accepted but stays silent, the 33-byte Octans form is tried.
/// A non-wired FF route is retried once as A5, exactly as Octans does.
pub fn query_gen1(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if row.family != Family::Gen1Ba
        || info.vid != row.vid
        || info.pid != row.pid
        || info.usage_page != row.page
        || info.usage != row.usage
    {
        return Err("E_RAPOO_GEN1: not a registered Rapoo GEN1_BA FF00:000E row".to_string());
    }
    if info.input_len < 3 || info.output_len < 32 {
        return Err(format!(
            "E_RAPOO_GEN1: input_len {} / output_len {} (need >=3 / >=32)",
            info.input_len, info.output_len
        ));
    }
    let input_len = info.input_len as usize;
    let output_len = info.output_len as usize;
    let device = hid::open(&info.path)?;
    drain_stale(&device, input_len);

    let first = rapoo::gen1_ba_request(row.pid, output_len, false)
        .ok_or_else(|| "E_RAPOO_GEN1: unsupported output report length".to_string())?;
    let retry_route = first[1] == 0xFF && row.conn != "usb";
    let mut requests: Vec<Vec<u8>> = vec![first];
    if retry_route {
        if let Some(request) = rapoo::gen1_ba_request(row.pid, output_len, true) {
            requests.push(request);
        }
    }
    if output_len == 32 {
        if let Some(request) = rapoo::gen1_ba_request(row.pid, 33, false) {
            requests.push(request);
        }
    }

    let mut last_error = "E_RAPOO_GEN1: no battery reply".to_string();
    for request in requests {
        let sent = write_query(&device, &request);
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        if let Some(reading) = wait_for_reply(&device, input_len, Duration::from_millis(REPLY_WINDOW_MS)) {
            return Ok(reading);
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_active_reader_only_sends_the_documented_battery_query() {
        // The query builder is the only request source this module uses; pin
        // the entry points so a later edit cannot add a setting write.
        let source = include_str!("rapoo_active_io.rs");
        assert!(source.contains("gen1_ba_request("));
        assert!(source.contains("write_query(&device, &request)"));
        assert!(source.contains("parse_gen1_ba("));
        // Assemble the forbidden API names at run time so this test's own
        // text is not what include_str! sees (same pattern as rapoo_io).
        assert!(!source.contains(&["set", "feature"].join("_")));
        assert!(!source.contains(&["get", "feature"].join("_")));
        assert!(source.contains("set_output_report"), "only the control-transfer fallback may write the query");
    }
}
