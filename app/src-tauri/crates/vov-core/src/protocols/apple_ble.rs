//! Passive Apple audio battery advertisements (AirPods / Beats family).
//!
//! The device itself broadcasts a small proximity message in its BLE
//! manufacturer data. Levels are encoded in 10-percent steps; this is not a
//! battery service read and it never needs a connection, a bridge driver or
//! write access. Invalid or missing fields stay unknown instead of 0%.

pub const ID: &str = "apple-ble";
pub const COMPANY_ID: u16 = 0x004C;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Left,
    Right,
    Case,
}

impl Part {
    pub fn suffix(self) -> &'static str {
        match self {
            Part::Left => "left",
            Part::Right => "right",
            Part::Case => "case",
        }
    }
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Part::Left => ("左耳", "Left"),
            Part::Right => ("右耳", "Right"),
            Part::Case => ("充电盒", "Case"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advertisement {
    pub model: u16,
    pub single_battery: bool,
    pub broadcast_from_left: bool,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case_battery: Option<u8>,
    pub left_charging: Option<bool>,
    pub right_charging: Option<bool>,
    pub case_charging: Option<bool>,
    /// A single summary value for the one-row device table. For dual models it
    /// is the lowest discharging bud, then the lowest present bud, then the case.
    pub battery: Option<u8>,
}

impl Advertisement {
    pub fn part_level(&self, part: Part) -> Option<u8> {
        match part {
            Part::Left => self.left,
            Part::Right => self.right,
            Part::Case => self.case_battery,
        }
    }
    pub fn part_charging(&self, part: Part) -> Option<bool> {
        match part {
            Part::Left => self.left_charging,
            Part::Right => self.right_charging,
            Part::Case => self.case_charging,
        }
    }
    /// Choose one level and its own charge flag from the same component. A row
    /// never pairs the lowest discharging bud with another part's charge state.
    pub fn summary(&self) -> (Option<u8>, Option<bool>) {
        if self.single_battery {
            return (self.left, self.left_charging);
        }
        let mut discharging = Vec::new();
        let mut charging = Vec::new();
        let mut unknown = Vec::new();
        for (level_value, charge_value) in [
            (self.left, self.left_charging),
            (self.right, self.right_charging),
        ] {
            if let Some(level_value) = level_value {
                match charge_value {
                    Some(false) => discharging.push(level_value),
                    Some(true) => charging.push(level_value),
                    None => unknown.push(level_value),
                }
            }
        }
        if let Some(level_value) = discharging.into_iter().min() {
            return (Some(level_value), Some(false));
        }
        if let Some(level_value) = charging.into_iter().min() {
            return (Some(level_value), Some(true));
        }
        if let Some(level_value) = unknown.into_iter().min() {
            return (Some(level_value), None);
        }
        (self.case_battery, self.case_charging)
    }

    /// True when any reported part is charging; false only when every reported
    /// part explicitly says it is discharging / not charging. Unknown otherwise.
    pub fn charging(&self) -> Option<bool> {
        let flags: Vec<bool> = self
            .parts()
            .into_iter()
            .filter_map(|part| self.part_charging(part))
            .collect();
        if flags.is_empty() {
            None
        } else if flags.iter().any(|value| *value) {
            Some(true)
        } else {
            Some(false)
        }
    }
    pub fn parts(&self) -> Vec<Part> {
        if self.single_battery {
            return vec![Part::Left];
        }
        let mut out = Vec::new();
        if self.left.is_some() {
            out.push(Part::Left);
        }
        if self.right.is_some() {
            out.push(Part::Right);
        }
        if self.case_battery.is_some() {
            out.push(Part::Case);
        }
        out
    }
}

fn level(nibble: u8) -> Option<u8> {
    // Nibble 0 is the "no usable value" placeholder in these advertisements;
    // a real 0% cannot be distinguished from an absent reading.
    (1..=10).contains(&nibble).then_some(nibble * 10)
}

fn flag(bit: u8) -> Option<bool> {
    Some(bit != 0)
}

pub fn is_single_battery_model(model: u16) -> bool {
    matches!(
        model,
        0x2003 | 0x2005 | 0x2006 | 0x2009 | 0x200A | 0x200C | 0x200D | 0x2010 | 0x2017
            | 0x201A | 0x201F | 0x2025 | 0x202D | 0x2600
    )
}

pub fn model_name(model: u16) -> Option<&'static str> {
    Some(match model {
        0x2002 => "AirPods (1st/2nd generation)",
        0x2003 => "Powerbeats 3",
        0x2005 => "BeatsX",
        0x2006 => "Beats Solo 3",
        0x2009 => "Beats Studio 3",
        0x200A => "AirPods Max (Lightning)",
        0x200C => "Beats Solo Pro",
        0x200D => "Powerbeats 4",
        0x200E => "AirPods Pro",
        0x2010 => "Beats Flex",
        0x2012 => "Beats Fit Pro",
        0x2013 => "AirPods (3rd generation)",
        0x2014 => "AirPods Pro (2nd generation)",
        0x2017 => "Beats Studio Pro",
        0x2019 => "AirPods (4th generation)",
        0x201A => "Beats Pill 3",
        0x201B => "AirPods (4th generation) ANC",
        0x201F => "AirPods Max (USB-C)",
        0x2025 => "Beats Solo 4",
        0x2027 => "AirPods Pro (3rd generation)",
        0x202D => "AirPods Max 2",
        0x2600 => "Beats Pill+",
        _ => return None,
    })
}

fn parse_proximity(packet: &[u8]) -> Option<Advertisement> {
    // 0x07 | 0x19 | 0x01 | model LE16 | flags | cur/anot levels | case/charge | ...
    if packet.len() < 27 || packet[0] != 0x07 || packet[1] != 0x19 || packet[2] != 0x01 {
        return None;
    }
    let model = u16::from_le_bytes([packet[3], packet[4]]);
    if (model & 0xFF00) != 0x2000 && model != 0x2600 {
        return None;
    }
    let single = is_single_battery_model(model);
    let broadcast_from_left = (packet[5] & 0x20) != 0;
    let cur = packet[6] & 0x0F;
    let other = packet[6] >> 4;
    let charge_flags = packet[7] >> 4;
    let case_nibble = packet[7] & 0x0F;

    let mut out = Advertisement {
        model,
        single_battery: single,
        broadcast_from_left,
        left: None,
        right: None,
        case_battery: None,
        left_charging: None,
        right_charging: None,
        case_charging: None,
        battery: None,
    };

    if single {
        let (nibble, charge_bit) = if cur == 0 && (1..=10).contains(&other) {
            (other, 0x02)
        } else {
            (cur, 0x01)
        };
        let pct = level(nibble)?;
        out.left = Some(pct);
        out.left_charging = flag(charge_flags & charge_bit);
        out.battery = Some(pct);
        return Some(out);
    }

    let left_nibble = if broadcast_from_left { cur } else { other };
    let right_nibble = if broadcast_from_left { other } else { cur };
    out.left = level(left_nibble);
    out.right = level(right_nibble);
    if out.left.is_some() {
        let bit = if broadcast_from_left { 0x01 } else { 0x02 };
        out.left_charging = flag(charge_flags & bit);
    }
    if out.right.is_some() {
        let bit = if broadcast_from_left { 0x02 } else { 0x01 };
        out.right_charging = flag(charge_flags & bit);
    }
    // Nibble 0 means the case is not reporting a level (for example buds are
    // outside it), and values above 10 are not percentages. Both stay unknown.
    if case_nibble != 0 {
        out.case_battery = level(case_nibble);
    }
    if out.case_battery.is_some() {
        out.case_charging = flag(charge_flags & 0x04);
    }

    let (summary_level, _) = out.summary();
    out.battery = summary_level;
    if out.battery.is_none() {
        return None;
    }
    Some(out)
}

/// Parse manufacturer data without the 16-bit company id. Apple may pack
/// several continuity TLVs in one payload; only a valid proximity TLV is used.
pub fn parse_manufacturer_data(data: &[u8]) -> Option<Advertisement> {
    let mut index = 0usize;
    while index + 2 <= data.len() {
        let kind = data[index];
        let length = data[index + 1] as usize;
        let end = index.checked_add(2 + length)?;
        if end > data.len() {
            break;
        }
        if kind == 0x07 && length >= 25 {
            if let Some(advertisement) = parse_proximity(&data[index..end]) {
                return Some(advertisement);
            }
        }
        index = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dual(left_broadcast: bool, curr: u8, other: u8, flags: u8, case_nibble: u8) -> Vec<u8> {
        let mut data = vec![0u8; 27];
        data[0] = 0x07;
        data[1] = 0x19;
        data[2] = 0x01;
        data[3] = 0x14;
        data[4] = 0x20;
        data[5] = if left_broadcast { 0x20 } else { 0x00 };
        data[6] = (other << 4) | curr;
        data[7] = (flags << 4) | case_nibble;
        data
    }

    #[test]
    fn left_broadcast_maps_both_buds_and_case() {
        // curr=7 (70%), other=8 (80%), charge bit 0 = left, bit 2 = case.
        let data = dual(true, 7, 8, 0x05, 6);
        let adv = parse_manufacturer_data(&data).unwrap();
        assert_eq!(adv.model, 0x2014);
        assert_eq!(adv.left, Some(70));
        assert_eq!(adv.right, Some(80));
        assert_eq!(adv.left_charging, Some(true));
        assert_eq!(adv.right_charging, Some(false));
        assert_eq!(adv.case_battery, Some(60));
        assert_eq!(adv.case_charging, Some(true));
        assert_eq!(adv.battery, Some(80), "the discharging right bud is the summary");
    }

    #[test]
    fn swapped_broadcast_side_keeps_left_and_right_physical() {
        // Right broadcasts: curr is right (8=80%), other is left (5=50%).
        let data = dual(false, 8, 5, 0x00, 0);
        let adv = parse_manufacturer_data(&data).unwrap();
        assert_eq!(adv.left, Some(50));
        assert_eq!(adv.right, Some(80));
        assert_eq!(adv.case_battery, None, "zero case nibble is unknown, not 0%");
        assert_eq!(adv.battery, Some(50));
    }

    #[test]
    fn single_battery_model_and_charge_bit() {
        let mut data = vec![0u8; 27];
        data[0] = 0x07;
        data[1] = 0x19;
        data[2] = 0x01;
        data[3] = 0x0A;
        data[4] = 0x20; // 0x200A AirPods Max
        data[5] = 0x20;
        data[6] = 0x0A;
        data[7] = 0x10;
        let adv = parse_manufacturer_data(&data).unwrap();
        assert!(adv.single_battery);
        assert_eq!(adv.left, Some(100));
        assert_eq!(adv.left_charging, Some(true));
        assert_eq!(adv.battery, Some(100));
        assert_eq!(adv.right, None);
    }

    #[test]
    fn rejects_bad_signature_short_or_out_of_range() {
        let mut data = dual(true, 7, 8, 0, 6);
        data[0] = 0x06;
        assert!(parse_manufacturer_data(&data).is_none());
        data = dual(true, 7, 8, 0, 6);
        data[4] = 0x30;
        assert!(parse_manufacturer_data(&data).is_none(), "model must be Apple audio 0x20xx");
        data = dual(true, 11, 12, 0, 0);
        assert!(parse_manufacturer_data(&data).is_none(), "nibbles above 10 are not percentages");
        assert!(parse_manufacturer_data(&data[..10]).is_none());
    }

    #[test]
    fn zero_nibble_is_unknown_not_zero_percent() {
        let mut data = dual(true, 0, 0, 0, 0);
        assert!(parse_manufacturer_data(&data).is_none());
        data = dual(true, 0, 8, 0, 0); // current side absent, other side 80%
        let adv = parse_manufacturer_data(&data).unwrap();
        assert_eq!(adv.left, None);
        assert_eq!(adv.right, Some(80));
        assert_eq!(adv.battery, Some(80));
    }

    #[test]
    fn summary_pair_keeps_level_and_charge_from_the_same_part() {
        // left 80% discharging, right 20% charging -> the row must show 80% as
        // not charging, never a 80% + charging combination.
        let data = dual(true, 8, 2, 0x02, 0); // left_broadcast: curr=left 8, other=right 2; charge bit 1 = right
        let adv = parse_manufacturer_data(&data).unwrap();
        assert_eq!(adv.left, Some(80));
        assert_eq!(adv.left_charging, Some(false));
        assert_eq!(adv.right, Some(20));
        assert_eq!(adv.right_charging, Some(true));
        assert_eq!(adv.summary(), (Some(80), Some(false)));
        assert_eq!(adv.battery, Some(80));
    }

    #[test]
    fn beats_pill_plus_model_is_not_filtered_out() {
        let mut data = dual(false, 6, 0, 0, 0);
        data[3] = 0x00;
        data[4] = 0x26;
        let adv = parse_manufacturer_data(&data).unwrap();
        assert_eq!(adv.model, 0x2600);
        assert_eq!(adv.battery, Some(60));
    }

    #[test]
    fn ignores_leading_other_tlv_and_finds_proximity() {
        let proximity = dual(true, 5, 5, 0, 0);
        let mut payload = vec![0x10, 0x02, 0xAA, 0xBB];
        payload.extend_from_slice(&proximity);
        let adv = parse_manufacturer_data(&payload).unwrap();
        assert_eq!(adv.model, 0x2014);
        assert_eq!(adv.battery, Some(50));
    }
}
