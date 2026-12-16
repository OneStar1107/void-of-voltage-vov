//! AJAZZ / EWEADN wireless mouse and keyboard battery family.
//!
//! Four reply layouts are implemented here, each as a pure parser:
//! - AJAZZ 0x10: a short `C0 01 <pct>` status or a 32-byte `10 00 01 0B` reply
//!   with `sum(bytes 4..=30)` at byte 31; level at byte 13 and a charge-state
//!   byte at 14 (0 means charging, non-zero means discharging).
//! - AJAZZ 0x05: a 64-byte output report `F7 00 ..`; the reply starts with 0x05
//!   and carries the level at byte 3.
//! - mkbms: `55 AA 80 20 <flags> <pct> <link>` (optionally led by report id 0).
//!   Flags bit 7 means external power and bit 6 (with bit 7) means full.
//! - EWEADN 0x30: 33-byte report `00 <cmd> .. <sum(cmd frame bytes 5..=31)>`
//!   with reply forms C0 (awake/state), D1 (level only), C1 (level + charge
//!   byte), and 30/10 (status 00, level byte 13, charge byte 12).
//!
//! Only read-only battery queries are built. Replies that say the device is
//! asleep/offline become `Error::NoReading`; a zero level never becomes a
//! fabricated reading; a full battery is reported as 100% with charging=true.

use super::{Error, Reading};

/// Protocol id used for scanner diagnostics.
pub const ID: &str = "ajazz";
/// PID value that matches any product id on the listed VID.
pub const WILDCARD_PID: u16 = 0xFFFF;
/// Interface value that matches any collection interface.
pub const ANY_INTERFACE: i8 = -1;

/// The four reply layouts of this device family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// AJAZZ 0x10 report (33-byte output).
    Ajazz0x10,
    /// AJAZZ 0x05 report (64-byte output).
    Ajazz0x05,
    /// mkbms-style 55 AA 80 20 reply on three wildcard-PID VIDs.
    Mkbms,
    /// EWEADN 0x30 / 0x10 command pair with the 33-byte output report.
    Eweadn0x30,
}

/// One verified collection row.
///
/// Matching wildcards mirror the protocol table facts: `pid == 0xFFFF` means
/// any product id, `usage_page == 0` or `usage == 0` means any value, and
/// `interface == -1` means any interface. Every non-wildcard field must agree,
/// so a wildcard-PID row still requires its exact usage page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub brand: &'static str,
    pub name: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub interface: i8,
    pub kind: &'static str,
    pub conn: &'static str,
    pub variant: Variant,
}

impl Row {
    /// Whether this row describes the given HID collection.
    pub fn matches(
        &self,
        vid: u16,
        pid: u16,
        usage_page: u16,
        usage: u16,
        interface: i8,
    ) -> bool {
        self.vid == vid
            && (self.pid == WILDCARD_PID || self.pid == pid)
            && (self.usage_page == 0 || self.usage_page == usage_page)
            && (self.usage == 0 || self.usage == usage)
            && (self.interface < 0 || self.interface == interface)
    }

    /// Specific rows win over wildcard rows when more than one matches.
    fn specificity(&self) -> u8 {
        let mut score = 0u8;
        if self.pid != WILDCARD_PID {
            score += 8;
        }
        if self.usage_page != 0 {
            score += 4;
        }
        if self.usage != 0 {
            score += 2;
        }
        if self.interface >= 0 {
            score += 1;
        }
        score
    }
}

/// Every documented collection row for these four variants.
pub const ROWS: &[Row] = &[
    // mkbms: wildcard PID, but the usage page 0xFF01 is still required.
    Row {
        brand: "AJAZZ",
        name: "AJAZZ Wireless (mkbms)",
        vid: 0x0C45,
        pid: WILDCARD_PID,
        usage_page: 0xFF01,
        usage: 0x0000,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Mkbms,
    },
    Row {
        brand: "AJAZZ",
        name: "AJAZZ Wireless (mkbms)",
        vid: 0x3554,
        pid: WILDCARD_PID,
        usage_page: 0xFF01,
        usage: 0x0000,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Mkbms,
    },
    Row {
        brand: "AJAZZ",
        name: "AJAZZ Wireless (mkbms)",
        vid: 0x1A2C,
        pid: WILDCARD_PID,
        usage_page: 0xFF01,
        usage: 0x0000,
        interface: ANY_INTERFACE,
        kind: "keyboard",
        conn: "rf",
        variant: Variant::Mkbms,
    },
    // EWEADN 0x30 rows.
    Row {
        brand: "LEOBOG",
        name: "LEOBOG GM2 Wireless Mouse",
        vid: 0x249A,
        pid: 0x5C2F,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 Lite",
        vid: 0x248A,
        pid: 0x5C2F,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 Lite",
        vid: 0x248A,
        pid: 0x5C2F,
        usage_page: 0x0001,
        usage: 0x0000,
        interface: 2,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 Lite",
        vid: 0x249A,
        pid: 0x5C2F,
        usage_page: 0x0001,
        usage: 0x0000,
        interface: 2,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 Lite (Wired)",
        vid: 0x248A,
        pid: 0x5C2E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 Lite (Wired)",
        vid: 0x249A,
        pid: 0x5C2E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "LEOBOG",
        name: "LEOBOG GM2 Mouse (Wired)",
        vid: 0x248A,
        pid: 0x5D2E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 (Wired)",
        vid: 0x248A,
        pid: 0x5E2E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "Valkyrie",
        name: "VK M3 (Wired)",
        vid: 0x249A,
        pid: 0x5E2E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "EWEADN",
        name: "EWEADN S9/H2 Receiver",
        vid: 0x089D,
        pid: 0x062F,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Eweadn0x30,
    },
    Row {
        brand: "EWEADN",
        name: "EWEADN Wireless (Wired)",
        vid: 0x088D,
        pid: 0x062E,
        usage_page: 0xFF01,
        usage: 0x0010,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Eweadn0x30,
    },
    // AJAZZ 0x10 rows. The 0 usage page/usage pair means any collection usage.
    Row {
        brand: "AJAZZ",
        name: "AJAZZ AJ179 V2 MAX",
        vid: 0x249A,
        pid: 0x5C2F,
        usage_page: 0x0000,
        usage: 0x0000,
        interface: 2,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Ajazz0x10,
    },
    Row {
        brand: "AJAZZ",
        name: "AJAZZ Wireless (Wired)",
        vid: 0x248A,
        pid: 0x5D2E,
        usage_page: 0x0000,
        usage: 0x0000,
        interface: 2,
        kind: "mouse",
        conn: "usb",
        variant: Variant::Ajazz0x10,
    },
    // AJAZZ 0x05 row.
    Row {
        brand: "Angry Miao",
        name: "AM Infinity 8K",
        vid: 0x3151,
        pid: 0x5007,
        usage_page: 0x0000,
        usage: 0x0000,
        interface: ANY_INTERFACE,
        kind: "mouse",
        conn: "rf",
        variant: Variant::Ajazz0x05,
    },
];

/// Look up the most specific row matching a HID collection. Wildcard fields
/// keep their documented constraints (in particular the usage page), and a
/// fully specified row always wins over a wildcard row.
pub fn lookup(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    interface: i8,
) -> Option<&'static Row> {
    ROWS.iter()
        .filter(|row| row.matches(vid, pid, usage_page, usage, interface))
        .max_by_key(|row| row.specificity())
}

/// Build the AJAZZ 0x10 query: report id 0x10, command bytes 01 0B at 2..4.
pub fn build_ajazz_0x10_query() -> [u8; 33] {
    let mut frame = [0u8; 33];
    frame[0] = 0x10;
    frame[2] = 0x01;
    frame[3] = 0x0B;
    frame
}

/// Build the AJAZZ 0x05 query: report id 0xF7 followed by zero padding.
pub fn build_ajazz_0x05_query() -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = 0xF7;
    frame
}

/// Build the mkbms output-interrupt query. A collection with a 64-byte Output
/// report receives `55 AA 80` at offset 0; a 65-byte Output report carries a
/// leading zero report id and the magic at offset 1. Larger lengths are capped
/// at 65; shorter than 64 is rejected.
pub fn build_mkbms_query(report_len: usize) -> Result<Vec<u8>, Error> {
    if report_len < 64 {
        return Err(Error::short(report_len, 64));
    }
    let len = if report_len >= 65 { 65 } else { 64 };
    let mut frame = vec![0u8; len];
    let at = if len == 65 { 1 } else { 0 };
    frame[at] = 0x55;
    frame[at + 1] = 0xAA;
    frame[at + 2] = 0x80;
    Ok(frame)
}

fn sum_byte(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0u32, |acc, byte| (acc + *byte as u32) & 0xFF) as u8
}

/// Build the 33-byte EWEADN 0x30 query: report id 0, command at byte 1, and
/// the byte sum of offsets 5..=31 at byte 32.
pub fn build_eweadn_query(cmd: u8) -> [u8; 33] {
    let mut frame = [0u8; 33];
    frame[0] = 0x00;
    frame[1] = cmd;
    let check = sum_byte(&frame[5..=31]);
    frame[32] = check;
    frame
}

/// Order in which the two command bytes are tried for a product id. The
/// 0x249A and 0x248A products answer 0x10 first; other VIDs try 0x30 first.
pub fn eweadn_command_order(vid: u16) -> [u8; 2] {
    if vid == 0x249A || vid == 0x248A {
        [0x10, 0x30]
    } else {
        [0x30, 0x10]
    }
}

/// Wire form of the EWEADN query for a collection's Output report length.
/// A 32-byte collection gets the 32-byte payload without the report-id byte.
/// Reports of 33..=65 bytes keep their declared length (the 33-byte frame is
/// zero-padded); anything longer than 65 falls back to the 33-byte frame.
/// Shorter than 32 is rejected.
pub fn eweadn_wire_query(cmd: u8, report_len: usize) -> Result<Vec<u8>, Error> {
    if report_len < 32 {
        return Err(Error::short(report_len, 32));
    }
    let frame = build_eweadn_query(cmd);
    if report_len == 32 {
        return Ok(frame[1..].to_vec());
    }
    let len = if report_len <= 65 { report_len } else { 33 };
    if len <= 33 {
        Ok(frame[..len].to_vec())
    } else {
        let mut wire = vec![0u8; len];
        wire[..33].copy_from_slice(&frame);
        Ok(wire)
    }
}

/// Parse the AJAZZ 0x10 reply. Short form: `C0 01 <pct>` (no charge field).
/// Long form: a 32-byte `10 00 01 0B` frame with a byte-31 checksum over
/// bytes 4..=30, level at byte 13 and charge state at byte 14 (0 = charging).
pub fn parse_ajazz_0x10(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 3 {
        return Err(Error::short(reply.len(), 3));
    }
    if reply[0] == 0xC0 && reply[1] == 0x01 {
        let level = reply[2];
        if level == 0 {
            return Err(Error::no_reading("AJAZZ 0x10 C0 01 status reports level 0"));
        }
        if level > 100 {
            return Err(Error::OutOfRange(level as i64));
        }
        return Ok(Reading::without_charge(
            level,
            format!("AJAZZ 0x10 C0 01 status: level {level}% at byte 2 (no charge field)"),
        ));
    }
    if reply.len() < 32 {
        return Err(Error::short(reply.len(), 32));
    }
    if reply[0] != 0x10 || reply[1] != 0x00 || reply[2] != 0x01 || reply[3] != 0x0B {
        return Err(Error::unexpected(format!(
            "AJAZZ 0x10 header {:02X} {:02X} {:02X} {:02X}",
            reply[0], reply[1], reply[2], reply[3]
        )));
    }
    let expected = sum_byte(&reply[4..=30]);
    if reply[31] != expected {
        return Err(Error::unexpected(format!(
            "AJAZZ 0x10 checksum {:02X} != frame sum {:02X}",
            reply[31], expected
        )));
    }
    let level = reply[13];
    if level == 0 {
        return Err(Error::no_reading("AJAZZ 0x10 long reply reports level 0"));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let charging = reply[14] == 0;
    let state = if charging { "charging" } else { "discharging" };
    Ok(Reading::new(
        level,
        Some(charging),
        format!(
            "AJAZZ 0x10 10 00 01 0B reply: level {level}% at byte 13, state byte 14={:02X} ({state})",
            reply[14]
        ),
    ))
}

/// Parse the AJAZZ 0x05 reply: report id 0x05, level at byte 3. The layout has
/// no charging field, so the reading carries no charge claim.
pub fn parse_ajazz_0x05(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 4 {
        return Err(Error::short(reply.len(), 4));
    }
    if reply[0] != 0x05 {
        return Err(Error::unexpected(format!(
            "AJAZZ 0x05 report id {:02X}",
            reply[0]
        )));
    }
    let level = reply[3];
    if level == 0 {
        return Err(Error::no_reading("AJAZZ 0x05 reply reports level 0"));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    Ok(Reading::without_charge(
        level,
        format!("AJAZZ 0x05 reply: level {level}% at byte 3 (no charge field)"),
    ))
}

/// Parse the mkbms reply: `55 AA 80 20 <flags> <pct> <link>`, optionally led
/// by report id 0 (then the frame is one byte longer). Flags bit 7 means the
/// device is on external power, and bit 6 together with bit 7 means full.
/// Full reports 100% regardless of the stale percentage byte; on external
/// power (charging or full) `charging` is true, otherwise false.
pub fn parse_mkbms(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 40 {
        return Err(Error::short(reply.len(), 40));
    }
    let body: &[u8] = if reply.len() >= 41
        && reply[0] == 0x00
        && reply[1] == 0x55
        && reply[3] == 0x80
    {
        &reply[1..]
    } else {
        reply
    };
    if body[0] != 0x55 || body[2] != 0x80 || body[3] != 0x20 {
        return Err(Error::unexpected(format!(
            "mkbms header {:02X} {:02X} {:02X} {:02X}",
            body[0], body[1], body[2], body[3]
        )));
    }
    let flags = body[4];
    let plugged = flags & 0x80 != 0;
    let full = plugged && (flags & 0x40 != 0);
    let level = if full { 100 } else { body[5] };
    if level == 0 {
        return Err(Error::no_reading("mkbms reply reports level 0"));
    }
    if level > 100 {
        return Err(Error::OutOfRange(level as i64));
    }
    let state = if full {
        "full"
    } else if plugged {
        "charging"
    } else {
        "discharging"
    };
    let link = match body[6] {
        1 | 3 => "wired",
        2 => "2.4G",
        _ => "unknown link",
    };
    Ok(Reading::new(
        level,
        Some(plugged),
        format!(
            "mkbms reply: level {level}% at byte 5, flags {:02X} ({state}, {link}), link byte {:02X}",
            flags, body[6]
        ),
    ))
}

fn eweadn_note(cmd: u8, state: &str, level: u8, charge_byte: Option<u8>) -> String {
    match charge_byte {
        Some(byte) => format!(
            "EWEADN {cmd:02X} reply: level {level}% at byte 13, charge byte 12={byte:02X} ({state})"
        ),
        None => format!("EWEADN {cmd:02X} reply: level {level}% at byte 13"),
    }
}

/// Parse an EWEADN 0x30 / 0x10 reply. A leading zero report-id byte is
/// accepted when byte 1 is one of the documented command bytes. Returns:
/// - `C0`: byte 1 zero means asleep; otherwise level at C0+2 and state at C0+3
///   (0 discharging, 1 charging, 2 full, >2 rejected);
/// - `D1 01`: level at byte 2, no charging field;
/// - `C1`: level at byte 2 and charge byte at byte 3;
/// - `30` / `10` status 00: level at byte 13, charge byte at byte 12. Status
///   02 means asleep/offline, and a 0x10 reply with byte 14 zero is asleep.
pub fn parse_eweadn_0x30(reply: &[u8]) -> Result<Reading, Error> {
    if reply.len() < 3 {
        return Err(Error::short(reply.len(), 3));
    }
    let body: &[u8] = if reply.len() >= 4
        && reply[0] == 0x00
        && matches!(reply[1], 0x30 | 0x10 | 0xD1 | 0xC1 | 0xC0)
    {
        &reply[1..]
    } else {
        reply
    };
    let skipped = reply.len() - body.len();
    match body[0] {
        0xC0 => {
            if body.len() < 4 {
                return Err(Error::short(reply.len(), skipped + 4));
            }
            if body[1] == 0x00 {
                return Err(Error::no_reading("EWEADN C0 reply: device asleep"));
            }
            let level = body[2];
            if level == 0 {
                return Err(Error::no_reading("EWEADN C0 reply reports level 0"));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            let state = body[3];
            if state > 2 {
                return Err(Error::OutOfRange(state as i64));
            }
            let charging = state != 0;
            let name = match state {
                0 => "discharging",
                1 => "charging",
                _ => "full",
            };
            Ok(Reading::new(
                level,
                Some(charging),
                format!(
                    "EWEADN C0 reply: level {level}% at C0+2, state byte C0+3={state} ({name})"
                ),
            ))
        }
        0xD1 if body.len() >= 3 && body[1] == 0x01 => {
            let level = body[2];
            if level == 0 {
                return Err(Error::no_reading("EWEADN D1 01 reply reports level 0"));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            Ok(Reading::without_charge(
                level,
                format!("EWEADN D1 01 reply: level {level}% at byte 2 (no charge field)"),
            ))
        }
        0xC1 => {
            if body.len() < 4 {
                return Err(Error::short(reply.len(), skipped + 4));
            }
            let level = body[2];
            if level == 0 {
                return Err(Error::no_reading("EWEADN C1 reply reports level 0"));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            let charging = body[3] != 0;
            let state = if charging { "charging" } else { "discharging" };
            Ok(Reading::new(
                level,
                Some(charging),
                format!(
                    "EWEADN C1 reply: level {level}% at byte 2, charge byte 3={:02X} ({state})",
                    body[3]
                ),
            ))
        }
        0x30 | 0x10 => {
            if body.len() >= 2 && body[1] == 0x02 {
                return Err(Error::no_reading(format!(
                    "EWEADN {:02X} status 02: device asleep/offline",
                    body[0]
                )));
            }
            if body.len() < 15 {
                return Err(Error::short(reply.len(), skipped + 15));
            }
            let cmd = body[0];
            if body[1] != 0x00 {
                return Err(Error::unexpected(format!(
                    "EWEADN {cmd:02X} reply status byte {:02X} != 00",
                    body[1]
                )));
            }
            if cmd == 0x10 && body[14] == 0x00 {
                return Err(Error::no_reading(
                    "EWEADN 0x10 reply has byte 14 zero: device asleep/offline",
                ));
            }
            let level = body[13];
            if level == 0 {
                return Err(Error::no_reading(format!(
                    "EWEADN {cmd:02X} reply reports level 0"
                )));
            }
            if level > 100 {
                return Err(Error::OutOfRange(level as i64));
            }
            let charging = body[12] != 0;
            let state = if charging { "charging" } else { "discharging" };
            let dev: String = body[4..8]
                .iter()
                .filter(|byte| (32..127).contains(*byte))
                .map(|byte| *byte as char)
                .collect();
            let note = if dev.is_empty() {
                eweadn_note(cmd, state, level, Some(body[12]))
            } else {
                format!(
                    "EWEADN {cmd:02X} reply dev {dev}: level {level}% at byte 13, charge byte 12={:02X} ({state})",
                    body[12]
                )
            };
            Ok(Reading::new(level, Some(charging), note))
        }
        0xD1 => Err(Error::unexpected(format!(
            "EWEADN D1 reply with status byte {:02X}",
            body[1]
        ))),
        other => Err(Error::unexpected(format!(
            "EWEADN 0x30 unknown command byte {other:02X}"
        ))),
    }
}

/// Parse one reply for the chosen family variant.
pub fn parse(variant: Variant, reply: &[u8]) -> Result<Reading, Error> {
    match variant {
        Variant::Ajazz0x10 => parse_ajazz_0x10(reply),
        Variant::Ajazz0x05 => parse_ajazz_0x05(reply),
        Variant::Mkbms => parse_mkbms(reply),
        Variant::Eweadn0x30 => parse_eweadn_0x30(reply),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ajazz_0x10_long(level: u8, charge_byte: u8) -> [u8; 32] {
        let mut frame = [0u8; 32];
        frame[0] = 0x10;
        frame[2] = 0x01;
        frame[3] = 0x0B;
        frame[13] = level;
        frame[14] = charge_byte;
        frame[31] = sum_byte(&frame[4..=30]);
        frame
    }

    fn mkbms(flags: u8, level: u8, link: u8) -> [u8; 40] {
        let mut frame = [0u8; 40];
        frame[0] = 0x55;
        frame[1] = 0xAA;
        frame[2] = 0x80;
        frame[3] = 0x20;
        frame[4] = flags;
        frame[5] = level;
        frame[6] = link;
        frame
    }

    fn eweadn_main(cmd: u8, level: u8, charge: u8, tail: u8) -> Vec<u8> {
        let mut body = vec![0u8; 15];
        body[0] = cmd;
        body[4..8].copy_from_slice(b"AB12");
        body[12] = charge;
        body[13] = level;
        body[14] = tail;
        body
    }

    #[test]
    fn ajazz_0x10_short_status_has_no_charge_field() {
        let reading = parse_ajazz_0x10(&[0xC0, 0x01, 55]).unwrap();
        assert_eq!((reading.battery, reading.charging, reading.on_power), (55, None, false));
        let top = parse_ajazz_0x10(&[0xC0, 0x01, 100, 0x99]).unwrap();
        assert_eq!(top.battery, 100);
        assert_eq!(top.charging, None);
        let one = parse_ajazz_0x10(&[0xC0, 0x01, 1, 0xAA]).unwrap();
        assert_eq!(one.battery, 1);
        // The short layout starts with C0 01 directly; a report-id prefix is not part of it.
        assert!(matches!(
            parse_ajazz_0x10(&[0x00, 0xC0, 0x01, 1]),
            Err(Error::ShortReport { .. })
        ));
    }

    #[test]
    fn ajazz_0x10_long_reply_maps_charge_byte_zero_to_charging() {
        let charging = parse_ajazz_0x10(&ajazz_0x10_long(66, 0x00)).unwrap();
        assert_eq!((charging.battery, charging.charging, charging.on_power), (66, Some(true), false));
        let discharging = parse_ajazz_0x10(&ajazz_0x10_long(66, 0x07)).unwrap();
        assert_eq!(discharging.charging, Some(false));
        let top = parse_ajazz_0x10(&ajazz_0x10_long(100, 0x01)).unwrap();
        assert_eq!(top.battery, 100);
        assert_eq!(parse_ajazz_0x10(&ajazz_0x10_long(1, 0x00)).unwrap().battery, 1);
    }

    #[test]
    fn ajazz_0x10_rejects_bad_checksum_header_short_and_bad_levels() {
        let mut bad_sum = ajazz_0x10_long(50, 0);
        bad_sum[13] = 51; // checksum not recomputed
        assert!(matches!(parse_ajazz_0x10(&bad_sum), Err(Error::Unexpected { .. })));
        let mut bad_header = ajazz_0x10_long(50, 0);
        bad_header[3] = 0x0C;
        assert!(matches!(parse_ajazz_0x10(&bad_header), Err(Error::Unexpected { .. })));
        let mut bad_b1 = ajazz_0x10_long(50, 0);
        bad_b1[1] = 0x01;
        assert!(matches!(parse_ajazz_0x10(&bad_b1), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_ajazz_0x10(&[0x10, 0x00, 0x01]), Err(Error::ShortReport { .. })));
        assert!(matches!(parse_ajazz_0x10(&[0x10, 0x01]), Err(Error::ShortReport { .. })));
        assert!(matches!(parse_ajazz_0x10(&[0xC0, 0x01, 101]), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_ajazz_0x10(&ajazz_0x10_long(101, 0)), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_ajazz_0x10(&ajazz_0x10_long(0, 0)), Err(Error::NoReading(_))));
        assert!(matches!(parse_ajazz_0x10(&[0xC0, 0x01, 0]), Err(Error::NoReading(_))));
    }

    #[test]
    fn ajazz_0x05_query_and_reply_edges() {
        let query = build_ajazz_0x05_query();
        assert_eq!(query.len(), 64);
        assert_eq!(query[0], 0xF7);
        assert!(query[1..].iter().all(|byte| *byte == 0));
        let reading = parse_ajazz_0x05(&[0x05, 0x00, 0x00, 88, 0x00]).unwrap();
        assert_eq!((reading.battery, reading.charging, reading.on_power), (88, None, false));
        assert_eq!(parse_ajazz_0x05(&[0x05, 0xFF, 0xFF, 100]).unwrap().battery, 100);
        assert_eq!(parse_ajazz_0x05(&[0x05, 0, 0, 1]).unwrap().battery, 1);
        assert!(matches!(parse_ajazz_0x05(&[0x05, 0, 0, 0]), Err(Error::NoReading(_))));
        assert!(matches!(parse_ajazz_0x05(&[0x05, 0, 0, 101]), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_ajazz_0x05(&[0x04, 0, 0, 50]), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_ajazz_0x05(&[0x05, 0, 0]), Err(Error::ShortReport { .. })));
    }

    #[test]
    fn ajazz_0x10_query_has_only_the_documented_bytes() {
        let query = build_ajazz_0x10_query();
        assert_eq!(query.len(), 33);
        assert_eq!(&query[..4], &[0x10, 0x00, 0x01, 0x0B]);
        assert!(query[4..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn mkbms_flags_map_to_charge_full_and_discharge() {
        let charging = parse_mkbms(&mkbms(0x80, 42, 2)).unwrap();
        assert_eq!((charging.battery, charging.charging, charging.on_power), (42, Some(true), false));
        let full = parse_mkbms(&mkbms(0xC0, 0, 1)).unwrap();
        assert_eq!((full.battery, full.charging, full.on_power), (100, Some(true), false));
        assert!(full.note.contains("full"));
        // A full flag wins over a stale percentage byte, even above 100.
        assert_eq!(parse_mkbms(&mkbms(0xC0, 200, 1)).unwrap().battery, 100);
        let discharging = parse_mkbms(&mkbms(0x00, 77, 2)).unwrap();
        assert_eq!((discharging.battery, discharging.charging), (77, Some(false)));
        // Bit 6 alone is not "full" and not external power.
        let odd = parse_mkbms(&mkbms(0x40, 77, 2)).unwrap();
        assert_eq!((odd.battery, odd.charging), (77, Some(false)));
        assert_eq!(parse_mkbms(&mkbms(0x80, 100, 2)).unwrap().battery, 100);
        assert_eq!(parse_mkbms(&mkbms(0x80, 1, 2)).unwrap().battery, 1);
    }

    #[test]
    fn mkbms_accepts_the_leading_zero_report_id_variant() {
        let base = mkbms(0x80, 64, 1);
        let mut prefixed = vec![0u8];
        prefixed.extend_from_slice(&base);
        assert_eq!(prefixed.len(), 41);
        let reading = parse_mkbms(&prefixed).unwrap();
        assert_eq!((reading.battery, reading.charging, reading.on_power), (64, Some(true), false));
        // Without the 41st byte the zero prefix is not skipped.
        let short_prefixed = &prefixed[..40];
        assert!(matches!(parse_mkbms(short_prefixed), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn mkbms_rejects_short_bad_header_and_bad_levels() {
        assert!(matches!(parse_mkbms(&[0u8; 39]), Err(Error::ShortReport { got: 39, need: 40 })));
        let mut bad = mkbms(0x80, 50, 2);
        bad[3] = 0x21;
        assert!(matches!(parse_mkbms(&bad), Err(Error::Unexpected { .. })));
        let mut bad = mkbms(0x80, 50, 2);
        bad[2] = 0x81;
        assert!(matches!(parse_mkbms(&bad), Err(Error::Unexpected { .. })));
        let mut bad = mkbms(0x80, 50, 2);
        bad[0] = 0x54;
        assert!(matches!(parse_mkbms(&bad), Err(Error::Unexpected { .. })));
        assert!(matches!(parse_mkbms(&mkbms(0x80, 101, 2)), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_mkbms(&mkbms(0x00, 101, 2)), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_mkbms(&mkbms(0x80, 0, 2)), Err(Error::NoReading(_))));
        assert!(matches!(parse_mkbms(&mkbms(0x00, 0, 2)), Err(Error::NoReading(_))));
    }

    #[test]
    fn mkbms_query_places_the_magic_at_the_report_id_aware_offset() {
        let q64 = build_mkbms_query(64).unwrap();
        assert_eq!(q64.len(), 64);
        assert_eq!(&q64[..3], &[0x55, 0xAA, 0x80]);
        assert!(q64[3..].iter().all(|byte| *byte == 0));
        let q65 = build_mkbms_query(65).unwrap();
        assert_eq!(q65.len(), 65);
        assert_eq!(&q65[..4], &[0x00, 0x55, 0xAA, 0x80]);
        assert!(q65[4..].iter().all(|byte| *byte == 0));
        assert!(matches!(build_mkbms_query(63), Err(Error::ShortReport { got: 63, need: 64 })));
        assert_eq!(build_mkbms_query(80).unwrap().len(), 65);
    }

    #[test]
    fn eweadn_query_and_command_order() {
        let query = build_eweadn_query(0x30);
        assert_eq!(query.len(), 33);
        assert_eq!((query[0], query[1], query[32]), (0x00, 0x30, 0x00));
        assert!(query[2..32].iter().all(|byte| *byte == 0));
        let sum: u32 = query[5..=31].iter().map(|byte| *byte as u32).sum();
        assert_eq!(query[32], (sum & 0xFF) as u8);
        assert_eq!(eweadn_command_order(0x249A), [0x10, 0x30]);
        assert_eq!(eweadn_command_order(0x248A), [0x10, 0x30]);
        assert_eq!(eweadn_command_order(0x089D), [0x30, 0x10]);
        assert_eq!(eweadn_command_order(0x088D), [0x30, 0x10]);
        let wire32 = eweadn_wire_query(0x10, 32).unwrap();
        assert_eq!(wire32.len(), 32);
        assert_eq!((wire32[0], wire32[31]), (0x10, 0x00));
        let wire33 = eweadn_wire_query(0x10, 33).unwrap();
        assert_eq!(wire33.len(), 33);
        assert_eq!((wire33[0], wire33[1], wire33[32]), (0x00, 0x10, 0x00));
        // 33..=65-byte reports keep their declared length and are zero-padded.
        let wire40 = eweadn_wire_query(0x10, 40).unwrap();
        assert_eq!(wire40.len(), 40);
        assert_eq!(&wire40[..3], &[0x00, 0x10, 0x00]);
        assert!(wire40[33..].iter().all(|byte| *byte == 0));
        let wire65 = eweadn_wire_query(0x30, 65).unwrap();
        assert_eq!(wire65.len(), 65);
        assert_eq!(wire65[1], 0x30);
        // Longer reports fall back to the 33-byte frame.
        assert_eq!(eweadn_wire_query(0x10, 80).unwrap().len(), 33);
        assert!(matches!(eweadn_wire_query(0x10, 31), Err(Error::ShortReport { got: 31, need: 32 })));
    }

    #[test]
    fn eweadn_main_reply_with_and_without_report_id_prefix() {
        let body = eweadn_main(0x30, 73, 1, 0);
        let reading = parse_eweadn_0x30(&body).unwrap();
        assert_eq!((reading.battery, reading.charging, reading.on_power), (73, Some(true), false));
        assert!(reading.note.contains("AB12"));
        let mut with_id = vec![0u8];
        with_id.extend_from_slice(&body);
        let reading = parse_eweadn_0x30(&with_id).unwrap();
        assert_eq!((reading.battery, reading.charging), (73, Some(true)));
        let discharging = parse_eweadn_0x30(&eweadn_main(0x30, 73, 0, 0)).unwrap();
        assert_eq!(discharging.charging, Some(false));
        // For command 0x10 byte 14 must be non-zero to count as awake.
        let ten = parse_eweadn_0x30(&eweadn_main(0x10, 90, 1, 1)).unwrap();
        assert_eq!((ten.battery, ten.charging), (90, Some(true)));
        let ten = parse_eweadn_0x30(&eweadn_main(0x10, 90, 0, 1)).unwrap();
        assert_eq!(ten.charging, Some(false));
        assert_eq!(parse_eweadn_0x30(&eweadn_main(0x30, 100, 0, 0)).unwrap().battery, 100);
        assert_eq!(parse_eweadn_0x30(&eweadn_main(0x30, 1, 0, 0)).unwrap().battery, 1);
    }

    #[test]
    fn eweadn_10_tail_zero_and_status_zero_two_mean_asleep() {
        assert!(matches!(
            parse_eweadn_0x30(&eweadn_main(0x10, 90, 1, 0)),
            Err(Error::NoReading(_))
        ));
        for cmd in [0x30u8, 0x10u8] {
            let mut asleep = vec![0u8; 20];
            asleep[0] = cmd;
            asleep[1] = 0x02;
            assert!(matches!(parse_eweadn_0x30(&asleep), Err(Error::NoReading(_))));
            let mut prefixed = vec![0x00];
            prefixed.extend_from_slice(&asleep);
            assert!(matches!(parse_eweadn_0x30(&prefixed), Err(Error::NoReading(_))));
        }
    }

    #[test]
    fn eweadn_main_reply_rejects_wrong_status_short_and_bad_levels() {
        assert!(matches!(parse_eweadn_0x30(&[0x30, 0x00, 0]), Err(Error::ShortReport { got: 3, need: 15 })));
        assert!(matches!(
            parse_eweadn_0x30(&[0x00, 0x30, 0x00, 0]),
            Err(Error::ShortReport { got: 4, need: 16 })
        ));
        let mut bad_status = eweadn_main(0x30, 50, 0, 0);
        bad_status[1] = 0x01;
        assert!(matches!(parse_eweadn_0x30(&bad_status), Err(Error::Unexpected { .. })));
        assert!(matches!(
            parse_eweadn_0x30(&eweadn_main(0x30, 101, 0, 0)),
            Err(Error::OutOfRange(101))
        ));
        assert!(matches!(
            parse_eweadn_0x30(&eweadn_main(0x10, 101, 1, 1)),
            Err(Error::OutOfRange(101))
        ));
        assert!(matches!(
            parse_eweadn_0x30(&eweadn_main(0x30, 0, 0, 0)),
            Err(Error::NoReading(_))
        ));
        assert!(matches!(parse_eweadn_0x30(&[0x30, 0x00]), Err(Error::ShortReport { .. })));
        assert!(matches!(
            parse_eweadn_0x30(&[0x55, 0x00, 0x00, 0x00, 50]),
            Err(Error::Unexpected { .. })
        ));
        // A leading zero is only skipped for the documented command bytes.
        let mut unknown = vec![0x00, 0x55];
        unknown.extend_from_slice(&[0u8; 20]);
        assert!(matches!(parse_eweadn_0x30(&unknown), Err(Error::Unexpected { .. })));
    }

    #[test]
    fn eweadn_c0_states_map_charge_full_sleep_and_bounds() {
        let charging = parse_eweadn_0x30(&[0x00, 0xC0, 0x01, 45, 0x01]).unwrap();
        assert_eq!((charging.battery, charging.charging, charging.on_power), (45, Some(true), false));
        let full = parse_eweadn_0x30(&[0x00, 0xC0, 0x01, 80, 0x02]).unwrap();
        assert_eq!((full.battery, full.charging), (80, Some(true)));
        assert!(full.note.contains("full"));
        let idle = parse_eweadn_0x30(&[0xC0, 0x01, 80, 0x00]).unwrap();
        assert_eq!((idle.battery, idle.charging), (80, Some(false)));
        assert!(matches!(
            parse_eweadn_0x30(&[0x00, 0xC0, 0x00, 55, 0x01]),
            Err(Error::NoReading(_))
        ));
        assert!(matches!(parse_eweadn_0x30(&[0xC0, 0x00, 55, 0x01]), Err(Error::NoReading(_))));
        assert_eq!(parse_eweadn_0x30(&[0xC0, 0x01, 100, 0x01]).unwrap().battery, 100);
        assert_eq!(parse_eweadn_0x30(&[0xC0, 0x01, 1, 0x01]).unwrap().battery, 1);
        assert!(matches!(parse_eweadn_0x30(&[0xC0, 0x01, 0, 0x01]), Err(Error::NoReading(_))));
        assert!(matches!(parse_eweadn_0x30(&[0xC0, 0x01, 101, 0x01]), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_eweadn_0x30(&[0xC0, 0x01, 55, 0x03]), Err(Error::OutOfRange(3))));
        assert!(matches!(
            parse_eweadn_0x30(&[0x00, 0xC0, 0x01, 55]),
            Err(Error::ShortReport { got: 4, need: 5 })
        ));
        assert!(matches!(parse_eweadn_0x30(&[0xC0, 0x01, 55]), Err(Error::ShortReport { got: 3, need: 4 })));
    }

    #[test]
    fn eweadn_d1_and_c1_short_layouts() {
        let d1 = parse_eweadn_0x30(&[0x00, 0xD1, 0x01, 66]).unwrap();
        assert_eq!((d1.battery, d1.charging, d1.on_power), (66, None, false));
        let d1 = parse_eweadn_0x30(&[0xD1, 0x01, 60]).unwrap();
        assert_eq!((d1.battery, d1.charging), (60, None));
        assert_eq!(parse_eweadn_0x30(&[0xD1, 0x01, 100]).unwrap().battery, 100);
        assert!(matches!(parse_eweadn_0x30(&[0xD1, 0x01, 101]), Err(Error::OutOfRange(101))));
        assert!(matches!(parse_eweadn_0x30(&[0xD1, 0x01, 0]), Err(Error::NoReading(_))));
        assert!(matches!(parse_eweadn_0x30(&[0xD1, 0x02, 66]), Err(Error::Unexpected { .. })));

        let c1 = parse_eweadn_0x30(&[0x00, 0xC1, 0x02, 44, 0x01]).unwrap();
        assert_eq!((c1.battery, c1.charging, c1.on_power), (44, Some(true), false));
        let c1 = parse_eweadn_0x30(&[0xC1, 0x77, 44, 0x00]).unwrap();
        assert_eq!((c1.battery, c1.charging), (44, Some(false)));
        assert_eq!(parse_eweadn_0x30(&[0xC1, 0x00, 100, 0x01]).unwrap().battery, 100);
        assert_eq!(parse_eweadn_0x30(&[0xC1, 0x00, 1, 0x01]).unwrap().battery, 1);
        assert!(matches!(parse_eweadn_0x30(&[0xC1, 0, 0, 1]), Err(Error::NoReading(_))));
        assert!(matches!(parse_eweadn_0x30(&[0xC1, 0, 101, 1]), Err(Error::OutOfRange(101))));
        assert!(matches!(
            parse_eweadn_0x30(&[0x00, 0xC1, 0x02, 44]),
            Err(Error::ShortReport { got: 4, need: 5 })
        ));
        assert!(matches!(parse_eweadn_0x30(&[0xC1, 0, 44]), Err(Error::ShortReport { got: 3, need: 4 })));
    }

    #[test]
    fn row_table_has_exactly_the_documented_rows() {
        assert_eq!(ROWS.len(), 17);
        for row in ROWS {
            assert!(matches!(row.kind, "mouse" | "keyboard"));
            assert!(matches!(row.conn, "rf" | "usb"));
            assert!(!row.name.is_empty());
            assert!(!row.brand.is_empty());
            assert!(row.interface == ANY_INTERFACE || row.interface == 2);
        }
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Mkbms).count(), 3);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Ajazz0x10).count(), 2);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Ajazz0x05).count(), 1);
        assert_eq!(ROWS.iter().filter(|row| row.variant == Variant::Eweadn0x30).count(), 11);
        assert_eq!(
            ROWS.iter().filter(|row| row.pid == WILDCARD_PID).map(|row| row.vid).collect::<Vec<_>>(),
            vec![0x0C45, 0x3554, 0x1A2C]
        );
    }

    #[test]
    fn lookup_keeps_the_usage_condition_for_wildcard_rows() {
        let row = lookup(0x0C45, 0x1234, 0xFF01, 0x0001, 3).unwrap();
        assert_eq!(row.variant, Variant::Mkbms);
        assert_eq!((row.kind, row.conn), ("mouse", "rf"));
        assert!(lookup(0x0C45, 0x1234, 0xFF00, 0x0001, 3).is_none());
        assert!(lookup(0x0C45, 0x1234, 0x0000, 0x0001, 3).is_none());
        assert_eq!(lookup(0x1A2C, 0x0001, 0xFF01, 0x0000, -1).unwrap().kind, "keyboard");
        assert_eq!(lookup(0x3554, 0x0001, 0xFF01, 0x0000, -1).unwrap().kind, "mouse");
        assert!(lookup(0x3554, 0xFFFF, 0xFF02, 0x0000, -1).is_none());
        assert!(lookup(0x9999, 0xFFFF, 0xFF01, 0x0000, -1).is_none());
    }

    #[test]
    fn lookup_distinguishes_collections_sharing_vid_and_pid() {
        let ajazz = lookup(0x249A, 0x5C2F, 0x0000, 0x0000, 2).unwrap();
        assert_eq!((ajazz.variant, ajazz.name), (Variant::Ajazz0x10, "AJAZZ AJ179 V2 MAX"));
        assert_eq!((ajazz.kind, ajazz.conn), ("mouse", "rf"));
        let leobog = lookup(0x249A, 0x5C2F, 0xFF01, 0x0010, 2).unwrap();
        assert_eq!((leobog.variant, leobog.name), (Variant::Eweadn0x30, "LEOBOG GM2 Wireless Mouse"));
        assert!(lookup(0x249A, 0x5C2F, 0x0000, 0x0000, 1).is_none());
        // The AJAZZ row treats usage page/usage 0 as "any", so it also catches
        // another usage on interface 2; on interface 1 nothing matches.
        assert_eq!(
            lookup(0x249A, 0x5C2F, 0xFF01, 0x0011, 2).unwrap().variant,
            Variant::Ajazz0x10
        );
        assert!(lookup(0x249A, 0x5C2F, 0xFF01, 0x0011, 1).is_none());

        let ajazz = lookup(0x248A, 0x5D2E, 0x0000, 0x0000, 2).unwrap();
        assert_eq!((ajazz.variant, ajazz.conn), (Variant::Ajazz0x10, "usb"));
        assert_eq!(ajazz.name, "AJAZZ Wireless (Wired)");
        let gm2 = lookup(0x248A, 0x5D2E, 0xFF01, 0x0010, 5).unwrap();
        assert_eq!((gm2.variant, gm2.name), (Variant::Eweadn0x30, "LEOBOG GM2 Mouse (Wired)"));
    }

    #[test]
    fn lookup_covers_the_remaining_exact_rows() {
        let cases: &[(u16, u16, u16, u16, i8, Variant, &str, &str)] = &[
            (0x248A, 0x5C2F, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "VK M3 Lite", "rf"),
            (0x248A, 0x5C2F, 0x0001, 0x0000, 2, Variant::Eweadn0x30, "VK M3 Lite", "rf"),
            (0x249A, 0x5C2F, 0x0001, 0x0000, 2, Variant::Eweadn0x30, "VK M3 Lite", "rf"),
            (0x248A, 0x5C2E, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "VK M3 Lite (Wired)", "usb"),
            (0x249A, 0x5C2E, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "VK M3 Lite (Wired)", "usb"),
            (0x248A, 0x5E2E, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "VK M3 (Wired)", "usb"),
            (0x249A, 0x5E2E, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "VK M3 (Wired)", "usb"),
            (0x089D, 0x062F, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "EWEADN S9/H2 Receiver", "rf"),
            (0x088D, 0x062E, 0xFF01, 0x0010, -1, Variant::Eweadn0x30, "EWEADN Wireless (Wired)", "usb"),
            (0x3151, 0x5007, 0x1234, 0x5678, -1, Variant::Ajazz0x05, "AM Infinity 8K", "rf"),
        ];
        for &(vid, pid, page, usage, interface, variant, name, conn) in cases {
            let row = lookup(vid, pid, page, usage, interface)
                .unwrap_or_else(|| panic!("no row for {vid:04X}:{pid:04X} {page:04X}:{usage:04X} if {interface}"));
            assert_eq!(row.variant, variant);
            assert_eq!(row.name, name);
            assert_eq!(row.conn, conn);
            assert_eq!(row.kind, "mouse");
        }
        // Exact rows still require their usage; no wildcard row exists for them.
        assert!(lookup(0x089D, 0x062F, 0xFF00, 0x0010, -1).is_none());
        assert!(lookup(0x088D, 0x062E, 0xFF01, 0x0011, -1).is_none());
        assert!(lookup(0x3151, 0x5008, 0x0000, 0x0000, -1).is_none());
    }

    #[test]
    fn parse_dispatches_every_variant_and_rejects_cross_layout_bytes() {
        assert_eq!(parse(Variant::Ajazz0x10, &[0xC0, 0x01, 60]).unwrap().battery, 60);
        assert_eq!(parse(Variant::Ajazz0x05, &[0x05, 0, 0, 61]).unwrap().battery, 61);
        assert_eq!(parse(Variant::Mkbms, &mkbms(0x00, 62, 2)).unwrap().battery, 62);
        assert_eq!(parse(Variant::Eweadn0x30, &[0xC0, 0x01, 63, 0x00]).unwrap().battery, 63);
        assert!(parse(Variant::Ajazz0x05, &[0x05, 0, 0, 0]).is_err());
        assert!(parse(Variant::Mkbms, &[0u8; 40]).is_err());
        assert!(parse(Variant::Eweadn0x30, &[0x55, 0x00, 0x00, 0x00, 50]).is_err());
        assert_eq!(ID, "ajazz");
    }
}
