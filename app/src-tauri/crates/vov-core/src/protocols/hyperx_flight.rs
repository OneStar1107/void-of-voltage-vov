//! HyperX Cloud Flight Wireless (original Flight, not Flight S / Flight 2).
//!
//! Protocol facts (docs/research/brands-2026-12-15-a.md, upstream notes in
//! myfinder and BatteryHub's voltage-based Cloud Flight reader): the vendor
//! collection is usage 0x0303 on page 0xFF53 (0951:16C4) or 0xFF90 (0951:1723),
//! with 20-byte input and output reports and report id 0x21. The read-only
//! query is `21 FF 05` zero-padded to 20 bytes; a valid reply echoes the first
//! three bytes and carries battery voltage in millivolts, big endian, at bytes
//! 3..4 (15- or 20-byte reply). The percentage is an estimate from the
//! HeadsetControl voltage curve, not a device-reported level. Voltage above
//! 0x100B mV is treated as external power: no percentage is published then,
//! because a charging voltage cannot estimate remaining capacity safely.
//! Below the threshold this module does not claim "not charging" (None).
//!
//! 0951:1749 and 03F0:0E90 come from the BatteryHub-derived rows: their usage
//! page is unrecorded, so both FF53 and FF90 are accepted for those PIDs.
//! They have not been verified on hardware.

use super::{Error, Reading};

pub const USAGE: u16 = 0x0303;
pub const REPORT_LEN: usize = 20;
pub const NAME: &str = "HyperX Cloud Flight";
/// Above this voltage the headset is on power (charging) with no sound level.
pub const CHARGING_THRESHOLD_MV: u16 = 0x100B;
const MIN_MV: u16 = 2500;
const MAX_MV: u16 = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    /// 0 means the usage page was not recorded; both FF53 and FF90 are tried.
    pub page: u16,
    pub name: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x0951, pid: 0x16C4, page: 0xFF53, name: NAME },
    Row { vid: 0x0951, pid: 0x1723, page: 0xFF90, name: NAME },
    Row { vid: 0x0951, pid: 0x1749, page: 0x0000, name: NAME },
    Row { vid: 0x03F0, pid: 0x0E90, page: 0x0000, name: NAME },
];

/// Exact VID:PID + usage 0x0303 + the page known for that row. A zero page in
/// the row accepts only the two vendor pages other Cloud Flight dongles use.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16) -> bool {
    row.vid == vid
        && row.pid == pid
        && usage == USAGE
        && (row.page == page || (row.page == 0 && matches!(page, 0xFF53 | 0xFF90)))
}

/// The documented 20-byte in / 20-byte out report 0x21 collection is the only
/// endpoint this module ever sends to. Shorter or longer collections (for
/// example the 2-byte FFC0:0001 power/mute node or the 64-byte FF00:0001
/// lighting node of the same dongle) are rejected here.
pub fn eligible(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
) -> bool {
    input_len as usize == REPORT_LEN
        && output_len as usize == REPORT_LEN
        && ROWS.iter().any(|row| row_matches(row, vid, pid, page, usage))
}

pub fn request() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = 0x21;
    frame[1] = 0xFF;
    frame[2] = 0x05;
    frame
}

/// HeadsetControl's Cloud Flight battery-voltage curve. Only meaningful below
/// the charging threshold; above 3648 mV it is a quartic fit, above 3975 mV it
/// saturates at 100.
pub fn estimate_percent(mv: u16) -> Option<u8> {
    if !(MIN_MV..=MAX_MV).contains(&mv) {
        return None;
    }
    let value = f64::from(mv);
    let percent = if mv <= 3648 {
        (0.00125 * value).round()
    } else if mv > 3975 {
        100.0
    } else {
        0.00000002547505 * value.powi(4)
            - 0.0003900299 * value.powi(3)
            + 2.238321 * value * value
            - 5706.256 * value
            + 5452299.0
    };
    Some(percent.round().clamp(0.0, 100.0) as u8)
}

/// Decode one reply. Only a frame that echoes the request prefix and carries a
/// plausible battery voltage (2500..=5000 mV) is accepted; anything else is a
/// stray push (power/mute/volume reports share the dongle) and is refused.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 5 {
        return Err(Error::short(buf.len(), 5));
    }
    if buf.len() != 15 && buf.len() != REPORT_LEN {
        return Err(Error::unexpected(format!(
            "HyperX Cloud Flight reply has {} bytes; expected 15 or 20",
            buf.len()
        )));
    }
    if buf[0] != 0x21 || buf[1] != 0xFF || buf[2] != 0x05 {
        return Err(Error::unexpected(format!(
            "not a HyperX Cloud Flight status frame ({:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2]
        )));
    }
    let mv = (u16::from(buf[3]) << 8) | u16::from(buf[4]);
    if !(MIN_MV..=MAX_MV).contains(&mv) {
        return Err(Error::no_reading(format!(
            "HyperX Cloud Flight voltage {mv} mV is outside {MIN_MV}..={MAX_MV} mV"
        )));
    }
    if mv > CHARGING_THRESHOLD_MV {
        return Ok(Reading::on_power(format!(
            "HyperX Cloud Flight reply voltage {mv} mV above 0x100B; on power (charging inferred from voltage), percentage withheld"
        )));
    }
    let Some(percent) = estimate_percent(mv) else {
        return Err(Error::no_reading(format!(
            "HyperX Cloud Flight voltage {mv} mV cannot estimate a level"
        )));
    };
    Ok(Reading::new(
        percent,
        None,
        format!(
            "HyperX Cloud Flight voltage estimate: {mv} mV -> {percent}% (HeadsetControl curve; charge not claimed)",
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(mv: u16, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        buf[..3].copy_from_slice(&[0x21, 0xFF, 0x05]);
        buf[3] = (mv >> 8) as u8;
        buf[4] = mv as u8;
        buf
    }

    #[test]
    fn requests_are_the_documented_20_byte_query() {
        let request = request();
        assert_eq!(request.len(), REPORT_LEN);
        assert_eq!(&request[..3], &[0x21, 0xFF, 0x05]);
        assert!(request[3..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn admission_requires_the_exact_pid_page_usage_and_20_byte_reports() {
        assert_eq!(ROWS.len(), 4);
        assert!(eligible(0x0951, 0x16C4, 0xFF53, 0x0303, 20, 20));
        assert!(!eligible(0x0951, 0x16C4, 0xFF90, 0x0303, 20, 20), "16C4 is recorded on FF53");
        assert!(eligible(0x0951, 0x1723, 0xFF90, 0x0303, 20, 20));
        assert!(!eligible(0x0951, 0x1723, 0xFF53, 0x0303, 20, 20), "1723 is recorded on FF90");
        for page in [0xFF53, 0xFF90] {
            assert!(eligible(0x0951, 0x1749, page, 0x0303, 20, 20));
            assert!(eligible(0x03F0, 0x0E90, page, 0x0303, 20, 20));
        }
        assert!(!eligible(0x03F0, 0x0E90, 0xFF00, 0x0303, 20, 20), "the 64-byte lighting node is never opened");
        assert!(!eligible(0x03F0, 0x0E90, 0xFFC0, 0x0001, 20, 20));
        assert!(!eligible(0x0951, 0x1749, 0xFF90, 0x0001, 20, 20), "usage 0001 is a sibling node");
        assert!(!eligible(0x0951, 0x16C4, 0xFF53, 0x0303, 15, 20));
        assert!(!eligible(0x0951, 0x16C4, 0xFF53, 0x0303, 20, 64));
        assert!(!eligible(0x03F0, 0x0C8C, 0xFF90, 0x0303, 20, 20), "03F0:0C8C is the Cloud II protocol, not Flight");
    }

    #[test]
    fn voltage_reply_at_3958_mv_estimates_95_percent_and_never_claims_charge() {
        let reading = parse(&frame(3958, 20)).expect("the 1723 reply seen in the local evidence");
        assert_eq!(reading.battery, 95);
        assert_eq!(reading.charging, None);
        assert!(!reading.on_power);
        assert!(reading.note.contains("3958 mV"));
        assert!(reading.note.contains("estimate"));
        // A 15-byte reply is also accepted by the reference readers.
        assert_eq!(parse(&frame(3958, 15)).unwrap().battery, 95);
    }

    #[test]
    fn the_curve_is_monotonic_and_out_of_range_values_are_refused() {
        assert_eq!(estimate_percent(2500), Some(3));
        assert_eq!(estimate_percent(3648), Some(5));
        assert_eq!(estimate_percent(3650), Some(5));
        assert_eq!(estimate_percent(3975), Some(100));
        assert_eq!(estimate_percent(4107), Some(100));
        assert_eq!(estimate_percent(2499), None);
        assert_eq!(estimate_percent(5001), None);
        let mut previous = 0u8;
        for mv in 2500..=CHARGING_THRESHOLD_MV {
            let level = estimate_percent(mv).expect("in-window voltage");
            assert!(level >= previous, "the estimate fell at {mv} mV");
            previous = level;
        }
    }

    #[test]
    fn voltage_above_0x100b_is_on_power_with_no_invented_percentage() {
        let boundary = parse(&frame(CHARGING_THRESHOLD_MV, 20)).unwrap();
        assert!(!boundary.on_power);
        assert_eq!(boundary.battery, 100);
        let charging = parse(&frame(4128, 20)).unwrap();
        assert!(charging.on_power);
        assert_eq!(charging.charging, Some(true));
        assert!(charging.note.contains("4128 mV"));
        assert!(charging.note.contains("withheld"));
    }

    #[test]
    fn stray_truncated_zero_and_non_status_frames_are_rejected() {
        assert!(parse(&[0x21, 0xFF, 0x05, 0x0F]).is_err());
        assert!(parse(&frame(3958, 19)).is_err());
        assert!(parse(&frame(3958, 16)).is_err());
        assert!(parse(&frame(0, 20)).is_err(), "0 mV is not a level");
        assert!(parse(&frame(2499, 20)).is_err());
        assert!(parse(&frame(5001, 20)).is_err());
        let mut wrong = frame(3958, 20);
        wrong[2] = 0x06;
        assert!(parse(&wrong).is_err(), "the power/mute collection push is not a status reply");
        let mut push = vec![0u8; 20];
        push[0] = 0x64;
        assert!(parse(&push).is_err());
    }
}
