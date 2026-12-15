//! Live execution of the AULA BY 20-byte (Report 0x13) identity + battery read.

use std::time::{Duration, Instant};

use vov_core::protocols::aula_by;
use vov_core::protocols::Reading;

use crate::hid;

/// One bounded query/response exchange. Tries WriteFile (interrupt OUT) first,
/// then HidD_SetOutputReport as the fallback already used by aula_hfd_io.
/// Only read-only query frames are passed in here.
fn exchange(
    device: &hid::Device,
    frame: &[u8; 20],
    accept: impl Fn(&[u8]) -> bool,
    wait_ms: u64,
) -> Result<Vec<u8>, String> {
    let mut last_error = "E_AULA_BY: no reply".to_string();
    for attempt in 0..2 {
        let sent = if attempt == 0 {
            device.write_report(frame)
        } else {
            device.set_output_report(frame)
        };
        if let Err(error) = sent {
            last_error = error;
            continue;
        }
        let deadline = Instant::now() + Duration::from_millis(wait_ms);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let step = left.as_millis().clamp(20, 110) as u32;
            match device.read_report(aula_by::REPORT_LEN as usize, step) {
                Ok(reply) => {
                    if accept(&reply) {
                        return Ok(reply);
                    }
                }
                Err(error) => {
                    last_error = error;
                }
            }
        }
    }
    Err(last_error)
}

/// Any well-shaped identity reply (not an echo of either identity request).
/// Used as the read loop's accept predicate so an unidentified/MCHOSE model
/// code ends this wire attempt immediately instead of waiting for a timeout.
fn is_identity_reply(reply: &[u8]) -> bool {
    reply.len() == 20
        && reply[..4] == [0x13, 0x05, 0x01, 0x00]
        && reply != aula_by::aula_identity_query()
        && reply != aula_by::standard_identity_query()
}

/// Returns the reading and the identified AULA model name (F75 / F87 PRO).
/// Only the shared 3554:FA09 receiver with an AULA model code is admitted;
/// a failed read never falls back to an unidentified or another-brand path.
pub fn query(info: &hid::DeviceInfo) -> Result<(Reading, &'static str), String> {
    if !aula_by::admit(info.vid, info.pid, info.usage_page, info.usage, &info.product) {
        return Err("E_AULA_BY: collection is not an admitted AULA BY receiver".to_string());
    }
    if info.input_len != aula_by::REPORT_LEN || info.output_len != aula_by::REPORT_LEN {
        return Err("E_AULA_BY: collection has no 20-byte input/output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let identity_frames = [
        aula_by::aula_identity_query(),
        aula_by::standard_identity_query(),
    ];
    let mut last_error = "E_AULA_BY: no AULA model identity reply".to_string();
    let mut model = None;
    for frame in &identity_frames {
        match exchange(&device, frame, is_identity_reply, 1200) {
            Ok(reply) => {
                model = aula_by::parse_identity(&reply);
                if model.is_some() {
                    break;
                }
            }
            Err(error) => last_error = error,
        }
    }
    let Some(model) = model else {
        return Err(last_error);
    };
    let battery_frames = [
        aula_by::aula_battery_query(),
        aula_by::standard_battery_query(),
    ];
    let mut reading = None;
    for frame in &battery_frames {
        match exchange(&device, frame, |r| aula_by::parse_battery(r).is_ok(), 1200) {
            Ok(reply) => match aula_by::parse_battery(&reply) {
                Ok(value) => {
                    reading = Some(value);
                    break;
                }
                Err(error) => last_error = format!("E_AULA_BY: {}", error.text()),
            },
            Err(error) => last_error = error,
        }
    }
    let Some(reading) = reading else {
        return Err(last_error);
    };
    let mut after = None;
    for frame in &identity_frames {
        if let Ok(reply) = exchange(&device, frame, is_identity_reply, 1200) {
            after = aula_by::parse_identity(&reply);
            if after.is_some() {
                break;
            }
        }
    }
    if after != Some(model) {
        return Err("E_AULA_BY: model identity changed during the battery read".to_string());
    }
    Ok((reading, model))
}
