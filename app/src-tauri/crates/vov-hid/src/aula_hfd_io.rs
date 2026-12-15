//! Live execution of the AULA HFD AA10 / Sonix 20 01 33-byte queries.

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

pub fn query(proto: Proto, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.input_len < 33 || info.output_len < 33 {
        return Err("E_AULA: collection has no 33-byte input/output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let frame = match proto {
        Proto::Aa10 => aula::aa10_query(),
        Proto::Sonix => aula::sonix_query(),
    };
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
        let wait = 750;
        let got = match proto {
            Proto::Aa10 => read_until(&device, |r| match aula::parse_aa10(r) {
                Ok(reading) => Some(reading),
                Err(error) => { last_error = format!("E_AULA: {}", error.text()); None }
            }, wait),
            Proto::Sonix => read_until(&device, |r| match aula::parse_sonix(r) {
                Ok(reading) => Some(reading),
                Err(error) => { last_error = format!("E_AULA: {}", error.text()); None }
            }, wait),
        };
        if let Some(reading) = got {
            return Ok(reading);
        }
    }
    Err(last_error)
}
