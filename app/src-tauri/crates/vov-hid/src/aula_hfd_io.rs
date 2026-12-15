//! Live execution of the AULA HFD AA10 / Sonix 20 01 / F99 MAX 33-byte queries.

use std::time::{Duration, Instant};

use vov_core::protocols::aula_hfd::{self as aula, Proto};
use vov_core::protocols::Reading;

use crate::hid;

fn read_until(
    device: &hid::Device,
    mut accept: impl FnMut(&[u8]) -> Option<Reading>,
    wait_ms: u64,
) -> Option<Reading> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 110) as u32;
        match device.read_report(33, step) {
            Ok(reply) => {
                if let Some(reading) = accept(&reply) {
                    return Some(reading);
                }
            }
            Err(_) => {}
        }
    }
}

fn query_single(
    info: &hid::DeviceInfo,
    frame: [u8; 33],
    parse: fn(&[u8]) -> Result<Reading, vov_core::protocols::Error>,
    valkyrie_handshake: bool,
) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    if valkyrie_handshake {
        // Valkyrie VK75/VK99 desktop driver: 0x02 device-open handshake (also
        // sent twice) before 20 01. Replies are drained and never parsed as a level.
        let mut hs = [0u8; 33];
        hs[1] = 0x02;
        hs[32] = 0x02;
        for _ in 0..2 {
            if device.write_report(&hs).is_err() {
                let _ = device.set_output_report(&hs);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        for _ in 0..6 {
            match device.read_report(33, 25) {
                Ok(r) if r.first() == Some(&0x02) || (r.len() >= 2 && r[0] == 0x00 && r[1] == 0x02) => break,
                Ok(_) => continue,
                Err(_) => break,
            }
        }
    }
    let mut last_error = "E_AULA: no reply".to_string();
    for attempt in 0..2 {
        let sent = if attempt == 0 {
            device.write_report(&frame)
        } else {
            device.set_output_report(&frame)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        let got = read_until(&device, |r| match parse(r) {
            Ok(reading) => Some(reading),
            Err(error) => { last_error = format!("E_AULA: {}", error.text()); None }
        }, 750);
        if let Some(reading) = got {
            return Ok(reading);
        }
    }
    Err(last_error)
}

fn read_page(device: &hid::Device, accept: fn(&[u8]) -> bool, wait_ms: u64) -> Option<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let step = left.as_millis().clamp(20, 110) as u32;
        if let Ok(reply) = device.read_report(33, step) {
            if accept(&reply) {
                return Some(reply);
            }
        }
    }
}

fn send_page(device: &hid::Device, frame: &[u8; 33], accept: fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    for attempt in 0..2 {
        let sent = if attempt == 0 {
            device.write_report(frame)
        } else {
            device.set_output_report(frame)
        };
        if sent.is_err() {
            continue;
        }
        if let Some(reply) = read_page(device, accept, 750) {
            return Some(reply);
        }
    }
    None
}

/// F99 MAX two-page exchange. Page 0 must be valid before page 0x18 is sent; a
/// failed first page never reaches the second write. Charging stays unknown.
fn query_f99max(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    let first = send_page(&device, &aula::f99max_first_query(), aula::f99max_first_valid)
        .ok_or_else(|| "E_AULA: F99 MAX page 0 did not answer with firmware 45 0C 0A 80 and a valid level".to_string())?;
    let second = send_page(&device, &aula::f99max_second_query(), aula::f99max_second_valid)
        .ok_or_else(|| "E_AULA: F99 MAX page 0x18 echo did not arrive".to_string())?;
    aula::parse_f99max(&first, &second).map_err(|error| format!("E_AULA: {}", error.text()))
}

pub fn query(proto: Proto, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len < 33 || info.output_len < 33 {
        return Err("E_AULA: collection has no 33-byte input/output report".to_string());
    }
    match proto {
        Proto::Aa10 => query_single(info, aula::aa10_query(), aula::parse_aa10, false),
        Proto::Sonix => {
            let lower = info.product.to_ascii_lowercase();
            let vk = lower.contains("valkyrie") || lower.contains("vk") || info.product.contains("瓦尔基里");
            query_single(info, aula::sonix_query(), aula::parse_sonix, vk)
        }
        Proto::F99Max => query_f99max(info),
    }
}
