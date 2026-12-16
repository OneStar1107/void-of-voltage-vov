//! 55-65 / 55-AA headset protocol family (MCHOSE V9/S9 Pro, MCHOSE V9 Pro 2 /
//! R9, MCHOSE X9 / V9 Turbo+, XIBERIA K03S).
//!
//! All queries are 64-byte output reports; byte 0 is the report id. Only the
//! documented status queries are sent (55 65 01, 55 AA 01 00 01 00 01 0B 00,
//! 55 10 01 and the read-only 55 65 00 00 K03S fallback). Parsers follow the
//! facts extracted from 公开协议资料' prototable / family_request implementations and
//! 公开协议资料's XIBERIA K03S notes (see docs/research/new-devices-2026-12-15.md).

use super::{Error, Reading};

pub const ID: &str = "mchose-audio";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioKind {
    /// 55 AA 01 00 01 00 01 0B 00 — MCHOSE V9 Pro 2 (3837:6011), R9 (3837:6013).
    AudioMc,
    /// 55 65 01 — MCHOSE V9 Turbo+ (3837:600A), X9 (3837:6045), V9/S9 Pro BLK.
    Blk65,
    /// 55 10 01 plus read-only 55 65 01 / 55 65 00 00 fallbacks — XIBERIA K03S
    /// Actions family (36F9:F016, 36F9:C009, 10D6:4801).
    XiberiaK03s,
    /// 36F9:C001 (K03S Wireless 7.1): `55 65 01` BLK reply layout,
    /// `55 65 <percent> <state>` where 0x00/0x03 is external power with no
    /// percentage (公开协议资料 issue #1226, user hardware verified).
    XiberiaK03sBlk,
    /// XIBERIA T10 (36F9:F001): `55 10 01` status; byte 4 is 1 online / 0
    /// offline / 2 wired, byte 7 low 7 bits is the percentage. Only the online
    /// state carries a trusted wireless percentage; charge is not reported.
    XiberiaT10,
}

/// Exact VID:PID rows whose documented layout belongs to this family.
/// page/usage None means "any collection of that device" (matches 公开协议资料'
/// wildcard rows); the scan then tries the collections that have a 64-byte
/// output report until one answers with a valid frame.
#[derive(Clone, Copy, Debug)]
pub struct AudioRow {
    pub vid: &'static str,
    pub pid: &'static str,
    pub page: Option<u16>,
    pub usage: Option<u16>,
    pub name: &'static str,
    pub kind: AudioKind,
}

pub const ROWS: &[AudioRow] = &[
    AudioRow { vid: "3837", pid: "6011", page: None, usage: None, name: "MCHOSE V9 Pro 2", kind: AudioKind::AudioMc },
    AudioRow { vid: "3837", pid: "6013", page: None, usage: None, name: "MCHOSE R9", kind: AudioKind::AudioMc },
    AudioRow { vid: "3837", pid: "600A", page: Some(0xFF90), usage: Some(0x0001), name: "MCHOSE V9 Turbo+", kind: AudioKind::Blk65 },
    AudioRow { vid: "3837", pid: "6045", page: None, usage: None, name: "MCHOSE X9", kind: AudioKind::Blk65 },
    AudioRow { vid: "291D", pid: "385D", page: Some(0xFF90), usage: Some(0x0001), name: "MCHOSE V9 PRO", kind: AudioKind::Blk65 },
    AudioRow { vid: "36F9", pid: "F016", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA K03S", kind: AudioKind::XiberiaK03s },
    AudioRow { vid: "10D6", pid: "4801", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA K03S", kind: AudioKind::XiberiaK03s },
    AudioRow { vid: "36F9", pid: "C001", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA K03S Wireless 7.1", kind: AudioKind::XiberiaK03sBlk },
    // Actions-chip 2.4G K03S variant (公开协议资料 #2363): same FF90:0001 query family.
    AudioRow { vid: "36F9", pid: "C009", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA K03S", kind: AudioKind::XiberiaK03s },
    AudioRow { vid: "36F9", pid: "F039", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA S21GS", kind: AudioKind::XiberiaK03s },
    AudioRow { vid: "36F9", pid: "F002", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA K06S", kind: AudioKind::XiberiaK03s },
    AudioRow { vid: "36F9", pid: "F001", page: Some(0xFF90), usage: Some(0x0001), name: "XIBERIA T10", kind: AudioKind::XiberiaT10 },
];

pub fn build_query(kind: AudioKind) -> Vec<u8> {
    let mut frame = vec![0u8; 64];
    match kind {
        AudioKind::AudioMc => frame[..9].copy_from_slice(&[0x55, 0xAA, 0x01, 0x00, 0x01, 0x00, 0x01, 0x0B, 0x00]),
        AudioKind::Blk65 => frame[..3].copy_from_slice(&[0x55, 0x65, 0x01]),
        AudioKind::XiberiaK03s => frame[..3].copy_from_slice(&[0x55, 0x10, 0x01]),
        AudioKind::XiberiaK03sBlk => frame[..3].copy_from_slice(&[0x55, 0x65, 0x01]),
        AudioKind::XiberiaT10 => frame[..3].copy_from_slice(&[0x55, 0x10, 0x01]),
    }
    frame
}

/// Read-only queries to try, in order, for one row.
///
/// The Actions / C-Media K03S entries answer different documented status
/// queries depending on their firmware (55 10 01, 55 65 01 or 55 65 00 00).
/// All three are read-only battery/status queries; none is a wake, LED, EQ or
/// configuration command. Other kinds keep their single documented query.
pub fn build_queries(kind: AudioKind) -> Vec<Vec<u8>> {
    let mut queries = vec![build_query(kind)];
    if matches!(kind, AudioKind::XiberiaK03s) {
        let mut status = vec![0u8; 64];
        status[..3].copy_from_slice(&[0x55, 0x65, 0x01]);
        let mut legacy = vec![0u8; 64];
        legacy[..4].copy_from_slice(&[0x55, 0x65, 0x00, 0x00]);
        queries.push(status);
        queries.push(legacy);
    }
    queries
}

fn parse_55_65(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    // Accept an optional leading report-id byte (0x55 before 65, or 0x00 before 55 65).
    let offset = if buf[0] == 0x55 && buf.len() >= 5 && buf[1] == 0x65 {
        1
    } else if buf[0] == 0x00 && buf.len() >= 6 && buf[1] == 0x55 && buf[2] == 0x65 {
        2
    } else if buf[0] == 0x65 {
        0
    } else {
        return Err(Error::unexpected(format!(
            "not a 55 65 headset frame (first bytes {:02X} {:02X})",
            buf[0],
            buf.get(1).copied().unwrap_or(0)
        )));
    };
    let level = buf[offset + 1];
    let state = buf[offset + 2];
    if state == 0x1A {
        return Err(Error::no_reading("headset reports asleep (state 0x1A)"));
    }
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = match state {
        0x02 => Some(false),
        0x03 | 0x04 => Some(true),
        _ => None,
    };
    let note = format!("55 65 headset frame: level {}%, state 0x{:02X}", level, state);
    Ok(Reading::new(level, charging, note))
}

fn parse_audio_mc(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 9 {
        return Err(Error::short(buf.len(), 9));
    }
    let base = if buf[0] == 0x55 && buf.len() >= 10 && buf[1] == 0xAA {
        1
    } else if buf[0] == 0x00 && buf.len() >= 11 && buf[1] == 0x55 && buf[2] == 0xAA {
        2
    } else if buf[0] == 0xAA {
        0
    } else {
        return Err(Error::unexpected(format!(
            "not a 55 AA headset frame (first bytes {:02X} {:02X})",
            buf[0],
            buf.get(1).copied().unwrap_or(0)
        )));
    };
    if base + 9 > buf.len() {
        return Err(Error::short(buf.len(), base + 9));
    }
    let d = &buf[base..];
    if d[1] != 0x01 || (d[5] != 0x01 && d[5] != 0x04) || (d[6] != 0x0B && d[6] != 0x22) {
        return Err(Error::unexpected("not an MC headset battery answer"));
    }
    let body_len = d[3] as usize;
    if body_len < 2 || base + 7 + body_len > buf.len() {
        return Err(Error::short(buf.len(), base + 7 + body_len.max(2)));
    }
    let body0 = d[7];
    let body1 = d[8];
    if body0 == 0 {
        return Err(Error::no_reading("headset reports asleep (body0=0)"));
    }
    let level = body1 & 0x7F;
    if level == 0 || level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = Some(body1 & 0x80 != 0);
    let note = format!("55 AA MC headset frame: level {}%, {}, body0=0x{:02X}", level, if charging == Some(true) && level >= 100 { "full" } else if charging == Some(true) { "charging" } else { "discharging" }, body0);
    Ok(Reading::new(level, charging, note))
}

fn parse_k03s(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    // Fallback status queries of the Actions / C-Media K03S family answer
    // 55 65 <percent> <state> (55 65 01) or 55 65 00 <percent> (55 65 00 00).
    if buf[0] == 0x55 && buf[1] == 0x65 {
        if buf[2] == 0x00 {
            let percent = buf[3];
            if percent == 0 || percent > 100 {
                return Err(Error::OutOfRange(percent as i64));
            }
            return Ok(Reading::without_charge(
                percent,
                format!("XIBERIA 55 65 00 status: level {percent}% (charge unknown)"),
            ));
        }
        return parse_55_65(buf);
    }
    if buf[0] != 0x55 || buf[1] != 0x10 {
        return Err(Error::unexpected(format!(
            "not a K03S status frame (first bytes {:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    if buf.len() < 5 {
        return Err(Error::short(buf.len(), 5));
    }
    if buf[2] == 0x09 {
        let percent = buf[4] & 0x7F;
        if percent > 100 {
            return Err(Error::OutOfRange(percent as i64));
        }
        return Ok(Reading::new(percent, None, format!("K03S 55 10 09 frame: level {}%", percent)));
    }
    if buf[2] != 0x01 || buf.len() < 15 {
        return Err(Error::unexpected("not a K03S 55 10 01 status answer"));
    }
    if buf[4] > 2 || buf[13] > 1 || buf[14] > 0x10 {
        return Err(Error::unexpected("K03S status header is out of its documented range"));
    }
    let percent = buf[7] & 0x7F;
    if percent > 100 {
        return Err(Error::OutOfRange(percent as i64));
    }
    if buf[4] == 0 {
        return Err(Error::no_reading("K03S reports offline (buf[4]=0)"));
    }
    Ok(Reading::new(percent, None, format!("K03S 55 10 01 status: level {}% (charge unknown)", percent)))
}

/// 36F9:C001 BLK layout (55 65 01 -> 55 65 <percent> <state>).
///
/// 0x02 = discharging (1..100), 0x04 = full (must be 100), 0x1A = asleep/off,
/// 0x00/0x03 = external power/charging with no trustworthy percentage (a zero
/// level is rejected as an echo/placeholder).
fn parse_k03s_blk(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    if buf[0] != 0x55 || buf[1] != 0x65 {
        return Err(Error::unexpected(format!(
            "not a 55 65 K03S frame (first bytes {:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    let level = buf[2];
    let state = buf[3];
    match state {
        0x02 => {
            if level == 0 || level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            Ok(Reading::new(
                level,
                Some(false),
                format!("K03S BLK status: level {level}% discharging"),
            ))
        }
        0x04 => {
            if level != 100 {
                return Err(Error::unexpected(
                    "K03S full reply must carry level 100",
                ));
            }
            Ok(Reading::new(100, Some(true), "K03S BLK status: full 100%".to_string()))
        }
        0x1A => Err(Error::no_reading("K03S reports asleep/off (state 0x1A)")),
        0x00 | 0x03 => {
            if level == 0 {
                return Err(Error::no_reading(format!(
                    "K03S reports external power with a zero/echo level byte (state 0x{state:02X})"
                )));
            }
            Ok(Reading::on_power(format!(
                "K03S BLK status: external power (state 0x{state:02X}, no percentage)"
            )))
        }
        _ => Err(Error::unexpected(format!(
            "K03S BLK status state 0x{state:02X} is not documented"
        ))),
    }
}

fn parse_t10(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 8 {
        return Err(Error::short(buf.len(), 8));
    }
    if buf[0] != 0x55 || buf[1] != 0x10 || buf[2] != 0x01 {
        return Err(Error::unexpected(format!(
            "not a T10 55 10 01 status frame (first bytes {:02X} {:02X} {:02X})",
            buf[0], buf[1], buf[2]
        )));
    }
    match buf[4] {
        0 => Err(Error::no_reading("T10 reports offline (byte 4 = 0)")),
        1 => {
            let level = buf[7] & 0x7F;
            if level > 100 {
                return Err(Error::OutOfRange(i64::from(level)));
            }
            Ok(Reading::without_charge(
                level,
                format!("XIBERIA T10 55 10 01 status: level {level}% (charge unknown)"),
            ))
        }
        2 => Err(Error::no_reading("T10 reports wired mode (byte 4 = 2); no trusted wireless percentage")),
        other => Err(Error::unexpected(format!(
            "T10 status byte 4 = 0x{other:02X} is not documented"
        ))),
    }
}

pub fn parse(kind: AudioKind, buf: &[u8]) -> Result<Reading, Error> {
    match kind {
        AudioKind::AudioMc => parse_audio_mc(buf),
        AudioKind::Blk65 => parse_55_65(buf),
        AudioKind::XiberiaK03s => parse_k03s(buf),
        AudioKind::XiberiaK03sBlk => parse_k03s_blk(buf),
        AudioKind::XiberiaT10 => parse_t10(buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_queries_match_the_documented_bytes() {
        assert_eq!(&build_query(AudioKind::AudioMc)[..9], &[0x55, 0xAA, 0x01, 0x00, 0x01, 0x00, 0x01, 0x0B, 0x00]);
        assert_eq!(&build_query(AudioKind::Blk65)[..3], &[0x55, 0x65, 0x01]);
        assert_eq!(&build_query(AudioKind::XiberiaK03s)[..3], &[0x55, 0x10, 0x01]);
        assert_eq!(&build_query(AudioKind::XiberiaK03sBlk)[..3], &[0x55, 0x65, 0x01]);
        for kind in [AudioKind::AudioMc, AudioKind::Blk65, AudioKind::XiberiaK03s, AudioKind::XiberiaK03sBlk] {
            assert_eq!(build_query(kind).len(), 64);
        }
        // K03S Actions fallbacks are all read-only status frames; no prelude.
        let fallbacks = build_queries(AudioKind::XiberiaK03s);
        assert_eq!(fallbacks.len(), 3);
        assert_eq!(&fallbacks[1][..3], &[0x55, 0x65, 0x01]);
        assert_eq!(&fallbacks[2][..4], &[0x55, 0x65, 0x00, 0x00]);
        assert!(fallbacks.iter().all(|f| f.len() == 64));
        assert_eq!(build_queries(AudioKind::XiberiaK03sBlk).len(), 1);
    }

    fn mc_reply(level: u8, charging: bool, asleep: bool) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x55;
        buf[1] = 0xAA;
        buf[2] = 0x01;
        buf[4] = 2; // body_len
        buf[6] = 0x01;
        buf[7] = 0x0B;
        buf[8] = if asleep { 0 } else { 1 };
        buf[9] = level | if charging { 0x80 } else { 0 };
        buf
    }

    #[test]
    fn the_mc_headset_reply_decodes_level_and_charge() {
        let r = parse(AudioKind::AudioMc, &mc_reply(73, false, false)).unwrap();
        assert_eq!(r.battery, 73);
        assert_eq!(r.charging, Some(false));
        let r = parse(AudioKind::AudioMc, &mc_reply(73, true, false)).unwrap();
        assert_eq!(r.charging, Some(true));
        assert!(parse(AudioKind::AudioMc, &mc_reply(0, false, true)).is_err());
        assert!(parse(AudioKind::AudioMc, &mc_reply(101, false, false)).is_err());
    }

    #[test]
    fn the_55_65_frame_handles_report_id_prefix_and_states() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x55;
        buf[1] = 0x65;
        buf[2] = 55;
        buf[3] = 0x03;
        let r = parse(AudioKind::Blk65, &buf).unwrap();
        assert_eq!(r.battery, 55);
        assert_eq!(r.charging, Some(true));
        buf[3] = 0x04;
        let r = parse(AudioKind::Blk65, &buf).unwrap();
        assert_eq!(r.charging, Some(true));
        buf[3] = 0x02;
        assert_eq!(parse(AudioKind::Blk65, &buf).unwrap().charging, Some(false));
        buf[3] = 0x1A;
        assert!(parse(AudioKind::Blk65, &buf).is_err());
        // 0x00 0x55 0x65 prefix
        let mut pref = vec![0u8; 64];
        pref[1] = 0x55;
        pref[2] = 0x65;
        pref[3] = 44;
        pref[4] = 0x02;
        assert_eq!(parse(AudioKind::Blk65, &pref).unwrap().battery, 44);
    }

    #[test]
    fn the_k03s_reply_decodes_from_the_documented_offset() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x55;
        buf[1] = 0x10;
        buf[2] = 0x01;
        buf[4] = 1;
        buf[7] = 86;
        buf[13] = 0;
        buf[14] = 0;
        let r = parse(AudioKind::XiberiaK03s, &buf).unwrap();
        assert_eq!(r.battery, 86);
        buf[4] = 0;
        assert!(parse(AudioKind::XiberiaK03s, &buf).is_err());
        let mut v09 = vec![0u8; 16];
        v09[0] = 0x55;
        v09[1] = 0x10;
        v09[2] = 0x09;
        v09[4] = 92;
        assert_eq!(parse(AudioKind::XiberiaK03s, &v09).unwrap().battery, 92);
    }

    #[test]
    fn k03s_c001_blk_reply_states_are_strict_and_external_power_has_no_level() {
        let mut buf = vec![0u8; 64];
        buf[..4].copy_from_slice(&[0x55, 0x65, 79, 0x02]);
        let r = parse(AudioKind::XiberiaK03sBlk, &buf).unwrap();
        assert_eq!((r.battery, r.charging), (79, Some(false)));
        buf[2] = 100;
        buf[3] = 0x04;
        let r = parse(AudioKind::XiberiaK03sBlk, &buf).unwrap();
        assert_eq!((r.battery, r.charging), (100, Some(true)));
        buf[2] = 79;
        assert!(parse(AudioKind::XiberiaK03sBlk, &buf).is_err(), "full state must be 100");
        buf[3] = 0x1A;
        assert!(parse(AudioKind::XiberiaK03sBlk, &buf).is_err());
        // 0x03/0x00 = external power: reported as charge-on-power without a level.
        for state in [0x03, 0x00] {
            buf[3] = state;
            let r = parse(AudioKind::XiberiaK03sBlk, &buf).unwrap();
            assert!(r.on_power);
            assert_eq!(r.charging, Some(true));
        }
        buf[3] = 0x00;
        buf[2] = 0;
        assert!(parse(AudioKind::XiberiaK03sBlk, &buf).is_err(), "zero/echo frame is not power");
        buf[2] = 101;
        buf[3] = 0x02;
        assert!(parse(AudioKind::XiberiaK03sBlk, &buf).is_err());
        let mut wrong = buf.clone();
        wrong[0] = 0x10;
        assert!(parse(AudioKind::XiberiaK03sBlk, &wrong).is_err());
    }

    #[test]
    fn k03s_f016_actions_fallbacks_parse_their_documented_shapes() {
        // 55 65 00 <percent> reply to 55 65 00 00.
        let mut legacy = vec![0u8; 64];
        legacy[..4].copy_from_slice(&[0x55, 0x65, 0x00, 64]);
        let r = parse(AudioKind::XiberiaK03s, &legacy).unwrap();
        assert_eq!((r.battery, r.charging), (64, None));
        // 55 65 <percent> <state> reply to 55 65 01.
        let mut blk = vec![0u8; 64];
        blk[..4].copy_from_slice(&[0x55, 0x65, 82, 0x02]);
        let r = parse(AudioKind::XiberiaK03s, &blk).unwrap();
        assert_eq!((r.battery, r.charging), (82, Some(false)));
        blk[3] = 0x1A;
        assert!(parse(AudioKind::XiberiaK03s, &blk).is_err());
        legacy[3] = 101;
        assert!(parse(AudioKind::XiberiaK03s, &legacy).is_err());
        legacy[3] = 0;
        assert!(parse(AudioKind::XiberiaK03s, &legacy).is_err());
    }

    #[test]
    fn xiberia_k06s_and_t10_rows_and_t10_status_are_covered() {
        assert!(ROWS.iter().any(|r| r.vid == "36F9" && r.pid == "F002" && r.kind == AudioKind::XiberiaK03s));
        let t10 = ROWS
            .iter()
            .find(|r| r.vid == "36F9" && r.pid == "F001")
            .expect("T10 row");
        assert_eq!(t10.kind, AudioKind::XiberiaT10);
        assert_eq!(&build_query(AudioKind::XiberiaT10)[..3], &[0x55, 0x10, 0x01]);
        assert_eq!(build_queries(AudioKind::XiberiaT10).len(), 1);

        let mut buf = vec![0u8; 64];
        buf[..3].copy_from_slice(&[0x55, 0x10, 0x01]);
        buf[4] = 1;
        buf[7] = 89;
        let reading = parse(AudioKind::XiberiaT10, &buf).expect("T10 89%");
        assert_eq!((reading.battery, reading.charging), (89, None));
        buf[4] = 0;
        assert!(parse(AudioKind::XiberiaT10, &buf).is_err(), "offline state");
        buf[4] = 2;
        assert!(parse(AudioKind::XiberiaT10, &buf).is_err(), "wired state is not a wireless level");
        buf[4] = 1;
        buf[7] = 0x80 | 42;
        assert_eq!(parse(AudioKind::XiberiaT10, &buf).unwrap().battery, 42);

        // K06S shares the K03S Actions family: the legacy 55 65 00 <pct> reply.
        let mut legacy = vec![0u8; 64];
        legacy[..4].copy_from_slice(&[0x55, 0x65, 0x00, 64]);
        assert_eq!(parse(AudioKind::XiberiaK03s, &legacy).unwrap().battery, 64);
    }
}
