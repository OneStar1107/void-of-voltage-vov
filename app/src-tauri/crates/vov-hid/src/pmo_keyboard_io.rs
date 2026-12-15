//! Live PMO RDR keyboard query: start -> device-info (receiver) -> battery -> stop.
use std::time::{Duration, Instant};
use vov_core::protocols::{pmo_keyboard as pmo, Reading};
use crate::hid;

fn exchange(device: &hid::Device, req: &[u8], cmd: u8, rb: u16, wait_ms: u64) -> Option<Vec<u8>> {
    let sent = device.write_report(req).or_else(|_| device.set_output_report(req));
    if sent.is_err() { return None; }
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        let step = left.as_millis().clamp(15, 90) as u32;
        if let Ok(raw) = device.read_report(rb as usize, step) {
            if pmo::reply(&raw, cmd, rb).is_some() { return Some(raw); }
        }
    }
    None
}

pub fn query(info: &hid::DeviceInfo, report_bytes: u16) -> Result<(Reading, String), String> {
    if info.input_len != report_bytes || info.output_len != report_bytes {
        return Err("E_PMO: collection does not have the proven 33/65-byte reports".to_string());
    }
    let device = hid::open(&info.path)?;
    for _ in 0..16 {
        if device.read_report(report_bytes as usize, 1).is_err() { break; }
    }
    let start = pmo::request(pmo::CMD_START, 56, report_bytes);
    if exchange(&device, &start, pmo::CMD_START, report_bytes, 350).is_none() {
        return Err("E_PMO: RDR start-comm got no valid reply".to_string());
    }
    let result: Result<(String, u8), String> = (|| {
        let model = if info.pid == pmo::RECEIVER_PID {
            let info_req = pmo::request(pmo::CMD_INFO, 56, report_bytes);
            let info_raw = exchange(&device, &info_req, pmo::CMD_INFO, report_bytes, 500)
                .ok_or_else(|| "E_PMO: device-info got no valid reply".to_string())?;
            pmo::model_from_info(&info_raw, report_bytes)
                .ok_or_else(|| "E_PMO: shared receiver keyboardType/USB ID is not a PMO model".to_string())?
        } else {
            pmo::wired_names(info.pid).map(|(_, en)| en)
                .ok_or_else(|| "E_PMO: unknown wired PID".to_string())?
        };
        let bat_req = pmo::request(pmo::CMD_BATTERY, 24, report_bytes);
        let bat_raw = exchange(&device, &bat_req, pmo::CMD_BATTERY, report_bytes, 700)
            .ok_or_else(|| "E_PMO: battery query got no valid reply".to_string())?;
        let level = pmo::battery_from_reply(&bat_raw, report_bytes).map_err(|e| format!("E_PMO: {}", e.text()))?;
        Ok((model.to_string(), level))
    })();
    let stop = pmo::request(pmo::CMD_STOP, 56, report_bytes);
    let _ = device.write_report(&stop).or_else(|_| device.set_output_report(&stop));
    result.map(|(model, level)| (pmo::reading(level, &model), model))
}
