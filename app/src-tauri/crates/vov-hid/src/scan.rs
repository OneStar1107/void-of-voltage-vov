//! One pass over every endpoint VOV can read, returned as candidates.
//!
//! A scan never writes the device table and never writes a peripheral setting:
//! it opens collections read/write only because a *query* has to be written to
//! be answered, sends nothing but the query reports the protocol modules emit,
//! and closes everything before returning.

use std::time::Instant;

use serde::Serialize;
use vov_core::protocols::{asus_omni, hid_battery, hidpp, Reading, Step};

use crate::hid;

/// One device a scan found.
#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    /// Stable probe id, safe to persist and to hand back to the app.
    pub id: String,
    pub vidpid: String,
    pub product: String,
    pub instance: String,
    /// `asus-omni` | `hidpp` | `hid-battery` | `unsupported`
    pub protocol: String,
    /// `mouse` | `keyboard` | `headset` | `gamepad` | `receiver` | `unknown`
    pub kind: String,
    /// `rf` | `bt` | `usb`
    pub conn: String,
    pub battery: Option<i32>,
    pub charging: bool,
    /// Protocol-level trust for a reading that worked: verified | documented.
    pub trust: String,
    /// Windows says the device is currently connected; false means the value is
    /// the last one it reported (the app greys it as asleep).
    pub connected: bool,
    /// ASCII diagnostic that ends up in the state log.
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Scan {
    pub devices: Vec<Candidate>,
    /// One line per endpoint that was found but could not be read.
    pub errors: Vec<String>,
    pub elapsed_ms: u64,
}

trait Driver {
    fn start(&mut self) -> Step;
    fn feed(&mut self, report: &[u8]) -> Step;
}

impl Driver for asus_omni::Driver {
    fn start(&mut self) -> Step {
        asus_omni::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        asus_omni::Driver::feed(self, report)
    }
}

impl Driver for hidpp::Driver {
    fn start(&mut self) -> Step {
        hidpp::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        hidpp::Driver::feed(self, report)
    }
}

impl Driver for hid_battery::Driver {
    fn start(&mut self) -> Step {
        hid_battery::Driver::start(self)
    }
    fn feed(&mut self, report: &[u8]) -> Step {
        hid_battery::Driver::feed(self, report)
    }
}

/// Drive one protocol conversation: write what it asks for, hand back what comes
/// in, stop when it produces a reading or refuses.
fn converse(driver: &mut dyn Driver, info: &hid::DeviceInfo, timeout_ms: u32) -> Result<Reading, String> {
    let device = hid::open(&info.path)?;
    let mut step = driver.start();
    for _ in 0..12 {
        match step {
            Step::Send(report) => {
                let length = info.input_len.max(64) as usize;
                device.write_report(&report)?;
                std::thread::sleep(std::time::Duration::from_millis(8));
                let answer = device.read_report(length, timeout_ms)?;
                step = driver.feed(&answer);
            }
            Step::Done(reading) => return Ok(reading),
            Step::Fail(error) => return Err(error.text()),
        }
    }
    Err("E_PROTO: the protocol never settled".to_string())
}

fn kind_for_page(page: u16) -> &'static str {
    match page {
        0xFF00 => "keyboard",
        0xFF01 => "mouse",
        _ => "unknown",
    }
}

/// Peripheral kind from the product name. This is a naming heuristic on purpose:
/// it only picks the icon and the type label, and an honest `unknown` is better
/// than a wrong guess, so an unmatched name stays unknown.
fn kind_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    const KEYBOARD: [&str; 9] = [
        "keyboard", "azoth", "falchion", "strix scope", "claymore", "apex", "夜魔", "键盘", "k99",
    ];
    const MOUSE: [&str; 9] = [
        "mouse", "gladius", "harpe", "keris", "spatha", "chakram", "pugio", "impact", "鼠标",
    ];
    const GAMEPAD: [&str; 6] = ["controller", "gamepad", "xbox", "dualsense", "手柄", "flydigi"];
    const HEADSET: [&str; 6] = ["headset", "headphone", "pelta", "cetra", "耳机", "耳麦"];
    if KEYBOARD.iter().any(|token| lower.contains(token)) {
        return "keyboard";
    }
    if MOUSE.iter().any(|token| lower.contains(token)) {
        return "mouse";
    }
    if GAMEPAD.iter().any(|token| lower.contains(token)) {
        return "gamepad";
    }
    if HEADSET.iter().any(|token| lower.contains(token)) {
        return "headset";
    }
    "unknown"
}

/// Bluetooth SIG profile ids that make a paired device a peripheral VOV cares
/// about: HID over GATT, and the audio profiles a headset publishes.
fn peripheral_profile(services: &[u16]) -> bool {
    services
        .iter()
        .any(|service| matches!(service, 0x1812 | 0x1108 | 0x110B | 0x111E | 0x184E | 0x111F | 0x1843))
}

/// Everything one scan found. Never fails: a device that cannot be read lands in
/// `errors` so the UI can say why instead of silently showing nothing.
pub fn scan() -> Scan {
    let started = Instant::now();
    let mut devices = Vec::new();
    let mut errors = Vec::new();
    let collections = hid::list();

    // 1. ASUS ROG Omni receiver: one channel per device class.
    for info in &collections {
        if info.vid != 0x0B05 || info.pid != 0x1ACE || info.output_len == 0 {
            continue;
        }
        if info.usage_page != 0xFF00 && info.usage_page != 0xFF01 {
            continue;
        }
        let mut driver = asus_omni::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        // One bounded re-poll: FF AA means the paired device dozed off, and a
        // second read right after usually still answers FF AA. The scan has to
        // stay fast enough for the 立即刷新 button, so this is 1 retry, not the
        // 3s/5s/10s ladder the polling loop would use.
        let mut answer = converse(&mut driver, info, 500);
        if answer.is_err() {
            std::thread::sleep(std::time::Duration::from_millis(300));
            driver = asus_omni::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
            answer = converse(&mut driver, info, 500);
        }
        match answer {
            Ok(reading) => {
                let kind = kind_for_page(info.usage_page).to_string();
                devices.push(Candidate {
                    id,
                    vidpid: info.vidpid(),
                    product: format!("ROG Omni · {kind}"),
                    instance: info.key.clone(),
                    protocol: asus_omni::ID.to_string(),
                    kind,
                    conn: "rf".to_string(),
                    battery: Some(reading.battery as i32),
                    charging: reading.charging,
                    trust: "verified".to_string(),
                    connected: true,
                    note: reading.note,
                });
            }
            Err(error) => errors.push(format!("{} {}: {error}", info.vidpid(), info.label())),
        }
    }

    // 2. Logitech HID++ endpoints.
    for info in &collections {
        if info.vid != 0x046D || info.output_len == 0 {
            continue;
        }
        if !hidpp::matches(info.vid, info.pid, &info.product, info.usage_page) {
            continue;
        }
        // HID++ lives on the vendor collection; running it on a boot-protocol
        // collection would only produce a Fail and hide nothing.
        if info.usage_page != 0xFF00 && info.usage_page != 0x0001 {
            continue;
        }
        let mut driver = hidpp::Driver::new(info.vid, info.pid, info.usage_page, &info.product);
        let id = format!(
            "hid-{:04x}-{:04x}-{:04x}-{}",
            info.vid, info.pid, info.usage_page, info.usage
        );
        match converse(&mut driver, info, 700) {
            Ok(reading) => devices.push(Candidate {
                id,
                vidpid: info.vidpid(),
                product: if info.product.is_empty() {
                    "Logitech".to_string()
                } else {
                    info.product.clone()
                },
                instance: info.key.clone(),
                protocol: hidpp::ID.to_string(),
                kind: "unknown".to_string(),
                conn: "rf".to_string(),
                battery: Some(reading.battery as i32),
                charging: reading.charging,
                trust: "documented".to_string(),
                connected: true,
                note: reading.note,
            }),
            Err(error) => errors.push(format!("{} {}: {error}", info.vidpid(), info.label())),
        }
    }

    // 3. Bluetooth battery Windows already knows about. Only peripherals: a
    // paired phone also publishes a battery level, and a peripheral battery tool
    // listing somebody's phone would be wrong. A device qualifies when Windows
    // saw a HID or audio profile on it, when it is currently one of the HID
    // collections below, or when its name is a peripheral name.
    let hid_vidpids: Vec<String> = collections.iter().map(|info| info.vidpid()).collect();
    for node in crate::bt::read_all() {
        let by_profile = peripheral_profile(&node.services);
        let by_hid = node
            .vidpid
            .as_ref()
            .map(|vidpid| hid_vidpids.iter().any(|known| known == vidpid))
            .unwrap_or(false);
        let named = kind_from_name(&node.name);
        if !by_profile && !by_hid && named == "unknown" {
            continue;
        }
        let kind = if named != "unknown" {
            named
        } else if node.services.contains(&0x1812) {
            // A HID peripheral whose name we do not recognise: ask the live HID
            // collection of the same vendor/product what it is.
            node.vidpid
                .as_ref()
                .and_then(|vidpid| {
                    collections.iter().find(|info| &info.vidpid() == vidpid)
                })
                .map(|info| match info.usage {
                    0x02 => "mouse",
                    0x06 => "keyboard",
                    0x05 => "gamepad",
                    _ => "unknown",
                })
                .unwrap_or("unknown")
        } else if !node.services.is_empty()
            && !node.services.contains(&0x1812)
            && peripheral_profile(&node.services)
        {
            "headset"
        } else {
            "unknown"
        };
        let reading = node
            .level
            .and_then(|level| {
                hid_battery::from_windows_property(level, node.connected.unwrap_or(false)).ok()
            })
            .map(|reading| reading.battery as i32);
        devices.push(Candidate {
            id: format!("bt-{}", node.key),
            vidpid: node.vidpid.clone().unwrap_or_default(),
            product: if node.name.is_empty() {
                "Bluetooth".to_string()
            } else {
                node.name.clone()
            },
            instance: node.instance.clone(),
            protocol: hid_battery::ID.to_string(),
            kind: kind.to_string(),
            conn: "bt".to_string(),
            battery: reading,
            charging: false,
            trust: "documented".to_string(),
            connected: node.connected.unwrap_or(false),
            note: format!(
                "standard Bluetooth battery, connected={}, profiles={:?}",
                node.connected
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "unknown".to_string()),
                node.services
            ),
        });
    }

    Scan {
        devices,
        errors,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}