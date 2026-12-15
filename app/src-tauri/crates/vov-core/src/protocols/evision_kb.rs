//! EVision keyboard battery protocol (read-only power_info 0x1A).
//!
//! ATK/VGN/KZZI variant: request is a 32-byte output report `[0]=report id
//! 0x04, [1]=sequence (0 or 1), [3]=0x1A, [4]=0x06`, rest zero. Reply (>= 9
//! bytes; an optional leading report id 0x04/0x05 is skipped): payload[2] must
//! be 0x1A or 0x00, payload[4] and payload[5] zero, payload[7] the percentage
//! (0..=100), payload[8] charge: 1/2 charging, 3 full, 0 not charging. A zero
//! level with a zero charge byte means "no reading", never 0%.
//!
//! CHERRY variant (MX 3.0S / MX 8.3 TKL / CHERRY wireless, 046A on FF1C:0092,
//! numbered Report 0x04): read-only request `04 72 00 1A 03 00 00 55`, with
//! the `04 20 00 1A 06` power_info query as fallback. MX 2.0S WL Pro
//! (046A:01E0 / 01DE, product `MX 2.0S`) uses `04 20 00 1A 06` directly. Reply
//! is `04 .. .. 1A .. .. .. 00 <percent> <charge>`: percent at raw byte 8
//! (0 = asleep / no reading), charge 1 at raw byte 9, 0 not charging. The
//! 20-query reply echoes its first five bytes. CHERRY is a separate framing
//! from the ATK variant above; it is not sent through `build_query`.
//!
//! Never sends the 0x01 / 0x02 configuration session commands (they blink LEDs
//! and drop input on these keyboards).

use super::{Error, Reading};

pub const ID: &str = "evision-kb";

/// One exact row from the EVision family. `product_needle` is an uppercase
/// substring a collection must carry when the VID/PID is not enough alone.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub name: &'static str,
    pub conn: &'static str,
    pub product_needle: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x320F, pid: 0x5088, page: 0xFF1C, usage: 0x0092, name: "EVision 无线键盘", conn: "rf", product_needle: "" },
    Row { vid: 0x320F, pid: 0x5055, page: 0xFF1C, usage: 0x0092, name: "EVision 无线键盘 (Wired)", conn: "usb", product_needle: "" },
    Row { vid: 0x320F, pid: 0x22FB, page: 0xFF1C, usage: 0x0092, name: "KZZI 无线键盘", conn: "rf", product_needle: "" },
    Row { vid: 0x320F, pid: 0x22FC, page: 0xFF1C, usage: 0x0092, name: "KZZI 无线键盘", conn: "rf", product_needle: "" },
    Row { vid: 0x320F, pid: 0x22FD, page: 0xFF1C, usage: 0x0092, name: "KZZI 无线键盘", conn: "rf", product_needle: "" },
    Row { vid: 0x320F, pid: 0x22FE, page: 0xFF1C, usage: 0x0092, name: "KZZI 无线键盘", conn: "rf", product_needle: "" },
    Row { vid: 0x320F, pid: 0x5088, page: 0xFF60, usage: 0x0061, name: "IQUNIX MQ80", conn: "rf", product_needle: "IQUNIX" },
    Row { vid: 0x320F, pid: 0x5055, page: 0xFF60, usage: 0x0061, name: "IQUNIX MQ80 (Wired)", conn: "usb", product_needle: "IQUNIX" },
    // CHERRY Utility 3.12 verified EVision keyboards (MX 3.0S / MX 8.3 TKL),
    // plus the shared CHERRY wireless PID 046A:FFFF documented by Octans.
    Row { vid: 0x046A, pid: 0x00EA, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 3.0S Wireless", conn: "rf", product_needle: "" },
    Row { vid: 0x046A, pid: 0x00E3, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 3.0S Wireless (Wired)", conn: "usb", product_needle: "" },
    Row { vid: 0x046A, pid: 0x01DB, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 8.3 TKL Wireless", conn: "rf", product_needle: "" },
    Row { vid: 0x046A, pid: 0x01DA, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 8.3 TKL", conn: "rf", product_needle: "" },
    Row { vid: 0x046A, pid: 0xFFFF, page: 0xFF1C, usage: 0x0092, name: "CHERRY Wireless Keyboard", conn: "rf", product_needle: "" },
    // MX 2.0S WL Pro (myfinder cherry / X-Battery cherry.rs): 2.4G dongle
    // 01E0 and USB-cable 01DE; both need the MX 2.0S product string.
    Row { vid: 0x046A, pid: 0x01E0, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 2.0S WL Pro", conn: "rf", product_needle: "MX 2.0S" },
    Row { vid: 0x046A, pid: 0x01DE, page: 0xFF1C, usage: 0x0092, name: "CHERRY MX 2.0S WL Pro (Wired)", conn: "usb", product_needle: "MX 2.0S" },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// ATK / VGN / KZZI / IQUNIX: 32-byte numbered-04 power_info request.
    Atk,
    /// CHERRY MX 3.0S / MX 8.3 / 046A:FFFF: `04 72 ...` with a `04 20` fallback.
    Cherry,
    /// CHERRY MX 2.0S WL Pro: only the `04 20 00 1A 06` power_info request.
    CherryMx2s,
}

/// The exact admission rules shared by the scanner and the wake probe.
pub fn variant_for(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> Option<Variant> {
    let upper = product.to_ascii_uppercase();
    if vid == 0x046A && page == 0xFF1C && usage == 0x0092 {
        if matches!(pid, 0x00EA | 0x00E3 | 0x01DB | 0x01DA | 0xFFFF) {
            return Some(Variant::Cherry);
        }
        if matches!(pid, 0x01E0 | 0x01DE) && upper.contains("MX 2.0S") {
            return Some(Variant::CherryMx2s);
        }
        return None;
    }
    if vid == 0x320F
        && matches!(pid, 0x5088 | 0x5055 | 0x22FB | 0x22FC | 0x22FD | 0x22FE)
        && ((page == 0xFF1C && usage == 0x0092)
            || (page == 0xFF60 && usage == 0x0061 && upper.contains("IQUNIX")))
    {
        return Some(Variant::Atk);
    }
    None
}

/// Minimum (input, output) report lengths a collection must declare for a variant.
pub fn min_reports(variant: Variant) -> (u16, u16) {
    match variant {
        Variant::Atk => (9, 32),
        Variant::Cherry => (10, 8),
        Variant::CherryMx2s => (10, 5),
    }
}

pub fn build_query(seq: u8) -> [u8; 32] {
    let mut frame = [0u8; 32];
    frame[0] = 0x04;
    frame[1] = seq;
    frame[3] = 0x1A;
    frame[4] = 0x06;
    frame
}

/// CHERRY EVision power_info query (64-byte report 0x04):
/// `04 72 00 1A 03 00 00 55`. Never a configuration command.
pub fn build_cherry_query() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[..8].copy_from_slice(&[0x04, 0x72, 0x00, 0x1A, 0x03, 0x00, 0x00, 0x55]);
    frame
}

/// CHERRY read-only power_info query `04 20 00 1A 06` (64-byte report 0x04).
/// Used directly by MX 2.0S WL Pro and as MX 3.0S/MX 8.3 fallback.
pub fn build_cherry_power_query() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[..5].copy_from_slice(&[0x04, 0x20, 0x00, 0x1A, 0x06]);
    frame
}

pub fn parse(buf: &[u8], seq: u8) -> Result<Reading, Error> {
    if buf.len() < 9 {
        return Err(Error::short(buf.len(), 9));
    }
    let has_rid = buf[0] == 0x04 || buf[0] == 0x05;
    let p = if has_rid { &buf[1..] } else { buf };
    if p.len() < 9 {
        return Err(Error::short(p.len(), 9));
    }
    let rid = (p[0] as u16) | ((p[1] as u16) << 8);
    if seq != 0 && rid != seq as u16 && !(p[2] == 0x1A && rid == 0) {
        return Err(Error::unexpected(format!(
            "evision sequence mismatch: got {rid}, asked {seq}"
        )));
    }
    if (p[2] != 0x1A && p[2] != 0x00) || p[4] != 0 || p[5] != 0 {
        return Err(Error::unexpected("evision reply is not a power_info answer"));
    }
    if p[7] > 100 {
        return Err(Error::OutOfRange(p[7] as i64));
    }
    if p[7] == 0 && p[8] == 0 {
        return Err(Error::no_reading("evision power_info is empty (0 / 0)"));
    }
    let charging = Some(matches!(p[8], 1 | 2 | 3));
    let note = format!(
        "EVision power_info 0x1A: level {}% at payload byte 7, charge {} at byte 8",
        p[7], p[8]
    );
    Ok(Reading::new(p[7], charging, note))
}

fn cherry_payload(reply: &[u8]) -> &[u8] {
    // Some Windows HID reads keep a zero report-id slot before Report 0x04.
    if reply.len() > 1 && reply[0] == 0x00 && reply[1] == 0x04 {
        &reply[1..]
    } else {
        reply
    }
}

fn cherry_reading(p: &[u8], label: &str) -> Result<Reading, Error> {
    if p[8] > 100 {
        return Err(Error::OutOfRange(p[8] as i64));
    }
    if p[8] == 0 {
        return Err(Error::no_reading("CHERRY power_info reports 0% / asleep"));
    }
    if p[9] > 1 {
        return Err(Error::unexpected(format!(
            "CHERRY charge flag {} is not 0/1",
            p[9]
        )));
    }
    let note = format!(
        "{label}: level {}% at raw byte 8, charge {} at byte 9",
        p[8], p[9]
    );
    Ok(Reading::new(p[8], Some(p[9] == 1), note))
}

/// CHERRY EVision `04 72 00 1A 03 00 00 55` reply: `04 .. .. 1A .. .. .. 00
/// <percent> <charge>`; percent at raw byte 8, charge 0/1 at raw byte 9.
pub fn parse_cherry(reply: &[u8]) -> Result<Reading, Error> {
    let p = cherry_payload(reply);
    if p.len() < 10 {
        return Err(Error::short(p.len(), 10));
    }
    if p[0] != 0x04 || p[3] != 0x1A {
        return Err(Error::unexpected(format!(
            "not a CHERRY EVision power_info reply ({:02X} {:02X} {:02X} {:02X})",
            p[0], p[1], p[3], p[7]
        )));
    }
    cherry_reading(p, "CHERRY EVision 0x1A")
}

/// CHERRY MX 2.0S / fallback `04 20 00 1A 06` reply; its first five bytes echo
/// the request and byte 7 is zero.
pub fn parse_cherry_power(reply: &[u8]) -> Result<Reading, Error> {
    let p = cherry_payload(reply);
    if p.len() < 10 {
        return Err(Error::short(p.len(), 10));
    }
    if p[..5] != [0x04, 0x20, 0x00, 0x1A, 0x06] || p[7] != 0 {
        return Err(Error::unexpected(format!(
            "not a CHERRY 0x1A power_info reply ({:02X} {:02X} {:02X} {:02X} {:02X})",
            p[0], p[1], p[2], p[3], p[4]
        )));
    }
    cherry_reading(p, "CHERRY MX 2.0S 0x1A")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_is_the_read_only_power_info() {
        let q = build_query(0);
        assert_eq!(q[0], 0x04);
        assert_eq!(q[1], 0x00);
        assert_eq!(q[3], 0x1A);
        assert_eq!(q[4], 0x06);
        assert!(q[5..].iter().all(|b| *b == 0));
    }

    #[test]
    fn a_reply_with_a_report_id_decodes() {
        // buf[0]=0x04 rid; payload: 00 00 1A 00 00 00 00 55 01 ...
        let mut buf = [0u8; 12];
        buf[0] = 0x04;
        buf[1] = 0x04;
        buf[2] = 0x00;
        buf[3] = 0x1A;
        buf[8] = 0x55;
        buf[9] = 0x01;
        let r = parse(&buf, 0).unwrap();
        assert_eq!(r.battery, 0x55);
        assert_eq!(r.charging, Some(true));
    }

    #[test]
    fn a_full_flag_is_charging_and_a_zero_reply_is_not_zero_percent() {
        let mut buf = [0u8; 10];
        buf[2] = 0x1A;
        buf[7] = 100;
        buf[8] = 3;
        assert_eq!(parse(&buf, 0).unwrap().charging, Some(true));
        let mut empty = [0u8; 10];
        empty[2] = 0x1A;
        assert!(parse(&empty, 0).is_err());
    }

    #[test]
    fn a_wrong_header_or_level_over_100_is_rejected() {
        let mut bad = [0u8; 10];
        bad[2] = 0x1B;
        bad[7] = 50;
        assert!(parse(&bad, 0).is_err());
        let mut high = [0u8; 10];
        high[2] = 0x1A;
        high[7] = 101;
        assert!(parse(&high, 0).is_err());
    }

    #[test]
    fn cherry_queries_are_the_two_documented_read_only_frames() {
        let q = build_cherry_query();
        assert_eq!(q.len(), 64);
        assert_eq!(&q[..8], &[0x04, 0x72, 0x00, 0x1A, 0x03, 0x00, 0x00, 0x55]);
        assert!(q[8..].iter().all(|b| *b == 0));
        let p = build_cherry_power_query();
        assert_eq!(p.len(), 64);
        assert_eq!(&p[..5], &[0x04, 0x20, 0x00, 0x1A, 0x06]);
        assert!(p[5..].iter().all(|b| *b == 0));
    }

    fn cherry_reply(percent: u8, charge: u8) -> [u8; 64] {
        let mut r = [0u8; 64];
        r[..5].copy_from_slice(&[0x04, 0x20, 0x00, 0x1A, 0x06]);
        r[7] = 0;
        r[8] = percent;
        r[9] = charge;
        r
    }

    #[test]
    fn cherry_replies_decode_percent_and_charge_with_or_without_id_slot() {
        let r = parse_cherry(&cherry_reply(72, 1)).unwrap();
        assert_eq!(r.battery, 72);
        assert_eq!(r.charging, Some(true));
        let r = parse_cherry(&cherry_reply(72, 0)).unwrap();
        assert_eq!(r.charging, Some(false));
        let r = parse_cherry_power(&cherry_reply(64, 1)).unwrap();
        assert_eq!(r.battery, 64);
        assert_eq!(r.charging, Some(true));
        let mut with_zero = vec![0u8];
        with_zero.extend_from_slice(&cherry_reply(55, 0));
        assert_eq!(parse_cherry(&with_zero).unwrap().battery, 55);
        assert_eq!(parse_cherry_power(&with_zero).unwrap().charging, Some(false));
    }

    #[test]
    fn cherry_zero_level_and_unknown_charge_are_rejected() {
        assert!(matches!(parse_cherry(&cherry_reply(0, 1)), Err(Error::NoReading(_))));
        assert!(matches!(parse_cherry_power(&cherry_reply(50, 0)), Ok(_)));
        assert!(matches!(parse_cherry(&cherry_reply(50, 2)), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_cherry(&cherry_reply(101, 0)), Err(Error::OutOfRange(101))));
        let mut bad = cherry_reply(50, 0);
        bad[3] = 0x1B;
        assert!(parse_cherry(&bad).is_err());
        let mut bad_power = cherry_reply(50, 0);
        bad_power[1] = 0x72;
        assert!(parse_cherry_power(&bad_power).is_err(), "power reply must echo 04 20 00 1A 06");
       let mut nonzero7 = cherry_reply(50, 0);
       nonzero7[7] = 1;
       assert!(parse_cherry_power(&nonzero7).is_err());
        let short = cherry_reply(50, 0);
        assert!(parse_cherry(&short[..9]).is_err());
   }

    #[test]
    fn cherry_rows_admit_only_the_exact_cherry_collections() {
        for pid in [0x00EA, 0x00E3, 0x01DB, 0x01DA, 0xFFFF] {
            assert_eq!(variant_for(0x046A, pid, 0xFF1C, 0x0092, "CHERRY MX"), Some(Variant::Cherry));
            assert_eq!(variant_for(0x046A, pid, 0xFF60, 0x0061, "CHERRY MX"), None);
        }
        for pid in [0x01E0, 0x01DE] {
            assert_eq!(variant_for(0x046A, pid, 0xFF1C, 0x0092, "MX 2.0S WL Pro"), Some(Variant::CherryMx2s));
            assert_eq!(variant_for(0x046A, pid, 0xFF1C, 0x0092, "Other keyboard"), None);
        }
        assert_eq!(variant_for(0x046A, 0x01E8, 0xFF1C, 0x0092, "PIXIU98"), None, "PIXIU is not an EVision row");
        assert_eq!(variant_for(0x046A, 0x00EA, 0xFF1C, 0x0092, ""), Some(Variant::Cherry));
        assert_eq!(variant_for(0x320F, 0x5088, 0xFF1C, 0x0092, ""), Some(Variant::Atk));
        assert_eq!(variant_for(0x320F, 0x5088, 0xFF60, 0x0061, "IQUNIX MQ80"), Some(Variant::Atk));
        assert_eq!(variant_for(0x320F, 0x5088, 0xFF60, 0x0061, "Other"), None);
        assert_eq!(variant_for(0x046A, 0x0100, 0xFF1C, 0x0092, "CHERRY"), None);
        assert_eq!(min_reports(Variant::Atk), (9, 32));
        assert_eq!(min_reports(Variant::Cherry), (10, 8));
        assert_eq!(min_reports(Variant::CherryMx2s), (10, 5));
    }

    #[test]
    fn every_scan_row_is_admitted_and_fits_the_display_name_limit() {
        let mut cherry = 0;
       for row in ROWS {
           let product = if row.product_needle.is_empty() { "generic product" } else { row.product_needle };
            assert_eq!(row.product_needle.to_ascii_uppercase(), row.product_needle, "row guard is uppercase: {}", row.name);
           assert!(variant_for(row.vid, row.pid, row.page, row.usage, product).is_some(), "row not admitted: {}", row.name);
            assert!(!row.name.trim().is_empty());
            assert!(row.name.chars().count() <= 32, "name too long: {}", row.name);
            assert!(["rf", "usb"].contains(&row.conn));
            if row.vid == 0x046A { cherry += 1; }
        }
        assert_eq!(cherry, 7, "five EVision rows + two MX 2.0S rows");
        assert!(ROWS.iter().filter(|r| r.vid == 0x320F).count() >= 8, "existing rows stay");
    }
}
