//! Corsair Headset V2 (Octans `VAR_CORSAIR_HEADSET_V2`) battery/charge protocol.
//!
//! Fact sources: Octans prototable rows / `octans_proto_build_corsair_bragi`,
//! myfinder `corsair.py` and `upstream-protocols.md` (Void v2 / Virtuoso Max /
//! HS80 Max + Virtuoso SE/XT, including #204 and #2315), and BatteryHub
//! `corsair_bragi.rs` (reply shapes).
//!
//! Two wire framings are documented on the FF42:0001 vendor collection:
//! * framed 65-byte `00 02 <route> 02 <prop> ...` (Void v2 / Virtuoso Max /
//!   HS80 Max, with a 64-byte bare fallback when Windows rejects report id 0);
//! * bare 64-byte `02 <route> 02 <prop> ...` (Virtuoso SE/XT receivers and
//!   wired cables; Windows rejects prefixed forms on these).
//! Route 0x09 reads the paired headset behind a receiver, 0x08 the wired device
//! itself. Virtuoso SE/XT first query 0x0F (battery, tenths of a percent) and
//! then 0x10 (charge state: 1 charging, 2 on battery); the other three rows
//! do not have a proven charge property and stay `charging: None`.
//!
//! Everything sent is a GET (0x02). No firmware/heartbeat session, no
//! software-mode switch, no LED/LED-init command and no property SET.

use super::{Error, Reading};
use super::corsair_bragi::parse_raw;

pub const ID: &str = "corsair-headset-v2";
pub const VID: u16 = 0x1B1C;
pub const PAGE: u16 = 0xFF42;
pub const USAGE: u16 = 0x0001;
pub const MIN_OUTPUT_LEN: u16 = 64;
pub const FRAMED_LEN: usize = 65;
pub const BARE_LEN: usize = 64;

pub const PROP_BATTERY: u8 = 0x0F;
pub const PROP_CHARGE: u8 = 0x10;
const CMD_GET: u8 = 0x02;
const PREFIX: u8 = 0x02;
const ROUTE_WIRED: u8 = 0x08;
const ROUTE_PAIRED: u8 = 0x09;

const ROUTE_PAIRED_ONLY: &[u8] = &[ROUTE_PAIRED];
const ROUTE_PAIRED_THEN_WIRED: &[u8] = &[ROUTE_PAIRED, ROUTE_WIRED];
const ROUTE_WIRED_THEN_PAIRED: &[u8] = &[ROUTE_WIRED, ROUTE_PAIRED];

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub conn: &'static str,
    /// Routes to try in order, as documented by HeadsetControl/myfinder/Octans.
    pub routes: &'static [u8],
    /// True for Virtuoso SE/XT: only the bare 64-byte frame is accepted.
    pub bare_only: bool,
    /// True only when property 0x10 has been measured for this family.
    pub charge_known: bool,
    /// Model token allowed in the product string in addition to "corsair".
    name_token: &'static str,
}

/// Exact VID:PID rows from Octans VAR_CORSAIR_HEADSET_V2 (the non-wildcard
/// ones whose FF42:0001 vendor collection and framing are evidenced).
pub const ROWS: &[Row] = &[
    Row { pid: 0x2A08, name: "Corsair Void v2 Wireless", conn: "rf", routes: ROUTE_PAIRED_ONLY, bare_only: false, charge_known: false, name_token: "void" },
    Row { pid: 0x2A02, name: "Corsair Virtuoso Max Wireless", conn: "rf", routes: ROUTE_PAIRED_ONLY, bare_only: false, charge_known: false, name_token: "virtuoso" },
    Row { pid: 0x0A97, name: "Corsair HS80 Max Wireless", conn: "rf", routes: ROUTE_PAIRED_ONLY, bare_only: false, charge_known: false, name_token: "hs80" },
    Row { pid: 0x0A40, name: "Corsair Virtuoso RGB Wireless SE", conn: "rf", routes: ROUTE_PAIRED_ONLY, bare_only: true, charge_known: true, name_token: "virtuoso" },
    Row { pid: 0x0A3E, name: "Corsair Virtuoso RGB Wireless SE", conn: "rf", routes: ROUTE_PAIRED_THEN_WIRED, bare_only: true, charge_known: true, name_token: "virtuoso" },
    Row { pid: 0x0A3D, name: "Corsair Virtuoso RGB Wireless SE", conn: "usb", routes: ROUTE_WIRED_THEN_PAIRED, bare_only: true, charge_known: true, name_token: "virtuoso" },
    Row { pid: 0x0A64, name: "Corsair Virtuoso RGB Wireless XT", conn: "rf", routes: ROUTE_PAIRED_THEN_WIRED, bare_only: true, charge_known: true, name_token: "virtuoso" },
    Row { pid: 0x0A62, name: "Corsair Virtuoso RGB Wireless XT", conn: "usb", routes: ROUTE_WIRED_THEN_PAIRED, bare_only: true, charge_known: true, name_token: "virtuoso" },
];

fn product_matches(row: &Row, product: &str) -> bool {
    let trimmed = product.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("corsair") || lower.contains(row.name_token)
}

/// Exact VID:PID + FF42:0001 + product guard, shared by scan and wake probe.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID
        && row.pid == pid
        && page == PAGE
        && usage == USAGE
        && product_matches(row, product)
}

/// 65-byte report-id-0 framing: `00 02 <route> 02 <prop>` zero padded.
pub fn framed_request(route: u8, prop: u8) -> [u8; FRAMED_LEN] {
    let mut frame = [0u8; FRAMED_LEN];
    frame[1] = PREFIX;
    frame[2] = route;
    frame[3] = CMD_GET;
    frame[4] = prop;
    frame
}

/// 64-byte bare framing: `02 <route> 02 <prop>` zero padded.
pub fn bare_request(route: u8, prop: u8) -> [u8; BARE_LEN] {
    let mut frame = [0u8; BARE_LEN];
    frame[0] = PREFIX;
    frame[1] = route;
    frame[2] = CMD_GET;
    frame[3] = prop;
    frame
}

/// Convert a raw tenths-of-a-percent value to a percentage. 0 is the notice /
/// no-reading value; values above 1000 are refused rather than clipped.
pub fn battery_percent(raw: u16) -> Result<u8, Error> {
    if raw == 0 {
        return Err(Error::no_reading("Corsair Headset V2 reply carries no level (0)"));
    }
    if raw > 1000 {
        return Err(Error::OutOfRange(raw as i64));
    }
    Ok(((raw + 5) / 10) as u8)
}

/// Property 0x10: 1 charging, 2 on battery, anything else not taken as a state.
pub fn charge_state(raw: u16) -> Option<bool> {
    match raw {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Parse a battery reply frame (same shapes as Bragi). Charging stays unknown
/// here because a separate 0x10 GET is required for Virtuoso SE/XT only.
pub fn parse_battery(buf: &[u8]) -> Result<Reading, Error> {
    let raw = parse_raw(buf)?;
    let level = battery_percent(raw)?;
    Ok(Reading::without_charge(
        level,
        format!(
            "Corsair Headset V2 GET 0x0F: raw {} (tenths of a percent) -> {}%",
            raw, level
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(raw: u16) -> Vec<u8> {
        let [lo, hi] = raw.to_le_bytes();
        let mut buf = vec![0u8; 64];
        buf[..6].copy_from_slice(&[0x01, 0x01, 0x02, 0x00, lo, hi]);
        buf
    }

    #[test]
    fn rows_cover_the_eight_evidenced_headset_endpoints() {
        assert_eq!(ROWS.len(), 8);
        assert_eq!(ROWS.iter().filter(|r| r.pid == 0x2A08 || r.pid == 0x2A02 || r.pid == 0x0A97).count(), 3);
        assert_eq!(ROWS.iter().filter(|r| r.pid == 0x0A40 || r.pid == 0x0A3E || r.pid == 0x0A3D).count(), 3);
        assert_eq!(ROWS.iter().filter(|r| r.pid == 0x0A64 || r.pid == 0x0A62).count(), 2);
        let se = &ROWS[4];
        assert_eq!(se.name, "Corsair Virtuoso RGB Wireless SE");
        assert_eq!(se.routes, &[0x09, 0x08]);
        assert!(se.bare_only);
        assert!(se.charge_known);
        let wired = &ROWS[5];
        assert_eq!(wired.conn, "usb");
        assert_eq!(wired.routes, &[0x08, 0x09]);
        let hs80 = &ROWS[2];
        assert_eq!(hs80.name, "Corsair HS80 Max Wireless");
        assert!(!hs80.bare_only);
        assert!(!hs80.charge_known);
    }

    #[test]
    fn matching_requires_exact_pid_collection_and_product_guard() {
        let hs80 = &ROWS[2];
        assert!(row_matches(hs80, VID, 0x0A97, PAGE, USAGE, "CORSAIR HS80 MAX Wireless"));
        assert!(row_matches(hs80, VID, 0x0A97, PAGE, USAGE, "HS80 MAX"));
        assert!(row_matches(hs80, VID, 0x0A97, PAGE, USAGE, ""));
        assert!(!row_matches(hs80, VID, 0x0A97, PAGE, 0x0002, "CORSAIR HS80 MAX Wireless"));
        assert!(!row_matches(hs80, VID, 0x0A97, 0x0000, USAGE, "CORSAIR HS80 MAX Wireless"));
        assert!(!row_matches(hs80, VID, 0x2A08, PAGE, USAGE, "CORSAIR Void v2 Wireless"));
        assert!(!row_matches(hs80, VID, 0x0A97, PAGE, USAGE, "Some Other Headset"));
        assert!(!row_matches(hs80, VID, 0xFFFF, PAGE, USAGE, "CORSAIR Wireless Headset"));
    }

    #[test]
    fn framed_and_bare_requests_match_myfinder_and_octans() {
        let framed = framed_request(0x09, PROP_BATTERY);
        assert_eq!(framed.len(), 65);
        assert_eq!(&framed[..5], &[0x00, 0x02, 0x09, 0x02, 0x0F]);
        assert!(framed[5..].iter().all(|b| *b == 0));
        let charge = framed_request(0x08, PROP_CHARGE);
        assert_eq!(&charge[..5], &[0x00, 0x02, 0x08, 0x02, 0x10]);
        let bare = bare_request(0x09, PROP_BATTERY);
        assert_eq!(bare.len(), 64);
        assert_eq!(&bare[..4], &[0x02, 0x09, 0x02, 0x0F]);
        assert!(bare[4..].iter().all(|b| *b == 0));
        // The bare form is exactly the framed form with report-id byte 0 dropped.
        assert_eq!(&framed[1..], &bare[..]);
    }

    #[test]
    fn battery_and_charge_parsers_honour_the_documented_ranges() {
        // #204 frame: 01 01 02 00 ca 03 = 970 -> 97%.
        let r = parse_battery(&reply(970)).unwrap();
        assert_eq!(r.battery, 97);
        assert_eq!(r.charging, None);
        assert_eq!(parse_battery(&reply(1000)).unwrap().battery, 100);
        assert_eq!(parse_battery(&reply(855)).unwrap().battery, 86);
        assert_eq!(parse_battery(&reply(765)).unwrap().battery, 77);
        // Decoy: value 0 from receiver notices is not a 0% reading.
        assert!(parse_battery(&reply(0)).is_err());
        assert!(parse_battery(&reply(1001)).is_err());
        assert!(parse_battery(&[0x01, 0x01, 0x02, 0x00, 0xca]).is_err());
        assert_eq!(charge_state(1), Some(true));
        assert_eq!(charge_state(2), Some(false));
        assert_eq!(charge_state(0), None);
        assert_eq!(charge_state(3), None);
        assert_eq!(charge_state(2623), None);
    }
}
