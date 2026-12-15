//! ATK Holtek mice / receivers (373B:10D8, 10F0, 10F1, 1178) on FF10:0001.
//!
//! Protocol facts (public receiver evidence): one unnumbered Feature report 0
//! (9 bytes) `00 82 00 00 00 00 00 00 00` asks GET_CONFIG; the input report on
//! FF10:0001 starts with 0x82 and carries battery in a [8] (low 7 bits, 1..=100)
//! and charging in its high bit; [9] == 0 (when present) means offline/asleep.
//! Exact PIDs, usage page/usage and report sizes only. No output report is used.

use super::{Error, Reading};

pub const ID: &str = "atk-holtek";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFF10;
pub const USAGE: u16 = 0x0001;
pub const FEATURE_LEN: u16 = 9;
pub const MIN_INPUT_LEN: u16 = 10;
pub const MAX_INPUT_LEN: u16 = 4096;
pub const CMD_GET_CONFIG: u8 = 0x82;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub conn: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { pid: 0x10D8, name: "ATK X1", conn: "usb" },
    Row { pid: 0x10F0, name: "ATK Holtek 1K Receiver", conn: "rf" },
    Row { pid: 0x10F1, name: "ATK Holtek 8K Receiver", conn: "rf" },
    Row { pid: 0x1178, name: "ATK 8K Nano Receiver", conn: "rf" },
];

/// Exact admission: VID/PID, collection FF10:0001, Feature report 0/9 bytes and
/// an unnumbered Input report of at least 10 bytes (Windows slot included).
pub fn admit(
    vid: u16, pid: u16, page: u16, usage: u16,
    input_len: u16, _output_len: u16, feature_len: u16,
) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE || feature_len != FEATURE_LEN {
        return None;
    }
    if input_len < MIN_INPUT_LEN || input_len > MAX_INPUT_LEN {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

/// GET_CONFIG Feature report 0: `00 82` plus seven zero bytes.
pub fn feature_request() -> [u8; 9] {
    let mut frame = [0u8; 9];
    frame[1] = CMD_GET_CONFIG;
    frame
}

/// Input buffers may include the Windows report-id slot (0) or not.
pub fn payload<'a>(raw: &'a [u8], input_len: u16) -> Option<&'a [u8]> {
    let n = input_len as usize;
    if raw.len() == n - 1 {
        Some(raw)
    } else if raw.len() == n && raw.first() == Some(&0) {
        Some(&raw[1..])
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Battery { level: u8, charging: bool },
    Offline,
}

/// Decode the payload without the report-id slot. Echoes are errors; a zero
/// link flag or an impossible level is offline, never 0%.
pub fn parse_payload(raw: &[u8]) -> Result<Outcome, Error> {
    if raw.len() < MIN_INPUT_LEN as usize - 1 {
        return Err(Error::short(raw.len(), MIN_INPUT_LEN as usize - 1));
    }
    if raw[0] != CMD_GET_CONFIG {
        return Err(Error::unexpected(format!("not an ATK Holtek 0x82 reply ({:02X})", raw[0])));
    }
    if raw[1..].iter().all(|byte| *byte == 0) {
        return Err(Error::unexpected("ATK Holtek echo/zero tail"));
    }
    if raw.len() >= 10 && raw[9] == 0 {
        return Ok(Outcome::Offline);
    }
    let packed = raw[8];
    let level = packed & 0x7F;
    if level == 0 || level > 100 {
        return Ok(Outcome::Offline);
    }
    Ok(Outcome::Battery { level, charging: packed & 0x80 != 0 })
}

pub fn to_reading(outcome: Outcome) -> Result<Reading, Error> {
    match outcome {
        Outcome::Offline => Err(Error::no_reading("ATK Holtek mouse offline/asleep (link flag 0 or level out of range)".to_string())),
        Outcome::Battery { level, charging } => Ok(Reading::new(
            level,
            Some(charging),
            format!("ATK Holtek FF10 GET_CONFIG 0x82: level {}% at byte 8 low 7 bits, charging bit {}", level, charging),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload_bytes(link: u8, packed: u8) -> Vec<u8> {
        let mut p = vec![0u8; 10];
        p[0] = 0x82;
        p[1] = 0x01;
        p[8] = packed;
        p[9] = link;
        p
    }

    #[test]
    fn request_and_rows_are_exact() {
        assert_eq!(feature_request(), [0x00, 0x82, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(ROWS.len(), 4);
        for (pid, conn) in [(0x10D8, "usb"), (0x10F0, "rf"), (0x10F1, "rf"), (0x1178, "rf")] {
            let row = admit(VID, pid, PAGE, USAGE, 11, 0, 9).unwrap();
            assert_eq!(row.pid, pid);
            assert_eq!(row.conn, conn);
        }
        assert!(admit(VID, 0x10D8, 0xFF00, USAGE, 11, 0, 9).is_none());
        assert!(admit(VID, 0x10D8, PAGE, 0x0002, 11, 0, 9).is_none());
        assert!(admit(VID, 0x10D8, PAGE, USAGE, 11, 0, 8).is_none());
        assert!(admit(VID, 0x10D8, PAGE, USAGE, 9, 0, 9).is_none());
        assert!(admit(0x3554, 0x10D8, PAGE, USAGE, 11, 0, 9).is_none());
        assert!(admit(VID, 0x12F5, PAGE, USAGE, 11, 0, 9).is_none(), "PHANTOM 8K is not a Holtek row");
        assert!(admit(VID, 0xFFFF, PAGE, USAGE, 11, 0, 9).is_none());
    }

    #[test]
    fn battery_and_charge_share_byte_8_without_overflow() {
        assert_eq!(to_reading(parse_payload(&payload_bytes(1, 63)).unwrap()).unwrap().battery, 63);
        let charging = to_reading(parse_payload(&payload_bytes(1, 0x80 | 87)).unwrap()).unwrap();
        assert_eq!(charging.battery, 87);
        assert_eq!(charging.charging, Some(true));
        let idle = to_reading(parse_payload(&payload_bytes(1, 42)).unwrap()).unwrap();
        assert_eq!(idle.charging, Some(false));
        // The Windows leading zero slot is accepted by payload(), not in core payload bytes.
        let bytes = payload_bytes(1, 55);
        let mut wire = vec![0u8];
        wire.extend_from_slice(&bytes);
        assert_eq!(payload(&wire, 11).unwrap(), &bytes[..]);
        assert_eq!(payload(&bytes[1..], 10).unwrap().len(), 9);
    }

    #[test]
    fn offline_echo_and_invalid_levels_never_become_battery() {
        assert_eq!(parse_payload(&payload_bytes(0, 55)).unwrap(), Outcome::Offline);
        assert_eq!(parse_payload(&payload_bytes(1, 0)).unwrap(), Outcome::Offline);
        assert_eq!(parse_payload(&payload_bytes(1, 0x80)).unwrap(), Outcome::Offline);
        assert_eq!(parse_payload(&payload_bytes(1, 101)).unwrap(), Outcome::Offline);
        assert_eq!(parse_payload(&payload_bytes(1, 0x80 | 127)).unwrap(), Outcome::Offline);
        let mut echo = vec![0u8; 10];
        echo[0] = 0x82;
        assert!(parse_payload(&echo).is_err());
        assert!(parse_payload(&[0x82, 0, 0, 0, 0, 0, 0, 0, 55, 1, 0, 0]).is_ok());
        assert!(parse_payload(&[0x00]).is_err());
        assert!(to_reading(Outcome::Offline).is_err());
    }
}
