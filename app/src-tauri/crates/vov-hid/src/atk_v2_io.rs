//! Live execution of the ATK / VXE 0xFF05 V2 mouse queries (battery 0x07, charge 0x0F, identity 0x4A).

use std::time::{Duration, Instant};

use vov_core::protocols::atk_v2::{self as v2};
use vov_core::protocols::Reading;

use crate::hid;

fn read_for<T>(device: &hid::Device, wait_ms: u64, mut accept: impl FnMut(&[u8]) -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 120) as u32;
        if let Ok(reply) = device.read_report(64, step) {
            if let Some(value) = accept(&reply) {
                return Some(value);
            }
        }
    }
}

fn send(device: &hid::Device, frame: &[u8; 64]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(_) => device.set_output_report(frame),
    }
}

/// Returns (reading, display name). Tries the preferred target then the other one
/// (sources disagree on whether some Nearlink/wired PIDs address target 0 or 1).
pub fn query(row: &v2::Row, info: &hid::DeviceInfo) -> Result<(Reading, String), String> {
    if info.output_len < 64 || info.input_len < 8 {
        return Err("E_ATK: collection has no 64-byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let targets = if row.target == 1 { [1u8, 0u8] } else { [0u8, 1u8] };
    let mut last_error = "E_ATK: no reply".to_string();
    for target in targets {
        let battery_frame = v2::frame(target, v2::CMD_BATTERY, &[]);
        if let Err(error) = send(&device, &battery_frame) {
            last_error = error;
            continue;
        }
        let battery = read_for(&device, 650, |reply| v2::parse_battery(reply).ok());
        let Some(reading) = battery else { continue; };
        // Charging: 0x0F; 1 or 0x3B means charging.
        let mut charging = None;
        let charge_frame = v2::frame(target, v2::CMD_CHARGE, &[]);
        if send(&device, &charge_frame).is_ok() {
            charging = read_for(&device, 350, |reply| v2::parse_charge(reply));
        }
        // Identity (0x4A) is optional and only used for a precise display name.
        let mut name = row.name.to_string();
        let id_frame = v2::frame(target, v2::CMD_IDENTIFY, &[]);
        if send(&device, &id_frame).is_ok() {
            if let Some(id) = read_for(&device, 350, |reply| v2::parse_identity(reply)) {
                if let Some(found) = v2::identity_name(Some(id)) {
                    name = found.to_string();
                }
            }
        }
        let level = reading.battery;
        let mut note = reading.note;
        if let Some(on) = charging {
            note.push_str(if on { ", charging" } else { ", not charging" });
        }
        return Ok((Reading::new(level, charging, note), name));
    }
    Err(last_error)
}
