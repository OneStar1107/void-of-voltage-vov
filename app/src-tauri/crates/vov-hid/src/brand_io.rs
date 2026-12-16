//! Read-only queries for Jabra, JBL and Lenovo devices.

use std::time::Duration;
use vov_core::protocols::{jabra, jbl, lenovo, Reading};
use crate::hid;

fn send(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(error) => device.set_output_report(frame).map_err(|fallback| format!("{error}; {fallback}")),
    }
}

pub fn jabra_query(info: &hid::DeviceInfo, row: &jabra::Row) -> Result<Reading, String> {
    if info.output_len < 64 || info.input_len < 7 {
        return Err("E_JABRA: collection has no 64-byte report envelope".to_string());
    }
    let device = hid::open(&info.path)?;
    send(&device, &jabra::battery_query(1))?;
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(30));
        let Ok(reply) = device.read_report((info.input_len as usize).max(64), 300) else { continue; };
        match jabra::parse_reply(1, jabra::CLASS_BATTERY, jabra::OP_BATTERY, &reply) {
            Ok(jabra::Reply::Battery(reading)) => return Ok(reading),
            Ok(_) => {}
            Err(_) => {}
        }
    }
    Err(format!("E_JABRA: {} did not return a battery reply", row.name))
}

pub fn jbl_query(info: &hid::DeviceInfo, row: &jbl::Row) -> Result<Reading, String> {
    match row.variant {
        jbl::Variant::Quantum910Passive => {
            let device = hid::open_passive(&info.path)?;
            let report = device.last_input_report((info.input_len as usize).max(2))?;
            jbl::parse_quantum910_passive(&report).map_err(|e| format!("E_JBL: {}", e.text()))
        }
        jbl::Variant::Feature => {
            let device = hid::open(&info.path)?;
            let status = device.get_feature_id(0x68, 2)?;
            match jbl::parse_feature_status(&status).map_err(|e| format!("E_JBL: {}", e.text()))? {
                jbl::FeatureStatus::Offline => Err("E_JBL: link is offline".to_string()),
                jbl::FeatureStatus::QueryBattery => {
                    let reply = device.get_feature_id(0x49, 2)?;
                    jbl::parse_feature_battery(&reply).map_err(|e| format!("E_JBL: {}", e.text()))
                }
            }
        }
    }
}

pub fn lenovo_query(info: &hid::DeviceInfo, row: &lenovo::Row) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    match row.variant {
        lenovo::Variant::Voip => {
            if info.feature_len < 61 {
                return Err("E_LENOVO: VoIP needs a 61-byte feature report".to_string());
            }
            device.set_feature(&lenovo::build_voip_request())?;
            let reply = device.get_feature_id(0x27, 61)?;
            match lenovo::parse_voip(&reply).map_err(|e| format!("E_LENOVO: {}", e.text()))? {
                lenovo::VoipReply::Battery(reading) => Ok(reading),
                lenovo::VoipReply::Offline => Err("E_LENOVO: headset is offline".to_string()),
            }
        }
        lenovo::Variant::M6x => {
            let frame = lenovo::build_m6x_request(info.output_len as usize)
                .map_err(|e| format!("E_LENOVO: {}", e.text()))?;
            send(&device, &frame)?;
            for _ in 0..4 {
                std::thread::sleep(Duration::from_millis(30));
                let Ok(reply) = device.read_report((info.input_len as usize).max(33), 300) else { continue; };
                match lenovo::parse_m6x(&reply) {
                    Ok(lenovo::M6xReply::Battery(reading)) => return Ok(reading),
                    Ok(lenovo::M6xReply::Asleep) => return Err("E_LENOVO: mouse is asleep".to_string()),
                    Err(_) => {}
                }
            }
            Err("E_LENOVO: M6X did not answer".to_string())
        }
        lenovo::Variant::M6xPro => {
            if info.feature_len < 33 {
                return Err("E_LENOVO: M6X Pro needs a 33-byte feature report".to_string());
            }
            device.set_feature(&lenovo::build_m6x_pro_feature_request())?;
            let reply = device.get_feature_id(0x0C, 33)?;
            match lenovo::parse_m6x_pro_feature(&reply).map_err(|e| format!("E_LENOVO: {}", e.text()))? {
                lenovo::M6xReply::Battery(reading) => Ok(reading),
                lenovo::M6xReply::Asleep => Err("E_LENOVO: mouse is asleep".to_string()),
            }
        }
        lenovo::Variant::M6xPro8k => {
            if info.output_len < 64 {
                return Err("E_LENOVO: M6X Pro 8K needs a 64-byte output report".to_string());
            }
            send(&device, &lenovo::build_m6x_pro_8k_request())?;
            for _ in 0..4 {
                std::thread::sleep(Duration::from_millis(30));
                let Ok(reply) = device.read_report((info.input_len as usize).max(64), 300) else { continue; };
                match lenovo::parse_m6x_pro_8k(&reply) {
                    Ok(lenovo::M6xReply::Battery(reading)) => return Ok(reading),
                    Ok(lenovo::M6xReply::Asleep) => return Err("E_LENOVO: mouse is asleep".to_string()),
                    Err(_) => {}
                }
            }
            Err("E_LENOVO: M6X Pro 8K did not answer".to_string())
        }
    }
}
