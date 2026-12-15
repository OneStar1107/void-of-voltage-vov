//! Corsair Bragi / Slipstream 65-byte GET protocol (VID 1B1C, FF42:0001).
//!
//! Fact sources:
//! * Octans prototable `VAR_CORSAIR_BRAGI` rows (K65 PLUS Wireless 1B1C:2B07,
//!   Dark Core RGB Pro SE 1B1C:1B7F, M75 Wireless 1B1C:1BDC) and
//!   `octans_proto_build_corsair_bragi` / `octans_proto_parse_corsair_bragi`.
//! * myfinder `engine/providers/corsair.py` (#56 Dark Core capture, #2332 K65
//!   PLUS live descriptor and OpenLinkHub protocol facts).
//! * X-Battery `src/backends/corsair_mouse.rs` framed/prefixed GET builders
//!   and the two reply shapes.
//!
//! Request: 65-byte output report, report id 0x00, padded with zeros. The
//! primary form is `00 09 02 0F ...` (route 0x09 = paired device, GET 0x02,
//! battery property 0x0F); the family also documents the prefixed variant
//! `00 02 09 02 0F ...`. Both are read-only GETs. Property 0x10 (charge)
//! was measured on the Virtuoso SE/XT headset family only; Octans and
//! myfinder do not query it for these mouse/keyboard rows, so charging stays
//! unknown instead of guessing from a generic charge enum.
//!
//! Reply: 64-byte input report (an optional leading report id or 0x00 prefix
//! is tolerated). Two documented shapes carry the battery value in tenths of
//! a percent: `01 02 00 <lo> <hi>` (Dark Core / K65 PLUS) and
//! `01 <src> 02 00 <lo> <hi>` (routed receiver answers). The answer does not
//! echo the property, so only these exact shapes with status 0 are accepted;
//! 0 or > 1000 is not a battery reading.

use super::{Error, Reading};

pub const ID: &str = "corsair-bragi";
pub const VID: u16 = 0x1B1C;
pub const PAGE: u16 = 0xFF42;
pub const USAGE: u16 = 0x0001;
pub const OUTPUT_LEN: u16 = 65;
pub const REQUEST_LEN: usize = OUTPUT_LEN as usize;

const ROUTE_DEVICE: u8 = 0x09;
const CMD_GET: u8 = 0x02;
const PREFIX: u8 = 0x02;
const PROP_BATTERY: u8 = 0x0F;
const LEVEL_MAX: u16 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStyle {
    /// `00 09 02 0F ...` — framed route followed directly by GET + property.
    Routed,
    /// `00 02 09 02 0F ...` — extra leading 0x02 before the route.
    Prefixed,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub pid: u16,
    pub kind: &'static str,
    pub name: &'static str,
}

/// Only the exact PIDs and collection from the Octans VAR_CORSAIR_BRAGI rows.
/// The 0xFFFF generic Slipstream wildcard is intentionally not claimed.
pub const ROWS: &[Row] = &[
    Row { pid: 0x2B07, kind: "keyboard", name: "Corsair K65 PLUS Wireless" },
    Row { pid: 0x1B7F, kind: "mouse", name: "Corsair Dark Core RGB Pro SE" },
    Row { pid: 0x1BDC, kind: "mouse", name: "Corsair M75 Wireless" },
];

/// Product strings seen in the evidence: "K65 PLUS Wireless Receiver" (#2332)
/// and the CORSAIR / Slipstream receiver names. An empty product string is
/// allowed because the exact VID:PID + collection already identify the row;
/// a conflicting non-empty name is rejected as a guard against mislabelled
/// clones or a generic receiver claiming the wrong model.
fn product_matches(row: &Row, product: &str) -> bool {
    let trimmed = product.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("corsair") {
        return true;
    }
    match row.pid {
        0x2B07 => lower.contains("k65"),
        0x1B7F => lower.contains("dark core") || lower.contains("slipstream"),
        0x1BDC => lower.contains("m75") || lower.contains("slipstream"),
        _ => false,
    }
}

/// Exact VID:PID + FF42:0001 + product-name guard. Shared by the scanner and
/// the wake probe so both use the same admission rule.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID
        && row.pid == pid
        && page == PAGE
        && usage == USAGE
        && product_matches(row, product)
}

/// 65-byte zero-padded GET of battery property 0x0F from the paired device.
pub fn request(style: FrameStyle) -> [u8; REQUEST_LEN] {
    let mut frame = [0u8; REQUEST_LEN];
    match style {
        FrameStyle::Routed => {
            frame[1] = ROUTE_DEVICE;
            frame[2] = CMD_GET;
            frame[3] = PROP_BATTERY;
        }
        FrameStyle::Prefixed => {
            frame[1] = PREFIX;
            frame[2] = ROUTE_DEVICE;
            frame[3] = CMD_GET;
            frame[4] = PROP_BATTERY;
        }
    }
    frame
}

/// Raw 16-bit value from a successful Bragi GET reply, in tenths of a percent.
/// Accepts an optional leading report-id 0x00 before the frame. Rejects the
/// request echo, non-GET frames, nonzero status and unknown shapes.
pub fn parse_raw(buf: &[u8]) -> Result<u16, Error> {
    let d = if buf.len() >= 6 && buf[0] == 0x00 && buf[1] == 0x01 {
        &buf[1..]
    } else {
        buf
    };
    if d.len() < 5 {
        return Err(Error::short(d.len(), 5));
    }
    if d[0] != 0x01 {
        return Err(Error::unexpected(format!(
            "not a Corsair Bragi GET reply (first byte 0x{:02X})",
            d[0]
        )));
    }
    // Shape A (Dark Core RGB Pro SE / K65 PLUS): 01 02 00 <lo> <hi>.
    if d[1] == CMD_GET {
        if d[2] != 0x00 {
            return Err(Error::unexpected(format!(
                "Corsair Bragi GET failed with status 0x{:02X}",
                d[2]
            )));
        }
        return Ok(u16::from_le_bytes([d[3], d[4]]));
    }
    // Shape B (routed answers): 01 <src> 02 00 <lo> <hi>.
    if d.len() >= 6 && d[2] == CMD_GET {
        if d[3] != 0x00 {
            return Err(Error::unexpected(format!(
                "Corsair Bragi GET failed with status 0x{:02X}",
                d[3]
            )));
        }
        return Ok(u16::from_le_bytes([d[4], d[5]]));
    }
    Err(Error::unexpected(format!(
        "not a Corsair Bragi battery answer (signature {:02X} {:02X})",
        d[0], d[1]
    )))
}

/// Battery percentage from a valid reply. The raw value is tenths of a percent;
/// 0 is the dongle's notice/no-reading value and values above 1000 are refused.
/// Charging is deliberately `None`: property 0x10 is not proven for these rows.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    let raw = parse_raw(buf)?;
    if raw == 0 {
        return Err(Error::no_reading("Corsair Bragi reply carries no level (0)"));
    }
    if raw > LEVEL_MAX {
        return Err(Error::OutOfRange(raw as i64));
    }
    let level = ((raw + 5) / 10) as u8;
    Ok(Reading::without_charge(
        level,
        format!(
            "Corsair Bragi GET 0x0F: raw {} (tenths of a percent) -> {}% (charge unknown)",
            raw, level
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply_shape_a(raw: u16) -> Vec<u8> {
        let [lo, hi] = raw.to_le_bytes();
        let mut buf = vec![0u8; 64];
        buf[..5].copy_from_slice(&[0x01, 0x02, 0x00, lo, hi]);
        buf
    }

    fn reply_shape_b(src: u8, raw: u16) -> Vec<u8> {
        let [lo, hi] = raw.to_le_bytes();
        let mut buf = vec![0u8; 64];
        buf[..6].copy_from_slice(&[0x01, src, 0x02, 0x00, lo, hi]);
        buf
    }

    #[test]
    fn the_rows_are_the_three_exact_pids_from_octans() {
        assert_eq!(ROWS.len(), 3);
        assert_eq!(ROWS[0].pid, 0x2B07);
        assert_eq!(ROWS[0].name, "Corsair K65 PLUS Wireless");
        assert_eq!(ROWS[0].kind, "keyboard");
        assert_eq!(ROWS[1].pid, 0x1B7F);
        assert_eq!(ROWS[1].name, "Corsair Dark Core RGB Pro SE");
        assert_eq!(ROWS[1].kind, "mouse");
        assert_eq!(ROWS[2].pid, 0x1BDC);
        assert_eq!(ROWS[2].name, "Corsair M75 Wireless");
        assert_eq!(ROWS[2].kind, "mouse");
    }

    #[test]
    fn matching_requires_exact_pid_collection_and_a_compatible_product_name() {
        let k65 = &ROWS[0];
        assert!(row_matches(k65, VID, 0x2B07, PAGE, USAGE, "K65 PLUS Wireless Receiver"));
        assert!(row_matches(k65, VID, 0x2B07, PAGE, USAGE, "CORSAIR K65 PLUS Wireless"));
        assert!(!row_matches(k65, VID, 0x2B07, 0xFF42, 0x0002, "K65 PLUS Wireless Receiver"));
        assert!(!row_matches(k65, VID, 0x2B07, 0x0001, 0x0002, "K65 PLUS Wireless Receiver"));
        assert!(!row_matches(k65, VID, 0xFFFF, PAGE, USAGE, "Corsair wireless device"));
        assert!(!row_matches(k65, VID, 0x1B7F, PAGE, USAGE, "CORSAIR DARK CORE RGB PRO SE Gaming Dongle"));
        assert!(row_matches(k65, VID, 0x2B07, PAGE, USAGE, ""));
        assert!(row_matches(&ROWS[1], VID, 0x1B7F, PAGE, USAGE, "CORSAIR DARK CORE RGB PRO SE Gaming Dongle"));
        assert!(row_matches(&ROWS[2], VID, 0x1BDC, PAGE, USAGE, "CORSAIR SLIPSTREAM WIRELESS USB Receiver"));
        assert!(!row_matches(&ROWS[2], VID, 0x1BDC, PAGE, USAGE, "Some Other Mouse"));
    }

    #[test]
    fn the_request_is_a_zero_padded_65_byte_get_in_both_documented_styles() {
        let routed = request(FrameStyle::Routed);
        assert_eq!(routed.len(), 65);
        assert_eq!(&routed[..4], &[0x00, 0x09, 0x02, 0x0F]);
        assert!(routed[4..].iter().all(|b| *b == 0));
        let prefixed = request(FrameStyle::Prefixed);
        assert_eq!(prefixed.len(), 65);
        assert_eq!(&prefixed[..5], &[0x00, 0x02, 0x09, 0x02, 0x0F]);
        assert!(prefixed[5..].iter().all(|b| *b == 0));
    }

    #[test]
    fn shape_a_and_shape_b_replies_decode_and_round_to_the_nearest_percent() {
        // The captured Dark Core frame from #56: 550 -> 55%.
        let r = parse(&reply_shape_a(550)).unwrap();
        assert_eq!(r.battery, 55);
        assert_eq!(r.charging, None);
        // The K65 PLUS live reply shape 01 02 00 <u16le>.
        assert_eq!(parse(&reply_shape_a(1000)).unwrap().battery, 100);
        assert_eq!(parse(&reply_shape_a(855)).unwrap().battery, 86);
        assert_eq!(parse(&reply_shape_a(765)).unwrap().battery, 77);
        assert_eq!(parse(&reply_shape_a(9)).unwrap().battery, 1);
        assert_eq!(parse(&reply_shape_a(4)).unwrap().battery, 0);
        // Virtuoso/routed shape 01 01 02 00 <u16le> (Octans/Rust evidence).
        assert_eq!(parse(&reply_shape_b(0x01, 960)).unwrap().battery, 96);
        assert_eq!(parse(&reply_shape_b(0x01, 1000)).unwrap().battery, 100);
        // Octans' leading-RID regression sample: 00 01 09 02 00 52 03 -> 850.
        let mut with_rid = vec![0x00];
        with_rid.extend_from_slice(&reply_shape_b(0x09, 850)[..6]);
        assert_eq!(parse(&with_rid).unwrap().battery, 85);
        // A 65-byte Windows read with report id 0x00 in front of shape A.
        let mut rid_a = vec![0x00];
        rid_a.extend_from_slice(&reply_shape_a(550));
        assert_eq!(parse(&rid_a).unwrap().battery, 55);
    }

    #[test]
    fn short_error_wrong_command_echo_and_out_of_range_replies_are_refused() {
        assert!(parse(&[0x01, 0x02, 0x00, 0x26]).is_err());
        assert!(parse(&[0x00; 65]).is_err(), "all-zero notice is not a reading");
        // The request echo starts with 0x00 0x09, never a valid 0x01 GET reply.
        assert!(parse(&request(FrameStyle::Routed)).is_err());
        assert!(parse(&request(FrameStyle::Prefixed)).is_err());
        let mut err_a = reply_shape_a(550);
        err_a[2] = 0x05;
        assert!(parse(&err_a).is_err());
        let mut err_b = reply_shape_b(0x01, 550);
        err_b[3] = 0x02;
        assert!(parse(&err_b).is_err());
        let mut wrong_cmd = reply_shape_b(0x01, 550);
        wrong_cmd[2] = 0x12;
        assert!(parse(&wrong_cmd).is_err());
        // Receiver, notice and heartbeat-like frames must not become levels.
        let mut receiver = reply_shape_a(0x1B7F);
        receiver[0] = 0x00;
        assert!(parse(&receiver).is_err());
        assert!(parse(&reply_shape_a(0)).is_err());
        assert!(parse(&reply_shape_a(1001)).is_err());
        assert!(parse(&reply_shape_b(0x01, 2623)).is_err());
        // Error status in shape B is rejected even though the bytes are long enough.
        let mut status_b = reply_shape_b(0x01, 900);
        status_b[3] = 0x05;
        assert!(parse(&status_b).is_err());
    }
}
