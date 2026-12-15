//! Razer wireless headset battery protocols (VID 0x1532).
//!
//! Two independent headset transports are covered here:
//!
//! * PA: the newer Razer headset vendor protocol (BlackShark V2 Pro 2023
//!   0x0555/0x0556, Barracuda Pro 0x053A, Barracuda X 2022 0x0536 and the
//!   BlackShark Wireless 0x0583). 64-byte output/input reports on
//!   FF00:0000 (or FF14:0000), report id 0x02 and markers 'P','A' out /
//!   'P','I' back. A remote-mode frame (0x07 / 0xE1) wakes the radio, then
//!   command 0x21 returns the percentage and 0x2A the charger flag.
//!   Battery: reply byte [cmd_off+3], 0..=100; charge: non-zero means on
//!   the charger. The Barracuda Pro also has a direct USBPcap capture with
//!   report id 0x01 and offsets two bytes earlier (MyFinder barracuda.py
//!   issue #10); both layouts are listed for 0x053A and only a layout the
//!   collection's report descriptor declares is attempted.
//! * BSV2 2020 (BlackShark V2 Pro 2020, 0x0528): 64-byte feature report
//!   0xFF on FF00:0001. Request `FF 0A 00 FD 04 12 F1 02 05` zero padded;
//!   the fresh reply starts `FF 0F 05 FE 12 04 1F 08 05` with power state
//!   at [11], big-endian voltage at [12..14] and the device-reported level
//!   at [14]. The stale `FF 01 00 FE 12 04 1F 08 05` header is never a
//!   reading. States 0x01/0x02/0x03 = on battery (including low / very
//!   low), 0x06 = charge complete, 0x09 = actively charging. During 0x09
//!   the reported level is unreliable (10 -> 80 on plug-in was observed
//!   on hardware) and is hidden, publishing only charging. Other states
//!   keep the fresh level with charging unknown.
//!
//! Fact sources (protocol facts only, independent implementation):
//! * MyFinder `engine/providers/razer.py`, `blackshark.py`,
//!   `blackshark2020.py`, `barracuda.py` and their offline tests;
//! * Octans `engine/prototable.h` (Family 3 Razer) and
//!   `family_request.c` (`octans_proto_build_razer_pa`,
//!   `octans_proto_parse_razer_pa`, `octans_proto_parse_razer_bsv2_2020`);
//! * X-Battery `src/backends/readonly_table.rs` (`RazerPaHeadset`,
//!   `RazerBsV2_2020`).
//!
//! The only frames this module builds are the reversible PA remote on/off
//! handshake plus the read-only battery/charge queries, and the single
//! BSV2 battery query. No setting, lighting, audio or persistence command
//! exists here. BlackShark V3 0x057A is deliberately NOT in the PA table:
//! MyFinder user diagnostics (#198) and its `razer_blackshark_v3` fixture
//! show 0x057A/0x0576/0x0579/0x101B use FF14:0001 with a different 60 00
//! protocol; Octans/X-Battery list 0x057A at FF14:0000, which that
//! hardware does not expose.

use super::{Error, Reading};

pub const VID: u16 = 0x1532;
pub const REPORT_LEN: usize = 64;
pub const ID_PA: &str = "razer-pa";
pub const ID_BSV2: &str = "razer-bsv2";

pub const PA_CMD_BATTERY: u8 = 0x21;
pub const PA_CMD_CHARGE: u8 = 0x2A;
pub const PA_CMD_REMOTE: u8 = 0xE1;
pub const PA_TYPE_REMOTE: u8 = 0x02;
pub const PA_TYPE_QUERY: u8 = 0x03;
pub const BSV2_REPORT_ID: u8 = 0xFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Pa,
    Bsv2,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub name: &'static str,
    pub variant: Variant,
}

/// Exact VID:PID/usage rows with public hardware or diagnostic evidence.
/// No wildcard PID and no other Razer product line.
pub const ROWS: &[Row] = &[
    Row { pid: 0x0555, page: 0xFF00, usage: 0x0000, name: "Razer BlackShark V2 Pro (2023)", variant: Variant::Pa },
    Row { pid: 0x0556, page: 0xFF00, usage: 0x0000, name: "Razer BlackShark V2 Pro (2023)", variant: Variant::Pa },
    Row { pid: 0x053A, page: 0xFF00, usage: 0x0000, name: "Razer Barracuda Pro", variant: Variant::Pa },
    Row { pid: 0x0536, page: 0xFF00, usage: 0x0000, name: "Razer Barracuda X (2022)", variant: Variant::Pa },
    Row { pid: 0x0583, page: 0xFF00, usage: 0x0000, name: "Razer BlackShark Wireless", variant: Variant::Pa },
    Row { pid: 0x0528, page: 0xFF00, usage: 0x0001, name: "Razer BlackShark V2 Pro (2020)", variant: Variant::Bsv2 },
];

/// Exact row lookup (VID is the module's 0x1532 constant).
pub fn row_for(pid: u16, page: u16, usage: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.pid == pid && row.page == page && row.usage == usage)
}

/// True for any PID belonging to this wireless-headset family, used to keep
/// the legacy 90-byte mouse/keyboard probe away from sibling collections.
pub fn is_headset_pid(pid: u16) -> bool {
    ROWS.iter().any(|row| row.pid == pid)
}

pub fn protocol_id(row: &Row) -> &'static str {
    match row.variant {
        Variant::Pa => ID_PA,
        Variant::Bsv2 => ID_BSV2,
    }
}

/// One PA framing layout: report id plus the byte offsets where the request
/// carries 'P','A' and the reply carries its command echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaLayout {
    pub report_id: u8,
    pub marker: usize,
    pub command: usize,
    pub filler: u8,
}

/// BlackShark V2 Pro 2023 / Barracuda X 2022 / Barracuda Pro as listed by Octans
/// and X-Battery: report id 0x02, 'P','A' at [5..7], command echo at [12].
pub const PA_RID2: PaLayout = PaLayout { report_id: 0x02, marker: 5, command: 12, filler: 0x00 };
/// Barracuda Pro As captured from Synapse in MyFinder issue #10: report id
/// 0x01, 'P','A' at [3..5], command echo at [13].
pub const PA_RID1: PaLayout = PaLayout { report_id: 0x01, marker: 3, command: 13, filler: 0x08 };

/// Layouts tried for a PA PID, in preference order. Only 0x053A has two
/// conflicting public layouts; every other row is the common rid-2 layout.
pub fn pa_layouts(pid: u16) -> &'static [PaLayout] {
    match pid {
        0x053A => &[PA_RID1, PA_RID2],
        _ => &[PA_RID2],
    }
}

/// Build one 64-byte PA output frame (report id included at byte 0).
pub fn pa_frame(layout: PaLayout, kind: u8, cmd: u8, arg: u8) -> [u8; REPORT_LEN] {
    let mut f = [0u8; REPORT_LEN];
    f[0] = layout.report_id;
    f[1] = 0x80;
    f[2] = if kind == PA_TYPE_REMOTE { 0x07 } else { 0x08 };
    f[layout.marker] = b'P';
    f[layout.marker + 1] = b'A';
    f[layout.marker + 2] = if kind == PA_TYPE_REMOTE { 0x0E } else { 0x08 };
    f[layout.marker + 3] = layout.filler;
    f[layout.marker + 4] = kind;
    f[layout.marker + 5] = cmd;
    if kind == PA_TYPE_REMOTE {
        f[layout.marker + 6] = arg;
    }
    f
}

/// Reversible remote-mode handshake frame. It is only ever followed by the
/// read-only battery / charger queries and the matching off frame.
pub fn pa_remote_frame(layout: PaLayout, on: bool) -> [u8; REPORT_LEN] {
    pa_frame(layout, PA_TYPE_REMOTE, PA_CMD_REMOTE, u8::from(on))
}

pub fn pa_query_frame(layout: PaLayout, cmd: u8) -> [u8; REPORT_LEN] {
    pa_frame(layout, PA_TYPE_QUERY, cmd, 0)
}

/// Decode one PA reply: the report id must match, the reply must echo the
/// command, carry ACK (0x01) and a non-empty data block (1..=32 bytes).
pub fn parse_pa(buf: &[u8], layout: PaLayout, cmd: u8) -> Result<u8, Error> {
    let need = layout.command + 4;
    if buf.len() < need {
        return Err(Error::short(buf.len(), need));
    }
    if buf[0] != layout.report_id {
        return Err(Error::unexpected(format!(
            "not a Razer PA reply: report id 0x{:02X}, want 0x{:02X}",
            buf[0], layout.report_id
        )));
    }
    if buf[layout.command] != cmd || buf[layout.command + 1] != 0x01 {
        return Err(Error::unexpected(format!(
            "not a Razer PA ACK for command 0x{:02X}", cmd
        )));
    }
    let len = buf[layout.command + 2] as usize;
    if len == 0 || len > 32 || buf.len() < layout.command + 3 + len {
        return Err(Error::unexpected(format!(
            "Razer PA reply length {len} is invalid"
        )));
    }
    Ok(buf[layout.command + 3])
}

/// Battery reply: command 0x21, first data byte is the percentage (0..=100).
pub fn parse_pa_battery(buf: &[u8], layout: PaLayout) -> Result<u8, Error> {
    let value = parse_pa(buf, layout, PA_CMD_BATTERY)?;
    if value > 100 {
        return Err(Error::OutOfRange(i64::from(value)));
    }
    Ok(value)
}

/// Charger reply: command 0x2A, first data byte non-zero means on the charger.
pub fn parse_pa_charge(buf: &[u8], layout: PaLayout) -> Result<bool, Error> {
    Ok(parse_pa(buf, layout, PA_CMD_CHARGE)? != 0)
}

/// The single BSV2 2020 feature-report query, zero padded to 64 bytes.
pub fn bsv2_request() -> [u8; REPORT_LEN] {
    let mut f = [0u8; REPORT_LEN];
    f[..9].copy_from_slice(&[0xFF, 0x0A, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x02, 0x05]);
    f
}

pub const BSV2_FRESH_PREFIX: [u8; 9] = [0xFF, 0x0F, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x08, 0x05];
pub const BSV2_STALE_PREFIX: [u8; 9] = [0xFF, 0x01, 0x00, 0xFE, 0x12, 0x04, 0x1F, 0x08, 0x05];

/// Parse a complete BSV2 2020 feature reply. A fresh reply with state 0x09
/// (actively charging) publishes charging only: the level reported in that
/// state is known to be unreliable.
pub fn parse_bsv2(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 15 {
        return Err(Error::short(buf.len(), 15));
    }
    if buf[..9] == BSV2_STALE_PREFIX {
        return Err(Error::no_reading(
            "Razer BSV2 2020 receiver still holds the stale no-reply header (headset off/out of range)".to_string(),
        ));
    }
    if buf[..9] != BSV2_FRESH_PREFIX {
        return Err(Error::unexpected("not a Razer BSV2 2020 fresh reply"));
    }
    let state = buf[11];
    let voltage = u16::from_be_bytes([buf[12], buf[13]]);
    let raw = buf[14];
    if voltage == 0 {
        return Err(Error::no_reading(format!(
            "Razer BSV2 2020 reports 0 mV (state 0x{state:02X})"
        )));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(i64::from(raw)));
    }
    let charge = match state {
        0x09 => Some(true),
        0x01 | 0x02 | 0x03 | 0x06 => Some(false),
        _ => None,
    };
    if state == 0x09 {
        return Ok(Reading::on_power(format!(
            "Razer BSV2 2020: state 0x09 charging, {voltage} mV, reported level {raw} hidden"
        )));
    }
    Ok(Reading::new(
        raw,
        charge,
        format!("Razer BSV2 2020: state 0x{state:02X}, {voltage} mV, level {raw}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pa_reply(report_id: u8, command: usize, cmd: u8, value: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = report_id;
        r[command] = cmd;
        r[command + 1] = 0x01;
        r[command + 2] = 1;
        r[command + 3] = value;
        r
    }

    #[test]
    fn pa_rid2_query_and_remote_frames_match_octans_and_myfinder() {
        let q = pa_query_frame(PA_RID2, PA_CMD_BATTERY);
        assert_eq!(q.len(), 64);
        assert_eq!(&q[..11], &[0x02, 0x80, 0x08, 0, 0, b'P', b'A', 0x08, 0x00, 0x03, 0x21]);
        assert!(q[11..].iter().all(|b| *b == 0));
        assert_eq!(pa_query_frame(PA_RID2, PA_CMD_CHARGE)[10], 0x2A);
        let on = pa_remote_frame(PA_RID2, true);
        assert_eq!(&on[..12], &[0x02, 0x80, 0x07, 0, 0, b'P', b'A', 0x0E, 0x00, 0x02, 0xE1, 0x01]);
        let off = pa_remote_frame(PA_RID2, false);
        assert_eq!(off[11], 0x00);
        assert_eq!(&off[..11], &on[..11]);
    }

    #[test]
    fn pa_rid1_barracuda_pro_frames_match_myfinder_capture() {
        let q = pa_query_frame(PA_RID1, PA_CMD_BATTERY);
        assert_eq!(&q[..9], &[0x01, 0x80, 0x08, b'P', b'A', 0x08, 0x08, 0x03, 0x21]);
        let on = pa_remote_frame(PA_RID1, true);
        assert_eq!(&on[..10], &[0x01, 0x80, 0x07, b'P', b'A', 0x0E, 0x08, 0x02, 0xE1, 0x01]);
        assert_eq!(pa_remote_frame(PA_RID1, false)[9], 0x00);
    }

    #[test]
    fn pa_replies_are_checked_for_report_id_command_ack_and_length() {
        let r2 = pa_reply(0x02, 12, PA_CMD_BATTERY, 84);
        assert_eq!(parse_pa_battery(&r2, PA_RID2).unwrap(), 84);
        assert_eq!(parse_pa_battery(&pa_reply(0x01, 13, PA_CMD_BATTERY, 34), PA_RID1).unwrap(), 34);
        assert!(parse_pa_charge(&pa_reply(0x02, 12, PA_CMD_CHARGE, 1), PA_RID2).unwrap());
        assert!(!parse_pa_charge(&pa_reply(0x02, 12, PA_CMD_CHARGE, 0), PA_RID2).unwrap());
        // Wrong report id, wrong command echo, non-ACK status, zero length.
        assert!(parse_pa(&pa_reply(0x01, 12, PA_CMD_BATTERY, 50), PA_RID2, PA_CMD_BATTERY).is_err());
        assert!(parse_pa(&pa_reply(0x02, 12, PA_CMD_CHARGE, 50), PA_RID2, PA_CMD_BATTERY).is_err());
        let mut not_ack = r2.clone();
        not_ack[13] = 0x02;
        assert!(parse_pa(&not_ack, PA_RID2, PA_CMD_BATTERY).is_err());
        let mut zero_len = r2.clone();
        zero_len[14] = 0;
        assert!(parse_pa(&zero_len, PA_RID2, PA_CMD_BATTERY).is_err());
        let mut too_long = r2.clone();
        too_long[14] = 33;
        assert!(parse_pa(&too_long, PA_RID2, PA_CMD_BATTERY).is_err());
        // A declared length that runs past the received buffer is rejected.
        let mut truncated = r2.clone();
        truncated.truncate(16);
        truncated[14] = 2;
        assert!(parse_pa(&truncated, PA_RID2, PA_CMD_BATTERY).is_err());
        // Out-of-range percentage is not clamped.
        assert!(matches!(
            parse_pa_battery(&pa_reply(0x02, 12, PA_CMD_BATTERY, 101), PA_RID2),
            Err(Error::OutOfRange(101))
        ));
    }

    #[test]
    fn exact_rows_do_not_claim_other_razer_products_or_usage() {
        let bs23 = row_for(0x0555, 0xFF00, 0x0000).unwrap();
        assert_eq!(bs23.variant, Variant::Pa);
        assert_eq!(protocol_id(bs23), ID_PA);
        assert!(row_for(0x0555, 0xFF00, 0x0001).is_none(), "usage must be exact");
        assert!(row_for(0x0555, 0xFF14, 0x0000).is_none());
        assert!(row_for(0x0587, 0xFF14, 0x0001).is_none(), "Kraken Kitty V3 is a different protocol");
        assert!(row_for(0x057A, 0xFF14, 0x0000).is_none(), "057A uses a different protocol on FF14:0001");
        let bsv2 = row_for(0x0528, 0xFF00, 0x0001).unwrap();
        assert_eq!(bsv2.variant, Variant::Bsv2);
        assert_eq!(protocol_id(bsv2), ID_BSV2);
        assert!(is_headset_pid(0x0528) && is_headset_pid(0x053A) && is_headset_pid(0x0555));
        assert!(!is_headset_pid(0x00B7), "a 90-byte mouse PID stays with razer-90b");
        assert_eq!(pa_layouts(0x053A), &[PA_RID1, PA_RID2]);
        assert_eq!(pa_layouts(0x0555), &[PA_RID2]);
    }

    #[test]
    fn bsv2_request_is_the_documented_64_byte_feature_query() {
        let req = bsv2_request();
        assert_eq!(&req[..9], &[0xFF, 0x0A, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x02, 0x05]);
        assert!(req[9..].iter().all(|b| *b == 0));
    }

    fn bsv2_reply(state: u8, voltage: u16, level: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[..9].copy_from_slice(&BSV2_FRESH_PREFIX);
        r[11] = state;
        r[12..14].copy_from_slice(&voltage.to_be_bytes());
        r[14] = level;
        r
    }

    #[test]
    fn bsv2_fresh_reply_decodes_state_voltage_and_level() {
        let on_battery = parse_bsv2(&bsv2_reply(0x03, 3552, 30)).unwrap();
        assert_eq!(on_battery.battery, 30);
        assert_eq!(on_battery.charging, Some(false));
        assert!(!on_battery.on_power);
        assert!(on_battery.note.contains("3552 mV"));
        let low = parse_bsv2(&bsv2_reply(0x01, 4000, 50)).unwrap();
        assert_eq!(low.charging, Some(false));
        let complete = parse_bsv2(&bsv2_reply(0x06, 4200, 100)).unwrap();
        assert_eq!(complete.battery, 100);
        assert_eq!(complete.charging, Some(false));
        let unknown = parse_bsv2(&bsv2_reply(0x07, 3900, 60)).unwrap();
        assert_eq!(unknown.battery, 60);
        assert_eq!(unknown.charging, None);
    }

    #[test]
    fn bsv2_charging_hides_the_unreliable_level_and_keeps_charging_true() {
        let charging = parse_bsv2(&bsv2_reply(0x09, 4224, 80)).unwrap();
        assert!(charging.on_power);
        assert_eq!(charging.battery, 0, "on_power marks the placeholder, scan drops the level");
        assert_eq!(charging.charging, Some(true));
        assert!(charging.note.contains("hidden"));
    }

    #[test]
    fn bsv2_stale_header_zero_voltage_bad_level_and_short_frames_are_not_readings() {
        let mut stale = vec![0u8; 64];
        stale[..9].copy_from_slice(&BSV2_STALE_PREFIX);
        stale[11] = 0x05;
        stale[14] = 80;
        assert!(matches!(parse_bsv2(&stale), Err(Error::NoReading(_))));
        assert!(matches!(parse_bsv2(&bsv2_reply(0x03, 0, 80)), Err(Error::NoReading(_))));
        assert!(matches!(parse_bsv2(&bsv2_reply(0x03, 3800, 101)), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_bsv2(&bsv2_reply(0x03, 3800, 50)[..14]), Err(Error::ShortReport { .. })));
        let mut foreign = bsv2_reply(0x03, 3800, 50);
        foreign[0] = 0xFE;
        assert!(matches!(parse_bsv2(&foreign), Err(Error::Unexpected { .. })));
    }
}