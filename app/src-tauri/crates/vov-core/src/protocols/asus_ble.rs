//! ASUS BLE vendor frames served by the private GATT service FFF0/FFF2.
//!
//! Pure byte parsing only: no WinRT, no clock, no cache. The adapter in
//! `vov-hid::bt_gatt` turns each decoded frame into a unified `Sample`.
//!
//! Measured layouts (2026-12-14, ROG Azoth X / Gladius III AP):
//! * keyboard 12 01 ... : byte5 == byte10 == level, byte8 == charge bit;
//!   AA 55 carries the same layout while charging (all-zero AA55 is a broken link).
//! * keyboard 12 14 00..: empty transitional frame after unplugging -> not charging,
//!   no level.
//! * mouse 12 07 00 00 <level> ... : byte4 == level, byte9 == charge bit.
//! * 12 03 / 12 12 / 22 xx / 51 36: known vendor frames with no verdict.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BleFrame {
    /// A conclusion frame: battery and/or charge bit is present.
    Verdict { battery: Option<u8>, charging: bool },
    /// A known vendor frame (heartbeat/status/event) carrying no conclusion.
    Alive,
    /// Not a vendor frame this parser knows.
    Unknown,
}

fn level(bytes: &[u8]) -> Option<u8> {
    if bytes.get(1) == Some(&0x07) {
        // Mouse 12 07: byte4 is the level (0x56 = 86%).
        let value = *bytes.get(4)?;
        return (1..=100).contains(&value).then_some(value);
    }
    // Keyboard 12 01 / AA 55: byte5 and byte10 are both the level.
    let a = *bytes.get(5)?;
    let b = *bytes.get(10)?;
    (a == b && (1..=100).contains(&a)).then_some(a)
}

pub fn decode_frame(bytes: &[u8]) -> BleFrame {
    match (bytes.first().copied(), bytes.get(1).copied()) {
        // Keyboard battery frame: byte8 charge bit, level in byte5/byte10.
        (Some(0x12), Some(0x01)) if bytes.len() > 8 => BleFrame::Verdict {
            battery: level(bytes),
            charging: bytes[8] == 0x01,
        },
        // Charging alternates 12 01 and AA 55 with the same layout; all-zero AA55 is broken link.
        (Some(0xAA), Some(0x55)) if bytes.len() >= 13 && bytes[5] != 0 => BleFrame::Verdict {
            battery: level(bytes),
            charging: bytes[8] == 0x01,
        },
        // All-zero 12 14 transitional frame: the device says "not charging", no level.
        (Some(0x12), Some(0x14)) if bytes.len() >= 3 && bytes[2..].iter().all(|b| *b == 0) => {
            BleFrame::Verdict {
                battery: None,
                charging: false,
            }
        }
        // Mouse 12 07: byte4 level, byte9 charge bit (01 charging / 00 not charging).
        (Some(0x12), Some(0x07)) if bytes.len() >= 10 => match bytes[9] {
            0x01 => BleFrame::Verdict {
                battery: level(bytes),
                charging: true,
            },
            0x00 => BleFrame::Verdict {
                battery: level(bytes),
                charging: false,
            },
            _ => BleFrame::Alive,
        },
        // Known frames with no conclusion.
        (Some(0x12), _) | (Some(0x51), Some(0x36)) | (Some(0xAA), _) | (Some(0x22), _) => {
            BleFrame::Alive
        }
        _ => BleFrame::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|part| u8::from_str_radix(part, 16).expect("hex"))
            .collect()
    }

    fn verdict(frame: BleFrame) -> (bool, Option<u8>) {
        match frame {
            BleFrame::Verdict { battery, charging } => (charging, battery),
            other => panic!("not a verdict: {other:?}"),
        }
    }

    #[test]
    fn a_keyboard_battery_frame_carries_the_charge_bit_in_byte_eight_and_level_in_byte_five_ten() {
        let charging = hex("12 01 00 00 00 4D 03 00 01 14 4D D3 10 00 00 00 00 00 00 00");
        let discharging = hex("12 01 00 00 00 4D 03 00 00 14 4D 4B 10 00 00 00 00 00 00 00");
        assert_eq!(verdict(decode_frame(&charging)), (true, Some(0x4D)));
        assert_eq!(verdict(decode_frame(&discharging)), (false, Some(0x4D)));
    }

    #[test]
    fn aa55_battery_frame_has_the_same_layout_and_all_zero_is_only_a_heartbeat() {
        let charging = hex("AA 55 00 00 00 4D 03 00 01 14 4D BA 10");
        let discharging = hex("AA 55 00 00 00 4D 03 00 00 14 4D 43 10");
        assert_eq!(verdict(decode_frame(&charging)), (true, Some(77)));
        assert_eq!(verdict(decode_frame(&discharging)), (false, Some(77)));
        assert_eq!(
            decode_frame(&hex("AA 55 00 00 00 00 00 00 00 00 00 00 00 00 00 00")),
            BleFrame::Alive
        );
    }

    #[test]
    fn the_empty_idle_frame_is_not_charging_without_a_level_and_serial_frame_is_alive() {
        let idle = hex("12 14 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
        let serial = hex("12 14 02 00 41 32 36 31 30 34 33 30 32 35 39 36 00 00 00 00");
        let idle = decode_frame(&idle);
        assert_eq!(idle, BleFrame::Verdict { battery: None, charging: false });
        assert_eq!(decode_frame(&serial), BleFrame::Alive);
    }

    #[test]
    fn the_mouse_12_07_frame_carries_level_in_byte_four_and_charge_in_byte_nine() {
        assert_eq!(
            verdict(decode_frame(&hex("12 07 00 00 56 02 14 6A 10 01 00 00 00 00 00 00 00 00 00 00"))),
            (true, Some(0x56))
        );
        assert_eq!(
            verdict(decode_frame(&hex("12 07 00 00 56 02 14 13 10 00 00 00 00 00 00 00 00 00 00 00"))),
            (false, Some(0x56))
        );
    }

    #[test]
    fn status_event_and_heartbeat_frames_never_become_a_verdict() {
        for frame in [
            "12 03 00 00 02 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
            "12 12 00 00 01 06 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
            "22 01 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
        ] {
            assert_eq!(decode_frame(&hex(frame)), BleFrame::Alive, "{frame}");
        }
        assert_eq!(
            decode_frame(&hex("51 36 00 00 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")),
            BleFrame::Alive
        );
    }

    #[test]
    fn an_unknown_prefix_or_short_frame_is_not_a_verdict() {
        assert_eq!(decode_frame(&hex("99 88 77 66 55 44 33 22 11 00 00 00 00 00")), BleFrame::Unknown);
        assert_eq!(decode_frame(&hex("12 01 00 00 00 4D 03 00")), BleFrame::Alive);
        assert_eq!(decode_frame(&[]), BleFrame::Unknown);
    }
}
