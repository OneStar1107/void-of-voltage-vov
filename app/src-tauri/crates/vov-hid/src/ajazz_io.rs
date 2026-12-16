//! Read-only transport for the AJAZZ / EWEADN battery family.

use std::time::Duration;

use vov_core::protocols::{ajazz, Reading};
use crate::hid;

fn send(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    match device.write_report(frame) {
        Ok(()) => Ok(()),
        Err(error) => device.set_output_report(frame).map_err(|fallback| format!("{error}; {fallback}")),
    }
}

fn read_until_parse(
    device: &hid::Device,
    info: &hid::DeviceInfo,
    variant: ajazz::Variant,
) -> Result<Reading, String> {
    let length = (info.input_len as usize).max(64);
    let (attempts, timeout) = match variant {
        ajazz::Variant::Ajazz0x10 | ajazz::Variant::Ajazz0x05 => (4u8, 120u32),
        ajazz::Variant::Mkbms => (4u8, 180u32),
        ajazz::Variant::Eweadn0x30 => (5u8, 160u32),
    };
    for _ in 0..attempts {
        std::thread::sleep(Duration::from_millis(20));
        let Ok(reply) = device.read_report(length, timeout) else {
            continue;
        };
        if let Ok(reading) = ajazz::parse(variant, &reply) {
            return Ok(reading);
        }
    }
    Err(format!("E_AJAZZ: no valid {:?} reply", variant))
}

pub fn row_for(info: &hid::DeviceInfo) -> Option<&'static ajazz::Row> {
    let interface = hid::interface_number(&info.path).map(|value| value as i8).unwrap_or(-1);
    ajazz::lookup(info.vid, info.pid, info.usage_page, info.usage, interface)
}

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let row = row_for(info).ok_or_else(|| "E_AJAZZ: no matching collection row".to_string())?;
    let device = hid::open(&info.path)?;
    match row.variant {
        ajazz::Variant::Ajazz0x10 => {
            if info.output_len < 33 {
                return Err("E_AJAZZ: 0x10 needs a 33-byte output report".to_string());
            }
            let write_len = if info.output_len as usize <= 64 {
                (info.output_len as usize).max(33)
            } else {
                33
            };
            let mut frame = vec![0u8; write_len];
            frame[..33].copy_from_slice(&ajazz::build_ajazz_0x10_query());
            send(&device, &frame)?;
        }
        ajazz::Variant::Ajazz0x05 => {
            if info.output_len < 64 {
                return Err("E_AJAZZ: 0x05 needs a 64-byte output report".to_string());
            }
            let frame = ajazz::build_ajazz_0x05_query();
            send(&device, &frame)?;
        }
        ajazz::Variant::Mkbms => {
            if info.output_len < 64 {
                return Err("E_AJAZZ: mkbms needs a 64-byte output report".to_string());
            }
            let frame = ajazz::build_mkbms_query(info.output_len as usize)
                .map_err(|error| format!("E_AJAZZ: {}", error.text()))?;
            send(&device, &frame)?;
        }
        ajazz::Variant::Eweadn0x30 => {
            if info.output_len < 32 {
                return Err("E_AJAZZ: EWEADN needs a 32-byte output report".to_string());
            }
            let commands = ajazz::eweadn_command_order(info.vid);
            let mut last_error = String::from("E_AJAZZ: EWEADN query did not answer");
            for command in commands {
                let frame = ajazz::eweadn_wire_query(command, info.output_len as usize)
                    .map_err(|error| format!("E_AJAZZ: {}", error.text()))?;
                send(&device, &frame)?;
                match read_until_parse(&device, info, row.variant) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = error,
                }
            }
            return Err(last_error);
        }
    }
    read_until_parse(&device, info, row.variant)
}
