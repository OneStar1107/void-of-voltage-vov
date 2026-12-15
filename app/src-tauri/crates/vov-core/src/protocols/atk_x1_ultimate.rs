//! ATK X1 Ultimate (X1 大师版) 17-byte vendor report protocol.
//!
//! Facts re-implemented from the MIT-licensed MyATxMouseControl project
//! (src/atk-x1.ts): configuration interface 373B:11D9, usage page 0xFF02,
//! usage 0x0002, 17-byte report id 0x08. Battery command 0x04 answers with the
//! level in byte 6 and a wired/charging flag in byte 7. Checksum of the
//! request is (0x55 - sum(bytes 0..16)) & 0xFF. Only the read-only battery
//! command is sent; no EEPROM/config/polling/DPI writes.

use super::{Error, Reading};

pub const ID: &str = "atk-x1-ultimate";
pub const VID: u16 = 0x373B;
pub const PAGE: u16 = 0xFF02;
pub const USAGE: u16 = 0x0002;
pub const REPORT_LEN: u16 = 17;
pub const REPORT_ID: u8 = 0x08;
pub const CMD_BATTERY: u8 = 0x04;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub pid: u16,
    pub name: &'static str,
    pub conn: &'static str,
}

/// 0x11D9 is the 8K wireless dongle from the public reverse-engineered tool;
/// 0x103D is the same retail model's secondary USB identity (catalogue only).
pub const ROWS: &[Row] = &[
    Row { pid: 0x11D9, name: "ATK 8K 大师版鼠标", conn: "rf" },
    Row { pid: 0x11B6, name: "ATK A9 大师版", conn: "usb" },
    Row { pid: 0x103D, name: "ATK X1 大师版", conn: "usb" },
];

/// Product-string hint for the shared 11D9 8K dongle, which pairs with either
/// the A9 Ultimate (master) or X1 Ultimate. Wired 11B6 is A9 Ultimate by PID.
pub fn display_names(row: &Row, product: &str) -> (&'static str, &'static str) {
    let lower = product.to_ascii_lowercase();
    if row.pid == 0x11D9 {
        if lower.contains("a9") {
            return ("ATK A9 大师版", "ATK A9 Ultimate");
        }
        if lower.contains("x1") {
            return ("ATK X1 大师版", "ATK X1 Ultimate");
        }
        return ("ATK 8K 大师版鼠标", "ATK 8K Ultimate mouse");
    }
    (row.name, row.name)
}

pub fn admit(vid: u16, pid: u16, page: u16, usage: u16, input_len: u16, output_len: u16) -> Option<&'static Row> {
    if vid != VID || page != PAGE || usage != USAGE || input_len != REPORT_LEN || output_len != REPORT_LEN {
        return None;
    }
    ROWS.iter().find(|row| row.pid == pid)
}

pub fn request() -> [u8; 17] {
    let mut f = [0u8; 17];
    f[0] = REPORT_ID;
    f[1] = CMD_BATTERY;
    let sum: u8 = f[..16].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    f[16] = 0x55u8.wrapping_sub(sum);
    f
}

pub fn parse(raw: &[u8]) -> Result<Reading, Error> {
    if raw.len() < 17 {
        return Err(Error::short(raw.len(), 17));
    }
    if raw == request() {
        return Err(Error::unexpected("ATK X1 Ultimate request echoed back"));
    }
    if (raw[0] == 0x08 || raw[0] == 0x09) && raw[1] == CMD_BATTERY {
        let level = raw[6];
        let flag = raw[7];
        if level == 0 || level > 100 {
            return Err(Error::no_reading(format!("ATK Ultimate battery level {level} (asleep/offline)")));
        }
        if flag > 2 {
            return Err(Error::unexpected(format!("ATK Ultimate charge flag {flag} not 0/1/2")));
        }
        let charging = Some(flag != 0);
        return Ok(Reading::new(level, charging,
            format!("ATK Ultimate 0x08/0x04 battery -> {level}% (charge flag {flag})")));
    }
    Err(Error::unexpected("not an ATK Ultimate 0x08/0x04 battery reply"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_is_the_documented_17_byte_read_only_frame() {
        let r = request();
        assert_eq!(&r[..3], &[0x08, 0x04, 0x00]);
        assert_eq!(r[16], (0x55u8.wrapping_sub(0x08 + 0x04)));
        assert!(r[2..16].iter().all(|b| *b == 0));
    }

    #[test]
    fn admission_is_exact() {
        assert_eq!(admit(VID, 0x11D9, PAGE, USAGE, 17, 17).unwrap().conn, "rf");
        assert_eq!(admit(VID, 0x11B6, PAGE, USAGE, 17, 17).unwrap().name, "ATK A9 大师版");
        assert_eq!(admit(VID, 0x103D, PAGE, USAGE, 17, 17).unwrap().conn, "usb");
        assert!(admit(VID, 0x11D9, PAGE, USAGE, 16, 17).is_none());
        assert!(admit(VID, 0x11D9, 0xFF04, USAGE, 17, 17).is_none());
        assert!(admit(VID, 0x10D8, PAGE, USAGE, 17, 17).is_none());
    }

    #[test]
    fn battery_reply_reads_level_and_wired_flag() {
        let mut r = vec![0u8; 17];
        r[0] = 0x08; r[1] = 0x04; r[6] = 63; r[7] = 0;
        let x = parse(&r).unwrap();
        assert_eq!((x.battery, x.charging), (63, Some(false)));
        r[7] = 1;
        assert_eq!(parse(&r).unwrap().charging, Some(true));
        r[7] = 2;
        assert_eq!(parse(&r).unwrap().charging, Some(true));
        r[0] = 0x09;
        assert_eq!(parse(&r).unwrap().battery, 63);
        r[0] = 0x08;
        r[6] = 0; assert!(parse(&r).is_err(), "sleep/offline 0 is not 0%");
        r[6] = 101; assert!(parse(&r).is_err());
        assert!(parse(&request()).is_err(), "echo rejected");
        r[6] = 50; r[7] = 3; assert!(parse(&r).is_err());
    }

    #[test]
    fn shared_dongle_name_uses_the_product_hint() {
        let row = admit(VID, 0x11D9, PAGE, USAGE, 17, 17).unwrap();
        assert_eq!(display_names(row, "ATK A9 Ultimate 8K Dongle").0, "ATK A9 大师版");
        assert_eq!(display_names(row, "ATK X1 Ultimate").0, "ATK X1 大师版");
        let wired = admit(VID, 0x11B6, PAGE, USAGE, 17, 17).unwrap();
        assert_eq!(display_names(wired, "").0, "ATK A9 大师版");
    }
}
