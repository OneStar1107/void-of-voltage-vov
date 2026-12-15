//! Live execution of the EVO80 2.4G battery query (VIA custom value 7 first,
//! then a bounded PMO session; the PMO session is always exited).
//!
//! Facts from X-Battery / BatteryHub / HaloBattery as recorded in
//! vov_core::protocols::evo_keyboard.

use std::time::{Duration, Instant};

use vov_core::protocols::evo_keyboard::{self as evo, PMO_EXIT, PMO_READ, PMO_START};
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
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(33, step) {
            Ok(reply) => {
                if accept(&reply) {
                    return Some(reply);
                }
            }
            Err(_) => {
                // Timeout or transient read error: keep polling until the deadline.
            }
        }
    }
}

/// Query an EVO80 receiver collection (33-byte in/out, FF60:0061).
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.vid != evo::VID
        || info.pid != evo::PID
        || info.usage_page != evo::PAGE
        || info.usage != evo::USAGE
        || info.input_len < evo::REPORT_LEN
        || info.output_len < evo::REPORT_LEN
    {
        return Err("E_EVO: not the EVO80 33-byte management collection".to_string());
    }
    let device = hid::open(&info.path)?;

    // 1) VIA custom get 7: at most two attempts; a FF answer means "not handled".
    let via = evo::via_query();
    for _ in 0..2 {
        if let Some(reply) = transact(&device, &via, |r| evo::via_percent(r).is_some() || evo::via_rejected(r), 450) {
            if let Some(percent) = evo::via_percent(&reply) {
                return Ok(Reading::new(
                    percent,
                    None,
                    format!("EVO80 VIA custom value 7 -> {percent}% (charging unknown)"),
                ));
            }
            if evo::via_rejected(&reply) {
                break;
            }
        }
    }

    // 2) PMO session: START (twice at most) -> READ -> EXIT always.
    let start = evo::pmo_frame(PMO_START);
    let mut started = false;
    for _ in 0..2 {
        if transact(&device, &start, |r| evo::pmo_ok(r, PMO_START), 450).is_some() {
            started = true;
            break;
        }
    }
    let mut percent: Option<u8> = None;
    let mut read_error: Option<String> = None;
    if started {
        let read = evo::pmo_frame(PMO_READ);
        match transact(&device, &read, |r| evo::pmo_percent(r).is_some(), 450) {
            Some(reply) => percent = evo::pmo_percent(&reply),
            None => read_error = Some("E_EVO: PMO battery read got no valid reply".to_string()),
        }
    }
    let stop = evo::pmo_frame(PMO_EXIT);
    let exited = transact(&device, &stop, |r| evo::pmo_ok(r, PMO_EXIT), 450).is_some();
    if !exited {
        // Best effort: one more exit send; never publish a level when the session
        // exit was not confirmed.
        let _ = device.write_report(&stop);
        return Err("E_EVO: PMO session exit was not confirmed".to_string());
    }
    if let Some(percent) = percent {
        return Ok(Reading::new(
            percent,
            None,
            format!("EVO80 PMO battery -> {percent}% (charging unknown)"),
        ));
    }
    Err(read_error.unwrap_or_else(|| "E_EVO: neither VIA nor PMO answered; EVO80 recognised".to_string()))
}
