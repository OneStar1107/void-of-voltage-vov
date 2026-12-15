//! Live execution of the Corsair Headset V2 (Bragi) battery/charge GETs.
//!
//! Only read-only property GETs are sent: 0x0F battery on every row and 0x10
//! charge on the Virtuoso SE/XT rows where it was measured. No heartbeat /
//! firmware session, no software-mode switch and no LED wake is used.

use std::time::{Duration, Instant};

use vov_core::protocols::corsair_bragi;
use vov_core::protocols::corsair_headset::{self as ch, Row};
use vov_core::protocols::Reading;

use crate::hid;

const REPLY_WINDOW_MS: u64 = 650;
const DRAIN_READS: usize = 8;

fn drain_stale(device: &hid::Device, read_len: usize) {
    for _ in 0..DRAIN_READS {
        if device.read_report(read_len, 1).is_err() {
            break;
        }
    }
}

fn wait_for_raw(
    device: &hid::Device,
    read_len: usize,
    wait: Duration,
    accept: impl Fn(u16) -> bool,
    last_error: &mut String,
) -> Option<u16> {
    let deadline = Instant::now() + wait;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        match device.read_report(read_len, step) {
            Ok(reply) => match corsair_bragi::parse_raw(&reply) {
                Ok(raw) if accept(raw) => return Some(raw),
                Ok(raw) => *last_error = format!("E_CORSAIR_HEADSET: unusable reply value {raw}"),
                Err(error) => *last_error = format!("E_CORSAIR_HEADSET: {}", error.text()),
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

fn send_and_wait(
    device: &hid::Device,
    frame: &[u8],
    read_len: usize,
    accept: impl Fn(u16) -> bool,
    last_error: &mut String,
) -> Option<u16> {
    let sent = match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(write_error) => match device.set_output_report(frame) {
            Ok(()) => Ok(()),
            Err(control_error) => Err(format!("{write_error}; {control_error}")),
        },
    };
    if let Err(error) = sent {
        *last_error = error;
        return None;
    }
    wait_for_raw(
        device,
        read_len,
        Duration::from_millis(REPLY_WINDOW_MS),
        accept,
        last_error,
    )
}

fn ask_value(
    device: &hid::Device,
    row: &Row,
    info: &hid::DeviceInfo,
    read_len: usize,
    route: u8,
    prop: u8,
    accept: impl Fn(u16) -> bool + Copy,
    last_error: &mut String,
) -> Option<u16> {
    if !row.bare_only && info.output_len >= ch::FRAMED_LEN as u16 {
        let frame = ch::framed_request(route, prop);
        if let Some(raw) = send_and_wait(device, &frame, read_len, accept, last_error) {
            return Some(raw);
        }
    }
    let frame = ch::bare_request(route, prop);
    send_and_wait(device, &frame, read_len, accept, last_error)
}

/// Query one exact Corsair Headset V2 collection. Battery is mandatory; the
/// Virtuoso charge GET is best-effort and leaves charging unknown if silent.
pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < ch::MIN_OUTPUT_LEN
        || info.input_len < 5
        || !ch::row_matches(row, info.vid, info.pid, info.usage_page, info.usage, &info.product)
    {
        return Err("E_CORSAIR_HEADSET: not a Corsair Headset V2 FF42:0001 collection".to_string());
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    drain_stale(&device, read_len);
    let mut last_error = "E_CORSAIR_HEADSET: no reply".to_string();
    for &route in row.routes {
        let Some(raw) = ask_value(
            &device, row, info, read_len, route, ch::PROP_BATTERY,
            |v| (1..=1000).contains(&v), &mut last_error,
        ) else {
            continue;
        };
        let level = ch::battery_percent(raw).map_err(|error| format!("E_CORSAIR_HEADSET: {}", error.text()))?;
        let charging = if row.charge_known {
            ask_value(
                &device, row, info, read_len, route, ch::PROP_CHARGE,
                |v| v == 1 || v == 2, &mut last_error,
            ).and_then(ch::charge_state)
        } else {
            None
        };
        let charge_note = match charging {
            Some(true) => "charging",
            Some(false) => "on battery",
            None => "unknown",
        };
        return Ok(Reading::new(
            level,
            charging,
            format!(
                "Corsair Headset V2 GET 0x0F route 0x{:02X}: raw {} -> {}% (charge {})",
                route, raw, level, charge_note
            ),
        ));
    }
    Err(last_error)
}
