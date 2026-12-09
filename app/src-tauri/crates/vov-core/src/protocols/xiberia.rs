//! XIBERIA (西伯利亚) T7 headset reader: 36F9:F009 and 36F9:F008.
//!
//! Read-only: the driver emits exactly one vendor *query* and reads one answer.
//! It never writes a setting, filter, EQ, lighting or firmware byte, and it
//! refuses any answer whose header is not the one it asked for instead of
//! guessing a number.
//!
//! # Layout
//!
//! | product           | pid      | usage page | report | query the host writes |
//! | ----------------- | -------- | ---------- | ------ | --------------------- |
//! | T7 GT (36F9:F009) | 0xF009   | 0xFF90     | 64 B   | 55 65 00 + 61 zeros   |
//! | T7    (36F9:F008) | 0xF008   | 0xFF00     | 64 B   | 55 65 00 + 61 zeros   |
//!
//! Measured on the machine this repository runs on: the 西伯利亚 T7 GT exposes
//! 36F9:F009 with usage page 0xFF90 and a 64-byte input and output report, and
//! answers the query above with 55 65 00 4E ...:
//!
//! * bytes 0..=1 echo the query header (55 65),
//! * byte 3 is the charge level in percent (0x4E = 78).
//!
//! The F008 (older T7) uses the same three-byte query on usage page 0xFF00,
//! which is what the Voltide/open adapter notes document for that model.
//!
//! The headset reports no charge state at all, so [Reading::charging] is `None`
//! and a driver must not invent one. A byte-3 value above 100 is not a level and
//! becomes an [Error::OutOfRange] rather than a clamped guess.

use super::{Error, Reading, Step};

pub const ID: &str = "xiberia";

/// XIBERIA's USB vendor id.
pub const VID_XIBERIA: u16 = 0x36F9;

/// 西伯利亚 T7 GT (the model verified on this machine).
pub const PID_T7_GT: u16 = 0xF009;

/// Older 西伯利亚 T7; same query, different usage page.
pub const PID_T7: u16 = 0xF008;

/// Vendor usage page of the T7 GT.
pub const PAGE_T7_GT: u16 = 0xFF90;

/// Vendor usage page of the older T7.
pub const PAGE_T7: u16 = 0xFF00;

/// Both models take and return a 64-byte report.
pub const REPORT_LEN: usize = 64;

/// Bytes 0..=2 of the query; the rest of the report is zero padding.
pub const QUERY: [u8; 3] = [0x55, 0x65, 0x00];

/// Byte index of the level inside the answer.
pub const LEVEL_INDEX: usize = 3;

/// Shortest answer that can still hold the level.
pub const MIN_REPORT_LEN: usize = LEVEL_INDEX + 1;

/// Highest level a reading may carry (PRD: 0..=100).
pub const MAX_LEVEL: u8 = 100;

/// The usage page a product id answers on, when this module knows the model.
pub fn page_for_pid(pid: u16) -> Option<u16> {
    match pid {
        PID_T7_GT => Some(PAGE_T7_GT),
        PID_T7 => Some(PAGE_T7),
        _ => None,
    }
}

/// True when this collection is a T7 endpoint this driver speaks.
///
/// Strict on purpose: the vendor id, one of the two product ids, and the exact
/// usage page that model answers on. Another XIBERIA product on 0xFF00 must not
/// be read with a layout that was only verified for these two headsets.
pub fn matches(vid: u16, pid: u16, usage_page: u16) -> bool {
    vid == VID_XIBERIA && page_for_pid(pid) == Some(usage_page)
}

/// The 64-byte query: 55 65 00 then zeros.
pub fn query() -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[..QUERY.len()].copy_from_slice(&QUERY);
    report
}

/// Read the charge level out of one answer.
///
/// * A report shorter than four bytes is [Error::ShortReport]; there is no level
///   to read.
/// * A report whose first two bytes are not 55 65 is [Error::Unexpected]: this is
///   a different answer, not a battery one.
/// * Byte 3 above 100 is [Error::OutOfRange]; a value that cannot be a level is
///   never clamped into one.
/// * 0 and 100 are legal readings and are returned as such.
pub fn parse_reading(report: &[u8]) -> Result<Reading, Error> {
    if report.len() < MIN_REPORT_LEN {
        return Err(Error::short(report.len(), MIN_REPORT_LEN));
    }
    if report[0] != QUERY[0] || report[1] != QUERY[1] {
        return Err(Error::unexpected(format!(
            "header {:02X} {:02X}, the T7 query is {:02X} {:02X}",
            report[0], report[1], QUERY[0], QUERY[1]
        )));
    }
    let level = report[LEVEL_INDEX];
    if level > MAX_LEVEL {
        return Err(Error::OutOfRange(i64::from(level)));
    }
    // The answer's only payload byte is byte 3. The measured 64-byte reply is
    // `55 65 00 4E` followed by 60 zero bytes, byte-for-byte stable across 44s of
    // sampling (docs/charging-detection.md §2.2), so there is no charge bit to
    // read: `None`, never `false`.
    Ok(Reading::without_charge(
        level,
        format!("XIBERIA T7 55 65 level {level}% at byte {LEVEL_INDEX} (charging unknown)"),
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Driver::start has not run yet.
    Ready,
    /// The query was handed to the transport; one answer is outstanding.
    Asked,
    /// A reading or an error was produced; nothing else may be fed.
    Finished,
}

/// One conversation with one T7 collection.
///
/// [Driver::feed] does not require [Driver::start] to have run first, so the
/// wizard can decode a pasted capture by building a driver and feeding it.
#[derive(Clone, Debug)]
pub struct Driver {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub product: String,
    phase: Phase,
}

impl Driver {
    pub fn new(vid: u16, pid: u16, usage_page: u16, product: &str) -> Self {
        Self {
            vid,
            pid,
            usage_page,
            product: product.to_string(),
            phase: Phase::Ready,
        }
    }

    /// Emit the one query this protocol has.
    pub fn start(&mut self) -> Step {
        if !matches(self.vid, self.pid, self.usage_page) {
            self.phase = Phase::Finished;
            return Step::Fail(Error::unexpected(format!(
                "{:04X}:{:04X} usage page 0x{:04X} is not a XIBERIA T7 endpoint",
                self.vid, self.pid, self.usage_page
            )));
        }
        self.phase = Phase::Asked;
        Step::Send(query().to_vec())
    }

    /// Hand back the report the headset answered with.
    pub fn feed(&mut self, report: &[u8]) -> Step {
        if self.phase == Phase::Finished {
            return Step::Fail(Error::unexpected(
                "report arrived after the driver already settled",
            ));
        }
        self.phase = Phase::Finished;
        match parse_reading(report) {
            Ok(reading) => Step::Done(reading),
            Err(error) => Step::Fail(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    /// The first four bytes the T7 GT gave on this machine (78% at byte 3); the
    /// rest of its answer is zero padding.
    const T7_GT_PREFIX: [u8; 4] = [0x55, 0x65, 0x00, 0x4E];

    fn report64(prefix: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; REPORT_LEN];
        report[..prefix.len()].copy_from_slice(prefix);
        report
    }

    #[test]
    fn t7_gt_answer_reads_78_percent() {
        // The same bytes through both entry points the app uses: the raw parser
        // and the hex route the wizard pastes into.
        let pasted = parse_hex("55 65 00 4E").expect("hex");
        let report = report64(&pasted);
        assert_eq!(report.len(), REPORT_LEN);
        assert_eq!(&report[..4], &T7_GT_PREFIX);
        let reading = parse_reading(&report).expect("78%");
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, None, "the T7 reports no charge state");
        assert!(reading.note.contains("78"), "note {}", reading.note);
    }

    #[test]
    fn zero_and_full_are_legal_levels() {
        assert_eq!(
            parse_reading(&report64(&[0x55, 0x65, 0x00, 0x00]))
                .expect("0%")
                .battery,
            0
        );
        assert_eq!(
            parse_reading(&report64(&[0x55, 0x65, 0x00, 100]))
                .expect("100%")
                .battery,
            100
        );
    }

    #[test]
    fn a_short_answer_is_a_short_report() {
        let error = parse_reading(&[0x55, 0x65, 0x00]).expect_err("3 bytes");
        match error {
            Error::ShortReport { got, need } => {
                assert_eq!(got, 3);
                assert_eq!(need, MIN_REPORT_LEN);
            }
            other => panic!("expected ShortReport, got {other:?}"),
        }
    }

    #[test]
    fn a_wrong_header_is_rejected_not_guessed() {
        let error = parse_reading(&report64(&[0xAA, 0xBB, 0x00, 0x4E])).expect_err("wrong header");
        match error {
            Error::Unexpected { detail } => assert!(detail.contains("55 65"), "detail {detail}"),
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn a_level_above_100_is_out_of_range() {
        // 0x65 = 101: a byte that cannot be a level.
        let error = parse_reading(&report64(&[0x55, 0x65, 0x00, 0x65])).expect_err("101");
        assert_eq!(error, Error::OutOfRange(101));
    }

    #[test]
    fn matches_only_the_two_documented_pages() {
        assert!(matches(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT));
        assert!(matches(VID_XIBERIA, PID_T7, PAGE_T7));
        assert!(!matches(VID_XIBERIA, PID_T7_GT, PAGE_T7), "wrong page for the GT");
        assert!(!matches(VID_XIBERIA, 0x1234, PAGE_T7_GT), "unknown product");
        assert!(!matches(0x0B05, PID_T7_GT, PAGE_T7_GT), "wrong vendor");
        assert_eq!(page_for_pid(PID_T7_GT), Some(PAGE_T7_GT));
        assert_eq!(page_for_pid(PID_T7), Some(PAGE_T7));
        assert_eq!(page_for_pid(0x0001), None);
    }

    #[test]
    fn the_query_is_55_65_00_then_zeros() {
        let query = query();
        assert_eq!(query.len(), REPORT_LEN);
        assert_eq!(&query[..3], &QUERY);
        assert!(query[3..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn driver_sends_the_query_and_finishes_on_the_answer() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT, "crocis T7 GT");
        match driver.start() {
            Step::Send(report) => {
                assert_eq!(report.len(), REPORT_LEN);
                assert_eq!(&report[..3], &QUERY);
            }
            other => panic!("expected Send, got {other:?}"),
        }
        let answer = report64(&T7_GT_PREFIX);
        match driver.feed(&answer) {
            Step::Done(reading) => assert_eq!(reading.battery, 78),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn driver_refuses_a_second_answer_after_it_settled() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT, "");
        let answer = report64(&T7_GT_PREFIX);
        assert!(matches!(driver.feed(&answer), Step::Done(_)));
        match driver.feed(&answer) {
            Step::Fail(Error::Unexpected { detail }) => {
                assert!(detail.contains("already settled"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn driver_rejects_a_collection_it_does_not_own() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7, "");
        match driver.start() {
            Step::Fail(Error::Unexpected { detail }) => {
                assert!(detail.contains("not a XIBERIA T7 endpoint"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn feed_works_without_start_for_a_pasted_capture() {
        // The wizard builds a driver and feeds the pasted bytes directly.
        let mut driver = Driver::new(VID_XIBERIA, PID_T7, PAGE_T7, "");
        let answer = report64(&[0x55, 0x65, 0x00, 0x32]);
        match driver.feed(&answer) {
            Step::Done(reading) => assert_eq!(reading.battery, 50),
            other => panic!("expected Done, got {other:?}"),
        }
    }
}
