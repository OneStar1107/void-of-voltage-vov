//! JBL headset feature-report and passive battery layouts.
//!
//! Facts come from local protocol reference material:
//! - Feature path (Quantum 810 / 910 vendor feature collection): read feature
//!   report `0x68`. A two-byte reply `[0x68, 0x01]` requests the battery report;
//!   any other link byte means offline. Read feature report `0x49`; the reply
//!   `[0x49, level]` carries an estimated level in 1..=100.
//! - Passive path (Quantum 910 alternate collection): input report `0x08`
//!   carries the level in byte 1 (0..=100). No charging field is proven.
//!
//! Other JBL feature commands are not covered because the local reference
//! does not establish their layouts.

use super::{Error, Reading};

/// Protocol id used for scanner diagnostics.
pub const ID: &str = "jbl-feature";
/// Feature report id that carries the link state.
pub const FEATURE_STATUS_REPORT: u8 = 0x68;
/// Feature report id that carries the estimated battery level.
pub const FEATURE_BATTERY_REPORT: u8 = 0x49;
/// Feature report length used by both feature reads.
pub const FEATURE_REPORT_LEN: usize = 2;
/// Passive input report id for the alternate Quantum 910 collection.
pub const PASSIVE_REPORT: u8 = 0x08;
/// Minimum length of any reply decoded by this module.
pub const MIN_REPORT_LEN: usize = 2;

/// The two read paths proven by the local reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Feature,
    Quantum910Passive,
}

/// One matching HID collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub kind: &'static str,
    pub name: &'static str,
    pub variant: Variant,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x0ECB, pid: 0x2069, page: 0xFF13, usage: 0x0000, kind: "headset", name: "JBL Quantum 810", variant: Variant::Feature },
    Row { vid: 0x0ECB, pid: 0x2088, page: 0xFF13, usage: 0x0000, kind: "headset", name: "JBL Quantum 910", variant: Variant::Feature },
    Row { vid: 0x0ECB, pid: 0x2088, page: 0xFF13, usage: 0x0001, kind: "headset", name: "JBL Quantum 910", variant: Variant::Quantum910Passive },
];

/// Exact VID/PID/usage-page/usage match for a table row.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16) -> bool {
    row.vid == vid && row.pid == pid && row.page == page && row.usage == usage
}

/// Find the first table row that matches all four collection identifiers.
pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row_matches(row, vid, pid, page, usage))
}

/// Result of decoding the feature report `0x68`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureStatus {
    /// Link byte is not 1: the receiver/headset has no active link.
    Offline,
    /// Link byte is 1: issue the feature read for report `0x49`.
    QueryBattery,
}

/// Decode the link-state reply read from feature report `0x68`.
pub fn parse_feature_status(reply: &[u8]) -> Result<FeatureStatus, Error> {
    if reply.len() < MIN_REPORT_LEN {
        return Err(Error::short(reply.len(), MIN_REPORT_LEN));
    }
    if reply[0] != FEATURE_STATUS_REPORT {
        return Err(Error::unexpected(format!(
            "JBL feature status report id 0x{:02X} != 0x68",
            reply[0]
        )));
    }
    if reply[1] == 1 {
        Ok(FeatureStatus::QueryBattery)
    } else {
        Ok(FeatureStatus::Offline)
    }
}

/// Decode the battery reply read from feature report `0x49`.
///
/// The reference marks this level as estimated and has no charging bit, so
/// the returned reading uses `charging: None` and says so in its note.
pub fn parse_feature_battery(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < MIN_REPORT_LEN {
        return Err(Error::short(reply.len(), MIN_REPORT_LEN));
    }
    if reply[0] != FEATURE_BATTERY_REPORT {
        return Err(Error::unexpected(format!(
            "JBL feature battery report id 0x{:02X} != 0x49",
            reply[0]
        )));
    }
    let level = reply[1];
    if !(1..=100).contains(&level) {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::without_charge(
        level,
        format!("JBL feature battery report 0x49: estimated level {}%", level),
    ))
}

/// Decode a passive input report `0x08` for the alternate Quantum 910
/// collection. Byte 1 is the level and the layout has no charging field.
pub fn parse_quantum910_passive(report: &[u8]) -> Result<Reading, Error> {
    if report.len() < MIN_REPORT_LEN {
        return Err(Error::short(report.len(), MIN_REPORT_LEN));
    }
    if report[0] != PASSIVE_REPORT {
        return Err(Error::unexpected(format!(
            "JBL passive report id 0x{:02X} != 0x08",
            report[0]
        )));
    }
    let level = report[1];
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::without_charge(
        level,
        format!("JBL Quantum 910 passive report 0x08: level {}% at byte 1", level),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_two_feature_rows_and_one_passive_row() {
        assert_eq!(ROWS.len(), 3);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Feature).count(), 2);
        assert_eq!(
            ROWS.iter().filter(|row| row.variant == Variant::Quantum910Passive).count(),
            1
        );
        assert!(row_matches(&ROWS[0], 0x0ECB, 0x2069, 0xFF13, 0x0000));
        assert!(!row_matches(&ROWS[0], 0x0ECB, 0x2069, 0xFF13, 0x0001));
        assert!(!row_matches(&ROWS[0], 0x0ECA, 0x2069, 0xFF13, 0x0000));
        assert_eq!(
            row_for(0x0ECB, 0x2088, 0xFF13, 0x0000).unwrap().variant,
            Variant::Feature
        );
        assert_eq!(
            row_for(0x0ECB, 0x2088, 0xFF13, 0x0001).unwrap().variant,
            Variant::Quantum910Passive
        );
        assert!(row_for(0x0ECB, 0x2088, 0xFF13, 0x0002).is_none());
    }

    #[test]
    fn feature_status_one_requests_the_battery_read() {
        assert_eq!(
            parse_feature_status(&[0x68, 0x01]),
            Ok(FeatureStatus::QueryBattery)
        );
        for link in [0x00u8, 0x02, 0x7F, 0xFF] {
            assert_eq!(
                parse_feature_status(&[0x68, link]),
                Ok(FeatureStatus::Offline)
            );
        }
    }

    #[test]
    fn feature_status_rejects_wrong_id_and_short_replies() {
        assert_eq!(
            parse_feature_status(&[0x68]),
            Err(Error::ShortReport { got: 1, need: 2 })
        );
        assert_eq!(
            parse_feature_status(&[]),
            Err(Error::ShortReport { got: 0, need: 2 })
        );
        assert!(matches!(
            parse_feature_status(&[0x67, 0x01]),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn feature_battery_accepts_one_through_hundred_and_marks_estimate() {
        for level in [1u8, 2, 50, 99, 100] {
            let reading = parse_feature_battery(&[0x49, level]).unwrap();
            assert_eq!(reading.battery, level);
            assert_eq!(reading.charging, None);
            assert!(!reading.on_power);
            assert!(reading.note.contains("estimated"));
        }
    }

    #[test]
    fn feature_battery_rejects_zero_over_hundred_and_wrong_id() {
        for level in [0u8, 101, 200, 255] {
            assert_eq!(
                parse_feature_battery(&[0x49, level]),
                Err(Error::OutOfRange(level as i64))
            );
        }
        assert!(matches!(
            parse_feature_battery(&[0x48, 50]),
            Err(Error::Unexpected { .. })
        ));
        assert_eq!(
            parse_feature_battery(&[0x49]),
            Err(Error::ShortReport { got: 1, need: 2 })
        );
    }

    #[test]
    fn passive_report_reads_byte_one_without_charge_or_estimation_flags() {
        for level in [0u8, 1, 50, 99, 100] {
            let reading = parse_quantum910_passive(&[0x08, level]).unwrap();
            assert_eq!(reading.battery, level);
            assert_eq!(reading.charging, None);
            assert!(!reading.on_power);
            assert!(reading.note.contains("passive report"));
            assert!(!reading.note.contains("estimated"));
        }
    }

    #[test]
    fn passive_report_rejects_bad_level_wrong_id_and_short_frame() {
        for level in [101u8, 128, 255] {
            assert_eq!(
                parse_quantum910_passive(&[0x08, level]),
                Err(Error::OutOfRange(level as i64))
            );
        }
        assert!(matches!(
            parse_quantum910_passive(&[0x09, 50]),
            Err(Error::Unexpected { .. })
        ));
        assert_eq!(
            parse_quantum910_passive(&[0x08]),
            Err(Error::ShortReport { got: 1, need: 2 })
        );
    }
}
