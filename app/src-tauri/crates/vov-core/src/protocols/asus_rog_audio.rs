//! ASUS ROG headsets: GearLink 64-byte reports (Delta II / Pelta / Cetra
//! SpeedNova) and the Strix Go 2.4 feature-report status request.
//!
//! Read-only. Only two GearLink GET frames exist (`CC 12 07` battery and
//! `CC 12 08` charging, padded to 64 bytes) plus the single documented Strix
//! Go status request. No lighting, EQ, microphone, sidetone or pairing frame
//! is built here.
//!
//! # Evidence
//!
//! * myfinder `engine/providers/asus_headset.py`: VID 0x0B05, PIDs 0x1AFA
//!   (Delta II), 0x1D41 (Delta II KJP), 0x1B82 (Pelta USB-C wired), 0x1B84
//!   (Pelta 2.4G), 0x1AD3 (Cetra SpeedNova); vendor collection FF00:0001,
//!   report ID 0xCC, 64/64 bytes; query `CC 12 07` -> percent at reply[6],
//!   echo `CC 12 07 00 00`; `CC 12 08` -> charging at reply[5] (0/1);
//!   0xFE means "not known yet"; FF AA is asleep/off.
//! * Octans `engine/prototable.h` `VAR_INDEP_ROG_PELTA` (Pelta 1B84, Delta II
//!   1AFA): usage page FF00:0001, interface 3, report 0xCC, output 64 bytes,
//!   input 64 bytes; `octans_proto_parse_rog_pelta` requires 64 bytes, echo
//!   `CC 12 07 00 00`, battery [6], charge reply [5] 0/1.
//! * BatteryHub `src/drivers/rog_pelta.rs` (hardware-tested Pelta protocol):
//!   request `CC 12 07` + zeros to 64 bytes; answer `CC 12 07 00 00 <timer>
//!   <percent> ...`; `CC 12 08 ... <0/1>`; `FF AA` at bytes 1..2 or 5..6 is
//!   asleep; events `CC 12 09` / `CC 12 0E` are skipped. Pelta dongle 1B84,
//!   cable 1B82, Delta II 1AFA (and KJP 1D41 / 1AD3 in X-Battery's
//!   `readonly_table.rs`, `RogPelta`).
//! * `rog_pelta.rs` also documents 0x1E6B (Delta II Phantom Blade Zero) and
//!   0x1CAC (Cetra Open Wireless, a different `CC 12 12` L/R/case command);
//!   neither is claimed here.
//!
//! Strix Go 2.4 (0B05:18D6 dongle, 0B05:18D7 USB wired):
//!
//! * BatteryHub `src/drivers/rog_strix_go.rs` was checked on a 18D6 side by
//!   side with Armoury Crate: vendor collection FF00:0001 on interface 3,
//!   feature report 0xFF, 64 bytes. SET_FEATURE `FF 08 00 FD 04 12 F1 03 52 01`
//!   (zeros to 64) is the read-only status request; GET_FEATURE 0xFF answers
//!   `FF LN .. FE ... [8]=1 connected, [10]=1..4 charging, [11..12] cell mV
//!   little-endian`. LN 1B is fresh, LN 01 is the dongle's stale copy (headset
//!   off/asleep). Level is 25 % steps with separate battery/charging voltage
//!   limits (3670/3760/3930 mV; charging 3970/4060/4110 mV).
//! * Octans `VAR_ROG_AVNERA_HS` / X-Battery `RogAvneraHs` carry the same
//!   request for 18D6/18D7; Octans lists the wired 18D7 as always on charge,
//!   and both list 18D7 as the USB wired endpoint. That estimate is coarse:
//!   scan marks these rows `trust = "estimated"` and the UI shows it as an
//!   estimate, never a measured percentage.
//!
//! All offsets below include the report ID in byte 0.

use super::{Error, Reading};

pub const ID: &str = "asus-rog-audio";

/// ASUSTeK Computer Inc.
pub const VID: u16 = 0x0B05;
/// Vendor collection shared by all rows in this module.
pub const PAGE: u16 = 0xFF00;
pub const USAGE: u16 = 0x0001;
/// Documented interface of the vendor collection on these headsets.
pub const INTERFACE: u8 = 3;

// ---- GearLink (Delta II / Pelta / Cetra SpeedNova) ----
pub const REPORT_ID: u8 = 0xCC;
pub const OPCODE_GET: u8 = 0x12;
pub const KEY_BATTERY: u8 = 0x07;
pub const KEY_CHARGING: u8 = 0x08;
/// Both directions are exactly 64 bytes, report ID included.
pub const REPORT_LEN: usize = 64;
/// Percentage byte of a `CC 12 07` reply.
pub const BATTERY_AT: usize = 6;
/// Charging byte of a `CC 12 08` reply: 0 = not charging, 1 = charging.
pub const CHARGING_AT: usize = 5;
/// Sentinel "level not known yet" in the battery reply.
pub const LEVEL_UNKNOWN: u8 = 0xFE;

// ---- Strix Go 2.4 (Avnera status request) ----
pub const FEATURE_REPORT_ID: u8 = 0xFF;
/// Shortest fresh answer that carries the cell voltage (bytes 11..12).
pub const FEATURE_MIN_LEN: usize = 23;
/// FeatureReportByteLength documented for 18D6/18D7: 64 bytes.
pub const FEATURE_LEN_MIN: u16 = 64;
pub const FEATURE_LEN_MAX: u16 = 65;
/// `FF 08 00 FD 04 12 F1 03 52 01`: the single read-only status request.
pub const AVNERA_REQUEST: [u8; 10] = [0xFF, 0x08, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x03, 0x52, 0x01];
/// Battery voltage tops (mV) for 25 / 50 / 75 %; above the last top is 100 %.
pub const AVNERA_BATTERY_STEPS: [u16; 3] = [3670, 3760, 3930];
pub const AVNERA_CHARGING_STEPS: [u16; 3] = [3970, 4060, 4110];

pub const PID_PELTA_DONGLE: u16 = 0x1B84;
pub const PID_PELTA_WIRED: u16 = 0x1B82;
pub const PID_STRIX_DONGLE: u16 = 0x18D6;
pub const PID_STRIX_WIRED: u16 = 0x18D7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// `CC 12 07` / `CC 12 08` 64-byte output-report query.
    GearLink,
    /// Feature report 0xFF status request, 25 % voltage-step estimate.
    Avnera,
}

/// One exact-PID row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub conn: &'static str,
    /// Exact interface number of the vendor collection, when the sources
    /// prove one. GearLink rows and the Strix Go dongle (18D6) are interface
    /// 3; Octans (`mi=-1`) and X-Battery list the wired 18D7 without an
    /// interface constraint, so that row keeps None rather than guessing 3.
    pub interface: Option<u8>,
    pub variant: Variant,
    /// `documented` for exact GearLink percentages, `estimated` for the
    /// Strix Go voltage steps.
    pub trust: &'static str,
}

/// Exact rows with independent evidence. Pelta's dongle (1B84) and cable
/// (1B82) deliberately share the same display names so `merge_transports`
/// folds them into one logical device without a vendor-PID special case.
pub const ROWS: &[Row] = &[
    Row {
        pid: 0x1AFA,
        name_zh: "ROG 棱镜 2",
        name_en: "ROG Delta II",
        conn: "rf",
        interface: Some(3),
        variant: Variant::GearLink,
        trust: "documented",
    },
    Row {
        pid: 0x1D41,
        name_zh: "ROG 棱镜 2 KJP",
        name_en: "ROG Delta II KJP",
        conn: "rf",
        interface: Some(3),
        variant: Variant::GearLink,
        trust: "documented",
    },
    Row {
        pid: 0x1B84,
        name_zh: "ROG Pelta",
        name_en: "ROG Pelta",
        conn: "rf",
        interface: Some(3),
        variant: Variant::GearLink,
        trust: "documented",
    },
    Row {
        pid: 0x1B82,
        name_zh: "ROG Pelta",
        name_en: "ROG Pelta",
        conn: "usb",
        interface: Some(3),
        variant: Variant::GearLink,
        trust: "documented",
    },
    Row {
        pid: 0x1AD3,
        name_zh: "ROG 降临 2",
        name_en: "ROG Cetra SpeedNova",
        conn: "rf",
        interface: Some(3),
        variant: Variant::GearLink,
        trust: "documented",
    },
    Row {
        pid: 0x18D6,
        name_zh: "ROG Strix Go 2.4",
        name_en: "ROG Strix Go 2.4",
        conn: "rf",
        interface: Some(3),
        variant: Variant::Avnera,
        trust: "estimated",
    },
    Row {
        pid: 0x18D7,
        name_zh: "ROG Strix Go 2.4",
        name_en: "ROG Strix Go 2.4",
        conn: "usb",
        interface: None,
        variant: Variant::Avnera,
        trust: "estimated",
    },
];

pub fn row_for(pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid)
}

/// True when two PIDs are two transports of one headset model (Pelta's dongle
/// and cable, Strix Go's dongle and cable). Used by the wake probe to accept
/// the wired endpoint under the receiver's id; it never merges other models.
pub fn same_model(left: u16, right: u16) -> bool {
    match (row_for(left), row_for(right)) {
        (Some(a), Some(b)) => a.name_en == b.name_en && a.name_zh == b.name_zh,
        _ => false,
    }
}

/// Exact VID:PID + vendor collection + interface + byte-array lengths.
///
/// GearLink rows need 64/64-byte input/output reports. Avnera rows only use
/// the feature channel: 64- or 65-byte feature reports as documented by the
/// two reference readers. `usage` is 0x0001 for every row.
#[allow(clippy::too_many_arguments)]
pub fn collection_matches(
    row: &Row,
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    interface: Option<u8>,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
) -> bool {
    if vid != VID
        || pid != row.pid
        || page != PAGE
        || usage != USAGE
        || row.interface.is_some_and(|want| interface != Some(want))
    {
        return false;
    }
    match row.variant {
        Variant::GearLink => input_len as usize == REPORT_LEN && output_len as usize == REPORT_LEN,
        Variant::Avnera => {
            (FEATURE_LEN_MIN..=FEATURE_LEN_MAX).contains(&feature_len)
        }
    }
}

fn battery_query() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = OPCODE_GET;
    frame[2] = KEY_BATTERY;
    frame
}

fn charging_query() -> [u8; REPORT_LEN] {
    let mut frame = [0u8; REPORT_LEN];
    frame[0] = REPORT_ID;
    frame[1] = OPCODE_GET;
    frame[2] = KEY_CHARGING;
    frame
}

/// The only two GearLink frames this module can build: `CC 12 07` and
/// `CC 12 08`, zero-padded to 64 bytes.
pub fn queries() -> [[u8; REPORT_LEN]; 2] {
    [battery_query(), charging_query()]
}

/// The single Strix Go status request, zero-padded to the collection's proven
/// feature report length (64 or 65 bytes).
pub fn feature_request(feature_len: usize) -> Result<Vec<u8>, Error> {
    if !(FEATURE_LEN_MIN as usize..=FEATURE_LEN_MAX as usize).contains(&feature_len) {
        return Err(Error::unexpected(format!(
            "feature report length {feature_len} is not the documented 64-byte Strix Go report"
        )));
    }
    let mut frame = vec![0u8; feature_len];
    frame[..AVNERA_REQUEST.len()].copy_from_slice(&AVNERA_REQUEST);
    Ok(frame)
}

fn gearlink_check(buf: &[u8]) -> Result<(), Error> {
    if buf.len() < REPORT_LEN {
        return Err(Error::short(buf.len(), REPORT_LEN));
    }
    if buf.len() != REPORT_LEN {
        return Err(Error::unexpected(format!(
            "GearLink reply is {} bytes, the documented report is 64 bytes",
            buf.len()
        )));
    }
    if buf[0] != REPORT_ID {
        return Err(Error::unexpected(format!(
            "report id 0x{:02X}, expected 0x{:02X}",
            buf[0], REPORT_ID
        )));
    }
    if buf[1] == 0xFF && buf[2] == 0xAA {
        return Err(Error::no_reading(
            "ASUS ROG headset FF AA: asleep or off",
        ));
    }
    Ok(())
}

/// Decode one `CC 12 07` battery reply. Charging is carried by a separate
/// query ([parse_charging]); the returned Reading has `charging: None` until
/// the caller supplies it.
///
/// 0x00, 0xFE and an echoed FF AA are "no reading", never 0 %. Values above
/// 100 are out of range. Only the exact echo `CC 12 07 00 00` is accepted;
/// other GearLink reports (events like 12 09 / 12 0E) are rejected.
pub fn parse_battery(buf: &[u8]) -> Result<Reading, Error> {
    gearlink_check(buf)?;
    if buf[1] != OPCODE_GET
        || buf[2] != KEY_BATTERY
        || buf[3] != 0
        || buf[4] != 0
    {
        return Err(Error::unexpected(format!(
            "not a CC 12 07 battery reply (starts {:02X} {:02X} {:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2], buf[3], buf[4]
        )));
    }
    if buf[5] == 0xFF && buf[6] == 0xAA {
        return Err(Error::no_reading(
            "ASUS ROG headset FF AA inside CC 12 07: asleep or off",
        ));
    }
    let raw = buf[BATTERY_AT];
    if raw == LEVEL_UNKNOWN {
        return Err(Error::no_reading(
            "ASUS ROG headset battery byte 0xFE: level not known yet",
        ));
    }
    if raw == 0x00 {
        return Err(Error::no_reading(
            "ASUS ROG headset battery byte is 0x00 (standby / asleep), not 0%",
        ));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(raw as i64));
    }
    Ok(Reading::new(
        raw,
        None,
        format!(
            "ASUS ROG GearLink: {}% at reply byte {} (CC 12 07)",
            raw, BATTERY_AT
        ),
    ))
}

/// Decode one `CC 12 08` charging reply. Exactly `CC 12 08 00 00 00` or
/// `CC 12 08 00 00 01` is accepted; every other charge value is rejected as
/// unknown (the caller keeps `charging: None` instead of guessing).
pub fn parse_charging(buf: &[u8]) -> Result<bool, Error> {
    gearlink_check(buf)?;
    if buf[1] != OPCODE_GET
        || buf[2] != KEY_CHARGING
        || buf[3] != 0
        || buf[4] != 0
    {
        return Err(Error::unexpected(format!(
            "not a CC 12 08 charging reply (starts {:02X} {:02X} {:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2], buf[3], buf[4]
        )));
    }
    if buf[5] == 0xFF && buf[6] == 0xAA {
        return Err(Error::no_reading(
            "ASUS ROG headset FF AA inside CC 12 08: asleep or off",
        ));
    }
    match buf[CHARGING_AT] {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(Error::unexpected(format!(
            "charging byte 0x{other:02X}, expected 0x00 or 0x01"
        ))),
    }
}

/// One decoded Strix Go feature answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvneraStatus {
    pub connected: bool,
    pub charging: bool,
    pub millivolts: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvneraReply {
    /// LN >= 0x12: the dongle relayed a fresh copy from the headset.
    Fresh(AvneraStatus),
    /// LN < 0x12: the dongle's last cached copy; headset off or asleep.
    Stale,
}

/// Decode an `FF .. .. FE ...` Strix Go status answer. Anything that is not
/// that report shape returns None so the caller can ignore foreign frames.
pub fn decode_avnera(report: &[u8]) -> Option<AvneraReply> {
    if report.len() < FEATURE_MIN_LEN
        || report[0] != FEATURE_REPORT_ID
        || report[3] != 0xFE
    {
        return None;
    }
    if report[1] < 0x12 {
        return Some(AvneraReply::Stale);
    }
    Some(AvneraReply::Fresh(AvneraStatus {
        connected: report[8] == 1,
        // BatteryHub's hardware-checked charging rule: state byte 10 is 1..4
        // while charging. Octans / X-Battery additionally read byte 9 == 0x0A.
        charging: (1..=4).contains(&report[10]) || report[9] == 0x0A,
        millivolts: u16::from_le_bytes([report[11], report[12]]),
    }))
}

/// 25 % steps from the cell voltage. Tops are BatteryHub's hardware-checked
/// limits for the Strix Go (different limits on battery and on charge, with
/// no offset subtracted from the charging voltage).
pub fn avnera_level(millivolts: u16, charging: bool) -> Option<u8> {
    if millivolts == 0 {
        return None;
    }
    let tops = if charging {
        &AVNERA_CHARGING_STEPS
    } else {
        &AVNERA_BATTERY_STEPS
    };
    let steps: [u8; 3] = [25, 50, 75];
    for (index, top) in tops.iter().enumerate() {
        if millivolts <= *top {
            return Some(steps[index]);
        }
    }
    Some(100)
}

/// Decode one Strix Go feature answer for `row` into an estimated Reading.
/// Stale copies, "not connected", 0 mV and out-of-range voltages are all
/// no-reading errors; the caller shows the recognised headset with "—".
pub fn parse_avnera(row: &Row, report: &[u8]) -> Result<Reading, Error> {
    let status = match decode_avnera(report) {
        Some(AvneraReply::Fresh(status)) => status,
        Some(AvneraReply::Stale) => {
            return Err(Error::no_reading(format!(
                "{}: dongle returned the stale copy (LN 0x{:02X}); headset asleep or off",
                row.name_en, report[1]
            )))
        }
        None => {
            return Err(Error::unexpected(format!(
                "{}: not an FF .. .. FE status answer",
                row.name_en
            )))
        }
    };
    if !status.connected {
        return Err(Error::no_reading(format!(
            "{}: status says the headset is not connected",
            row.name_en
        )));
    }
    if !(2500..=4500).contains(&status.millivolts) {
        return Err(Error::no_reading(format!(
            "{}: cell voltage {} mV is outside the 2500..4500 mV range",
            row.name_en, status.millivolts
        )));
    }
    // Octans / X-Battery both mark the wired 18D7 endpoint as charging.
    let charging = status.charging || row.pid == PID_STRIX_WIRED;
    let level = avnera_level(status.millivolts, charging).ok_or_else(|| {
        Error::no_reading(format!("{}: no usable cell voltage", row.name_en))
    })?;
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "{}: ~{}% estimate (25% steps) from {} mV{}",
            row.name_en,
            level,
            status.millivolts,
            if charging { " while charging" } else { "" }
        ),
    ))
}

/// Dispatch to the row's protocol. GearLink returns charging None until the
/// caller adds the separately queried charge flag.
pub fn parse(row: &Row, buf: &[u8]) -> Result<Reading, Error> {
    match row.variant {
        Variant::GearLink => parse_battery(buf),
        Variant::Avnera => parse_avnera(row, buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(prefix: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; REPORT_LEN];
        out[..prefix.len()].copy_from_slice(prefix);
        out
    }

    fn delta() -> &'static Row {
        row_for(0x1AFA).expect("Delta II row")
    }

    #[test]
    fn rows_are_unique_exact_pids_over_the_shared_vendor_collection() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for row in ROWS {
            assert!(seen.insert(row.pid), "duplicate PID {:04X}", row.pid);
            let gearlink = row.variant == Variant::GearLink;
            let (in_len, out_len, feat_len) = if gearlink { (64, 64, 0) } else { (0, 0, 64) };
            assert!(collection_matches(row, VID, row.pid, PAGE, USAGE, Some(INTERFACE), in_len, out_len, feat_len), "{:04X}", row.pid);
            assert!(row.trust == "documented" || row.trust == "estimated");
            // Other ASUS families stay with their own readers.
            assert!(!matches!(row.pid, 0x1ACE | 0x1B63 | 0x1C24 | 0x1C25 | 0x1A70 | 0x1A72 | 0x196B));
        }
        assert_eq!(ROWS.len(), 7);
        // The two transports of one model share their display names; the
        // wired and dongle PIDs remain distinct exact rows.
        for (a, b) in [(0x1B84u16, 0x1B82u16), (0x18D6, 0x18D7)] {
            let left = row_for(a).unwrap();
            let right = row_for(b).unwrap();
            assert_ne!(left.pid, right.pid);
            assert_eq!((left.name_zh, left.name_en), (right.name_zh, right.name_en));
            assert!(matches!((left.conn, right.conn), ("rf", "usb")));
            assert!(same_model(a, b));
        }
        assert!(!same_model(0x1AFA, 0x1AD3));
        assert!(!same_model(0x196B, 0x1AFA));
        assert_eq!(row_for(0x1E6B), None, "Delta II PBZ stays unclaimed");
        assert_eq!(row_for(0x1CAC), None, "Cetra Open Wireless has another command / 3 levels");
    }

    #[test]
    fn collection_guard_needs_exact_vid_pid_page_usage_interface_and_lengths() {
        let row = delta();
        assert!(collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(3), 64, 64, 0));
        // Wrong interface (Pelta / Delta II live on interface 3).
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(2), 64, 64, 0));
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 1, None, 64, 64, 0));
        // Wrong usage / page / VID / PID.
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 0, Some(3), 64, 64, 0));
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF01, 1, Some(3), 64, 64, 0));
        assert!(!collection_matches(row, 0x1B1C, 0x1AFA, 0xFF00, 1, Some(3), 64, 64, 0));
        assert!(!collection_matches(row, VID, 0x1B84, 0xFF00, 1, Some(3), 64, 64, 0));
        // The length guard is exact for GearLink: 65/65 is a different contract.
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(3), 65, 65, 0));
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(3), 64, 65, 0));
        assert!(!collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(3), 8, 8, 0));
        // A GearLink collection ignores the feature length (its contract is input/output 64/64).
        assert!(collection_matches(row, VID, 0x1AFA, 0xFF00, 1, Some(3), 64, 64, 0));
        // Wired Pelta uses the same 64/64 GearLink contract.
        let pelta_usb = row_for(0x1B82).unwrap();
        assert!(collection_matches(pelta_usb, VID, 0x1B82, 0xFF00, 1, Some(3), 64, 64, 0));
        assert!(!collection_matches(pelta_usb, VID, 0x1B84, 0xFF00, 1, Some(3), 64, 64, 0));
        // Strix Go is a feature-report row: 64 or 65 bytes of FeatureReportByteLength.
        let strix = row_for(0x18D6).unwrap();
        assert!(collection_matches(strix, VID, 0x18D6, 0xFF00, 1, Some(3), 0, 0, 64));
        assert!(collection_matches(strix, VID, 0x18D6, 0xFF00, 1, Some(3), 64, 64, 65));
        assert!(!collection_matches(strix, VID, 0x18D6, 0xFF00, 1, Some(3), 0, 0, 63));
        assert!(!collection_matches(strix, VID, 0x18D6, 0xFF00, 1, Some(3), 0, 0, 66));
        assert!(!collection_matches(strix, VID, 0x18D6, 0xFF00, 1, Some(2), 0, 0, 64));
        assert!(!collection_matches(strix, VID, 0x18D6, 0xFF00, 1, None, 0, 0, 64));
        assert!(!collection_matches(strix, VID, 0x18D7, 0xFF00, 1, Some(3), 0, 0, 64));
        // 18D7 has no documented interface constraint (Octans mi=-1), so the
        // feature-length + exact-PID + vendor-page guards decide for it.
        let wired = row_for(0x18D7).unwrap();
        for iface in [Some(0u8), Some(3), None] {
            assert!(collection_matches(wired, VID, 0x18D7, 0xFF00, 1, iface, 0, 0, 64));
        }
        assert!(!collection_matches(wired, VID, 0x18D7, 0xFF00, 1, None, 0, 0, 23));
    }

    #[test]
    fn only_the_two_get_frames_are_built_and_they_are_zero_padded_to_64_bytes() {
        let frames = queries();
        assert_eq!(frames[0].len(), 64);
        assert_eq!(frames[1].len(), 64);
        assert_eq!(&frames[0][..5], &[0xCC, 0x12, 0x07, 0x00, 0x00]);
        assert_eq!(&frames[1][..5], &[0xCC, 0x12, 0x08, 0x00, 0x00]);
        assert!(frames[0][5..].iter().all(|b| *b == 0));
        assert!(frames[1][5..].iter().all(|b| *b == 0));
    }

    #[test]
    fn battery_reply_takes_percent_at_reply_byte_6() {
        // BatteryHub's test shape: timer 10, 64 %, alert 15 %, state 1.
        let report = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 10, 64, 15, 1]);
        let reading = parse_battery(&report).expect("valid CC 12 07 reply");
        assert_eq!(reading.battery, 64);
        assert_eq!(reading.charging, None, "charging comes from the separate CC 12 08 query");
        assert_eq!(reading.on_power, false);
        assert!(reading.note.contains("GearLink"));
        assert!(reading.note.is_ascii());
    }

    #[test]
    fn battery_unknown_sentinels_zero_out_of_range_and_ff_aa_are_no_reading() {
        // 0xFE = not known yet; 0x00, 0xFF and 0x65 are never a percentage.
        for raw in [0x00u8, 0xFE, 0xFF, 101, 0x80] {
            let report = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 10, raw, 15]);
            let got = parse_battery(&report);
            match raw {
                0x00 | 0xFE => assert!(matches!(got, Err(Error::NoReading(_))), "raw 0x{raw:02X}"),
                101 | 0xFF | 0x80 => assert!(matches!(got, Err(Error::OutOfRange(_))), "raw 0x{raw:02X}"),
                _ => unreachable!(),
            }
        }
        // FF AA as its own CC-prefixed frame and inside a CC 12 07 echo.
        let mut asleep = frame(&[0xCC, 0xFF, 0xAA]);
        assert!(matches!(parse_battery(&asleep), Err(Error::NoReading(_))));
        asleep = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 0xFF, 0xAA]);
        assert!(matches!(parse_battery(&asleep), Err(Error::NoReading(_))));
        // 100 is valid and stays 100.
        let full = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 0, 100, 15]);
        assert_eq!(parse_battery(&full).unwrap().battery, 100);
    }

    #[test]
    fn battery_requires_the_exact_64_byte_cc_echo_and_skips_events() {
        let good = frame(&[0xCC, 0x12, 0x07, 0x00, 0x00, 10, 64, 15]);
        for len in [0usize, 1, 6, 63] {
            assert!(matches!(parse_battery(&good[..len]), Err(Error::ShortReport { .. })), "len {len}");
        }
        let mut long = good.clone();
        long.push(0);
        assert!(matches!(parse_battery(&long), Err(Error::Unexpected { .. })));
        // Another GearLink report (level-change push 12 09, wake/sleep 12 0E).
        for event in [
            vec![0xCC, 0x12, 0x09, 0x00, 0x00, 10, 64],
            vec![0xCC, 0x12, 0x0E, 0x00, 0x00, 0x00],
        ] {
            let report = frame(&event);
            assert!(matches!(parse_battery(&report), Err(Error::Unexpected { .. })));
        }
        // Missing report id, wrong report id, non-zero bytes 3/4.
        let mut bad = good.clone();
        bad[0] = 0xCB;
        assert!(matches!(parse_battery(&bad), Err(Error::Unexpected { .. })));
        let mut bad = good.clone();
        bad[3] = 1;
        assert!(matches!(parse_battery(&bad), Err(Error::Unexpected { .. })));
        // Charging frame is not a battery answer and vice versa.
        assert!(matches!(parse_battery(&frame(&[0xCC, 0x12, 0x08, 0, 0, 0])), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_charging(&good), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn charging_reply_is_true_only_for_byte_5_equal_to_1() {
        assert_eq!(parse_charging(&frame(&[0xCC, 0x12, 0x08, 0, 0, 0])).unwrap(), false);
        assert_eq!(parse_charging(&frame(&[0xCC, 0x12, 0x08, 0, 0, 1])).unwrap(), true);
        for bad in [2u8, 0xFF, 0xFE] {
            let report = frame(&[0xCC, 0x12, 0x08, 0, 0, bad]);
            assert!(matches!(parse_charging(&report), Err(Error::Unexpected { .. })), "value {bad}");
        }
        assert!(matches!(parse_charging(&frame(&[0xCC, 0xFF, 0xAA])), Err(Error::NoReading(_))));
        assert!(matches!(parse_charging(&frame(&[0xCC, 0x12, 0x08, 0, 0, 0xFF, 0xAA])), Err(Error::NoReading(_))));
        assert!(matches!(parse_charging(&[0xCC, 0x12, 0x08]), Err(Error::ShortReport { .. })));
        let mut long = frame(&[0xCC, 0x12, 0x08, 0, 0, 1]);
        long.push(0);
        assert!(matches!(parse_charging(&long), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn strix_go_real_battery_and_charging_answers_give_25_percent_steps() {
        let strix = row_for(0x18D6).unwrap();
        // From BatteryHub's hardware-checked rog_strix_go.rs: 3744 mV on battery.
        let on_battery = frame(&[
            0xFF, 0x1B, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x14, 0x01, 0x03, 0x05, 0xA0, 0x0E, 0x40,
            0x12, 0x01, 0x00, 0x17, 0x25, 0x05, 0x20, 0xB4, 0x00,
        ]);
        let reading = parse(&strix, &on_battery).expect("fresh battery answer");
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(false));
        assert!(reading.note.contains("estimate"));
        assert!(reading.note.contains("25% steps"));
        // Same headset on its cable: state 01, 3870 mV -> 25 % (hardware-checked).
        let charging = frame(&[
            0xFF, 0x1B, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x14, 0x01, 0x0A, 0x01, 0x1E, 0x0F, 0x40,
            0x12, 0x01, 0x01, 0x17, 0x25, 0x05, 0x20, 0xB4, 0x00,
        ]);
        let reading = parse(&strix, &charging).expect("fresh charging answer");
        assert_eq!(reading.battery, 25);
        assert_eq!(reading.charging, Some(true));
        // Wired 18D7 has no dongle copy: it uses the same feature channel and
        // Octans/X-Battery mark the cable endpoint as charging.
        let wired = row_for(0x18D7).unwrap();
        let mut on_wire = on_battery.clone();
        on_wire[10] = 0x05;
        let reading = parse(wired, &on_wire).expect("wired status");
        assert_eq!(reading.charging, Some(true));
        assert_eq!(reading.battery, 25, "charging voltage limits apply");
    }

    #[test]
    fn strix_go_stale_offline_foreign_and_out_of_range_answers_are_no_reading() {
        let strix = row_for(0x18D6).unwrap();
        // Dongle's last copy while the headset is switched off (LN 01).
        let stale = frame(&[
            0xFF, 0x01, 0x00, 0xFE, 0x12, 0x04, 0x1F, 0x14, 0x01, 0x03, 0x05, 0x7F, 0x0E, 0x40,
            0x12, 0x01, 0x01, 0x17, 0x25, 0x05, 0x20, 0xB4, 0x00,
        ]);
        assert_eq!(decode_avnera(&stale), Some(AvneraReply::Stale));
        assert!(matches!(parse(strix, &stale), Err(Error::NoReading(_))));
        // Foreign feature ids / report shapes are ignored, not guessed.
        assert_eq!(decode_avnera(&frame(&[0xFE, 0x1B, 0x05, 0xFE])), None);
        assert_eq!(decode_avnera(&frame(&[0xFF, 0x1B, 0x05, 0xFD])), None);
        assert_eq!(decode_avnera(&[0xFF, 0x1B]), None);
        assert!(matches!(parse(strix, &frame(&[0xFF, 0x1B, 0x05, 0xFD])), Err(Error::Unexpected { .. })));
        // Fresh status but headset not connected.
        let not_connected = frame(&[0xFF, 0x1B, 0x05, 0xFE, 0, 0, 0, 0, 0x00, 0, 0x05, 0xA0, 0x0E]);
        assert!(matches!(parse(strix, &not_connected), Err(Error::NoReading(_))));
        // 0 mV and implausible voltages never become a percentage.
        for mv in [0u16, 100, 2499, 4501, 0xFFFF] {
            let mut report = frame(&[0xFF, 0x1B, 0x05, 0xFE, 0, 0, 0, 0, 0x01, 0x03, 0x05]);
            report[11..13].copy_from_slice(&mv.to_le_bytes());
            assert!(matches!(parse(strix, &report), Err(Error::NoReading(_))), "mV {mv}");
        }
    }

    #[test]
    fn strix_go_voltage_tops_follow_batteryhub_battery_and_charging_limits() {
        for (mv, expected) in [(3500, 25), (3670, 25), (3671, 50), (3760, 50), (3761, 75), (3930, 75), (3931, 100)] {
            assert_eq!(avnera_level(mv, false), Some(expected), "{mv} mV on battery");
        }
        for (mv, expected) in [(3900, 25), (3970, 25), (3971, 50), (4060, 50), (4061, 75), (4110, 75), (4111, 100)] {
            assert_eq!(avnera_level(mv, true), Some(expected), "{mv} mV charging");
        }
        assert_eq!(avnera_level(0, false), None);
    }

    #[test]
    fn the_single_strix_request_is_zero_padded_to_the_feature_report_length() {
        for len in [64usize, 65] {
            let frame = feature_request(len).expect("documented feature length");
            assert_eq!(frame.len(), len);
            assert_eq!(&frame[..10], &[0xFF, 0x08, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x03, 0x52, 0x01]);
            assert!(frame[10..].iter().all(|b| *b == 0));
        }
        for bad in [0usize, 10, 23, 63, 66, 128] {
            assert!(feature_request(bad).is_err(), "feature len {bad}");
        }
    }
}
