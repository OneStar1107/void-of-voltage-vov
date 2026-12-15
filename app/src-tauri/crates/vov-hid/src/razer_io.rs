//! Live execution of the Razer 90-byte feature-report battery/charge reads.

use std::thread;
use std::time::Duration;

use vov_core::protocols::razer::{self, Reply};
use vov_core::protocols::Reading;

use crate::hid;

fn transact(device: &hid::Device, flen: usize, tid: u8, cmd: u8, size: u8) -> Reply {
    let Some(frame) = razer::report(flen, tid, cmd, size) else { return Reply::Ignore; };
    for attempt in 0..5 {
        if device.set_feature(&frame).is_err() { return Reply::Ignore; }
        thread::sleep(Duration::from_millis(if attempt == 0 { 15 } else { 40 }));
        let Ok(resp) = device.get_feature(flen) else { continue; };
        match razer::decode(&resp, tid, cmd, size) {
            Reply::Busy => continue,
            other => return other,
        }
    }
    Reply::Busy
}

fn clean_name(product: &str) -> String {
    let mut n = product.trim().to_string();
    for suffix in [" Dongle", " (Wired)", " (Wireless)", " Wireless Receiver", " Receiver", " HyperSpeed Dongle"] {
        if n.len() > suffix.len() && n.ends_with(suffix) {
            n.truncate(n.len() - suffix.len());
        }
    }
    if n.is_empty() { "Razer 设备".to_string() } else { n }
}

fn kind_for(info: &hid::DeviceInfo) -> &'static str {
    if razer::keyboard_tid(info.pid).is_some() || info.usage == 0x0006 { return "keyboard"; }
    if info.usage == 0x0002 { return "mouse"; }
    let lower = info.product.to_ascii_lowercase();
    if lower.contains("keyboard") || lower.contains("blackwidow") || lower.contains("huntsman") || lower.contains("ornata") || lower.contains("deathstalker") {
        "keyboard"
    } else {
        "mouse"
    }
}

/// Returns (reading, display name, kind). Tries the candidate transaction ids
/// (keyboard table's single tid, otherwise mouse list) and retries busy replies.
pub fn query(info: &hid::DeviceInfo) -> Result<(Reading, String, &'static str), String> {
    let flen = info.feature_len as usize;
    if !(90..=128).contains(&flen) {
        return Err("E_RAZER: collection has no 90/91-byte feature report".to_string());
    }
    let device = hid::open(&info.path)?;
    let tids: Vec<u8> = match razer::keyboard_tid(info.pid) {
        Some(t) => vec![t],
        None => razer::MOUSE_TIDS.to_vec(),
    };
    let mut last_error = "E_RAZER: no reply".to_string();
    for tid in tids {
        let reply = transact(&device, flen, tid, razer::BATTERY_CMD, 2);
        match razer::parse_battery(&reply) {
            Ok(mut reading) => {
                let charge = transact(&device, flen, tid, razer::CHARGE_CMD, 2);
                let charging = razer::parse_charge(&charge);
                if charging.is_some() {
                    reading.charging = charging;
                    reading.note.push_str(if charging == Some(true) { ", charging" } else { ", not charging" });
                }
                return Ok((reading, clean_name(&info.product), kind_for(info)));
            }
            Err(error) => {
                last_error = format!("E_RAZER: {}", error.text());
                if matches!(reply, Reply::Offline | Reply::Unsupported) { break; }
            }
        }
    }
    Err(last_error)
}
