//! SteelSeries 2.4G receivers/mice/keyboards — Octans FAM_STEELSERIES rows.
//!
//! Fact source: docs/research/protocol-expand-2026-12-15.md §3 (FAM_STEELSERIES),
//! cross-checked against Octans engine/family_request.c, myf's steelseries.py,
//! BatteryHub's steelseries.rs (Wireless-Device-Battery-Monitor) and X-Battery's
//! steelseries*.rs. All requests are battery-status queries; there is no checksum
//! and no write to device settings.
//!
//! Rows, in the order they are registered in ROWS:
//! - A: exact-PID single-step 64-byte queries (15 rows).
//! - B: single-step special branches: Arctis 9 (00 20, 64-byte on interface 0),
//!   Arctis 1 / 1 Xbox / 7X / 7P (06 12, FF43:0202), Arctis 7 / Arctis Pro 2019
//!   (06 18, interface 5, usage page 0). Request length follows Octans `rlen`.
//! - C: link-gated two-step branches: Apex Pro TKL / Mini Wireless
//!   (00 BC -> 00 D2, parsed with the AEROX layout), Arctis Pro Wireless
//!   (41 AA -> 40 AA) and Arctis 7 2018 (12AD: 06 14 -> 06 18).
//! - The two 1038:FFFF wildcard rows (Arctis Nova 7, Aerox Wireless) share one
//!   HID key and live in WILDCARD_ROWS: callers probe them in order and only
//!   claim a model when a reply carries its header.
//! - Aerox 3 Wireless Gen 2 (1890 receiver / 1892 USB cable) is from BatteryHub's
//!   steelseries.rs only (`percent: true`; `wired` selects 92): its reply is
//!   D2/92 <charge state 0..2> <percent>. Not in the Octans prototable.

use super::{Error, Reading};

pub const ID: &str = "steelseries";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    // A tier: single-step 64-byte queries.
    Rival3,
    NovaPro,
    NovaElite,
    GameBuds,
    Nova5,
    Arctis7Plus,
    // B tier: single-step special branches.
    Arctis9,
    Arctis1,
    Arctis7,
    // C tier: link-gated two-step branches.
    ProWireless,
    ApexPro,
    // 1038:FFFF wildcard rows (reply-distinguished).
    Nova7,
    Aerox,
    // Aerox 3 Wireless Gen 2 (BatteryHub only): 1890 receiver / 1892 USB.
    AeroxGen2,
    AeroxGen2Wired,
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
    // B tier: Arctis 9 — 00 20 on interface 0, page 0 / usage 0 are Octans wildcards.
    Row { vid: 0x1038, pid: 0x12C2, page: 0x0000, usage: 0x0000, interface: Some(0), kind: "headset", name: "SteelSeries Arctis 9", variant: Variant::Arctis9 },
    // B tier: Arctis 1 Wireless / 1 Xbox / 7X / 7P — 06 12 on FF43:0202, interface 3.
    Row { vid: 0x1038, pid: 0x12B3, page: 0xFF43, usage: 0x0202, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 1 Wireless", variant: Variant::Arctis1 },
    Row { vid: 0x1038, pid: 0x12B6, page: 0xFF43, usage: 0x0202, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 1 Xbox", variant: Variant::Arctis1 },
    Row { vid: 0x1038, pid: 0x12D7, page: 0xFF43, usage: 0x0202, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7X", variant: Variant::Arctis1 },
    Row { vid: 0x1038, pid: 0x12D5, page: 0xFF43, usage: 0x0202, interface: Some(3), kind: "headset", name: "SteelSeries Arctis 7P", variant: Variant::Arctis1 },
    // B tier: Arctis 7 (2018 12AD, 1260) / Arctis Pro 2019 (1252) — 06 18 on interface 5, page 0.
    Row { vid: 0x1038, pid: 0x12AD, page: 0x0000, usage: 0x0000, interface: Some(5), kind: "headset", name: "SteelSeries Arctis 7", variant: Variant::Arctis7 },
    Row { vid: 0x1038, pid: 0x1260, page: 0x0000, usage: 0x0000, interface: Some(5), kind: "headset", name: "SteelSeries Arctis 7", variant: Variant::Arctis7 },
    Row { vid: 0x1038, pid: 0x1252, page: 0x0000, usage: 0x0000, interface: Some(5), kind: "headset", name: "SteelSeries Arctis Pro 2019", variant: Variant::Arctis7 },
    // C tier: Arctis Pro Wireless — 41 AA link state -> 40 AA level step, interface 0.
    Row { vid: 0x1038, pid: 0x1290, page: 0x0000, usage: 0x0000, interface: Some(0), kind: "headset", name: "SteelSeries Arctis Pro Wireless", variant: Variant::ProWireless },
    // C tier: Apex Pro TKL / Mini Wireless — 00 BC -> 00 D2 on FFC0:0001 interface 3.
    // The Octans names are 33 chars ("... TKL Wireless"); the device schema limit
    // is 32, so the 2.4G suffix keeps the same meaning inside the schema.
    Row { vid: 0x1038, pid: 0x1644, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "keyboard", name: "SteelSeries Apex Pro TKL 2.4G", variant: Variant::ApexPro },
    Row { vid: 0x1038, pid: 0x1624, page: 0xFFC0, usage: 0x0001, interface: Some(3), kind: "keyboard", name: "SteelSeries Apex Pro Mini 2.4G", variant: Variant::ApexPro },
    // Aerox 3 Wireless Gen 2 — BatteryHub steelseries.rs only (not Octans):
    // 1890 receiver asks 00 D2, 1892 USB cable asks 00 92; reply is <cmd> <state> <pct>.
    Row { vid: 0x1038, pid: 0x1890, page: 0xFFC0, usage: 0x0000, interface: Some(3), kind: "mouse", name: "SteelSeries Aerox 3 Gen 2", variant: Variant::AeroxGen2 },
    Row { vid: 0x1038, pid: 0x1892, page: 0xFFC0, usage: 0x0000, interface: Some(3), kind: "mouse", name: "SteelSeries Aerox 3 Gen 2 USB", variant: Variant::AeroxGen2Wired },
];

/// The two 1038:FFFF wildcard rows. Octans tests them only after every exact-PID
/// row; they share the same HID key, so a caller must send each variant's query
/// and claim the row only when a reply carries that protocol's header (or is
/// recognisably its offline frame). NOVA7 first: its row additionally requires
/// interface 3, while AEROX matches any interface.
pub const WILDCARD_ROWS: &[Row] = &[
    Row { vid: 0x1038, pid: 0xFFFF, page: 0xFFC0, usage: 0x0000, interface: Some(3), kind: "headset", name: "SteelSeries Arctis Nova 7", variant: Variant::Nova7 },
    Row { vid: 0x1038, pid: 0xFFFF, page: 0xFFC0, usage: 0x0000, interface: None, kind: "mouse", name: "SteelSeries Aerox Wireless", variant: Variant::Aerox },
];

/// Exact VID:PID/page match, with Octans' `octans_proto_matches_iface` wildcard
/// rules: usage_page 0 (`Arctis 7`, `Arctis 9`, `Arctis Pro Wireless`) matches
/// any vendor collection (usage_page >= 0xFF00, never a consumer HID page),
/// usage 0 matches any usage, and a `None` interface matches any interface
/// number (the other three are pinned to interface 0 or 5 instead).
pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, interface: Option<u8>) -> bool {
    row.vid == vid
        && row.pid == pid
        && (if row.page == 0 { page >= 0xFF00 } else { row.page == page })
        && (row.usage == 0 || row.usage == usage)
        && row.interface.map_or(true, |want| interface == Some(want))
}

/// Exact-PID rows only. The two 1038:FFFF wildcard rows are never returned here;
/// use [wildcard_rows_for] for those and claim one only on a matching reply.
pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16, interface: Option<u8>) -> Option<&'static Row> {
    ROWS.iter().find(|row| row_matches(row, vid, pid, page, usage, interface))
}

/// Wildcard rows whose HID key matches this collection, in probe order (NOVA7
/// before AEROX when interface 3 satisfies both).
pub fn wildcard_rows_for(vid: u16, pid: u16, page: u16, usage: u16, interface: Option<u8>) -> Vec<&'static Row> {
    WILDCARD_ROWS
        .iter()
        .filter(|row| row_matches(row, vid, pid, page, usage, interface))
        .collect()
}

/// Minimum OutputReportByteLength Octans requires before it runs the variant's
/// branch: Arctis 1/7/9 only need 8 bytes, Pro Wireless 31, the rest 64.
pub fn min_output_len(variant: Variant) -> usize {
    match variant {
        Variant::Arctis1 | Variant::Arctis7 | Variant::Arctis9 => 8,
        Variant::ProWireless => 31,
        _ => 64,
    }
}

/// Octans `rlen`: the collection's own output length when it is at most 128;
/// above that the Arctis 1 / Arctis 7 / Pro Wireless branches fall back to 31
/// and every other variant to 64.
pub fn request_len(variant: Variant, output_len: usize) -> usize {
    if output_len <= 128 {
        output_len
    } else {
        match variant {
            Variant::Arctis1 | Variant::Arctis7 | Variant::ProWireless => 31,
            _ => 64,
        }
    }
}

/// True when this variant's battery query is gated behind a link check: Apex Pro
/// and Arctis Pro Wireless always; Arctis 7 only for PID 12AD (the 2018 model).
pub fn link_check_required(variant: Variant, pid: u16) -> bool {
    match variant {
        Variant::ApexPro | Variant::ProWireless => true,
        Variant::Arctis7 => pid == 0x12AD,
        _ => false,
    }
}

/// The fixed read-only battery query for this variant padded to [request_len].
/// For the two-step variants this is the second (level) step; send
/// [link_request] first when [link_check_required] is true.
pub fn request(variant: Variant, output_len: usize) -> Vec<u8> {
    let len = request_len(variant, output_len);
    let mut frame = vec![0u8; len];
    if len < 2 {
        return frame;
    }
    match variant {
        Variant::Rival3 => {
            frame[1] = 0xAA;
            if len > 2 {
                frame[2] = 0x01;
            }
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
        Variant::Arctis9 => {
            frame[0] = 0x00;
            frame[1] = 0x20;
        }
        Variant::Arctis1 => {
            frame[0] = 0x06;
            frame[1] = 0x12;
        }
        Variant::Arctis7 => {
            frame[0] = 0x06;
            frame[1] = 0x18;
        }
        Variant::ProWireless => {
            frame[0] = 0x40;
            frame[1] = 0xAA;
        }
        Variant::ApexPro => {
            frame[0] = 0x00;
            frame[1] = 0xD2;
        }
        Variant::Nova7 => {
            frame[0] = 0x00;
            frame[1] = 0xB0;
        }
        Variant::Aerox | Variant::AeroxGen2 => {
            frame[0] = 0x00;
            frame[1] = 0xD2;
        }
        Variant::AeroxGen2Wired => {
            frame[0] = 0x00;
            frame[1] = 0x92;
        }
    }
    frame
}

/// First-step link check for a two-step variant (None for single-step ones).
/// Arctis 7's 06 14 is only sent when [link_check_required] is true for the PID.
pub fn link_request(variant: Variant, output_len: usize) -> Option<Vec<u8>> {
    let (first, second) = match variant {
        Variant::ApexPro => (0x00, 0xBC),
        Variant::ProWireless => (0x41, 0xAA),
        Variant::Arctis7 => (0x06, 0x14),
        _ => return None,
    };
    let len = request_len(variant, output_len);
    if len < 2 {
        return None;
    }
    let mut frame = vec![0u8; len];
    frame[0] = first;
    frame[1] = second;
    Some(frame)
}

/// Replies may carry a leading report id 0 in front of the command byte.
fn strip_report_id_zero<'a>(buf: &'a [u8], min_len: usize, command: u8) -> &'a [u8] {
    if buf.len() >= min_len && buf[0] == 0x00 && buf[1] == command {
        &buf[1..]
    } else {
        buf
    }
}

/// Result of reading one candidate link-check reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkCheck {
    /// The device confirmed the link; the battery query may follow.
    Linked,
    /// The device answered the link check and says the peripheral is off / out of range.
    Unlinked(String),
    /// Not a reply to this link check; the caller keeps reading.
    Unrecognized,
}

/// Classify one reply to the two-step link check of `variant`:
/// Apex Pro 00 BC (d[1] == 01 is linked), Arctis Pro Wireless 41 AA
/// (first byte 04 online, 02 offline) and Arctis 7 2018 06 14
/// (link byte 03 is connected).
pub fn link_check(variant: Variant, buf: &[u8]) -> LinkCheck {
    match variant {
        Variant::ApexPro => {
            let d = if buf.len() >= 3 && buf[0] == 0x00 && buf[1] == 0xBC {
                &buf[1..]
            } else {
                buf
            };
            if d.len() < 2 || d[0] != 0xBC {
                return LinkCheck::Unrecognized;
            }
            if d[1] == 0x01 {
                LinkCheck::Linked
            } else {
                LinkCheck::Unlinked(format!("link reply BC {:02X} is not linked", d[1]))
            }
        }
        Variant::ProWireless => match buf.first().copied() {
            Some(0x04) => LinkCheck::Linked,
            Some(0x02) => LinkCheck::Unlinked("link reply 02 reports headset off".to_string()),
            _ => LinkCheck::Unrecognized,
        },
        Variant::Arctis7 => {
            if buf.len() < 3 || buf[0] != 0x06 || buf[1] != 0x14 {
                return LinkCheck::Unrecognized;
            }
            if buf[2] == 0x03 {
                LinkCheck::Linked
            } else {
                LinkCheck::Unlinked(format!("link byte 0x{:02X} is not 0x03 (connected)", buf[2]))
            }
        }
        _ => LinkCheck::Unrecognized,
    }
}

/// True when a reply carries the header of a wildcard row's protocol, even
/// when the parser rejected it (e.g. headset-off frame). Used only to keep a
/// 1038:FFFF device's row visible with "—" once its header proves the model.
pub fn reply_shape(variant: Variant, buf: &[u8]) -> bool {
    match variant {
        Variant::Nova7 => {
            let d = strip_report_id_zero(buf, 5, 0xB0);
            d.len() >= 4 && d[0] == 0xB0
        }
        Variant::Aerox => {
            let d = strip_report_id_zero(buf, 3, 0xD2);
            d.len() >= 2 && d[0] == 0xD2
        }
        _ => false,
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

fn parse_arctis9(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 5 {
        return Err(Error::short(buf.len(), 5));
    }
    let d = strip_report_id_zero(buf, 6, 0xAA);
    if d.len() < 5 || d[0] != 0xAA || d[1] != 0x01 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries ARCTIS9 reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    // Raw battery range 0x64..0x9A -> 0..100% with integer division.
    let raw = d[3].clamp(0x64, 0x9A);
    let pct = ((u16::from(raw - 0x64) * 100) / 54) as u8;
    let charging = d[4] == 0x01;
    Ok(Reading::new(
        pct,
        Some(charging),
        format!("SteelSeries ARCTIS9: raw 0x{raw:02X} -> {pct}%, charge 0x{:02X}", d[4]),
    ))
}

fn parse_arctis1(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    // Octans has no magic check here. The Linux driver and myf require the
    // 06 12 echo; without it any unrelated input report on this collection
    // whose byte 3 is <= 100 would pass as a level.
    if buf[0] != 0x06 || buf[1] != 0x12 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries ARCTIS1 reply ({:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    if buf[2] == 0x01 {
        return Err(Error::no_reading("SteelSeries ARCTIS1 headset is off (status 0x01)".to_string()));
    }
    if buf[3] > 100 {
        return Err(Error::OutOfRange(buf[3] as i64));
    }
    Ok(Reading::new(
        buf[3],
        None,
        format!(
            "SteelSeries ARCTIS1: level {}% at byte 3, status 0x{:02X}; no charge flag",
            buf[3], buf[2]
        ),
    ))
}

fn parse_arctis7(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 4 {
        return Err(Error::short(buf.len(), 4));
    }
    if buf[0] != 0x06 || buf[1] != 0x18 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries ARCTIS7 reply ({:02X} {:02X})",
            buf[0], buf[1]
        )));
    }
    if buf[2] == 0 {
        return Err(Error::no_reading(
            "SteelSeries ARCTIS7 level byte is 0 (headset off or asleep)".to_string(),
        ));
    }
    let pct = buf[2].min(100);
    Ok(Reading::new(
        pct,
        None,
        format!(
            "SteelSeries ARCTIS7: level {}% at byte 2 (raw {}, capped at 100); no charge flag",
            pct, buf[2]
        ),
    ))
}

fn parse_pro_wireless(buf: &[u8]) -> Result<Reading, Error> {
    if buf.is_empty() {
        return Err(Error::short(0, 1));
    }
    let step = if buf[0] == 0x00 && buf.len() >= 2 && buf[1] <= 4 {
        buf[1]
    } else {
        buf[0]
    };
    if step > 4 {
        return Err(Error::OutOfRange(step as i64));
    }
    let pct = step * 25;
    Ok(Reading::new(
        pct,
        None,
        format!("SteelSeries PRO WIRELESS: level step {step}/4 -> {pct}% (25% steps); no charge flag"),
    ))
}

fn parse_nova7(buf: &[u8]) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 5, 0xB0);
    if d.len() < 4 || d[0] != 0xB0 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries NOVA7 reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    if d[1] != 0x03 {
        return Err(Error::no_reading(format!(
            "SteelSeries NOVA7 link byte 0x{:02X} is not 0x03 (headset off or out of range)",
            d[1]
        )));
    }
    if d[3] == 0x00 {
        return Err(Error::no_reading("SteelSeries NOVA7 state byte 0x00 (headset off)".to_string()));
    }
    if d[3] > 0x03 {
        return Err(Error::OutOfRange(d[3] as i64));
    }
    // Octans clamps this byte to 100. On the wildcard-PID row an out-of-range
    // level is not proof of the model, so refuse it instead of inventing 100%.
    if d[2] > 100 {
        return Err(Error::OutOfRange(d[2] as i64));
    }
    let pct = if d[2] <= 4 { d[2] * 25 } else { d[2] };
    let charging = d[3] == 0x01 || d[3] == 0x02;
    Ok(Reading::new(
        pct,
        Some(charging),
        format!(
            "SteelSeries NOVA7: level {}% (raw {}), link 0x03, state 0x{:02X}",
            pct, d[2], d[3]
        ),
    ))
}

fn parse_aerox(buf: &[u8]) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 3, 0xD2);
    if d.len() < 2 || d[0] != 0xD2 {
        return Err(Error::unexpected(format!(
            "not a SteelSeries AEROX reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    let raw = d[1];
    let charging = (raw & 0x80) != 0;
    let v = raw & 0x7F;
    if v == 0 {
        // myf and BatteryHub read 0 here as off/asleep, not an empty battery;
        // Octans would report 0%. VOV never turns a missing reading into 0%.
        return Err(Error::no_reading(
            "SteelSeries AEROX level bits are 0 (mouse off or asleep)".to_string(),
        ));
    }
    let pct = if v <= 21 {
        (v - 1) * 5
    } else if v <= 100 {
        v
    } else {
        return Err(Error::OutOfRange(v as i64));
    };
    Ok(Reading::new(
        pct,
        Some(charging),
        format!(
            "SteelSeries AEROX: raw 0x{raw:02X} -> {}%{}, charge bit {}",
            pct,
            if v <= 21 { " (1..21 steps of 5%)" } else { "" },
            if charging { "set" } else { "clear" }
        ),
    ))
}

/// Aerox 3 Wireless Gen 2 from BatteryHub only (not in Octans): the reply is
/// `<cmd> <charge state 0..2> <percent>` and both steps use plain percent, not
/// the bit-7 / 21-step layout of the older Aerox Wireless row.
fn parse_aerox_gen2(buf: &[u8], command: u8, wired: bool) -> Result<Reading, Error> {
    let d = strip_report_id_zero(buf, 3, command);
    if d.len() < 3 || d[0] != command {
        return Err(Error::unexpected(format!(
            "not a SteelSeries AEROX Gen 2 reply ({:02X} {:02X})",
            buf.first().copied().unwrap_or(0), buf.get(1).copied().unwrap_or(0)
        )));
    }
    if d[1] > 0x02 {
        return Err(Error::OutOfRange(d[1] as i64));
    }
    if !wired && d[1] == 0 && d[2] == 0 {
        return Err(Error::no_reading(
            "SteelSeries AEROX Gen 2 receiver reports mouse off or asleep".to_string(),
        ));
    }
    if d[2] > 100 {
        return Err(Error::OutOfRange(d[2] as i64));
    }
    let charging = d[1] != 0;
    Ok(Reading::new(
        d[2],
        Some(charging),
        format!(
            "SteelSeries AEROX Gen 2: level {}% at byte 2, charge state 0x{:02X} ({})",
            d[2],
            d[1],
            if charging { "charging" } else { "not charging" }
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
        Variant::Arctis9 => parse_arctis9(buf),
        Variant::Arctis1 => parse_arctis1(buf),
        Variant::Arctis7 => parse_arctis7(buf),
        Variant::ProWireless => parse_pro_wireless(buf),
        Variant::ApexPro => parse_aerox(buf),
        Variant::Nova7 => parse_nova7(buf),
        Variant::Aerox => parse_aerox(buf),
        Variant::AeroxGen2 => parse_aerox_gen2(buf, 0xD2, false),
        Variant::AeroxGen2Wired => parse_aerox_gen2(buf, 0x92, true),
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
        let cases: [(Variant, &[u8]); 15] = [
            (Variant::Rival3, &[0x00, 0xAA, 0x01]),
            (Variant::NovaPro, &[0x06, 0xB0]),
            (Variant::NovaElite, &[0x01, 0xB0]),
            (Variant::GameBuds, &[0x00, 0xB0]),
            (Variant::Nova5, &[0x00, 0xB0]),
            (Variant::Arctis7Plus, &[0x00, 0xB0]),
            (Variant::Arctis9, &[0x00, 0x20]),
            (Variant::Arctis1, &[0x06, 0x12]),
            (Variant::Arctis7, &[0x06, 0x18]),
            (Variant::ProWireless, &[0x40, 0xAA]),
            (Variant::ApexPro, &[0x00, 0xD2]),
            (Variant::Nova7, &[0x00, 0xB0]),
            (Variant::Aerox, &[0x00, 0xD2]),
            (Variant::AeroxGen2, &[0x00, 0xD2]),
            (Variant::AeroxGen2Wired, &[0x00, 0x92]),
        ];
        for (variant, prefix) in cases {
            let frame = request(variant, 64);
            assert_eq!(frame.len(), 64);
            assert_eq!(&frame[..prefix.len()], prefix, "{variant:?}");
            assert!(frame[prefix.len()..].iter().all(|b| *b == 0), "{variant:?} padding");
            assert_eq!(request(variant, 65).len(), 65);
            assert_eq!(request(variant, 128).len(), 128);
            let fallback = if matches!(variant, Variant::Arctis1 | Variant::Arctis7 | Variant::ProWireless) { 31 } else { 64 };
            assert_eq!(request(variant, 200).len(), fallback, "{variant:?} overflow rule");
            let min = min_output_len(variant);
            assert_eq!(request(variant, min).len(), min, "{variant:?} minimum length");
        }
    }

    #[test]
    fn link_requests_are_the_documented_first_steps() {
        let cases = [
            (Variant::ApexPro, &[0x00, 0xBC][..], 64usize),
            (Variant::ProWireless, &[0x41, 0xAA][..], 31usize),
            (Variant::Arctis7, &[0x06, 0x14][..], 31usize),
        ];
        for (variant, prefix, overflow) in cases {
            let frame = link_request(variant, 64).expect("link request");
            assert_eq!(frame.len(), 64);
            assert_eq!(&frame[..prefix.len()], prefix);
            assert!(frame[prefix.len()..].iter().all(|b| *b == 0));
            assert_eq!(link_request(variant, 200).unwrap().len(), overflow, "{variant:?}");
            assert_eq!(link_request(variant, 31).unwrap().len(), 31);
        }
        assert!(link_request(Variant::Rival3, 64).is_none());
        assert!(link_request(Variant::Arctis9, 64).is_none());
        assert!(link_check_required(Variant::ApexPro, 0x1644));
        assert!(link_check_required(Variant::ProWireless, 0x1290));
        assert!(link_check_required(Variant::Arctis7, 0x12AD));
        assert!(!link_check_required(Variant::Arctis7, 0x1260));
        assert!(!link_check_required(Variant::Arctis7, 0x1252));
        assert!(!link_check_required(Variant::Arctis1, 0x12B3));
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
    fn arctis9_maps_the_0x64_to_0x9a_raw_range_linearly() {
        // Windows reply carries report id 0 in front: [0]=00, [1]=AA, [2]=01,
        // [3] unused, [4]=raw level, [5]=charge (Octans strips [0] then uses d[3]/d[4]).
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xAA; buf[2] = 0x01; buf[3] = 0x00; buf[4] = 0x64; buf[5] = 0x00;
        let reading = parse(Variant::Arctis9, &buf).unwrap();
        assert_eq!(reading.battery, 0);
        assert_eq!(reading.charging, Some(false));
        buf[5] = 0x01;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().charging, Some(true));
        // 0x7F -> (27 * 100) / 54 = 50; integer division truncates.
        buf[4] = 0x7F;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().battery, 50);
        buf[4] = 0x65;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().battery, 1);
        // Raw values are clamped to 0x64..0x9A before the conversion.
        buf[4] = 0x10;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().battery, 0);
        buf[4] = 0x9A;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().battery, 100);
        buf[4] = 0xFE;
        assert_eq!(parse(Variant::Arctis9, &buf).unwrap().battery, 100);
        // Without the leading report id the frame already starts at AA 01.
        assert_eq!(parse(Variant::Arctis9, &[0xAA, 0x01, 0x00, 0x7F, 0x00, 0x01]).unwrap().battery, 50);
        assert_eq!(parse(Variant::Arctis9, &[0xAA, 0x01, 0x00, 0x7F, 0x01]).unwrap().battery, 50);
        assert_eq!(parse(Variant::Arctis9, &[0xAA, 0x01, 0x00, 0x7F, 0x01]).unwrap().charging, Some(true));
        assert!(parse(Variant::Arctis9, &[0xAA, 0x01, 0x00, 0x7F]).is_err(), "needs 5 bytes");
        assert!(parse(Variant::Arctis9, &[0x00, 0xAA, 0x01, 0x7F, 0x01]).is_err(), "a 5-byte frame with a leading 0 is not stripped");
        buf[1] = 0x02;
        assert!(parse(Variant::Arctis9, &buf).is_err());
        buf[1] = 0xAA; buf[2] = 0x02;
        assert!(parse(Variant::Arctis9, &buf).is_err(), "status byte 01 is required");
    }

    #[test]
    fn arctis1_requires_the_06_12_echo_and_reads_status_and_level() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x06; buf[1] = 0x12; buf[2] = 0x00; buf[3] = 67;
        let reading = parse(Variant::Arctis1, &buf).unwrap();
        assert_eq!(reading.battery, 67);
        assert_eq!(reading.charging, None, "the protocol has no charge field");
        buf[2] = 0x02;
        assert_eq!(parse(Variant::Arctis1, &buf).unwrap().battery, 67);
        buf[2] = 0x01;
        assert!(parse(Variant::Arctis1, &buf).is_err(), "status 01 = off");
        buf[2] = 0x00; buf[3] = 101;
        assert!(parse(Variant::Arctis1, &buf).is_err(), "above 100 is not a level");
        // Stricter than Octans: a plausible payload without the 06 12 header is refused.
        assert!(parse(Variant::Arctis1, &[0x07, 0x12, 0x00, 50, 0, 0, 0]).is_err());
        assert!(parse(Variant::Arctis1, &[0x06, 0x13, 0x00, 50]).is_err());
        assert!(parse(Variant::Arctis1, &[0x06, 0x12, 0x00]).is_err(), "short");
    }

    #[test]
    fn arctis7_reads_06_18_level_rejects_zero_and_caps_overreport() {
        let mut buf = vec![0u8; 31];
        buf[0] = 0x06; buf[1] = 0x18; buf[2] = 42;
        let reading = parse(Variant::Arctis7, &buf).unwrap();
        assert_eq!(reading.battery, 42);
        assert_eq!(reading.charging, None);
        buf[2] = 0;
        assert!(parse(Variant::Arctis7, &buf).is_err(), "level 0 = off");
        buf[2] = 101;
        assert_eq!(parse(Variant::Arctis7, &buf).unwrap().battery, 100);
        buf[2] = 255;
        assert_eq!(parse(Variant::Arctis7, &buf).unwrap().battery, 100);
        buf[0] = 0x00;
        assert!(parse(Variant::Arctis7, &buf).is_err(), "echo required");
        assert!(parse(Variant::Arctis7, &[0x06, 0x18, 42]).is_err(), "needs 4 bytes");
        assert!(parse(Variant::Arctis7, &[0x06, 0x18, 0]).is_err());
    }

    #[test]
    fn pro_wireless_accepts_both_step_shapes_and_rejects_steps_above_four() {
        assert_eq!(parse(Variant::ProWireless, &[0x02]).unwrap().battery, 50);
        assert_eq!(parse(Variant::ProWireless, &[0x00, 0x03]).unwrap().battery, 75);
        assert_eq!(parse(Variant::ProWireless, &[0x04]).unwrap().battery, 100);
        assert_eq!(parse(Variant::ProWireless, &[0x00]).unwrap().battery, 0);
        assert_eq!(parse(Variant::ProWireless, &[0x04]).unwrap().charging, None);
        assert!(parse(Variant::ProWireless, &[0x05]).is_err());
        assert!(parse(Variant::ProWireless, &[]).is_err());
        // Octans rule: 00 with a following byte above 4 falls back to buf[0].
        assert_eq!(parse(Variant::ProWireless, &[0x00, 0x05]).unwrap().battery, 0);
    }

    #[test]
    fn apex_pro_reuses_the_aerox_parser_and_its_link_check() {
        assert_eq!(link_check(Variant::ApexPro, &[0x00, 0xBC, 0x01, 0x00]), LinkCheck::Linked);
        assert_eq!(link_check(Variant::ApexPro, &[0xBC, 0x01]), LinkCheck::Linked);
        assert!(matches!(link_check(Variant::ApexPro, &[0xBC, 0x00]), LinkCheck::Unlinked(_)));
        assert_eq!(link_check(Variant::ApexPro, &[0x00, 0xB0, 0x01]), LinkCheck::Unrecognized);
        assert_eq!(link_check(Variant::ApexPro, &[0xBC]), LinkCheck::Unrecognized);
        let mut reply = vec![0u8; 64];
        reply[0] = 0x00; reply[1] = 0xD2; reply[2] = 0x8B;
        let reading = parse(Variant::ApexPro, &reply).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(true));
        reply[2] = 0x0B;
        let reading = parse(Variant::ApexPro, &reply).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(false));
    }

    #[test]
    fn link_checks_classify_only_the_documented_replies() {
        assert_eq!(link_check(Variant::ProWireless, &[0x04]), LinkCheck::Linked);
        assert!(matches!(link_check(Variant::ProWireless, &[0x02]), LinkCheck::Unlinked(_)));
        assert_eq!(link_check(Variant::ProWireless, &[0x00]), LinkCheck::Unrecognized);
        assert_eq!(link_check(Variant::ProWireless, &[]), LinkCheck::Unrecognized);
        assert_eq!(link_check(Variant::Arctis7, &[0x06, 0x14, 0x03, 0]), LinkCheck::Linked);
        assert!(matches!(link_check(Variant::Arctis7, &[0x06, 0x14, 0x02]), LinkCheck::Unlinked(_)));
        assert_eq!(link_check(Variant::Arctis7, &[0x06, 0x18, 80]), LinkCheck::Unrecognized);
        assert_eq!(link_check(Variant::Arctis7, &[0x06, 0x14]), LinkCheck::Unrecognized);
        assert_eq!(link_check(Variant::Rival3, &[0xBC, 0x01]), LinkCheck::Unrecognized);
    }

    #[test]
    fn nova7_distinguishes_discrete_and_percent_levels_and_guards_the_wildcard() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xB0; buf[2] = 0x03; buf[3] = 3; buf[4] = 0x02;
        let reading = parse(Variant::Nova7, &buf).unwrap();
        assert_eq!(reading.battery, 75, "3 steps of 25%");
        assert_eq!(reading.charging, Some(true));
        buf[3] = 60; buf[4] = 0x03;
        let reading = parse(Variant::Nova7, &buf).unwrap();
        assert_eq!(reading.battery, 60, "above 4 the byte is a direct percent");
        assert_eq!(reading.charging, Some(false));
        buf[3] = 4; buf[4] = 0x01;
        assert_eq!(parse(Variant::Nova7, &buf).unwrap().battery, 100);
        buf[3] = 100; buf[4] = 0x02;
        assert_eq!(parse(Variant::Nova7, &buf).unwrap().battery, 100);
        buf[4] = 0x00;
        assert!(parse(Variant::Nova7, &buf).is_err(), "state 00 = off");
        buf[4] = 0x04;
        assert!(parse(Variant::Nova7, &buf).is_err(), "state bytes are only 1..3");
        buf[4] = 0x01; buf[3] = 101;
        assert!(parse(Variant::Nova7, &buf).is_err(), "out-of-range level is not proof of the model");
        buf[3] = 50; buf[2] = 0x02;
        assert!(parse(Variant::Nova7, &buf).is_err(), "link byte must be 03");
        buf[2] = 0x03;
        assert_eq!(parse(Variant::Nova7, &[0xB0, 0x03, 50, 0x01]).unwrap().battery, 50, "no leading zero");
        assert!(parse(Variant::Nova7, &[0xB0, 0x03, 50]).is_err(), "needs 4 bytes");
        assert_eq!(parse(Variant::Nova7, &[0x00, 0xB0, 0x03, 50, 0x01]).unwrap().battery, 50);
    }

    #[test]
    fn aerox_decodes_charge_bit_and_steps_and_never_reads_zero_as_empty() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xD2; buf[2] = 0x8B;
        let reading = parse(Variant::Aerox, &buf).unwrap();
        assert_eq!(reading.battery, 50, "raw 8B: charging bit set, v=11 -> (11-1)*5");
        assert_eq!(reading.charging, Some(true));
        buf[2] = 0x01;
        let reading = parse(Variant::Aerox, &buf).unwrap();
        assert_eq!(reading.battery, 0, "v=1 is the first documented step");
        assert_eq!(reading.charging, Some(false));
        buf[2] = 0x15;
        assert_eq!(parse(Variant::Aerox, &buf).unwrap().battery, 100);
        buf[2] = 0x45;
        let reading = parse(Variant::Aerox, &buf).unwrap();
        assert_eq!(reading.battery, 69, "v in 22..=100 is a direct percent");
        assert_eq!(reading.charging, Some(false));
        buf[2] = 0x80;
        assert!(parse(Variant::Aerox, &buf).is_err(), "v=0 is off/asleep, not 0%");
        buf[2] = 0xE5;
        assert!(parse(Variant::Aerox, &buf).is_err(), "v=101 is out of range");
        assert_eq!(parse(Variant::Aerox, &[0xD2, 0x0B]).unwrap().battery, 50);
        assert!(parse(Variant::Aerox, &[0xD2]).is_err());
        assert!(parse(Variant::Aerox, &[0xB0, 0x0B]).is_err());
        assert!(parse(Variant::Aerox, &[0x00, 0xB0, 0x0B]).is_err());
    }

    #[test]
    fn aerox_gen2_decodes_percent_and_charge_state_for_receiver_and_usb() {
        let mut buf = vec![0u8; 64];
        buf[0] = 0x00; buf[1] = 0xD2; buf[2] = 0x01; buf[3] = 61;
        let reading = parse(Variant::AeroxGen2, &buf).unwrap();
        assert_eq!(reading.battery, 61);
        assert_eq!(reading.charging, Some(true));
        buf[2] = 0x00;
        let reading = parse(Variant::AeroxGen2, &buf).unwrap();
        assert_eq!(reading.battery, 61);
        assert_eq!(reading.charging, Some(false));
        buf[2] = 0x00; buf[3] = 0x00;
        assert!(parse(Variant::AeroxGen2, &buf).is_err(), "receiver off/asleep is not 0%");
        buf[2] = 0x03; buf[3] = 61;
        assert!(parse(Variant::AeroxGen2, &buf).is_err(), "charge state is only 0..2");
        buf[2] = 0x00; buf[3] = 101;
        assert!(parse(Variant::AeroxGen2, &buf).is_err());
        assert!(parse(Variant::AeroxGen2, &[0x00, 0x92, 0x00, 40]).is_err(), "receiver variant needs D2");
        let reading = parse(Variant::AeroxGen2Wired, &[0x00, 0x92, 0x01, 40]).unwrap();
        assert_eq!(reading.battery, 40);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(parse(Variant::AeroxGen2Wired, &[0x92, 0x00, 0x00]).unwrap().battery, 0);
        assert!(parse(Variant::AeroxGen2Wired, &[0xD2, 0x00, 40]).is_err());
    }

    #[test]
    fn reply_shape_proves_wildcard_models_only_from_their_own_headers() {
        let mut nova = vec![0u8; 64];
        nova[0] = 0x00; nova[1] = 0xB0; nova[2] = 0x02;
        assert!(reply_shape(Variant::Nova7, &nova), "offline NOVA7 frame still has its header");
        assert!(!reply_shape(Variant::Aerox, &nova));
        let mut aerox = vec![0u8; 64];
        aerox[0] = 0x00; aerox[1] = 0xD2; aerox[2] = 0x80;
        assert!(reply_shape(Variant::Aerox, &aerox));
        assert!(!reply_shape(Variant::Nova7, &aerox));
        assert!(!reply_shape(Variant::Aerox, &[]));
        assert!(!reply_shape(Variant::Nova7, &[0x00, 0xB0, 0x02]));
        assert!(!reply_shape(Variant::Rival3, &nova));
    }

    #[test]
    fn rows_cover_the_twenty_six_octans_exact_rows_plus_aerox_gen2_and_two_wildcards() {
        assert_eq!(ROWS.len(), 28, "26 Octans exact rows + 2 BatteryHub Aerox Gen 2 rows");
        assert!(ROWS.iter().all(|r| r.vid == 0x1038 && r.pid != 0xFFFF));
        let count = |variant: Variant| ROWS.iter().filter(|r| r.variant == variant).count();
        assert_eq!(count(Variant::Rival3), 2);
        assert_eq!(count(Variant::NovaPro), 2);
        assert_eq!(count(Variant::NovaElite), 1);
        assert_eq!(count(Variant::GameBuds), 2);
        assert_eq!(count(Variant::Nova5), 4);
        assert_eq!(count(Variant::Arctis7Plus), 4);
        assert_eq!(count(Variant::Arctis9), 1);
        assert_eq!(count(Variant::Arctis1), 4);
        assert_eq!(count(Variant::Arctis7), 3);
        assert_eq!(count(Variant::ProWireless), 1);
        assert_eq!(count(Variant::ApexPro), 2);
        assert_eq!(count(Variant::AeroxGen2), 1);
        assert_eq!(count(Variant::AeroxGen2Wired), 1);
        assert_eq!(row(0x1830).name, "SteelSeries Rival 3 Wireless");
        assert_eq!(row(0x1872).name, "SteelSeries Rival 3 Gen 2");
        assert_eq!(row(0x230A).kind, "headset");
        assert_eq!(row(0x230A).name, "SteelSeries Arctis GameBuds");
        assert_eq!(row(0x2317).name, "SteelSeries Arctis GameBuds X");
        // B tier: the table in protocol-expand-2026-12-15.md §3, row for row.
        assert_eq!((row(0x12C2).page, row(0x12C2).usage, row(0x12C2).interface), (0x0000, 0x0000, Some(0)));
        for pid in [0x12B3u16, 0x12B6, 0x12D7, 0x12D5] {
            assert_eq!((row(pid).page, row(pid).usage, row(pid).interface), (0xFF43, 0x0202, Some(3)), "{pid:04X}");
            assert_eq!(row(pid).variant, Variant::Arctis1);
        }
        assert_eq!(row(0x12B3).name, "SteelSeries Arctis 1 Wireless");
        assert_eq!(row(0x12B6).name, "SteelSeries Arctis 1 Xbox");
        assert_eq!(row(0x12D7).name, "SteelSeries Arctis 7X");
        assert_eq!(row(0x12D5).name, "SteelSeries Arctis 7P");
        for pid in [0x12ADu16, 0x1260, 0x1252] {
            assert_eq!((row(pid).page, row(pid).usage, row(pid).interface), (0x0000, 0x0000, Some(5)), "{pid:04X}");
            assert_eq!(row(pid).variant, Variant::Arctis7);
        }
        assert_eq!(row(0x1252).name, "SteelSeries Arctis Pro 2019");
        assert_eq!(row(0x1260).name, "SteelSeries Arctis 7");
        // C tier.
        assert_eq!((row(0x1290).page, row(0x1290).usage, row(0x1290).interface), (0x0000, 0x0000, Some(0)));
        assert_eq!(row(0x1290).name, "SteelSeries Arctis Pro Wireless");
        for pid in [0x1644u16, 0x1624] {
            assert_eq!((row(pid).page, row(pid).usage, row(pid).interface), (0xFFC0, 0x0001, Some(3)), "{pid:04X}");
            assert_eq!(row(pid).variant, Variant::ApexPro);
            assert_eq!(row(pid).kind, "keyboard");
        }
        assert_eq!(row(0x1644).name, "SteelSeries Apex Pro TKL 2.4G");
        assert_eq!(row(0x1624).name, "SteelSeries Apex Pro Mini 2.4G");
        // BatteryHub-only Aerox 3 Gen 2 rows.
        assert_eq!((row(0x1890).kind, row(0x1890).variant), ("mouse", Variant::AeroxGen2));
        assert_eq!((row(0x1892).kind, row(0x1892).variant), ("mouse", Variant::AeroxGen2Wired));
        assert!(ROWS.iter().all(|r| r.name.chars().count() <= 32), "names must fit the device schema");
        assert!(ROWS.iter().all(|r| matches!(r.kind, "mouse" | "headset" | "keyboard")));
        let mut pids: Vec<u16> = ROWS.iter().map(|r| r.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        assert_eq!(pids.len(), ROWS.len(), "duplicate PID rows");
        // 1038:FFFF wildcard rows: one HID key, two distinct models.
        assert_eq!(WILDCARD_ROWS.len(), 2);
        assert!(WILDCARD_ROWS.iter().all(|r| r.vid == 0x1038 && r.pid == 0xFFFF && r.page == 0xFFC0));
        assert_eq!(WILDCARD_ROWS[0].variant, Variant::Nova7);
        assert_eq!(WILDCARD_ROWS[0].interface, Some(3));
        assert_eq!(WILDCARD_ROWS[0].kind, "headset");
        assert_eq!(WILDCARD_ROWS[1].variant, Variant::Aerox);
        assert_eq!(WILDCARD_ROWS[1].interface, None);
        assert_eq!(WILDCARD_ROWS[1].kind, "mouse");
        assert!(WILDCARD_ROWS.iter().all(|r| r.name.chars().count() <= 32));
    }

    #[test]
    fn matching_keeps_the_interface_rule_and_separates_wildcards() {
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
        // B tier: Arctis 9 page 0 wildcard means any VENDOR page (>= 0xFF00), pinned to interface 0.
        assert!(row_for(0x1038, 0x12C2, 0xFFC0, 0x0001, Some(0)).is_some());
        assert!(row_for(0x1038, 0x12C2, 0xFF00, 0x0001, Some(0)).is_some());
        assert!(row_for(0x1038, 0x12C2, 0xFFC0, 0x0001, Some(3)).is_none(), "Arctis 9 requires interface 0");
        assert!(row_for(0x1038, 0x12C2, 0x0001, 0x0001, Some(0)).is_none(), "consumer HID pages are never matched by a page-0 row");
        assert!(row_for(0x1038, 0x12C2, 0x0000, 0x0000, Some(0)).is_none(), "page 0 is not a vendor page");
        assert!(row_for(0x1038, 0x12B3, 0xFF43, 0x0202, Some(3)).is_some());
        assert!(row_for(0x1038, 0x12B3, 0xFF43, 0x0202, Some(2)).is_none());
        assert!(row_for(0x1038, 0x12B3, 0xFFC0, 0x0202, Some(3)).is_none());
        assert!(row_for(0x1038, 0x12B3, 0xFF43, 0x0001, Some(3)).is_none());
        // Arctis 7 / Pro 2019: page 0 / usage 0 wildcards, vendor page only, interface 5 only.
        for pid in [0x12ADu16, 0x1260, 0x1252] {
            assert!(row_for(0x1038, pid, 0xFFC0, 0x0000, Some(5)).is_some(), "{pid:04X}");
            assert!(row_for(0x1038, pid, 0xFF00, 0x0001, Some(5)).is_some(), "{pid:04X} any vendor page / usage");
            assert!(row_for(0x1038, pid, 0xFFC0, 0x0001, Some(0)).is_none(), "{pid:04X} interface 0");
            assert!(row_for(0x1038, pid, 0x0001, 0x0001, Some(5)).is_none(), "{pid:04X} consumer page");
        }
        assert!(row_for(0x1038, 0x1290, 0xFFC0, 0x0001, Some(0)).is_some());
        assert!(row_for(0x1038, 0x1290, 0x0001, 0x0001, Some(0)).is_none());
        assert!(row_for(0x1038, 0x1290, 0xFFC0, 0x0000, Some(1)).is_none());
        assert!(row_for(0x1038, 0x1644, 0xFFC0, 0x0001, Some(3)).is_some());
        assert!(row_for(0x1038, 0x1644, 0xFFC0, 0x0001, Some(2)).is_none());
        assert!(row_for(0x1038, 0x1644, 0xFFC0, 0x0002, Some(3)).is_none());
        // row_for stays exact-only; wildcard_rows_for separates the two FFFF rows.
        assert!(row_for(0x1038, 0xFFFF, 0xFFC0, 0x0000, Some(3)).is_none());
        assert!(row_for(0x1038, 0x12E1, 0xFFC0, 0x0000, None).is_none());
        let both = wildcard_rows_for(0x1038, 0xFFFF, 0xFFC0, 0x0000, Some(3));
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].variant, Variant::Nova7);
        assert_eq!(both[1].variant, Variant::Aerox);
        let aerox_only = wildcard_rows_for(0x1038, 0xFFFF, 0xFFC0, 0x0001, Some(2));
        assert_eq!(aerox_only.len(), 1);
        assert_eq!(aerox_only[0].variant, Variant::Aerox);
        assert!(wildcard_rows_for(0x1038, 0xFFFF, 0xFF43, 0x0000, Some(3)).is_empty());
        assert!(wildcard_rows_for(0x1038, 0x220E, 0xFFC0, 0x0000, Some(3)).is_empty());
    }
}