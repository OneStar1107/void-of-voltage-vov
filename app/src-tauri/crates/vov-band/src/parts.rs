//! One physical device = one taskbar slot.
//!
//! The shared UI scope (app/ui/rp.js: partInfo / groupParts / primaryParts /
//! bandScope) groups multi-part rows before the band fits its four slots. The
//! native band does not run the page, so the same pure rule lives here and the
//! host feeds it the snapshot rows before building [crate::BandDevice]s.
//!
//! Rule: rows whose id ends in a part suffix group by vidpid + kind (type). A
//! Bluetooth multi-characteristic row without a suffix (bt-<key>) joins the same
//! group only when it is the literal base of a suffixed bt-<key>-part-XXXX row.
//! Within a group the row with the lowest numeric battery wins; ties keep table
//! order. With no numeric battery, the first wired row wins, then the first
//! member. The output keeps each group's first appearance in the input table,
//! so the slot order does not move when the lowest reading flips between parts.
//! Hidden rows and rows with chipShow=false are removed before grouping.

use std::collections::{HashMap, HashSet};

/// One snapshot row as far as taskbar part grouping is concerned.
///
/// `kind` is the device's `type` field. `pct` is the numeric battery reading,
/// not the formatted percentage text; None means no reading. `wired` is the
/// resolved `state == "wired"`; `wired_only` is the device capability flag
/// (`wiredOnly`) that the shared primary picker also treats as wired.
#[derive(Clone, Debug, PartialEq)]
pub struct BandPartRow {
    pub id: String,
    pub vidpid: String,
    pub kind: String,
    pub pct: Option<f64>,
    pub wired: bool,
    pub wired_only: bool,
    pub hidden: bool,
    pub chip_show: bool,
}

/// The native equivalent of `RP.bandScope` followed by the band's honest-row
/// check: return the input indices of the primary row of every physical-device
/// group, in group-first-appearance order.
///
/// The returned list still contains a primary row with no numeric battery and
/// no wired state when that is the only member choice (the shared picker returns
/// the first member there); the caller's rendering predicate drops it, exactly
/// as `visibleList` in app/ui/vov-band.js does after `RP.bandScope`.
pub fn band_primary_indices(rows: &[BandPartRow]) -> Vec<usize> {
    // 1. Filter the per-device switches BEFORE collecting literal bases or
    //    grouping. A hidden/switched-off part must not keep a slot alive and
    //    must not pull a no-suffix row into its group.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_pos: HashMap<String, usize> = HashMap::new();
    let mut infos: Vec<Option<(String, String)>> = Vec::with_capacity(rows.len());
    let mut bases: HashSet<(String, String)> = HashSet::new();
    for row in rows {
        if row.hidden || !row.chip_show {
            infos.push(None);
            continue;
        }
        let info = part_info(row);
        if let Some((row_key, base)) = &info {
            bases.insert((row_key.clone(), base.clone()));
        }
        infos.push(info);
    }

    // 2. One group per vidpid|kind when any member has a part suffix; the
    //    no-suffix base of one of those suffixed rows joins the same group.
    //    Every other row is its own single group, so plain devices keep their
    //    old one-row-one-slot behaviour.
    for (index, row) in rows.iter().enumerate() {
        if row.hidden || !row.chip_show {
            continue;
        }
        let key = if let Some((row_key, _)) = &infos[index] {
            row_key.clone()
        } else if let Some(row_key) = part_row_key(row) {
            if bases.contains(&(row_key.clone(), row.id.clone())) {
                row_key
            } else {
                format!("single:{row_key}\u{0}{}", row.id)
            }
        } else {
            format!("single:\u{0}{}", row.id)
        };
        if let Some(&position) = group_pos.get(&key) {
            groups[position].push(index);
        } else {
            group_pos.insert(key, groups.len());
            groups.push(vec![index]);
        }
    }

    // 3. Primary per group, output in first-appearance order.
    groups
        .iter()
        .map(|members| pick_primary(rows, members))
        .collect()
}

fn pick_primary(rows: &[BandPartRow], members: &[usize]) -> usize {
    let mut best: Option<usize> = None;
    let mut best_level = f64::INFINITY;
    for &index in members {
        if let Some(level) = rows[index].pct {
            if level.is_finite() && level < best_level {
                best = Some(index);
                best_level = level;
            }
        }
    }
    if let Some(index) = best {
        return index;
    }
    if let Some(&index) = members
        .iter()
        .find(|&&index| rows[index].wired || rows[index].wired_only)
    {
        return index;
    }
    members[0]
}

fn part_row_key(row: &BandPartRow) -> Option<String> {
    let vidpid = row.vidpid.trim().to_uppercase();
    let kind = row.kind.trim().to_lowercase();
    if vidpid.is_empty() || kind.is_empty() {
        None
    } else {
        Some(format!("{vidpid}|{kind}"))
    }
}

fn part_info(row: &BandPartRow) -> Option<(String, String)> {
    let start = part_suffix_start(&row.id)?;
    let row_key = part_row_key(row)?;
    Some((row_key, row.id[..start].to_string()))
}

/// Start byte index of a part suffix matching
/// `-(left|right|case|part(?:-[0-9a-f]+|[0-9a-f]+))$` case-insensitively.
fn part_suffix_start(id: &str) -> Option<usize> {
    let lower = id.to_ascii_lowercase();
    for suffix in ["-left", "-right", "-case"] {
        if lower.ends_with(suffix) {
            return Some(lower.len() - suffix.len());
        }
    }
    let start = lower.rfind("-part")?;
    let tail = &lower[start + 5..];
    let hex = match tail.strip_prefix('-') {
        Some(rest) => rest,
        None => tail,
    };
    if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{fit_count, Form, Skin};

    fn row(id: &str, vidpid: &str, kind: &str, pct: Option<f64>) -> BandPartRow {
        BandPartRow {
            id: id.to_string(),
            vidpid: vidpid.to_string(),
            kind: kind.to_string(),
            pct,
            wired: false,
            wired_only: false,
            hidden: false,
            chip_show: true,
        }
    }

    fn ids(rows: &[BandPartRow]) -> Vec<String> {
        band_primary_indices(rows)
            .into_iter()
            .map(|index| rows[index].id.clone())
            .collect()
    }

    #[test]
    fn apple_three_parts_take_one_slot_and_choose_the_lowest_battery() {
        let rows = vec![
            row("apple-ble-2014-left", "004C:2014", "headset", Some(90.0)),
            // vidpid + kind are matched case-insensitively and trimmed.
            row("apple-ble-2014-right", "004c:2014", " Headset ", Some(60.0)),
            row("apple-ble-2014-case", "004C:2014", "headset", Some(80.0)),
        ];
        assert_eq!(ids(&rows), vec!["apple-ble-2014-right"]);

        // A tie keeps the first member in table order.
        let tied = vec![
            row("apple-ble-2014-left", "004C:2014", "headset", Some(90.0)),
            row("apple-ble-2014-right", "004C:2014", "headset", Some(90.0)),
            row("apple-ble-2014-case", "004C:2014", "headset", Some(80.0)),
        ];
        assert_eq!(ids(&tied), vec!["apple-ble-2014-case"]);
        let all_tied = tied
            .into_iter()
            .map(|mut member| {
                member.pct = Some(90.0);
                member
            })
            .collect::<Vec<_>>();
        assert_eq!(ids(&all_tied), vec!["apple-ble-2014-left"]);
    }

    #[test]
    fn ble_multi_characteristic_base_joins_its_parts_and_other_keyboards_stay_separate() {
        let rows = vec![
            row("bt-KEY-A", "1234:5678", "keyboard", Some(90.0)),
            row("bt-KEY-A-part-0001", "1234:5678", "keyboard", Some(70.0)),
            row("bt-KEY-A-part-0002", "1234:5678", "keyboard", None),
            // Same vidpid+kind, but its id is not the literal base of any
            // part row of that group, so it stays a separate slot.
            row("bt-KEY-OTHER", "1234:5678", "keyboard", Some(50.0)),
            row("bt-KEY-B", "AAAA:BBBB", "keyboard", Some(88.0)),
            // partN suffix (without the dash) and case-insensitive key.
            row("bt-KEY-B-part02", "aaaa:bbbb", "keyboard", Some(40.0)),
        ];
        assert_eq!(
            ids(&rows),
            vec![
                "bt-KEY-A-part-0001",
                "bt-KEY-OTHER",
                "bt-KEY-B-part02",
            ]
        );
    }

    #[test]
    fn sony_parts_without_a_level_fall_back_to_the_first_part() {
        let rows = vec![
            row("hid-054c-0ec2-ff04-1-left", "054C:0EC2", "headset", None),
            row("hid-054c-0ec2-ff04-1-right", "054C:0EC2", "headset", None),
            row("hid-054c-0ec2-ff04-1-case", "054C:0EC2", "headset", None),
        ];
        assert_eq!(ids(&rows), vec!["hid-054c-0ec2-ff04-1-left"]);
    }

    #[test]
    fn no_battery_prefers_the_first_wired_row_then_the_first_member() {
        let mut rows = vec![
            row("hid-054c-0ec2-ff04-1-left", "054C:0EC2", "headset", None),
            row("hid-054c-0ec2-ff04-1-right", "054C:0EC2", "headset", None),
            row("hid-054c-0ec2-ff04-1-case", "054C:0EC2", "headset", None),
        ];
        rows[1].wired = true;
        rows[2].wired = true;
        assert_eq!(ids(&rows), vec!["hid-054c-0ec2-ff04-1-right"]);

        // wiredOnly is the device capability flag; the shared picker also
        // treats it as a wired fallback, but only after numeric readings.
        rows[1].wired = false;
        rows[2].wired = false;
        rows[2].wired_only = true;
        assert_eq!(ids(&rows), vec!["hid-054c-0ec2-ff04-1-case"]);

        // Any numeric reading outranks the wired fallback.
        rows[1].wired = true;
        rows[0].pct = Some(55.0);
        assert_eq!(ids(&rows), vec!["hid-054c-0ec2-ff04-1-left"]);
    }

    #[test]
    fn hidden_and_chip_show_rows_are_filtered_before_grouping() {
        let mut rows = vec![
            row("ble-key", "1234:5678", "keyboard", Some(90.0)),
            row("ble-key-left", "1234:5678", "keyboard", Some(60.0)),
            row("ble-key-right", "1234:5678", "keyboard", Some(80.0)),
            row("ble-key-case", "1234:5678", "keyboard", Some(70.0)),
        ];
        rows[1].chip_show = false;
        rows[2].hidden = true;
        assert_eq!(ids(&rows), vec!["ble-key-case"]);

        // A disabled base row must not join a group whose surviving rows have
        // a different base. The literal base map is built after filtering.
        let mut base_rows = vec![
            row("bt-KEY", "1234:5678", "keyboard", Some(95.0)),
            row("bt-KEY-part-0001", "1234:5678", "keyboard", Some(80.0)),
            row("bt-KEY2-part-0001", "1234:5678", "keyboard", Some(70.0)),
        ];
        base_rows[1].chip_show = false;
        assert_eq!(ids(&base_rows), vec!["bt-KEY", "bt-KEY2-part-0001"]);

        for member in &mut rows {
            member.chip_show = false;
        }
        assert!(ids(&rows).is_empty());
    }

    #[test]
    fn plain_devices_keep_their_own_slots_and_group_order_does_not_flip() {
        let mut rows = vec![
            row("mouse", "2222:3333", "mouse", Some(50.0)),
            row("apple-ble-2015-left", "004C:2015", "headset", Some(80.0)),
            row("apple-ble-2015-right", "004C:2015", "headset", Some(70.0)),
            row("apple-ble-2015-case", "004C:2015", "headset", Some(60.0)),
        ];
        assert_eq!(ids(&rows), vec!["mouse", "apple-ble-2015-case"]);
        rows[1].pct = Some(10.0);
        assert_eq!(ids(&rows), vec!["mouse", "apple-ble-2015-left"]);

        // No suffix means no grouping: two ordinary rows with the same
        // vidpid+kind stay two slots in table order, whatever their levels.
        let plain = vec![
            row("plain-a", "1111:2222", "mouse", Some(40.0)),
            row("plain-b", "1111:2222", "mouse", Some(30.0)),
        ];
        assert_eq!(ids(&plain), vec!["plain-a", "plain-b"]);

        // Re-running the rule on its own output changes nothing.
        let primaries: Vec<BandPartRow> = band_primary_indices(&rows)
            .into_iter()
            .map(|index| rows[index].clone())
            .collect();
        assert_eq!(ids(&primaries), ids(&rows));
    }

    #[test]
    fn part_suffixes_match_the_shared_rule_case_insensitively() {
        assert_eq!(part_suffix_start("x-LEFT"), Some(1));
        assert_eq!(part_suffix_start("x-right"), Some(1));
        assert_eq!(part_suffix_start("x-Case"), Some(1));
        assert_eq!(part_suffix_start("x-part02"), Some(1));
        assert_eq!(part_suffix_start("x-PART-00FF"), Some(1));
        assert_eq!(part_suffix_start("x-part-0001-extra"), None);
        assert_eq!(part_suffix_start("x-part-zz"), None);
        assert_eq!(part_suffix_start("x-left-extra"), None);
        // No vidpid or no kind means the row cannot form a part group.
        assert!(part_info(&row("x-left", "", "headset", Some(1.0))).is_none());
        assert!(part_info(&row("x-left", "1111:2222", "  ", Some(1.0))).is_none());
    }

    #[test]
    fn the_slot_cap_counts_physical_groups_not_member_rows() {
        let mut rows = Vec::new();
        for group in 0..6 {
            let vidpid = format!("{:04X}:{:04X}", group, group);
            rows.push(row(
                &format!("device-{group}-left"),
                &vidpid,
                "headset",
                Some(90.0),
            ));
            rows.push(row(
                &format!("device-{group}-right"),
                &vidpid,
                "headset",
                Some(80.0),
            ));
            rows.push(row(
                &format!("device-{group}-case"),
                &vidpid,
                "headset",
                Some(70.0),
            ));
        }
        let primaries = band_primary_indices(&rows);
        assert_eq!(primaries.len(), 6);
        assert_eq!(
            primaries
                .iter()
                .map(|&index| rows[index].id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "device-0-case",
                "device-1-case",
                "device-2-case",
                "device-3-case",
                "device-4-case",
                "device-5-case",
            ]
        );
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            assert_eq!(fit_count(primaries.len(), Form::Chip, skin, 544.0), 6);
        }
    }
}
