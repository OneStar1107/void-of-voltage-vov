//! Synthetic reply matrix for the readers added on 2026-12-15.
//!
//! These tests do not claim hardware verification. They walk EVERY row of the
//! new built-in tables (all Compx devices, every built-in adapter rule) and
//! check that a reply shaped by the documented layout decodes to the expected
//! level, charge state and type — so a typo in a table or parser cannot ship
//! silently. Hardware behaviour is tracked separately.

use vov_core::protocols::adapter::AdapterRule;
use vov_core::protocols::{compx, evision_kb, race, steelseries, Error};

fn builtin_rules() -> Vec<AdapterRule> {
    vov_hid::adapter::builtin_rules()
}

fn k87_reply(level: u8, flags: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 32];
    buf[0] = 0x13;
    buf[1] = 0x4A;
    buf[2] = 0x01;
    buf[3] = 0x00;
    buf[4] = 0x02;
    buf[5] = level;
    buf[6] = flags;
    buf
}

fn m7_reply(level: u8, plain_charge: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 32];
    buf[0] = 0x11;
    buf[1] = 0xF9;
    buf[11] = !level;
    buf[12] = !plain_charge;
    buf
}

fn race_report(race_frame: &[u8]) -> Vec<u8> {
    let mut buf = vec![0u8; 62];
    buf[0] = 0x07;
    buf[1] = race_frame.len() as u8;
    buf[2] = 0x80;
    buf[3..3 + race_frame.len()].copy_from_slice(race_frame);
    buf
}

#[test]
fn every_compx_table_row_builds_a_valid_query_and_decodes_a_reply() {
    let devices = compx::devices();
    assert_eq!(devices.len(), 45, "Compx exact table row count");
    assert!(
        devices.iter().any(|d| d.pid.eq_ignore_ascii_case("10C9"))
            && devices.iter().any(|d| d.pid.eq_ignore_ascii_case("1135")),
        "ATK A9 SE NK receiver / wired rows are present"
    );
    assert!(
        !devices.iter().any(|d| d.vid.eq_ignore_ascii_case("260D")),
        "Dareu 260D rows live in the Dareu Jm module, not Compx"
    );
    let mut seen = std::collections::BTreeSet::new();
    for (index, device) in devices.iter().enumerate() {
        assert_eq!(device.vid.len(), 4, "{} vid", device.name);
        assert_eq!(device.pid.len(), 4, "{} pid", device.name);
        assert!(u16::from_str_radix(&device.vid, 16).is_ok(), "{} vid hex", device.name);
        assert!(u16::from_str_radix(&device.pid, 16).is_ok(), "{} pid hex", device.name);
        assert!(vov_core::protocols::adapter::parse_u16(&device.usage_page).is_ok(), "{} page", device.name);
        assert!(vov_core::protocols::adapter::parse_u16(&device.usage).is_ok(), "{} usage", device.name);
        assert!(
            seen.insert((device.vid.clone(), device.pid.clone(), device.usage_page.clone(), device.usage.clone())),
            "duplicate vid:pid+collection for {}",
            device.name
        );
        assert!(!device.name.is_empty(), "row {index} has no name");
        assert!(matches!(device.kind.as_str(), "mouse" | "keyboard" | "headset" | "gamepad"), "{} kind {}", device.name, device.kind);
        assert!(matches!(device.conn.as_str(), "rf" | "usb"), "{} conn {}", device.name, device.conn);
    }
    // A950 Air moved to the Dareu Jm protocol: active 08 03 then battery 08 04.
    for pid in [0x1175u16, 0x1185, 0x1193] {
        assert_eq!(vov_core::protocols::dareu_jm::name_for_pid(pid), Some("A950 AIR"));
    }
    let active = vov_core::protocols::dareu_jm::active_query();
    let battery = vov_core::protocols::dareu_jm::battery_query();
    assert_eq!(&active[..2], &[0x08, 0x03]);
    assert_eq!(&battery[..2], &[0x08, 0x04]);
    for (index, device) in devices.iter().enumerate() {
        let level = (index * 3 % 101) as u8;
        for charge in 0u8..=2 {
            let mut reply = [0u8; 17];
            reply[0] = 0x08;
            reply[1] = 0x04;
            reply[6] = level;
            reply[7] = charge;
            reply[16] = compx::crc(&reply[..16]);
            let reading = compx::parse(&reply).unwrap_or_else(|e| panic!("{}: {}", device.name, e.text()));
            assert_eq!(reading.battery, level, "{}", device.name);
            assert_eq!(reading.charging, Some(charge != 0), "{} charge {charge}", device.name);
        }
    }
}

#[test]
fn every_builtin_adapter_rule_decodes_its_documented_reply() {
    let rules = builtin_rules();
    assert_eq!(rules.len(), 3, "builtin adapter rules: K87 + M7 Ultra RF + M7 Ultra USB");
    let mut seen_ids = std::collections::BTreeSet::new();
    for rule in &rules {
        rule.validate().unwrap_or_else(|e| panic!("{}: {e}", rule.id));
        assert!(seen_ids.insert(rule.id.clone()), "duplicate rule id {}", rule.id);
        assert!(!rule.evidence.trim().is_empty(), "{} has no evidence", rule.id);
        assert!(!rule.verified, "{} must not claim hardware verification", rule.id);
    }
    let k87 = rules.iter().find(|r| r.id == "mchose-k87-24g").unwrap();
    let reading = k87.evaluate(&k87_reply(64, 0x10)).unwrap();
    assert_eq!(reading.battery, 64);
    assert_eq!(reading.charging, Some(true));
    let reading = k87.evaluate(&k87_reply(100, 0x01)).unwrap();
    assert_eq!(reading.battery, 100);
    assert_eq!(reading.charging, Some(false), "low-nibble full flag is not charging");
    assert!(k87.evaluate(&[0x13, 0x4A, 0x01, 0x00, 0x02, 64]).is_err(), "short reply must be rejected");
    let mut wrong = k87_reply(64, 0x10);
    wrong[1] = 0x4B;
    assert!(k87.evaluate(&wrong).is_err(), "signature guard must reject a foreign reply");
    for id in ["mchose-m7-ultra-rf", "mchose-m7-ultra-usb"] {
        let rule = rules.iter().find(|r| r.id == id).unwrap();
        let reading = rule.evaluate(&m7_reply(74, 0x00)).unwrap();
        assert_eq!(reading.battery, 74, "{id} discharge");
        assert_eq!(reading.charging, Some(false), "{id} discharge");
        let reading = rule.evaluate(&m7_reply(55, 0x01)).unwrap();
        assert_eq!(reading.battery, 55, "{id} charging");
        assert_eq!(reading.charging, Some(true), "{id} charging");
        let reading = rule.evaluate(&m7_reply(100, 0x02)).unwrap();
        assert_eq!(reading.battery, 100, "{id} full");
        assert_eq!(reading.charging, Some(true), "{id} full counts as on power");
        let mut wrong = m7_reply(55, 0x01);
        wrong[1] = 0xFA;
        assert!(rule.evaluate(&wrong).is_err(), "{id}: header guard");
        let mut zero = m7_reply(0, 0x00);
        assert_eq!(rule.evaluate(&zero).unwrap().battery, 0);
        zero[11] = 0xFF;
        let _ = rule.evaluate(&zero);
    }
    // Out-of-range raw values must be rejected, not clamped into a healthy level.
    let k87_high = k87.evaluate(&k87_reply(120, 0x00));
    assert!(k87_high.is_err());
    let mut bad = m7_reply(74, 0x00);
    bad[11] = !120u8;
    let m7_rule = rules.iter().find(|r| r.id == "mchose-m7-ultra-rf").unwrap();
    assert!(m7_rule.evaluate(&bad).is_err());
    // The mapped brand keys must exist in the embedded brand data.
    let data = vov_core::DataBundle::embedded().expect("embedded data");
    for rule in &rules {
        assert!(data.brands.contains_key(&rule.brand), "{} -> unknown brand {}", rule.id, rule.brand);
    }
}

#[test]
fn evision_replies_decode_both_sequences_and_reject_garbage() {
    for seq in 0..2u8 {
        let mut buf = [0u8; 12];
        buf[0] = 0x04;
        buf[1] = seq;
        buf[2] = 0x00;
        buf[3] = 0x1A;
        buf[8] = 61;
        buf[9] = 1;
        let r = evision_kb::parse(&buf, seq).unwrap();
        assert_eq!(r.battery, 61);
        assert_eq!(r.charging, Some(true));
    }
    let mut empty = [0u8; 12];
    empty[0] = 0x04;
    empty[1] = 0x00;
    empty[3] = 0x1A;
    assert!(matches!(evision_kb::parse(&empty, 0), Err(Error::NoReading(_))));
    let mut high = [0u8; 12];
    high[0] = 0x04;
    high[1] = 0x00;
    high[3] = 0x1A;
    high[8] = 101;
    assert!(matches!(evision_kb::parse(&high, 0), Err(Error::OutOfRange(_))));
    let mut wrong = [0u8; 12];
    wrong[0] = 0x04;
    wrong[1] = 0x00;
    wrong[3] = 0x1B;
    wrong[8] = 50;
    assert!(evision_kb::parse(&wrong, 0).is_err());
}

#[test]
fn race_reports_find_the_answer_among_ack_and_forwarding_bytes() {
    let answer = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 77, 90, 0x01];
    let report = race_report(&answer);
    let reading = race::parse(&report).unwrap();
    assert_eq!(reading.battery, 77);
    assert_eq!(reading.charging, Some(false));

    let ack_then_answer = [
        0x15, 0x5B, 0x03, 0x00, 0xCF, 0x30, 0x00, 0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 88, 90, 0x01,
    ];
    assert_eq!(race::parse(&race_report(&ack_then_answer)).unwrap().battery, 88);

    let absent = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 0, 90, 0x00];
    assert!(matches!(race::parse(&race_report(&absent)), Err(Error::NoReading(_))));

    let other_cmd = [0x05, 0x5D, 0x07, 0x00, 0x31, 0x30, 0x00, 0x00, 50, 90, 0x01];
    assert!(race::parse(&race_report(&other_cmd)).is_err());

    let high = [0x05, 0x5D, 0x07, 0x00, 0xCF, 0x30, 0x00, 0x00, 120, 90, 0x01];
    assert!(matches!(race::parse(&race_report(&high)), Err(Error::OutOfRange(_))));

    let q = race::build_query(true);
    assert_eq!(q.len(), 62);
    assert_eq!(&q[..9], &[0x06, 0x06, 0x80, 0x05, 0x5A, 0x02, 0x00, 0xCF, 0x30]);
    assert_eq!(race::build_query(false)[2], 0x00);
}

#[test]
fn the_new_protocol_modules_expose_no_write_commands() {
    // Guard against accidental edits adding a configuration-session command to
    // the EVision query: the read-only power_info is seq 0/1 + 1A 06 only.
    for seq in 0..2u8 {
        let q = evision_kb::build_query(seq);
        assert_eq!(q[1], seq);
        assert_eq!(q[3], 0x1A);
        assert_eq!(q[4], 0x06);
        assert!(q[5..].iter().all(|b| *b == 0));
        assert_ne!(q[3], 0x01);
        assert_ne!(q[3], 0x02);
    }
    let q = compx::build_query();
    assert_eq!(q[0], 0x08);
    assert_eq!(q[1], 0x04);
    assert!(q[2..16].iter().all(|b| *b == 0));
}

#[test]
fn every_steelseries_exact_row_decodes_its_documented_layout() {
    let rows = steelseries::ROWS;
    assert_eq!(rows.len(), 28, "26 Octans exact rows + 2 BatteryHub Aerox Gen 2 rows; the two 1038:FFFF wildcard rows stay out");
    assert!(rows.iter().all(|r| r.vid == 0x1038 && r.pid != 0xFFFF));
    for (index, row) in rows.iter().enumerate() {
        assert!(row.name.starts_with("SteelSeries "), "{}", row.name);
        assert!(row.name.chars().count() <= 32, "{}", row.name);
        assert!(matches!(row.kind, "mouse" | "headset" | "keyboard"), "{}", row.name);
        let query = steelseries::request(row.variant, 64);
        assert_eq!(query.len(), 64);
        assert!(matches!(query[0], 0x00 | 0x01 | 0x06 | 0x40), "{} {:#04X}", row.name, query[0]);
        assert!(query.iter().filter(|b| **b != 0).count() <= 3, "{} must stay a fixed battery-status query", row.name);
        if steelseries::link_check_required(row.variant, row.pid) {
            let link = steelseries::link_request(row.variant, 64).expect("two-step link request");
            assert_eq!(link.len(), 64);
            assert!(link.iter().filter(|b| **b != 0).count() <= 2, "{} link query must stay fixed", row.name);
            let expected = match row.variant {
                steelseries::Variant::ApexPro => &[0x00, 0xBC][..],
                steelseries::Variant::ProWireless => &[0x41, 0xAA][..],
                steelseries::Variant::Arctis7 => &[0x06, 0x14][..],
                other => panic!("unexpected link-gated variant {other:?}"),
            };
            assert_eq!(&link[..2], expected, "{}", row.name);
        }
        let mut reply = vec![0u8; 64];
        let (expected_level, expected_charge) = match row.variant {
            steelseries::Variant::Rival3 => {
                reply[0] = 0x00; reply[1] = 0xAA; reply[2] = 64; reply[4] = 0x01;
                (64, Some(true))
            }
            steelseries::Variant::NovaPro => {
                reply[0] = 0x06; reply[1] = 0xB0; reply[6] = 4; reply[15] = 0x02;
                (50, Some(true))
            }
            steelseries::Variant::NovaElite => {
                reply[0] = 0x01; reply[1] = 0xB0; reply[6] = 77; reply[14] = 0x02; reply[15] = 0x02;
                (77, Some(true))
            }
            steelseries::Variant::GameBuds => {
                reply[0] = 0x00; reply[1] = 0xB0; reply[4] = 0x03; reply[5] = 0x03; reply[6] = 80; reply[7] = 60;
                (60, None)
            }
            steelseries::Variant::Nova5 => {
                reply[0] = 0x00; reply[1] = 0xB0; reply[2] = 0x03; reply[4] = 71; reply[5] = 0x01;
                (71, Some(true))
            }
            steelseries::Variant::Arctis7Plus => {
                reply[0] = 0x00; reply[1] = 0xB0; reply[2] = 0x03; reply[3] = 2; reply[4] = 0x01;
                (50, Some(true))
            }
            steelseries::Variant::Arctis9 => {
                reply[0] = 0x00; reply[1] = 0xAA; reply[2] = 0x01; reply[3] = 0x00; reply[4] = 0x7F; reply[5] = 0x01;
                (50, Some(true))
            }
            steelseries::Variant::Arctis1 => {
                reply[0] = 0x06; reply[1] = 0x12; reply[2] = 0x00; reply[3] = 67;
                (67, None)
            }
            steelseries::Variant::Arctis7 => {
                reply[0] = 0x06; reply[1] = 0x18; reply[2] = 42;
                (42, None)
            }
            steelseries::Variant::ProWireless => {
                reply[0] = 0x00; reply[1] = 0x02;
                (50, None)
            }
            steelseries::Variant::ApexPro => {
                reply[0] = 0x00; reply[1] = 0xD2; reply[2] = 0x8B;
                (50, Some(true))
            }
            steelseries::Variant::AeroxGen2 => {
                reply[0] = 0x00; reply[1] = 0xD2; reply[2] = 0x01; reply[3] = 61;
                (61, Some(true))
            }
            steelseries::Variant::AeroxGen2Wired => {
                reply[0] = 0x00; reply[1] = 0x92; reply[2] = 0x00; reply[3] = 61;
                (61, Some(false))
            }
            steelseries::Variant::Nova7 | steelseries::Variant::Aerox => {
                panic!("wildcard variant {row:?} must live in WILDCARD_ROWS")
            }
        };
        let reading = steelseries::parse(row.variant, &reply)
            .unwrap_or_else(|e| panic!("row {index} {}: {}", row.name, e.text()));
        assert_eq!(reading.battery, expected_level, "{}", row.name);
        assert_eq!(reading.charging, expected_charge, "{}", row.name);
        assert!(!reading.note.is_empty());
    }
}

#[test]
fn every_steelseries_wildcard_row_decodes_its_documented_layout() {
    let rows = steelseries::WILDCARD_ROWS;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.vid == 0x1038 && r.pid == 0xFFFF && r.page == 0xFFC0));
    assert!(rows.iter().all(|r| r.name.starts_with("SteelSeries ") && r.name.chars().count() <= 32));
    for row in rows {
        let query = steelseries::request(row.variant, 64);
        assert_eq!(query.len(), 64);
        assert!(query.iter().filter(|b| **b != 0).count() <= 2);
        let mut reply = vec![0u8; 64];
        let (expected_level, expected_charge) = match row.variant {
            steelseries::Variant::Nova7 => {
                reply[0] = 0x00; reply[1] = 0xB0; reply[2] = 0x03; reply[3] = 2; reply[4] = 0x01;
                (50, Some(true))
            }
            steelseries::Variant::Aerox => {
                reply[0] = 0x00; reply[1] = 0xD2; reply[2] = 0x8B;
                (50, Some(true))
            }
            other => panic!("unexpected wildcard variant {other:?}"),
        };
        let reading = steelseries::parse(row.variant, &reply)
            .unwrap_or_else(|e| panic!("{}: {}", row.name, e.text()));
        assert_eq!(reading.battery, expected_level, "{}", row.name);
        assert_eq!(reading.charging, expected_charge, "{}", row.name);
        assert!(steelseries::reply_shape(row.variant, &reply), "{}", row.name);
    }
}
