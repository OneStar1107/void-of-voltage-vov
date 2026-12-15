//! EVision keyboard battery protocol (read-only power_info 0x1A).
//!
//! Request: a 32-byte output report: [0]=report id 0x04, [1]=sequence (0 or 1),
//! [3]=0x1A, [4]=0x06, rest zero. Reply (>= 9 bytes; an optional leading report
//! id 0x04/0x05 is skipped): payload[2] must be 0x1A or 0x00, payload[4] and
//! payload[5] zero, payload[7] the percentage (0..=100), payload[8] charge:
//! 1/2 charging, 3 full, 0 not charging. A zero level with a zero charge byte
//! means "no reading", never 0%.
//!
//! Never sends the 0x01 / 0x02 configuration session commands (they blink LEDs
//! and drop input on these keyboards).

use super::{Error, Reading};

pub const ID: &str = "evision-kb";

pub fn build_query(seq: u8) -> [u8; 32] {
    let mut frame = [0u8; 32];
    frame[0] = 0x04;
    frame[1] = seq;
    frame[3] = 0x1A;
    frame[4] = 0x06;
    frame
}

pub fn parse(buf: &[u8], seq: u8) -> Result<Reading, Error> {
    if buf.len() < 9 {
        return Err(Error::short(buf.len(), 9));
    }
    let has_rid = buf[0] == 0x04 || buf[0] == 0x05;
    let p = if has_rid { &buf[1..] } else { buf };
    if p.len() < 9 {
        return Err(Error::short(p.len(), 9));
    }
    let rid = (p[0] as u16) | ((p[1] as u16) << 8);
    if seq != 0 && rid != seq as u16 && !(p[2] == 0x1A && rid == 0) {
        return Err(Error::unexpected(format!(
            "evision sequence mismatch: got {rid}, asked {seq}"
        )));
    }
    if (p[2] != 0x1A && p[2] != 0x00) || p[4] != 0 || p[5] != 0 {
        return Err(Error::unexpected("evision reply is not a power_info answer"));
    }
    if p[7] > 100 {
        return Err(Error::OutOfRange(p[7] as i64));
    }
    if p[7] == 0 && p[8] == 0 {
        return Err(Error::no_reading("evision power_info is empty (0 / 0)"));
    }
    let charging = Some(matches!(p[8], 1 | 2 | 3));
    let note = format!(
        "EVision power_info 0x1A: level {}% at payload byte 7, charge {} at byte 8",
        p[7], p[8]
    );
    Ok(Reading::new(p[7], charging, note))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_is_the_read_only_power_info() {
        let q = build_query(0);
        assert_eq!(q[0], 0x04);
        assert_eq!(q[1], 0x00);
        assert_eq!(q[3], 0x1A);
        assert_eq!(q[4], 0x06);
        assert!(q[5..].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_reply_with_a_report_id_decodes() {
        // buf[0]=0x04 rid; payload: 00 00 1A 00 00 00 00 55 01 ...
        let mut buf = [0u8; 12];
        buf[0] = 0x04;
        buf[1] = 0x04;
        buf[2] = 0x00;
        buf[4] = 0x1A;
        buf[8] = 0x55;
        buf[9] = 0x01;
        let r = parse(&buf, 0).unwrap();
        assert_eq!(r.battery, 0x55);
        assert_eq!(r.charging, Some(true));
    }

    #[test]
    fn a_full_flag_is_charging_and_a_zero_reply_is_not_zero_percent() {
        let mut buf = [0u8; 10];
        buf[2] = 0x1A;
        buf[7] = 100;
        buf[8] = 3;
        assert_eq!(parse(&buf, 0).unwrap().charging, Some(true));
        let mut empty = [0u8; 10];
        empty[2] = 0x1A;
        assert!(parse(&empty, 0).is_err());
    }

    #[test]
    fn a_wrong_header_or_level_over_100_is_rejected() {
        let mut bad = [0u8; 10];
        bad[2] = 0x1B;
        bad[7] = 50;
        assert!(parse(&bad, 0).is_err());
        let mut high = [0u8; 10];
        high[2] = 0x1A;
        high[7] = 101;
        assert!(parse(&high, 0).is_err());
    }
}
