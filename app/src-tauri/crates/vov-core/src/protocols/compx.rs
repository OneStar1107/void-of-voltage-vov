//! CompX 17-byte battery protocol (FAM_COMPX / VAR_COMPX_A_OUTPUT).
//!
//! Request: 17 bytes, report id 0x08, command 0x04, rest zero, last byte is
//! `(0x55 - sum(first 16 bytes)) & 0xFF`. Reply: 17 bytes whose [0] is 0x08 or
//! 0x09 and [1] is 0x04; [6] is the percentage (0..=100), [7] is the charge
//! flag (0 discharging, 1 charging, 2 full), [8..10] a big-endian millivolt
//! reading, and [16] the same checksum (with three accepted byte-0 variants).
//!
//! The device table in app/data/compx.json lists exact VID:PID pairs whose
//! published protocol facts identify this layout. Wildcard PIDs and pairs that
//! another protocol also claims (25A7:FA7B/FA7C) are intentionally excluded;
//! those go through the adapter-rule path instead.

use serde::Deserialize;

use super::{Error, Reading};

pub const ID: &str = "compx";

#[derive(Clone, Debug, Deserialize)]
pub struct CompxDevice {
    pub vid: String,
    pub pid: String,
    pub usage_page: String,
    pub usage: String,
    pub name: String,
    pub kind: String,
    pub conn: String,
}

const TABLE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../data/compx.json"
));

#[derive(Deserialize)]
struct TableFile {
    devices: Vec<CompxDevice>,
}

/// The built-in exact-PID CompX table. Parsed once on first use; a malformed
/// file yields no entries rather than taking the scanner down.
pub fn devices() -> Vec<CompxDevice> {
    match serde_json::from_str::<TableFile>(TABLE) {
        Ok(file) => file.devices,
        Err(error) => {
            eprintln!("E_COMPX table: {error}");
            Vec::new()
        }
    }
}

pub fn crc(frame16: &[u8]) -> u8 {
    let sum: u32 = frame16.iter().take(16).map(|byte| *byte as u32).sum();
    ((0x55u32.wrapping_sub(sum & 0xFF)) & 0xFF) as u8
}

pub fn build_query() -> [u8; 17] {
    let mut frame = [0u8; 17];
    frame[0] = 0x08;
    frame[1] = 0x04;
    frame[16] = crc(&frame[..16]);
    frame
}

/// Parse one reply. Signature and checksum must match; a level above 100 is an
/// error, never clamped to 100 and never shown as 0%.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 17 {
        return Err(Error::short(buf.len(), 17));
    }
    if (buf[0] != 0x08 && buf[0] != 0x09) || buf[1] != 0x04 {
        return Err(Error::unexpected(format!(
            "compx signature {:02X} {:02X}",
            buf[0], buf[1]
        )));
    }
    let expected = crc(buf);
    let mut alt = [0u8; 16];
    alt.copy_from_slice(&buf[..16]);
    alt[0] = 0x08;
    let expected_alt = crc(&alt);
    let expected_no_rid = expected.wrapping_add(buf[0]);
    if buf[16] != expected && buf[16] != expected_alt && buf[16] != expected_no_rid {
        return Err(Error::unexpected(format!(
            "compx checksum {:02X} does not match frame",
            buf[16]
        )));
    }
    if buf[6] > 100 {
        return Err(Error::OutOfRange(buf[6] as i64));
    }
    let charging = match buf[7] {
        0 => Some(false),
        1 | 2 => Some(true),
        value => {
            return Err(Error::unexpected(format!(
                "compx charge flag {value} is not 0, 1 or 2"
            )))
        }
    };
    let voltage = ((buf[8] as u16) << 8) | buf[9] as u16;
    let note = format!(
        "Compx 17-byte 08 04 reply: level {}% at byte 6, charge flag {} at byte 7, {} mV",
        buf[6], buf[7], voltage
    );
    Ok(Reading::new(buf[6], charging, note))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_frame_matches_the_documented_bytes() {
        let frame = build_query();
        assert_eq!(frame[0], 0x08);
        assert_eq!(frame[1], 0x04);
        assert_eq!(frame[16], 0x49);
        assert_eq!(crc(&frame[..16]), 0x49);
    }

    #[test]
    fn a_real_reply_decodes_level_charge_and_voltage() {
        // 08 04 00 00 00 02 64 00 10 18 00 00 00 00 00 00 BB (100%, discharging, 4120 mV)
        let mut reply = [0u8; 17];
        reply[0] = 0x08;
        reply[1] = 0x04;
        reply[5] = 0x02;
        reply[6] = 0x64;
        reply[7] = 0x00;
        reply[8] = 0x10;
        reply[9] = 0x18;
        reply[16] = crc(&reply[..16]);
        assert_eq!(reply[16], 0xBB);
        let reading = parse(&reply).unwrap();
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("4120 mV"));
    }

    #[test]
    fn a_charging_reply_is_charging() {
        let mut reply = [0u8; 17];
        reply[0] = 0x09;
        reply[1] = 0x04;
        reply[6] = 55;
        reply[7] = 1;
        let mut alt = [0u8; 16];
        alt.copy_from_slice(&reply[..16]);
        alt[0] = 0x08;
        reply[16] = crc(&alt);
        let reading = parse(&reply).unwrap();
        assert_eq!(reading.battery, 55);
        assert_eq!(reading.charging, Some(true));
    }

    #[test]
    fn a_bad_checksum_or_bad_signature_is_rejected() {
        let mut reply = [0u8; 17];
        reply[0] = 0x08;
        reply[1] = 0x04;
        reply[6] = 50;
        reply[16] = 0x00;
        assert!(parse(&reply).is_err());
        reply[1] = 0x03;
        reply[16] = crc(&reply[..16]);
        assert!(parse(&reply).is_err());
    }

    #[test]
    fn a_level_above_100_is_out_of_range() {
        let mut reply = [0u8; 17];
        reply[0] = 0x08;
        reply[1] = 0x04;
        reply[6] = 150;
        reply[16] = crc(&reply[..16]);
        assert!(matches!(parse(&reply), Err(Error::OutOfRange(_))));
    }

    #[test]
    fn the_builtin_table_is_exact_and_has_no_wildcards() {
        let devices = devices();
        assert!(!devices.is_empty());
        for device in &devices {
            assert_eq!(device.vid.len(), 4);
            assert_eq!(device.pid.len(), 4);
            assert_ne!(device.pid.to_ascii_uppercase(), "FFFF");
        }
    }
}
