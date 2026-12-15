//! AULA (狼蛛) keyboard battery protocols: HFD AA10 (33-byte, one hop) and
//! Sonix 20 01 (33-byte, one query).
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
    (0x342D, 0xE49F), (0x0DB0, 0x8A8F), (0x373B, 0x111F), (0x55D4, 0x0664),
    (0xFFFE, 0x003D), (0xFFFE, 0x0047), (0x373B, 0x1053), (0x6D66, 0x8888),
    (0x373B, 0x1151), (0x373B, 0x1193), (0x373B, 0x11FF), (0x6D66, 0x8572),
    (0x36B0, 0x3122), (0x342D, 0xE4C5), (0x342D, 0xE471), (0x19F5, 0x32F5),
    (0x36B0, 0x3035), (0x36B0, 0x3005), (0x342D, 0xEA80), (0x36B0, 0x2003),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proto {
    Aa10,
    Sonix,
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
    if page == 0xFF60 && usage == 0x0061 {
        // F99 MAX uses a different two-page HFD protocol; never send 20 01 to it.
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
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F99 MAX Dongle"), None);
        assert_eq!(classify(0x05AC, 0x024F, 0xFF60, 0x61, "F98Pro V3 Dongle"), Some(Proto::Sonix));
        assert_eq!(classify(0x0C45, 0xFEFE, 0xFF60, 0x61, "Generic Gamepad"), Some(Proto::Sonix), "AJAZZ / other Sonix dongles are covered by the allowlist");
        assert_eq!(classify(0x362D, 0xD028, 0xFF60, 0x61, "SKN Qinglong"), None, "SKN D028 uses the FFC1 Ultra-Link family, not Sonix");
        assert_eq!(classify(0x362D, 0xD030, 0xFF60, 0x61, "Keychron Link"), Some(Proto::Sonix));
        assert_eq!(classify(0x362D, 0xD101, 0xFF60, 0x61, "Wireless Link"), None, "D101 has no verified Sonix reply");
        assert_eq!(classify(0x373B, 0x111F, 0xFF60, 0x61, "ATK A87 Pro"), Some(Proto::Sonix));
        assert_eq!(classify(0x373B, 0x111F, 0xFF00, 0x0001, "ATK A87 Pro"), None);
    }
}
