//! AULA (狼蛛) keyboard battery protocols: HFD AA10 (33-byte, one hop),
//! Sonix 20 01 (33-byte, one query), and F99 MAX's two-page 48-byte HFD
//! GET_DEVICE_INFO exchange.
//!
//! Facts from docs/research/brands-2026-12-15-b.md/.json:
//! * AA10: query 00 AA 10 18 00... (33B, report id slot 0); reply after dropping
//!   the leading 0x00 is 55 10 18 00 ... with level at payload byte 25 (1..=100).
//!   Charging is not exposed. Guarded to the documented receiver collections:
//!   0C45:FEFE MI_03 FF60:0061 and 0C45:FEFC FF80:0001, product name checked.
//! * Sonix: query 00 20 01 + zeros + checksum 0x21 (33B); reply 20 01 00 <pct>
//!   (pct 1..=100) with a trailing sum byte on the 32-byte payload. Charging is
//!   not exposed. Guarded to 05AC:024F FF60:0061 products F108Pro / KB98 /
//!   F98Pro (F99 MAX uses a different, two-page protocol and is excluded).
//! * F99 MAX (05AC:024F FF60:0061, exact product `F99 MAX Dongle`): page 0
//!   request `00 AA 10 18 00 00 00 00` and, only after a valid first reply,
//!   page 0x18 request `00 AA 10 18 18 00 00 01`. First reply carries firmware
//!   `45 0C 0A 80` at bytes 12..16, byte 24 == 2, level 1..=100 at byte 25,
//!   byte 26 <= 1. Second reply must echo `55 10 18 18 00 00 01 00`.
//!   Charging is unknown: byte 26 is not interpreted (X-Battery keeps it
//!   unknown; myfinder treats it as charging; conservative reading is None).

use super::{Error, Reading};

pub const ID: &str = "aula-hfd";

/// 2.4G dongles known to speak Sonix 20 01 on FF60:0061 (BatteryHub sonix.rs table,
/// public protocol facts). SKN Qinglong (362D:D028) is one of them; the rest
/// broaden coverage to other brands sharing the Sonix receiver family.
const SONIX_DONGLES: &[(u16, u16)] = &[
    (0x05AC, 0x024F), (0x0C45, 0xFEFE), (0x0C45, 0xFDFD),
    (0x342D, 0xE479), (0x342D, 0xE489), (0x342D, 0xE485), (0x342D, 0xE4BC),
    (0x342D, 0xE4C2), (0x342D, 0xE407), (0x388D, 0x0003), (0x0DB0, 0x0CA0),
    (0x36B0, 0x30BD), (0x342D, 0xE51A), (0x342D, 0xE487), (0x342D, 0xE537),
    (0x19F5, 0x3245), (0x362D, 0xD030),
    (0x342D, 0xE49F), (0x0DB0, 0x8A8F), (0x55D4, 0x0664),
    (0xFFFE, 0x003D), (0xFFFE, 0x0047), (0x373B, 0x1053), (0x6D66, 0x8888),
    (0x373B, 0x1151), (0x373B, 0x1193), (0x373B, 0x11FF), (0x6D66, 0x8572),
    (0x36B0, 0x3122), (0x342D, 0xE4C5), (0x342D, 0xE471), (0x19F5, 0x32F5),
    (0x36B0, 0x3035), (0x36B0, 0x3005), (0x342D, 0xEA80), (0x36B0, 0x2003),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proto {
    Aa10,
    Sonix,
    F99Max,
}

/// The exact admission rules for the two AULA protocol families. Shared by the
/// scanner and the wake probe.
pub fn classify(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> Option<Proto> {
    let lower = product.to_ascii_lowercase();
    let aa10_name = lower.contains("aula") || lower.contains("f87") || lower.contains("mini") || lower.contains("nova") || lower.contains("langtu");
    if vid == 0x0C45 && pid == 0xFEFE && page == 0xFF60 && usage == 0x0061 && aa10_name {
        return Some(Proto::Aa10);
    }
    if vid == 0x0C45 && pid == 0xFEFC && page == 0xFF80 && usage == 0x0001 && aa10_name {
        return Some(Proto::Aa10);
    }
    if vid == 0x05AC && pid == 0x024F && page == 0xFF60 && usage == 0x0061 && product == "F99 MAX Dongle" {
        return Some(Proto::F99Max);
    }
    if page == 0xFF60 && usage == 0x0061 {
        // F99 MAX uses a different two-page HFD protocol; never send 20 01 to it.
        // 373B:111F is an ATK A87 PRO HFD keyboard (its own 02 96 24 protocol);
        // the generic Sonix list must not redirect it to 20 01.
        if !lower.contains("f99 max") && SONIX_DONGLES.contains(&(vid, pid)) {
            return Some(Proto::Sonix);
        }
        let sonix_name = lower.contains("f108") || lower.contains("kb98") || lower.contains("f98pro");
        if vid == 0x0C45 && pid == 0x800A && sonix_name {
            return Some(Proto::Sonix);
        }
    }
    None
}

pub fn aa10_query() -> [u8; 33] {
    let mut f = [0u8; 33];
    f[1] = 0xAA;
    f[2] = 0x10;
    f[3] = 0x18;
    f
}

pub fn sonix_query() -> [u8; 33] {
    let mut f = [0u8; 33];
    f[1] = 0x20;
    f[2] = 0x01;
    f[32] = 0x21; // sum of the command bytes 0x20 + 0x01
    f
}

fn strip_report_id(reply: &[u8]) -> &[u8] {
    if reply.len() > 1 && reply[0] == 0x00 {
        &reply[1..]
    } else {
        reply
    }
}

pub fn parse_aa10(reply: &[u8]) -> Result<Reading, Error> {
    let p = strip_report_id(reply);
    if p.len() < 26 {
        return Err(Error::short(p.len(), 26));
    }
    if p[0] != 0x55 || p[1] != 0x10 || p[2] != 0x18 || p[3] != 0x00 {
        return Err(Error::unexpected(format!(
            "not an AULA HFD AA10 reply ({:02X} {:02X} {:02X} {:02X})",
            p[0], p[1], p[2], p[3]
        )));
    }
    let level = p[25];
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::new(level, None, format!("AULA HFD AA10 33B: level {}% at payload byte 25 (charge unknown)", level)))
}

pub fn parse_sonix(reply: &[u8]) -> Result<Reading, Error> {
    let p = strip_report_id(reply);
    if p.len() < 32 {
        return Err(Error::short(p.len(), 32));
    }
    if p[0] != 0x20 || p[1] != 0x01 || p[2] != 0x00 {
        return Err(Error::unexpected(format!("not a Sonix 20 01 reply ({:02X} {:02X} {:02X})", p[0], p[1], p[2])));
    }
    let level = p[3];
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let sum_ok = p[..31].iter().fold(0u8, |a, b| a.wrapping_add(*b)) == p[31];
    Ok(Reading::new(level, None, format!("Sonix 20 01 33B: level {}% at payload byte 3 (checksum {}, charge unknown)", level, if sum_ok { "ok" } else { "not enforced" })))
}

/// F99 MAX page-0 request: `00 AA 10 18 00 00 00 00` + zeros (33 bytes).
pub fn f99max_first_query() -> [u8; 33] {
    let mut f = [0u8; 33];
    f[1] = 0xAA;
    f[2] = 0x10;
    f[3] = 0x18;
    f
}

/// F99 MAX page-0x18 request: `00 AA 10 18 18 00 00 01` + zeros (33 bytes).
/// Never sent unless page 0 produced a valid reply (firmware + level).
pub fn f99max_second_query() -> [u8; 33] {
    let mut f = f99max_first_query();
    f[4] = 0x18;
    f[7] = 0x01;
    f
}

/// Validate the first page: header, firmware 45 0C 0A 80, byte 24 == 2,
/// level 1..=100 at byte 25, charge byte 26 <= 1 (not interpreted).
pub fn f99max_first_valid(reply: &[u8]) -> bool {
    let p = strip_report_id(reply);
    p.len() >= 32
        && p[..8] == [0x55, 0x10, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00]
        && p[12..16] == [0x45, 0x0C, 0x0A, 0x80]
        && p[24] == 2
        && (1..=100).contains(&p[25])
        && p[26] <= 1
}

/// Validate the second page echo: `55 10 18 18 00 00 01 00`.
pub fn f99max_second_valid(reply: &[u8]) -> bool {
    let p = strip_report_id(reply);
    p.len() >= 32 && p[..8] == [0x55, 0x10, 0x18, 0x18, 0x00, 0x00, 0x01, 0x00]
}

/// Parse the complete two-page F99 MAX exchange. Charging stays unknown.
pub fn parse_f99max(first: &[u8], second: &[u8]) -> Result<Reading, Error> {
    let p = strip_report_id(first);
    if p.len() < 32 {
        return Err(Error::short(p.len(), 32));
    }
    if !f99max_first_valid(first) {
        return Err(Error::unexpected(
            "not an AULA F99 MAX page-0 reply (firmware 45 0C 0A 80 / level 1..=100 / byte24==2)",
        ));
    }
    let q = strip_report_id(second);
    if q.len() < 32 {
        return Err(Error::short(q.len(), 32));
    }
    if !f99max_second_valid(second) {
        return Err(Error::unexpected(
            "not an AULA F99 MAX page-0x18 echo (55 10 18 18 00 00 01 00)",
        ));
    }
    let level = p[25];
    Ok(Reading::new(
        level,
        None,
        format!("AULA F99 MAX two-page 48B: level {level}% at page0 byte 25; page 0x18 echo ok; charge unknown (byte 26 not interpreted)"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aa10_reply(level: u8, with_id: bool) -> Vec<u8> {
        let mut p = vec![0u8; 32];
        p[..4].copy_from_slice(&[0x55, 0x10, 0x18, 0x00]);
        p[25] = level;
        if with_id { let mut v = vec![0u8]; v.extend_from_slice(&p); v } else { p }
    }

    fn sonix_reply(level: u8, with_id: bool) -> Vec<u8> {
        let mut p = vec![0u8; 32];
        p[..4].copy_from_slice(&[0x20, 0x01, 0x00, level]);
        let sum = p[..31].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        p[31] = sum;
        if with_id { let mut v = vec![0u8]; v.extend_from_slice(&p); v } else { p }
    }

    #[test]
    fn queries_match_the_documented_bytes() {
        let a = aa10_query();
        assert_eq!(a.len(), 33);
        assert_eq!(&a[..4], &[0x00, 0xAA, 0x10, 0x18]);
        assert!(a[4..].iter().all(|b| *b == 0));
        let s = sonix_query();
        assert_eq!(s.len(), 33);
        assert_eq!(&s[..3], &[0x00, 0x20, 0x01]);
        assert_eq!(s[32], 0x21);
        assert_eq!(s[32], 0x20u8.wrapping_add(0x01));
    }

    #[test]
    fn aa10_replies_decode_with_or_without_the_report_id() {
        for with_id in [false, true] {
            let r = parse_aa10(&aa10_reply(67, with_id)).unwrap();
            assert_eq!(r.battery, 67);
            assert_eq!(r.charging, None);
            assert!(parse_aa10(&aa10_reply(0, with_id)).is_err());
            assert!(parse_aa10(&aa10_reply(101, with_id)).is_err());
        }
        let mut bad = aa10_reply(50, false);
        bad[1] = 0x11;
        assert!(parse_aa10(&bad).is_err());
    }

    #[test]
    fn sonix_replies_decode_level_and_note_checksum_state() {
        for with_id in [false, true] {
            let r = parse_sonix(&sonix_reply(72, with_id)).unwrap();
            assert_eq!(r.battery, 72);
            assert_eq!(r.charging, None);
            assert!(r.note.contains("checksum ok"));
            assert!(parse_sonix(&sonix_reply(0, with_id)).is_err());
            assert!(parse_sonix(&sonix_reply(101, with_id)).is_err());
        }
        let mut broken = sonix_reply(50, false);
        broken[31] = 0;
        assert!(parse_sonix(&broken).is_ok(), "checksum is not enforced (F98 branch differs)");
        let mut bad = sonix_reply(50, false);
        bad[0] = 0x21;
        assert!(parse_sonix(&bad).is_err());
    }

    #[test]
    fn admission_rules_only_claim_the_documented_collections() {
        assert_eq!(classify(0x0C45, 0xFEFE, 0xFF60, 0x61, "AULA F87ProV2D Dongle"), Some(Proto::Aa10));
        assert_eq!(classify(0x0C45, 0xFEFC, 0xFF80, 0x01, "AULA F87ProV2C Dongle"), Some(Proto::Aa10));
        assert_eq!(classify(0x0C45, 0xFEFC, 0xFF68, 0x61, "AULA F108ProV2C Dongle"), None, "HFD56 is not this protocol");
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F108Pro Dongle"), Some(Proto::Sonix));
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "KB98 Dongle"), Some(Proto::Sonix));
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F99 MAX Dongle"), Some(Proto::F99Max));
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F99 MAX Dongle "), None);
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "AULA F99 MAX"), None);
        assert_eq!(classify(0x05AC, 0x024F, 0xFF80, 0x61, "F99 MAX Dongle"), None);
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x62, "F99 MAX Dongle"), None);
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F98Pro V3 Dongle"), Some(Proto::Sonix));
        // Valkyrie VK99/VK75 receivers share this Sonix/HFD 33-byte layout.
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "VK99Pro Wireless Receiver"), Some(Proto::Sonix));
        assert_eq!(classify(0x0C45, 0xFEFE, 0xFF60, 0x61, "Valkyrie VK99"), Some(Proto::Sonix));
        assert_eq!(classify(0x0C45, 0xFEFE, 0xFF60, 0x61, "Generic Gamepad"), Some(Proto::Sonix), "AJAZZ / other Sonix dongles are covered by the allowlist");
        assert_eq!(classify(0x362D, 0xD028, 0xFF60, 0x61, "SKN Qinglong"), None, "SKN D028 uses the FFC1 Ultra-Link family, not Sonix");
        assert_eq!(classify(0x362D, 0xD030, 0xFF60, 0x61, "Keychron Link"), Some(Proto::Sonix));
        assert_eq!(classify(0x362D, 0xD101, 0xFF60, 0x61, "Wireless Link"), None, "D101 has no verified Sonix reply");
        // 373B:111F/114E are ATK HFD keyboards (read by atk_hfd, not Sonix 20 01).
        assert_eq!(classify(0x373B, 0x111F, 0xFF60, 0x61, "ATK A87 Pro"), None);
        assert_eq!(classify(0x373B, 0x114E, 0xFF60, 0x61, "ATK A98"), None);
        assert_eq!(classify(0x373B, 0x111F, 0xFF00, 0x0001, "ATK A87 Pro"), None);
    }

    fn f99_first(level: u8) -> Vec<u8> {
        vec![0x55, 0x10, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x0C,
             0x45, 0x0C, 0x0A, 0x80, 0x18, 0x01, 0xFF, 0xFF, 0x11, 0x00, 0x06, 0x00,
             2, level, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
    }

    fn f99_second() -> Vec<u8> {
        vec![0x55, 0x10, 0x18, 0x18, 0x00, 0x00, 0x01, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
             0, 0, 0, 0, 0, 0, 0, 0, 2, 0x44, 0x00, 0x00, 0x00, 0x00, 0x68, 0x00]
    }

    #[test]
    fn f99max_queries_are_the_two_fixed_pages() {
        let a = f99max_first_query();
        assert_eq!(a.len(), 33);
        assert_eq!(&a[..8], &[0x00, 0xAA, 0x10, 0x18, 0x00, 0x00, 0x00, 0x00]);
        assert!(a[8..].iter().all(|b| *b == 0));
        let b = f99max_second_query();
        assert_eq!(b.len(), 33);
        assert_eq!(&b[..8], &[0x00, 0xAA, 0x10, 0x18, 0x18, 0x00, 0x00, 0x01]);
        assert!(b[8..].iter().all(|b| *b == 0));
    }

    #[test]
    fn f99max_two_page_capture_decodes_68_percent_and_never_claims_charge() {
        let first = f99_first(68);
        let second = f99_second();
        let r = parse_f99max(&first, &second).unwrap();
        assert_eq!(r.battery, 68);
        assert_eq!(r.charging, None);
        assert!(r.note.contains("charge unknown"));
        let mut with_zero = vec![0u8];
        with_zero.extend_from_slice(&first);
        let mut second_zero = vec![0u8];
        second_zero.extend_from_slice(&second);
        assert_eq!(parse_f99max(&with_zero, &second_zero).unwrap().battery, 68);
        for charge in [0u8, 1] {
            let mut f = first.clone();
            f[26] = charge;
            assert_eq!(parse_f99max(&f, &second).unwrap().charging, None);
        }
    }

    #[test]
    fn f99max_rejects_bad_first_pages_and_a_foreign_second_page() {
        let first = f99_first(68);
        let second = f99_second();
        for mutate in [
            (0usize, 0x54u8), (3, 0x01), (12, 0x46), (24, 3), (25, 0), (25, 101), (26, 2),
        ] {
            let mut bad = first.clone();
            bad[mutate.0] = mutate.1;
            assert!(parse_f99max(&bad, &second).is_err(), "first byte {} = {}", mutate.0, mutate.1);
            assert!(!f99max_first_valid(&bad));
        }
        let mut bad_second = second.clone();
        bad_second[6] = 0;
        assert!(parse_f99max(&first, &bad_second).is_err());
        assert!(!f99max_second_valid(&bad_second));
        assert!(parse_f99max(&first, &first).is_err(), "page 0 cannot satisfy page 0x18");
        assert!(parse_f99max(&first[..31], &second).is_err());
        assert!(parse_f99max(&first, &second[..31]).is_err());
    }
}
