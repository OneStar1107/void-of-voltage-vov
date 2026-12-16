//! Live execution of the Razer 90-byte feature-report battery/charge reads.

use std::thread;
use std::time::{Duration, Instant};

use vov_core::protocols::razer::{self, Reply};
use vov_core::protocols::Reading;

use crate::hid;

/// Battery answers on a 2.4G link can arrive late, and Razer Synapse/RGB
/// software shares the same feature mailbox and leaves foreign replies behind.
/// Poll long enough for a real answer, and resend only after repeated foreign
/// packets (MyFinder razer.py / X-Battery razer.rs).
const BATTERY_POLL_MS: u64 = 700;
const CHARGE_POLL_MS: u64 = 260;
const MAX_SENDS: u32 = 3;

/// The Razer battery-only path uses the primary mouse control collection
/// (`MI_00`, 0001:0002) even when HID reports no feature reports for it.
fn primary_mouse_interface(info: &hid::DeviceInfo) -> bool {
    let lower = info.path.to_ascii_lowercase();
    let Some(hardware_id) = lower.split('#').nth(1) else { return false; };
    let fields: Vec<&str> = hardware_id.split('&').collect();
    let vid = format!("vid_{:04x}", info.vid);
    let pid = format!("pid_{:04x}", info.pid);
    let count = |prefix: &str| fields.iter().filter(|field| field.starts_with(prefix)).count();
    count("vid_") == 1 && fields.contains(&vid.as_str())
        && count("pid_") == 1 && fields.contains(&pid.as_str())
        && count("mi_") == 1 && fields.contains(&"mi_00")
}

/// Feature report length this collection can exchange, or None when it is not
/// a Razer 90-byte battery endpoint we have evidence for.
pub fn report_length(info: &hid::DeviceInfo) -> Option<usize> {
    if info.vid != 0x1532 { return None; }
    let flen = info.feature_len as usize;
    if (90..=128).contains(&flen) { return Some(flen); }
    if flen == 0
        && razer::battery_only_pid(info.pid)
        && info.usage_page == 0x0001
        && info.usage == 0x0002
        && primary_mouse_interface(info)
    {
        // X-Battery sends/receives the full 91-byte feature buffer for these
        // reviewed PIDs even though the collection advertises no feature report.
        return Some(91);
    }
    None
}

fn exchange_with<SendFn, GetFn, SleepFn>(
    tid: u8,
    cmd: u8,
    size: u8,
    budget_ms: u64,
    mut send: SendFn,
    mut get: GetFn,
    mut sleep: SleepFn,
) -> Reply
where
    SendFn: FnMut() -> bool,
    GetFn: FnMut() -> Option<Vec<u8>>,
    SleepFn: FnMut(u64),
{
    let deadline = Instant::now() + Duration::from_millis(budget_ms);
    if !send() { return Reply::Ignore; }
    let mut sends = 1u32;
    let mut foreign = 0u32;
    let mut last = Reply::Ignore;
    sleep(30);
    for _ in 0..12 {
        if Instant::now() >= deadline { break; }
        if let Some(response) = get() {
            match razer::decode(&response, tid, cmd, size) {
                Reply::Ok(args) => return Reply::Ok(args),
                // These are final answers for this transaction id; the caller
                // decides whether another id is worth asking.
                Reply::Unsupported => return Reply::Unsupported,
                Reply::Offline => return Reply::Offline,
                Reply::Busy => last = Reply::Busy,
                Reply::Ignore => {
                    // Synapse/RGB reply has another command; our answer may still
                    // be queued, or our request was overwritten before it was read.
                    last = Reply::Ignore;
                    foreign += 1;
                    if foreign % 4 == 0 && sends < MAX_SENDS {
                        if !send() { break; }
                        sends += 1;
                    }
                }
            }
        }
        if Instant::now() >= deadline { break; }
        sleep(60);
    }
    last
}

fn transact(device: &hid::Device, flen: usize, tid: u8, cmd: u8, size: u8, budget_ms: u64) -> Reply {
    let Some(frame) = razer::report(flen, tid, cmd, size) else { return Reply::Ignore; };
    exchange_with(
        tid, cmd, size, budget_ms,
        || device.set_feature(&frame).is_ok(),
        || device.get_feature(flen).ok(),
        |ms| thread::sleep(Duration::from_millis(ms)),
    )
}

/// Ask every candidate transaction id until one returns a battery level.
/// 0x05/0x03 (unsupported), 0x04 (offline), busy and foreign replies are all
/// specific to one id: trying the remaining ids is required (Octans and
/// BatteryHub both walk the list; an offline reply on one id does not prove
/// the next id is unavailable). Only an accepted 0x02 battery frame wins.
fn battery_with<AskFn>(tids: &[u8], mut ask: AskFn) -> Result<Reading, String>
where
    AskFn: FnMut(u8, u8) -> Reply,
{
    let mut last_error = "E_RAZER: no reply".to_string();
    let mut offline_error: Option<String> = None;
    for tid in tids.iter().copied() {
        let reply = ask(tid, razer::BATTERY_CMD);
        match razer::parse_battery(&reply) {
            Ok(mut reading) => {
                let charge = razer::parse_charge(&ask(tid, razer::CHARGE_CMD));
                if let Some(charging) = charge {
                    reading.charging = Some(charging);
                    reading.note.push_str(if charging { ", charging" } else { ", not charging" });
                }
                return Ok(reading);
            }
            Err(error) => {
                let message = format!("E_RAZER: {}", error.text());
                if matches!(reply, Reply::Offline) { offline_error = Some(message); } else { last_error = message; }
            }
        }
    }
    Err(offline_error.unwrap_or(last_error))
}

fn clean_name(product: &str) -> String {
    let mut n = product.trim().to_string();
    for suffix in [" Dongle", " (Wired)", " (Wireless)", " Wireless Receiver", " Receiver", " HyperSpeed Dongle"] {
        if n.len() > suffix.len() && n.ends_with(suffix) {
            n.truncate(n.len() - suffix.len());
        }
    }
    if n.is_empty() { "Razer 设备".to_string() } else { n }
}

fn kind_for(info: &hid::DeviceInfo) -> &'static str {
    if razer::keyboard_tid(info.pid).is_some() || info.usage == 0x0006 { return "keyboard"; }
    if info.usage == 0x0002 { return "mouse"; }
    let lower = info.product.to_ascii_lowercase();
    if lower.contains("keyboard") || lower.contains("blackwidow") || lower.contains("huntsman") || lower.contains("ornata") || lower.contains("deathstalker") {
        "keyboard"
    } else {
        "mouse"
    }
}

/// Returns (reading, display name, kind). Tries the candidate transaction ids
/// (keyboard table's single tid, otherwise mouse list) and retries busy/foreign replies.
pub fn query(info: &hid::DeviceInfo) -> Result<(Reading, String, &'static str), String> {
    let flen = report_length(info)
        .ok_or_else(|| "E_RAZER: collection has no supported 90/91-byte feature report".to_string())?;
    let device = hid::open(&info.path)?;
    let tids: Vec<u8> = match razer::keyboard_tid(info.pid) {
        Some(t) => vec![t],
        None => razer::MOUSE_TIDS.to_vec(),
    };
    let mut reading = battery_with(&tids, |tid, cmd| {
        let budget = if cmd == razer::BATTERY_CMD { BATTERY_POLL_MS } else { CHARGE_POLL_MS };
        transact(&device, flen, tid, cmd, 2, budget)
    })?;
    // DeathAdder V2 X HyperSpeed is an AA-battery mouse: the vendor driver
    // hard-codes its charging state to "not supported" (0). A 0 there is not
    // evidence of discharging, so keep the charging bit unknown.
    if info.pid == 0x009C {
        reading.charging = None;
    }
    Ok((reading, clean_name(&info.product), kind_for(info)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vov_core::protocols::razer::{BATTERY_CLASS, BATTERY_CMD, CHARGE_CMD};

    fn frame(tid: u8, cmd: u8, status: u8, args: &[u8]) -> Vec<u8> {
        let mut p = vec![0u8; 90];
        p[0] = status; p[1] = tid; p[5] = 2; p[6] = BATTERY_CLASS; p[7] = cmd;
        if !args.is_empty() { p[8..8 + args.len()].copy_from_slice(args); }
        p[88] = p[2..88].iter().fold(0, |a, b| a ^ b);
        p
    }

    #[test]
    fn unsupported_and_offline_ids_do_not_stop_the_remaining_transaction_ids() {
        let mut seen = Vec::new();
        let reading = battery_with(&razer::MOUSE_TIDS, |tid, cmd| {
            seen.push((tid, cmd));
            match (tid, cmd) {
                (0x1F, BATTERY_CMD) => Reply::Unsupported,
                (0x3F, BATTERY_CMD) => Reply::Offline,
                (0xFF, BATTERY_CMD) => Reply::Ok(vec![0, 255]),
                (0xFF, CHARGE_CMD) => Reply::Ok(vec![0, 1]),
                _ => Reply::Ignore,
            }
        }).unwrap();
        assert_eq!(reading.battery, 100);
        assert_eq!(reading.charging, Some(true));
        assert_eq!(seen, vec![(0x1F, BATTERY_CMD), (0x3F, BATTERY_CMD), (0xFF, BATTERY_CMD), (0xFF, CHARGE_CMD)]);
    }

    #[test]
    fn persistent_foreign_replies_on_one_id_fall_through_to_the_next_id() {
        let mut seen = Vec::new();
        let reading = battery_with(&[0x3F, 0x1F], |tid, cmd| {
            seen.push((tid, cmd));
            match (tid, cmd) {
                (0x3F, BATTERY_CMD) => Reply::Ignore,
                (0x1F, BATTERY_CMD) => Reply::Ok(vec![0, 171]),
                (0x1F, CHARGE_CMD) => Reply::Ok(vec![0, 0]),
                _ => Reply::Ignore,
            }
        }).unwrap();
        assert_eq!(reading.battery, 67);
        assert_eq!(reading.charging, Some(false));
        assert_eq!(seen, vec![(0x3F, BATTERY_CMD), (0x1F, BATTERY_CMD), (0x1F, CHARGE_CMD)]);
    }

    #[test]
    fn the_last_error_prefers_an_explicit_offline_answer() {
        let error = battery_with(&[0x1F, 0x3F], |tid, _| match tid {
            0x1F => Reply::Offline,
            _ => Reply::Unsupported,
        }).unwrap_err();
        assert!(error.contains("offline"), "{error}");
        let busy = battery_with(&[0x1F], |_, _| Reply::Busy).unwrap_err();
        assert!(busy.contains("busy"), "{busy}");
        let foreign = battery_with(&[0x1F], |_, _| Reply::Ignore).unwrap_err();
        assert!(foreign.contains("not a Razer battery answer"), "{foreign}");
    }

    #[test]
    fn charge_failure_leaves_the_battery_reading_and_charging_unknown() {
        let reading = battery_with(&[0x1F], |_, cmd| match cmd {
            BATTERY_CMD => Reply::Ok(vec![0, 128]),
            _ => Reply::Unsupported,
        }).unwrap();
        assert_eq!(reading.battery, 50);
        assert_eq!(reading.charging, None);
    }

    #[test]
    fn busy_and_foreign_frames_are_polled_through_to_the_matching_answer() {
        let mut responses = vec![
            frame(0x1F, BATTERY_CMD, 0x01, &[0, 0]),
            frame(0x1F, 0x03, 0x02, &[1, 2, 3, 4]),
            frame(0x1F, BATTERY_CMD, 0x02, &[0, 200]),
        ].into_iter();
        let mut sends = 0;
        let reply = exchange_with(
            0x1F, BATTERY_CMD, 2, 600,
            || { sends += 1; true },
            || responses.next(),
            |_| {},
        );
        assert!(matches!(reply, Reply::Ok(args) if args[1] == 200));
        assert_eq!(sends, 1, "busy / a few foreign packets must not resend the request");
    }

    #[test]
    fn four_foreign_replies_resend_the_request_and_then_accept_the_answer() {
        let mut responses = vec![
            frame(0x1F, 0x03, 0x02, &[]),
            frame(0x1F, 0x03, 0x02, &[]),
            frame(0x1F, 0x03, 0x02, &[]),
            frame(0x1F, 0x03, 0x02, &[]),
            frame(0x1F, BATTERY_CMD, 0x02, &[0, 100]),
        ].into_iter();
        let mut sends = 0;
        let reply = exchange_with(
            0x1F, BATTERY_CMD, 2, 600,
            || { sends += 1; true },
            || responses.next(),
            |_| {},
        );
        assert!(matches!(reply, Reply::Ok(args) if args[1] == 100));
        assert_eq!(sends, 2);
    }

    #[test]
    fn unsupported_and_offline_frames_end_the_poll_immediately() {
        let mut gets = 0;
        let rejected = exchange_with(0x1F, BATTERY_CMD, 2, 600,
            || true, || { gets += 1; Some(frame(0x1F, BATTERY_CMD, 0x05, &[])) }, |_| {});
        assert_eq!(rejected, Reply::Unsupported);
        assert_eq!(gets, 1);
        let offline = exchange_with(0x1F, BATTERY_CMD, 2, 600,
            || true, || Some(frame(0x1F, BATTERY_CMD, 0x04, &[])), |_| {});
        assert_eq!(offline, Reply::Offline);
    }

    #[test]
    fn report_length_accepts_advertised_and_reviewed_battery_only_collections() {
        let base = hid::DeviceInfo { vid: 0x1532, pid: 0x00B7, usage_page: 0x0001, usage: 0x0002,
            feature_len: 91, path: "\\\\?\\hid#vid_1532&pid_00b7&mi_01&col02#x".to_string(), ..Default::default() };
        assert_eq!(report_length(&base), Some(91));
        let mut battery_only = base.clone();
        battery_only.pid = 0x00B9;
        battery_only.feature_len = 0;
        battery_only.path = "\\\\?\\hid#vid_1532&pid_00b9&mi_00&col01#x".to_string();
        assert_eq!(report_length(&battery_only), Some(91));
        let mut not_primary = battery_only.clone();
        not_primary.path = "\\\\?\\hid#vid_1532&pid_00b9&mi_01&col01#x".to_string();
        assert_eq!(report_length(&not_primary), None);
        let mut wrong_usage = battery_only.clone();
        wrong_usage.usage = 0x0006;
        assert_eq!(report_length(&wrong_usage), None);
        let mut unreviewed = battery_only.clone();
        unreviewed.pid = 0x00A5;
        assert_eq!(report_length(&unreviewed), None);
        let mut wrong_vendor = battery_only.clone();
        wrong_vendor.vid = 0x046D;
        assert_eq!(report_length(&wrong_vendor), None);
    }
}
