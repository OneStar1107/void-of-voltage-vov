//! Live execution of the ATK / VXE MouseInfo getMouseInfo (0x13) query.

use std::time::{Duration, Instant};

use vov_core::protocols::{atk_mouseinfo, Error, Reading};

use crate::hid;

fn send(device: &hid::Device, frame: &[u8; 64]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(_) => device.set_output_report(frame),
    }
}

/// Try the descriptor-proven report ids (row primary first, then 0B/08/06),
/// one write per id and at most 160 ms of reads per id. No configuration report.
pub fn query(row: &atk_mouseinfo::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len != atk_mouseinfo::REPORT_LEN || info.output_len != atk_mouseinfo::REPORT_LEN {
        return Err("E_ATK_MOUSEINFO: collection lacks the exact 64-byte Input/Output reports".to_string());
    }
    let report_ids = atk_mouseinfo::proven_report_ids(
        row, &info.input_report_ids, &info.output_report_ids,
    );
    if report_ids.is_empty() {
        return Err("E_ATK_MOUSEINFO: descriptor does not prove report id 0B/08/06 in both directions".to_string());
    }
    let device = hid::open(&info.path)?;
    for _ in 0..16 {
        if device.read_report(atk_mouseinfo::REPORT_LEN as usize, 1).is_err() {
            break;
        }
    }
    let mut last = "no reply".to_string();
    for report_id in report_ids {
        let frame = atk_mouseinfo::request(report_id);
        if let Err(error) = send(&device, &frame) {
            last = format!("report {:02X} write failed: {error}", report_id);
            continue;
        }
        let deadline = Instant::now() + Duration::from_millis(160);
        let mut reads = 0;
        while reads < 4 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            reads += 1;
            let step = left.as_millis().clamp(20, 120) as u32;
            match device.read_report(atk_mouseinfo::REPORT_LEN as usize, step) {
                Ok(reply) => {
                    if reply.len() != atk_mouseinfo::REPORT_LEN as usize {
                        last = format!("report {:02X} gave {} bytes, expected 64", report_id, reply.len());
                        continue;
                    }
                    match atk_mouseinfo::parse(&reply, report_id, row.wired) {
                        Ok(reading) => return Ok(reading),
                        Err(Error::NoReading(detail)) => {
                            return Err(format!("E_ATK_MOUSEINFO {}: {detail}", row.name));
                        }
                        Err(error) => last = format!("report {:02X}: {}", report_id, error.text()),
                    }
                }
                Err(error) => {
                    last = error;
                    break;
                }
            }
        }
    }
    Err(format!("E_ATK_MOUSEINFO {}: {last}", row.name))
}

