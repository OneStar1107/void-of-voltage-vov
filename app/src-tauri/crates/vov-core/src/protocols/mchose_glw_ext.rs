//! MCHOSE broadcast-GLW keyboards sharing 3837:3033 beyond the existing G87 V2 path.
//!
//! G75 V2 and K99 V3 use the single read-only function-config read (command 05,
//! offset 0, length 56) evidenced by BatteryHub/Wireless-Device-Battery-Monitor
//! `mchose_glw.rs`, X-Battery `mchose_glw.rs`/`mchose_k99.rs`, and referenced
//! against myfinder `mchose_k99v3.py` / `mchose_glw_keyboard.py`. The reply
//! checksum is verified for this read: byte 3 equals the sum of bytes 4..64.
//! G75 V2 reports level in config[32] bits 0-6 and charging in bit 7. K99 V3
//! freezes its low bits while external power sets bit 7: that state yields no
//! trusted level and no guessed charge state (X-Battery mchose_k99.rs).
//!
//! K87S uses the same GLW header with active-profile traversal (command 04 then
//! command 05 at 64*profile), but its active-profile rules are stricter and its
//! level is only advertised in official ten-percent bands. Facts from X-Battery
//! `src/backends/mchose_k87s.rs`; the SDK establishes no reply checksum for
//! this variant, so none is guessed. Charging is unknown for K87S.

use super::{Error, Reading};

pub const ID_FUNC: &str = "mchose-glw-func";
pub const ID_K87S: &str = "mchose-k87s";
pub const VID: u16 = 0x3837;
pub const PID: u16 = 0x3033;
pub const PAGE: u16 = 0x0001;
pub const USAGE: u16 = 0x0000;
/// Windows caps include the report-ID slot (unnumbered reports).
pub const REPORT_BYTES: u16 = 65;
pub const PAYLOAD_BYTES: usize = 64;
pub const CMD_BASE: u8 = 0x04;
pub const CMD_CONFIG: u8 = 0x05;
pub const BASE_LEN: u8 = 56;
pub const CONFIG_LEN: u8 = 56;
pub const TAIL_LEN: u8 = 8;
pub const PROFILE_STRIDE: u16 = 64;
pub const BATTERY_BYTE: usize = 32;
pub const CONFIG_BLOCK: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    G75V2,
    K99V3,
    K87S,
}

pub struct Row {
    pub model: Model,
    pub product: &'static str,
    pub name: &'static str,
    pub id: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { model: Model::G75V2, product: "MCHOSE G75 V2 2.4G", name: "MCHOSE G75 V2", id: ID_FUNC },
    Row { model: Model::K99V3, product: "MCHOSE K99 V3 2.4G", name: "MCHOSE K99 V3", id: ID_FUNC },
    Row { model: Model::K87S, product: "MCHOSE K87S 2.4G", name: "MCHOSE K87S", id: ID_K87S },
];

/// Exact product, VID, PID and collection. Unknown names on the shared PID stay out.
pub fn row_for(vid: u16, pid: u16, page: u16, usage: u16, product: &str) -> Option<&'static Row> {
    if vid != VID || pid != PID || page != PAGE || usage != USAGE {
        return None;
    }
    ROWS.iter().find(|row| row.product == product)
}

/// Windows interface number from the `&mi_XX&` segment of a HID interface path.
pub fn interface_of(path: &str) -> Option<u8> {
    let lower = path.to_ascii_lowercase();
    lower.split('&').find_map(|part| {
        let token = part.split('#').next().unwrap_or(part);
        let hex = token.strip_prefix("mi_")?;
        (hex.len() == 2).then(|| u8::from_str_radix(hex, 16).ok()).flatten()
    })
}

/// Exact capacities, sole unnumbered output report ID, and the model-specific
/// descriptor/path requirements. G75/K99 require feature report length 0;
/// K99 additionally requires interface MI_01. K87S allows any sole input ID.
pub fn is_candidate(
    row: &Row,
    input_len: u16,
    output_len: u16,
    feature_len: u16,
    input_report_ids: &[u8],
    output_report_ids: &[u8],
    path: &str,
) -> bool {
    if input_len != REPORT_BYTES || output_len != REPORT_BYTES || output_report_ids != [0] {
        return false;
    }
    match row.model {
        Model::G75V2 => feature_len == 0 && input_report_ids == [0],
        Model::K99V3 => {
            feature_len == 0 && input_report_ids == [0] && interface_of(path) == Some(1)
        }
        Model::K87S => input_report_ids.len() == 1,
    }
}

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

/// Build one allowlisted 65-byte GLW request (leading zero report-ID slot).
pub fn request(command: u8, offset: u16, length: u8) -> Result<[u8; 65], Error> {
    if !allowed(command, offset, length) {
        return Err(Error::unexpected(format!(
            "GLW ext request {command:02X} offset {offset} length {length} is not read-only allowlisted"
        )));
    }
    let mut frame = [0u8; 65];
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

/// The only request for G75 V2 and K99 V3: command 05 offset 0 length 56.
pub fn func_request() -> [u8; 65] {
    let mut frame = [0u8; 65];
    frame[1..9].copy_from_slice(&[0x55, CMD_CONFIG, 0x00, 0x38, 0x38, 0x00, 0x00, 0x00]);
    frame
}

fn strip_payload<'a>(reply: &'a [u8], input_id: u8) -> Result<&'a [u8], Error> {
    if input_id == 0 {
        match reply.len() {
            64 => Ok(reply),
            65 if reply[0] == 0 => Ok(&reply[1..]),
            65 => Err(Error::unexpected(format!(
                "GLW ext report id {:02X} is not the unnumbered report",
                reply[0]
            ))),
            n if n < 64 => Err(Error::short(n, 64)),
            n => Err(Error::unexpected(format!(
                "GLW ext reply length {n} is not a 64-byte payload"
            ))),
        }
    } else if reply.len() == 65 && reply[0] == input_id {
        Ok(&reply[1..])
    } else if reply.len() == 65 {
        Err(Error::unexpected(format!(
            "GLW ext report id {:02X} is not the declared input report ID {input_id:02X}",
            reply[0]
        )))
    } else {
        Err(Error::unexpected(format!(
            "GLW ext numbered reply must be 65 bytes, got {}",
            reply.len()
        )))
    }
}

/// Validate the single-func-config reply used by G75 V2 and K99 V3: marker AA,
/// command 05, length 56 at offset 0, and the confirmed reply checksum.
pub fn parse_func_reply<'a>(reply: &'a [u8], input_id: u8) -> Result<&'a [u8], Error> {
    let payload = strip_payload(reply, input_id)?;
    if payload[0] != 0xAA || payload[1] != CMD_CONFIG {
        return Err(Error::unexpected(format!(
            "not a GLW func-config reply (marker {:02X}, command {:02X})",
            payload[0], payload[1]
        )));
    }
    if payload[4] != CONFIG_LEN || payload[5..8] != [0, 0, 0] {
        return Err(Error::unexpected(format!(
            "GLW func-config echo mismatch: length {} offset {} {} {}",
            payload[4], payload[5], payload[6], payload[7]
        )));
    }
    let sum = payload[4..64]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    if payload[3] != sum {
        return Err(Error::unexpected(format!(
            "GLW func-config reply checksum {:02X} does not match frame sum {sum:02X}",
            payload[3]
        )));
    }
    Ok(payload)
}

/// Decode config[32] of the single-func-config payload for G75 V2 or K99 V3.
pub fn parse_func_battery(payload: &[u8], model: Model) -> Result<Reading, Error> {
    if payload.len() != PAYLOAD_BYTES {
        return Err(Error::short(payload.len(), PAYLOAD_BYTES));
    }
    if payload[0] != 0xAA || payload[1] != CMD_CONFIG {
        return Err(Error::unexpected("not a GLW func-config payload"));
    }
    let raw = payload[8 + BATTERY_BYTE];
    let level = raw & 0x7F;
    match model {
        Model::G75V2 => {
            if level == 0 {
                return Err(Error::no_reading("MCHOSE G75 V2 reports 0% (placeholder)"));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            let charging = raw & 0x80 != 0;
            Ok(Reading::new(
                level,
                Some(charging),
                format!("MCHOSE G75 V2 GLW func-config: level {level}% at config[32], charging bit 0x80={charging}"),
            ))
        }
        Model::K99V3 => {
            if raw & 0x80 != 0 {
                return Err(Error::no_reading(
                    "MCHOSE K99 V3 external-power bit 0x80 is set; frozen level and charging are not inferred",
                ));
            }
            if level == 0 {
                return Err(Error::no_reading("MCHOSE K99 V3 reports 0% (placeholder)"));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            Ok(Reading::without_charge(
                level,
                format!("MCHOSE K99 V3 GLW func-config: external power bit clear, level {level}% at config[32], charging unknown"),
            ))
        }
        Model::K87S => Err(Error::unexpected("K87S does not use the single-func reply layout")),
    }
}

/// Validate a K87S reply echo. Its SDK establishes no reply checksum, so none
/// is invented; marker, command, length and offset echo are still mandatory.
pub fn parse_k87s_reply<'a>(
    reply: &'a [u8],
    input_id: u8,
    command: u8,
    offset: u16,
    length: u8,
) -> Result<&'a [u8], Error> {
    let payload = strip_payload(reply, input_id)?;
    if payload[0] != 0xAA || payload[1] != command {
        return Err(Error::unexpected(format!(
            "not a K87S GLW reply for command {command:02X} (marker {:02X}, command {:02X})",
            payload[0], payload[1]
        )));
    }
    let declared_offset = u16::from_le_bytes([payload[5], payload[6]]);
    if payload[4] != length || declared_offset != offset {
        return Err(Error::unexpected(format!(
            "K87S reply length/offset mismatch: declared {} at {declared_offset}, asked {length} at {offset}",
            payload[4]
        )));
    }
    if (length as usize) > PAYLOAD_BYTES - 8 {
        return Err(Error::unexpected("K87S declared reply data runs past the 64-byte payload"));
    }
    Ok(&payload[8..8 + length as usize])
}

/// K87S active-profile selection from X-Battery mchose_k87s.rs. A present
/// permutation requires base[1] (count) > index; a legacy all-zero order table
/// requires base[1] == 0 or index < base[1]. Malformed tables stop the read.
pub fn k87s_active_profile(base: &[u8]) -> Result<u8, Error> {
    if base.len() != BASE_LEN as usize {
        return Err(Error::short(base.len(), BASE_LEN as usize));
    }
    let index = base[0];
    if index >= 4 || base[1] > 4 {
        return Err(Error::no_reading("K87S active profile header is outside the documented bounds"));
    }
    let slots = &base[2..6];
    let mut sorted = [0u8; 4];
    sorted.copy_from_slice(slots);
    sorted.sort_unstable();
    if sorted == [0, 1, 2, 3] {
        if base[1] > 0 && index < base[1] {
            Ok(slots[index as usize])
        } else {
            Err(Error::no_reading("K87S active profile index is outside the advertised count"))
        }
    } else if slots == [0, 0, 0, 0] {
        if base[1] == 0 || index < base[1] {
            Ok(index)
        } else {
            Err(Error::no_reading("K87S legacy active profile index exceeds the advertised count"))
        }
    } else {
        Err(Error::no_reading("K87S profile order table is neither a permutation nor the legacy zero table"))
    }
}

/// Decode the 64-byte K87S config block: raw low7 level 1..=100, published in
/// the official ten-percent bands (no 1% precision claim); charging unknown.
pub fn parse_k87s_battery(config: &[u8]) -> Result<Reading, Error> {
    if config.len() != CONFIG_BLOCK {
        return Err(Error::short(config.len(), CONFIG_BLOCK));
    }
    let raw = config[BATTERY_BYTE] & 0x7F;
    if raw == 0 {
        return Err(Error::no_reading("K87S reports raw level 0 (placeholder)"));
    }
    if raw > 100 {
        return Err(Error::OutOfRange(raw as i64));
    }
    let band = (((u16::from(raw) + 5) / 10).max(1) * 10).min(100) as u8;
    Ok(Reading::without_charge(
        band,
        format!(
            "MCHOSE K87S config[32] raw {raw}% in official ten-percent band {band}%; charging unknown"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn func_reply(level: u8, input_id: u8, leading_id: Option<u8>) -> Vec<u8> {
        let mut payload = vec![0u8; 64];
        payload[0] = 0xAA;
        payload[1] = 0x05;
        payload[4] = 56;
        payload[8 + BATTERY_BYTE] = level;
        let sum = payload[4..64].iter().fold(0u8, |a, b| a.wrapping_add(*b));
        payload[3] = sum;
        if let Some(id) = leading_id {
            let mut frame = vec![id];
            frame.extend_from_slice(&payload);
            frame
        } else {
            let _ = input_id;
            payload
        }
    }

    fn k87s_reply(command: u8, offset: u16, data: &[u8], input_id: u8) -> Vec<u8> {
        let mut payload = vec![0u8; 64];
        payload[0] = 0xAA;
        payload[1] = command;
        payload[4] = data.len() as u8;
        payload[5..7].copy_from_slice(&offset.to_le_bytes());
        payload[8..8 + data.len()].copy_from_slice(data);
        let mut frame = vec![input_id];
        frame.extend_from_slice(&payload);
        frame
    }

    #[test]
    fn func_request_is_exactly_command_05_offset_zero_length_56() {
        let frame = func_request();
        assert_eq!(frame.len(), 65);
        assert_eq!(&frame[..9], &[0, 0x55, 0x05, 0x00, 0x38, 0x38, 0, 0, 0]);
        assert!(frame[9..].iter().all(|b| *b == 0));
        assert_eq!(frame, request(CMD_CONFIG, 0, CONFIG_LEN).unwrap());
        for (cmd, offset, length) in [
            (0x03u8, 0u16, 56u8),
            (0x06, 0, 56),
            (0x04, 1, 56),
            (0x05, 0, 55),
            (0x05, 64, 8),
            (0x05, 192, 56),
        ] {
            if (cmd, offset, length) == (0x05, 192, 56) {
                assert!(request(cmd, offset, length).is_ok());
            } else {
                assert!(request(cmd, offset, length).is_err(), "{cmd:02X} {offset} {length}");
            }
        }
        assert!(request(0x05, 248, 8).is_ok(), "profile 3 tail is allowlisted");
        assert!(request(0x05, 256, 56).is_err());
    }

    #[test]
    fn func_reply_requires_checksum_echo_and_strips_optional_zero_slot() {
        let payload = func_reply(64, 0, None);
        assert_eq!(parse_func_reply(&payload, 0).unwrap().len(), 64);
        let framed = func_reply(64, 0, Some(0));
        assert_eq!(parse_func_reply(&framed, 0).unwrap()[40], 64);
        let mut bad = payload.clone();
        bad[3] ^= 1;
        assert!(parse_func_reply(&bad, 0).is_err());
        let mut wrong_cmd = payload.clone();
        wrong_cmd[1] = 0x04;
        assert!(parse_func_reply(&wrong_cmd, 0).is_err());
        let mut wrong_len = payload.clone();
        wrong_len[4] = 8;
        assert!(parse_func_reply(&wrong_len, 0).is_err());
        let mut wrong_offset = payload.clone();
        wrong_offset[5] = 1;
        assert!(parse_func_reply(&wrong_offset, 0).is_err());
        let mut nonzero = framed.clone();
        nonzero[0] = 1;
        assert!(parse_func_reply(&nonzero, 0).is_err());
        assert!(parse_func_reply(&payload[..63], 0).is_err());
    }

    #[test]
    fn g75_and_k99_battery_semantics_differ_on_bit_7() {
        let payload = func_reply(0x80 | 64, 0, None);
        let g75 = parse_func_battery(&payload, Model::G75V2).unwrap();
        assert_eq!(g75.battery, 64);
        assert_eq!(g75.charging, Some(true));
        let k99_power = parse_func_battery(&payload, Model::K99V3);
        assert!(matches!(k99_power, Err(Error::NoReading(_))), "K99 external power is not a trusted level");
        let on_battery = func_reply(77, 0, None);
        assert_eq!(parse_func_battery(&on_battery, Model::G75V2).unwrap().charging, Some(false));
        let k99 = parse_func_battery(&on_battery, Model::K99V3).unwrap();
        assert_eq!(k99.battery, 77);
        assert_eq!(k99.charging, None);
        assert!(matches!(parse_func_battery(&func_reply(0, 0, None), Model::G75V2), Err(Error::NoReading(_))));
        assert!(matches!(parse_func_battery(&func_reply(0, 0, None), Model::K99V3), Err(Error::NoReading(_))));
        assert!(matches!(parse_func_battery(&func_reply(101, 0, None), Model::G75V2), Err(Error::OutOfRange(_))));
        assert!(matches!(parse_func_battery(&func_reply(101, 0, None), Model::K99V3), Err(Error::OutOfRange(_))));
        assert!(parse_func_battery(&payload[..63], Model::G75V2).is_err());
    }

    #[test]
    fn k87s_active_profile_requires_consistent_permutation_or_legacy_zero_table() {
        let mut base = vec![0u8; 56];
        base[0] = 1;
        base[1] = 2;
        base[2..6].copy_from_slice(&[2, 0, 3, 1]);
        assert_eq!(k87s_active_profile(&base).unwrap(), 0);
        base[0] = 2;
        assert!(k87s_active_profile(&base).is_err(), "index equals advertised count");
        base[0] = 1;
        base[1] = 0;
        assert!(k87s_active_profile(&base).is_err(), "permutation needs count > 0");
        base[2..6].copy_from_slice(&[0, 0, 0, 0]);
        assert_eq!(k87s_active_profile(&base).unwrap(), 1);
        base[0] = 2;
        assert_eq!(k87s_active_profile(&base).unwrap(), 2, "legacy count 0 admits any index 0..3");
        base[1] = 1;
        assert!(k87s_active_profile(&base).is_err(), "legacy count 1 rejects index 2");
        base[1] = 4;
        assert_eq!(k87s_active_profile(&base).unwrap(), 2);
        base[2..6].copy_from_slice(&[0, 1, 1, 2]);
        assert!(k87s_active_profile(&base).is_err(), "partial table is not repaired");
        base[0] = 4;
        assert!(k87s_active_profile(&base).is_err());
        assert!(k87s_active_profile(&base[..55]).is_err());
    }

    #[test]
    fn k87s_reply_echo_and_ten_percent_bands_are_strict() {
        let data = vec![7u8; 56];
        let framed = k87s_reply(CMD_BASE, 0, &data, 3);
        assert_eq!(parse_k87s_reply(&framed, 3, CMD_BASE, 0, 56).unwrap(), &data[..]);
        assert!(parse_k87s_reply(&framed, 0, CMD_BASE, 0, 56).is_err(), "wrong report id");
        assert!(parse_k87s_reply(&framed[1..], 0, CMD_BASE, 0, 56).is_ok(), "unnumbered input id 0 uses payload directly");
        assert!(parse_k87s_reply(&framed, 3, CMD_CONFIG, 0, 56).is_err());
        assert!(parse_k87s_reply(&framed, 3, CMD_BASE, 64, 56).is_err());
        assert!(parse_k87s_reply(&framed, 3, CMD_BASE, 0, 8).is_err());
        assert!(parse_k87s_reply(&k87s_reply(CMD_BASE, 0, &data, 0), 0, CMD_BASE, 0, 56).is_ok());
        let mut config = [0u8; 64];
        for (raw, expected) in [(1u8, 10u8), (4, 10), (5, 10), (14, 10), (15, 20), (73, 70), (75, 80), (94, 90), (95, 100), (100, 100)] {
            config[32] = raw;
            let reading = parse_k87s_battery(&config).unwrap();
            assert_eq!(reading.battery, expected, "raw {raw}");
            assert_eq!(reading.charging, None);
        }
        config[32] = 0;
        assert!(matches!(parse_k87s_battery(&config), Err(Error::NoReading(_))));
        config[32] = 101;
        assert!(matches!(parse_k87s_battery(&config), Err(Error::OutOfRange(_))));
        config[32] = 0x80 | 73;
        assert_eq!(parse_k87s_battery(&config).unwrap().battery, 70, "high bit is not part of raw level");
        assert!(parse_k87s_battery(&config[..63]).is_err());
    }

    #[test]
    fn candidate_gate_is_exact_for_each_model() {
        let g75 = row_for(VID, PID, PAGE, USAGE, "MCHOSE G75 V2 2.4G").unwrap();
        assert_eq!(g75.model, Model::G75V2);
        let k99 = row_for(VID, PID, PAGE, USAGE, "MCHOSE K99 V3 2.4G").unwrap();
        assert_eq!(k99.model, Model::K99V3);
        let k87s = row_for(VID, PID, PAGE, USAGE, "MCHOSE K87S 2.4G").unwrap();
        assert_eq!(k87s.model, Model::K87S);
        assert_eq!(row_for(VID, PID, PAGE, USAGE, "MCHOSE G87 V2 2.4G").map(|r| r.model), None, "existing G87 path stays separate");
        assert_eq!(row_for(VID, PID, PAGE, USAGE, "MCHOSE K87S 2.4G ").map(|r| r.model), None);
        assert_eq!(row_for(0x5253, PID, PAGE, USAGE, g75.product).map(|r| r.model), None);
        assert!(is_candidate(g75, 65, 65, 0, &[0], &[0], r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a"));
        assert!(!is_candidate(g75, 65, 65, 1, &[0], &[0], r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a"));
        assert!(!is_candidate(g75, 65, 65, 0, &[1], &[0], r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a"));
        assert!(!is_candidate(g75, 65, 64, 0, &[0], &[0], "a"));
        assert!(!is_candidate(g75, 65, 65, 0, &[0], &[1], "a"));
        assert!(is_candidate(k99, 65, 65, 0, &[0], &[0], r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a"));
        assert!(!is_candidate(k99, 65, 65, 0, &[0], &[0], r"\\?\hid#vid_3837&pid_3033&mi_00&col01#a"));
        assert!(!is_candidate(k99, 65, 65, 0, &[0], &[0], r"\\?\hid#vid_3837&pid_3033&col01#a"));
        assert!(!is_candidate(k99, 65, 65, 0, &[1], &[0], r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a"));
        assert!(is_candidate(k87s, 65, 65, 0, &[0], &[0], "a"));
        assert!(is_candidate(k87s, 65, 65, 64, &[5], &[0], "a"));
        assert!(!is_candidate(k87s, 65, 65, 0, &[], &[0], "a"));
        assert!(interface_of(r"\\?\hid#vid_3837&pid_3033&MI_01&col01#a") == Some(1));
        assert!(interface_of(r"\\?\hid#vid_3837&pid_3033&col01#a").is_none());
    }
}
