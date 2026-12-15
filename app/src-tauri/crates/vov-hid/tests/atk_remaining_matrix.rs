//! Synthetic matrix for the four ATK protocol families added beyond V2:
//! Holtek (FF10), NearLink (FFB2), HFD keyboards (FF60) and HECI/HECHI (FFA0).
//! These are documented-layout checks, not hardware verification.

use vov_core::protocols::{atk_hechi, atk_hfd, atk_holtek, atk_nearlink};

#[test]
fn every_row_is_exact_named_and_never_matches_phantom_8k() {
    for row in atk_holtek::ROWS {
        assert!(row.name.len() <= 32, "{} too long", row.name);
        assert!(atk_holtek::admit(0x373B, row.pid, 0xFF10, 0x0001, 10, 0, 9).is_some());
        assert!(atk_holtek::admit(0x373B, row.pid, 0xFF10, 0x0001, 11, 64, 9).is_some());
    }
    for row in atk_nearlink::ROWS {
        assert!(row.name.chars().count() <= 32, "{} too long", row.name);
        assert!(atk_nearlink::admit(0x373B, row.pid, 0xFFB2, 0x0001, 64, 64).is_some());
    }
    for row in atk_hfd::ROWS {
        assert!(row.name.len() <= 32, "{} too long", row.name);
        assert!(atk_hfd::admit(0x373B, row.pid, 0xFF60, 0x0061, 33, 33).is_some());
        assert!(atk_hfd::admit(0x373B, row.pid, 0xFF60, 0x0061, 64, 64).is_none());
    }
    for row in atk_hechi::ROWS {
        assert!(row.name.len() <= 32, "{} too long", row.name);
        assert!(atk_hechi::admit(0x373B, row.pid, 0xFFA0, 0x0002, 64, 64).is_some());
    }
    for pid in [0x12F5u16, 0x124Fu16, 0xFFFF] {
        assert!(atk_holtek::admit(0x373B, pid, 0xFF10, 0x0001, 11, 0, 9).is_none());
        assert!(atk_nearlink::admit(0x373B, pid, 0xFFB2, 0x0001, 64, 64).is_none());
        assert!(atk_hfd::admit(0x373B, pid, 0xFF60, 0x0061, 33, 33).is_none());
        assert!(atk_hechi::admit(0x373B, pid, 0xFFA0, 0x0002, 64, 64).is_none());
    }
    // AULA's generic Sonix allowlist must no longer claim the ATK HFD keyboard.
    assert_eq!(vov_core::protocols::aula_hfd::classify(0x373B, 0x111F, 0xFF60, 0x0061, "ATK A87 PRO"), None);
    assert_eq!(vov_core::protocols::aula_hfd::classify(0x373B, 0x114E, 0xFF60, 0x0061, "ATK A98"), None);
}

#[test]
fn every_family_decodes_a_synthetic_reply_and_rejects_zero_or_echo() {
    // Holtek: input without the Windows slot, 10 payload bytes.
    let mut h = vec![0u8; 10];
    h[0] = 0x82; h[1] = 0x01; h[8] = 0x80 | 62; h[9] = 1;
    let r = atk_holtek::to_reading(atk_holtek::parse_payload(&h).unwrap()).unwrap();
    assert_eq!((r.battery, r.charging), (62, Some(true)));
    let echo = atk_holtek::feature_request();
    assert!(atk_holtek::parse_payload(&echo).is_err());
    h[9] = 0;
    assert!(atk_holtek::to_reading(atk_holtek::parse_payload(&h).unwrap()).is_err());

    // NearLink: every row's report id, with its level/charge bytes.
    for row in atk_nearlink::ROWS {
        let req = atk_nearlink::request(row.report_id, 7);
        assert_eq!(&req[..4], &[row.report_id, 7, 0, 0x1A]);
        let mut reply = vec![0u8; 64];
        reply[0] = row.report_id; reply[1] = 7; reply[3] = 0x1A; reply[8] = 48; reply[9] = 0;
        let r = atk_nearlink::parse(&reply, row.report_id, 7).unwrap();
        assert_eq!((r.battery, r.charging), (48, Some(false)), "{}", row.name);
        assert!(atk_nearlink::parse(&req, row.report_id, 7).is_err());
    }

    // HFD: 33-byte Windows buffer with leading report id 0.
    for row in atk_hfd::ROWS {
        let mut reply = vec![0u8; 33];
        reply[1] = 0x02; reply[2] = 0x96; reply[3] = 0x24; reply[4] = 71; reply[5] = 0;
        let r = atk_hfd::parse(&reply).unwrap();
        assert_eq!((r.battery, r.charging), (71, Some(false)), "{}", row.name);
        reply[5] = 1;
        let r = atk_hfd::parse(&reply).unwrap();
        assert!(r.on_power && r.charging == Some(true), "{}" , row.name);
        assert!(atk_hfd::parse(&atk_hfd::request()).is_err());
    }

    // HECI/HECHI: 64-byte report 0x0B.
    for row in atk_hechi::ROWS {
        let req = atk_hechi::request();
        assert_eq!(&req[..4], &[0x0B, 0x13, 0, 0]);
        assert_eq!(req.len(), 64);
        let mut reply = req.clone();
        reply[17] = 0; reply[18] = 66; reply[19] = 0; reply[20] = 1;
        let r = atk_hechi::parse(&reply).unwrap();
        assert_eq!((r.battery, r.charging), (66, Some(false)), "{}", row.name);
        assert!(atk_hechi::parse(&req).is_err());
    }
}

#[test]
fn requests_are_single_read_only_status_queries() {
    let holtek = atk_holtek::feature_request();
    assert_eq!(&holtek[..3], &[0x00, 0x82, 0x00]);
    assert!(holtek[3..].iter().all(|b| *b == 0));
    for row in atk_nearlink::ROWS {
        let q = atk_nearlink::request(row.report_id, 1);
        assert_eq!((q[0], q[2], q[3]), (row.report_id, 0, 0x1A));
        assert!(q[4..].iter().all(|b| *b == 0), "no config/pairing command in the NearLink query");
    }
    let hfd = atk_hfd::request();
    assert_eq!(&hfd[..4], &[0x00, 0x02, 0x96, 0x24]);
    assert!(hfd[4..].iter().all(|b| *b == 0));
    let hechi = atk_hechi::request();
    assert_eq!(&hechi[..2], &[0x0B, 0x13]);
    assert!(hechi[2..].iter().all(|b| *b == 0));
}
