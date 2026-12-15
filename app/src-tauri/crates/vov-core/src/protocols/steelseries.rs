//! SteelSeries 2.4G receivers/mice — A-tier single-step 64-byte output queries.
//!
//! Fact source: docs/research/protocol-expand-2026-12-15.md §3 (FAM_STEELSERIES),
//! cross-checked against Octans engine/family_request.c, BatteryHub's
//! steelseries.cpp / steelseries_elite.cpp, BatterySenti's steelseries_mouse.py
//! and Voltide's SteelSeriesNovaProvider.cs. All requests are battery-status
//! queries; there is no checksum and no write to device settings.
//!
//! Only the exact-PID A-tier rows are registered here (15 rows / 6 variants).
//! The two 1038:FFFF wildcard rows (NOVA7, AEROX) are deliberately absent: they
//! share the same HID keys and can only be told apart by query/reply, so they
//! need their own separation strategy. The C-tier two-step variants
//! (VAR_SS_APEX_PRO, VAR_SS_PRO_WIRELESS, VAR_SS_ARCTIS7 on 12AD) and the
//! B-tier special branches (ARCTIS1, ARCTIS7 1260/1252, ARCTIS9) are follow-ups.

use super::{Error, Reading};

pub const ID: &str = "steelseries";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Rival3,
    NovaPro,
    NovaElite,
    GameBuds,
    Nova5,
    Arctis7Plus,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    /// Octans `mi`: `None` = any interface (-1), `Some(n)` = that interface only.
    pub interface: Option<u8>,
    pub kind: &'static str,
    pub name: &'static str,
    pub variant: Variant,
}

pub const ROWS: &[Row] = &[
    // Rival 3 Wireless / Rival 3 Wireless Gen 2 — 00 AA 01.
    Row { vid: 0x1038, pid: 0x1830, page: 0xFFC0, usage: 0x0000, interface: None, kind: "mouse", name: "SteelSeries Rival 3 Wireless", variant: Variant::Rival3 },
    Row { vid: 0x1038, pid: 0x1872, page: 0xFFC0, usage: 0x0000, interface: None, kind: "mouse", name: "SteelSeries Rival 3 Gen 2", variant: Variant::Rival3 },
    // Arctis Nova Pro / Nova Pro X base stations — 06 B0.
    Row { vid: 0x1038, pid: 0x12E0, page: 0xFFC0, usage: 0x0000, interface: None, kind: "headset", name: "SteelSeries Arctis Nova Pro", variant: Variant::NovaPro },
    Row { vid: 0x1038, pid: 0x12E5, page: 0xFFC0, usage: 0x0000, interface: None, kind: "headset", name: "SteelSeries Arctis Nova Pro", variant: Variant::NovaPro },
    // Arctis Nova Elite base station — 01 B0, interface 3.
    Row { vid: 0x1038, pid: 0x2244, page: 0xFFC0, usage: 0x0000, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova Elite", variant: Variant::NovaElite },
    // Arctis GameBuds / GameBuds X — 00 B0. Octans calls them earbuds; VOV's
    // icon/type set only has headset for audio wearables, so they are headsets.
    Row { vid: 0x1038, pid: 0x230A, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis GameBuds", variant: Variant::GameBuds },
    Row { vid: 0x1038, pid: 0x2317, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis GameBuds X", variant: Variant::GameBuds },
    // Arctis Nova 5 / 5X / 3P / 3X — 00 B0, different reply layout from Nova 7.
    Row { vid: 0x1038, pid: 0x2232, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova 5", variant: Variant::Nova5 },
    Row { vid: 0x1038, pid: 0x2253, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova 5X", variant: Variant::Nova5 },
    Row { vid: 0x1038, pid: 0x2269, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova 3P", variant: Variant::Nova5 },
    Row { vid: 0x1038, pid: 0x226D, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova 3X", variant: Variant::Nova5 },
    // Arctis 7+ / 7+ PS5 / 7+ Xbox / 7+ Destiny — 00 B0, 25% steps.
    Row { vid: 0x1038, pid: 0x220E, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7+", variant: Variant::Arctis7Plus },
    Row { vid: 0x1038, pid: 0x2212, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7+ PS5", variant: Variant::Arctis7Plus },
    Row { vid: 0x1038, pid: 0x2216, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7+ Xbox", variant: Variant::Arctis7Plus },
    Row { vid: 0x1038, pid: 0x2236, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7+ Destiny", variant: Variant::Arctis7Plus },
];

/// Exact VID:PID/page match, with Octans' wildcard rules: usage 0 matches any
/// usage, and a `None` interface matches any interface number.
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, interface: Option<u8>) -> bool {
    row.vid == vid
        && row.pid == pid
        && row.page == page
        && (row.usage == 0 || row.usage == usage)
        && row.interface.map_or(true, |want| interface == Some(want))
}

pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16, interface: Option<u8>) -> Option<&'static Row> {
    ROWS.iter().find(|row| row_matches(row, vid, pid, page, usage, interface))
}

/// Build the fixed read-only status query padded to the collection's output
/// report length (the Octans rule: output_len if <=128, else 64).
pub fn request(variant: Variant, output_len: usize) -> Vec<u8> {
    let len = if output_len <= 128 { output_len } else { 64 }.max(64);
    let mut frame = vec![0u8; len];
    match variant {
        Variant::Rival3 => {
            frame[1] = 0xAA;
            frame[2] = 0x01;
        }
        Variant::NovaPro => {
            frame[0] = 0x06;
            frame[1] = 0xB0;
        }
        Variant::NovaElite => {
            frame[0] = 0x01;
            frame[1] = 0xB0;
        }
        Variant::GameBuds | Variant::Nova5 | Variant::Arctis7Plus => {
            frame[1] = 0xB0;
        }
    }
    frame
}

/// Replies may carry a leading report id 0 in front of the command byte.
fn strip_report_id_zero<'a>(buf: &'a [u8], min_len: usize, command: u8) -> &'a [u8] {
    if buf.len() >= min_len && buf[0] == 0x00 && buf[1] == command {
        &buf[1..]
    } else {
        buf
    }
}

fn parse_rival3(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 3 {
        return Err(Error::short(buf.len(), 3));
    }
    let d = strip_report_id_zero(buf, 5, 0xAA);
    if d.len() >= 4 && d[0] == 0xAA && d[1] <= 100 {
        let charging = d[3] != 0;
        return Ok(Reading::new(
            d[1],
            Some(charging),
            format!("SteelSeries RIVAL3: level {}% at byte 1, charge byte 0x{:02X}", d[1], d[3]),
        ));
    }
    if buf.len() == 3 && buf[0] <= 100 {
        let charging = buf[2] != 0;
        return Ok(Reading::new(
            buf[0],
            Some(charging),
            format!("SteelSeries RIVAL3 short reply: level {}% at byte 0, charge byte 0x{:02X}", buf[0], buf[2]),
        ));
    }
    Err(Error::unexpected(format!(
        "not a SteelSeries RIVAL3 battery frame ({:02X} {:02X})",
        buf[0], buf.get(1).copied().unwrap_or(0)
    )))
}

fn parse_nova_pro(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 16 {
        return Err(Error::short(buf.len(), 16));
    }
    if buf[0] != 0x06 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries NOVA PRO reply (byte 0 = 0x{:02X})", buf[0]
        )));
    }
    if buf[15] == 0x01 {
        return Err(Error::no_reading("SteelSeries NOVA PRO headset is off (status 0x01)".to_string()));
    }
    if buf[6] > 8 {
        return Err(Error::OutOfRange(buf[6] as i64));
    }
    // 8-step scale; round_div(step * 100, 8) == (step * 100 + 4) / 8.
    let pct = ((u16::from(buf[6]) * 100 + 4) / 8) as u8;
    let charging = buf[15] == 0x02;
    Ok(Reading::new(
        pct,
        Some(charging),
        format!(
            "SteelSeries NOVA PRO: level step {}/8 -> {}%, status 0x{:02X} at byte 15",
            buf[6], pct, buf[15]
        ),
    ))
}

fn parse_nova_elite(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 16 {
        return Err(Error::short(buf.len(), 16));
    }
    if buf[0] != 0x01 || buf[1] != 0xB0 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries NOVA ELITE reply ({:02X} {:02X})", buf[0], buf[1]
        )));
    }
    if buf[14] == 0x01 {
        return Err(Error::no_reading("SteelSeries NOVA ELITE headset is off (power 0x01)".to_string()));
    }
    if buf[6] > 100 {
        return Err(Error::OutOfRange(buf[6] as i64));
    }
    let charging = buf[15] == 0x02;
    Ok(Reading::new(
        buf[6],
        Some(charging),
        format!(
            "SteelSeries NOVA ELITE: level {}% at byte 6, power 0x{:02X}, charge 0x{:02X}",
            buf[6], buf[14], buf[15]
        ),
    ))
}

fn parse_gamebuds(buf: &[u8]) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 8, 0xB0);
    if d.len() < 7 || d[0] != 0xB0 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries GAMEBUDS reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    let left_active = d[3] == 0x03 && d[5] <= 100;
    let right_active = d[4] == 0x03 && d[6] <= 100;
    if !left_active && !right_active {
        return Err(Error::no_reading("SteelSeries GAMEBUDS: neither bud is active".to_string()));
    }
    let pct = match (left_active, right_active) {
        (true, true) => d[5].min(d[6]),
        (true, false) => d[5],
        (false, true) => d[6],
        (false, false) => unreachable!(),
    };
    // The documented GAMEBUDS layout has no charging field: leave it unknown.
    Ok(Reading::new(
        pct,
        None,
        format!(
            "SteelSeries GAMEBUDS: level {}% (left active={}, right active={}); charge unknown",
            pct, left_active, right_active
        ),
    ))
}

fn parse_nova5(buf: &[u8]) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 6, 0xB0);
    if d.len() < 5 || d[0] != 0xB0 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries NOVA5 reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    if d[1] == 0x02 {
        return Err(Error::no_reading("SteelSeries NOVA5 link byte 0x02 reports offline".to_string()));
    }
    if d[3] > 100 {
        return Err(Error::OutOfRange(d[3] as i64));
    }
    let charging = d[4] == 0x01;
    Ok(Reading::new(
        d[3],
        Some(charging),
        format!(
            "SteelSeries NOVA5: level {}% at byte 3, link 0x{:02X}, charge 0x{:02X} at byte 4",
            d[3], d[1], d[4]
        ),
    ))
}

fn parse_arctis7_plus(buf: &[u8]) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 5, 0xB0);
    if d.len() < 4 || d[0] != 0xB0 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries ARCTIS7+ reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    if d[1] == 0x01 {
        return Err(Error::no_reading("SteelSeries ARCTIS7+ link byte 0x01 reports offline".to_string()));
    }
    if d[2] > 4 {
        return Err(Error::OutOfRange(d[2] as i64));
    }
    let pct = d[2] * 25;
    let charging = d[3] == 0x01;
    Ok(Reading::new(
        pct,
        Some(charging),
        format!(
            "SteelSeries ARCTIS7+: level step {}/4 -> {}% (25% steps), charge 0x{:02X}",
            d[2], pct, d[3]
        ),
    ))
}

pub fn parse(variant: Variant, buf: &[u8]) -> Result<Reading, Error> {
    match variant {
        Variant::Rival3 => parse_rival3(buf),
        Variant::NovaPro => parse_nova_pro(buf),
        Variant::NovaElite => parse_nova_elite(buf),
        Variant::GameBuds => parse_gamebuds(buf),
        Variant::Nova5 => parse_nova5(buf),
        Variant::Arctis7Plus => parse_arctis7_plus(buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u16) -> &'static Row {
        ROWS.iter().find(|r| r.pid == pid).expect("row")
    }

    #[test]
    fn requests_follow_the_documented_prefixes_and_length_rule() {
        let cases: [(Variant, &[u8]); 6] = [
            (Variant::Rival3, &[0x00, 0xAA, 0x01]),
            (Variant::NovaPro, &[0x06, 0xB0]),
            (Variant::NovaElite, &[0x01, 0xB0]),
            (Variant::GameBuds, &[0x00, 0xB0]),
            (Variant::Nova5, &[0x00, 0xB0]),
            (Variant::Arctis7Plus, &[0x00, 0xB0]),
        ];
        for (variant, prefix) in cases {
            let frame = request(variant, 64);
            assert_eq!(frame.len(), 64);
            assert_eq!(&frame[..prefix.len()], prefix, "{variant:?}");
            assert!(frame[prefix.len()..].iter().all(|b| *b == 0), "{variant:?} padding");
            assert_eq!(request(variant, 65).len(), 65);
            assert_eq!(request(variant, 200).len(), 64, "{variant:?} overflow rule");
            assert_eq!(request(variant, 32).len(), 64, "{variant:?} minimum");
        }
    }

    #[test]
    fn rival3_decodes_echoed_and_short_replies() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xAA; buf[2] = 64; buf[4] = 0x01;
        let reading = parse(Variant::Rival3, &buf).unwrap();
        assert_eq!(reading.battery, 64);
        assert_eq!(reading.charging, Some(true));
        buf[4] = 0x00;
        assert_eq!(parse(Variant::Rival3, &buf).unwrap().charging, Some(false));

        // 3-byte reply without report id: percent at [0], charge at [2].
        assert_eq!(parse(Variant::Rival3, &[55, 0, 1]).unwrap().battery, 55);
        assert_eq!(parse(Variant::Rival3, &[55, 0, 1]).unwrap().charging, Some(true));
        assert_eq!(parse(Variant::Rival3, &[55, 0, 0]).unwrap().charging, Some(false));

        assert!(parse(Variant::Rival3, &[0u8; 2]).is_err());
        assert!(parse(Variant::Rival3, &[0xAB, 64, 0, 1]).is_err());
        assert!(parse(Variant::Rival3, &[101, 0, 1]).is_err());
        let mut high = vec![0u8; 64];
        high[0] = 0xAA; high[1] = 101; high[3] = 1;
        assert!(parse(Variant::Rival3, &high).is_err());
    }

    #[test]
    fn nova_pro_uses_the_eight_step_scale_and_rejects_offline() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x06; buf[1] = 0xB0; buf[6] = 4; buf[15] = 0x08;
        let reading = parse(Variant::NovaPro, &buf).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(false));
        buf[15] = 0x02;
        assert_eq!(parse(Variant::NovaPro, &buf).unwrap().charging, Some(true));
        let mut rounded = [0u8; 16];
        rounded[0] = 0x06;
        for (step, expected) in [(0u8, 0u8), (1, 13), (2, 25), (3, 38), (4, 50), (5, 63), (6, 75), (7, 88), (8, 100)] {
            rounded[6] = step; rounded[15] = 0x08;
            assert_eq!(parse(Variant::NovaPro, &rounded).unwrap().battery, expected, "step {step}");
        }
        rounded[6] = 9;
        assert!(parse(Variant::NovaPro, &rounded).is_err());
        rounded[6] = 4; rounded[15] = 0x01;
        assert!(parse(Variant::NovaPro, &rounded).is_err(), "offline");
        assert!(parse(Variant::NovaPro, &rounded[..15]).is_err(), "needs 16 bytes");
        let mut leading_zero = rounded;
        leading_zero[0] = 0x00; leading_zero[1] = 0xB0; leading_zero[15] = 0x08;
        assert!(parse(Variant::NovaPro, &leading_zero).is_err(), "Nova Pro does not strip a leading zero");
    }

    #[test]
    fn nova_elite_decodes_percent_and_power_status() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x01; buf[1] = 0xB0; buf[6] = 77; buf[14] = 0x02; buf[15] = 0x02;
        let reading = parse(Variant::NovaElite, &buf).unwrap();
        assert_eq!(reading.battery, 77);
        assert_eq!(reading.charging, Some(true));
        buf[15] = 0x00;
        assert_eq!(parse(Variant::NovaElite, &buf).unwrap().charging, Some(false));
        buf[6] = 101;
        assert!(parse(Variant::NovaElite, &buf).is_err());
        buf[6] = 77; buf[14] = 0x01;
        assert!(parse(Variant::NovaElite, &buf).is_err());
        buf[14] = 0x02; buf[1] = 0x00;
        assert!(parse(Variant::NovaElite, &buf).is_err());
        assert!(parse(Variant::NovaElite, &buf[..15]).is_err());
    }

    #[test]
    fn gamebuds_takes_the_lowest_active_bud_and_has_no_charge_bit() {
        let mut buf = vec![0u8; 64];
        // With the leading report id 0: [1]=B0, [4]/[5]=bud status, [6]/[7]=levels.
        buf[0] = 0x00; buf[1] = 0xB0; buf[4] = 0x03; buf[5] = 0x03; buf[6] = 80; buf[7] = 60;
        let reading = parse(Variant::GameBuds, &buf).unwrap();
        assert_eq!(reading.battery, 60);
        assert_eq!(reading.charging, None);
        buf[5] = 0x00;
        assert_eq!(parse(Variant::GameBuds, &buf).unwrap().battery, 80);
        assert_eq!(parse(Variant::GameBuds, &buf).unwrap().charging, None);
        buf[4] = 0x00; buf[5] = 0x03;
        assert_eq!(parse(Variant::GameBuds, &buf).unwrap().battery, 60);
        buf[5] = 0x00;
        assert!(parse(Variant::GameBuds, &buf).is_err(), "neither bud active");
        buf[4] = 0x03; buf[6] = 101;
        assert!(parse(Variant::GameBuds, &buf).is_err(), "level above 100 is not active");

        let mut raw = vec![0u8; 7];
        raw[0] = 0xB0; raw[3] = 0x03; raw[4] = 0x03; raw[5] = 44; raw[6] = 71;
        assert_eq!(parse(Variant::GameBuds, &raw).unwrap().battery, 44);
        // Fewer than 8 bytes with a leading 0 are not treated as a stripped frame.
        let short = [0x00, 0xB0, 0x00, 0x03, 0x00, 33, 0x00];
        assert!(parse(Variant::GameBuds, &short).is_err());
    }

    #[test]
    fn nova5_checks_link_byte_level_and_charge() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xB0; buf[2] = 0x03; buf[4] = 71; buf[5] = 0x01;
        let reading = parse(Variant::Nova5, &buf).unwrap();
        assert_eq!(reading.battery, 71);
        assert_eq!(reading.charging, Some(true));
        buf[5] = 0x00;
        assert_eq!(parse(Variant::Nova5, &buf).unwrap().charging, Some(false));
        buf[2] = 0x02;
        assert!(parse(Variant::Nova5, &buf).is_err(), "link offline");
        buf[2] = 0x03; buf[4] = 101;
        assert!(parse(Variant::Nova5, &buf).is_err());
        let raw = [0xB0, 0x03, 0x00, 71, 0x01];
        let reading = parse(Variant::Nova5, &raw).unwrap();
        assert_eq!(reading.battery, 71);
        assert_eq!(reading.charging, Some(true));
        let too_short = [0x00, 0xB0, 0x03, 0x00, 71];
        assert!(parse(Variant::Nova5, &too_short).is_err());
    }

    #[test]
    fn arctis7_plus_uses_quarter_steps_and_charge_byte() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xB0; buf[2] = 0x03; buf[3] = 2; buf[4] = 0x01;
        let reading = parse(Variant::Arctis7Plus, &buf).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(true));
        for (step, pct) in [(0u8, 0u8), (1, 25), (2, 50), (3, 75), (4, 100)] {
            buf[3] = step;
            assert_eq!(parse(Variant::Arctis7Plus, &buf).unwrap().battery, pct);
        }
        buf[3] = 5;
        assert!(parse(Variant::Arctis7Plus, &buf).is_err());
        buf[3] = 2; buf[2] = 0x01;
        assert!(parse(Variant::Arctis7Plus, &buf).is_err(), "link byte 01 = offline");
        buf[2] = 0x03; buf[4] = 0x00;
        assert_eq!(parse(Variant::Arctis7Plus, &buf).unwrap().charging, Some(false));
    }

    #[test]
    fn exact_rows_cover_the_fifteen_non_wildcard_a_tier_lines() {
        assert_eq!(ROWS.len(), 15);
        assert!(ROWS.iter().all(|r| r.vid == 0x1038 && r.page == 0xFFC0 && r.pid != 0xFFFF));
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::Rival3).count(), 2);
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::Nova5).count(), 4);
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::Arctis7Plus).count(), 4);
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::NovaPro).count(), 2);
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::NovaElite).count(), 1);
        assert_eq!(ROWS.iter().filter(|r| r.variant == Variant::GameBuds).count(), 2);
        assert_eq!(row(0x1830).name, "SteelSeries Rival 3 Wireless");
        assert_eq!(row(0x1872).name, "SteelSeries Rival 3 Gen 2");
        assert_eq!(row(0x230A).kind, "headset");
        assert_eq!(row(0x230A).name, "SteelSeries Arctis GameBuds");
        assert_eq!(row(0x2317).name, "SteelSeries Arctis GameBuds X");
        assert!(ROWS.iter().all(|r| r.name.chars().count() <= 32), "names must fit the device schema");
        assert!(ROWS.iter().all(|r| matches!(r.kind, "mouse" | "headset")));
        let mut pids: Vec<u16> = ROWS.iter().map(|r| r.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), ROWS.len(), "duplicate PID rows");
    }

    #[test]
    fn matching_keeps_the_interface_rule_and_rejects_the_wildcard_pid() {
        assert!(row_for(0x1038, 0x2232, 0xFFC0, 0x0001, Some(3)).is_some());
        assert!(row_for(0x1038, 0x2232, 0xFFC0, 0x0001, Some(2)).is_none());
        assert!(row_for(0x1038, 0x2232, 0xFFC0, 0x0001, None).is_none());
        assert!(row_for(0x1038, 0x220E, 0xFFC0, 0x0001, Some(3)).is_some());
        // Nova Elite has usage 0x0000 (any usage) but still requires interface 3.
        assert!(row_for(0x1038, 0x2244, 0xFFC0, 0x0001, Some(3)).is_some());
        assert!(row_for(0x1038, 0x2244, 0xFFC0, 0x0000, Some(3)).is_some());
        assert!(row_for(0x1038, 0x2244, 0xFFC0, 0x0001, Some(2)).is_none());
        // Rival 3 Wireless and Nova Pro do not constrain the interface.
        assert!(row_for(0x1038, 0x1830, 0xFFC0, 0x0000, None).is_some());
        assert!(row_for(0x1038, 0x1830, 0xFFC0, 0x0007, Some(1)).is_some());
        assert!(row_for(0x1038, 0x12E0, 0xFFC0, 0x0001, Some(4)).is_some());
        // Exact PIDs only: the two 1038:FFFF wildcard rows are deliberately absent.
        assert!(row_for(0x1038, 0xFFFF, 0xFFC0, 0x0000, Some(3)).is_none());
        assert!(row_for(0x1038, 0x12E1, 0xFFC0, 0x0000, None).is_none());
    }
}
