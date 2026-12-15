//! MCHOSE G87 V2 2.4G (3837:3033) GLW read-only configuration battery query.
//!
//! Facts from the local myf provider `engine/providers/mchose_glw_keyboard.py`
//! and `engine/research/batch2-protocols.md` section 1 (M HUB / CZ SDK static
//! evidence), cross-checked against X-Battery `src/backends/mchose_glw.rs`.
//! Only the exact product `MCHOSE G87 V2 2.4G` on VID 3837 PID 3033, collection
//! `0001:0000`, and 65-byte input/output (64-byte payload with the report-ID 0
//! slot) is admitted. The PID is shared with the K99 V3, K87S, G75 V2 and other
//! keyboards, so no name-agnostic row is opened.
//!
//! Only three read-only requests are generated: command `04` offset 0 length 56
//! reads the base block (active profile index); command `05` at `64 * profile`
//! length 56 and at `64 * profile + 56` length 8 read the active 64-byte config
//! block. `config[32] & 0x7F` is the level and `config[32] & 0x80` the charge
//! bit. No setBase, repair, handshake, heartbeat or settings command exists
//! here. The reply checksum is unconfirmed and is not required; the marker,
//! command, length and offset echoes are checked.

use super::{Error, Reading};

pub const ID: &str = "mchose-glw";
pub const VID: u16 = 0x3837;
pub const PID: u16 = 0x3033;
pub const PAGE: u16 = 0x0001;
pub const USAGE: u16 = 0x0000;
/// Windows HidP capacities include the report-ID byte for an unnumbered report.
pub const REPORT_BYTES: u16 = 65;
pub const PAYLOAD_BYTES: usize = 64;
pub const PRODUCT: &str = "MCHOSE G87 V2 2.4G";
pub const MODEL: &str = "MCHOSE G87 V2";
pub const CMD_BASE: u8 = 0x04;
pub const CMD_CONFIG: u8 = 0x05;
pub const BASE_LEN: u8 = 56;
pub const CONFIG_LEN: u8 = 56;
pub const TAIL_LEN: u8 = 8;
pub const PROFILE_STRIDE: u16 = 64;

/// Exact identity and capacity gate shared by the scanner and the wake probe.
pub fn is_candidate(
    vid: u16,
    pid: u16,
    page: u16,
    usage: u16,
    input_len: u16,
    output_len: u16,
    product: &str,
) -> bool {
    vid == VID
        && pid == PID
        && page == PAGE
        && usage == USAGE
        && input_len == REPORT_BYTES
        && output_len == REPORT_BYTES
        && product.trim().eq_ignore_ascii_case(PRODUCT)
}

/// The documented read-only allowlist. Anything else is refused before any IO.
fn allowed(command: u8, offset: u16, length: u8) -> bool {
    match command {
        CMD_BASE => offset == 0 && length == BASE_LEN,
        CMD_CONFIG => (0..4u16).any(|profile| {
            let start = profile * PROFILE_STRIDE;
            (offset, length) == (start, CONFIG_LEN)
                || (offset, length) == (start + u16::from(CONFIG_LEN), TAIL_LEN)
        }),
        _ => false,
    }
}

/// A 65-byte output report: report ID 0, then the 64-byte GLW payload.
pub fn request(command: u8, offset: u16, length: u8) -> Result<[u8; 65], Error> {
    if !allowed(command, offset, length) {
        return Err(Error::unexpected(format!(
            "GLW request {:02X} offset {offset} length {length} is not on the read-only allowlist",
            command
        )));
    }
    let mut frame = [0u8; 65];
    // frame[0] stays 0x00: the unnumbered report-ID slot Windows expects.
    let payload = &mut frame[1..];
    payload[0] = 0x55;
    payload[1] = command;
    payload[4] = length;
    payload[5..7].copy_from_slice(&offset.to_le_bytes());
    payload[3] = payload[4..]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    Ok(frame)
}

/// Base data[0] is the current index (0..=3). A 0..=3 permutation in
/// data[2..6] maps it to a real profile slot; otherwise the legacy direct
/// index is used. An invalid index stops the read; no repair is attempted.
pub fn active_profile(base: &[u8]) -> Result<u8, Error> {
    if base.len() != BASE_LEN as usize {
        return Err(Error::short(base.len(), BASE_LEN as usize));
    }
    if base[0] > 3 {
        return Err(Error::no_reading(format!(
            "GLW active profile index {} is outside 0..=3; no repair is sent",
            base[0]
        )));
    }
    let slots = [base[2], base[3], base[4], base[5]];
    let mut sorted = slots;
    sorted.sort_unstable();
    if sorted == [0, 1, 2, 3] {
        Ok(slots[base[0] as usize])
    } else {
        Ok(base[0])
    }
}

/// Strip the optional report-ID 0 slot and validate the response header echoed
/// by the request. Returns the declared data slice. The reply checksum is
/// deliberately not checked: it is not confirmed by the evidence.
pub fn parse_reply<'a>(
    reply: &'a [u8],
    command: u8,
    offset: u16,
    length: u8,
) -> Result<&'a [u8], Error> {
    let payload: &[u8] = match reply.len() {
        PAYLOAD_BYTES => reply,
        65 if reply[0] == 0 => &reply[1..],
        65 => {
            return Err(Error::unexpected(format!(
                "GLW report id 0x{:02X} is not the unnumbered report",
                reply[0]
            )))
        }
        n if n < PAYLOAD_BYTES => return Err(Error::short(n, PAYLOAD_BYTES)),
        n => {
            return Err(Error::unexpected(format!(
                "GLW reply length {n} is not a 64-byte payload"
            )))
        }
    };
    if payload[0] != 0xAA || payload[1] != command {
        return Err(Error::unexpected(format!(
            "not a GLW reply for command {command:02X} (marker {:02X}, command {:02X})",
            payload[0], payload[1]
        )));
    }
    let declared_offset = u16::from_le_bytes([payload[5], payload[6]]);
    if payload[4] != length || declared_offset != offset {
        return Err(Error::unexpected(format!(
            "GLW reply length/offset mismatch: declared {} at {declared_offset}, asked {length} at {offset}",
            payload[4]
        )));
    }
    if (length as usize) > PAYLOAD_BYTES - 8 {
        return Err(Error::unexpected(format!(
            "GLW reply declares {length} data bytes past the 64-byte payload"
        )));
    }
    Ok(&payload[8..8 + length as usize])
}

/// Complete configuration block: config[32] low seven bits = 0..=100%, high
/// bit = charging. A 0 value is treated as no reading (VOV never shows 0%).
pub fn parse_battery(config: &[u8]) -> Result<Reading, Error> {
    if config.len() != 64 {
        return Err(Error::short(config.len(), 64));
    }
    let raw = config[32];
    let level = raw & 0x7F;
    if level == 0 {
        return Err(Error::no_reading(format!(
            "GLW config[32]=0x{raw:02X} reports 0%, treated as no reading"
        )));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = raw & 0x80 != 0;
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "MCHOSE G87 V2 GLW config[32]=0x{raw:02X}: level {level}% at bits 0-6, charging bit 0x80={charging}"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g87_product() -> &'static str {
        "MCHOSE G87 V2 2.4G"
    }

    #[test]
    fn only_the_documented_read_only_requests_are_allowed() {
        let base = request(CMD_BASE, 0, BASE_LEN).unwrap();
        assert_eq!(&base[..8], &[0, 0x55, 0x04, 0x00, 0x38, 0x38, 0, 0]);
        let first = request(CMD_CONFIG, 0, CONFIG_LEN).unwrap();
        assert_eq!(&first[..8], &[0, 0x55, 0x05, 0x00, 0x38, 0x38, 0, 0]);
        let tail = request(CMD_CONFIG, 56, TAIL_LEN).unwrap();
        assert_eq!(&tail[..8], &[0, 0x55, 0x05, 0x00, 0x40, 0x08, 56, 0]);
        let profile3 = request(CMD_CONFIG, 192, 56).unwrap();
        assert_eq!(&profile3[..8], &[0, 0x55, 0x05, 0x00, 0xF8, 0x38, 192, 0]);
        let profile3_tail = request(CMD_CONFIG, 248, 8).unwrap();
        assert_eq!(&profile3_tail[..8], &[0, 0x55, 0x05, 0x00, 0x00, 0x08, 248, 0]);
        for frame in [base, first, tail, profile3, profile3_tail] {
            assert_eq!(frame.len(), 65);
            assert_eq!(frame[0], 0x00, "the unnumbered report-ID slot stays zero");
            let sum = frame[5..].iter().fold(0u8, |a, b| a.wrapping_add(*b));
            assert_eq!(frame[4], sum);
        }
        // Write-ish or out-of-allowlist combinations never produce a frame.
        for (command, offset, length) in [
            (0x03u8, 0u16, 56u8),
            (0x06, 0, 56),
            (0x07, 0, 56),
            (0x30, 0, 56),
            (0x04, 1, 56),
            (0x04, 0, 8),
            (0x05, 0, 48),
            (0x05, 64, 8),
            (0x05, 120, 56),
            (0x05, 256, 56),
            (0x05, 248, 56),
        ] {
            assert!(request(command, offset, length).is_err(), "{command:02X} {offset} {length}");
        }
    }

    #[test]
    fn active_profile_honours_permutation_and_legacy_index() {
        let mut base = vec![0u8; 56];
        base[0] = 2;
        base[2..6].copy_from_slice(&[3, 1, 0, 2]);
        assert_eq!(active_profile(&base).unwrap(), 0);
        base[0] = 1;
        assert_eq!(active_profile(&base).unwrap(), 1);
        base[2..6].copy_from_slice(&[0, 0, 0, 0]);
        assert_eq!(active_profile(&base).unwrap(), 1, "legacy direct index");
        base[0] = 4;
        assert!(active_profile(&base).is_err(), "invalid index stops the read");
        assert!(active_profile(&[0u8; 55]).is_err());
    }

    #[test]
    fn battery_uses_config_byte_32_low7_and_charge_bit() {
        let mut config = [0u8; 64];
        config[32] = 0x80 | 64;
        let reading = parse_battery(&config).unwrap();
        assert_eq!(reading.battery, 64);
        assert_eq!(reading.charging, Some(true));
        config[32] = 50;
        let reading = parse_battery(&config).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(false));
        config[32] = 0x80 | 100;
        assert_eq!(parse_battery(&config).unwrap().battery, 100);
        for bad in [0u8, 101, 127] {
            config[32] = bad;
            assert!(parse_battery(&config).is_err(), "raw {bad}");
        }
        config[32] = 0x80; // 0% with the charge bit is still no reading
        assert!(parse_battery(&config).is_err());
        assert!(parse_battery(&config[..63]).is_err());
        assert!(parse_battery(&[0u8; 65]).is_err());
    }

    fn reply(command: u8, offset: u16, data: &[u8]) -> Vec<u8> {
        let mut payload = vec![0u8; 64];
        payload[0] = 0xAA;
        payload[1] = command;
        payload[4] = data.len() as u8;
        payload[5..7].copy_from_slice(&offset.to_le_bytes());
        payload[8..8 + data.len()].copy_from_slice(data);
        payload
    }

    #[test]
    fn reply_parser_strips_report_id_and_checks_echoes() {
        let data = vec![7u8; 56];
        let payload = reply(CMD_BASE, 0, &data);
        assert_eq!(parse_reply(&payload, CMD_BASE, 0, 56).unwrap(), &data[..]);
        let mut framed = vec![0u8];
        framed.extend_from_slice(&payload);
        assert_eq!(parse_reply(&framed, CMD_BASE, 0, 56).unwrap(), &data[..]);
        // A non-zero report ID is not the unnumbered GLW layout.
        framed[0] = 0x04;
        assert!(parse_reply(&framed, CMD_BASE, 0, 56).is_err());
        // The request echo (marker 55) is never a reading.
        let echo = request(CMD_BASE, 0, 56).unwrap();
        assert!(parse_reply(&echo, CMD_BASE, 0, 56).is_err());
        // Wrong command, offset, length, short/long frames are rejected.
        assert!(parse_reply(&reply(CMD_CONFIG, 0, &data), CMD_BASE, 0, 56).is_err());
        assert!(parse_reply(&reply(CMD_BASE, 64, &data), CMD_BASE, 0, 56).is_err());
        let mut wrong_len = reply(CMD_BASE, 0, &data);
        wrong_len[4] = 8;
        assert!(parse_reply(&wrong_len, CMD_BASE, 0, 56).is_err());
        for cut in 0..64 {
            assert!(parse_reply(&payload[..cut], CMD_BASE, 0, 56).is_err());
        }
        let mut too_long = payload.clone();
        too_long.extend_from_slice(&[0u8; 2]);
        assert!(parse_reply(&too_long, CMD_BASE, 0, 56).is_err());
        // Unconfirmed checksum byte (payload[3]) is not required.
        let mut random_checksum = reply(CMD_CONFIG, 56, &[1, 2, 3, 4, 5, 6, 7, 8]);
        random_checksum[3] = 0x5A;
        assert_eq!(parse_reply(&random_checksum, CMD_CONFIG, 56, 8).unwrap(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        // A declared length that runs past the payload is refused.
        let mut past = reply(CMD_BASE, 0, &data);
        past[4] = 64;
        assert!(parse_reply(&past, CMD_BASE, 0, 64).is_err());
    }

    #[test]
    fn identity_requires_exact_model_collection_and_lengths() {
        assert!(is_candidate(VID, PID, PAGE, USAGE, 65, 65, g87_product()));
        assert!(is_candidate(VID, PID, PAGE, USAGE, 65, 65, "  mchose g87 v2 2.4g "));
        for product in ["MCHOSE G75 V2 2.4G", "MCHOSE K99 V3 2.4G", "MCHOSE K87S 2.4G", "MCHOSE G87 V2", ""] {
            assert!(!is_candidate(VID, PID, PAGE, USAGE, 65, 65, product), "{product}");
        }
        assert!(!is_candidate(0x5253, PID, PAGE, USAGE, 65, 65, g87_product()));
        assert!(!is_candidate(VID, 0x201B, PAGE, USAGE, 65, 65, g87_product()));
        assert!(!is_candidate(VID, PID, 0xFF31, 0x0074, 65, 65, g87_product()));
        assert!(!is_candidate(VID, PID, 0x0001, 0x0006, 65, 65, g87_product()));
        assert!(!is_candidate(VID, PID, PAGE, USAGE, 64, 65, g87_product()));
        assert!(!is_candidate(VID, PID, PAGE, USAGE, 65, 64, g87_product()));
        assert!(!is_candidate(VID, PID, PAGE, USAGE, 66, 65, g87_product()));
    }
}