//! ATK HFD 2.4G keyboards: 373B:111F (A87 PRO) and 373B:114E (A98).
//!
//! Exact collection FF60:0061, unnumbered report id 0, 33 bytes on Windows
//! (report-id slot + 32-byte payload). One Output report asks the battery:
//! `00 02 96 24` zero-padded to 33 bytes. The reply payload starts with
//! `02 96 24`, byte 3 is the level and byte 4 the charge flag. Per the official
//! HFD driver: flag 0 reports the level (1..=100); flag 1 means charging and the
//! percentage is hidden, so it must stay unavailable (never 0%).

use super::{Error, Reading};

pub const ID: &str = "atk-hfd";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x0061;
pub const REPORT_LEN: u16 = 33;
pub const PAYLOAD_LEN: usize = 32;
pub const CMD_GET_KEYBOARD_VALUE: u8 = 0x02;
pub const CUSTOM_ID: u8 = 0x96;
pub const BATTERY_SUBCMD: u8 = 0x24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { pid: 0x111F, name: "ATK A87 PRO" },
    Row { pid: 0x114E, name: "ATK A98" },
];

/// Exact VID/PID/collection plus 33/33 report capacity guard. Never opens the
/// sibling FF59:0061 collection; only this unnumbered FF60 report is admitted.
pub fn admit(
    vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16,
) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE {
        return None;
    }
    if input_len != REPORT_LEN || output_len != REPORT_LEN {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

pub fn request() -> [u8; 33] {
    let mut frame = [0u8; 33];
    frame[1] = CMD_GET_KEYBOARD_VALUE;
    frame[2] = CUSTOM_ID;
    frame[3] = BATTERY_SUBCMD;
    frame
}

/// Accept the Windows buffer (33 bytes, leading 0) or the hidapi payload (32).
pub fn reply_payload(raw: &[u8]) -> Option<&[u8]> {
    if raw.len() == PAYLOAD_LEN {
        Some(raw)
    } else if raw.len() == REPORT_LEN as usize && raw.first() == Some(&0) {
        Some(&raw[1..])
    } else {
        None
    }
}

pub fn parse(raw: &[u8]) -> Result<Reading, Error> {
    let frame = reply_payload(raw).ok_or_else(|| {
        if raw.len() < PAYLOAD_LEN {
            Error::short(raw.len(), PAYLOAD_LEN)
        } else {
            Error::unexpected(format!("ATK HFD reply length {} is not a 0/33 report", raw.len()))
        }
    })?;
    if frame == &request()[1..] {
        return Err(Error::unexpected("ATK HFD request echoed back"));
    }
    if frame.len() < 5 {
        return Err(Error::short(frame.len(), 5));
    }
    if frame[0] != CMD_GET_KEYBOARD_VALUE || frame[1] != CUSTOM_ID || frame[2] != BATTERY_SUBCMD {
        return Err(Error::unexpected(format!(
            "not an ATK HFD 02 96 24 reply ({:02X} {:02X} {:02X})",
            frame[0], frame[1], frame[2]
        )));
    }
    let level = frame[3];
    let charge = frame[4];
    match charge {
        0 if (1..=100).contains(&level) => Ok(Reading::new(
            level,
            Some(false),
            format!("ATK HFD keyboard 02 96 24: level {level}% at payload byte 3, not charging"),
        )),
        0 => Err(Error::OutOfRange(level as i64)),
        1 => Ok(Reading::on_power(format!(
            "ATK HFD keyboard 02 96 24: charging (flag 1); official HFD hides the percentage while charging (raw level byte {level} ignored)"
        ))),
        _ => Err(Error::unexpected(format!("ATK HFD charging flag {charge} is not 0/1"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(level: u8, charge: u8) -> Vec<u8> {
        let mut p = vec![0u8; 32];
        p[..3].copy_from_slice(&[0x02, 0x96, 0x24]);
        p[3] = level;
        p[4] = charge;
        p
    }

    #[test]
    fn request_is_the_documented_33_byte_frame() {
        assert_eq!(&request()[..5], &[0x00, 0x02, 0x96, 0x24, 0x00]);
        assert!(request()[5..].iter().all(|b| *b == 0));
        assert_eq!(admit(VID, 0x111F, PAGE, USAGE, 33, 33).unwrap().name, "ATK A87 PRO");
        assert_eq!(admit(VID, 0x114E, PAGE, USAGE, 33, 33).unwrap().name, "ATK A98");
        assert!(admit(VID, 0x111F, 0xFF59, USAGE, 33, 33).is_none());
        assert!(admit(VID, 0x111F, PAGE, USAGE, 32, 33).is_none());
        assert!(admit(VID, 0x111F, PAGE, USAGE, 33, 34).is_none());
        assert!(admit(VID, 0x111F, PAGE, 0x61, 33, 33).is_some());
        assert!(admit(VID, 0x12F5, PAGE, USAGE, 33, 33).is_none());
    }

    #[test]
    fn discharging_reports_the_level_and_charging_hides_it() {
        let r = parse(&payload(64, 0)).unwrap();
        assert_eq!(r.battery, 64);
        assert_eq!(r.charging, Some(false));
        assert!(!r.on_power);
        let r = parse(&payload(64, 1)).unwrap();
        assert!(r.on_power);
        assert_eq!(r.charging, Some(true));
        // Raw charging byte is deliberately not exposed as a level.
        assert!(parse(&payload(0, 1)).unwrap().on_power);
        assert!(parse(&payload(0, 0)).is_err());
        assert!(parse(&payload(101, 0)).is_err());
        assert!(parse(&payload(50, 2)).is_err());
    }

    #[test]
    fn both_wire_shapes_are_accepted_and_echo_is_rejected() {
        let p = payload(88, 0);
        assert_eq!(parse(&p).unwrap().battery, 88);
        let mut wire = vec![0u8];
        wire.extend_from_slice(&p);
        assert_eq!(parse(&wire).unwrap().battery, 88);
        assert!(parse(&request()).is_err(), "echo with Windows slot");
        assert!(parse(&request()[1..]).is_err(), "echo payload only");
        let mut wrong = payload(88, 0);
        wrong[0] = 0x03;
        assert!(parse(&wrong).is_err());
        assert!(parse(&p[..31]).is_err());
        assert!(parse(&[0u8; 33]).is_err());
    }
}
