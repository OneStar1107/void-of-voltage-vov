//! PMO / WOB RDR keyboards (PMO 80, Wave75, P75, Aurora 80).
//!
//! Protocol facts independently re-implemented from the public myfinder notes
//! (which cite the official PMOHub bundle and real captures): shared 36B0:3002
//! 2.4G receiver and wired PIDs 36B0:3004 / 302B / 3009 / 3012 on FF60:0061;
//! unnumbered report 0, both directions exactly 33 or 65 bytes. RDR frames:
//! `[0]=report id 0, [1]=0xAA, [2]=cmd, [3..4]=offset LE, [5]=length`. Start
//! (0x10), device-info (0x12), battery (0x30) and stop (0x11) are the only
//! commands sent; stop is always written after the session. Replies: `AA cmd
//! 00 00 ... 55` with level at [8]. Charging is deliberately unknown (real
//! hardware returned 1 while unplugged at 100%).

use super::{Error, Reading};

pub const ID: &str = "pmo-keyboard";
pub const VID: u16 = 0x36B0;
pub const PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x0061;
pub const RECEIVER_PID: u16 = 0x3002;
pub const CMD_START: u8 = 0x10;
pub const CMD_STOP: u8 = 0x11;
pub const CMD_INFO: u8 = 0x12;
pub const CMD_BATTERY: u8 = 0x30;

pub const WIRED: &[(u16, &str, &str)] = &[
    (0x3004, "PMO Aurora 80", "PMO Aurora 80"),
    (0x302B, "PMO P75", "PMO P75"),
    (0x3009, "PMO Wave75", "PMO Wave75"),
    (0x3012, "PMO 80", "PMO 80"),
];

/// Exact collection + exact bidirectional report proof. 36B0:3002 is the
/// shared receiver; EVO80/EVO75 are filtered out by the caller before this
/// protocol is tried.
pub fn admit(vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16) -> Option<u16> {
    if vid != VID || page != PAGE || usage != USAGE || input_len != output_len {
        return None;
    }
    if input_len != 33 && input_len != 65 {
        return None;
    }
    if pid == RECEIVER_PID || WIRED.iter().any(|(wired_pid, _, _)| *wired_pid == pid) {
        Some(input_len)
    } else {
        None
    }
}

pub fn wired_names(pid: u16) -> Option<(&'static str, &'static str)> {
    WIRED.iter().find(|(wired_pid, _, _)| *wired_pid == pid).map(|(_, zh, en)| (*zh, *en))
}

/// `[0]=0, [1]=0xAA, [2]=cmd, [3..4]=offset LE, [5]=length` + zeros, total report_bytes.
pub fn request(cmd: u8, length: u8, report_bytes: u16) -> Vec<u8> {
    let mut f = vec![0u8; report_bytes as usize];
    let capped = if report_bytes == 33 && length > 26 { 26 } else { length };
    f[0] = 0x00;
    f[1] = 0xAA;
    f[2] = cmd;
    f[3] = 0;
    f[4] = 0;
    f[5] = capped;
    f
}

fn payload<'a>(raw: &'a [u8], report_bytes: u16) -> Option<&'a [u8]> {
    let n = report_bytes as usize;
    if raw.len() == n && raw[0] == 0x00 {
        Some(&raw[1..])
    } else if raw.len() == n - 1 {
        Some(raw)
    } else {
        None
    }
}

pub fn reply<'a>(raw: &'a [u8], cmd: u8, report_bytes: u16) -> Option<&'a [u8]> {
    let p = payload(raw, report_bytes)?;
    if p.len() < 8 || p[0] != 0xAA || p[1] != cmd || p[2] != 0x00 || p[3] != 0x00 || p[7] != 0x55 {
        return None;
    }
    Some(p)
}

/// model name from device-info reply: keyboardType at payload [19], or echoed
/// AA BB <VID LE> <PID LE> at [8..14] for firmwares that report type 0/2.
pub fn model_from_info(raw: &[u8], report_bytes: u16) -> Option<&'static str> {
    let p = reply(raw, CMD_INFO, report_bytes)?;
    if p.len() < 20 {
        return None;
    }
    let kind = p[19];
    match kind {
        101 => return Some("PMO Aurora 80"),
        102 => return Some("PMO P75"),
        103 => return Some("PMO Wave75"),
        151 => return Some("PMO 80"),
        _ => {}
    }
    if p[8] == 0xAA && p[9] == 0xBB {
        let vid = u16::from_le_bytes([p[10], p[11]]);
        let pid = u16::from_le_bytes([p[12], p[13]]);
        if vid == VID {
            return wired_names(pid).map(|(_, en)| en);
        }
    }
    None
}

pub fn battery_from_reply(raw: &[u8], report_bytes: u16) -> Result<u8, Error> {
    let p = reply(raw, CMD_BATTERY, report_bytes)
        .ok_or_else(|| Error::unexpected("not a valid PMO RDR 0x30 reply"))?;
    if p.len() < 9 {
        return Err(Error::short(p.len(), 9));
    }
    let level = p[8];
    if (1..=100).contains(&level) {
        Ok(level)
    } else {
        Err(Error::OutOfRange(level as i64))
    }
}

pub fn reading(level: u8, model: &str) -> Reading {
    Reading::new(level, None, format!("{model} PMO RDR battery -> {level}% (charging unknown)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(mut p: Vec<u8>, rb: u16) -> Vec<u8> {
        let mut f = vec![0u8; rb as usize];
        f[1..1 + p.len()].copy_from_slice(&p);
        p.clear();
        f
    }

    #[test]
    fn admission_is_exact_and_shapes_are_33_or_65() {
        assert_eq!(admit(VID, 0x3002, PAGE, USAGE, 33, 33), Some(33));
        assert_eq!(admit(VID, 0x3012, PAGE, USAGE, 65, 65), Some(65));
        assert_eq!(admit(VID, 0x3012, PAGE, USAGE, 33, 65), None);
        assert_eq!(admit(VID, 0x3012, PAGE, USAGE, 64, 64), None);
        assert_eq!(admit(VID, 0x9999, PAGE, USAGE, 33, 33), None);
    }

    #[test]
    fn frames_and_replies_have_the_rdr_layout() {
        let start = request(CMD_START, 56, 33);
        assert_eq!(&start[..6], &[0, 0xAA, 0x10, 0, 0, 26]);
        let batt = request(CMD_BATTERY, 24, 65);
        assert_eq!(&batt[..6], &[0, 0xAA, 0x30, 0, 0, 24]);
        assert_eq!(batt.len(), 65);
        let mut p = vec![0u8; 32];
        p[0] = 0xAA; p[1] = CMD_BATTERY; p[7] = 0x55; p[8] = 87;
        let raw = pad(p.clone(), 33);
        assert_eq!(battery_from_reply(&raw, 33), Ok(87));
        assert_eq!(battery_from_reply(&p, 33), Ok(87), "hidapi payload without report id");
    }

    #[test]
    fn info_maps_keyboard_type_and_usb_echo() {
        let mut p = vec![0u8; 32];
        p[0] = 0xAA; p[1] = CMD_INFO; p[7] = 0x55; p[19] = 151;
        assert_eq!(model_from_info(&pad(p, 33), 33), Some("PMO 80"));
        let mut echo = vec![0u8; 32];
        echo[0] = 0xAA; echo[1] = CMD_INFO; echo[7] = 0x55;
        echo[8] = 0xAA; echo[9] = 0xBB; echo[10..12].copy_from_slice(&[0xB0, 0x36]);
        echo[12..14].copy_from_slice(&[0x09, 0x30]);
        assert_eq!(model_from_info(&pad(echo, 65), 65), Some("PMO Wave75"));
    }
}
