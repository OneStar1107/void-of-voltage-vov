//! XIBERIA (西伯利亚) T7 headset reader: 36F9:F009 and 36F9:F008.
//!
//! Read-only: the driver emits exactly one vendor *query* and reads one answer.
//! It never writes a setting, filter, EQ, lighting or firmware byte, and it
//! refuses any answer whose header is not the one it asked for instead of
//! guessing a number.
//!
//! # Two models, two queries
//!
//! | product           | pid    | usage page | query the host writes    | level at |
//! | ----------------- | ------ | ---------- | ------------------------ | -------- |
//! | T7 GT (36F9:F009) | 0xF009 | 0xFF90     | 55 10 01 00 + 60 zeros   | byte 7   |
//! | T7    (36F9:F008) | 0xF008 | 0xFF00     | 55 65 00 + 61 zeros      | byte 3   |
//!
//! # Why the T7 GT is read with 55 10 01
//!
//! 0.3.0 read the T7 GT with the same `55 65 00` the older T7 uses. That answer
//! arrives in 1-2 ms and its byte 3 sat on 87 for a full day while the vendor
//! application (XIBERIA HUB) showed 100%. A USB capture of the vendor
//! application on this machine (2026-12-10) shows it never sends `55 65 00` at
//! all: it sends `55 10 01 00` and waits 100-290 ms for an answer that really
//! does cross the 2.4 GHz link. The 1-2 ms reply is the receiver answering out
//! of its own memory; the 100-290 ms reply is the headset answering.
//!
//! # The two answers `55 10 01 00` can produce
//!
//! Connected (receiver has the headset on the link):
//!
//! ```text
//! 55 10 01 0B 01 64 22 64 01 00 00 01 01 00 07 00
//!          ^^ ^^ ^^ ^^ ^^
//!          |  |  |  |  +- byte 8..: flags, effect not decoded yet
//!          |  |  |  +---- byte 7: charge level in percent (0x64 = 100)
//!          |  |  +------- byte 6: volume (0x22 = 34; the user pressed the
//!          |  |                   volume keys and this byte moved 50 -> 34)
//!          |  +---------- byte 5: 100 in every sample, connected or not
//!          +------------- byte 4: 01 = headset is on the link
//! byte 3 = payload length (0x08 or 0x0B)
//! ```
//!
//! Not connected — the headset sits on its charging dock, where the vendor
//! application also cannot read anything and asks the user to reconnect:
//!
//! ```text
//! 55 10 01 08 00 64 32 00 00 00 00 00
//!              ^^    ^^
//!              |     +- byte 7: 00, no measurement exists
//!              +------- byte 4: 00, no link
//! ```
//!
//! The docked answer is a receiver-local placeholder (1-2 ms, no radio). Its
//! byte 5 also reads 100, so byte 5 is a constant and never the level; byte 7
//! is the only byte that is 0 without a link and a percentage with one. Walking
//! the headset 5-10 m away left byte 7 at 100, which rules out a signal
//! strength reading.
//!
//! # Charge state
//!
//! There is no protocol charge bit, but the link flag *is* a power-path statement:
//! the dock and the USB cable both take the 2.4G link down, and the headset only
//! answers with a link-up packet when it is off them. So the link flag is mapped to
//! [Reading::charging] as `Some(true)` (link down = on USB power) or
//! `Some(false)` (link up = off the dock/cable), which lets the power machine end
//! a charge claim on the very first poll after the cable is pulled. Without that
//! contrary evidence the row stayed `fullOnPower` until the three-minute stale
//! window, which the user saw as "still charging after unplugging".

use super::{Error, Reading, Step};

pub const ID: &str = "xiberia";

/// XIBERIA's USB vendor id.
pub const VID_XIBERIA: u16 = 0x36F9;

/// 西伯利亚 T7 GT (the model verified on this machine).
pub const PID_T7_GT: u16 = 0xF009;

/// Older 西伯利亚 T7; same legacy query, different usage page.
pub const PID_T7: u16 = 0xF008;

/// Vendor usage page of the T7 GT.
pub const PAGE_T7_GT: u16 = 0xFF90;

/// Vendor usage page of the older T7.
pub const PAGE_T7: u16 = 0xFF00;

/// Both models take and return a 64-byte report.
pub const REPORT_LEN: usize = 64;

/// Legacy query of the older T7: bytes 0..=2, the rest zero padding.
pub const LEGACY_QUERY: [u8; 3] = [0x55, 0x65, 0x00];

/// Byte index of the level inside a legacy answer.
pub const LEGACY_LEVEL_INDEX: usize = 3;

/// Shortest legacy answer that can still hold the level.
pub const LEGACY_MIN_LEN: usize = LEGACY_LEVEL_INDEX + 1;

/// T7 GT status query: bytes 0..=3, the rest zero padding.
pub const STATUS_QUERY: [u8; 4] = [0x55, 0x10, 0x01, 0x00];

/// Byte index of the payload length inside a T7 GT status answer.
pub const STATUS_LEN_INDEX: usize = 3;

/// Byte index of the link flag inside a T7 GT status answer.
pub const STATUS_LINK_INDEX: usize = 4;

/// Byte index of the level inside a T7 GT status answer.
pub const STATUS_LEVEL_INDEX: usize = 7;

/// Shortest T7 GT answer that can still hold the level.
pub const STATUS_MIN_LEN: usize = STATUS_LEVEL_INDEX + 1;

/// The value of [STATUS_LINK_INDEX] when the headset is on the link.
pub const STATUS_LINK_UP: u8 = 0x01;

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

/// The 64-byte legacy query: 55 65 00 then zeros.
pub fn legacy_query() -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[..LEGACY_QUERY.len()].copy_from_slice(&LEGACY_QUERY);
    report
}

/// The 64-byte T7 GT status query: 55 10 01 00 then zeros.
pub fn status_query() -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[..STATUS_QUERY.len()].copy_from_slice(&STATUS_QUERY);
    report
}

/// Read the level out of an older-T7 answer (`55 65 00 …`).
pub fn parse_legacy(report: &[u8]) -> Result<Reading, Error> {
    if report.len() < LEGACY_MIN_LEN {
        return Err(Error::short(report.len(), LEGACY_MIN_LEN));
    }
    if report[0] != LEGACY_QUERY[0] || report[1] != LEGACY_QUERY[1] {
        return Err(Error::unexpected(format!(
            "header {:02X} {:02X}, the legacy T7 query is {:02X} {:02X}",
            report[0], report[1], LEGACY_QUERY[0], LEGACY_QUERY[1]
        )));
    }
    let level = report[LEGACY_LEVEL_INDEX];
    if level > MAX_LEVEL {
        return Err(Error::OutOfRange(i64::from(level)));
    }
    Ok(Reading::without_charge(
        level,
        format!(
            "XIBERIA T7 55 65 level {level}% at byte {LEGACY_LEVEL_INDEX} (charging unknown)"
        ),
    ))
}

/// Read the level out of a T7 GT status answer (`55 10 01 …`).
///
/// * The header must be the one asked for.
/// * Byte 3 is the payload length; the answer needs at least 8 bytes.
/// * Byte 4 must be [STATUS_LINK_UP]: with the headset on its charging dock the
///   receiver answers from memory with the link flag clear, and that answer
///   carries no measurement — it is refused instead of being shown as a level.
/// * Byte 7 is the level; above 100 is [Error::OutOfRange], never clamped.
pub fn parse_status(report: &[u8]) -> Result<Reading, Error> {
    if report.len() < STATUS_MIN_LEN {
        return Err(Error::short(report.len(), STATUS_MIN_LEN));
    }
    if report[0] != STATUS_QUERY[0] || report[1] != STATUS_QUERY[1] || report[2] != STATUS_QUERY[2] {
        return Err(Error::unexpected(format!(
            "header {:02X} {:02X} {:02X}, the T7 GT status query is {:02X} {:02X} {:02X}",
            report[0], report[1], report[2], STATUS_QUERY[0], STATUS_QUERY[1], STATUS_QUERY[2]
        )));
    }
    if report[STATUS_LINK_INDEX] != STATUS_LINK_UP {
        // The receiver's docked/cabled placeholder: link down, byte 7 = 0. The
        // headset sits on its charging dock or on a USB cable, which is exactly
        // when its 2.4G radio is unavailable. That is "on power", not "asleep":
        // the old code turned this into a silent pass and the wake watchdog
        // eventually painted the row grey while the headset was charging.
        if report[STATUS_LEVEL_INDEX] == 0 {
            return Ok(Reading::on_power(
                "XIBERIA T7 GT on USB power (dock or cable): link down, receiver placeholder",
            ));
        }
        return Err(Error::no_reading(format!(
            "headset not on the link (byte {STATUS_LINK_INDEX} = {:02X}); the charging dock \
             answers from memory and carries no level",
            report[STATUS_LINK_INDEX]
        )));
    }
    let level = report[STATUS_LEVEL_INDEX];
    if level > MAX_LEVEL {
        return Err(Error::OutOfRange(i64::from(level)));
    }
    Ok(Reading::new(
        level,
        // The link is up, so the headset is on its 2.4G radio, not on the dock or
        // a USB cable. That is contrary evidence for a live charge claim; without
        // it the power machine could only retire "charging" after the stale
        // window, which made an unplugged headset keep the bolt for minutes.
        Some(false),
        format!(
            "XIBERIA T7 GT 55 10 01 level {level}% at byte {STATUS_LEVEL_INDEX} (link up: off the dock/cable, not charging)"
        ),
    ))
}

/// Read a level out of whichever answer arrived, by its header.
///
/// The wizard feeds pasted captures through here, so it must accept both the
/// legacy and the status layout without being told which one it is looking at.
pub fn parse_answer(report: &[u8]) -> Result<Reading, Error> {
    match report {
        [0x55, 0x10, ..] => parse_status(report),
        [0x55, 0x65, ..] => parse_legacy(report),
        _ => Err(Error::unexpected(format!(
            "header {:02X} {:02X}, expected 55 10 (T7 GT status) or 55 65 (legacy T7)",
            report.first().copied().unwrap_or(0),
            report.get(1).copied().unwrap_or(0)
        ))),
    }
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

    /// Emit the one query this model has.
    pub fn start(&mut self) -> Step {
        if !matches(self.vid, self.pid, self.usage_page) {
            self.phase = Phase::Finished;
            return Step::Fail(Error::unexpected(format!(
                "{:04X}:{:04X} usage page 0x{:04X} is not a XIBERIA T7 endpoint",
                self.vid, self.pid, self.usage_page
            )));
        }
        self.phase = Phase::Asked;
        match self.pid {
            PID_T7_GT => Step::Send(status_query().to_vec()),
            _ => Step::Send(legacy_query().to_vec()),
        }
    }

    /// Hand back the report the headset answered with.
    pub fn feed(&mut self, report: &[u8]) -> Step {
        if self.phase == Phase::Finished {
            return Step::Fail(Error::unexpected(
                "report arrived after the driver already settled",
            ));
        }
        self.phase = Phase::Finished;
        match parse_answer(report) {
            Ok(reading) => Step::Done(reading),
            Err(error) => Step::Fail(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    /// The first four bytes the older T7 GT gave on this machine (78% at byte 3).
    const T7_GT_LEGACY_PREFIX: [u8; 4] = [0x55, 0x65, 0x00, 0x4E];

    /// A real T7 GT status answer, captured 2026-12-10 with the headset on the
    /// link: 100% at byte 7, volume 34 at byte 6.
    const STATUS_CONNECTED: &str = "55 10 01 0B 01 64 22 64 01 00 00 01 01 00 07 00";

    /// The same headset answering from the receiver while it sat on its charging
    /// dock: link flag clear, no measurement.
    const STATUS_DOCKED: &str = "55 10 01 08 00 64 32 00 00 00 00 00";

    fn report64(prefix: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; REPORT_LEN];
        report[..prefix.len()].copy_from_slice(prefix);
        report
    }

    #[test]
    fn t7_gt_status_reads_100_percent_from_byte_7() {
        let pasted = parse_hex(STATUS_CONNECTED).expect("hex");
        let report = report64(&pasted);
        let reading = parse_status(&report).expect("100%");
        assert_eq!(reading.battery, 100);
        assert_eq!(
            reading.charging,
            Some(false),
            "link up means off the dock/cable; it is contrary evidence to charging"
        );
        assert!(reading.note.contains("byte 7"), "note {}", reading.note);
    }

    #[test]
    fn the_docked_answer_is_on_power_not_asleep() {
        let pasted = parse_hex(STATUS_DOCKED).expect("hex");
        let report = report64(&pasted);
        let reading = parse_status(&report).expect("docked is a reading");
        assert_eq!(reading.battery, 0);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.on_power, "the scan must not invent a level");
    }

    #[test]
    fn a_link_down_answer_with_a_level_is_still_refused() {
        let mut report = report64(&parse_hex(STATUS_DOCKED).expect("hex"));
        report[STATUS_LEVEL_INDEX] = 55;
        match parse_status(&report) {
            Err(Error::NoReading(detail)) => assert!(detail.contains("not on the link"), "detail {detail}"),
            other => panic!("expected NoReading, got {other:?}"),
        }
    }

    #[test]
    fn the_docked_answer_still_carries_100_at_byte_5() {
        // Why byte 5 cannot be the level: it reads 100 in an answer that reports
        // no link at all, so a driver that parsed it would show 100% for a
        // headset it never reached.
        let report = report64(&parse_hex(STATUS_DOCKED).expect("hex"));
        assert_eq!(report[5], 100);
        assert_eq!(report[7], 0);
    }

    #[test]
    fn zero_and_full_are_legal_status_levels() {
        let mut zero = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
        zero[STATUS_LEVEL_INDEX] = 0;
        assert_eq!(parse_status(&zero).expect("0%").battery, 0);
        let mut full = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
        full[STATUS_LEVEL_INDEX] = 100;
        assert_eq!(parse_status(&full).expect("100%").battery, 100);
    }

    #[test]
    fn a_status_level_above_100_is_out_of_range() {
        let mut report = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
        report[STATUS_LEVEL_INDEX] = 101;
        assert_eq!(parse_status(&report), Err(Error::OutOfRange(101)));
    }

    #[test]
    fn a_status_answer_with_the_legacy_header_is_rejected() {
        let report = report64(&[0x55, 0x65, 0x00, 0x4E]);
        match parse_status(&report) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("55 10 01"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn t7_gt_legacy_answer_reads_78_percent() {
        let pasted = parse_hex("55 65 00 4E").expect("hex");
        let report = report64(&pasted);
        assert_eq!(&report[..4], &T7_GT_LEGACY_PREFIX);
        let reading = parse_legacy(&report).expect("78%");
        assert_eq!(reading.battery, 78);
        assert_eq!(reading.charging, None, "the T7 reports no charge state");
        assert!(reading.note.contains("78"), "note {}", reading.note);
    }

    #[test]
    fn a_short_legacy_answer_is_a_short_report() {
        let error = parse_legacy(&[0x55, 0x65, 0x00]).expect_err("3 bytes");
        match error {
            Error::ShortReport { got, need } => {
                assert_eq!(got, 3);
                assert_eq!(need, LEGACY_MIN_LEN);
            }
            other => panic!("expected ShortReport, got {other:?}"),
        }
    }

    #[test]
    fn a_level_above_100_is_out_of_range() {
        let error = parse_legacy(&report64(&[0x55, 0x65, 0x00, 0x65])).expect_err("101");
        assert_eq!(error, Error::OutOfRange(101));
    }

    #[test]
    fn the_answer_parser_dispatches_on_the_header() {
        let status = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
        assert_eq!(parse_answer(&status).expect("status").battery, 100);
        let legacy = report64(&[0x55, 0x65, 0x00, 0x32]);
        assert_eq!(parse_answer(&legacy).expect("legacy").battery, 50);
        match parse_answer(&[0xAA, 0xBB, 0x00, 0x4E]) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("55 10"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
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
    fn the_queries_are_the_measured_bytes_then_zeros() {
        let status = status_query();
        assert_eq!(status.len(), REPORT_LEN);
        assert_eq!(&status[..4], &STATUS_QUERY);
        assert!(status[4..].iter().all(|byte| *byte == 0));

        let legacy = legacy_query();
        assert_eq!(legacy.len(), REPORT_LEN);
        assert_eq!(&legacy[..3], &LEGACY_QUERY);
        assert!(legacy[3..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn the_t7_gt_driver_asks_with_the_status_query() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT, "crocis T7 GT");
        match driver.start() {
            Step::Send(report) => {
                assert_eq!(report.len(), REPORT_LEN);
                assert_eq!(&report[..4], &STATUS_QUERY);
            }
            other => panic!("expected Send, got {other:?}"),
        }
        let answer = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
        match driver.feed(&answer) {
            Step::Done(reading) => assert_eq!(reading.battery, 100),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn the_older_t7_driver_still_asks_with_the_legacy_query() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7, PAGE_T7, "");
        match driver.start() {
            Step::Send(report) => assert_eq!(&report[..3], &LEGACY_QUERY),
            other => panic!("expected Send, got {other:?}"),
        }
        match driver.feed(&report64(&[0x55, 0x65, 0x00, 0x32])) {
            Step::Done(reading) => assert_eq!(reading.battery, 50),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn the_driver_reports_power_while_the_headset_is_docked() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT, "");
        assert!(matches!(driver.start(), Step::Send(_)));
        match driver.feed(&report64(&parse_hex(STATUS_DOCKED).expect("hex"))) {
            Step::Done(reading) => {
                assert!(reading.on_power, "docked is a power verdict, not a level");
                assert_eq!(reading.charging, Some(true));
            }
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn driver_refuses_a_second_answer_after_it_settled() {
        let mut driver = Driver::new(VID_XIBERIA, PID_T7_GT, PAGE_T7_GT, "");
        let answer = report64(&parse_hex(STATUS_CONNECTED).expect("hex"));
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
        let mut driver = Driver::new(VID_XIBERIA, PID_T7, PAGE_T7, "");
        let answer = report64(&[0x55, 0x65, 0x00, 0x32]);
        match driver.feed(&answer) {
            Step::Done(reading) => assert_eq!(reading.battery, 50),
            other => panic!("expected Done, got {other:?}"),
        }
    }
}
