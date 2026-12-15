//! TickType EVO80 / EVO75 2.4G receiver battery facts.
//!
//! Both keyboards enumerate through the shared 36B0:3002 receiver. On interface
//! 1 (0xFF60:0x0061, 33-byte in/out, report id 0) the EVO80 answers VIA custom
//! value 7 (08 00 07) or, after a PMO session start (AA 10 00 00 18), a PMO
//! battery read (AA 30 00 00 18; percent at payload byte 8) and session exit
//! (AA 11 00 00 18). The EVO75 shares the receiver but has no publicly confirmed
//! 2.4G battery reply; it is still recognised by name/type and its Bluetooth
//! mode is read through the Windows battery property.
//!
//! Sources (facts only): X-Battery src/backends/wireless_keyboards.rs, HaloBattery
//! docs/protocols.md URX/EVO75 section, myfinder issues #1834/#3035.

pub const ID: &str = "evo-keyboard";
pub const VID: u16 = 0x36B0;
pub const PID: u16 = 0x3002;
pub const PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x0061;
pub const REPORT_LEN: u16 = 33;

/// Recognised model from the receiver's product string (exact names only).
pub fn model_of(product: &str) -> Option<&'static str> {
    let text = product.trim();
    if text.eq_ignore_ascii_case("EVO80 2.4G") || text.eq_ignore_ascii_case("EVO80") {
        Some("EVO80")
    } else if text.eq_ignore_ascii_case("EVO75 2.4G") || text.eq_ignore_ascii_case("EVO75") {
        Some("EVO75")
    } else {
        None
    }
}

/// 33-byte output: report id 0, then VIA custom get (0x08), channel 0, value 7.
pub fn via_query() -> [u8; 33] {
    let mut f = [0u8; 33];
    f[1] = 0x08;
    f[2] = 0x00;
    f[3] = 0x07;
    f
}

/// 33-byte PMO frame: report id 0, then AA <cmd> 00 00 18, zero padded.
pub fn pmo_frame(cmd: u8) -> [u8; 33] {
    let mut f = [0u8; 33];
    f[1] = 0xAA;
    f[2] = cmd;
    f[5] = 0x18;
    f
}

/// Drop the report-id byte (0x00) Windows includes in a raw input report.
pub fn payload(reply: &[u8]) -> &[u8] {
    if reply.first() == Some(&0x00) && reply.len() > 1 {
        &reply[1..]
    } else {
        reply
    }
}

/// VIA reply payload: [08 00 07 <1..=100> ...]. The tx echo has 0 at byte 3 and
/// is therefore never taken as a level.
pub fn via_percent(reply: &[u8]) -> Option<u8> {
    let p = payload(reply);
    if p.len() >= 4 && p[0] == 0x08 && p[1] == 0x00 && p[2] == 0x07 && (1..=100).contains(&p[3]) {
        Some(p[3])
    } else {
        None
    }
}

/// VIA firmware that explicitly says this value is not handled.
pub fn via_rejected(reply: &[u8]) -> bool {
    payload(reply).first() == Some(&0xFF)
}

/// PMO replies echo AA <cmd> 00 00 and carry 0x55 at payload byte 7.
pub fn pmo_ok(reply: &[u8], command: u8) -> bool {
    let p = payload(reply);
    p.len() >= 9 && p[0] == 0xAA && p[1] == command && p[2] == 0x00 && p[3] == 0x00 && p[7] == 0x55
}

/// PMO battery reply: same frame with command 0x30 and level at payload byte 8.
pub fn pmo_percent(reply: &[u8]) -> Option<u8> {
    let p = payload(reply);
    if pmo_ok(reply, 0x30) && p.len() >= 9 && (1..=100).contains(&p[8]) {
        Some(p[8])
    } else {
        None
    }
}

/// Session commands used by the bounded PMO fallback.
pub const PMO_START: u8 = 0x10;
pub const PMO_READ: u8 = 0x30;
pub const PMO_EXIT: u8 = 0x11;

#[cfg(test)]
mod tests {
    use super::*;

    fn with_report_id(payload_bytes: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; 33];
        v[1..1 + payload_bytes.len()].copy_from_slice(payload_bytes);
        v
    }

    #[test]
    fn only_exact_evo_receiver_names_are_claimed() {
        for name in ["EVO80 2.4G", "EVO80", "EVO75 2.4G", "EVO75"] {
            assert!(model_of(name).is_some(), "{name}");
        }
        for name in ["", "EVO80 PRO", "URX Core75 Wireless", "EVO 80", "WAVE75-2.4G"] {
            assert!(model_of(name).is_none(), "{name}");
        }
    }

    #[test]
    fn frames_have_the_documented_bytes_and_length() {
        let via = via_query();
        assert_eq!(via.len(), 33);
        assert_eq!(&via[..4], &[0, 8, 0, 7]);
        assert!(via[4..].iter().all(|b| *b == 0));
        let start = pmo_frame(PMO_START);
        assert_eq!(&start[..6], &[0, 0xAA, 0x10, 0, 0, 0x18]);
        let read = pmo_frame(PMO_READ);
        assert_eq!(&read[..6], &[0, 0xAA, 0x30, 0, 0, 0x18]);
        let exit = pmo_frame(PMO_EXIT);
        assert_eq!(&exit[..6], &[0, 0xAA, 0x11, 0, 0, 0x18]);
    }

    #[test]
    fn via_reply_accepts_with_or_without_report_id_and_rejects_echo() {
        assert_eq!(via_percent(&with_report_id(&[8, 0, 7, 76])), Some(76));
        assert_eq!(via_percent(&[8, 0, 7, 100]), Some(100));
        assert_eq!(via_percent(&with_report_id(&[8, 0, 7, 0])), None, "tx echo is not a level");
        assert_eq!(via_percent(&with_report_id(&[0xFF, 0x07])), None);
        assert!(via_rejected(&with_report_id(&[0xFF, 0x07])));
    }

    #[test]
    fn pmo_session_and_battery_replies_decode_at_payload_byte_eight() {
        let mut start = [0u8; 32];
        start[..4].copy_from_slice(&[0xAA, 0x10, 0, 0]);
        start[7] = 0x55;
        assert!(pmo_ok(&start, 0x10));
        assert_eq!(pmo_percent(&start), None);
        let mut level = [0u8; 32];
        level[..4].copy_from_slice(&[0xAA, 0x30, 0, 0]);
        level[7] = 0x55;
        level[8] = 87;
        assert_eq!(pmo_percent(&level), Some(87));
        assert_eq!(pmo_percent(&with_report_id(&level)), Some(87));
        level[7] = 0x00;
        assert_eq!(pmo_percent(&level), None);
        level[7] = 0x55;
        level[8] = 101;
        assert_eq!(pmo_percent(&level), None);
    }
}
