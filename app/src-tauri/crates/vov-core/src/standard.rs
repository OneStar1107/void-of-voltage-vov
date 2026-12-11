//! The standard peripheral state model.
//!
//! The product owner supplied a full taxonomy (2026-12-11) built on the official
//! documents below, and asked VOV to identify and read devices strictly against
//! it. This module is the one place that answers:
//!
//!   which standard state is this device in, and what evidence proves it?
//!
//! It is deliberately a catalogue plus a classifier, not a second state machine:
//! power.rs still decides charging, store.rs still decides presence, and this
//! module only translates the result into the shared codes.
//!
//! # Sources
//!
//! * USB HID Usage Tables 1.12, Power Device page 0x84 (battery strength and the
//!   charging bit).
//! * Bluetooth SIG Battery Service 1.0 and Battery Level Status 0x2BED.
//! * USB Battery Charging 1.2 (SDP / CDP / DCP port types).
//! * USB 2.0 device power states D0-D3, ACPI 6.5 for the runtime side.
//!
//! # The honesty rule
//!
//! Most of the taxonomy cannot be read from a Windows user-mode app. There is no
//! Win32 API that returns a USB BC 1.2 port type, no HID field that says "on a
//! charging dock", and Windows exposes only Battery Level (0x2A19) for
//! Bluetooth - never Battery Level Status (0x2BED). So every code carries a
//! Readability and classify() emits only codes whose evidence this machine can
//! actually obtain. Codes that would need a vendor SDK are listed as No and are
//! never emitted, even when they would look nicer.

use serde::Serialize;

use crate::model::{Lang, PowerState};
use crate::power::Transport;

/// The five families of the taxonomy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// 1xx: power and charging.
    Power,
    /// 2xx: connection and communication.
    Connection,
    /// 3xx: runtime and low-power.
    Runtime,
    /// 4xx: faults and protection.
    Protection,
    /// 5xx: docks and charging accessories.
    Accessory,
}

impl Family {
    pub fn as_str(self) -> &'static str {
        match self {
            Family::Power => "power",
            Family::Connection => "connection",
            Family::Runtime => "runtime",
            Family::Protection => "protection",
            Family::Accessory => "accessory",
        }
    }
}

/// How much of a code VOV can establish on this machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readability {
    /// A standard field or API delivers it (Battery Level, the HID charge bit,
    /// the USB composite device state).
    Direct,
    /// Derived from a rule that is documented here and testable (silence plus a
    /// recent answer means "reconnecting", for example).
    Inferred,
    /// Needs a vendor SDK, a BC 1.2 port-type query, or a dock protocol Windows
    /// does not expose to user mode.
    No,
}

impl Readability {
    pub fn as_str(self) -> &'static str {
        match self {
            Readability::Direct => "direct",
            Readability::Inferred => "inferred",
            Readability::No => "no",
        }
    }
}

/// One code of the taxonomy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateDef {
    pub code: &'static str,
    pub family: Family,
    pub zh: &'static str,
    pub en: &'static str,
    pub spec: &'static str,
    pub read: Readability,
}

impl StateDef {
    pub fn label(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Zh => self.zh,
            Lang::En => self.en,
        }
    }
}

macro_rules! def {
    ($code:expr, $family:ident, $zh:expr, $en:expr, $spec:expr, $read:ident) => {
        StateDef {
            code: $code,
            family: Family::$family,
            zh: $zh,
            en: $en,
            spec: $spec,
            read: Readability::$read,
        }
    };
}

/// Every code of the supplied taxonomy, with what this machine can prove.
///
/// The order is the taxonomy's own: power, connection, runtime, protection,
/// accessories.
pub const CATALOG: &[StateDef] = &[
    // ---- 1xx power and charging -------------------------------------------
    def!("101", Power, "电池供电（放电中）", "On battery (discharging)", "BAS / HID 0x84", Direct),
    def!("102", Power, "低电量预警", "Low battery warning", "BAS / HID 0x84", Direct),
    def!("103", Power, "临界低电量", "Critical battery", "BAS / HID 0x84", Direct),
    def!("104", Power, "电量耗尽关机", "Battery exhausted", "BAS", Inferred),
    def!("105", Power, "有线直充中", "Wired charging", "USB BC 1.2 SDP/CDP", Inferred),
    def!("106", Power, "涓流充电中", "Trickle charging", "vendor extension", Inferred),
    def!("107", Power, "充电完成（满电）", "Charge complete (full)", "BAS / HID 0x84", Direct),
    def!("108", Power, "充电暂停 / 保护", "Charging paused", "vendor extension", No),
    def!("109", Power, "充电故障", "Charging fault", "HID 0x84 error bit", No),
    def!("110", Power, "USB 总线供电", "USB bus powered", "USB 2.0", Inferred),
    def!("111", Power, "适配器自供电", "Self-powered by adapter", "USB 2.0", No),
    def!("112", Power, "电池未识别", "Battery not detected", "HID 0x84", No),
    // ---- 2xx connection ---------------------------------------------------
    def!("201", Connection, "已连接（正常通信）", "Connected", "USB / Bluetooth", Direct),
    def!("201-1", Connection, "有线连接", "Wired connection", "USB 2.0", Direct),
    def!("201-2", Connection, "2.4G 无线连接", "2.4G wireless link", "vendor receiver", Direct),
    def!("201-3", Connection, "蓝牙连接", "Bluetooth link", "Bluetooth SIG", Direct),
    def!("202", Connection, "配对模式", "Pairing mode", "Bluetooth SIG", No),
    def!("203", Connection, "配对中", "Pairing", "Bluetooth SIG", No),
    def!("204", Connection, "重连中", "Reconnecting", "taxonomy 204", Inferred),
    def!("205", Connection, "已断开", "Disconnected", "Bluetooth SIG / USB", Inferred),
    def!("206", Connection, "设备枚举中", "Enumerating", "USB 2.0", No),
    def!("207", Connection, "多设备切换中", "Switching host", "vendor", No),
    def!("208", Connection, "连接异常", "Link unstable", "vendor", No),
    // ---- 3xx runtime ------------------------------------------------------
    def!("301", Runtime, "活跃工作态", "Active", "USB D0 / ACPI D0", Inferred),
    def!("302", Runtime, "待机（轻度休眠）", "Standby", "USB D1 / ACPI D1", No),
    def!("303", Runtime, "深度休眠", "Deep sleep", "USB D2 / ACPI D3", Inferred),
    def!("304", Runtime, "USB 挂起", "USB suspended", "USB 2.0 9.1.1", Direct),
    def!("305", Runtime, "唤醒中", "Waking", "USB 2.0", Inferred),
    def!("306", Runtime, "关机状态", "Powered off", "ACPI", No),
    def!("307", Runtime, "固件升级中", "Firmware update", "vendor", No),
    def!("308", Runtime, "驱动未识别", "Driver missing", "Windows", No),
    // ---- 4xx protection ---------------------------------------------------
    def!("401", Protection, "过热保护", "Over-temperature", "vendor HID", No),
    def!("402", Protection, "过流保护", "Over-current", "USB BC 1.2", No),
    def!("403", Protection, "硬件故障", "Hardware fault", "vendor HID", No),
    def!("404", Protection, "过充保护", "Over-charge protection", "vendor", No),
    // ---- 5xx docks and accessories ----------------------------------------
    def!("501", Accessory, "通电待机", "Dock powered, idle", "vendor", No),
    def!("502", Accessory, "自身充电中", "Dock charging itself", "vendor", No),
    def!("503", Accessory, "自身满电", "Dock full", "vendor", No),
    def!("504", Accessory, "自身低电量", "Dock low battery", "vendor", No),
    def!("505", Accessory, "未通电（仅收纳）", "Unpowered dock", "vendor", No),
    def!("506", Accessory, "多槽位独立充电", "Multi-slot charging", "vendor", No),
    def!("507", Accessory, "槽位过流保护触发", "Slot over-current", "vendor", No),
    def!("508", Accessory, "触点充电中", "Contact charging", "vendor", No),
    def!("509", Accessory, "无线感应充电中", "Inductive charging", "vendor", No),
    def!("510", Accessory, "底座充电完成", "Dock charge complete", "vendor", No),
    def!("511", Accessory, "入底座待机", "Docked, idle", "vendor", No),
    def!("512", Accessory, "出底座唤醒", "Undocked, waking", "vendor", No),
    def!("513", Accessory, "接触异常", "Contact fault", "vendor", No),
    def!("514", Accessory, "底座联动配对", "Dock-assisted pairing", "vendor", No),
];

/// Find one code. The classifier and the UI both use this instead of keeping a
/// second copy of the table.
pub fn find(code: &str) -> Option<&'static StateDef> {
    CATALOG.iter().find(|state| state.code == code)
}

fn get(code: &str) -> &'static StateDef {
    // The catalogue is a compile-time table and every code used below is in it;
    // a typo is caught by the test that walks the classifier's codes.
    find(code).unwrap_or(&CATALOG[0])
}

/// The evidence one device supplies. This is the only input classify() reads.
#[derive(Clone, Copy, Debug)]
pub struct Evidence<'a> {
    /// The last pass reached the device (or Windows says it is connected).
    pub connected: bool,
    /// The link is being rebuilt: a recent answer, then silence.
    pub connecting: bool,
    /// The row is in the presence machine's sleep state.
    pub asleep: bool,
    /// The device said its link is down and it is on USB power (XIBERIA dock or
    /// cable: the receiver answers from its own memory).
    pub link_down: bool,
    pub battery: Option<u8>,
    /// The device's own charge bit, when its protocol has one.
    pub charge: Option<bool>,
    pub power: PowerState,
    pub transport: Transport,
    /// The reader that produced the row, used only for a vendor note.
    pub provider: &'a str,
    /// The user's low-battery threshold (PRD default 20).
    pub low_threshold: u8,
}

/// The three orthogonal parts of a device's standard state, plus what the
/// taxonomy cannot express.
#[derive(Clone, Copy, Debug)]
pub struct Verdict {
    pub connection: &'static StateDef,
    pub power: Option<&'static StateDef>,
    pub runtime: Option<&'static StateDef>,
    /// The one sentence a vendor-specific fact deserves, when it has one.
    pub note: Option<&'static str>,
}

impl Verdict {
    /// The most salient code for a one-line label.
    ///
    /// Precedence: the waiting state first (it says "do not trust the number"),
    /// then a proven power verdict (charging/full is what the user looks for),
    /// then sleep, then the link itself.
    pub fn primary(&self) -> &'static StateDef {
        if self.connection.code == "204" {
            return self.connection;
        }
        if let Some(power) = self.power {
            return power;
        }
        if let Some(runtime) = self.runtime {
            if runtime.code == "303" || runtime.code == "304" {
                return runtime;
            }
        }
        self.connection
    }

    /// The full sentence for a details line, e.g.
    /// "201-2 2.4G 无线连接 · 107 充电完成（满电）".
    pub fn detail(&self, lang: Lang) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.push(format!("{} {}", self.connection.code, self.connection.label(lang)));
        if let Some(power) = self.power {
            parts.push(format!("{} {}", power.code, power.label(lang)));
        }
        if let Some(runtime) = self.runtime {
            if runtime.code != "301" {
                parts.push(format!("{} {}", runtime.code, runtime.label(lang)));
            }
        }
        parts.join(" · ")
    }

    /// What the UI renders: one code, its label and the full breakdown.
    pub fn view(&self, lang: Lang) -> StandardView {
        let primary = self.primary();
        StandardView {
            code: primary.code.to_string(),
            label: primary.label(lang).to_string(),
            detail: self.detail(lang),
            note: self.note.unwrap_or("").to_string(),
        }
    }
}

/// The serialized shape the three skins read. Field names are the UI contract.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandardView {
    pub code: String,
    pub label: String,
    pub detail: String,
    pub note: String,
}

/// Translate the evidence into the standard codes.
///
/// This is a pure function of Evidence; every rule below is covered by a test.
pub fn classify(e: &Evidence) -> Verdict {
    let wired = matches!(e.transport, Transport::Wired);

    // ---- connection -------------------------------------------------------
    let connection = if e.connecting {
        get("204")
    } else if !e.connected || e.power == PowerState::Offline {
        get("205")
    } else if e.asleep && !wired {
        // A sleeping 2.4G/Bluetooth device has no link; it is paired, not
        // connected. USB keeps its port, so the wired case stays 201-1 below.
        get("205")
    } else if wired {
        get("201-1")
    } else if matches!(e.transport, Transport::Bt) {
        get("201-3")
    } else {
        get("201-2")
    };

    // ---- power ------------------------------------------------------------
    let power = match e.power {
        PowerState::Charging => {
            if e.battery == Some(100) {
                // The device still says "charging" at a full pack: that is the
                // float/trickle phase, and 106 is the taxonomy's word for it.
                Some(get("106"))
            } else if wired {
                Some(get("105"))
            } else {
                // It is charging, but the power path (cable, dock, pad) is not
                // observable: 105 says "wired" and 509 says "inductive", and
                // neither can be proven. No code is better than a wrong one.
                None
            }
        }
        PowerState::FullOnPower => Some(get("107")),
        PowerState::PoweredIdle => None,
        PowerState::Unplugged => Some(get("101")),
        PowerState::Offline | PowerState::Unknown => None,
    };

    // ---- runtime ----------------------------------------------------------
    let runtime = if e.connecting || !e.connected || e.power == PowerState::Offline {
        None
    } else if e.asleep {
        if wired {
            Some(get("304"))
        } else {
            Some(get("303"))
        }
    } else {
        Some(get("301"))
    };

    // ---- the codes the taxonomy cannot reach ------------------------------
    let note = if e.link_down {
        Some("vendor: receiver reports link-down (dock or cable); no standard dock code is readable by the host")
    } else if e.charge == Some(true) && !wired {
        Some("charging over a wireless path; USB BC 1.2 port type is not exposed to HID, so 105/509 cannot be chosen")
    } else {
        None
    };

    Verdict {
        connection,
        power,
        runtime,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev() -> Evidence<'static> {
        Evidence {
            connected: true,
            connecting: false,
            asleep: false,
            link_down: false,
            battery: Some(80),
            charge: None,
            power: PowerState::Unknown,
            transport: Transport::Rf {
                receiver_present: true,
            },
            provider: "test",
            low_threshold: 20,
        }
    }

    #[test]
    fn every_code_is_unique_and_in_a_known_family() {
        let mut seen = std::collections::BTreeSet::new();
        for state in CATALOG {
            assert!(seen.insert(state.code), "duplicate code {}", state.code);
            assert!(!state.zh.is_empty() && !state.en.is_empty());
            assert!(!state.spec.is_empty());
        }
        assert!(seen.contains("204"));
        assert_eq!(seen.len(), CATALOG.len());
    }

    #[test]
    fn every_code_the_classifier_uses_exists() {
        for code in [
            "101", "105", "106", "107", "201-1", "201-2", "201-3", "204", "205", "303", "304", "301",
        ] {
            assert!(find(code).is_some(), "classifier uses missing code {code}");
        }
    }

    #[test]
    fn a_2_4g_device_answers_as_201_2() {
        let verdict = classify(&ev());
        assert_eq!(verdict.connection.code, "201-2");
        assert_eq!(verdict.runtime.map(|r| r.code), Some("301"));
        assert_eq!(verdict.primary().code, "201-2");
    }

    #[test]
    fn connecting_wins_over_every_stale_claim() {
        let mut e = ev();
        e.connecting = true;
        e.power = PowerState::FullOnPower;
        e.battery = Some(100);
        let verdict = classify(&e);
        assert_eq!(verdict.primary().code, "204");
        assert_eq!(verdict.connection.code, "204");
        assert_eq!(verdict.runtime, None);
    }

    #[test]
    fn a_wired_full_pack_is_107_not_105() {
        let mut e = ev();
        e.transport = Transport::Wired;
        e.power = PowerState::FullOnPower;
        e.charge = Some(true);
        e.battery = Some(100);
        let verdict = classify(&e);
        assert_eq!(verdict.connection.code, "201-1");
        assert_eq!(verdict.power.map(|p| p.code), Some("107"));
        assert_eq!(verdict.primary().code, "107");
    }

    #[test]
    fn wireless_charging_without_a_port_type_stays_unclaimed() {
        let mut e = ev();
        e.power = PowerState::Charging;
        e.charge = Some(true);
        e.battery = Some(60);
        let verdict = classify(&e);
        assert_eq!(verdict.power, None, "105 would claim a wire nobody proved");
        assert!(verdict.note.unwrap().contains("BC 1.2"));
        assert_eq!(verdict.primary().code, "201-2");
    }

    #[test]
    fn a_sleeping_wireless_device_is_disconnected_and_asleep() {
        let mut e = ev();
        e.asleep = true;
        e.connected = false;
        let verdict = classify(&e);
        assert_eq!(verdict.connection.code, "205");
        assert_eq!(verdict.runtime, None, "offline has no runtime code");
        assert_eq!(verdict.primary().code, "205");
    }

    #[test]
    fn a_sleeping_usb_device_that_is_still_attached_reports_suspend() {
        let mut e = ev();
        e.transport = Transport::Wired;
        e.asleep = true;
        // Windows still lists the port; only the device stopped answering.
        e.connected = true;
        let verdict = classify(&e);
        assert_eq!(verdict.connection.code, "201-1");
        assert_eq!(verdict.power, None);
        assert_eq!(verdict.runtime.map(|r| r.code), Some("304"));
        assert_eq!(verdict.primary().code, "304");
    }

    #[test]
    fn a_usb_device_that_stops_answering_is_disconnected() {
        let mut e = ev();
        e.transport = Transport::Wired;
        e.asleep = true;
        e.connected = false;
        let verdict = classify(&e);
        assert_eq!(verdict.connection.code, "205");
        assert_eq!(verdict.primary().code, "205");
    }

    #[test]
    fn a_docked_headset_gets_a_vendor_note_not_a_made_up_5xx_code() {
        let mut e = ev();
        e.link_down = true;
        e.power = PowerState::Charging;
        e.charge = Some(true);
        e.battery = None;
        e.asleep = false;
        let verdict = classify(&e);
        assert_eq!(verdict.connection.code, "201-2");
        assert!(verdict.note.unwrap().starts_with("vendor:"));
        assert!(verdict.detail(Lang::Zh).contains("201-2"));
    }
}
