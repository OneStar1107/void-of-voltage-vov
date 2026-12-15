//! Synthetic matrix for the ATK MouseInfo mice and N9 V2 headset protocols.
//! These verify the exact admission guards and documented byte layouts only;
//! none of these fixtures is a real hardware capture.

use vov_core::protocols::{atk_mouseinfo as mi, atk_n9 as n9};

#[test]
fn mouseinfo_exact_collections_and_guards() {
    for row in mi::ROWS {
        assert!(row.name.chars().count() <= 32, "{} too long", row.name);
        assert!(mi::admit(0x373B, row.pid, row.page, row.usage, 64, 64).is_some());
        assert!(mi::admit(0x373B, row.pid, row.page, row.usage, 63, 64).is_none());
        assert!(mi::admit(0x373B, row.pid, row.page, row.usage, 64, 65).is_none());
    }
    for pid in [0x12F5u16, 0x124Fu16, 0xFFFF] {
        assert!(n9::admit(0x373B, pid, 0xFF90, 0x0001, 64, 64).is_none());
        assert!(mi::admit(0x373B, pid, 0xFF05, 0x0001, 64, 64).is_none());
    }
    assert!(mi::admit(0x373B, 0xFFFF, 0xFFA0, 0x0001, 64, 64).is_none());
    assert!(mi::admit(0x373B, 0xFFFF, 0xFF88, 0x0001, 64, 64).is_none());
    assert!(mi::admit(0x373B, 0xFFFF, 0xFF04, 0x0000, 64, 64).is_none(), "CompX 373B FF04 is intentionally not claimed here");
    assert!(mi::admit(0x373B, 0xFFFF, 0xFF80, 0x0001, 64, 64).is_none());
}

#[test]
fn mouseinfo_synthetic_reply_and_failures() {
    let mut r = vec![0u8; 64];
    r[0] = 0x0B; r[1] = 0x13; r[17] = 1; r[18] = 84; r[19] = 0; r[20] = 1;
    let reading = mi::parse(&r, 0x0B, false).unwrap();
    assert_eq!((reading.battery, reading.charging), (84, Some(true)));
    r[17] = 0; r[20] = 0;
    assert!(mi::parse(&r, 0x0B, false).is_err(), "wireless_connected=0 is offline");
    r[18] = 0;
    assert!(mi::parse(&r, 0x0B, true).is_err(), "wired 0% is never a reading");
    let mut r8 = vec![0u8; 64];
    r8[0] = 0x08; r8[1] = 0x13; r8[17] = 0; r8[18] = 52; r8[20] = 1;
    assert_eq!(mi::parse(&r8, 0x08, false).unwrap().battery, 52);
    assert!(mi::parse(&r8, 0x0B, false).is_err());
    for row in mi::ROWS {
        let ids = mi::proven_report_ids(row, &[row.report_id], &[row.report_id]);
        assert_eq!(ids, vec![row.report_id]);
        assert!(mi::proven_report_ids(row, &[row.report_id], &[]).is_empty());
    }
}

#[test]
fn n9_six_rows_and_synthetic_replies() {
    for row in n9::ROWS {
        assert!(row.name.chars().count() <= 32, "{} too long", row.name);
        assert!(n9::admit(0x373B, row.pid, 0xFF90, 0x0001, 22, 64).is_some());
        assert!(n9::admit(0x373B, row.pid, 0xFF90, 0x0001, 32, 64).is_some());
        assert!(n9::admit(0x373B, row.pid, 0xFF90, 0x0001, 64, 64).is_some());
        assert!(n9::admit(0x373B, row.pid, 0xFF82, 0x0001, 64, 64).is_none());
        assert!(n9::admit(0x373B, row.pid, 0xFF90, 0x0001, 21, 64).is_none());
        assert!(n9::admit(0x373B, row.pid, 0xFF90, 0x0001, 65, 64).is_none());
        for state in [0x02u8, 0x03, 0x04] {
            for len in [22usize, 32, 64] {
                let mut reply = vec![0u8; len];
                reply[0] = 0x55; reply[1] = 0x65; reply[2] = 73; reply[3] = state;
                let reading = n9::parse(&reply).unwrap();
                assert_eq!(reading.battery, if state == 0x04 { 100 } else { 73 });
                assert_eq!(reading.charging, Some(state == 0x03));
            }
        }
    }
    let mut off = vec![0u8; 64];
    off[0] = 0x55; off[1] = 0x65; off[2] = 50; off[3] = 0x1A;
    assert!(n9::no_reading_reply(&off));
    assert!(n9::parse(&off).is_err());
    assert!(n9::descriptors_proven(&[0x55], &[0x55]));
    assert!(n9::descriptors_proven(&[0x55], &[]));
    assert!(!n9::descriptors_proven(&[0x55], &[0x55, 0x65]));
    let q = n9::request();
    assert_eq!(&q[..3], &[0x55, 0x65, 0x01]);
    assert!(n9::parse(&q).is_err());
}
