//! Flydigi V1 controller battery protocol (Vader 3/4 Pro, Apex 3/4, Direwolf 2).
//!
//! Query: 0x05 0xEC padded to the collection's output report (12..64 bytes).
//! Reply: at least 16 bytes, buf[15] must be 0xEC, buf[3] != 0. buf[11] carries
//! a nibble pair: high nibble 0 = discharging / 1 = charging / 2 = full, low
//! nibble 0..5 = 20 % steps. A raw value of 98..114 is an estimated percentage
//! (raw-98)*100/16. 0x00 raw with a Direwolf identity means "no telemetry".
//! Facts only; independently implemented in Rust.

use super::{Error, Reading};

pub const ID: &str = "flydigi-v1";

pub fn build_query() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = 0x05;
    frame[1] = 0xEC;
    frame
}

pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 16 {
        return Err(Error::short(buf.len(), 16));
    }
    if buf[0] == 0x04 && buf[1] == 0xFE && buf[2] == 0x66 {
        return Err(Error::unexpected("Flydigi state heartbeat, not a telemetry frame"));
    }
    // Two layouts exist for the same reply: with a leading report id byte
    // (echo 0xEC at byte 15, level at byte 11) and without it (echo at byte 14,
    // level at byte 10). Vader 3 Pro firmware on some USB/2.4G collections uses
    // the unnumbered form; rejecting it made an otherwise valid pad disappear.
    let (raw, model_ok) = if buf[15] == 0xEC {
        (buf[11], buf[3] != 0)
    } else if buf.len() >= 15 && buf[14] == 0xEC && buf[0] != 0x04 {
        (buf[10], true)
    } else {
        return Err(Error::unexpected("not a Flydigi V1 0xEC telemetry frame"));
    };
    if !model_ok {
        return Err(Error::unexpected("not a Flydigi V1 0xEC telemetry frame"));
    }
    if raw == 0 {
        return Err(Error::no_reading("Flydigi V1 raw 0 means no telemetry (never 0%)"));
    }
    let direwolf = buf[15] == 0xEC && buf[3] == 0x19 && buf[12] == 2;
    if direwolf && raw == 0 {
        return Err(Error::no_reading("Direwolf V1 info packet has no battery telemetry"));
    }
    let st = (raw >> 4) & 0x0F;
    let step = raw & 0x0F;
    if st <= 2 && step <= 5 {
        let pct = if st == 2 { 100 } else { step as i32 * 20 };
        if st == 1 && step == 0 {
            return Err(Error::no_reading("Flydigi reports charging without a level"));
        }
        let charging = Some(matches!(st, 1 | 2));
        let note = format!(
            "Flydigi V1 telemetry: raw 0x{:02X} (state {}, step {}) -> {}% (20% steps)",
            raw, st, step, pct
        );
        return Ok(Reading::new(pct.clamp(0, 100) as u8, charging, note));
    }
    if (98..=114).contains(&raw) {
        let pct = ((raw as i32 - 98) * 100) / 16;
        let note = format!(
            "Flydigi V1 telemetry: raw {} interpreted as {}% (estimated from the documented curve)",
            raw,
            pct.clamp(0, 100)
        );
        return Ok(Reading::new(pct.clamp(0, 100) as u8, Some(false), note));
    }
    Err(Error::no_reading(format!(
        "Flydigi V1 raw byte 0x{raw:02X} is not a documented battery state"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(raw: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 32];
        buf[3] = 0x01;
        buf[11] = raw;
        buf[15] = 0xEC;
        buf
    }

    #[test]
    fn the_query_is_05_ec_padded_to_64() {
        let q = build_query();
        assert_eq!(q[0], 0x05);
        assert_eq!(q[1], 0xEC);
        assert!(q[2..].iter().all(|b| *b == 0));
    }

    #[test]
    fn nibble_states_decode_to_level_and_charge() {
        let r = parse(&reply(0x03)).unwrap();
        assert_eq!(r.battery, 60);
        assert_eq!(r.charging, Some(false));
        let r = parse(&reply(0x12)).unwrap();
        assert_eq!(r.battery, 40);
        assert_eq!(r.charging, Some(true));
        let r = parse(&reply(0x20)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(true));
        assert!(parse(&reply(0x10)).is_err(), "charging with no step is unknown, not 0%");
        assert!(parse(&reply(0x36)).is_err(), "out-of-range nibble");
    }

    #[test]
    fn the_estimated_curve_and_invalid_frames_are_handled() {
        let r = parse(&reply(106)).unwrap();
        assert_eq!(r.battery, 50);
        assert_eq!(r.charging, Some(false));
        assert!(parse(&reply(0)).is_err());
        let mut bad = reply(0x03);
        bad[15] = 0xED;
        assert!(parse(&bad).is_err());
        let mut short = reply(0x03);
        short.truncate(10);
        assert!(parse(&short).is_err());
        let mut hb = reply(0x03);
        hb[0] = 0x04; hb[1] = 0xFE; hb[2] = 0x66;
        assert!(parse(&hb).is_err());
    }

    #[test]
    fn unnumbered_reply_echo_at_byte_14_and_level_at_byte_10() {
        let mut buf = vec![0u8; 32];
        buf[14] = 0xEC;
        buf[10] = 0x04; // discharging, 80%
        let r = parse(&buf).unwrap();
        assert_eq!(r.battery, 80);
        assert_eq!(r.charging, Some(false));
    }
}
