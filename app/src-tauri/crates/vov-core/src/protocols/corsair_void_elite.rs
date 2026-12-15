//! Corsair Void family wireless headsets (Void / Void Pro / Void Elite / HS70
//! family, Octans `VAR_CORSAIR_VOID_ELITE`): the older FFC5:0001 exchange.
//!
//! Fact sources:
//! * Octans prototable row `VAR_CORSAIR_VOID_ELITE` (1B1C:FFFF, FFC5:0001,
//!   TX_OUTPUT_REPORT, rid 0, rlen 64, rhead 0x64) and the builder/parser/test
//!   facts in `engine/family_request.c` / `tests/test_engine.c`.
//! * BatteryHub `src/drivers/corsair.rs` (Void family PID list, request C9 64,
//!   status report 0x64, level bit 7 = mic boom, connection byte B1, state
//!   0 offline / 1 normal / 2 low / 3 critical / 4 full / 5 charging).
//! * X-Battery `src/backends/readonly_table.rs` (`CorsairVoidElite`, 0A55).
//! * HaloBattery `docs/protocols.md` (Void Elite / Void family receiver PIDs
//!   and the verified 0A55/0A51 captures).
//!
//! Request: zero-padded output report `C9 64 ...` (a prefixed `00 C9 64 ...`
//! fallback is documented by Octans). Reply: report 0x64, level at [2] with
//! bit 7 masked, normal connection at [3] == 0xB1, state at [4]. The Octans
//! PID is the 0xFFFF wildcard, so only the exact receiver PIDs evidenced by
//! BatteryHub / HaloBattery / X-Battery are admitted here, with a product-name
//! guard; no wildcard probe is performed. Nothing sent is anything but the
//! read-only `C9 64` status request.

use super::{Error, Reading};

pub const ID: &str = "corsair-void-elite";
pub const VID: u16 = 0x1B1C;
pub const PAGE: u16 = 0xFFC5;
pub const USAGE: u16 = 0x0001;
pub const MIN_OUTPUT_LEN: u16 = 2;
pub const MIN_INPUT_LEN: u16 = 5;
pub const FRAME_MAX: usize = 64;
pub const STATUS_REPORT: u8 = 0x64;
pub const CONNECTION_NORMAL: u8 = 0xB1;

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub pid: u16,
    pub kind: &'static str,
    pub name: &'static str,
    pub conn: &'static str,
}

/// Exact PIDs evidenced for the older Void / Void Pro / Void Elite / HS70
/// family. BatteryHub lists 0x1B1C as well, but that is this vendor's VID
/// rather than an evidenced receiver PID, so it is deliberately not claimed.
/// The Octans row uses 0xFFFF as a wildcard and is not probed blindly.
pub const ROWS: &[Row] = &[
    Row { pid: 0x0A0C, kind: "headset", name: "Corsair Void RGB Wireless", conn: "rf" },
    Row { pid: 0x0A14, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A16, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A17, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A1A, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A1D, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A2B, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A38, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A4F, kind: "headset", name: "Corsair HS70 Pro Wireless", conn: "rf" },
    Row { pid: 0x0A51, kind: "headset", name: "Corsair Void Elite Wireless", conn: "rf" },
    Row { pid: 0x0A52, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A55, kind: "headset", name: "Corsair Void Elite Wireless", conn: "rf" },
    Row { pid: 0x0A56, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x0A75, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x1B23, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x1B25, kind: "headset", name: "Corsair Void RGB Wireless", conn: "rf" },
    Row { pid: 0x1B27, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x1B29, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
    Row { pid: 0x1B2A, kind: "headset", name: "Corsair Void / HS70 Wireless", conn: "rf" },
];

/// Exact VID:PID + FFC5:0001 rows. An empty product string is allowed because
/// the exact PID and collection identify the row; a conflicting non-empty
/// product name is rejected. Empty or generic names never stand in for a
/// wildcard PID.
fn product_matches(product: &str) -> bool {
    let trimmed = product.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("corsair") || lower.contains("void") || lower.contains("hs70")
}

pub fn row_matches(row: &Row, vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> bool {
    vid == VID
        && row.pid == pid
        && page == PAGE
        && usage == USAGE
        && product_matches(product)
}

fn frame_len(output_len: u16) -> usize {
    usize::from(output_len).clamp(MIN_OUTPUT_LEN as usize, FRAME_MAX)
}

/// Zero-padded `C9 64 ...` output report using the collection's output length
/// (clamped to the 64-byte frame documented by Octans / X-Battery).
pub fn request(output_len: u16) -> Vec<u8> {
    let mut frame = vec![0u8; frame_len(output_len)];
    frame[0] = 0xC9;
    frame[1] = 0x64;
    frame
}

/// Octans' report-id-0 fallback form `00 C9 64 ...`, when the output report is
/// long enough for the extra leading zero. Still the same read-only status ask.
pub fn prefixed_request(output_len: u16) -> Option<Vec<u8>> {
    let len = frame_len(output_len);
    if len < 3 {
        return None;
    }
    let mut frame = vec![0u8; len];
    frame[0] = 0x00;
    frame[1] = 0xC9;
    frame[2] = 0x64;
    Some(frame)
}

/// Decode a status report. Tolerates a leading report-id 0x00 before 0x64, masks
/// the mic-boom bit in the level byte, and refuses offline/disconnected states,
/// level 0, levels above 100, unknown power states and non-status frames.
pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    let d = if buf.len() >= 6 && buf[0] == 0x00 && buf[1] == STATUS_REPORT {
        &buf[1..]
    } else {
        buf
    };
    if d.len() < MIN_INPUT_LEN as usize {
        return Err(Error::short(d.len(), MIN_INPUT_LEN as usize));
    }
    if d[0] != STATUS_REPORT {
        return Err(Error::unexpected(format!(
            "not a Corsair Void Elite status report (first byte 0x{:02X})",
            d[0]
        )));
    }
    if matches!(d[3], 49 | 51 | 52) {
        return Err(Error::no_reading(format!(
            "Corsair Void Elite link lost (connection 0x{:02X})",
            d[3]
        )));
    }
    if d[3] != CONNECTION_NORMAL {
        return Err(Error::unexpected(format!(
            "Corsair Void Elite unexpected connection byte 0x{:02X}",
            d[3]
        )));
    }
    let state = d[4];
    if state == 0 {
        return Err(Error::no_reading(
            "Corsair Void Elite receiver reports no linked headset (state 0)",
        ));
    }
    if state > 5 {
        return Err(Error::unexpected(format!(
            "Corsair Void Elite unknown power state 0x{:02X}",
            state
        )));
    }
    let level = d[2] & 0x7F;
    if level == 0 {
        return Err(Error::no_reading(
            "Corsair Void Elite reports no usable level (0)",
        ));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = state == 4 || state == 5;
    let charge_note = if charging { "charging/full" } else { "on battery" };
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "Corsair Void Elite C9 64 status 0x64: raw level byte 0x{:02X} -> {}% (state {}, {})",
            d[2], level, state, charge_note
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(level: u8, connection: u8, state: u8) -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        buf[..5].copy_from_slice(&[0x64, 0x00, level, connection, state]);
        buf
    }

    #[test]
    fn rows_are_the_evidenced_exact_pids_and_never_a_wildcard() {
        assert_eq!(ROWS.len(), 19);
        for pid in [
            0x0A0C, 0x0A14, 0x0A16, 0x0A17, 0x0A1A, 0x0A1D, 0x0A2B, 0x0A38,
            0x0A4F, 0x0A51, 0x0A52, 0x0A55, 0x0A56, 0x0A75, 0x1B23, 0x1B25,
            0x1B27, 0x1B29, 0x1B2A,
        ] {
            assert!(ROWS.iter().any(|row| row.pid == pid), "missing PID 0x{pid:04X}");
        }
        assert!(!ROWS.iter().any(|row| row.pid == 0xFFFF));
        assert!(!ROWS.iter().any(|row| row.pid == VID));
        assert!(ROWS.iter().all(|row| row.kind == "headset" && row.conn == "rf"));
        assert!(ROWS.iter().any(|row| row.pid == 0x0A4F && row.name.contains("HS70 Pro")));
        assert!(ROWS.iter().any(|row| row.pid == 0x0A55 && row.name.contains("Void Elite")));
    }

    #[test]
    fn matching_requires_exact_pid_collection_and_product_guard() {
        let void_elite = ROWS.iter().find(|row| row.pid == 0x0A55).unwrap();
        assert!(row_matches(void_elite, VID, 0x0A55, PAGE, USAGE, "CORSAIR VOID ELITE Wireless"));
        assert!(row_matches(void_elite, VID, 0x0A55, PAGE, USAGE, "Void Elite"));
        assert!(row_matches(void_elite, VID, 0x0A55, PAGE, USAGE, ""));
        assert!(!row_matches(void_elite, VID, 0x0A55, PAGE, 0x0002, "CORSAIR VOID ELITE Wireless"));
        assert!(!row_matches(void_elite, VID, 0x0A55, 0xFF42, USAGE, "CORSAIR VOID ELITE Wireless"));
        assert!(!row_matches(void_elite, VID, 0x0A55, PAGE, USAGE, "Some Other Headset"));
        assert!(!row_matches(void_elite, VID, 0xFFFF, PAGE, USAGE, "CORSAIR Void"));
        assert!(!row_matches(void_elite, VID, 0x0A4F, PAGE, USAGE, "CORSAIR HS70 Pro Wireless"));
        assert!(!row_matches(void_elite, 0x1038, 0x0A55, PAGE, USAGE, "CORSAIR VOID ELITE Wireless"));
        let hs70 = ROWS.iter().find(|row| row.pid == 0x0A4F).unwrap();
        assert!(row_matches(hs70, VID, 0x0A4F, PAGE, USAGE, "HS70 PRO Wireless"));
    }

    #[test]
    fn requests_are_the_padded_c9_64_status_ask_and_optional_prefix_fallback() {
        let frame = request(64);
        assert_eq!(frame.len(), 64);
        assert_eq!(&frame[..2], &[0xC9, 0x64]);
        assert!(frame[2..].iter().all(|b| *b == 0));
        assert_eq!(request(2), vec![0xC9, 0x64]);
        assert_eq!(request(65), frame);
        let prefixed = prefixed_request(64).unwrap();
        assert_eq!(prefixed.len(), 64);
        assert_eq!(&prefixed[..3], &[0x00, 0xC9, 0x64]);
        assert!(prefixed[3..].iter().all(|b| *b == 0));
        assert!(prefixed_request(2).is_none());
    }

    #[test]
    fn status_reply_decodes_level_state_and_charge_with_mic_bit_masked() {
        // HaloBattery #768 verified capture on 0A51: 64 00 16 b1 01 -> 22%.
        let r = parse(&[0x64, 0x00, 0x16, 0xB1, 0x01]).unwrap();
        assert_eq!(r.battery, 22);
        assert_eq!(r.charging, Some(false));
        // Leading report-id 0x00 before 0x64 (Octans test sample #204).
        let r = parse(&[0x00, 0x64, 0x00, 0x4D, 0xB1, 0x04]).unwrap();
        assert_eq!(r.battery, 77);
        assert_eq!(r.charging, Some(true));
        // Bit 7 is the microphone-boom flag, not part of the percentage.
        let r = parse(&status(0x80 | 40, CONNECTION_NORMAL, 2)).unwrap();
        assert_eq!(r.battery, 40);
        assert_eq!(r.charging, Some(false));
        let r = parse(&status(80, CONNECTION_NORMAL, 5)).unwrap();
        assert_eq!(r.battery, 80);
        assert_eq!(r.charging, Some(true));
        let r = parse(&status(100, CONNECTION_NORMAL, 4)).unwrap();
        assert_eq!(r.battery, 100);
        assert_eq!(r.charging, Some(true));
        let r = parse(&status(1, CONNECTION_NORMAL, 3)).unwrap();
        assert_eq!(r.battery, 1);
        assert_eq!(r.charging, Some(false));
    }

    #[test]
    fn offline_zero_out_of_range_and_unrelated_frames_are_refused() {
        assert!(parse(&[0x64, 0x00, 0x32, 0xB1, 0x00]).is_err());
        assert!(parse(&status(0, CONNECTION_NORMAL, 1)).is_err());
        assert!(parse(&status(0, CONNECTION_NORMAL, 4)).is_err());
        assert!(parse(&status(101, CONNECTION_NORMAL, 1)).is_err());
        assert!(parse(&status(255, CONNECTION_NORMAL, 1)).is_err());
        assert!(parse(&status(50, CONNECTION_NORMAL, 6)).is_err());
        assert!(parse(&status(50, CONNECTION_NORMAL, 255)).is_err());
        for connection in [49u8, 51, 52] {
            assert!(parse(&status(50, connection, 0)).is_err());
            assert!(parse(&status(50, connection, 1)).is_err());
        }
        assert!(parse(&status(50, 0x10, 1)).is_err());
        assert!(parse(&[0x66, 0x01, 0x02, 0x03, 0x04]).is_err());
        assert!(parse(&[0x64, 0x00, 50, 0xB1]).is_err());
        assert!(parse(&[0x00; 64]).is_err());
        assert!(parse(&[0xC9, 0x64, 0, 0, 0, 0]).is_err());
        let frame = request(64);
        assert!(parse(&frame).is_err());
    }
}
