//! Passive WinRT watcher for Apple audio BLE advertisements.
//!
//! It never connects to a device and never writes anything. The watcher is
//! started only while scan() sees a paired Apple audio node, and its short
//! in-memory cache fades after twelve seconds.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use vov_core::protocols::apple_ble::{self, Advertisement};
use windows::Devices::Bluetooth::Advertisement::{
    BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
    BluetoothLEAdvertisementWatcherStatus,
};
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const WINDOW_MS: u64 = 12_000;
const MAX_SAMPLES: usize = 256;
const RSSI_SLACK: i16 = 12;

#[derive(Clone)]
struct Sample {
    adv: Advertisement,
    address: u64,
    rssi: i16,
    at_ms: u64,
}

struct Running {
    watcher: BluetoothLEAdvertisementWatcher,
    _token: i64,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    samples: Vec<Sample>,
    waited_initial_burst: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn handle_received(args: &BluetoothLEAdvertisementReceivedEventArgs) -> windows::core::Result<()> {
    let rssi = args.RawSignalStrengthInDBm()? as i16;
    let address = args.BluetoothAddress()?;
    let advertisement = args.Advertisement()?;
    let data_list = advertisement.ManufacturerData()?;
    let count = data_list.Size()?;
    for index in 0..count {
        let item = data_list.GetAt(index)?;
        if item.CompanyId()? != apple_ble::COMPANY_ID {
            continue;
        }
        let buffer = item.Data()?;
        let length = buffer.Length()? as usize;
        if length == 0 || length > 512 {
            continue;
        }
        let reader = DataReader::FromBuffer(&buffer)?;
        let mut bytes = vec![0u8; length];
        reader.ReadBytes(&mut bytes)?;
        let Some(adv) = apple_ble::parse_manufacturer_data(&bytes) else {
            continue;
        };
        let at_ms = now_ms();
        let Ok(mut guard) = STATE.lock() else {
            continue;
        };
        let state = guard.get_or_insert_with(State::default);
        state.samples.retain(|sample| at_ms.saturating_sub(sample.at_ms) <= WINDOW_MS);
        state.samples.push(Sample { adv, address, rssi, at_ms });
        if state.samples.len() > MAX_SAMPLES {
            let excess = state.samples.len() - MAX_SAMPLES;
            state.samples.drain(0..excess);
        }
    }
    Ok(())
}

fn start_watcher_locked() -> windows::core::Result<Running> {
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(|_sender, args| {
        if let Ok(args) = args.ok() {
            let _ = handle_received(args);
        }
        Ok(())
    });
    let token = watcher.Received(&handler)?;
    watcher.Start()?;
    Ok(Running { watcher, _token: token })
}

/// Enable the passive watcher while at least one Apple audio node is present.
pub fn set_active(active: bool) {
    let Ok(mut guard) = STATE.lock() else { return; };
    let state = guard.get_or_insert_with(State::default);
    if !active {
        if let Some(running) = state.running.take() {
            let _ = running.watcher.Stop();
        }
        state.samples.clear();
        state.waited_initial_burst = false;
        return;
    }
    let needs_restart = match state.running.as_ref() {
        Some(running) => match running.watcher.Status() {
            Ok(status) => status != BluetoothLEAdvertisementWatcherStatus::Started,
            Err(_) => true,
        },
        None => true,
    };
    if !needs_restart {
        return;
    }
    if let Some(running) = state.running.take() {
        let _ = running.watcher.Stop();
    }
    state.samples.clear();
    state.waited_initial_burst = false;
    match start_watcher_locked() {
        Ok(running) => state.running = Some(running),
        Err(error) => eprintln!("E_APPLE_BLE: watcher start failed: {error}"),
    }
}

fn recompute_summary(adv: &mut Advertisement) {
    let (level, _) = adv.summary();
    adv.battery = level;
}

fn field_consistent(
    a_level: Option<u8>,
    a_charging: Option<bool>,
    b_level: Option<u8>,
    b_charging: Option<bool>,
) -> bool {
    match (a_level, b_level) {
        (Some(a), Some(b)) => {
            a.abs_diff(b) <= 10
                && match (a_charging, b_charging) {
                    (Some(a), Some(b)) => a == b,
                    _ => true,
                }
        }
        _ => true,
    }
}

fn components_consistent(a: &Advertisement, b: &Advertisement) -> bool {
    field_consistent(a.left, a.left_charging, b.left, b.left_charging)
        && field_consistent(a.right, a.right_charging, b.right, b.right_charging)
        && field_consistent(a.case_battery, a.case_charging, b.case_battery, b.case_charging)
}

fn has_shared_component(a: &Advertisement, b: &Advertisement) -> bool {
    (a.left.is_some() && b.left.is_some())
        || (a.right.is_some() && b.right.is_some())
        || (a.case_battery.is_some() && b.case_battery.is_some())
}

fn fill_missing(base: &mut Advertisement, extra: &Advertisement) {
    if base.model != extra.model || base.single_battery != extra.single_battery {
        return;
    }
    if !base.single_battery {
        if base.left.is_none() && extra.left.is_some() {
            base.left = extra.left;
            base.left_charging = extra.left_charging;
        }
        if base.right.is_none() && extra.right.is_some() {
            base.right = extra.right;
            base.right_charging = extra.right_charging;
        }
        if base.case_battery.is_none() && extra.case_battery.is_some() {
            base.case_battery = extra.case_battery;
            base.case_charging = extra.case_charging;
        }
    }
    recompute_summary(base);
}

fn select_recent(samples: &[Sample], now: u64) -> Vec<(Advertisement, u64)> {
    let mut by_model: BTreeMap<u16, Vec<&Sample>> = BTreeMap::new();
    for sample in samples {
        if now.saturating_sub(sample.at_ms) <= WINDOW_MS {
            by_model.entry(sample.adv.model).or_default().push(sample);
        }
    }
    let mut out = Vec::new();
    for (_, entries) in by_model {
        let active: Vec<&Sample> = entries
            .iter()
            .copied()
            .filter(|sample| now.saturating_sub(sample.at_ms) < 10_000)
            .collect();
        let best = if active.is_empty() {
            entries
                .iter()
                .copied()
                .max_by_key(|sample| sample.at_ms)
        } else {
            active
                .iter()
                .copied()
                .max_by_key(|sample| (sample.rssi, sample.at_ms))
        };
        let Some(best) = best else {
            continue;
        };
        let mut ambiguous = false;
        if now.saturating_sub(best.at_ms) < 10_000 {
            for other in &entries {
                if std::ptr::eq(*other, best) || other.address == best.address {
                    continue;
                }
                if (i32::from(best.rssi) - i32::from(other.rssi)).abs() < i32::from(RSSI_SLACK)
                    && !components_consistent(&best.adv, &other.adv)
                {
                    ambiguous = true;
                    break;
                }
            }
        }
        if ambiguous {
            continue;
        }
        let mut merged = best.adv.clone();
        if !merged.single_battery {
            let mut close: Vec<&Sample> = entries
                .iter()
                .copied()
                .filter(|sample| {
                    (i32::from(sample.rssi) - i32::from(best.rssi)).abs() <= i32::from(RSSI_SLACK)
                        && sample.at_ms.abs_diff(best.at_ms) <= 10_000
                })
                .collect();
            close.sort_by_key(|sample| std::cmp::Reverse(sample.at_ms));
            for sample in close {
                if sample.address != best.address
                    && !has_shared_component(&best.adv, &sample.adv)
                {
                    continue;
                }
                if !components_consistent(&merged, &sample.adv) {
                    continue;
                }
                fill_missing(&mut merged, &sample.adv);
            }
        }
        if merged.battery.is_some() {
            out.push((merged, best.at_ms));
        }
    }
    out
}

/// Snapshot of the best fresh advertisement per Apple audio model, together
/// with each advertisement's receive time so callers never stamp old data as
/// freshly sampled. Stale samples are pruned here as well.
pub fn snapshot() -> Vec<(Advertisement, u64)> {
    let now = now_ms();
    let Ok(mut guard) = STATE.lock() else { return Vec::new(); };
    let Some(state) = guard.as_mut() else { return Vec::new(); };
    state.samples.retain(|sample| now.saturating_sub(sample.at_ms) <= WINDOW_MS);
    select_recent(&state.samples, now)
}

/// Sleep a short bounded interval for the first advertisement burst after the
/// watcher starts; never blocks when samples are already cached.
pub fn allow_initial_burst() {
    let should_wait = STATE
        .lock()
        .ok()
        .and_then(|mut guard| {
            let state = guard.as_mut()?;
            if state.samples.is_empty() && !state.waited_initial_burst {
                state.waited_initial_burst = true;
                Some(true)
            } else {
                Some(false)
            }
        })
        .unwrap_or(false);
    if should_wait {
        std::thread::sleep(Duration::from_millis(260));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(model: u16, left: Option<u8>, right: Option<u8>, case_battery: Option<u8>, rssi: i16, at_ms: u64) -> Sample {
        Sample {
            address: 0x112233445566,
            adv: Advertisement {
                model,
                single_battery: false,
                broadcast_from_left: true,
                left,
                right,
                case_battery,
                left_charging: left.map(|_| false),
                right_charging: right.map(|_| false),
                case_charging: case_battery.map(|_| false),
                battery: left.or(right).or(case_battery),
            },
            rssi,
            at_ms,
        }
    }

    #[test]
    fn strongest_recent_report_wins_and_old_samples_fade() {
        let now = 100_000;
        let samples = vec![
            sample(0x2014, Some(50), None, None, -70, now - 1000),
            sample(0x2014, Some(90), None, None, -55, now - 500),
            sample(0x2014, Some(10), None, None, -10, now - 20_000),
        ];
        let selected = select_recent(&samples, now);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].0.left, Some(90));
    }

    #[test]
    fn close_rssi_sibling_fills_missing_right_and_case() {
        let now = 100_000;
        let mut left = sample(0x2014, Some(70), None, None, -60, now);
        left.adv.left_charging = Some(false);
        let mut right = sample(0x2014, Some(70), None, None, -62, now);
        right.adv.right = Some(80);
        right.adv.right_charging = Some(false);
        right.adv.case_battery = Some(60);
        right.adv.case_charging = Some(false);
        let selected = select_recent(&[left, right], now);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].0.left, Some(70));
        assert_eq!(selected[0].0.right, Some(80));
        assert_eq!(selected[0].0.case_battery, Some(60));
        assert_eq!(selected[0].0.battery, Some(70));
    }
}
