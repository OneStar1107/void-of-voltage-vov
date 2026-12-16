//! Win32 HID transport. This module knows how to find an interface, open it,
//! write one report and read one report back. It knows nothing about batteries:
//! every byte layout lives in `vov-core::protocols`.
//!
//! Opening rules come from the protocol research (docs/legacy-research-rog.md
//! §1.6): share read+write so we never fight Armoury Crate for the handle, and
//! degrade to read-only and then to no access instead of failing the whole scan.

use std::ffi::c_void;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetHidGuid,
    HidD_GetInputReport, HidD_GetPreparsedData, HidD_GetProductString, HidD_SetFeature,
    HidD_SetOutputReport, HidP_GetButtonCaps, HidP_GetCaps, HidP_GetValueCaps,
    HidP_Input, HidP_Output, HIDD_ATTRIBUTES, HIDP_BUTTON_CAPS, HIDP_CAPS,
    HIDP_REPORT_TYPE, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS,
};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const ERROR_IO_PENDING: u32 = 997;
/// HDEVINFO is an isize handle; INVALID_HANDLE_VALUE is the same bit pattern.
const INVALID_HANDLE: isize = -1;

/// One HID collection as the OS sees it.
#[derive(Clone, Debug, Default)]
pub struct DeviceInfo {
    /// The interface path CreateFileW needs, verbatim.
    pub path: String,
    /// Stable identity for one physical device: the path with every `&colXX`
    /// segment removed, so the keyboard and mouse collections of one receiver
    /// share a key while two receivers stay apart.
    pub key: String,
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: u16,
    pub output_len: u16,
    pub feature_len: u16,
    /// Report ids declared in this collection's input descriptor (value and
    /// button caps). Empty when the OS could not provide caps for it.
    pub input_report_ids: Vec<u8>,
    /// Report ids declared in this collection's output descriptor. Protocol
    /// rows that share one usage page (e.g. HECATE's 0x02 and 0xD0/0xE0
    /// collections) use this to open only the collection that declares the
    /// documented report id.
    pub output_report_ids: Vec<u8>,
}

impl DeviceInfo {
    pub fn vidpid(&self) -> String {
        format!("{:04X}:{:04X}", self.vid, self.pid)
    }

    /// A short ASCII description for logs, never user text.
    pub fn label(&self) -> String {
        format!(
            "{} {} up={:04X} usage={:04X} in={} out={} feat={}",
            self.vidpid(),
            if self.product.is_empty() {
                "-"
            } else {
                &self.product
            },
            self.usage_page,
            self.usage,
            self.input_len,
            self.output_len,
            self.feature_len
        )
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn wide_string(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

unsafe fn read_path(buffer: &[u8]) -> String {
    let units = buffer.as_ptr().add(4) as *const u16;
    let mut len = 0usize;
    // The OS writes a NUL-terminated UTF-16 path into the buffer.
    while len < (buffer.len() - 4) / 2 {
        if *units.add(len) == 0 {
            break;
        }
        len += 1;
    }
    let slice = std::slice::from_raw_parts(units, len);
    String::from_utf16_lossy(slice)
}

/// One physical device key from an interface path: drop `&colNN` so the four
/// collections of one receiver collapse onto one identity.
pub fn device_key(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    let mut key = String::new();
    for part in lower.split('&') {
        if part.starts_with("col") {
            continue;
        }
        if !key.is_empty() {
            key.push('&');
        }
        key.push_str(part);
    }
    key
}

fn parse_vid_pid(path: &str) -> (u16, u16) {
    let lower = path.to_ascii_lowercase();
    let mut vid = 0u16;
    let mut pid = 0u16;
    for part in lower.split('&') {
        if let Some(rest) = part.split("vid_").nth(1) {
            if let Ok(value) = u16::from_str_radix(rest.get(..4).unwrap_or(""), 16) {
                vid = value;
            }
        }
        if let Some(rest) = part.split("pid_").nth(1) {
            if let Ok(value) = u16::from_str_radix(rest.get(..4).unwrap_or(""), 16) {
                pid = value;
            }
        }
    }
    (vid, pid)
}

/// Interface number from a composite HID path (`...&mi_03&...`), when present.
/// SteelSeries rows with 公开协议资料 `mi=3` use this so a vendor collection on
/// another interface is never queried by mistake.
pub fn interface_number(path: &str) -> Option<u8> {
    path.to_ascii_lowercase()
        .split('&')
        .find_map(|part| part.strip_prefix("mi_").and_then(|hex| u8::from_str_radix(hex, 16).ok()))
}

/// Every HID collection currently present.
pub fn list() -> Vec<DeviceInfo> {
    let mut devices = Vec::new();
    unsafe {
        let mut guid = GUID::from_u128(0);
        HidD_GetHidGuid(&mut guid);
        let set = SetupDiGetClassDevsW(
            &guid,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        );
        if set == INVALID_HANDLE {
            return devices;
        }
        let mut index = 0u32;
        loop {
            let mut data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                InterfaceClassGuid: guid,
                Flags: 0,
                Reserved: 0,
            };
            if SetupDiEnumDeviceInterfaces(set, std::ptr::null(), &guid, index, &mut data) == 0 {
                break;
            }
            index += 1;
            let mut required = 0u32;
            SetupDiGetDeviceInterfaceDetailW(
                set,
                &data,
                std::ptr::null_mut(),
                0,
                &mut required,
                std::ptr::null_mut(),
            );
            if required < 6 {
                continue;
            }
            let mut buffer = vec![0u8; required as usize + 16];
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            // 8 on x64 / 6 on x86 is the documented cbSize for the variable-length struct.
            *detail = SP_DEVICE_INTERFACE_DETAIL_DATA_W {
                cbSize: if cfg!(target_pointer_width = "64") { 8 } else { 6 },
                DevicePath: [0],
            };
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &data,
                detail,
                required,
                &mut required,
                std::ptr::null_mut(),
            ) == 0
            {
                continue;
            }
            let path = read_path(&buffer);
            if path.is_empty() {
                continue;
            }
            if let Some(info) = probe_path(&path) {
                devices.push(info);
            }
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    devices
}

/// Open a path just long enough to read its attributes, product string and caps.
unsafe fn report_ids(preparsed: isize, report_type: HIDP_REPORT_TYPE) -> Vec<u8> {
    let mut ids: Vec<u8> = Vec::new();
    let mut push = |id: u8| {
        if !ids.contains(&id) {
            ids.push(id);
        }
    };
    let mut value_count: u16 = 0;
    HidP_GetValueCaps(report_type, std::ptr::null_mut(), &mut value_count, preparsed);
    if value_count > 0 {
        let mut caps = vec![HIDP_VALUE_CAPS::default(); value_count as usize];
        let mut count = value_count;
        if HidP_GetValueCaps(report_type, caps.as_mut_ptr(), &mut count, preparsed)
            == HIDP_STATUS_SUCCESS
        {
            for cap in caps.iter().take(count as usize) {
                push(cap.ReportID);
            }
        }
    }
    let mut button_count: u16 = 0;
    HidP_GetButtonCaps(report_type, std::ptr::null_mut(), &mut button_count, preparsed);
    if button_count > 0 {
        let mut caps = vec![HIDP_BUTTON_CAPS::default(); button_count as usize];
        let mut count = button_count;
        if HidP_GetButtonCaps(report_type, caps.as_mut_ptr(), &mut count, preparsed)
            == HIDP_STATUS_SUCCESS
        {
            for cap in caps.iter().take(count as usize) {
                push(cap.ReportID);
            }
        }
    }
    ids.sort_unstable();
    ids
}

unsafe fn probe_path(path: &str) -> Option<DeviceInfo> {
    let target = wide(path);
    let mut handle = CreateFileW(
        target.as_ptr(),
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        std::ptr::null(),
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
        std::ptr::null_mut(),
    );
    // Some protected keyboard/mouse collections (Razer's Feature-only mouse
    // interface, for example) refuse GENERIC_READ even for metadata. They are
    // still enumerable, and their Feature mailbox works on a zero-access handle.
    // Dropping them here used to hide the whole device from the scanner and from
    // the AI adapter diagnostics ("no HID collection exposed").
    let mut zero_access_only = false;
    if handle == INVALID_HANDLE_VALUE {
        handle = CreateFileW(
            target.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        zero_access_only = handle != INVALID_HANDLE_VALUE;
    }
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut attributes = HIDD_ATTRIBUTES {
        Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
        VendorID: 0,
        ProductID: 0,
        VersionNumber: 0,
    };
    HidD_GetAttributes(handle, &mut attributes);
    let mut product = [0u16; 128];
    HidD_GetProductString(handle, product.as_mut_ptr() as *mut c_void, 256);

    let mut caps: HIDP_CAPS = std::mem::zeroed();
    // PHIDP_PREPARSED_DATA is an opaque isize the HID stack owns.
    let mut preparsed: isize = 0;
    let mut input_report_ids: Vec<u8> = Vec::new();
    let mut output_report_ids: Vec<u8> = Vec::new();
    if HidD_GetPreparsedData(handle, &mut preparsed) {
        HidP_GetCaps(preparsed, &mut caps);
        input_report_ids = report_ids(preparsed, HidP_Input);
        output_report_ids = report_ids(preparsed, HidP_Output);
        HidD_FreePreparsedData(preparsed);
    }

    // A zero-access collection is only useful to us when it exposes a Feature
    // mailbox (protected battery endpoints). Internal/virtual keyboard and mouse
    // collections that merely refuse GENERIC_READ are not user peripherals and
    // must not be advertised as wired-only devices in the generic fallback.
    if zero_access_only && caps.FeatureReportByteLength == 0 {
        CloseHandle(handle);
        return None;
    }
    CloseHandle(handle);

    let (vid, pid) = parse_vid_pid(path);
    Some(DeviceInfo {
        path: path.to_string(),
        key: device_key(path),
        vid: if attributes.VendorID != 0 {
            attributes.VendorID
        } else {
            vid
        },
        pid: if attributes.ProductID != 0 {
            attributes.ProductID
        } else {
            pid
        },
        product: wide_string(&product),
        usage_page: caps.UsagePage,
        usage: caps.Usage,
        input_len: caps.InputReportByteLength,
        output_len: caps.OutputReportByteLength,
        feature_len: caps.FeatureReportByteLength,
        input_report_ids,
        output_report_ids,
    })
}

struct Event(HANDLE);

impl Event {
    fn new() -> Result<Self, String> {
        let handle = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if handle.is_null() {
            return Err("E_HID: cannot create an event".to_string());
        }
        Ok(Event(handle))
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// An open HID collection. Drops close the handle.
pub struct Device {
    handle: HANDLE,
}

// The handle is a kernel object; using it from another thread is what the OS
// supports. No Rust-side aliasing is involved.
unsafe impl Send for Device {}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

fn open_with(path: &str, access: u32, share: u32) -> Result<Device, String> {
    let target = wide(path);
    let handle = unsafe {
        CreateFileW(
            target.as_ptr(),
            access,
            share,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!("E_HID: cannot open {}", short_path(path)));
    }
    Ok(Device { handle })
}

/// The last path segment only: logs never carry a full device path.
fn short_path(path: &str) -> String {
    path.rsplit('#').next().unwrap_or(path).to_string()
}

/// Open read+write first (a query write needs it), then read-only, then with no
/// access at all: a read-only handle still answers input reports on collections
/// whose output report we never need.
pub fn open(path: &str) -> Result<Device, String> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    if let Ok(device) = open_with(path, GENERIC_READ | GENERIC_WRITE, share) {
        return Ok(device);
    }
    if let Ok(device) = open_with(path, GENERIC_READ, share) {
        return Ok(device);
    }
    open_with(path, 0, share)
}

/// Open a read-only handle (GENERIC_READ only, no write access and no
/// zero-access fallback). Passive protocol readers use this so the OS itself
/// rejects any report write attempt.
pub fn open_read(path: &str) -> Result<Device, String> {
    open_with(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE)
}

/// Open for passive reads only: read-only access, with the zero-access
/// fallback needed by protected Feature-only collections. Unlike `open()`, this
/// never requests GENERIC_WRITE, so the OS itself rejects report writes.
pub fn open_passive(path: &str) -> Result<Device, String> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    match open_with(path, GENERIC_READ, share) {
        Ok(device) => Ok(device),
        Err(_) => open_with(path, 0, share),
    }
}

impl Device {
    fn wait(&self, event: &Event, overlapped: &mut OVERLAPPED, timeout_ms: u32) -> Result<u32, String> {
        let waited = unsafe { WaitForSingleObject(event.0, timeout_ms) };
        if waited != 0 {
            unsafe {
                CancelIoEx(self.handle, overlapped);
            }
            return Err("E_HID: the device did not answer".to_string());
        }
        let mut transferred = 0u32;
        let ok = unsafe { GetOverlappedResult(self.handle, overlapped, &mut transferred, 0) };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: report failed (os {code})"));
        }
        Ok(transferred)
    }

    /// Write one report. Byte 0 is the report id, as the collection declares it.
    pub fn write_report(&self, report: &[u8]) -> Result<(), String> {
        if report.is_empty() {
            return Err("E_HID: empty report".to_string());
        }
        let event = Event::new()?;
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                self.handle,
                report.as_ptr(),
                report.len() as u32,
                &mut written,
                &mut overlapped,
            )
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_IO_PENDING {
                return Err(format!("E_HID: write failed (os {code})"));
            }
            self.wait(&event, &mut overlapped, 500)?;
        }
        Ok(())
    }

    /// Read the next input report, waiting at most `timeout_ms`.
    pub fn read_report(&self, max_len: usize, timeout_ms: u32) -> Result<Vec<u8>, String> {
        let len = max_len.max(2);
        let event = Event::new()?;
        let mut buffer = vec![0u8; len];
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.0;
        let mut read = 0u32;
        let ok = unsafe {
            ReadFile(
                self.handle,
                buffer.as_mut_ptr(),
                len as u32,
                &mut read,
                &mut overlapped,
            )
        };
        if ok == 0 {
            let code = unsafe { GetLastError() };
            if code != ERROR_IO_PENDING {
                return Err(format!("E_HID: read failed (os {code})"));
            }
            read = self.wait(&event, &mut overlapped, timeout_ms)?;
        }
        buffer.truncate(read as usize);
        Ok(buffer)
    }

    /// The last input report without waiting for a new one, when the collection
    /// supports it.
    pub fn last_input_report(&self, len: usize) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0u8; len.max(2)];
        let ok = unsafe {
            HidD_GetInputReport(
                self.handle,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
            )
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: no input report (os {code})"));
        }
        Ok(buffer)
    }

    /// Ask for one specific numbered input report without waiting for a new
    /// push (HidD_GetInputReport control transfer, read-only). `report_id` is
    /// placed in byte 0, which is what the Rapoo GEN1_BA 0xBA reply and the R7
    /// status snapshot expect; the returned buffer keeps the report id.
    pub fn get_input_report(&self, report_id: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0u8; len.max(2)];
        buffer[0] = report_id;
        let ok = unsafe {
            HidD_GetInputReport(
                self.handle,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
            )
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: no input report (os {code})"));
        }
        Ok(buffer)
    }

    /// Send one feature report (byte 0 = report id). Used by adapter rules whose
    /// io is "feature": the rule sends one fixed query and reads one answer.
    pub fn set_feature(&self, report: &[u8]) -> Result<(), String> {
        let ok = unsafe {
            HidD_SetFeature(self.handle, report.as_ptr() as *const c_void, report.len() as u32)
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: set feature failed (os {code})"));
        }
        Ok(())
    }

    /// Send one output report through HidD_SetOutputReport (control transfer) as
    /// the fallback for devices that ignore WriteFile on their output collection.
    pub fn set_output_report(&self, report: &[u8]) -> Result<(), String> {
        let ok = unsafe {
            HidD_SetOutputReport(self.handle, report.as_ptr() as *const c_void, report.len() as u32)
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: set output report failed (os {code})"));
        }
        Ok(())
    }

    /// The raw Win32 handle, for the strength reader's value-cap queries inside
    /// this crate. Never exposed outside vov-hid.
    pub(crate) fn raw_handle(&self) -> HANDLE {
        self.handle
    }

    pub fn get_feature(&self, len: usize) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0u8; len.max(2)];
        let ok = unsafe {
            HidD_GetFeature(
                self.handle,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
            )
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: no feature report (os {code})"));
        }
        Ok(buffer)
    }

    /// Read one numbered feature report. HidD_GetFeature takes the report ID in
    /// the first buffer byte before the call; zeroing it would always ask for
    /// report 0 instead of the 0x11 report selected by the protocol.
    pub fn get_feature_id(&self, report_id: u8, len: usize) -> Result<Vec<u8>, String> {
        let mut buffer = vec![0u8; len.max(2)];
        buffer[0] = report_id;
        let ok = unsafe {
            HidD_GetFeature(
                self.handle,
                buffer.as_mut_ptr() as *mut c_void,
                buffer.len() as u32,
            )
        };
        if !ok {
            let code = unsafe { GetLastError() };
            return Err(format!("E_HID: no numbered feature report (os {code})"));
        }
        Ok(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_number_comes_from_the_mi_segment() {
        assert_eq!(interface_number("hid#vid_1038&pid_2244&mi_03&1234&0&0000"), Some(3));
        assert_eq!(interface_number("\\\\?\\hid#vid_0b05&pid_1ace&mi_02&38e7c7c5&0&0001"), Some(2));
        assert_eq!(interface_number("hid#vid_1038&pid_12e0&mi_0A&0000"), Some(10));
        assert_eq!(interface_number("hid#vid_1038&pid_12e0&col01#7&0000"), None);
        assert_eq!(interface_number("hid#vid_1038&pid_2244&mi_ff&x"), Some(0xFF));
        assert_eq!(interface_number(""), None);
    }
}
