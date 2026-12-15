//! Read-only XInput 1.4 battery tiers for Xbox controllers on USB or through
//! the Xbox Wireless Adapter.
//!
//! XInput has no percentage: it publishes only four wireless battery tiers
//! (empty / low / medium / full). Those tiers are mapped to 5 / 30 / 65 / 100
//! and every caller must present them as an estimate (`trust = estimated`).
//! Wired and unknown battery types carry no level at all; the pad is still
//! returned so VOV can list it as a recognised gamepad with an em dash.
//!
//! Only the system `xinput1_4.dll` is loaded (system32 search flag), and only
//! query functions are called: XInputGetState, XInputGetBatteryInformation and
//! the optional ordinal-108 capabilities query that SDL and other battery
//! readers also use to obtain the pad's USB VID/PID. Nothing writes to a
//! controller or changes its mode. Slot order is never used to infer a HID
//! identity.

use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

pub const BATTERY_DEVTYPE_GAMEPAD: u8 = 0;
pub const BATTERY_TYPE_DISCONNECTED: u8 = 0;
pub const BATTERY_TYPE_WIRED: u8 = 1;
pub const BATTERY_TYPE_ALKALINE: u8 = 2;
pub const BATTERY_TYPE_NIMH: u8 = 3;
pub const BATTERY_TYPE_UNKNOWN: u8 = 0xFF;

pub const BATTERY_LEVEL_EMPTY: u8 = 0;
pub const BATTERY_LEVEL_LOW: u8 = 1;
pub const BATTERY_LEVEL_MEDIUM: u8 = 2;
pub const BATTERY_LEVEL_FULL: u8 = 3;

/// Microsoft's vendor id and the product ids known to be Xbox controllers.
/// A Bluetooth PnP node may carry no name and no battery property; the pid
/// table is what still lets that path recognise the node as a gamepad.
pub const XBOX_VID: u16 = 0x045E;

/// Known Xbox controller product ids (USB and Bluetooth variants).
pub fn is_xbox_pid(vid: u16, pid: u16) -> bool {
    vid == XBOX_VID
        && matches!(
            pid,
            0x0B00 // Elite Series 2 (USB)
                | 0x0B12 // Xbox Series X|S controller (USB)
                | 0x0B13 // Xbox Series X|S controller (Bluetooth)
                | 0x0B20 // Xbox One controller (Bluetooth)
                | 0x0B22 // Elite Series 2 (Bluetooth)
                | 0x0BEA // Xbox controller, newer variant
                | 0x02D1
                | 0x02DD
                | 0x02E0
                | 0x02E3
                | 0x02EA
                | 0x02FD
                | 0x02FF
        )
}

/// Same table for a `VID:PID` string as carried by a Bluetooth PnP node.
pub fn is_xbox_vidpid(vidpid: &str) -> bool {
    let mut parts = vidpid.split(':');
    let vid = parts
        .next()
        .and_then(|part| u16::from_str_radix(part.trim(), 16).ok());
    let pid = parts
        .next()
        .and_then(|part| u16::from_str_radix(part.trim(), 16).ok());
    matches!((vid, pid), (Some(vid), Some(pid)) if is_xbox_pid(vid, pid))
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputState {
    packet_number: u32,
    gamepad: XInputGamepad,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputVibration {
    left_motor_speed: u16,
    right_motor_speed: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputCapabilities {
    type_: u8,
    sub_type: u8,
    flags: u16,
    gamepad: XInputGamepad,
    vibration: XInputVibration,
}

/// Layout of the capability block returned by ordinal 108 of xinput1_4.dll
/// (`XInputGetCapabilitiesEx`). This is an undocumented extension whose
/// layout SDL and other readers use; only the vendor and product words are
/// read here, and the query is optional.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputCapabilitiesEx {
    capabilities: XInputCapabilities,
    vendor_id: u16,
    product_id: u16,
    version: u16,
    unknown1: u16,
    unknown2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct XInputBatteryInformation {
    battery_type: u8,
    battery_level: u8,
}

type GetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
type GetBatteryFn =
    unsafe extern "system" fn(u32, u8, *mut XInputBatteryInformation) -> u32;
type GetCapabilitiesExFn =
    unsafe extern "system" fn(u32, u32, u32, *mut XInputCapabilitiesEx) -> u32;

#[derive(Clone, Copy)]
struct Api {
    get_state: GetStateFn,
    get_battery: GetBatteryFn,
    get_capabilities_ex: Option<GetCapabilitiesExFn>,
}

static API: OnceLock<Option<Api>> = OnceLock::new();

fn api() -> Option<Api> {
    *API.get_or_init(load)
}

fn load() -> Option<Api> {
    let name: Vec<u16> = "xinput1_4.dll"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        // System32 only: never resolve a same-named DLL from the working
        // directory (DLL planting). The module stays loaded for the process
        // lifetime, like the system DLL itself does.
        let module =
            LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        let get_state = std::mem::transmute::<unsafe extern "system" fn() -> isize, GetStateFn>(
            GetProcAddress(module, b"XInputGetState\0".as_ptr())?,
        );
        let get_battery = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            GetBatteryFn,
        >(GetProcAddress(
            module,
            b"XInputGetBatteryInformation\0".as_ptr(),
        )?);
        let get_capabilities_ex = GetProcAddress(module, 108 as *const u8).map(|procedure| {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, GetCapabilitiesExFn>(
                procedure,
            )
        });
        Some(Api {
            get_state,
            get_battery,
            get_capabilities_ex,
        })
    }
}

/// One connected XInput pad. `identity` is present only when the optional
/// capabilities query answered; XInput itself has no model name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pad {
    pub slot: u8,
    /// USB VID/PID reported by XInputGetCapabilitiesEx (ordinal 108).
    pub identity: Option<(u16, u16)>,
    pub battery_type: u8,
    pub battery_level: u8,
    pub battery_query_ok: bool,
}

/// What XInput's battery bytes can mean for a connected gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    /// A wireless pad on alkaline/NiMH cells: a coarse tier, never a percentage.
    Tier { level: u8, percent: u8 },
    /// Wired: connected, but no battery percentage exists on this link.
    Wired,
    /// Alkaline/NiMH battery type with a level byte outside 0..=3.
    UnknownLevel,
    /// Wired/unknown type that carries no percentage, or a failed battery query.
    Unknown,
}

/// The four XInput wireless tiers as approximate percentages. XInput never
/// reports anything finer; level 0 (empty) stays 5, never the forbidden 0%.
pub fn tier_percent(level: u8) -> Option<u8> {
    match level {
        BATTERY_LEVEL_EMPTY => Some(5),
        BATTERY_LEVEL_LOW => Some(30),
        BATTERY_LEVEL_MEDIUM => Some(65),
        BATTERY_LEVEL_FULL => Some(100),
        _ => None,
    }
}

/// Classify one battery answer. Disconnected is not a battery state here: a
/// slot is only reported after XInputGetState (or the capabilities query)
/// said a pad is connected.
pub fn classify(battery_type: u8, battery_level: u8) -> Battery {
    match battery_type {
        BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => match tier_percent(battery_level) {
            Some(percent) => Battery::Tier {
                level: battery_level,
                percent,
            },
            None => Battery::UnknownLevel,
        },
        BATTERY_TYPE_WIRED => Battery::Wired,
        _ => Battery::Unknown,
    }
}

/// Whether the system xinput1_4.dll and its query exports could be loaded.
/// Diagnostic only; `enumerate` returns an empty list when this is false.
pub fn available() -> bool {
    api().is_some()
}

/// Whether the optional ordinal-108 capabilities query (VID/PID) resolved.
pub fn identity_query_available() -> bool {
    api().map(|api| api.get_capabilities_ex.is_some()).unwrap_or(false)
}

/// Every connected XInput pad among the four slots, in slot order. Read-only:
/// no XInputSetState, no rumble, no mode switch. Returns an empty list when
/// xinput1_4.dll is unavailable.
pub fn enumerate() -> Vec<Pad> {
    let Some(api) = api() else {
        return Vec::new();
    };
    let mut pads = Vec::new();
    for slot in 0..4u32 {
        let mut state = XInputState::default();
        let state_ok = unsafe { (api.get_state)(slot, &mut state) } == 0;
        let mut capabilities = XInputCapabilitiesEx::default();
        let capabilities_ok = api
            .get_capabilities_ex
            .map(|query| unsafe { query(1, slot, 0, &mut capabilities) } == 0)
            .unwrap_or(false);
        if !state_ok && !capabilities_ok {
            continue;
        }
        let identity = if capabilities_ok && capabilities.vendor_id != 0 {
            Some((capabilities.vendor_id, capabilities.product_id))
        } else {
            None
        };
        let mut battery = XInputBatteryInformation::default();
        let battery_query_ok =
            unsafe { (api.get_battery)(slot, BATTERY_DEVTYPE_GAMEPAD, &mut battery) } == 0;
        pads.push(Pad {
            slot: slot as u8,
            identity,
            battery_type: if battery_query_ok {
                battery.battery_type
            } else {
                BATTERY_TYPE_UNKNOWN
            },
            battery_level: if battery_query_ok { battery.battery_level } else { 0 },
            battery_query_ok,
        });
    }
    pads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_wireless_tiers_are_coarse_estimates_never_a_precise_percentage() {
        assert_eq!(tier_percent(BATTERY_LEVEL_EMPTY), Some(5));
        assert_eq!(tier_percent(BATTERY_LEVEL_LOW), Some(30));
        assert_eq!(tier_percent(BATTERY_LEVEL_MEDIUM), Some(65));
        assert_eq!(tier_percent(BATTERY_LEVEL_FULL), Some(100));
        // Outside the four documented levels nothing may be guessed, and the
        // empty tier is 5, never a forbidden 0%.
        assert_eq!(tier_percent(4), None);
        assert_eq!(tier_percent(0xFF), None);
        assert!(tier_percent(BATTERY_LEVEL_EMPTY).unwrap() > 0);
    }

    #[test]
    fn wired_and_unknown_types_carry_no_percentage_but_stay_classified() {
        assert_eq!(classify(BATTERY_TYPE_WIRED, 3), Battery::Wired);
        assert_eq!(classify(BATTERY_TYPE_WIRED, 0), Battery::Wired);
        assert_eq!(
            classify(BATTERY_TYPE_ALKALINE, BATTERY_LEVEL_FULL),
            Battery::Tier { level: 3, percent: 100 }
        );
        assert_eq!(
            classify(BATTERY_TYPE_NIMH, BATTERY_LEVEL_LOW),
            Battery::Tier { level: 1, percent: 30 }
        );
        assert_eq!(
            classify(BATTERY_TYPE_ALKALINE, 7),
            Battery::UnknownLevel
        );
        assert_eq!(classify(BATTERY_TYPE_UNKNOWN, 3), Battery::Unknown);
        assert_eq!(classify(BATTERY_TYPE_DISCONNECTED, 0), Battery::Unknown);
    }

    #[test]
    fn xbox_pid_table_covers_the_known_usb_and_bluetooth_variants() {
        for pid in [0x0B00u16, 0x0B12, 0x0B13, 0x0B20, 0x0B22, 0x0BEA, 0x02E0, 0x02FD] {
            assert!(is_xbox_pid(XBOX_VID, pid), "missing Xbox pid {pid:04X}");
        }
        assert!(!is_xbox_pid(0x0B05, 0x0B13), "vendor must be Microsoft");
        assert!(!is_xbox_pid(XBOX_VID, 0x0772), "an ordinary Microsoft mouse is not a pad");
        assert!(is_xbox_vidpid("045E:0B13"));
        assert!(is_xbox_vidpid("045e:0b22"));
        assert!(!is_xbox_vidpid("045E:0BEAx"));
        assert!(!is_xbox_vidpid(""));
    }

    #[test]
    fn documented_win32_layouts_match_the_ordinal_108_block() {
        assert_eq!(std::mem::size_of::<XInputState>(), 16);
        assert_eq!(std::mem::size_of::<XInputCapabilities>(), 20);
        assert_eq!(std::mem::size_of::<XInputBatteryInformation>(), 2);
        assert_eq!(std::mem::size_of::<XInputCapabilitiesEx>(), 32);
    }
}
