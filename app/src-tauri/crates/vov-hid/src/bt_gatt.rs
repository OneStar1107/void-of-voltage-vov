//! WinRT I/O adapter for the ASUS BLE vendor service FFF0/FFF2.
//!
//! This module only reports facts about one poll: a fresh `Sample::Verdict`
//! (with the time the frame was actually obtained), `Sample::Alive` for a
//! known vendor frame carrying no verdict, `Sample::Miss` when the device was
//! really asked and did not answer, or `Sample::Deferred` when the adapter's
//! cache/cooldown or an in-flight read means no I/O happened this round.
//! It never decides asleep/online; presence lives in `vov-core::sampling`.
//!
//! Byte parsing lives in `vov_core::protocols::asus_ble`. The FFF2
//! characteristic must be opened with `OpenAsync` first (WinRT returns
//! AccessDenied otherwise), and reads use `Uncached`.

use std::collections::HashMap;
use std::future::IntoFuture;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use vov_core::protocols::asus_ble::{decode_frame, BleFrame};
use vov_core::sampling::{Sample, SampleStatus};
use vov_core::Transport;

use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Bluetooth::GenericAttributeProfile::{GattSession, GattSharingMode};

const ASUS_SERVICE: &str = "0000fff0-0000-1000-8000-00805f9b34fb";
const ASUS_CHARGE: &str = "0000fff2-0000-1000-8000-00805f9b34fb";
const BATTERY_SERVICE: &str = "0000180f-0000-1000-8000-00805f9b34fb";
const BATTERY_LEVEL: &str = "00002a19-0000-1000-8000-00805f9b34fb";
const PROVIDER: &str = "ASUS BLE · GATT FFF0/FFF2";
const TRUST: &str = "documented";

/// WinRT `IAsyncOperation` only implements `IntoFuture`; block on it.
fn wait<T>(op: windows_future::IAsyncOperation<T>) -> windows::core::Result<T>
where
    T: windows::core::RuntimeType + 'static,
    windows_future::IAsyncOperation<T>: IntoFuture<Output = windows::core::Result<T>>,
    <windows_future::IAsyncOperation<T> as IntoFuture>::IntoFuture:
        std::future::Future<Output = windows::core::Result<T>>,
{
    pollster::block_on(op.into_future())
}

#[derive(Default)]
struct Entry {
    /// Next time real I/O is allowed (wall-clock ms).
    next_try_ms: Option<u64>,
    /// A read is in progress: other callers get Deferred instead of racing it.
    in_flight: bool,
    /// Consecutive failures for a device that has never produced a verdict.
    misses: u8,
    /// Only a real verdict proves this is a V... device that speaks the vendor layout.
    recognized: bool,
}

const VERDICT_TTL: u64 = 400;
const NOT_YET_RETRY: u64 = 120;
const FAILED_RETRY: u64 = 500;
const GIVE_UP_AFTER: u8 = 3;
const GIVE_UP_FOR: u64 = 600_000;
const RECOGNIZED_FAILED_RETRY: u64 = 400;

static ENTRIES: Mutex<Option<HashMap<u64, Entry>>> = Mutex::new(None);

fn wall_ms() -> u64 {
    vov_core::rules::now_millis().max(0) as u64
}

fn allowed(entry: &Entry, now_ms: u64, force: bool) -> bool {
    if entry.in_flight {
        return false;
    }
    if force {
        return true;
    }
    entry.next_try_ms.map(|next| now_ms >= next).unwrap_or(true)
}

/// Fold one real read outcome into the per-address cooldown and return the
/// contract sample. Pure apart from `entry`; fully unit-testable.
fn record(
    entry: &mut Entry,
    polled_at_ms: u64,
    finished_at_ms: u64,
    frame: BleFrame,
) -> Sample {
    match frame {
        BleFrame::Verdict { battery, charging } => {
            entry.recognized = true;
            entry.misses = 0;
            entry.next_try_ms = Some(finished_at_ms + VERDICT_TTL);
            Sample::verdict(
                battery,
                Some(charging),
                finished_at_ms,
                polled_at_ms,
                Transport::Bt,
                TRUST,
                PROVIDER,
            )
        }
        BleFrame::Alive => {
            entry.misses = 0;
            entry.next_try_ms = Some(finished_at_ms + NOT_YET_RETRY);
            Sample::alive(finished_at_ms, polled_at_ms, Transport::Bt, TRUST, PROVIDER)
        }
        BleFrame::Unknown => {
            if entry.recognized {
                entry.next_try_ms = Some(finished_at_ms + RECOGNIZED_FAILED_RETRY);
            } else {
                entry.misses = entry.misses.saturating_add(1);
                if entry.misses >= GIVE_UP_AFTER {
                    entry.misses = 0;
                    entry.next_try_ms = Some(finished_at_ms + GIVE_UP_FOR);
                } else {
                    entry.next_try_ms = Some(finished_at_ms + FAILED_RETRY);
                }
            }
            Sample::miss_unreachable(polled_at_ms, Transport::Bt, TRUST, PROVIDER)
        }
    }
}

fn deferred_sample(polled_at_ms: u64) -> Sample {
    Sample::deferred(polled_at_ms, Transport::Bt, TRUST, PROVIDER)
}

/// Poll one address. A cache/cooldown hit or an in-flight read returns Deferred
/// with no old verdict values attached.
pub fn sample(address: u64) -> Sample {
    sample_inner(address, false)
}

/// Force one real I/O read for discovery/manual refresh, bypassing only the TTL
/// cooldown (never an in-flight read). The returned sample is fresh only if the
/// hardware really answered this call.
pub fn sample_force(address: u64) -> Sample {
    sample_inner(address, true)
}

fn sample_inner(address: u64, force: bool) -> Sample {
    let polled = wall_ms();
    let Ok(mut guard) = ENTRIES.lock() else {
        return deferred_sample(polled);
    };
    let map = guard.get_or_insert_with(HashMap::new);
    let entry = map.entry(address).or_default();
    if !allowed(entry, polled, force) {
        return deferred_sample(polled);
    }
    entry.in_flight = true;
    drop(guard);

    let read_started = Instant::now();
    let frame = read_charge(address);
    let read_ms = read_started.elapsed().as_millis();
    let finished = wall_ms();
    if std::env::var_os("VOV_BT_TRACE").is_some() {
        diag(&format!(
            "t={finished} addr=0x{address:012X} frame={frame:?} read_ms={read_ms}"
        ));
    }
    let Ok(mut guard) = ENTRIES.lock() else {
        return Sample::miss(polled, Transport::Bt, TRUST, PROVIDER);
    };
    let entry = guard
        .get_or_insert_with(HashMap::new)
        .entry(address)
        .or_default();
    entry.in_flight = false;
    record(entry, polled, finished, frame)
}

/// Compatibility shim for old callers: a fresh Verdict becomes fresh+alive,
/// Alive stays alive-only, Deferred/Miss carry no values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BtStatus {
    pub charge: Option<bool>,
    pub battery: Option<i32>,
    pub fresh: bool,
    pub alive: bool,
}

pub fn status(address: u64) -> BtStatus {
    let sample = sample(address);
    match sample.status {
        SampleStatus::Verdict => BtStatus {
            charge: sample.charge,
            battery: sample.battery.map(i32::from),
            fresh: true,
            alive: true,
        },
        SampleStatus::Alive => BtStatus {
            charge: None,
            battery: None,
            fresh: false,
            alive: true,
        },
        SampleStatus::Miss | SampleStatus::Deferred => BtStatus::default(),
    }
}

fn read_charge(address: u64) -> BleFrame {
    // WinRT must be initialized. MTA calls may repeat; RPC_E_CHANGED_MODE means
    // another mode is already active, which is harmless here.
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let device = match BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(device) => device,
        None => {
            diag(&format!("connect 0x{address:012X} FAILED"));
            return BleFrame::Unknown;
        }
    };

    // Check the link first: an old disconnected device otherwise blocks for 8-15 s.
    let connected = device
        .ConnectionStatus()
        .map(|status| status == BluetoothConnectionStatus::Connected)
        .unwrap_or(false);
    if !connected {
        diag(&format!("skip 0x{address:012X} not connected"));
        return BleFrame::Unknown;
    }

    let device_id = match device.BluetoothDeviceId() {
        Ok(id) => id,
        Err(_) => return BleFrame::Unknown,
    };
    let session = match GattSession::FromDeviceIdAsync(&device_id)
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(session) => session,
        None => return BleFrame::Unknown,
    };
    let _ = session.SetMaintainConnection(true);

    let result = read_from_services(&device);

    let _ = session.SetMaintainConnection(false);
    result
}

/// Open FFF0/FFF2, read one frame. A frame without a verdict is followed after
/// 120 ms (frames rotate); up to 10 frames or 1500 ms.
fn read_from_services(device: &BluetoothLEDevice) -> BleFrame {
    let services = match device
        .GetGattServicesAsync()
        .ok()
        .and_then(|op| wait(op).ok())
    {
        Some(services) => services,
        None => return BleFrame::Unknown,
    };
    let list = match services.Services() {
        Ok(list) => list,
        Err(_) => return BleFrame::Unknown,
    };
    for index in 0..list.Size().unwrap_or(0) {
        let Ok(service) = list.GetAt(index) else { continue };
        if uuid_of(service.Uuid()) != ASUS_SERVICE {
            continue;
        }
        // Opening the service first is required; AccessDenied otherwise.
        let _ = service
            .OpenAsync(GattSharingMode::SharedReadAndWrite)
            .and_then(|op| wait(op));
        let chars = match service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .ok()
            .and_then(|op| wait(op).ok())
            .and_then(|result| result.Characteristics().ok())
        {
            Some(chars) => chars,
            None => return BleFrame::Unknown,
        };
        for cindex in 0..chars.Size().unwrap_or(0) {
            let Ok(characteristic) = chars.GetAt(cindex) else { continue };
            if uuid_of(characteristic.Uuid()) != ASUS_CHARGE {
                continue;
            }
            let deadline = Instant::now() + Duration::from_millis(1500);
            let mut saw_vendor_frame = false;
            for _ in 0..10 {
                let Some(read) = characteristic
                    .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
                    .ok()
                    .and_then(|op| wait(op).ok())
                else {
                    return BleFrame::Unknown;
                };
                let Some(bytes) = read_value_bytes(&read) else {
                    return BleFrame::Unknown;
                };
                match decode_frame(&bytes) {
                    frame @ BleFrame::Verdict { .. } => return frame,
                    BleFrame::Alive => saw_vendor_frame = true,
                    BleFrame::Unknown => {
                        return if saw_vendor_frame { BleFrame::Alive } else { BleFrame::Unknown };
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                // The mouse FFF2 value rotates slower than consecutive reads: pace
                // non-verdict frames so the next read can see a 12 07 conclusion.
                std::thread::sleep(Duration::from_millis(120));
            }
            return if saw_vendor_frame { BleFrame::Alive } else { BleFrame::Unknown };
        }
        return BleFrame::Unknown;
    }
    BleFrame::Unknown
}

fn read_value_bytes(
    read: &windows::Devices::Bluetooth::GenericAttributeProfile::GattReadResult,
) -> Option<Vec<u8>> {
    let buffer = read.Value().ok()?;
    let length = buffer.Length().ok()? as usize;
    let mut bytes = vec![0u8; length];
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer).ok()?;
    reader.ReadBytes(&mut bytes).ok()?;
    Some(bytes)
}

const USER_DESCRIPTION: &str = "00002901-0000-1000-8000-00805f9b34fb";

fn read_user_description(
    characteristic: &windows::Devices::Bluetooth::GenericAttributeProfile::GattCharacteristic,
) -> Option<String> {
    let descriptors = characteristic
        .GetDescriptorsWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .ok()
        .and_then(|op| wait(op).ok())?
        .Descriptors()
        .ok()?;
    for index in 0..descriptors.Size().unwrap_or(0) {
        let Ok(descriptor) = descriptors.GetAt(index) else {
            continue;
        };
        if uuid_of(descriptor.Uuid()) != USER_DESCRIPTION {
            continue;
        }
        let Some(read) = descriptor
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .ok()
            .and_then(|op| wait(op).ok())
        else {
            continue;
        };
        let Some(bytes) = read_value_bytes(&read) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes)
            .trim_matches(char::from(0))
            .trim()
            .to_string();
        if !text.is_empty() {
            return Some(text.chars().take(40).collect());
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// One stable Battery Level characteristic on a connected BLE device.
pub struct BatteryPart {
    pub handle: u16,
    pub label: Option<String>,
    pub level: u8,
}

/// Read every standard Battery Level characteristic in the Battery Service.
/// A split keyboard may expose one characteristic per half and label them
/// through the 0x2901 descriptor; a normal device returns one pair.
pub fn standard_battery_parts(address: u64) -> Vec<BatteryPart> {
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let Some(device) = BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .ok()
        .and_then(|op| wait(op).ok())
    else {
        return Vec::new();
    };
    if device.ConnectionStatus().ok() != Some(BluetoothConnectionStatus::Connected) {
        return Vec::new();
    }
    let Some(services) = device
        .GetGattServicesAsync()
        .ok()
        .and_then(|op| wait(op).ok())
    else {
        return Vec::new();
    };
    let Ok(list) = services.Services() else {
        return Vec::new();
    };
    let mut parts: std::collections::BTreeMap<u16, BatteryPart> = std::collections::BTreeMap::new();
    for index in 0..list.Size().unwrap_or(0) {
        let Ok(service) = list.GetAt(index) else {
            continue;
        };
        if uuid_of(service.Uuid()) != BATTERY_SERVICE {
            continue;
        }
        let _ = service
            .OpenAsync(GattSharingMode::SharedReadAndWrite)
            .and_then(|op| wait(op));
        let Some(chars) = service
            .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .ok()
            .and_then(|op| wait(op).ok())
            .and_then(|result| result.Characteristics().ok())
        else {
            continue;
        };
        for cindex in 0..chars.Size().unwrap_or(0) {
            let Ok(characteristic) = chars.GetAt(cindex) else {
                continue;
            };
            if uuid_of(characteristic.Uuid()) != BATTERY_LEVEL {
                continue;
            }
            let Some(read) = characteristic
                .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
                .ok()
                .and_then(|op| wait(op).ok())
            else {
                continue;
            };
            let Some(bytes) = read_value_bytes(&read) else {
                continue;
            };
            let handle = characteristic.AttributeHandle().unwrap_or(0);
            if let Some(level) = bytes.first().copied() {
                if (1..=100).contains(&level) && handle != 0 {
                    parts.entry(handle).or_insert_with(|| BatteryPart {
                        handle,
                        label: read_user_description(&characteristic),
                        level,
                    });
                }
            }
        }
    }
    parts.into_values().collect()
}

/// Standard Bluetooth SIG Battery Service first Battery Level value.
pub fn standard_battery(address: u64) -> Option<u8> {
    standard_battery_parts(address)
        .into_iter()
        .next()
        .map(|part| part.level)
}

/// Diagnostics: `%LOCALAPPDATA%\VOV\bt-gatt.log`.
pub fn diag(line: &str) {
    use std::io::Write;
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let path = std::path::PathBuf::from(local).join("VOV").join("bt-gatt.log");
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{line}");
    }
}

fn uuid_of(uuid: windows::core::Result<windows::core::GUID>) -> String {
    match uuid {
        Ok(value) => format!("{value:?}").to_ascii_lowercase(),
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vov_core::sampling::SampleStatus;

    fn verdict(battery: Option<u8>, charging: bool) -> BleFrame {
        BleFrame::Verdict { battery, charging }
    }

    #[test]
    fn a_verdict_is_fresh_with_the_wall_clock_acquisition_time_and_a_ttl() {
        let mut entry = Entry::default();
        let sample = record(&mut entry, 1_000, 1_250, verdict(Some(86), true));
        assert_eq!(sample.status, SampleStatus::Verdict);
        assert_eq!(sample.battery, Some(86));
        assert_eq!(sample.charge, Some(true));
        assert!(sample.fresh);
        assert_eq!(sample.transport, Transport::Bt);
        assert_eq!(sample.sampled_at_ms, Some(1_250), "reads return time, not poll start");
        assert_eq!(sample.polled_at_ms, 1_000);
        assert!(sample.validate().is_ok());
        assert!(entry.recognized);
        assert!(!allowed(&entry, 1_649, false), "within the verdict TTL");
        assert!(allowed(&entry, 1_650, false), "TTL expired");
        assert!(allowed(&entry, 1_251, true), "force bypasses only the TTL");
        // A deferred round must not carry the old verdict's values.
        let deferred = deferred_sample(1_300);
        assert_eq!(deferred.status, SampleStatus::Deferred);
        assert_eq!(deferred.battery, None);
        assert_eq!(deferred.charge, None);
        assert!(deferred.validate().is_ok());
    }

    #[test]
    fn a_known_heartbeat_is_alive_fresh_and_carries_no_values() {
        let mut entry = Entry::default();
        let sample = record(&mut entry, 2_000, 2_040, BleFrame::Alive);
        assert_eq!(sample.status, SampleStatus::Alive);
        assert!(sample.fresh);
        assert_eq!(sample.sampled_at_ms, Some(2_040));
        assert_eq!(sample.battery, None);
        assert_eq!(sample.charge, None);
        assert!(sample.validate().is_ok());
        assert!(allowed(&entry, 2_160, false));
        assert!(!allowed(&entry, 2_159, false));
    }

    #[test]
    fn an_unknown_frame_on_an_unrecognized_device_is_a_miss_with_backoff_and_give_up() {
        let mut entry = Entry::default();
        let first = record(&mut entry, 5_000, 5_010, BleFrame::Unknown);
        assert_eq!(first.status, SampleStatus::Miss);
        assert_eq!(first.sampled_at_ms, None);
        assert_eq!(first.battery, None);
        assert_eq!(first.charge, None);
        assert!(first.validate().is_ok());
        assert_eq!(entry.next_try_ms, Some(5_010 + FAILED_RETRY));
        assert_eq!(entry.misses, 1);
        record(&mut entry, 5_600, 5_610, BleFrame::Unknown);
        record(&mut entry, 6_200, 6_210, BleFrame::Unknown);
        assert_eq!(entry.next_try_ms, Some(6_210 + GIVE_UP_FOR));
        assert_eq!(entry.misses, 0);
    }

    #[test]
    fn a_recognized_device_recovers_quickly_after_a_transient_failure() {
        let mut entry = Entry::default();
        record(&mut entry, 7_000, 7_000, verdict(Some(77), false));
        let miss = record(&mut entry, 7_500, 7_510, BleFrame::Unknown);
        assert_eq!(miss.status, SampleStatus::Miss);
        assert_eq!(entry.next_try_ms, Some(7_510 + RECOGNIZED_FAILED_RETRY));
        assert!(entry.recognized, "once a verdict was seen it stays recognized");
    }

    #[test]
    fn an_in_flight_read_is_deferred_for_another_caller() {
        let mut entry = Entry { in_flight: true, ..Entry::default() };
        assert!(!allowed(&entry, 9_000, true), "even force does not race an in-flight read");
        entry.in_flight = false;
        assert!(allowed(&entry, 9_000, false));
        assert!(allowed(&Entry::default(), 9_000, false), "a fresh entry with no cooldown is due");
    }
}
