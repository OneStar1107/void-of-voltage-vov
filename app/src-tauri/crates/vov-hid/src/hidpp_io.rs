//! Logitech HID++ transport: interface pairing and one conversation loop.
//!
//! A Logitech receiver, a cabled mouse/keyboard or a Bluetooth HID++ device
//! exposes two HID collections per physical endpoint: a short one (usage
//! 0xFF00:0x0001, 7-byte reports) and a long one (0xFF00:0x0002, 20-byte
//! reports). Every reference reader pairs them by the interface instance
//! (dropping the collection number), sends HID++ 2.0 requests to the long
//! collection, sends HID++ 1.0 register reads to the short collection and reads
//! answers from both — a receiver reports errors as short-only 0x8F frames.
//!
//! HID++ 2.0-only families live on 0xFF43:
//!   * 046D:C54F (LIGHTSPEED passthrough receiver) and 046D:C0A9 (wired PRO X3
//!     SUPERSTRIKE): FF43:0301 (7 B) + FF43:0302 (20 B), slot 1 / 0xFF only;
//!   * Bluetooth HID++ (PID 0xB000..=0xBFFF): FF43:0202 (20 B), index 0x00 first;
//!   * known headsets (G533/G733/PRO X ...): FF43:0202 (20 B), index 0xFF.
//!
//! Only the read-only requests the core driver emits leave this module.

use std::thread::sleep;
use std::time::{Duration, Instant};

use vov_core::protocols::{hidpp, Reading, Step};

use crate::hid;

const LOGITECH_VID: u16 = 0x046D;

/// PRO X3 SUPERSTRIKE LIGHTSPEED receiver and its wired direct-mode product id.
pub const PASSTHROUGH_RECEIVER_PID: u16 = 0xC54F;
pub const PASSTHROUGH_WIRED_PID: u16 = 0xC0A9;

/// G Pro Wireless (GPW1) wired USB product id. libratbag's
/// `logitech-g-pro-wireless.device` file assigns this wired device
/// `DeviceIndex=1` (not 0xFF), so it is tried first for this PID.
pub const GPW1_WIRED_PID: u16 = 0xC088;

/// Receiver product ids documented by 公开协议资料's `base_usb.py`, 公开协议资料's
/// Logitech reader and 公开协议资料' `公开协议资料_hidpp_is_receiver_pid`. Their paired
/// devices live in slots 1..=6; the receiver's own index 0xFF is not a
/// battery device and must not be walked as one.
const RECEIVER_PIDS: [u16; 27] = [
    0xC518, 0xC51A, 0xC51B, 0xC521, 0xC525, 0xC526, 0xC52B, 0xC52E, 0xC52F, 0xC531,
    0xC532, 0xC534, 0xC535, 0xC537, 0xC539, 0xC53A, 0xC53D, 0xC53F, 0xC541, 0xC543,
    0xC545, 0xC547, 0xC548, 0xC54B, 0xC54D, 0xC54E, 0xC550,
];
const RECEIVER_INDICES: [u8; 6] = [1, 2, 3, 4, 5, 6];
const WIRED_INDEX_ONE_INDICES: [u8; 2] = [1, 0xFF];

/// Logitech headset product ids whose battery features live on FF43:0202.
/// From 公开协议资料's HEADSETS table and 公开协议资料 `is_headset_pid`; any other PID on
/// that collection (and G535 0x0AC4 on 000C:0001) never receives a request.
const HEADSET_PIDS: [u16; 13] = [
    0x0A66, 0x0A5C, 0x0A89, 0x0A5B, 0x0A87, 0x0AB5, 0x0AFE, 0x0B1F, 0x0AA7, 0x0AAA, 0x0ABA, 0x0AFB,
    0x0AFC,
];

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;
const HIDPP10_READ_REGISTER: u8 = 0x81;
const ERROR_MARKERS: [u8; 2] = [0xFF, 0x8F];

/// How a physical endpoint walks its device indices and legacy registers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Generic FF00 endpoint without a receiver classification (known headset
    /// dongles on FF43:0202 keep this mode): 0xFF first, then 1..=6.
    Standard,
    /// Known Unifying/Lightspeed/Bolt/Nano receiver: paired devices live in
    /// slots 1..=6, only there, as 公开协议资料 / 公开协议资料 / 公开协议资料 walk them.
    Receiver,
    /// Wired/cable Logitech HID++ endpoint: 0xFF first, then 1..=6 (the
    /// GPW1 wired exception tries 1 first).
    Direct,
    /// Bluetooth HID++ 2.0 on FF43:0202: index 0x00 first, then 0xFF, no 1.0.
    Bluetooth,
    /// PRO X3 SUPERSTRIKE LIGHTSPEED receiver: FF43:0301/0302, slot 1 only.
    PassthroughReceiver,
    /// PRO X3 SUPERSTRIKE wired: FF43:0301/0302, direct index 0xFF only.
    PassthroughWired,
}

/// One physical Logitech HID++ endpoint within a collection list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// Index of the long collection (FF00:0002 or FF43:0302 / FF43:0202), or
    /// of the single FF00:0001 collection for a short-only fallback.
    pub long: usize,
    /// Index of the paired short collection (FF00:0001 or FF43:0301), if any.
    pub short: Option<usize>,
    pub mode: Mode,
    /// True when the endpoint has only one FF00:0001 (7-byte) collection.
    /// HID++ 2.0 requests then stay short reports (0x10) on that collection,
    /// and HID++ 1.0 registers use the same collection.
    pub short_only: bool,
}

impl Endpoint {
    /// HID++ 1.0 register reads need the short (7-byte) channel: either the
    /// paired FF00:0001 collection, or the primary itself in short-only mode.
    pub fn has_legacy(&self) -> bool {
        self.short.is_some() || self.short_only
    }
}

#[derive(Default)]
struct Group {
    key: String,
    pid: u16,
    product: String,
    /// True when this physical interface also exposes a non-vendor HID
    /// collection (Generic Desktop mouse/keyboard, Consumer, ...). A lone
    /// vendor collection on such a composite interface is not the dedicated
    /// HID++ channel and must not become a short-only endpoint by itself.
    non_vendor: bool,
    ff_long: Vec<usize>,
    ff_short: Vec<usize>,
    passthrough_long: Vec<usize>,
    passthrough_short: Vec<usize>,
    long_0202: Vec<usize>,
}

/// The instance part of a HID collection key without its collection number:
/// `hid#vid_046d&pid_c52b&mi_02#7&abc123&0&0001` becomes
/// `hid#vid_046d&pid_c52b&mi_02#7&abc123`, which the long and the short
/// collection of the same interface share (same rule as scan::receiver_key).
fn group_key(key: &str) -> &str {
    key.split("&0&").next().unwrap_or(key)
}

/// Known receiver PID or a receiver-like product string. 公开协议资料 and 公开协议资料
/// both use the PID table plus these product keywords to pick the receiver
/// slot walk instead of treating the dongle as a directly attached device.
fn is_receiver(pid: u16, product: &str) -> bool {
    if RECEIVER_PIDS.contains(&pid) {
        return true;
    }
    let lower = product.to_ascii_lowercase();
    ["receiver", "lightspeed", "unifying", "bolt"]
        .iter()
        .any(|needle| lower.contains(needle))
}

/// Pair Logitech HID collections into endpoints.
///
/// The rules are the ones the reference readers prove in the field:
/// * FF00:0002 long + FF00:0001 short of one interface win over everything;
///   the length gate is on the output report only (the read buffer is 64
///   bytes regardless of InputReportByteLength; 公开协议资料, 公开协议资料 and
///   公开协议资料 all admit by output length and 公开协议资料 probes report ids).
/// * a group with no FF00:0002 but exactly one FF00:0001 becomes a short-only
///   endpoint: HID++ 2.0 requests that fit (all battery feature queries do)
///   travel as 7-byte 0x10 reports and the legacy registers share the same
///   collection. 公开协议资料 itself accepts HID++ devices with only a short
///   interface and sends short reports whenever the data fits;
/// * PRO X3 SUPERSTRIKE (C54F receiver / C0A9 wired) needs exactly one
///   FF43:0302 20-byte collection (and at most one proven FF43:0301 7-byte
///   collection), because its report ids 0x11/0x10 are shared with HID++ 1.0
///   shapes and only that proof makes the passthrough safe;
/// * Bluetooth PIDs 0xB000..=0xBFFF on FF43:0202 use index 0x00 first;
/// * only the known headset product ids on FF43:0202 are asked (other devices
///   on that usage page never received a request from a reference reader).
pub fn endpoints(collections: &[hid::DeviceInfo]) -> Vec<Endpoint> {
    let mut groups: Vec<Group> = Vec::new();
    for (index, info) in collections.iter().enumerate() {
        if info.vid != LOGITECH_VID || info.input_len == 0 || info.output_len == 0 {
            continue;
        }
        let key = group_key(&info.key);
        let position = match groups.iter().position(|group| group.key == key) {
            Some(position) => position,
            None => {
                groups.push(Group {
                    key: key.to_string(),
                    pid: info.pid,
                    product: info.product.clone(),
                    ..Group::default()
                });
                groups.len() - 1
            }
        };
        let group = &mut groups[position];
        match (info.usage_page, info.usage) {
            (0xFF00, 0x0002) if info.output_len >= 20 => {
                group.ff_long.push(index)
            }
            (0xFF00, 0x0001) if info.output_len >= 7 => {
                group.ff_short.push(index)
            }
            (0xFF43, 0x0302) if info.output_len == 20 && info.input_len == 20 => {
                group.passthrough_long.push(index)
            }
            (0xFF43, 0x0301) if info.output_len == 7 && info.input_len == 7 => {
                group.passthrough_short.push(index)
            }
            (0xFF43, 0x0202) if info.output_len == 20 && info.input_len == 20 => {
                group.long_0202.push(index)
            }
            (page, _) => {
                if page != 0xFF00 {
                    group.non_vendor = true;
                }
            }
        }
    }
    let mut result = Vec::new();
    for group in &groups {
        if group.ff_long.len() == 1 {
            let short = if group.ff_short.len() == 1 {
                Some(group.ff_short[0])
            } else {
                None
            };
            let mode = if is_receiver(group.pid, &group.product) {
                Mode::Receiver
            } else {
                Mode::Direct
            };
            result.push(Endpoint {
                long: group.ff_long[0],
                short,
                mode,
                short_only: false,
            });
            continue;
        }
        if group.ff_long.len() > 1 {
            continue;
        }
        if group.ff_short.len() == 1 && !group.non_vendor {
            // Short-only fallback: no FF00:0002 exists for this interface.
            let mode = if is_receiver(group.pid, &group.product) {
                Mode::Receiver
            } else {
                Mode::Direct
            };
            result.push(Endpoint {
                long: group.ff_short[0],
                short: None,
                mode,
                short_only: true,
            });
            continue;
        }
        if group.pid == PASSTHROUGH_RECEIVER_PID || group.pid == PASSTHROUGH_WIRED_PID {
            if group.passthrough_long.len() != 1 || group.passthrough_short.len() > 1 {
                continue;
            }
            result.push(Endpoint {
                long: group.passthrough_long[0],
                short: group.passthrough_short.first().copied(),
                mode: if group.pid == PASSTHROUGH_RECEIVER_PID {
                    Mode::PassthroughReceiver
                } else {
                    Mode::PassthroughWired
                },
                short_only: false,
            });
            continue;
        }
        if (0xB000..=0xBFFF).contains(&group.pid) && group.long_0202.len() == 1 {
            result.push(Endpoint {
                long: group.long_0202[0],
                short: None,
                mode: Mode::Bluetooth,
                short_only: false,
            });
            continue;
        }
        if HEADSET_PIDS.contains(&group.pid) && group.long_0202.len() == 1 {
            result.push(Endpoint {
                long: group.long_0202[0],
                short: None,
                mode: Mode::Standard,
                short_only: false,
            });
        }
    }
    result
}

/// Vendor-only Logitech interfaces that expose a HID++ usage (FF00:0001/0002)
/// but did not satisfy the endpoint admission rules (for example two long
/// collections claiming one interface, or a too-short report). Returned once
/// per physical interface as `(representative collection index, reason)` so
/// scan can keep a visible `hidpp-unread` row with the error instead of
/// silently dropping the hardware. Composite interfaces that also carry a
/// normal mouse/keyboard collection are ignored here; their vendor collection
/// is not a dedicated HID++ channel.
pub fn skipped(collections: &[hid::DeviceInfo], endpoints: &[Endpoint]) -> Vec<(usize, String)> {
    let mut accepted_keys: Vec<&str> = Vec::new();
    for endpoint in endpoints {
        if let Some(info) = collections.get(endpoint.long) {
            accepted_keys.push(group_key(&info.key));
        }
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut result = Vec::new();
    for (index, info) in collections.iter().enumerate() {
        if info.vid != LOGITECH_VID || info.usage_page != 0xFF00 {
            continue;
        }
        if info.usage != 0x0001 && info.usage != 0x0002 {
            continue;
        }
        let key = group_key(&info.key);
        if accepted_keys.contains(&key) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let mut members = Vec::new();
        let mut non_vendor = false;
        for (other_index, other) in collections.iter().enumerate() {
            if other.vid != LOGITECH_VID || group_key(&other.key) != key {
                continue;
            }
            members.push(other_index);
            if other.usage_page != 0xFF00 {
                non_vendor = true;
            }
        }
        if non_vendor {
            continue;
        }
        let representative = members
            .iter()
            .copied()
            .min_by_key(|&member| {
                let row = &collections[member];
                (
                    if row.usage == 0x0002 { 0 } else { 1 },
                    if row.usage == 0x0002 && row.output_len >= 20 { 0 } else { 1 },
                    member,
                )
            })
            .unwrap_or(index);
        let row = &collections[representative];
        result.push((
            representative,
            format!(
                "FF00:{:04X} in={} out={} was not admitted as a HID++ endpoint (ambiguous or too short)",
                row.usage, row.input_len, row.output_len
            ),
        ));
    }
    result
}

/// The HID++ driver for one endpoint. `has_legacy` is true when a short
/// FF00:0001 collection exists, either paired with a long one or as the
/// short-only primary; Bluetooth and the PRO X3 passthrough are HID++
/// 2.0-only and never probe legacy registers.
pub fn driver_for(info: &hid::DeviceInfo, mode: Mode, has_legacy: bool) -> hidpp::Driver {
    let mut driver = hidpp::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
    let local_curve = std::env::var_os("VOV_LOGITECH_CURVE_PATH")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA")
                .map(|base| std::path::PathBuf::from(base).join("LGHUB"))
                .filter(|path| path.exists())
        });
    if let Some(path) = local_curve {
        driver = driver.with_local_curve_path(path);
    }
    match mode {
        Mode::Standard => {
            let driver = if info.usage_page == 0xFF00 {
                driver.with_device_name()
            } else {
                driver
            };
            if has_legacy {
                driver
            } else {
                driver.without_legacy()
            }
        }
        Mode::Receiver => {
            let driver = driver
                .use_indices(&RECEIVER_INDICES)
                .with_device_name();
            if has_legacy {
                driver
            } else {
                driver.without_legacy()
            }
        }
        Mode::Direct => {
            // libratbag's logitech-g-pro-wireless.device gives wired GPW1
            // (C088) DeviceIndex=1; every other direct device is 0xFF first.
            let driver = if info.pid == GPW1_WIRED_PID {
                driver.use_indices(&WIRED_INDEX_ONE_INDICES)
            } else {
                driver
            }
            .with_device_name();
            if has_legacy {
                driver
            } else {
                driver.without_legacy()
            }
        }
        Mode::Bluetooth => driver
            .use_indices(&hidpp::BLUETOOTH_INDICES)
            .without_legacy()
            .with_device_name(),
        Mode::PassthroughReceiver => driver
            .use_indices(&hidpp::PASSTHROUGH_RECEIVER_INDICES)
            .without_legacy(),
        Mode::PassthroughWired => driver
            .use_indices(&hidpp::PASSTHROUGH_WIRED_INDICES)
            .without_legacy(),
    }
}

/// Connection label for a candidate: Bluetooth and the wired PRO X3 are not rf.
pub fn connection(mode: Mode) -> &'static str {
    match mode {
        Mode::Bluetooth => "bt",
        Mode::PassthroughWired | Mode::Direct => "usb",
        _ => "rf",
    }
}

/// Build the bytes written to one collection from a driver query template.
///
/// HID++ 2.0 requests are promoted from the 7-byte short shape (0x10) to the
/// 20-byte long shape (0x11) when the long collection is used; HID++ 1.0
/// register reads stay 0x10 on the short collection. The frame is padded to the
/// collection's OutputReportByteLength, which HID requires exactly.
fn wire_frame(report: &[u8], output_len: u16, long_channel: bool) -> Vec<u8> {
    let mut frame = report.to_vec();
    if long_channel
        && frame.first() == Some(&REPORT_SHORT)
        && frame.get(2).copied() != Some(HIDPP10_READ_REGISTER)
        && output_len >= 20
    {
        frame[0] = REPORT_LONG;
    }
    let wanted = output_len as usize;
    if wanted > frame.len() {
        frame.resize(wanted, 0x00);
    }
    frame
}

/// True when a report answers the request that was just written: same device
/// index and the same echoed feature/function (or 0x81/register) header, or an
/// error frame that echoes them. Anything else (a late reply for another
/// request, another application's error, a notification for another slot) is
/// noise and must not move the driver's state machine.
fn answers_request(report: &[u8], request: &[u8]) -> bool {
    if report.len() < 7
        || (report[0] != REPORT_SHORT && report[0] != REPORT_LONG)
        || report.len() < 4
        || report[1] != request[1]
    {
        return false;
    }
    if ERROR_MARKERS.contains(&report[2]) {
        report.len() >= 6 && report[3] == request[2] && report[4] == request[3]
    } else {
        report[2] == request[2] && report[3] == request[3]
    }
}

/// Read one matching report from the primary (long) collection or its paired
/// short collection, whichever answers first, within the given timeout.
fn read_answer(
    primary: &hid::Device,
    secondary: Option<&hid::Device>,
    primary_len: usize,
    secondary_len: usize,
    timeout_ms: u32,
    request: &[u8],
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    let mut last_error = "E_HID: the device did not answer".to_string();
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err(last_error);
        }
        let remaining = (deadline - now).as_millis().clamp(1, u32::MAX as u128) as u32;
        // With a second collection to watch, poll the primary in short slices
        // so a short-only error frame is not stuck behind a long timeout.
        let slice = match secondary {
            Some(_) => remaining.min(15),
            None => remaining,
        };
        match primary.read_report(primary_len, slice) {
            Ok(report) if answers_request(&report, request) => return Ok(report),
            Ok(_) => {}
            Err(error) => last_error = error,
        }
        let Some(other) = secondary else {
            continue;
        };
        let now = Instant::now();
        if now >= deadline {
            return Err(last_error);
        }
        let slice = ((deadline - now).as_millis() as u32).clamp(1, 15);
        match other.read_report(secondary_len, slice) {
            Ok(report) if answers_request(&report, request) => return Ok(report),
            Ok(_) => {}
            Err(error) => last_error = error,
        }
    }
}

/// Drive one HID++ conversation over a long collection and its optional short
/// partner, retrying the request when the transport reports silence.
pub fn converse(
    driver: &mut hidpp::Driver,
    long: &hid::DeviceInfo,
    short: Option<&hid::DeviceInfo>,
    timeout_ms: u32,
) -> Result<Reading, String> {
    let primary = hid::open(&long.path)?;
    let secondary = match short {
        Some(info) if info.path != long.path => hid::open(&info.path).ok(),
        _ => None,
    };
    let primary_len = long.input_len.max(64) as usize;
    let secondary_len = short.map(|info| info.input_len.max(64) as usize).unwrap_or(64);
    let mut step = driver.start();
    for _ in 0..200 {
        match step {
            Step::Send(report) => {
                let delay = driver.take_delay_ms();
                if delay > 0 {
                    sleep(Duration::from_millis(u64::from(delay)));
                }
                let register_read = report.get(2) == Some(&HIDPP10_READ_REGISTER);
                let (target, output_len, long_channel) = if register_read {
                    match (secondary.as_ref(), short) {
                        (Some(device), Some(info)) => (device, info.output_len, false),
                        _ => (&primary, long.output_len, false),
                    }
                } else {
                    (&primary, long.output_len, true)
                };
                let frame = wire_frame(&report, output_len, long_channel);
                target.write_report(&frame)?;
                sleep(Duration::from_millis(8));
                let read_timeout = driver.take_read_timeout_ms().unwrap_or(timeout_ms);
                let answer = match read_answer(
                    &primary,
                    secondary.as_ref(),
                    primary_len,
                    secondary_len,
                    read_timeout,
                    &report,
                ) {
                    Ok(answer) => answer,
                    Err(error) => {
                        let next = driver.on_timeout();
                        if let Step::Fail(reason) = &next {
                            return Err(format!("{error} ({})", reason.text()));
                        }
                        step = next;
                        continue;
                    }
                };
                step = driver.feed(&answer);
            }
            Step::Done(reading) => return Ok(reading),
            Step::Fail(error) => return Err(error.text()),
        }
    }
    Err("E_PROTO: the HID++ protocol never settled".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(
        path: &str,
        pid: u16,
        page: u16,
        usage: u16,
        input_len: u16,
        output_len: u16,
    ) -> hid::DeviceInfo {
        hid::DeviceInfo {
            path: path.to_string(),
            key: hid::device_key(path),
            vid: LOGITECH_VID,
            pid,
            product: String::new(),
            usage_page: page,
            usage,
            input_len,
            output_len,
            feature_len: 0,
            input_report_ids: Vec::new(),
            output_report_ids: Vec::new(),
        }
    }

    /// A receiver's two HID++ collections share one instance hash and differ
    /// only in the trailing collection number (&0&0000 / &0&0001).
    fn receiver_pair(pid: u16, instance: &str) -> Vec<hid::DeviceInfo> {
        vec![
            collection(
                &format!("\\\\?\\hid#vid_046d&pid_{pid:04x}&mi_02#{instance}&0&0000#{{guid}}"),
                pid,
                0xFF00,
                0x0001,
                7,
                7,
            ),
            collection(
                &format!("\\\\?\\hid#vid_046d&pid_{pid:04x}&mi_02#{instance}&0&0001#{{guid}}"),
                pid,
                0xFF00,
                0x0002,
                20,
                20,
            ),
        ]
    }

    #[test]
    fn pairs_the_short_and_long_collections_of_one_receiver() {
        let collections = receiver_pair(0xC52B, "7&aaa111");
        let found = endpoints(&collections);
        assert_eq!(
            found,
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::Receiver, short_only: false }]
        );
    }

    #[test]
    fn two_receivers_with_the_same_pid_stay_separate() {
        let mut collections = receiver_pair(0xC52B, "7&aaa111");
        collections.extend(receiver_pair(0xC52B, "7&bbb222"));
        let found = endpoints(&collections);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], Endpoint { long: 1, short: Some(0), mode: Mode::Receiver, short_only: false });
        assert_eq!(found[1], Endpoint { long: 3, short: Some(2), mode: Mode::Receiver, short_only: false });
    }

    #[test]
    fn short_only_receiver_collection_is_an_endpoint() {
        let collections = vec![collection(
            "\\\\?\\hid#vid_046d&pid_c52b&mi_02#7&aaa111&0&0000#{guid}",
            0xC52B,
            0xFF00,
            0x0001,
            7,
            7,
        )];
        let found = endpoints(&collections);
        assert_eq!(
            found,
            vec![Endpoint { long: 0, short: None, mode: Mode::Receiver, short_only: true }]
        );
        assert!(found[0].has_legacy());
    }

    fn passthrough(pid: u16, instance: &str, long_page: u16, long_usage: u16, short_page: u16, short_usage: u16) -> Vec<hid::DeviceInfo> {
        vec![
            collection(
                &format!("\\\\?\\hid#vid_046d&pid_{pid:04x}&mi_03#{instance}&0&0000#{{guid}}"),
                pid,
                short_page,
                short_usage,
                7,
                7,
            ),
            collection(
                &format!("\\\\?\\hid#vid_046d&pid_{pid:04x}&mi_03#{instance}&0&0001#{{guid}}"),
                pid,
                long_page,
                long_usage,
                20,
                20,
            ),
        ]
    }

    #[test]
    fn passthrough_receiver_pairs_ff43_0301_and_0302() {
        let collections = passthrough(0xC54F, "7&ccc333", 0xFF43, 0x0302, 0xFF43, 0x0301);
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::PassthroughReceiver, short_only: false }]
        );
    }

    #[test]
    fn passthrough_wired_uses_the_same_pairing_with_its_own_mode() {
        let collections = passthrough(0xC0A9, "7&ddd444", 0xFF43, 0x0302, 0xFF43, 0x0301);
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::PassthroughWired, short_only: false }]
        );
    }

    #[test]
    fn passthrough_requires_a_unique_20_byte_long_collection() {
        // No FF43:0302 at all: the USB device exists but nothing is proven.
        let collections = vec![
            collection(
                "\\\\?\\hid#vid_046d&pid_c54f&mi_03#7&ccc333&0&0000#{guid}",
                0xC54F,
                0xFF43,
                0x0301,
                7,
                7,
            ),
        ];
        assert!(endpoints(&collections).is_empty());

        // Wrong report length (7 instead of 20): not proven, nothing sent.
        let mut collections = passthrough(0xC54F, "7&ccc333", 0xFF43, 0x0302, 0xFF43, 0x0301);
        collections[1].output_len = 7;
        assert!(endpoints(&collections).is_empty());

        // Two 0302 collections claiming the same device: ambiguous.
        let mut collections = passthrough(0xC54F, "7&ccc333", 0xFF43, 0x0302, 0xFF43, 0x0301);
        let duplicate = collections[1].clone();
        collections.push(duplicate);
        assert!(endpoints(&collections).is_empty());
    }

    #[test]
    fn bluetooth_pid_reads_ff43_0202() {
        let collections = vec![collection(
            "\\\\?\\hid#vid_046d&pid_b015&mi_03#7&eee555&0&0000#{guid}",
            0xB015,
            0xFF43,
            0x0202,
            20,
            20,
        )];
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 0, short: None, mode: Mode::Bluetooth, short_only: false }]
        );
    }

    #[test]
    fn known_headset_pid_on_ff43_0202_is_an_endpoint() {
        let collections = vec![collection(
            "\\\\?\\hid#vid_046d&pid_0ab5&mi_03#7&fff666&0&0000#{guid}",
            0x0AB5,
            0xFF43,
            0x0202,
            20,
            20,
        )];
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 0, short: None, mode: Mode::Standard, short_only: false }]
        );
    }

    #[test]
    fn unknown_pid_on_ff43_0202_is_ignored() {
        let collections = vec![collection(
            "\\\\?\\hid#vid_046d&pid_0b99&mi_03#7&fff666&0&0000#{guid}",
            0x0B99,
            0xFF43,
            0x0202,
            20,
            20,
        )];
        assert!(endpoints(&collections).is_empty());
    }

    #[test]
    fn wire_frame_promotes_2_0_to_long_and_keeps_registers_short() {
        let query = [0x10u8, 0xFF, 0x00, 0x00, 0x10, 0x04, 0x00];
        let promoted = wire_frame(&query, 20, true);
        assert_eq!(promoted.len(), 20);
        assert_eq!(promoted[0], 0x11);
        assert_eq!(&promoted[1..7], &query[1..]);
        assert!(promoted[7..].iter().all(|byte| *byte == 0));

        let register = [0x10u8, 0xFF, 0x81, 0x0D, 0, 0, 0];
        let kept = wire_frame(&register, 7, false);
        assert_eq!(kept, register);

        let wide = wire_frame(&query, 64, true);
        assert_eq!(wide.len(), 64);
        assert_eq!(wide[0], 0x11);

        // A short-only endpoint has a 7-byte output report: requests stay
        // short (0x10) even though they are HID++ 2.0 feature queries.
        let short_only = wire_frame(&query, 7, true);
        assert_eq!(short_only, query);
    }

    #[test]
    fn answers_request_filters_noise() {
        let query = [0x10u8, 0x01, 0x00, 0x00, 0x10, 0x04, 0x00];
        let ok = [0x11u8, 0x01, 0x00, 0x00, 0x08, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(answers_request(&ok, &query));
        // A reply from another slot or for another request is not ours.
        let mut other_slot = ok;
        other_slot[1] = 0x02;
        assert!(!answers_request(&other_slot, &query));
        let mut other_function = ok;
        other_function[3] = 0x10;
        assert!(!answers_request(&other_function, &query));
        // Error frames count only when they echo feature and function.
        let error = [0x10u8, 0x01, 0x8F, 0x00, 0x00, 0x0B, 0];
        assert!(answers_request(&error, &query));
        let mut foreign_error = error;
        foreign_error[4] = 0x13;
        assert!(!answers_request(&foreign_error, &query));
    }

    #[test]
    fn driver_for_selects_indices_and_legacy_per_mode() {
        let bt = collection("bt", 0xB015, 0xFF43, 0x0202, 20, 20);
        let mut driver = driver_for(&bt, Mode::Bluetooth, false);
        assert_eq!(driver.start(), Step::Send(vec![0x10, 0x00, 0x00, 0x1C, 0, 0, 0x5A]));

        let long = collection("long", 0xC54F, 0xFF43, 0x0302, 20, 20);
        let mut driver = driver_for(&long, Mode::PassthroughReceiver, true);
        assert_eq!(driver.start(), Step::Send(vec![0x10, 0x01, 0x00, 0x1C, 0, 0, 0x5A]));

        let wired = collection("wired", 0xC0A9, 0xFF43, 0x0302, 20, 20);
        let mut driver = driver_for(&wired, Mode::PassthroughWired, true);
        assert_eq!(driver.start(), Step::Send(vec![0x10, 0xFF, 0x00, 0x1C, 0, 0, 0x5A]));

        assert_eq!(connection(Mode::Bluetooth), "bt");
        assert_eq!(connection(Mode::PassthroughWired), "usb");
        assert_eq!(connection(Mode::PassthroughReceiver), "rf");
        assert_eq!(connection(Mode::Standard), "rf");
        assert_eq!(connection(Mode::Receiver), "rf");
        assert_eq!(connection(Mode::Direct), "usb");
    }

    /// Real C539 Windows paths: two collections of the receiver's MI_02
    /// interface share the instance hash and differ only in the trailing
    /// &0&000N collection number, while their path also carries Col01/Col02.
    fn windows_col_path(pid: u16, col: u8, tail: u8) -> String {
        format!(
            "\\\\?\\hid#vid_046d&pid_{pid:04x}&mi_02&col{col:02}#8&3675f30&0&{tail:04}#{{4d1e55b2-f16f-11cf-88cb-001111000030}}"
        )
    }

    #[test]
    fn gpw1_receiver_pairs_windows_collections_and_walks_slots_only() {
        let collections = vec![
            collection(&windows_col_path(0xC539, 1, 0), 0xC539, 0xFF00, 0x0001, 7, 7),
            collection(&windows_col_path(0xC539, 2, 1), 0xC539, 0xFF00, 0x0002, 20, 20),
            collection(&windows_col_path(0xC539, 3, 2), 0xC539, 0xFF00, 0x0004, 20, 20),
        ];
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::Receiver, short_only: false }]
        );
        let long = &collections[1];
        let mut driver = driver_for(long, Mode::Receiver, true);
        let Step::Send(ping) = driver.start() else { panic!("expected a ping") };
        assert_eq!(ping[1], 1, "a receiver's paired device is slot 1, not 0xFF");
        assert_eq!(ping[3], 0x1C, "non-zero HID++ software id");
    }

    #[test]
    fn gpw1_wired_c088_uses_device_index_one_first() {
        let collections = vec![
            collection(&windows_col_path(0xC088, 1, 0), 0xC088, 0xFF00, 0x0001, 7, 7),
            collection(&windows_col_path(0xC088, 2, 1), 0xC088, 0xFF00, 0x0002, 20, 20),
        ];
        let found = endpoints(&collections);
        assert_eq!(
            found,
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::Direct, short_only: false }]
        );
        assert_eq!(connection(Mode::Direct), "usb");
        let long = &collections[1];
        let mut driver = driver_for(long, Mode::Direct, true);
        let Step::Send(ping) = driver.start() else { panic!("expected a ping") };
        assert_eq!(ping[1], 1, "libratbag documents DeviceIndex=1 for wired GPW1");
    }

    #[test]
    fn ff00_length_gate_uses_output_report_only() {
        let mut collections = receiver_pair(0xC539, "7&aaa111");
        // InputReportByteLength is not part of the admission rule: the
        // transport always reads into a 64-byte buffer. Only the writable
        // report length decides whether long/short HID++ is possible.
        collections[0].input_len = 1;
        collections[1].input_len = 1;
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 1, short: Some(0), mode: Mode::Receiver, short_only: false }]
        );
        collections[1].output_len = 19;
        assert_eq!(
            endpoints(&collections),
            vec![Endpoint { long: 0, short: None, mode: Mode::Receiver, short_only: true }]
        );
    }

    #[test]
    fn short_only_wired_endpoint_keeps_legacy_registers_available() {
        let collections = vec![collection(
            &windows_col_path(0xC088, 1, 0),
            0xC088,
            0xFF00,
            0x0001,
            7,
            7,
        )];
        let found = endpoints(&collections);
        assert_eq!(
            found,
            vec![Endpoint { long: 0, short: None, mode: Mode::Direct, short_only: true }]
        );
        assert!(found[0].has_legacy());
    }

    #[test]
    fn skipped_reports_ambiguous_vendor_collections_once_with_a_reason() {
        let mut collections = receiver_pair(0xC539, "7&aaa111");
        let duplicate = collections[1].clone();
        collections.push(duplicate);
        let found = endpoints(&collections);
        assert!(found.is_empty(), "two long collections are ambiguous");
        let skipped = skipped(&collections, &found);
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].1.contains("FF00:0002"), "{}", skipped[0].1);
        assert!(skipped[0].1.contains("ambiguous"), "{}", skipped[0].1);
    }

    #[test]
    fn a_companion_mouse_collection_blocks_the_short_only_fallback() {
        // A composite gaming-mouse interface carries its own vendor collection
        // next to the Generic Desktop mouse one. That vendor collection is not
        // a dedicated HID++ channel and must neither be probed nor reported as
        // a skipped HID++ interface.
        let mut collections = receiver_pair(0xC539, "7&aaa111");
        collections[1].output_len = 7; // no admissible long collection
        collections.push(collection(
            &windows_col_path(0xC539, 3, 2),
            0xC539,
            0x0001,
            0x0002,
            12,
            12,
        ));
        // Simulate a distinct interface that also holds the standard mouse
        // collection: only the vendor half is listed here, the non-vendor
        // collection has no HID++ usage and is ignored by endpoints().
        collections.push(collection(
            "\\\\?\\hid#vid_046d&pid_c539&mi_01&col04#8&25f104f9&0&0003#{guid}",
            0xC539,
            0xFF00,
            0x0001,
            7,
            7,
        ));
        collections.push(collection(
            "\\\\?\\hid#vid_046d&pid_c539&mi_01&col01#8&25f104f9&0&0000#{guid}",
            0xC539,
            0x0001,
            0x0002,
            12,
            12,
        ));
        let found = endpoints(&collections);
        // MI_02 still has a short collection: it is admitted (short-only).
        assert!(found.iter().any(|e| e.short_only && e.mode == Mode::Receiver));
        // The MI_01 vendor collection is not admitted.
        assert!(found.iter().all(|e| collections[e.long].path.contains("mi_02")));
        // And skipped() does not turn MI_01's composite interface into noise.
        assert!(skipped(&collections, &found).is_empty());
    }
}
