//! Live reads for SteelSeries 2.4G receivers / mice / keyboards (VID 1038).
//!
//! Flow (Octans run_feature_or_output_live / hid_query_tx_ctx): drain up to 32
//! stale input reports (8 ms each), write the fixed read-only status query with
//! HidD_SetOutputReport first and overlapped WriteFile as the fallback, then
//! read up to 4 reports (150 ms each) and return the first one the parser
//! accepts. Two-step variants (Apex Pro, Arctis Pro Wireless, Arctis 7 2018)
//! send their link-check query first, read up to 4 reports (140 ms each) and
//! only send the battery query when the device reports linked. The 1038:FFFF
//! wildcard rows are claimed only from a reply carrying their header. No
//! checksum exists and only battery-status queries are ever sent.

use vov_core::protocols::steelseries as ss;
use vov_core::protocols::Reading;

use crate::hid;

const QUERY_ATTEMPTS: usize = 4;
const READ_TIMEOUT_MS: u32 = 150;
const LINK_ATTEMPTS: usize = 4;
const LINK_TIMEOUT_MS: u32 = 140;
const DRAIN_ATTEMPTS: usize = 32;
const DRAIN_TIMEOUT_MS: u32 = 8;

/// The exact row registered for this collection, gated on the variant's
/// documented minimum output report length. The two 1038:FFFF wildcard rows
/// are handled by [query_wildcard] instead.
pub fn row_for(info: &hid::DeviceInfo) -> Option<&'static ss::Row> {
    let row = ss::row_for(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        hid::interface_number(&info.path),
    )?;
    ((info.output_len as usize) >= ss::min_output_len(row.variant)).then_some(row)
}

/// Try the exact row for this collection, or the wildcard pair when no exact
/// row matches. None means "no SteelSeries row for this collection". Used by
/// the wake watcher (`probe_id`).
pub fn query_any(info: &hid::DeviceInfo) -> Option<Result<Reading, String>> {
    if let Some(row) = row_for(info) {
        return Some(query(row, info));
    }
    query_wildcard(info).map(|hit| hit.reading)
}

fn head(reply: &[u8]) -> String {
    let shown: Vec<String> = reply.iter().take(4).map(|byte| format!("{byte:02X}")).collect();
    if shown.is_empty() {
        "empty".to_string()
    } else {
        shown.join(" ")
    }
}

fn write_frame(device: &hid::Device, frame: &[u8]) -> Result<(), String> {
    if let Err(first_error) = device.set_output_report(frame) {
        device.write_report(frame).map_err(|second_error| {
            format!("E_STEELSERIES: write failed ({first_error}; {second_error})")
        })?;
    }
    Ok(())
}

/// PROTO_F_DRAIN_FIRST: drop up to 32 stale reports before the first query.
fn drain(read: &mut impl FnMut(u32) -> Result<Vec<u8>, String>) {
    for _ in 0..DRAIN_ATTEMPTS {
        match read(DRAIN_TIMEOUT_MS) {
            Ok(report) if !report.is_empty() => continue,
            _ => break,
        }
    }
}

/// Read the two-step link check: up to four reports, 140 ms each. Only the
/// documented replies are classified; anything else is skipped.
fn read_link_reply(
    variant: ss::Variant,
    read: &mut impl FnMut(u32) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let mut last_error = format!("no link-check reply in {LINK_ATTEMPTS} reads");
    for _ in 0..LINK_ATTEMPTS {
        match read(LINK_TIMEOUT_MS) {
            Ok(reply) => match ss::link_check(variant, &reply) {
                ss::LinkCheck::Linked => return Ok(()),
                ss::LinkCheck::Unlinked(reason) => {
                    return Err(format!("device reports not linked: {reason}"));
                }
                ss::LinkCheck::Unrecognized => {
                    last_error = format!("unexpected link reply ({})", head(&reply));
                }
            },
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Read up to four battery replies (150 ms each). `shaped` records whether any
/// reply carried the variant's header even if the parser refused it; only the
/// wildcard rows use that flag to keep their row visible with "—".
fn read_battery(
    variant: ss::Variant,
    read: &mut impl FnMut(u32) -> Result<Vec<u8>, String>,
    shaped: &mut bool,
) -> Result<Reading, String> {
    let mut last_error = "no battery reply".to_string();
    for _ in 0..QUERY_ATTEMPTS {
        match read(READ_TIMEOUT_MS) {
            Ok(reply) => {
                if ss::reply_shape(variant, &reply) {
                    *shaped = true;
                }
                match ss::parse(variant, &reply) {
                    Ok(reading) => return Ok(reading),
                    Err(error) => last_error = error.text(),
                }
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// One complete exchange: drain, optional link check, battery query, up to four
/// battery reads. The link-gated two-step variants only send their second query
/// after a linked reply.
fn exchange(
    variant: ss::Variant,
    pid: u16,
    output_len: usize,
    write: &mut impl FnMut(&[u8]) -> Result<(), String>,
    read: &mut impl FnMut(u32) -> Result<Vec<u8>, String>,
    shaped: &mut bool,
) -> Result<Reading, String> {
    drain(read);
    if ss::link_check_required(variant, pid) {
        let frame = ss::link_request(variant, output_len)
            .ok_or_else(|| "E_STEELSERIES: no link-check frame for a two-step variant".to_string())?;
        write(&frame)?;
        read_link_reply(variant, read).map_err(|error| format!("E_STEELSERIES: {error}"))?;
    }
    let frame = ss::request(variant, output_len);
    write(&frame)?;
    read_battery(variant, read, shaped).map_err(|error| format!("E_STEELSERIES: {error}"))
}

pub fn query(row: &ss::Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    let min = ss::min_output_len(row.variant);
    if (info.output_len as usize) < min {
        return Err(format!(
            "E_STEELSERIES: {} needs an output report of at least {min} bytes, collection has {}; query not sent",
            row.name, info.output_len
        ));
    }
    let interface = hid::interface_number(&info.path);
    if !ss::row_matches(row, info.vid, info.pid, info.usage_page, info.usage, interface) {
        return Err(format!("E_STEELSERIES: collection does not match {}", row.name));
    }
    let device = hid::open(&info.path)?;
    let read_len = (info.input_len as usize).max(64);
    let mut write = |frame: &[u8]| write_frame(&device, frame);
    let mut read = |timeout: u32| device.read_report(read_len, timeout);
    let mut shaped = false;
    exchange(
        row.variant,
        info.pid,
        info.output_len as usize,
        &mut write,
        &mut read,
        &mut shaped,
    )
}

/// A 1038:FFFF wildcard collection and the model its replies proved.
pub struct WildcardHit {
    pub row: &'static ss::Row,
    /// Err for a header-matching offline/rejected frame: the model stays
    /// claimed, the scan keeps its row with no level ("—").
    pub reading: Result<Reading, String>,
}

/// Probe the wildcard rows in order and stop at the first one a reply proves
/// (valid reading, or a header-matching frame the parser refused).
fn first_proven_wildcard(
    rows: Vec<&'static ss::Row>,
    mut probe: impl FnMut(&'static ss::Row) -> (Result<Reading, String>, bool),
) -> Option<WildcardHit> {
    for row in rows {
        let (result, shaped) = probe(row);
        match result {
            Ok(reading) => return Some(WildcardHit { row, reading: Ok(reading) }),
            Err(error) if shaped => return Some(WildcardHit { row, reading: Err(error) }),
            Err(_) => continue,
        }
    }
    None
}

/// Probe the Octans 1038:FFFF wildcard rows (NOVA7 first when interface 3
/// matches, then AEROX). Sends only the two documented battery queries and
/// returns None unless a reply carries one protocol's header, so an
/// unidentified FFFF collection is never labelled or claimed.
pub fn query_wildcard(info: &hid::DeviceInfo) -> Option<WildcardHit> {
    let interface = hid::interface_number(&info.path);
    let rows = ss::wildcard_rows_for(
        info.vid,
        info.pid,
        info.usage_page,
        info.usage,
        interface,
    );
    if rows.is_empty() || (info.output_len as usize) < ss::min_output_len(ss::Variant::Nova7) {
        return None;
    }
    let device = hid::open(&info.path).ok()?;
    let read_len = (info.input_len as usize).max(64);
    first_proven_wildcard(rows, |row| {
        let mut write = |frame: &[u8]| write_frame(&device, frame);
        let mut read = |timeout: u32| device.read_report(read_len, timeout);
        let mut shaped = false;
        let result = exchange(
            row.variant,
            info.pid,
            info.output_len as usize,
            &mut write,
            &mut read,
            &mut shaped,
        );
        (result, shaped)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    struct Fake {
        writes: Vec<Vec<u8>>,
        reads: RefCell<VecDeque<Result<Vec<u8>, String>>>,
    }

    impl Fake {
        fn new(replies: Vec<Result<Vec<u8>, String>>) -> Self {
            Self { writes: Vec::new(), reads: RefCell::new(replies.into()) }
        }
    }

    fn reply(bytes: &[u8]) -> Result<Vec<u8>, String> {
        Ok(bytes.to_vec())
    }

    fn timeout() -> Result<Vec<u8>, String> {
        Err("timeout".to_string())
    }

    /// Run one exchange against a scripted channel. The first scripted read is
    /// consumed by the stale-report drain (timeout ends it), then the remaining
    /// entries answer the link check / battery reads in order.
    fn run(
        variant: ss::Variant,
        pid: u16,
        output_len: usize,
        replies: Vec<Result<Vec<u8>, String>>,
    ) -> (Result<Reading, String>, Vec<Vec<u8>>, bool) {
        let fake = RefCell::new(Fake::new(replies));
        let mut shaped = false;
        let result = {
            let mut write = |frame: &[u8]| {
                fake.borrow_mut().writes.push(frame.to_vec());
                Ok(())
            };
            let mut read = |_timeout: u32| {
                fake.borrow_mut()
                    .reads
                    .borrow_mut()
                    .pop_front()
                    .unwrap_or_else(timeout)
            };
            exchange(variant, pid, output_len, &mut write, &mut read, &mut shaped)
        };
        let fake = fake.into_inner();
        (result, fake.writes, shaped)
    }

    #[test]
    fn single_step_variants_send_their_documented_frame_and_parse_the_reply() {
        let (result, writes, _) = run(
            ss::Variant::Arctis9,
            0x12C2,
            64,
            vec![timeout(), reply(&[0x00, 0xAA, 0x01, 0x00, 0x7F, 0x01])],
        );
        let reading = result.unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(writes.len(), 1);
        assert_eq!(&writes[0][..2], &[0x00, 0x20]);
        assert_eq!(writes[0].len(), 64);

        // Arctis 1: output_len 200 falls back to a 31-byte request.
        let (result, writes, _) = run(
            ss::Variant::Arctis1,
            0x12B3,
            200,
            vec![timeout(), reply(&[0x06, 0x12, 0x00, 67])],
        );
        assert_eq!(result.unwrap().battery, 67);
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].len(), 31);
        assert_eq!(&writes[0][..2], &[0x06, 0x12]);

        // Arctis 7 1260/1252 skips the link check and sends 06 18 directly.
        let (result, writes, _) = run(
            ss::Variant::Arctis7,
            0x1260,
            31,
            vec![timeout(), reply(&[0x06, 0x18, 55, 0x00])],
        );
        assert_eq!(result.unwrap().battery, 55);
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].len(), 31);
        assert_eq!(&writes[0][..2], &[0x06, 0x18]);
    }

    #[test]
    fn arctis7_2018_asks_06_14_before_06_18_and_stops_when_unlinked() {
        let (result, writes, _) = run(
            ss::Variant::Arctis7,
            0x12AD,
            64,
            vec![timeout(), reply(&[0x06, 0x14, 0x03, 0x00]), reply(&[0x06, 0x18, 42, 0x00])],
        );
        assert_eq!(result.unwrap().battery, 42);
        assert_eq!(writes.len(), 2);
        assert_eq!(&writes[0][..2], &[0x06, 0x14]);
        assert_eq!(&writes[1][..2], &[0x06, 0x18]);
        assert_eq!(writes[1].len(), 64);

        // Link byte 02 = not connected: the level query must not be sent.
        let (result, writes, _) = run(
            ss::Variant::Arctis7,
            0x12AD,
            64,
            vec![timeout(), reply(&[0x06, 0x14, 0x02, 0x00])],
        );
        assert!(result.unwrap_err().contains("not linked"));
        assert_eq!(writes.len(), 1);
        assert_eq!(&writes[0][..2], &[0x06, 0x14]);
    }

    #[test]
    fn pro_wireless_gates_40_aa_behind_the_41_aa_state_reply() {
        let (result, writes, _) = run(
            ss::Variant::ProWireless,
            0x1290,
            31,
            vec![timeout(), reply(&[0x04]), reply(&[0x00, 0x02])],
        );
        let reading = result.unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, None);
        assert_eq!(writes.len(), 2);
        assert_eq!(&writes[0][..2], &[0x41, 0xAA]);
        assert_eq!(&writes[1][..2], &[0x40, 0xAA]);
        assert_eq!(writes[0].len(), 31);
        assert_eq!(writes[1].len(), 31);

        let (result, writes, _) = run(
            ss::Variant::ProWireless,
            0x1290,
            31,
            vec![timeout(), reply(&[0x02])],
        );
        assert!(result.is_err());
        assert_eq!(writes.len(), 1, "state 02 must not be followed by 40 AA");
        assert_eq!(&writes[0][..2], &[0x41, 0xAA]);
    }

    #[test]
    fn apex_pro_asks_00_bc_first_and_parses_00_d2_with_the_aerox_layout() {
        let (result, writes, _) = run(
            ss::Variant::ApexPro,
            0x1644,
            64,
            vec![
                timeout(),
                reply(&[0x00, 0xBC, 0x01]),
                reply(&[0x00, 0xD2, 0x8B]),
            ],
        );
        let reading = result.unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(writes.len(), 2);
        assert_eq!(&writes[0][..2], &[0x00, 0xBC]);
        assert_eq!(&writes[1][..2], &[0x00, 0xD2]);
        assert!(writes.iter().all(|w| w.len() == 64));

        let (result, writes, _) = run(
            ss::Variant::ApexPro,
            0x1644,
            64,
            vec![timeout(), reply(&[0x00, 0xBC, 0x00])],
        );
        assert!(result.is_err());
        assert_eq!(writes.len(), 1, "00 D2 must not be sent when BC reports unlinked");
        assert_eq!(&writes[0][..2], &[0x00, 0xBC]);
    }

    #[test]
    fn unrelated_reports_are_skipped_until_a_valid_reply() {
        let (result, writes, _) = run(
            ss::Variant::Arctis9,
            0x12C2,
            64,
            vec![
                timeout(),
                reply(&[0x01, 0x02, 0x03, 0x04]),
                timeout(),
                reply(&[0x00, 0xAA, 0x01, 0x00, 0x7F, 0x01]),
            ],
        );
        assert_eq!(result.unwrap().battery, 50);
        assert_eq!(writes.len(), 1);
        // Four unreadable replies fail without sending anything else.
        let (result, writes, _) = run(
            ss::Variant::Arctis9,
            0x12C2,
            64,
            vec![
                timeout(),
                reply(&[0u8; 64]),
                reply(&[0u8; 64]),
                reply(&[0u8; 64]),
                reply(&[0u8; 64]),
            ],
        );
        assert!(result.is_err());
        assert_eq!(writes.len(), 1);
    }

    #[test]
    fn wildcard_rows_need_a_reply_that_proves_the_model() {
        let both: Vec<&'static ss::Row> = ss::wildcard_rows_for(0x1038, 0xFFFF, 0xFFC0, 0x0000, Some(3));
        assert_eq!(both.len(), 2);
        // NOVA7 proves itself with a valid B0 frame; AEROX is never asked.
        let hit = first_proven_wildcard(both.clone(), |row| match row.variant {
            ss::Variant::Nova7 => (
                ss::parse(row.variant, &[0x00, 0xB0, 0x03, 50, 0x01]).map_err(|e| e.text()),
                true,
            ),
            _ => panic!("AEROX must not be probed after NOVA7 answered"),
        })
        .expect("hit");
        assert_eq!(hit.row.variant, ss::Variant::Nova7);
        assert_eq!(hit.reading.unwrap().battery, 50);

        // A B0 header with an offline payload keeps NOVA7 and reports Err.
        let hit = first_proven_wildcard(both.clone(), |row| match row.variant {
            ss::Variant::Nova7 => (
                ss::parse(row.variant, &[0x00, 0xB0, 0x02, 50, 0x00]).map_err(|e| e.text()),
                true,
            ),
            _ => panic!("AEROX must not be probed after a NOVA7 header"),
        })
        .expect("claimed from header");
        assert_eq!(hit.row.variant, ss::Variant::Nova7);
        assert!(hit.reading.is_err());

        // No NOVA7 header: fall through to AEROX, whose D2 frame proves it.
        let hit = first_proven_wildcard(both.clone(), |row| match row.variant {
            ss::Variant::Nova7 => (Err("timeout".to_string()), false),
            ss::Variant::Aerox => (
                ss::parse(row.variant, &[0x00, 0xD2, 0x0B]).map_err(|e| e.text()),
                true,
            ),
            _ => panic!("unexpected wildcard row"),
        })
        .expect("aerox");
        assert_eq!(hit.row.variant, ss::Variant::Aerox);
        assert_eq!(hit.reading.unwrap().battery, 50);

        // Neither header came back: no model is claimed.
        let none = first_proven_wildcard(both, |_| (Err("garbage".to_string()), false));
        assert!(none.is_none());
    }

    #[test]
    fn query_refuses_to_send_when_the_collection_is_too_short_or_mismatched() {
        let info = hid::DeviceInfo {
            vid: 0x1038,
            pid: 0x1644,
            path: "\\\\?\\hid#vid_1038&pid_1644&mi_03&col01#test".to_string(),
            usage_page: 0xFFC0,
            usage: 0x0001,
            output_len: 32,
            input_len: 64,
            ..Default::default()
        };
        let row = ss::row_for(0x1038, 0x1644, 0xFFC0, 0x0001, Some(3)).expect("apex row");
        let error = query(row, &info).unwrap_err();
        assert!(error.contains("at least 64") && error.contains("query not sent"), "{error}");

        let row = ss::row_for(0x1038, 0x12C2, 0xFFC0, 0x0001, Some(0)).expect("arctis9 row");
        let info = hid::DeviceInfo {
            vid: 0x1038,
            pid: 0x12C2,
            path: "\\\\?\\hid#vid_1038&pid_12c2&mi_03&col01#test".to_string(),
            usage_page: 0xFFC0,
            usage: 0x0001,
            output_len: 64,
            ..Default::default()
        };
        assert!(query(row, &info).unwrap_err().contains("does not match"));

        // row_for applies the variant minimum; query re-checks it as a guard for
        // direct callers.
        let short = hid::DeviceInfo {
            vid: 0x1038,
            pid: 0x12C2,
            path: "\\\\?\\hid#vid_1038&pid_12c2&mi_00&col01#test".to_string(),
            usage_page: 0xFFC0,
            usage: 0x0001,
            output_len: 7,
            ..Default::default()
        };
        assert!(row_for(&short).is_none(), "lookup applies the Arctis 9 minimum");
        let core_row = ss::row_for(0x1038, 0x12C2, 0xFFC0, 0x0001, Some(0)).expect("arctis9 row");
        assert!(query(core_row, &short).unwrap_err().contains("at least 8"));
    }
}