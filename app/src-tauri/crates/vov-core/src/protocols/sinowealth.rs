//! Sinowealth 65-byte feature protocol (e.g. Glorious Model O Wireless,
//! ThundeRobot X7s Pro/Ultra). Fact source: docs/research/protocol-expand-2026-12-15.
//!
//! One feature-report exchange: HidD_SetFeature(payload) -> 90 ms -> HidD_GetFeature.
//! The 64-byte logical payload is `00 00 02 02 00 83` + zero padding. Answers come in
//! two documented layouts: short `03 00 <percent> <charge>`, or a marker sequence
//! `A1/A2 .. .. 02 00 83 <charge> <percent>` somewhere after byte 5.

use super::{Error, Reading};

pub const ID: &str = "sinowealth";

pub const ROWS: &[(&str, &str, &str, &str, &str)] = &[
    ("258A", "2022", "0xFFA0", "0x0000", "Glorious Model O Wireless"),
    ("3973", "0210", "0xFFA0", "0x0002", "ThundeRobot X7s Pro"),
    ("3973", "0211", "0xFFA0", "0x0002", "ThundeRobot X7s Pro"),
    ("3973", "0214", "0xFFA0", "0x0002", "ThundeRobot X7s Ultra"),
    ("3973", "0215", "0xFFA0", "0x0002", "ThundeRobot X7s Ultra"),
];

/// The 65-byte builder (leading zero + 64-byte payload layout).
pub fn build_builder65() -> Vec<u8> {
    let mut frame = vec![0u8; 65];
    frame[3] = 0x02;
    frame[4] = 0x02;
    frame[5] = 0x00; // page
    frame[6] = 0x83; // cmd: battery status
    frame
}

/// The bytes to hand to HidD_SetFeature for a collection whose feature report
/// length is `flen` — Octans drops the leading byte when the collection reports
/// exactly 64 bytes.
pub fn feature_write_frame(flen: usize) -> Vec<u8> {
    let builder = build_builder65();
    if flen == 64 {
        return builder[1..65].to_vec();
    }
    let mut frame = builder;
    if flen > frame.len() {
        frame.resize(flen, 0);
    } else if flen < frame.len() {
        frame.truncate(flen.max(1));
    }
    frame
}

pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() >= 4 && buf[0] == 0x03 && buf[1] == 0x00 && buf[2] <= 100 {
        let charging = buf[3] != 0;
        let note = format!("Sinowealth short layout: level {}% at byte 2, charge byte {}", buf[2], buf[3]);
        return Ok(Reading::new(buf[2], Some(charging), note));
    }
    if buf.len() >= 8 {
        let mut index = 5usize;
        while index + 2 < buf.len() {
            if buf[index] == 0x83
                && buf[index - 1] == 0x00
                && buf[index - 2] == 0x02
                && (buf[index - 5] == 0xA1 || buf[index - 5] == 0xA2)
            {
                let level = buf[index + 2].min(100);
                let charging = buf[index + 1] != 0;
                let note = format!(
                    "Sinowealth marker layout at byte {}: level {}% at +2, charge at +1",
                    index, level
                );
                return Ok(Reading::new(level, Some(charging), note));
            }
            index += 1;
        }
    }
    Err(Error::unexpected("no Sinowealth battery layout matched this feature reply"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feature_frame_matches_both_report_length_rules() {
        let b = build_builder65();
        assert_eq!(b.len(), 65);
        assert_eq!(&b[..7], &[0, 0, 0, 2, 2, 0, 0x83]);
        assert_eq!(&feature_write_frame(64)[..6], &[0, 0, 2, 2, 0, 0x83]);
        assert_eq!(feature_write_frame(64).len(), 64);
        assert_eq!(feature_write_frame(65).len(), 65);
        assert_eq!(&feature_write_frame(65)[..7], &[0, 0, 0, 2, 2, 0, 0x83]);
    }

    #[test]
    fn the_short_layout_decodes() {
        let r = parse(&[0x03, 0x00, 64, 0x01, 0, 0, 0, 0]).unwrap();
        assert_eq!(r.battery, 64);
        assert_eq!(r.charging, Some(true));
        let r = parse(&[0x03, 0x00, 20, 0x00]).unwrap();
        assert_eq!(r.charging, Some(false));
        assert!(parse(&[0x03, 0x00, 120, 0]).is_err());
    }

    #[test]
    fn the_marker_layout_decodes_after_byte_five() {
        let mut buf = vec![0u8; 64];
        // put pattern at i=20: A1 at 15, 02 at 18, 00 at 19, 83 at 20, chg at 21, pct at 22
        buf[15] = 0xA1;
        buf[18] = 0x02;
        buf[19] = 0x00;
        buf[20] = 0x83;
        buf[21] = 0x01;
        buf[22] = 88;
        let r = parse(&buf).unwrap();
        assert_eq!(r.battery, 88);
        assert_eq!(r.charging, Some(true));
        let mut bad = buf.clone();
        bad[15] = 0x00;
        assert!(parse(&bad).is_err());
    }
}
