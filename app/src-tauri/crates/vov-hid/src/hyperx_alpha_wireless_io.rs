//! Live execution of the read-only HyperX Cloud Alpha Wireless sequence.
//!
//! Sequence: link (21 BB 03) -> battery (21 BB 0B) -> optional charging
//! (21 BB 0C) -> mandatory link re-check (21 BB 03). Nothing is published when
//! the final link check fails or says off, because the dongle can retain a stale
//! cached percentage after the headset powers off.

use std::time::{Duration, Instant};

use vov_core::protocols::hyperx_alpha_wireless as alpha;
use vov_core::protocols::{Error, Reading};

use crate::hid;

const TAG: &str = "E_HYPERX_ALPHA: ";
const DRAIN_READS: usize = 16;
const LINK_WINDOW_MS: u64 = 800;
const BATTERY_WINDOW_MS: u64 = 900;
const CHARGE_WINDOW_MS: u64 = 450;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn send_query(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    // 公开协议资料 uses HidD_SetOutputReport for TX_OUTPUT_REPORT; an interrupt write
    // is the documented fallback when the control pipe rejects the report.
    match device.set_output_report(frame) {
        Ok(()) => Ok(()),
        Err(control_error) => device
            .write_report(frame)
            .map_err(|interrupt_error| format!("{control_error}; {interrupt_error}")),
    }
}

fn ask<T>(
    device: &hid::Device,
    read_len: usize,
    frame: &[u8],
    window_ms: u64,
    parse: impl Fn(&[u8]) -> Result<T, Error>,
    last_error: &mut String,
) -> Option<T> {
    last_error.clear();
    drain_stale(device, read_len);
    if let Err(error) = send_query(device, frame) {
        *last_error = error;
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(window_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match parse(&reply) {
                Ok(value) => return Some(value),
                Err(error) => *last_error = error.text(),
            },
            Err(error) => {
                if !error.contains("did not answer") {
                    *last_error = error;
                    return None;
                }
            }
        }
    }
}

fn explain(last_error: &str, fallback: &str) -> String {
    if last_error.is_empty() {
        fallback.to_string()
    } else {
        last_error.to_string()
    }
}

/// Query one strictly admitted Cloud Alpha Wireless collection.
pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    if !alpha::eligible(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        info.input_len,
        info.output_len,
        info.feature_len,
        &info.path,
    ) {
        return Err(format!(
            "{TAG}collection is not FF43:0202 mi_03 col01 with 31-byte in/out and no feature report"
        ));
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(alpha::REPORT_LEN);
    let mut last_error = String::new();

    let link = alpha::link_request();
    let Some(connected) = ask(
        &device,
        read_len,
        &link,
        LINK_WINDOW_MS,
        alpha::parse_link,
        &mut last_error,
    ) else {
        return Err(format!(
            "{TAG}link query (21 BB 03) got no valid reply: {}",
            explain(&last_error, "timeout")
        ));
    };
    if !connected {
        return Err(format!("{TAG}link query reports headset off/unlinked (state 1)"));
    }

    let battery = alpha::battery_request();
    let Some(mut reading) = ask(
        &device,
        read_len,
        &battery,
        BATTERY_WINDOW_MS,
        alpha::parse_battery,
        &mut last_error,
    ) else {
        return Err(format!(
            "{TAG}battery query (21 BB 0B) got no fresh level: {}",
            explain(&last_error, "timeout")
        ));
    };

    let charge = alpha::charging_request();
    match ask(
        &device,
        read_len,
        &charge,
        CHARGE_WINDOW_MS,
        alpha::parse_charging,
        &mut last_error,
    ) {
        Some(flag) => reading.charging = Some(flag),
        None => reading.note.push_str(&format!(
            "; charging query (21 BB 0C) unanswered; charge unknown ({})",
            explain(&last_error, "timeout")
        )),
    }

    let Some(still_connected) = ask(
        &device,
        read_len,
        &link,
        LINK_WINDOW_MS,
        alpha::parse_link,
        &mut last_error,
    ) else {
        return Err(format!(
            "{TAG}final link recheck (21 BB 03) got no valid reply; cached battery discarded: {}",
            explain(&last_error, "timeout")
        ));
    };
    if !still_connected {
        return Err(format!(
            "{TAG}final link recheck reports headset off/unlinked (state 1); cached battery discarded"
        ));
    }
    reading.note.push_str("; final link recheck confirms connected");
    Ok(reading)
}
