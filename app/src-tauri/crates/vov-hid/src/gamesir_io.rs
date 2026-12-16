//! Live execution of GameSir read-only battery status queries.

use std::time::{Duration, Instant};
use vov_core::protocols::{gamesir, Reading};
use crate::hid;

fn read_until(device: &hid::Device, len: usize, wait_ms: u64, accept: impl Fn(&[u8]) -> Option<Reading>) -> Option<Reading> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { return None; }
        let step = left.as_millis().clamp(20, 120) as u32;
        if let Ok(reply) = device.read_report(len, step) {
            if let Some(reading) = accept(&reply) { return Some(reading); }
        }
    }
}

/// Returns (reading, zh, en) for a GameSir gamepad collection.
pub fn query(info: &hid::DeviceInfo) -> Result<(Reading, &'static str, &'static str), String> {
    if info.vid != gamesir::VID { return Err("E_GAMESIR: not GameSir".into()); }
    let (status_pads, sapjoy_pads) = gamesir::status_pad_models();
    if let Some(&(_, zh, en)) = status_pads.iter().find(|(pid, _, _)| *pid == info.pid) {
        if info.usage_page != 0xFF7A || info.usage != 0x0001 || info.input_len < 65 || info.output_len < 65 {
            return Err("E_GAMESIR: status-pad FF7A:0001 65-byte collection not found".into());
        }
        let device = hid::open(&info.path)?;
        let req = gamesir::status_pad_request();
        if device.write_report(&req).is_err() { let _ = device.set_output_report(&req); }
        let reading = read_until(&device, 65, 700, |r| gamesir::parse_status_pad(r).ok())
            .ok_or_else(|| "E_GAMESIR: no valid FF7A battery reply".to_string())?;
        return Ok((reading, zh, en));
    }
    if let Some(&(_, zh, en)) = sapjoy_pads.iter().find(|(pid, _, _)| *pid == info.pid) {
        if info.usage_page != 0xFFA0 || info.input_len < 64 || info.output_len < 32 {
            return Err("E_GAMESIR: FFA0 status collection not found".into());
        }
        let device = hid::open(&info.path)?;
        let req = gamesir::sapjoy_request();
        if device.write_report(&req).is_err() { let _ = device.set_output_report(&req); }
        let reading = read_until(&device, 64, 700, |r| gamesir::parse_sapjoy(r).ok())
            .ok_or_else(|| "E_GAMESIR: no valid FFA0 battery reply".to_string())?;
        return Ok((reading, zh, en));
    }
    if let Some(&(_, zh, en, cmd)) = gamesir::REPORT12.iter().find(|(pid, _, _, _)| *pid == info.pid) {
        if info.usage_page != 0xFFF0 || info.usage != 0x0040 || info.input_len < 64 || info.output_len < 64 {
            return Err("E_GAMESIR: FFF0:0040 64-byte collection not found".into());
        }
        if info.pid == 0x0575 && !info.product.to_ascii_lowercase().contains("cyclone") {
            return Err("E_GAMESIR: 3537:0575 is not a Cyclone product".into());
        }
        let device = hid::open(&info.path)?;
        let req = gamesir::report12_request(cmd);
        if device.write_report(&req).is_err() { let _ = device.set_output_report(&req); }
        let reading = read_until(&device, 64, 700, |r| gamesir::parse_report12(r).ok())
            .ok_or_else(|| "E_GAMESIR: no valid FFF0 input report 0x12".to_string())?;
        return Ok((reading, zh, en));
    }
    Err("E_GAMESIR: unsupported model/PID".into())
}