//! Sony INZONE H5 / H9 II / Buds USB receivers — Sony HCI BATTERY_INFO GET.
//!
//! Fact sources: myfinder `engine/providers/sony_inzone.py` and its public
//! capture tests `engine/tests/test_sony_inzone.py`; myfinder
//! `engine/upstream-protocols.md` ("Sony INZONE H5, H9 II and Buds USB
//! receivers"); X-Battery `src/backends/inzone.rs`. Protocol facts only; the
//! implementation below is original and shares no upstream code.
//!
//! All three receivers answer on a Sony vendor collection (`FF04`, 64-byte
//! Report 0x02 in both directions including the report id):
//!
//! ```text
//! request 02 0C 01 00 FC 08 96 C3 41 04 01 <tid lo> <tid hi> <sum(6..13)> 00...
//! reply   02 <len> 04 FF <len-3> 00 96 C3 14 04 <10|A0> <tid lo> <tid hi>
//!         <payload...> <sum(5..=len)> 00...
//! ```
//!
//! The reply is accepted only when its length envelope, source, event,
//! current transaction id and checksum all match. Transaction id 1 belongs to
//! unsolicited receiver pushes and is never used for a query or accepted here.
//!
//! Payload (one `(charge, level)` pair per unit):
//! * H5 / H9 II: one pair for the headset; level 0xFF means unavailable.
//! * Buds: three pairs in the order left, right, case; each level 0xFF means
//!   that unit is unavailable and the others stay valid. The case never has a
//!   charge state. Charge byte 1 = charging, 0 = not charging, anything else
//!   is unknown.
//!
//! Only this battery GET is defined; nothing here writes a headset setting.

use super::Error;

pub const ID: &str = "sony-inzone";
pub const VID: u16 = 0x054C;
pub const PAGE: u16 = 0xFF04;
pub const REPORT_ID: u8 = 0x02;
pub const REPORT_LEN: usize = 64;
pub const PID_H5: u16 = 0x0EBF;
pub const PID_H9_II: u16 = 0x0FA8;
pub const PID_BUDS: u16 = 0x0EC2;
/// H9 II's FF04:0001 collection lives on interface 5 (`MI_05`).
pub const H9_II_INTERFACE: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    H5,
    H9II,
    Buds,
}

impl Model {
    pub fn pid(self) -> u16 {
        match self {
            Model::H5 => PID_H5,
            Model::H9II => PID_H9_II,
            Model::Buds => PID_BUDS,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::H5 => "Sony INZONE H5",
            Model::H9II => "Sony INZONE H9 II",
            Model::Buds => "Sony INZONE Buds",
        }
    }

    pub fn is_buds(self) -> bool {
        matches!(self, Model::Buds)
    }
}

/// One battery-bearing part of the reply. Non-Buds models only use `Headset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Headset,
    Left,
    Right,
    Case,
}

impl Part {
    /// Row-id suffix VOV appends for a Buds unit; `None` for a single-unit headset.
    pub fn suffix(self) -> Option<&'static str> {
        match self {
            Part::Headset => None,
            Part::Left => Some("left"),
            Part::Right => Some("right"),
            Part::Case => Some("case"),
        }
    }
}

/// Map the optional id suffix back to a part. Buds always need one of
/// `left`/`right`/`case`; H5 and H9 II have no suffix.
pub fn part_from_suffix(model: Model, suffix: Option<&str>) -> Option<Part> {
    match (model, suffix) {
        (Model::Buds, Some("left")) => Some(Part::Left),
        (Model::Buds, Some("right")) => Some(Part::Right),
        (Model::Buds, Some("case")) => Some(Part::Case),
        (_, None) if !model.is_buds() => Some(Part::Headset),
        _ => None,
    }
}

/// Localized display names. Every entry stays within the device-name limit (32).
pub fn unit_name(model: Model, part: Part) -> (&'static str, &'static str) {
    match (model, part) {
        (Model::H5, Part::Headset) => ("Sony INZONE H5", "Sony INZONE H5"),
        (Model::H9II, Part::Headset) => ("Sony INZONE H9 II", "Sony INZONE H9 II"),
        (Model::Buds, Part::Left) => ("Sony INZONE Buds 左耳", "Sony INZONE Buds Left"),
        (Model::Buds, Part::Right) => ("Sony INZONE Buds 右耳", "Sony INZONE Buds Right"),
        (Model::Buds, Part::Case) => ("Sony INZONE Buds 充电盒", "Sony INZONE Buds Case"),
        _ => (model.name(), model.name()),
    }
}

/// Exact receiver and collection gate: model PID, `FF04`, the evidenced
/// top-level usage, H9 II interface 5 and 64-byte input/output reports.
///
/// H5 usage 1 is what Windows reports (#813 in myfinder); HeadsetControl also
/// lists `FF04:0002` for the same receiver, so both usages are admitted. The
/// caller still has to require exactly one eligible collection per receiver.
pub fn model_for_collection(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    interface: Option<u8>,
    input_len: u16,
    output_len: u16,
) -> Option<Model> {
    if vid != VID || page != PAGE {
        return None;
    }
    if usize::from(input_len) != REPORT_LEN || usize::from(output_len) != REPORT_LEN {
        return None;
    }
    match pid {
        PID_H5 if usage == 1 || usage == 2 => Some(Model::H5),
        PID_H9_II if usage == 1 && interface == Some(H9_II_INTERFACE) => Some(Model::H9II),
        PID_BUDS if usage == 1 => Some(Model::Buds),
        _ => None,
    }
}

/// One unit's decoded battery state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitReading {
    /// 0..=100; `None` when the reply carried 0xFF (unit unavailable).
    pub level: Option<u8>,
    /// The device's own 0/1 charge bit; `None` when unknown. Always `None` for the case.
    pub charging: Option<bool>,
}

/// Decoded reply. H5/H9 II fill `headset`; Buds fill the three unit fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub model: Model,
    pub headset: Option<UnitReading>,
    pub left: Option<UnitReading>,
    pub right: Option<UnitReading>,
    pub case: Option<UnitReading>,
}

impl Status {
    pub fn unit(&self, part: Part) -> Option<UnitReading> {
        match part {
            Part::Headset => self.headset,
            Part::Left => self.left,
            Part::Right => self.right,
            Part::Case => self.case,
        }
    }
}

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte))
}

/// The only command this module emits: a 64-byte BATTERY_INFO GET for a fresh
/// transaction id (>= 2; id 1 is reserved for receiver pushes).
pub fn request(tid: u16) -> Result<[u8; REPORT_LEN], Error> {
    if tid < 2 {
        return Err(Error::unexpected("Sony HCI transaction id must be >= 2"));
    }
    let mut report = [0u8; REPORT_LEN];
    report[..11].copy_from_slice(&[
        0x02, 0x0C, 0x01, 0x00, 0xFC, 0x08, 0x96, 0xC3, 0x41, 0x04, 0x01,
    ]);
    report[11..13].copy_from_slice(&tid.to_le_bytes());
    report[13] = checksum(&report[6..13]);
    Ok(report)
}

fn charge_of(byte: u8) -> Option<bool> {
    match byte {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Decode one `(charge, level)` pair. `None` means the pair is unusable
/// (level > 100 other than 0xFF); `Some` with `level: None` is the documented
/// 0xFF unavailable signal. Charge is only meaningful while the level is known
/// and the unit is not the case (`charge_known`).
fn decode_unit(charger: u8, level: u8, charge_known: bool) -> Option<UnitReading> {
    let level = match level {
        0..=100 => Some(level),
        0xFF => None,
        _ => return None,
    };
    let charging = if level.is_some() && charge_known {
        charge_of(charger)
    } else {
        None
    };
    Some(UnitReading { level, charging })
}

/// Parse and validate one Report 0x02 input report for `tid`.
pub fn parse(report: &[u8], tid: u16, model: Model) -> Result<Status, Error> {
    if tid < 2 {
        return Err(Error::unexpected("Sony HCI transaction id must be >= 2"));
    }
    if report.len() != REPORT_LEN {
        return Err(Error::unexpected(format!(
            "Sony HCI report is {} bytes, expected {REPORT_LEN}",
            report.len()
        )));
    }
    if report[0] != REPORT_ID {
        return Err(Error::unexpected("Sony HCI report is not Report 0x02"));
    }
    let minimum = if model.is_buds() { 6 } else { 2 };
    let length = usize::from(report[1]);
    if length < 12 + minimum || length > REPORT_LEN - 2 {
        return Err(Error::unexpected(format!(
            "Sony HCI length {length} outside {}..={}",
            12 + minimum,
            REPORT_LEN - 2
        )));
    }
    if report[2..4] != [0x04, 0xFF] {
        return Err(Error::unexpected("Sony HCI reply is not a vendor event (04 FF)"));
    }
    if usize::from(report[4]) != length - 3 {
        return Err(Error::unexpected("Sony HCI parameter length disagrees with envelope"));
    }
    if report[5..10] != [0x00, 0x96, 0xC3, 0x14, 0x04] {
        return Err(Error::unexpected("Sony HCI source/event is not BATTERY_INFO"));
    }
    if report[10] != 0x10 && report[10] != 0xA0 {
        return Err(Error::unexpected("Sony HCI BATTERY_INFO has an unknown event class"));
    }
    if u16::from_le_bytes([report[11], report[12]]) != tid {
        return Err(Error::unexpected("Sony HCI transaction id does not match the query"));
    }
    if checksum(&report[5..length + 1]) != report[length + 1] {
        return Err(Error::unexpected("Sony HCI checksum mismatch"));
    }

    let payload = &report[13..=length];
    let mut status = Status {
        model,
        headset: None,
        left: None,
        right: None,
        case: None,
    };
    if model.is_buds() {
        status.left = decode_unit(payload[0], payload[1], true);
        status.right = decode_unit(payload[2], payload[3], true);
        status.case = decode_unit(payload[4], payload[5], false);
    } else {
        let unit = decode_unit(payload[0], payload[1], true)
            .ok_or(Error::OutOfRange(i64::from(payload[1])))?;
        status.headset = Some(unit);
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    // Public captures copied as byte facts from myfinder's test_sony_inzone.py.
    const BUDS_BOTH: &str = "02 12 04 FF 0F 00 96 C3 14 04 10 01 00 00 64 00 64 FF 61 AA";
    const BUDS_ONE: &str = "02 12 04 FF 0F 00 96 C3 14 04 10 01 00 00 FF 00 64 FF 61 45";
    const H5_CHARGING: &str = "02 0E 04 FF 0B 00 96 C3 14 04 A0 01 00 01 64 77";

    fn capture(hex: &str) -> [u8; REPORT_LEN] {
        let mut report = [0u8; REPORT_LEN];
        let bytes = parse_hex(hex).expect("hex capture");
        report[..bytes.len()].copy_from_slice(&bytes);
        report
    }

    fn resign(sample: &[u8; REPORT_LEN], tid: u16) -> [u8; REPORT_LEN] {
        let mut report = *sample;
        report[11..13].copy_from_slice(&tid.to_le_bytes());
        let end = usize::from(report[1]) + 1;
        report[end] = checksum(&report[5..end]);
        report
    }

    /// Build a reply for arbitrary `(charge, level)` pairs; `length` is always
    /// 13 + payload length, matching the captured envelopes.
    fn reply(tid: u16, event: u8, pairs: &[(u8, u8)]) -> [u8; REPORT_LEN] {
        let mut report = [0u8; REPORT_LEN];
        let length = 12 + pairs.len() * 2;
        report[0] = REPORT_ID;
        report[1] = length as u8;
        report[2] = 0x04;
        report[3] = 0xFF;
        report[4] = (length - 3) as u8;
        report[5..10].copy_from_slice(&[0x00, 0x96, 0xC3, 0x14, 0x04]);
        report[10] = event;
        report[11..13].copy_from_slice(&tid.to_le_bytes());
        for (index, (charge, level)) in pairs.iter().enumerate() {
            report[13 + index * 2] = *charge;
            report[14 + index * 2] = *level;
        }
        let end = length + 1;
        report[end] = checksum(&report[5..end]);
        report
    }

    #[test]
    fn request_matches_the_documented_battery_get_only() {
        let query = request(7).expect("valid tid");
        assert_eq!(
            &query[..14],
            &[0x02, 0x0C, 0x01, 0x00, 0xFC, 0x08, 0x96, 0xC3, 0x41, 0x04, 0x01, 0x07, 0x00, 0xA6]
        );
        assert!(query[14..].iter().all(|byte| *byte == 0));
        assert_eq!(&request(2).unwrap()[11..14], &[0x02, 0x00, 0xA1]);
        assert_eq!(&request(0x1234).unwrap()[11..14], &[0x34, 0x12, 0xE5]);
        assert!(request(u16::MAX).is_ok());
        // Transaction 0 is reserved and 1 is used by unsolicited pushes.
        assert!(request(0).is_err());
        assert!(request(1).is_err());
    }

    #[test]
    fn public_captures_decode_buds_and_headsets() {
        let buds = parse(&resign(&capture(BUDS_BOTH), 7), 7, Model::Buds).unwrap();
        assert_eq!(buds.left, Some(UnitReading { level: Some(100), charging: Some(false) }));
        assert_eq!(buds.right, Some(UnitReading { level: Some(100), charging: Some(false) }));
        assert_eq!(buds.case, Some(UnitReading { level: Some(97), charging: None }));
        assert_eq!(buds.headset, None);

        let one = parse(&resign(&capture(BUDS_ONE), 7), 7, Model::Buds).unwrap();
        assert_eq!(one.left, Some(UnitReading { level: None, charging: None }));
        assert_eq!(one.right, Some(UnitReading { level: Some(100), charging: Some(false) }));
        assert_eq!(one.case, Some(UnitReading { level: Some(97), charging: None }));

        let charging = resign(&capture(H5_CHARGING), 7);
        for model in [Model::H5, Model::H9II] {
            let status = parse(&charging, 7, model).unwrap();
            assert_eq!(status.headset, Some(UnitReading { level: Some(100), charging: Some(true) }));
            assert_eq!(status.left, None);
            assert_eq!(status.right, None);
            assert_eq!(status.case, None);
        }
    }

    #[test]
    fn only_the_current_transaction_answers_a_query() {
        // Public samples carry tid 1 (the push channel): unusable as an answer.
        assert!(parse(&capture(BUDS_BOTH), 1, Model::Buds).is_err());
        assert!(parse(&resign(&capture(BUDS_BOTH), 1), 1, Model::Buds).is_err());
        assert!(parse(&capture(BUDS_BOTH), 7, Model::Buds).is_err());
        // Stale answer from an earlier query, and a fresh push for another event.
        assert!(parse(&resign(&capture(BUDS_BOTH), 6), 7, Model::Buds).is_err());
        let notification = resign(&capture(H5_CHARGING), 1);
        assert!(parse(&notification, 7, Model::H5).is_err());
        assert!(parse(&resign(&capture(H5_CHARGING), 7), 7, Model::H5).is_ok());
    }

    #[test]
    fn malformed_header_length_source_and_checksum_are_rejected() {
        let valid = resign(&capture(BUDS_BOTH), 7);
        for position in [0usize, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 19] {
            let mut corrupt = valid;
            corrupt[position] ^= 1;
            if position == 19 {
                // Checksum byte itself.
                assert!(parse(&corrupt, 7, Model::Buds).is_err(), "position {position}");
            } else if position == 1 || position == 4 {
                // Length changes also break the envelope before the checksum.
                assert!(parse(&corrupt, 7, Model::Buds).is_err(), "position {position}");
            } else {
                assert!(parse(&corrupt, 7, Model::Buds).is_err(), "position {position}");
            }
        }
        // Re-signing a corrupted source byte must not rescue it.
        let mut bad_source = valid;
        bad_source[8] = 0x12;
        bad_source[19] = checksum(&bad_source[5..19]);
        assert!(parse(&bad_source, 7, Model::Buds).is_err());
        // Report length must be exactly 64 bytes, not merely at least.
        assert!(parse(&valid[..63], 7, Model::Buds).is_err());
        let mut long = valid.to_vec();
        long.push(0);
        assert!(parse(&long, 7, Model::Buds).is_err());
        // Wrong envelope length: below minimum and above the last checksum slot.
        let mut short_buds = valid;
        short_buds[1] = 17;
        assert!(parse(&short_buds, 7, Model::Buds).is_err());
        let mut long_buds = valid;
        long_buds[1] = 63;
        assert!(parse(&long_buds, 7, Model::Buds).is_err());
        // A 2-pair envelope is too short to carry the Buds' three units.
        let short_payload = reply(7, 0x10, &[(0, 100), (0, 100)]);
        assert!(parse(&short_payload, 7, Model::Buds).is_err());
        assert!(parse(&short_payload, 7, Model::H5).is_ok());
        // 0x10 and 0xA0 are the two captured BATTERY_INFO event classes only.
        assert!(parse(&reply(7, 0x00, &[(0, 100)]), 7, Model::H5).is_err());
        assert!(parse(&reply(7, 0xA0, &[(0, 100)]), 7, Model::H5).is_ok());
    }

    #[test]
    fn headset_levels_and_charge_flags_follow_the_documented_ranges() {
        for level in 0u8..=100 {
            for charger in [0u8, 1, 2, 0xFF] {
                let status = parse(&reply(9, 0x10, &[(charger, level)]), 9, Model::H5).unwrap();
                assert_eq!(status.headset.unwrap().level, Some(level));
                assert_eq!(
                    status.headset.unwrap().charging,
                    match charger { 0 => Some(false), 1 => Some(true), _ => None }
                );
            }
        }
        // 0xFF is the documented unavailable signal, not 0% or a parse failure.
        let offline = parse(&reply(9, 0x10, &[(1, 0xFF)]), 9, Model::H5).unwrap();
        assert_eq!(offline.headset, Some(UnitReading { level: None, charging: None }));
        // 101..=254 is not a battery level and is rejected for a headset reply.
        for level in 101u16..=254 {
            assert!(parse(&reply(9, 0x10, &[(0, level as u8)]), 9, Model::H5).is_err(), "level {level}");
        }
    }

    #[test]
    fn a_bad_bud_unit_does_not_break_its_companions() {
        // Out-of-range left ear is dropped; right and case still decode.
        let broken = parse(&reply(9, 0x10, &[(0, 200), (1, 55), (1, 77)]), 9, Model::Buds).unwrap();
        assert_eq!(broken.left, None);
        assert_eq!(broken.right, Some(UnitReading { level: Some(55), charging: Some(true) }));
        // Case charge is always unknown even when the byte is 1.
        assert_eq!(broken.case, Some(UnitReading { level: Some(77), charging: None }));
        // 0xFF on the right ear leaves left/case intact.
        let one = parse(&reply(9, 0x10, &[(1, 40), (0, 0xFF), (0, 10)]), 9, Model::Buds).unwrap();
        assert_eq!(one.left, Some(UnitReading { level: Some(40), charging: Some(true) }));
        assert_eq!(one.right, Some(UnitReading { level: None, charging: None }));
        assert_eq!(one.case, Some(UnitReading { level: Some(10), charging: None }));
        // Unavailable ear cannot claim a charge flag; unknown charger bytes stay unknown.
        let unknown = parse(&reply(9, 0x10, &[(0xFF, 50), (2, 60), (3, 70)]), 9, Model::Buds).unwrap();
        assert_eq!(unknown.left, Some(UnitReading { level: Some(50), charging: None }));
        assert_eq!(unknown.right, Some(UnitReading { level: Some(60), charging: None }));
        assert_eq!(unknown.case, Some(UnitReading { level: Some(70), charging: None }));
    }

    #[test]
    fn collection_matching_is_limited_to_the_evidenced_receivers() {
        assert_eq!(model_for_collection(VID, PID_H5, PAGE, 1, None, 64, 64), Some(Model::H5));
        assert_eq!(model_for_collection(VID, PID_H5, PAGE, 2, None, 64, 64), Some(Model::H5));
        assert_eq!(model_for_collection(VID, PID_H5, PAGE, 3, None, 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_H9_II, PAGE, 1, Some(5), 64, 64), Some(Model::H9II));
        assert_eq!(model_for_collection(VID, PID_H9_II, PAGE, 1, Some(4), 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_H9_II, PAGE, 1, None, 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_H9_II, PAGE, 2, Some(5), 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_BUDS, PAGE, 1, None, 64, 64), Some(Model::Buds));
        assert_eq!(model_for_collection(VID, PID_BUDS, PAGE, 2, None, 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_BUDS, 0xFF00, 1, None, 64, 64), None);
        assert_eq!(model_for_collection(VID, PID_BUDS, PAGE, 1, None, 63, 64), None);
        assert_eq!(model_for_collection(VID, PID_BUDS, PAGE, 1, None, 64, 65), None);
        assert_eq!(model_for_collection(0x054C + 1, PID_BUDS, PAGE, 1, None, 64, 64), None);
        // First-generation H9/H7 (0E53, virtual serial) and the wildcard
        // Octans row (FFFF) are deliberately not claimed by this HID table.
        assert_eq!(model_for_collection(VID, 0x0E53, PAGE, 1, None, 64, 64), None);
        assert_eq!(model_for_collection(VID, 0xFFFF, PAGE, 1, None, 64, 64), None);
    }

    #[test]
    fn buds_parts_have_distinct_suffixes_and_display_names() {
        assert_eq!(part_from_suffix(Model::Buds, Some("left")), Some(Part::Left));
        assert_eq!(part_from_suffix(Model::Buds, Some("right")), Some(Part::Right));
        assert_eq!(part_from_suffix(Model::Buds, Some("case")), Some(Part::Case));
        assert_eq!(part_from_suffix(Model::Buds, None), None);
        assert_eq!(part_from_suffix(Model::Buds, Some("battery")), None);
        assert_eq!(part_from_suffix(Model::H5, None), Some(Part::Headset));
        assert_eq!(part_from_suffix(Model::H9II, None), Some(Part::Headset));
        assert_eq!(part_from_suffix(Model::H5, Some("left")), None);
        assert_eq!(Part::Headset.suffix(), None);
        assert_eq!(Part::Left.suffix(), Some("left"));
        assert_eq!(Part::Right.suffix(), Some("right"));
        assert_eq!(Part::Case.suffix(), Some("case"));
        let mut names = std::collections::BTreeSet::new();
        for (model, part) in [
            (Model::H5, Part::Headset),
            (Model::H9II, Part::Headset),
            (Model::Buds, Part::Left),
            (Model::Buds, Part::Right),
            (Model::Buds, Part::Case),
        ] {
            let (zh, en) = unit_name(model, part);
            assert!(!zh.trim().is_empty() && !en.trim().is_empty());
            assert!(zh.chars().count() <= 32, "zh name too long: {zh}");
            assert!(en.chars().count() <= 32, "en name too long: {en}");
            assert!(names.insert(en), "duplicate English name {en}");
        }
        assert_eq!(Model::H5.pid(), PID_H5);
        assert_eq!(Model::H9II.pid(), PID_H9_II);
        assert_eq!(Model::Buds.pid(), PID_BUDS);
        assert_eq!(ID, "sony-inzone");
    }
}
