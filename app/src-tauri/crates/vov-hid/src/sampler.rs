//! Protocol adapters and the route table used by the application orchestrator.
//!
//! Every adapter returns a unified `vov_core::sampling::Sample` and never
//! decides asleep/online/charging. Brand/VID/PID capability checks live here,
//! not in `probe.rs`, so adding a protocol is a change to an adapter.

use std::collections::HashMap;

use vov_core::sampling::Sample;
use vov_core::{Device, Transport};

use crate::scan::QuickReading;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdapterKind {
    AsusOmni,
    AsusBle,
    Xiberia,
    Hidpp,
    StandardBle,
    Generic,
    #[default]
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub adapter: AdapterKind,
    /// Protocol carries a live charge bit / is worth keeping warm.
    pub charge_capable: bool,
    /// The watcher may poll this route while asleep (wake attempts).
    pub wake_poll: bool,
    /// Re-poll immediately on device arrival/removal (T7 cable/dock).
    pub transition_watch: bool,
    /// Vendors' GATT FFF0/FFF2 route keyed by a Bluetooth address.
    pub bluetooth_gatt: bool,
    /// Per-device input activity may trigger a targeted re-read.
    pub activity_wake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollMode {
    Normal,
    Force,
}

#[derive(Clone, Debug)]
pub struct Route {
    pub id: String,
    pub adapter: AdapterKind,
    pub address: Option<u64>,
    pub transport: Transport,
    pub trust: String,
    pub provider: String,
    pub conn: String,
    pub vidpid: String,
    pub device_type: String,
    /// Display name used to find this device's Windows PnP node for cross-check.
    pub name_zh: String,
}

/// Capability description derived from a discovered/stored endpoint. This is
/// the only place that knows vendor ids; probe code only reads fields.
pub fn capabilities_for(device: &Device) -> Capabilities {
    let vidpid = device.vidpid.to_ascii_uppercase();
    let vid = vidpid.split(':').next().unwrap_or("").to_string();
    let kind = device.device_type.as_str();
    if device.conn == "bt" {
        // Apple proximity rows and extra Bluetooth battery characteristics are
        // served by their own probe_id paths, not by the PnP-node StandardBle
        // route (whose key lookup would miss and mark them unreachable).
        if device.id.starts_with("apple-ble-")
            || (device.id.starts_with("bt-") && device.id.contains("-part"))
        {
            return Capabilities {
                adapter: AdapterKind::Generic,
                wake_poll: true,
                activity_wake: false,
                ..Capabilities::default()
            };
        }
        if vid == "0B05" && (kind == "keyboard" || kind == "mouse") {
            return Capabilities {
                adapter: AdapterKind::AsusBle,
                charge_capable: true,
                wake_poll: true,
                transition_watch: false,
                bluetooth_gatt: true,
                activity_wake: true,
            };
        }
        return Capabilities {
            adapter: AdapterKind::StandardBle,
            ..Capabilities::default()
        };
    }
    if vid == "0B05" {
        return Capabilities {
            adapter: AdapterKind::AsusOmni,
            charge_capable: true,
            wake_poll: true,
            activity_wake: true,
            ..Capabilities::default()
        };
    }
    if vid == "36F9" || device.id.to_ascii_lowercase().contains("36f9") {
        let pid = vidpid
            .split(':')
            .nth(1)
            .and_then(|part| u16::from_str_radix(part, 16).ok());
        if pid.and_then(vov_core::protocols::crociris_x7::row_for).is_some() {
            // X7-series mice have a live charge/full flag and sleep like a mouse:
            // keep them warm while charging and re-poll on real input activity.
            return Capabilities {
                adapter: AdapterKind::Xiberia,
                charge_capable: true,
                wake_poll: true,
                transition_watch: true,
                activity_wake: true,
                bluetooth_gatt: false,
            };
        }
        return Capabilities {
            adapter: AdapterKind::Xiberia,
            wake_poll: true,
            transition_watch: true,
            ..Capabilities::default()
        };
    }
    if vid == "046D" && device.provider.to_ascii_lowercase().contains("hid++") {
        return Capabilities {
            adapter: AdapterKind::Hidpp,
            wake_poll: true,
            activity_wake: true,
            ..Capabilities::default()
        };
    }
    Capabilities {
        adapter: AdapterKind::Generic,
        wake_poll: true,
        activity_wake: true,
        ..Capabilities::default()
    }
}

impl Route {
    pub fn from_device(device: &Device, address: Option<u64>) -> Self {
        let caps = capabilities_for(device);
        Self {
            id: device.id.clone(),
            adapter: caps.adapter,
            address,
            transport: Transport::from_conn(&device.conn, true),
            trust: device.trust.clone(),
            provider: device.provider.clone(),
            conn: device.conn.clone(),
            vidpid: device.vidpid.clone(),
            device_type: device.device_type.clone(),
            name_zh: device.name.zh.clone(),
        }
    }
}

pub trait Adapter: Send + Sync {
    fn id(&self) -> &'static str;
    fn poll(&self, route: &Route, mode: PollMode) -> Sample;
}

fn now_ms() -> u64 {
    vov_core::rules::now_millis().max(0) as u64
}

fn relabel(mut sample: Sample, route: &Route) -> Sample {
    sample.transport = route.transport;
    sample.trust = route.trust.clone();
    sample.provider = route.provider.clone();
    sample
}

fn quick_sample(reading: Option<QuickReading>, route: &Route, polled: u64) -> Sample {
    match reading {
        Some(reading) if reading.connected => {
            if reading.battery.is_some() || reading.charge.is_some() {
                let battery = reading.battery.map(|level| level.clamp(0, 100) as u8);
                Sample::verdict(
                    battery,
                    reading.charge,
                    polled,
                    polled,
                    route.transport,
                    route.trust.clone(),
                    route.provider.clone(),
                )
            } else {
                Sample::alive(
                    polled,
                    polled,
                    route.transport,
                    route.trust.clone(),
                    route.provider.clone(),
                )
            }
        }
        // No endpoint matched the stored route: the state channel is missing.
        None => Sample::miss_unreachable(
            polled,
            route.transport,
            route.trust.clone(),
            route.provider.clone(),
        ),
        // The endpoint exists but the device did not answer this poll (e.g. the
        // receiver returned FF AA): a reachable channel with no answer -> sleep path.
        _ => Sample::miss(
            polled,
            route.transport,
            route.trust.clone(),
            route.provider.clone(),
        ),
    }
}

struct AsusBleAdapter;
impl Adapter for AsusBleAdapter {
    fn id(&self) -> &'static str {
        "asus-ble"
    }
    fn poll(&self, route: &Route, mode: PollMode) -> Sample {
        let polled = now_ms();
        let Some(address) = route.address else {
            // No address in the Bluetooth enumeration: the state channel is not reachable.
            return Sample::miss_unreachable(
                polled,
                route.transport,
                route.trust.clone(),
                route.provider.clone(),
            );
        };
        let sample = if mode == PollMode::Force {
            crate::bt_gatt::sample_force(address)
        } else {
            crate::bt_gatt::sample(address)
        };
        // Cross-check the vendor frame's level against the Windows PnP cached
        // property when both exist. A conflict withholds the conflicting level;
        // the device's own charge bit is never replaced by a secondary source.
        let mut sample = sample;
        if sample.status == vov_core::sampling::SampleStatus::Verdict {
            let secondary_level = crate::bt::read_all()
                .into_iter()
                .find(|node| {
                    let vidpid = node.vidpid.clone().unwrap_or_default();
                    crate::scan::bt_localized(&vidpid, &node.name)
                        .map(|(zh, _, _)| zh == route.name_zh)
                        .unwrap_or_else(|| node.name == route.name_zh)
                })
                .and_then(|node| node.level)
                .and_then(|level| {
                    vov_core::protocols::hid_battery::from_windows_property(level, true)
                        .ok()
                        .map(|reading| reading.battery)
                });
            if let Some(level) = secondary_level {
                let source = vov_core::sampling::SourceReading {
                    source: "windows-pnp".to_string(),
                    battery: Some(level),
                    charge: None,
                };
                sample = vov_core::sampling::reconcile_sample(sample, Some(&source));
            }
        }
        relabel(sample, route)
    }
}

struct AsusOmniAdapter;
impl Adapter for AsusOmniAdapter {
    fn id(&self) -> &'static str {
        "asus-omni"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        let polled = now_ms();
        quick_sample(crate::scan::probe_id(&route.id), route, polled)
    }
}

struct XiberiaAdapter;
impl Adapter for XiberiaAdapter {
    fn id(&self) -> &'static str {
        "xiberia"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        let polled = now_ms();
        quick_sample(crate::scan::probe_id(&route.id), route, polled)
    }
}

struct HidppAdapter;
impl Adapter for HidppAdapter {
    fn id(&self) -> &'static str {
        "hidpp"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        let polled = now_ms();
        quick_sample(crate::scan::probe_id(&route.id), route, polled)
    }
}

struct GenericAdapter;
impl Adapter for GenericAdapter {
    fn id(&self) -> &'static str {
        "generic-hid"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        let polled = now_ms();
        quick_sample(crate::scan::probe_id(&route.id), route, polled)
    }
}

struct StandardBleAdapter;
impl Adapter for StandardBleAdapter {
    fn id(&self) -> &'static str {
        "standard-ble"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        let polled = now_ms();
        let key = route.id.strip_prefix("bt-").unwrap_or(&route.id);
        let node = crate::bt::read_all().into_iter().find(|node| node.key == key);
        let sample = match node {
            Some(node) if node.connected.unwrap_or(false) => {
                let level = node.level.and_then(|level| {
                    vov_core::protocols::hid_battery::from_windows_property(level, true)
                        .ok()
                        .map(|reading| reading.battery)
                });
                match level {
                    // Windows PnP battery is an OS-cached percentage: no charge bit.
                    Some(level) => Sample::verdict(
                        Some(level),
                        None,
                        polled,
                        polled,
                        Transport::Bt,
                        route.trust.clone(),
                        route.provider.clone(),
                    ),
                    // Connected, but Windows has no battery property for it
                    // (e.g. a Bluetooth Xbox pad without a published level):
                    // the channel is alive, the row stays visible with "—"
                    // instead of being marked unreachable.
                    None => Sample::alive(
                        polled,
                        polled,
                        Transport::Bt,
                        route.trust.clone(),
                        route.provider.clone(),
                    ),
                }
            }
            _ => Sample::miss_unreachable(
                polled,
                Transport::Bt,
                route.trust.clone(),
                route.provider.clone(),
            ),
        };
        sample
    }
}

struct NoAdapter;
impl Adapter for NoAdapter {
    fn id(&self) -> &'static str {
        "none"
    }
    fn poll(&self, route: &Route, _mode: PollMode) -> Sample {
        Sample::deferred(
            now_ms(),
            route.transport,
            route.trust.clone(),
            route.provider.clone(),
        )
    }
}

static ASUS_OMNI: AsusOmniAdapter = AsusOmniAdapter;
static ASUS_BLE: AsusBleAdapter = AsusBleAdapter;
static XIBERIA: XiberiaAdapter = XiberiaAdapter;
static HIDPP: HidppAdapter = HidppAdapter;
static STANDARD_BLE: StandardBleAdapter = StandardBleAdapter;
static GENERIC: GenericAdapter = GenericAdapter;
static NONE: NoAdapter = NoAdapter;

pub fn adapter_for(kind: AdapterKind) -> &'static dyn Adapter {
    match kind {
        AdapterKind::AsusOmni => &ASUS_OMNI,
        AdapterKind::AsusBle => &ASUS_BLE,
        AdapterKind::Xiberia => &XIBERIA,
        AdapterKind::Hidpp => &HIDPP,
        AdapterKind::StandardBle => &STANDARD_BLE,
        AdapterKind::Generic => &GENERIC,
        AdapterKind::None => &NONE,
    }
}

pub fn poll_route(route: &Route, mode: PollMode) -> Sample {
    adapter_for(route.adapter).poll(route, mode)
}

/// In-memory route table: rebuilt from discovery, never persisted.
#[derive(Default)]
pub struct Sampler {
    routes: HashMap<String, Route>,
}

impl Sampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, route: Route) {
        self.routes.insert(route.id.clone(), route);
    }

    pub fn route(&self, id: &str) -> Option<&Route> {
        self.routes.get(id)
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.routes.retain(|id, _| keep(id));
    }

    pub fn poll(&self, id: &str, mode: PollMode) -> Option<Sample> {
        self.route(id).map(|route| poll_route(route, mode))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vov_core::model::{Device, LocalizedText, PowerState};

    fn device(id: &str, vidpid: &str, conn: &str, kind: &str, provider: &str) -> Device {
        Device {
            id: id.to_string(),
            name: LocalizedText { zh: id.to_string(), en: id.to_string() },
            brand: "rog".to_string(),
            device_type: kind.to_string(),
            conn: conn.to_string(),
            bt: if conn == "bt" { "Bluetooth".to_string() } else { "2.4G".to_string() },
            battery: None,
            charging: false,
            power: PowerState::Unknown,
            wired_only: false,
            asleep: false,
            connecting: false,
            pinned: false,
            pin_seq: 0,
            trust: "documented".to_string(),
            drain: 2.0,
            provider: provider.to_string(),
            vidpid: vidpid.to_string(),
            battery_at: 0,
            rise_at: 0,
            seen: 0,
            hidden: false,
            host: String::new(),
            chip_show: true,
            tray_show: true,
            widget_show: true,
            power_since: 0,
            charge_start: 0,
            charge_entry: 0,
            charge_rate: 0.0,
            charge_samples: 0,
            drain_samples: 0,
            power_off_at: 0,
            sleep_drain: 0.0,
            sleep_samples: 0,
            sleep_since: 0,
            sleep_last_ms: 0,
            sleep_last_drop: 0,
        }
    }

    fn route(kind: AdapterKind) -> Route {
        Route {
            id: "test".to_string(),
            adapter: kind,
            address: None,
            transport: Transport::Rf { receiver_present: true },
            trust: "documented".to_string(),
            provider: "test".to_string(),
            conn: "rf".to_string(),
            vidpid: "0B05:1ACE".to_string(),
            device_type: "keyboard".to_string(),
            name_zh: "test".to_string(),
        }
    }

    #[test]
    fn capabilities_cover_every_supported_adapter_without_provider_branching_in_probe() {
        let asus_ble = capabilities_for(&device("hid-0b05-1ace-ff00-6", "0B05:1ACE", "bt", "keyboard", "x"));
        assert_eq!(asus_ble.adapter, AdapterKind::AsusBle);
        assert!(asus_ble.bluetooth_gatt && asus_ble.charge_capable && asus_ble.activity_wake);

        let standard_ble = capabilities_for(&device("bt-X", "37D7:1001", "bt", "gamepad", "x"));
        assert_eq!(standard_ble.adapter, AdapterKind::StandardBle);
        assert!(!standard_ble.bluetooth_gatt && !standard_ble.charge_capable);

        let apple = capabilities_for(&device("apple-ble-2014-left", "004C:2014", "bt", "headset", "Apple Continuity"));
        assert_eq!(apple.adapter, AdapterKind::Generic, "Apple proximity rows use probe_id, not PnP node lookup");
        assert!(apple.wake_poll);
        let bt_part = capabilities_for(&device("bt-keyboard-part2", "1234:5678", "bt", "keyboard", "x"));
        assert_eq!(bt_part.adapter, AdapterKind::Generic, "extra GATT parts use their own probe_id path");
        assert!(bt_part.wake_poll);

        let omni = capabilities_for(&device("hid-0b05-1ace-ff00-1", "0B05:1ACE", "rf", "mouse", "x"));
        assert_eq!(omni.adapter, AdapterKind::AsusOmni);
        assert!(omni.charge_capable && omni.wake_poll);

        let t7 = capabilities_for(&device("hid-36f9-f009-ff90-1", "36F9:F009", "rf", "headset", "x"));
        assert_eq!(t7.adapter, AdapterKind::Xiberia);
        assert!(t7.transition_watch);

        let x7 = capabilities_for(&device(
            "hid-36f9-aa20-ff0a-1",
            "36F9:AA20",
            "rf",
            "mouse",
            "XIBERIA X7 · AA 12 battery query",
        ));
        assert_eq!(x7.adapter, AdapterKind::Xiberia);
        assert!(x7.charge_capable && x7.wake_poll && x7.activity_wake && x7.transition_watch);

        let hidpp = capabilities_for(&device("hid-046d-c094-ff00-1", "046D:C094", "rf", "mouse", "Logitech HID++ 2.0"));
        assert_eq!(hidpp.adapter, AdapterKind::Hidpp);
    }

    #[test]
    fn quick_reading_mapping_keeps_unknown_charge_none_and_never_fakes_zero() {
        let rf = route(AdapterKind::AsusOmni);
        let missing_charge = quick_sample(
            Some(QuickReading { battery: Some(77), charge: None, connected: true }),
            &rf,
            10_000,
        );
        assert!(missing_charge.validate().is_ok());
        assert_eq!(missing_charge.battery, Some(77));
        assert_eq!(missing_charge.charge, None, "a protocol without a charge bit is Unknown");
        assert_eq!(missing_charge.sampled_at_ms, Some(10_000));

        let on_power = quick_sample(
            Some(QuickReading { battery: None, charge: Some(true), connected: true }),
            &rf,
            11_000,
        );
        assert_eq!(on_power.battery, None);
        assert_eq!(on_power.charge, Some(true));

        let silent = quick_sample(
            Some(QuickReading { battery: None, charge: None, connected: false }),
            &rf,
            12_000,
        );
        assert_eq!(silent.status, vov_core::sampling::SampleStatus::Miss);
        assert_eq!(silent.battery, None);
        assert_eq!(silent.charge, None);

        let heartbeat = quick_sample(
            Some(QuickReading { battery: None, charge: None, connected: true }),
            &rf,
            13_000,
        );
        assert_eq!(heartbeat.status, vov_core::sampling::SampleStatus::Alive);
    }

    #[test]
    fn missing_route_yields_none_instead_of_guessing() {
        let sampler = Sampler::new();
        assert!(sampler.poll("absent", PollMode::Normal).is_none());
        assert!(sampler.poll("absent", PollMode::Force).is_none());
    }
}
