//! Live execution of the Razer wireless headset battery reads (PA and BSV2 2020).
//!
//! PA sends a reversible remote-mode handshake (0xE1 on/off) and then only the
//! read-only battery (0x21) and charger (0x2A) commands. BSV2 2020 sends its
//! single documented feature query. Every write goes through the exact
//! collection admitted by [admit]; nothing here changes a device setting.

use std::thread;
use std::time::{Duration, Instant};

use vov_core::protocols::razer_audio::{self, PaLayout, Row, Variant};
use vov_core::protocols::{Error, Reading};

use crate::hid;

/// Battery reply budget for one PA transaction attempt.
pub const PA_BATTERY_BUDGET_MS: u64 = 450;
/// Charger reply budget for one PA transaction attempt.
pub const PA_CHARGE_BUDGET_MS: u64 = 180;
const PA_WAKE_ATTEMPTS: usize = 2;
const PA_ATTEMPTS: usize = 2;
const PA_MAX_READS: usize = 8;
const PA_DRAIN_READS: usize = 8;
const PA_REMOTE_DELAY_MS: u64 = 35;
const BSV2_POLL_MS: u64 = 100;
const BSV2_POLLS: usize = 5;

/// OS caps may omit a direction when the descriptor could not be read; in
/// that case the exact PID/usage/size row is still the gate. When the list is
/// present it must name the report id: a collection declaring another id is
/// never written to.
fn direction_declares(ids: &[u8], report_id: u8) -> bool {
    ids.is_empty() || ids.contains(&report_id)
}

fn admitted_layouts(info: &hid::DeviceInfo) -> Vec<PaLayout> {
    razer_audio::pa_layouts(info.pid)
        .iter()
        .copied()
        .filter(|layout| {
            direction_declares(&info.input_report_ids, layout.report_id)
                && direction_declares(&info.output_report_ids, layout.report_id)
        })
        .collect()
}

/// Runtime gate shared by scan and the wake probe. Refuses before opening a
/// handle unless the exact row, usage, report sizes and report ids match.
pub fn admit(row: &Row, info: &hid::DeviceInfo) -> Result<(), String> {
    if info.vid != razer_audio::VID
        || info.pid != row.pid
        || info.usage_page != row.page
        || info.usage != row.usage
    {
        return Err(format!(
            "E_RAZER: collection does not match the exact {} row",
            row.name
        ));
    }
    match row.variant {
        Variant::Pa => {
            if info.input_len < razer_audio::REPORT_LEN as u16
                || info.output_len < razer_audio::REPORT_LEN as u16
            {
                return Err(format!(
                    "E_RAZER: {} collection has no 64-byte input/output report",
                    row.name
                ));
            }
            if admitted_layouts(info).is_empty() {
                return Err(format!(
                    "E_RAZER: {} collection declares no documented PA report id in both directions",
                    row.name
                ));
            }
            Ok(())
        }
        Variant::Bsv2 => {
            if info.feature_len != razer_audio::REPORT_LEN as u16 {
                return Err(format!(
                    "E_RAZER: {} collection has no 64-byte feature report",
                    row.name
                ));
            }
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pa_query<W, R, S, P>(
    layout: PaLayout,
    cmd: u8,
    attempts: usize,
    budget_ms: u64,
    mut parse: P,
    write: &mut W,
    read: &mut R,
    sleep: &mut S,
) -> Result<u8, String>
where
    W: FnMut(&[u8]) -> Result<(), String>,
    R: FnMut(u32) -> Result<Vec<u8>, String>,
    S: FnMut(u64),
    P: FnMut(&[u8]) -> Result<u8, Error>,
{
    let frame = razer_audio::pa_query_frame(layout, cmd);
    let mut last = format!("E_RAZER: no PA reply to command 0x{cmd:02X}");
    for attempt in 0..attempts {
        // Discard stale / notification reports before asking again. A read
        // timeout simply ends the drain; it is not a device failure.
        for _ in 0..PA_DRAIN_READS {
            if read(5).is_err() {
                break;
            }
        }
        if let Err(error) = write(&frame) {
            return Err(format!(
                "E_RAZER: PA query 0x{cmd:02X} write failed: {error}"
            ));
        }
        let deadline = Instant::now() + Duration::from_millis(budget_ms);
        for _ in 0..PA_MAX_READS {
            let remaining = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            if remaining == 0 {
                break;
            }
            match read(remaining.max(20)) {
                Ok(buffer) => match parse(&buffer) {
                    Ok(value) => return Ok(value),
                    // A foreign report (unsolicited notification, other command,
                    // old queued frame) is not an answer to this transaction.
                    Err(error) => last = format!("E_RAZER: {}", error.text()),
                },
                Err(error) => {
                    last = format!("E_RAZER: {error}");
                    break;
                }
            }
        }
        if attempt + 1 < attempts {
            sleep(15);
        }
    }
    Err(last)
}

fn read_pa_with<W, R, S>(
    layout: PaLayout,
    mut write: W,
    mut read: R,
    mut sleep: S,
) -> Result<Reading, String>
where
    W: FnMut(&[u8]) -> Result<(), String>,
    R: FnMut(u32) -> Result<Vec<u8>, String>,
    S: FnMut(u64),
{
    let wake = razer_audio::pa_remote_frame(layout, true);
    let mut woke = false;
    for attempt in 0..PA_WAKE_ATTEMPTS {
        if write(&wake).is_ok() {
            woke = true;
            break;
        }
        if attempt + 1 < PA_WAKE_ATTEMPTS {
            sleep(50);
        }
    }
    if !woke {
        return Err(
            "E_RAZER: PA receiver did not accept remote mode (nothing queried)".to_string(),
        );
    }
    sleep(PA_REMOTE_DELAY_MS);

    let result = (|| -> Result<Reading, String> {
        let battery = pa_query(
            layout,
            razer_audio::PA_CMD_BATTERY,
            PA_ATTEMPTS,
            PA_BATTERY_BUDGET_MS,
            |buffer| razer_audio::parse_pa_battery(buffer, layout),
            &mut write,
            &mut read,
            &mut sleep,
        )?;
        // A failed charger query leaves charging unknown; it never discards a
        // fresh battery reading.
        let charging = match pa_query(
            layout,
            razer_audio::PA_CMD_CHARGE,
            1,
            PA_CHARGE_BUDGET_MS,
            |buffer| razer_audio::parse_pa_charge(buffer, layout).map(u8::from),
            &mut write,
            &mut read,
            &mut sleep,
        ) {
            Ok(value) => Some(value != 0),
            Err(_) => None,
        };
        let charge = match charging {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        let note = format!(
            "Razer PA rid 0x{:02X}: battery {battery}%, charging {charge}",
            layout.report_id
        );
        Ok(Reading::new(battery, charging, note))
    })();

    // Whatever happened after a successful wake, restore local mode. The
    // reference Windows implementations do the same in their cleanup path.
    let off = razer_audio::pa_remote_frame(layout, false);
    let _ = write(&off);
    sleep(10);
    result
}

fn query_pa(device: &hid::Device, info: &hid::DeviceInfo) -> Result<Reading, String> {
    let layouts = admitted_layouts(info);
    if layouts.is_empty() {
        return Err(
            "E_RAZER: collection declares no documented PA report id in both directions".to_string(),
        );
    }
    let mut last = "E_RAZER: no PA layout answered".to_string();
    for layout in layouts {
        let result = read_pa_with(
            layout,
            |frame: &[u8]| {
                // Interrupt OUT first (the documented PA channel), with the
                // control-transfer output report only as a transport fallback.
                match device.write_report(frame) {
                    Ok(()) => Ok(()),
                    Err(first) => device
                        .set_output_report(frame)
                        .map_err(|second| format!("{first}; control output: {second}")),
                }
            },
            |timeout: u32| device.read_report(razer_audio::REPORT_LEN, timeout),
            |ms: u64| thread::sleep(Duration::from_millis(ms)),
        );
        match result {
            Ok(reading) => return Ok(reading),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn read_bsv2_with<W, R, S>(mut write: W, mut read: R, mut sleep: S) -> Result<Reading, String>
where
    W: FnMut(&[u8]) -> Result<(), String>,
    R: FnMut(usize) -> Result<Vec<u8>, String>,
    S: FnMut(u64),
{
    let request = razer_audio::bsv2_request();
    write(&request).map_err(|error| format!("E_RAZER: BSV2 feature query write failed: {error}"))?;
    let mut last = "E_RAZER: BSV2 receiver did not answer the 0xFF feature query".to_string();
    // Synapse waits about 100 ms between SET_REPORT and GET_REPORT; poll five
    // times over ~500 ms, keeping the newest diagnostic until a fresh header
    // proves a real reading.
    for _ in 0..BSV2_POLLS {
        sleep(BSV2_POLL_MS);
        match read(razer_audio::REPORT_LEN) {
            Ok(buffer) => match razer_audio::parse_bsv2(&buffer) {
                Ok(reading) => return Ok(reading),
                Err(error) => last = format!("E_RAZER: {}", error.text()),
            },
            Err(error) => last = format!("E_RAZER: {error}"),
        }
    }
    Err(last)
}

/// Read one admitted collection. Returns the parsed reading or a diagnostic
/// error; the caller keeps the recognised row with no level on error.
pub fn query(row: &Row, info: &hid::DeviceInfo) -> Result<Reading, String> {
    admit(row, info)?;
    let device = hid::open(&info.path)?;
    match row.variant {
        Variant::Pa => query_pa(&device, info),
        Variant::Bsv2 => read_bsv2_with(
            |frame| device.set_feature(frame),
            |len| device.get_feature(len),
            |ms| thread::sleep(Duration::from_millis(ms)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn pa_info(pid: u16, input_ids: Vec<u8>, output_ids: Vec<u8>) -> hid::DeviceInfo {
        let row = razer_audio::row_for(pid, 0xFF00, 0x0000).unwrap();
        let _ = row;
        hid::DeviceInfo {
            path: format!("\\\\?\\hid#vid_1532&pid_{pid:04x}&mi_03&col01#test"),
            key: format!("group-{pid:04x}"),
            vid: razer_audio::VID,
            pid,
            product: "Razer Headset".to_string(),
            usage_page: 0xFF00,
            usage: 0x0000,
            input_len: 64,
            output_len: 64,
            feature_len: 0,
            input_report_ids: input_ids,
            output_report_ids: output_ids,
        }
    }

    fn bsv2_info(feature_len: u16) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: "\\\\?\\hid#vid_1532&pid_0528&mi_05&col02#test".to_string(),
            key: "group-0528".to_string(),
            vid: razer_audio::VID,
            pid: 0x0528,
            product: "Razer BlackShark V2 Pro".to_string(),
            usage_page: 0xFF00,
            usage: 0x0001,
            input_len: 0,
            output_len: 0,
            feature_len,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    fn pa_reply(layout: PaLayout, cmd: u8, value: u8) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = layout.report_id;
        r[layout.command] = cmd;
        r[layout.command + 1] = 0x01;
        r[layout.command + 2] = 1;
        r[layout.command + 3] = value;
        r
    }

    #[test]
    fn admission_requires_exact_pid_usage_sizes_and_report_id_direction() {
        let row = razer_audio::row_for(0x0555, 0xFF00, 0x0000).unwrap();
        assert!(admit(row, &pa_info(0x0555, vec![0x02], vec![0x02])).is_ok());
        // OS caps unavailable: exact pid/usage/64B row still gates.
        assert!(admit(row, &pa_info(0x0555, vec![], vec![])).is_ok());
        // Declared report id 1 (Barracuda-only layout) is not accepted for 0555.
        assert!(admit(row, &pa_info(0x0555, vec![0x01], vec![0x01])).is_err());
        // Must be declared in both directions.
        assert!(admit(row, &pa_info(0x0555, vec![0x02], vec![0x03])).is_err());
        let mut wrong = pa_info(0x0555, vec![0x02], vec![0x02]);
        wrong.usage = 0x0001;
        assert!(admit(row, &wrong).is_err());
        let mut short = pa_info(0x0555, vec![0x02], vec![0x02]);
        short.output_len = 32;
        assert!(admit(row, &short).is_err());
        let mut wrong_pid = pa_info(0x0555, vec![0x02], vec![0x02]);
        wrong_pid.pid = 0x0556;
        assert!(admit(row, &wrong_pid).is_err());
        // Barracuda Pro accepts its captured rid-1 layout and the Octans rid-2 one.
        let barracuda = razer_audio::row_for(0x053A, 0xFF00, 0x0000).unwrap();
        assert!(admit(barracuda, &pa_info(0x053A, vec![0x01], vec![0x01])).is_ok());
        assert!(admit(barracuda, &pa_info(0x053A, vec![0x02], vec![0x02])).is_ok());
        assert!(admit(barracuda, &pa_info(0x053A, vec![0x03], vec![0x03])).is_err());
        let bs = razer_audio::row_for(0x0528, 0xFF00, 0x0001).unwrap();
        assert!(admit(bs, &bsv2_info(64)).is_ok());
        assert!(admit(bs, &bsv2_info(0)).is_err());
        assert!(admit(bs, &bsv2_info(65)).is_err());
    }

    #[test]
    fn barracuda_pro_layout_preference_follows_the_declared_report_ids() {
        let info = pa_info(0x053A, vec![0x02], vec![0x02]);
        assert_eq!(admitted_layouts(&info), vec![razer_audio::PA_RID2]);
        let info = pa_info(0x053A, vec![0x01], vec![0x01]);
        assert_eq!(admitted_layouts(&info), vec![razer_audio::PA_RID1]);
        let info = pa_info(0x053A, vec![], vec![]);
        assert_eq!(admitted_layouts(&info), vec![razer_audio::PA_RID1, razer_audio::PA_RID2]);
    }

    #[test]
    fn pa_session_wakes_queries_battery_and_charge_then_restores_local_mode() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let mut replies: VecDeque<Vec<u8>> = VecDeque::from(vec![
            pa_reply(razer_audio::PA_RID2, razer_audio::PA_CMD_BATTERY, 84),
            pa_reply(razer_audio::PA_RID2, razer_audio::PA_CMD_CHARGE, 1),
        ]);
        let result = read_pa_with(
            razer_audio::PA_RID2,
            |frame| {
                writes.push(frame.to_vec());
                Ok(())
            },
            |timeout| {
                if timeout <= 5 {
                    return Err("E_HID: drain empty".to_string());
                }
                replies
                    .pop_front()
                    .ok_or_else(|| "E_HID: the device did not answer".to_string())
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(result.battery, 84);
        assert_eq!(result.charging, Some(true));
        assert_eq!(writes.len(), 4, "wake, battery query, charge query, remote off");
        assert_eq!(writes[0], razer_audio::pa_remote_frame(razer_audio::PA_RID2, true));
        assert_eq!(writes[1], razer_audio::pa_query_frame(razer_audio::PA_RID2, 0x21));
        assert_eq!(writes[2], razer_audio::pa_query_frame(razer_audio::PA_RID2, 0x2A));
        assert_eq!(writes[3], razer_audio::pa_remote_frame(razer_audio::PA_RID2, false));
    }

    #[test]
    fn pa_session_skips_charge_when_battery_gets_no_reply_and_always_turns_remote_off() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let result = read_pa_with(
            razer_audio::PA_RID2,
            |frame| {
                writes.push(frame.to_vec());
                Ok(())
            },
            |_| Err("E_HID: the device did not answer".to_string()),
            |_| {},
        );
        assert!(result.is_err());
        assert_eq!(
            writes.iter().filter(|f| f == &&razer_audio::pa_query_frame(razer_audio::PA_RID2, 0x21)).count(),
            PA_ATTEMPTS,
            "battery is retried the bounded number of times"
        );
        assert!(writes.iter().all(|f| f != &razer_audio::pa_query_frame(razer_audio::PA_RID2, 0x2A)),
            "no charger query after a failed battery query");
        assert_eq!(writes.last().unwrap(), &razer_audio::pa_remote_frame(razer_audio::PA_RID2, false));
    }

    #[test]
    fn pa_charge_failure_keeps_battery_and_marks_charging_unknown() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let mut replies: VecDeque<Vec<u8>> = VecDeque::from(vec![
            pa_reply(razer_audio::PA_RID2, razer_audio::PA_CMD_BATTERY, 67),
        ]);
        let result = read_pa_with(
            razer_audio::PA_RID2,
            |frame| {
                writes.push(frame.to_vec());
                Ok(())
            },
            |timeout| {
                if timeout <= 5 {
                    return Err("E_HID: drain empty".to_string());
                }
                replies
                    .pop_front()
                    .ok_or_else(|| "E_HID: no charger reply".to_string())
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(result.battery, 67);
        assert_eq!(result.charging, None);
        assert_eq!(writes.len(), 4);
        assert_eq!(writes[3], razer_audio::pa_remote_frame(razer_audio::PA_RID2, false));
    }

    #[test]
    fn pa_foreign_reports_before_the_ack_are_ignored_and_the_ack_is_accepted() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let mut foreign = vec![0u8; 64];
        foreign[0] = 0x02;
        foreign[10] = 0x20;
        foreign[12] = 0x20;
        foreign[13] = 0x01;
        foreign[14] = 1;
        foreign[15] = 42;
        let mut replies: VecDeque<Vec<u8>> = VecDeque::from(vec![
            foreign,
            pa_reply(razer_audio::PA_RID2, razer_audio::PA_CMD_BATTERY, 50),
            pa_reply(razer_audio::PA_RID2, razer_audio::PA_CMD_CHARGE, 0),
        ]);
        let result = read_pa_with(
            razer_audio::PA_RID2,
            |frame| {
                writes.push(frame.to_vec());
                Ok(())
            },
            |timeout| {
                if timeout <= 5 {
                    return Err("E_HID: drain empty".to_string());
                }
                replies
                    .pop_front()
                    .ok_or_else(|| "E_HID: the device did not answer".to_string())
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(result.battery, 50, "unsolicited 0x20 notification must not be read as 0x21");
        assert_eq!(result.charging, Some(false));
        assert_eq!(writes.len(), 4);
    }

    #[test]
    fn pa_write_failure_during_wake_sends_no_query_and_no_remote_off() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let result = read_pa_with(
            razer_audio::PA_RID2,
            |frame| {
                writes.push(frame.to_vec());
                Err("E_HID: write failed".to_string())
            },
            |_| panic!("nothing may be read when the wake write failed"),
            |_| {},
        );
        assert!(result.is_err());
        assert_eq!(writes.len(), PA_WAKE_ATTEMPTS);
        assert!(writes.iter().all(|f| f == &razer_audio::pa_remote_frame(razer_audio::PA_RID2, true)));
    }

    #[test]
    fn bsv2_session_writes_one_query_skips_stale_header_and_returns_fresh_reply() {
        let mut writes: Vec<Vec<u8>> = Vec::new();
        let mut stale = vec![0u8; 64];
        stale[..9].copy_from_slice(&razer_audio::BSV2_STALE_PREFIX);
        stale[14] = 77;
        let mut fresh = vec![0u8; 64];
        fresh[..9].copy_from_slice(&razer_audio::BSV2_FRESH_PREFIX);
        fresh[11] = 0x03;
        fresh[12] = 0x0D;
        fresh[13] = 0xE0;
        fresh[14] = 30;
        let mut replies: VecDeque<Vec<u8>> = VecDeque::from(vec![stale, fresh]);
        let mut reads = 0usize;
        let result = read_bsv2_with(
            |frame| {
                writes.push(frame.to_vec());
                Ok(())
            },
            |len| {
                assert_eq!(len, 64);
                reads += 1;
                replies
                    .pop_front()
                    .ok_or_else(|| "E_HID: no feature report".to_string())
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(writes, vec![razer_audio::bsv2_request().to_vec()]);
        assert_eq!(reads, 2, "the stale header must not end polling nor be published");
        assert_eq!(result.battery, 30);
        assert_eq!(result.charging, Some(false));
    }

    #[test]
    fn bsv2_session_reports_charging_without_a_level_and_fails_after_five_polls() {
        let mut charging = vec![0u8; 64];
        charging[..9].copy_from_slice(&razer_audio::BSV2_FRESH_PREFIX);
        charging[11] = 0x09;
        charging[12] = 0x10;
        charging[13] = 0x80;
        charging[14] = 80;
        let mut replies: VecDeque<Vec<u8>> = VecDeque::from(vec![charging]);
        let reading = read_bsv2_with(
            |_| Ok(()),
            |_| replies.pop_front().ok_or_else(|| "E_HID: no feature report".to_string()),
            |_| {},
        )
        .unwrap();
        assert!(reading.on_power);
        assert_eq!(reading.charging, Some(true));
        let mut reads = 0usize;
        let error = read_bsv2_with(
            |_| Ok(()),
            |_| {
                reads += 1;
                Err("E_HID: no feature report".to_string())
            },
            |_| {},
        )
        .unwrap_err();
        assert!(error.contains("no feature report"), "{error}");
        assert_eq!(reads, BSV2_POLLS);
    }
}