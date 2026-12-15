//! Live execution of the 55-65 / 55-AA headset protocols.

use std::time::Duration;

use vov_core::protocols::mchose_audio::{self, AudioKind};
use vov_core::protocols::Reading;

use crate::hid;

pub fn query(kind: AudioKind, info: &hid::DeviceInfo) -> Result<Reading, String> {
    if info.output_len < 64 || info.input_len < 9 {
        return Err("E_AUDIO: collection has no 64-byte output report".to_string());
    }
    let device = hid::open(&info.path)?;
    let bases = mchose_audio::build_queries(kind);
    let mut last_error = "E_AUDIO: no reply".to_string();
    // Some receivers prepend a report-id byte and expect 55 65 01 at offset 1.
    let attempts: &[usize] = if matches!(kind, AudioKind::Blk65) && info.output_len >= 65 {
        &[0, 1]
    } else {
        &[0]
    };
    for base in &bases {
        let out_len = (info.output_len as usize).max(base.len());
        for offset in attempts {
            let mut frame = vec![0u8; out_len];
            let copy_len = base.len().min(out_len.saturating_sub(*offset));
            frame[*offset..*offset + copy_len].copy_from_slice(&base[..copy_len]);
            for write_try in 0..2 {
                let sent = if write_try == 0 {
                    device.write_report(&frame)
                } else {
                    device.set_output_report(&frame)
                };
                if let Err(error) = sent {
                    last_error = error;
                    continue;
                }
                std::thread::sleep(Duration::from_millis(12));
                for _ in 0..4 {
                    match device.read_report((info.input_len as usize).max(64), 220) {
                        Ok(answer) => match mchose_audio::parse(kind, &answer) {
                            Ok(reading) => return Ok(reading),
                            Err(error) => last_error = format!("E_AUDIO: {}", error.text()),
                        },
                        Err(error) => {
                            last_error = error;
                            break;
                        }
                    }
                }
            }
        }
    }
    Err(last_error)
}
