//! Misiom (觅声) wireless headsets via the official XMOS/JXi audio control driver.
//!
//! Protocol facts independently re-implemented from the public Octans / myfinder
//! notes on the O HUB 1.1.1 desktop driver: the installed Misiom audio driver
//! exposes a control interface reached with DeviceIoControl IOCTL 0x002214D3.
//! A 128-byte request has LE32 values 0x17,0x43,0x17,0x87 at offsets 0/4/8/12
//! and 1 (read) at offset 24. Reply [0]=0x87 & [1]=1..=100 percent, or
//! [0]=[1]=0 meaning the headset is offline. Charging is not exposed.

use super::{Error, Reading};

pub const ID: &str = "misiom-xmos";
pub const IOCTL: u32 = 0x0022_14D3;
pub const BUFFER: usize = 128;
pub const CMD_BATTERY: u8 = 0x87;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: u16,
    pub pid: u16,
    pub zh: &'static str,
    pub en: &'static str,
}

pub const ROWS: &[Row] = &[
    Row { vid: 0x39A5, pid: 0x3D21, zh: "觅声 白羊座 Pro", en: "Misiom Aries Pro" },
    Row { vid: 0x39A5, pid: 0x3D22, zh: "觅声 白羊座 Ultra", en: "Misiom Aries Ultra" },
    Row { vid: 0x39A5, pid: 0x3111, zh: "觅声 白羊座 Ultra 底座", en: "Misiom Aries Ultra Base" },
    Row { vid: 0x39A5, pid: 0x3FF1, zh: "觅声 阿尔法 Pro", en: "Misiom Alpha Pro" },
    Row { vid: 0x3206, pid: 0x7015, zh: "觅声 天蝎座", en: "Misiom Scorpio" },
    Row { vid: 0x3A95, pid: 0x3EE3, zh: "觅声 天蝎座 底座", en: "Misiom Scorpio Base" },
];

pub fn row_for(vid: u16, pid: u16) -> Option<&'static Row> {
    ROWS.iter().find(|row| row.vid == vid && row.pid == pid)
}

pub fn build_request() -> [u8; BUFFER] {
    let mut f = [0u8; BUFFER];
    for (offset, value) in [(0usize, 23u32), (4, 67), (8, 23), (12, CMD_BATTERY as u32), (24, 1)] {
        f[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    f
}

pub fn parse(buf: &[u8]) -> Result<Reading, Error> {
    if buf.len() < 2 {
        return Err(Error::short(buf.len(), 2));
    }
    if buf[0] == 0x00 && buf[1] == 0x00 {
        return Err(Error::no_reading("Misiom headset offline (0x00 0x00)"));
    }
    if buf[0] != CMD_BATTERY || buf[1] == 0 || buf[1] > 100 {
        return Err(Error::unexpected(format!("not a Misiom 0x87 battery reply ({:02X} {:02X})", buf[0], buf[1])));
    }
    Ok(Reading::new(buf[1], None, format!("Misiom driver IOCTL 0x2214D3 battery -> {}% (charging unknown)", buf[1])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_matches_the_ohub_128_byte_layout() {
        let f = build_request();
        assert_eq!(f.len(), 128);
        assert_eq!(&f[0..4], &23u32.to_le_bytes());
        assert_eq!(&f[4..8], &67u32.to_le_bytes());
        assert_eq!(&f[8..12], &23u32.to_le_bytes());
        assert_eq!(&f[12..16], &0x87u32.to_le_bytes());
        assert_eq!(&f[24..28], &1u32.to_le_bytes());
        assert!(f[16..24].iter().all(|b| *b == 0));
    }

    #[test]
    fn reply_parses_percent_and_rejects_offline_and_zero() {
        let mut r = [0u8; 128];
        r[0] = 0x87; r[1] = 86;
        assert_eq!(parse(&r).unwrap().battery, 86);
        r[1] = 0; assert!(parse(&r).is_err(), "0x87 0x00 is not a valid level");
        r[0] = 0; r[1] = 0; assert!(parse(&r).is_err(), "offline");
        r[0] = 0x87; r[1] = 101; assert!(parse(&r).is_err());
    }

    #[test]
    fn aries_pro_row_is_the_reported_39a5_3d21() {
        let row = row_for(0x39A5, 0x3D21).unwrap();
        assert_eq!(row.en, "Misiom Aries Pro");
    }
}
