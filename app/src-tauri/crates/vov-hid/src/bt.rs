//! The standard battery value Windows publishes for a paired Bluetooth device.
//!
//! Windows subscribes to the Bluetooth SIG Battery Service (0x180F / 0x2A19) and
//! republishes the level as a device property, so VOV never opens a radio and
//! never runs its own GATT client. Property key from the protocol research
//! (docs/legacy-research-rog.md §1.5):
//! {104EA319-6EE2-4701-BD47-8DDBF425BBE5} pid 2.
//!
//! Only the device tree is read, every property is read-only, and a node that
//! exposes no battery property is simply not reported.

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    SP_DEVINFO_DATA,
};
use windows_sys::Win32::Devices::Properties::DEVPROPTYPE;
use windows_sys::Win32::Foundation::DEVPROPKEY;

use crate::hid::wide_string;

/// {104EA319-6EE2-4701-BD47-8DDBF425BBE5} pid 2 — the battery level Windows shows
/// next to a paired Bluetooth device.
const BATTERY_LEVEL: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5),
    pid: 2,
};
/// {A45C254E-DF1C-4EFD-8020-67D146A850E0} pid 14 — DEVPKEY_Device_FriendlyName.
const FRIENDLY_NAME: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0),
    pid: 14,
};
/// {83DA6326-97A6-4088-9453-A1923F573B29} pid 15 — DEVPKEY_Device_IsConnected.
const IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29),
    pid: 15,
};
/// {78C34FC8-104A-4ACA-9EA4-524D52996E57} pid 25 — DEVPKEY_DeviceContainer_Category,
/// the string Windows uses for "Input.Keyboard", "Input.Mouse", "Audio.Headset".
const CATEGORY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x78C34FC8_104A_4ACA_9EA4_524D52996E57),
    pid: 25,
};

const DEVPROP_TYPE_BYTE: DEVPROPTYPE = 0x03;
const DEVPROP_TYPE_UINT16: DEVPROPTYPE = 0x05;
const DEVPROP_TYPE_INT32: DEVPROPTYPE = 0x06;
const DEVPROP_TYPE_UINT32: DEVPROPTYPE = 0x07;
const DEVPROP_TYPE_INT64: DEVPROPTYPE = 0x08;
const DEVPROP_TYPE_UINT64: DEVPROPTYPE = 0x09;
const DEVPROP_TYPE_BOOLEAN: DEVPROPTYPE = 0x11;
const DEVPROP_TYPE_STRING: DEVPROPTYPE = 0x12;

unsafe fn number_property(
    set: isize,
    info: &SP_DEVINFO_DATA,
    property: DEVPROPKEY,
) -> Option<i64> {
    let mut kind: DEVPROPTYPE = 0;
    let mut buffer = [0u8; 16];
    let mut required = 0u32;
    let ok = SetupDiGetDevicePropertyW(
        set,
        info,
        &property,
        &mut kind,
        buffer.as_mut_ptr(),
        buffer.len() as u32,
        &mut required,
        0,
    );
    if ok == 0 {
        return None;
    }
    Some(match kind {
        DEVPROP_TYPE_BYTE => buffer[0] as i64,
        DEVPROP_TYPE_UINT16 => u16::from_le_bytes([buffer[0], buffer[1]]) as i64,
        DEVPROP_TYPE_INT32 | DEVPROP_TYPE_UINT32 => {
            u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as i64
        }
        DEVPROP_TYPE_INT64 | DEVPROP_TYPE_UINT64 => {
            i64::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3], buffer[4], buffer[5], buffer[6], buffer[7]])
        }
        _ => return None,
    })
}

unsafe fn bool_property(
    set: isize,
    info: &SP_DEVINFO_DATA,
    property: DEVPROPKEY,
) -> Option<bool> {
    let mut kind: DEVPROPTYPE = 0;
    let mut buffer = [0u8; 4];
    let mut required = 0u32;
    if SetupDiGetDevicePropertyW(
        set,
        info,
        &property,
        &mut kind,
        buffer.as_mut_ptr(),
        buffer.len() as u32,
        &mut required,
        0,
    ) == 0
    {
        return None;
    }
    if kind != DEVPROP_TYPE_BOOLEAN {
        return None;
    }
    Some(buffer[0] != 0)
}

unsafe fn string_property(
    set: isize,
    info: &SP_DEVINFO_DATA,
    property: DEVPROPKEY,
) -> String {
    let mut kind: DEVPROPTYPE = 0;
    let mut buffer = vec![0u8; 512];
    let mut required = 0u32;
    if SetupDiGetDevicePropertyW(
        set,
        info,
        &property,
        &mut kind,
        buffer.as_mut_ptr(),
        buffer.len() as u32,
        &mut required,
        0,
    ) == 0
        || kind != DEVPROP_TYPE_STRING
    {
        return String::new();
    }
    let units = std::slice::from_raw_parts(buffer.as_ptr() as *const u16, buffer.len() / 2);
    wide_string(units)
}

/// Diagnostic: every property list entry for one Bluetooth instance, so a
/// developer can see why a name or a category came back empty. Never used by the
/// app path.
pub fn dump_properties(instance: &str) -> Vec<(String, u32, Vec<u8>)> {
    let mut out = Vec::new();
    let keys: [(&str, DEVPROPKEY); 4] = [
        ("friendlyName", FRIENDLY_NAME),
        ("category", CATEGORY),
        ("battery", BATTERY_LEVEL),
        ("isConnected", IS_CONNECTED),
    ];
    unsafe {
        let set = SetupDiGetClassDevsW(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if set == -1isize {
            return out;
        }
        let mut index = 0u32;
        loop {
            let mut info = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ClassGuid: GUID::from_u128(0),
                DevInst: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            index += 1;
            let mut id_buffer = [0u16; 512];
            let mut required = 0u32;
            if SetupDiGetDeviceInstanceIdW(
                set,
                &info,
                id_buffer.as_mut_ptr(),
                id_buffer.len() as u32,
                &mut required,
            ) == 0
            {
                continue;
            }
            let id = wide_string(&id_buffer);
            if !id.to_ascii_uppercase().contains(&instance.to_ascii_uppercase()) {
                continue;
            }
            out.push((format!("# {id}"), 0, Vec::new()));
            for (label, key) in keys {
                let mut kind: DEVPROPTYPE = 0;
                let mut buffer = vec![0u8; 1024];
                let mut required = 0u32;
                let ok = SetupDiGetDevicePropertyW(
                    set,
                    &info,
                    &key,
                    &mut kind,
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    &mut required,
                    0,
                );
                if ok == 0 {
                    out.push((format!("{label}:fail"), 0, Vec::new()));
                } else {
                    buffer.truncate(required as usize);
                    out.push((label.to_string(), kind, buffer));
                }
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// One present Bluetooth LE node: whatever Windows knows about it.
#[derive(Clone, Debug, Default)]
pub struct BluetoothBattery {
    /// The instance id, e.g. `BTHLE\\DEV_F268116BD371\\7&B283083&1&F268116BD371`.
    pub instance: String,
    /// Stable key shared with the HID side: the instance without `&colNN`.
    pub key: String,
    /// The Bluetooth address, 12 upper-case hex digits, when one can be read.
    pub address: String,
    pub name: String,
    /// Battery level in percent, or None when Windows has no value for it.
    pub level: Option<i64>,
    pub connected: Option<bool>,
    /// GATT service short ids (0x1812 = HID, 0x110B = audio sink, ...). Windows
    /// creates one child node per service, so this is the device's real profile
    /// list and it is what tells a peripheral from a phone.
    pub services: Vec<u16>,
    /// `VID:PID` when the vendor published one (BLE HID devices do).
    pub vidpid: Option<String>,
}

/// The Bluetooth address inside an instance id. Both shapes carry it after a
/// `DEV` segment: `BTHLE\\DEV_<addr>\\...` and
/// `BTHLEDEVICE\\{service}_DEV_VID&.._REV&.._<addr>\\...`.
fn address_of(instance: &str) -> String {
    for segment in instance.split('\\') {
        let upper = segment.to_ascii_uppercase();
        let at = if upper.starts_with("DEV_") {
            Some(0)
        } else {
            upper.find("_DEV_").map(|index| index + 1)
        };
        let Some(at) = at else { continue };
        let part = &segment[at..];
        let tail = part.rsplit('_').next().unwrap_or(part);
        let cleaned: String = tail
            .chars()
            .filter(|character| character.is_ascii_hexdigit())
            .collect();
        if cleaned.len() == 12 {
            return cleaned.to_ascii_uppercase();
        }
    }
    String::new()
}

fn vidpid_of(instance: &str) -> Option<String> {
    let upper = instance.to_ascii_uppercase();
    let vid_at = upper.find("VID&")?;
    let vid = upper.get(vid_at + 4..vid_at + 10)?.to_string();
    let pid_at = upper.find("PID&")?;
    let pid = upper.get(pid_at + 4..pid_at + 8)?.to_string();
    // VID&02xxxx carries a two-digit source prefix; the last four are the vendor id.
    let vid = vid.get(vid.len() - 4..)?.to_string();
    Some(format!("{}:{}", vid, pid))
}

fn service_of(instance: &str) -> Option<u16> {
    let upper = instance.to_ascii_uppercase();
    let open = upper.find("{0000")?;
    let short = upper.get(open + 5..open + 9)?;
    u16::from_str_radix(short, 16).ok()
}

/// Whether a present Bluetooth LE node belongs in the candidate list: it has
/// a battery property, it exposes HID over GATT (0x1812), or it is a known
/// Xbox controller by pid/name. Pure, so the rule is testable without radio.
pub fn keep_node(
    level: Option<i64>,
    services: &[u16],
    vidpid: Option<&str>,
    name: &str,
) -> bool {
    level.is_some()
        || services.contains(&0x1812)
        || vidpid.map(crate::xinput::is_xbox_vidpid).unwrap_or(false)
        || name.to_ascii_lowercase().contains("xbox")
}

/// Every present Bluetooth LE device, with the GATT services Windows has seen for
/// it. Read-only: no radio is opened and no property is written.
pub fn read_all() -> Vec<BluetoothBattery> {
    let mut parents: Vec<BluetoothBattery> = Vec::new();
    let mut services: Vec<(String, u16)> = Vec::new();
    let mut vendor: Vec<(String, String)> = Vec::new();
    unsafe {
        let set = SetupDiGetClassDevsW(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        );
        if set == -1isize {
            return parents;
        }
        let mut index = 0u32;
        loop {
            let mut info = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ClassGuid: GUID::from_u128(0),
                DevInst: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInfo(set, index, &mut info) == 0 {
                break;
            }
            index += 1;
            let mut id_buffer = [0u16; 512];
            let mut required = 0u32;
            if SetupDiGetDeviceInstanceIdW(
                set,
                &info,
                id_buffer.as_mut_ptr(),
                id_buffer.len() as u32,
                &mut required,
            ) == 0
            {
                continue;
            }
            let instance = wide_string(&id_buffer);
            let upper = instance.to_ascii_uppercase();
            let address = address_of(&instance);
            if upper.starts_with("BTHLEDEVICE\\") {
                if let Some(service) = service_of(&instance) {
                    services.push((address.clone(), service));
                }
                if let Some(vidpid) = vidpid_of(&instance) {
                    vendor.push((address, vidpid));
                }
                continue;
            }
            if !upper.starts_with("BTHLE\\") {
                continue;
            }
            let name = string_property(set, &info, FRIENDLY_NAME);
            let level = number_property(set, &info, BATTERY_LEVEL);
            parents.push(BluetoothBattery {
                key: crate::hid::device_key(&instance),
                instance,
                address,
                name,
                level,
                connected: bool_property(set, &info, IS_CONNECTED),
                services: Vec::new(),
                vidpid: None,
            });
        }
        SetupDiDestroyDeviceInfoList(set);
    }

    for parent in &mut parents {
        parent.services = services
            .iter()
            .filter(|(address, _)| *address == parent.address)
            .map(|(_, service)| *service)
            .collect();
        parent.services.sort_unstable();
        parent.services.dedup();
        parent.vidpid = vendor
            .iter()
            .find(|(address, _)| *address == parent.address)
            .map(|(_, vidpid)| vidpid.clone());
    }
    // A paired HID peripheral can be present without Windows publishing a
    // battery property (an Xbox pad that is connected but has no level, for
    // example). It must still appear as a recognised device with "—": keep
    // nodes that expose HID over GATT, are known Xbox controllers, or carry
    // an Xbox name. Everything else still needs a battery property so phones
    // and other non-peripherals never become rows.
    parents.retain(|node| {
        keep_node(
            node.level,
            &node.services,
            node.vidpid.as_deref(),
            &node.name,
        )
    });
    parents
}

#[cfg(test)]
mod tests {
    use super::keep_node;

    #[test]
    fn nodes_without_a_battery_property_stay_only_when_they_are_hid_or_xbox() {
        // A node with a level still qualifies for every kind of device.
        assert!(keep_node(Some(100), &[], None, "Phone"));
        // No level, no HID service, not Xbox: phones / generic BLE nodes stay out.
        assert!(!keep_node(None, &[0x1800, 0x180A], None, "Phone"));
        assert!(!keep_node(None, &[0x180F], None, "Some BLE thing"));
        assert!(!keep_node(None, &[], Some("045E:0772"), "Designer Bluetooth Mouse"));
        // A HID over GATT peripheral without a Windows battery property is still
        // a device the owner connected: show it with no percentage, not nothing.
        assert!(keep_node(None, &[0x1812], None, "Bluetooth LE Keyboard"));
        assert!(keep_node(None, &[0x1812], None, ""));
        // Known Xbox controllers (and any node the vendor named Xbox) qualify
        // even when the service list has not been assembled yet.
        assert!(keep_node(None, &[], Some("045E:0B13"), ""));
        assert!(keep_node(None, &[], Some("045E:0B22"), ""));
        assert!(keep_node(None, &[], None, "Xbox Wireless Controller"));
    }
}
