//! Airoha RACE battery protocol (Angry Miao Infinity .97 / .100R2 family).
//!
//! Query (62-byte output report 0x06): 06 06 80 05 5A 02 00 CF 30 + zero pad;
//! 0x80 addresses the mouse behind a 2.4G receiver, 0x00 a directly wired mouse.
//! The GET_BATTERY command is 0x30CF inside the RACE frame
//! 05 5A 02 00 CF 30 (length 2 LE). Reply is a 62-byte input report 0x07 whose
//! payload is a RACE frame stream: an ACK (type 5B, length 3) and the answer
//! (type 5D) with payload [status, charging, percent, health, present].
//! A zero "present" flag means the mouse is asleep/absent: reject the frame.
//!
//! Sources: OpenMouse-Project/mouse-protocol docs/angry-miao-infinity-97-100R2.md
//! and myfinder-device-battery am_infinity_97.py (static vendor-bundle analysis).
//! .100R2 has not been verified on hardware, so callers keep the documented
//! (not verified) trust level.

use super::{Error, Reading};

pub const ID: &str = "airoha-race";

pub fn build_query(behind_receiver: bool) -> Vec<u8> {
    let mut frame = vec![0u8; 62];
    frame[0] = 0x06;
    frame[1] = 0x06;
    frame[2] = if behind_receiver { 0x80 } else { 0x00 };
    frame[3..9].copy_from_slice(&[0x05, 0x5A, 0x02, 0x00, 0xCF, 0x30]);
    frame
}

/// Find the GET_BATTERY answer inside one input report. The receiver may put a
/// short forwarding header in front of the RACE frame, so the frame is located
/// by its own header bytes instead of trusting a fixed offset.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 13 {
        return Err(Error::short(buf.len(), 13));
    }
    let mut saw_answer = false;
    let mut index = 0usize;
    while index + 8 <= buf.len() {
        let channel = buf[index];
        let kind = buf[index + 1];
        let is_race_channel = channel == 0x05 || channel == 0x15;
        if is_race_channel && kind == 0x5D {
            saw_answer = true;
            let length = u16::from_le_bytes([buf[index + 2], buf[index + 3]]) as usize;
            if length < 3 {
                return Err(Error::unexpected(format!(
                    "RACE answer length {length} is too short"
                )));
            }
            let end = index + 4 + length;
            if end > buf.len() {
                return Err(Error::short(buf.len(), end));
            }
            let command = u16::from_le_bytes([buf[index + 4], buf[index + 5]]);
            if command != 0x30CF {
                index += 2;
                continue;
            }
            let payload = &buf[index + 6..end];
            if payload.len() < 5 {
                return Err(Error::no_reading(
                    "RACE GET_BATTERY answer has no payload",
                ));
            }
            let status = payload[0];
            let charging = payload[1] != 0;
            let percent = payload[2];
            let health = payload[3];
            let present = payload[4];
            if present == 0 {
                return Err(Error::no_reading(
                    "RACE frame says the mouse is absent/asleep (present=0)",
                ));
            }
            if percent > 100 {
                return Err(Error::OutOfRange(percent as i64));
            }
            let note = format!(
                "Airoha RACE 0x30CF: level {}%, charging={}, status={}, health={}, present={}",
                percent, charging, status, health, present
            );
            return Ok(Reading::new(percent, Some(charging), note));
        }
        index += 1;
    }
    if saw_answer {
        Err(Error::no_reading("RACE stream has no GET_BATTERY answer"))
    } else {
        Err(Error::no_reading(
            "no RACE answer (type 5D) in this input report",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_receiver_query_is_the_documented_62_bytes() {
        let q = build_query(true);
        assert_eq!(q.len(), 62);
        assert_eq!(&q[..9], &[0x06, 0x06, 0x80, 0x05, 0x5A, 0x02, 0x00, 0xCF, 0x30]);
        assert!(q[9..].iter().all(|b| *b == 0));
        assert_eq!(build_query(false)[2], 0x00);
    }

    fn report_with_race(race: &[u8]) -> Vec<u8> {
        // 07 <len?> <80> + RACE frame, zero padded to 62
        let mut buf = vec![0u8; 62];
        buf[0] = 0x07;
        buf[1] = race.len() as u8;
        buf[2] = 0x80;
        buf[3..3 + race.len()].copy_from_slice(race);
        buf
    }

    #[test]
    fn an_answer_frame_decodes_level_and_charge() {
        let race = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x01, 63, 90, 0x01];
        let report = report_with_race(&race);
        let reading = parse(&report).unwrap();
        assert_eq!(reading.battery, 63);
        assert_eq!(reading.charging, Some(true));
    }

    #[test]
    fn an_ack_before_the_answer_is_skipped() {
        let race = [
            0x15, 0x5B, 0x03, 0x00, 0xCF, 0x30, 0x00,
            0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 80, 90, 0x01,
        ];
        let report = report_with_race(&race);
        assert_eq!(parse(&report).unwrap().battery, 80);
    }

    #[test]
    fn an_absent_mouse_is_not_a_zero_percent_reading() {
        let race = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 0, 90, 0x00];
        let report = report_with_race(&race);
        assert!(matches!(parse(&report), Err(Error::NoReading(_))));
    }

    #[test]
    fn a_foreign_command_or_bad_level_is_rejected() {
        let race = [0x05, 0x5D, 0x07, 0x00, 0x31, 0x30, 0x00, 0x00, 50, 90, 0x01];
        assert!(parse(&report_with_race(&race)).is_err());
        let race = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 120, 90, 0x01];
        assert!(matches!(parse(&report_with_race(&race)), Err(Error::OutOfRange(_))));
    }
}
