//! Live execution of the Dareu Jm battery query (active 03 then battery 04).

use std::time::{Duration, Instant};

use vov_core::protocols::dareu_jm;
use vov_core::protocols::Reading;

use crate::hid;

fn transact(
    device: &hid::Device,
    frame: &[u8],
    accept: impl Fn(&[u8]) -> bool,
    wait_ms: u64,
) -> Option<Vec<u8>> {
    if device.write_report(frame).is_err() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(17, step) {
            Ok(reply) => {
                if reply != frame && accept(&reply) {
                    return Some(reply);
                }
            }
            Err(_) => {}
        }
    }
}

/// Query a Dareu Jm collection (0x260D, FF02:0002, 17-byte in/out).
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.vid != dareu_jm::VID
        || info.usage_page != dareu_jm::PAGE
        || info.usage != dareu_jm::USAGE
        || info.input_len < dareu_jm::LEN
        || info.output_len < dareu_jm::LEN
    {
        return Err("E_DAREU: not a Dareu Jm 17-byte FF02:0002 collection".to_string());
    }
    let device = hid::open(&info.path)?;

    // Command 03: the official driver confirms the paired mouse is awake first.
    let active = dareu_jm::active_query();
    let mut awake = false;
    for _ in 0..2 {
        if transact(&device, &active, |r| dareu_jm::active_ok(r), 550).is_some() {
            awake = true;
            break;
        }
    }
    if !awake {
        return Err("E_DAREU: Jm active check (08 03) got no valid reply — device asleep or not paired".to_string());
    }

    // Command 04: level at byte 6, charge enum at byte 7.
    let battery = dareu_jm::battery_query();
    for _ in 0..2 {
        if let Some(reply) = transact(&device, &battery, |r| dareu_jm::parse_battery(r).is_ok(), 600) {
            return dareu_jm::parse_battery(&reply).map_err(|error| format!("E_DAREU: {}", error.text()));
        }
    }
    Err("E_DAREU: Jm battery query (08 04) got no valid reply".to_string())
}
