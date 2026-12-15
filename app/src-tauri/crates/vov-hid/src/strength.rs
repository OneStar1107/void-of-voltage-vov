//! Standard HID Battery Strength reader.
//!
//! A HID collection can declare the Generic Device Controls field
//! 0x0006/0x0020 (Battery Strength) as an input value. This module asks the HID
//! stack for the value caps, reads the most recent input report without
//! blocking, and normalises the value through the tested
//! \`hid_battery::from_strength_value\` helper. It never writes to the device.
//!
//! This is a different path from the vendor protocol drivers: it works for
//! keyboards, mice, headsets and gamepads whose firmware implements the
//! standard usage, including devices no brand table could name.

use std::ffi::c_void;

use vov_core::protocols::hid_battery::{
    from_strength_value, USAGE_BATTERY_STRENGTH, USAGE_PAGE_GENERIC_DEVICE_CONTROLS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetInputReport, HidD_GetPreparsedData, HidP_GetCaps,
    HidP_GetUsageValue, HidP_GetValueCaps, HidP_Input, HIDP_CAPS, HIDP_STATUS_SUCCESS,
    HIDP_VALUE_CAPS,
};

use crate::hid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strength {
    pub battery: u8,
    pub report_id: u8,
    pub note: String,
}

/// Read the Battery Strength field of one collection, if it has one.
/// \`Ok(None)\` = the collection does not declare the standard field.
pub fn read(info: &hid::DeviceInfo) -> Result<Option<Strength>, String> {
    if info.input_len == 0 {
        return Ok(None);
    }
    let device = hid::open(&info.path)?;
    let handle = device.raw_handle();
    unsafe {
        let mut preparsed: isize = 0;
        if !HidD_GetPreparsedData(handle, &mut preparsed) {
            return Ok(None);
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        if HidP_GetCaps(preparsed, &mut caps) != HIDP_STATUS_SUCCESS {
            HidD_FreePreparsedData(preparsed);
            return Ok(None);
        }
        let mut found: Option<Strength> = None;
        if caps.NumberInputValueCaps > 0 {
            let mut values = vec![HIDP_VALUE_CAPS::default(); caps.NumberInputValueCaps as usize];
            let mut count = caps.NumberInputValueCaps;
            let status =
                HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, preparsed);
            if status == HIDP_STATUS_SUCCESS {
                for value in values.iter().take(count as usize) {
                    if value.UsagePage != USAGE_PAGE_GENERIC_DEVICE_CONTROLS {
                        continue;
                    }
                    let is_battery = if value.IsRange {
                        let range = value.Anonymous.Range;
                        range.UsageMin <= USAGE_BATTERY_STRENGTH
                            && USAGE_BATTERY_STRENGTH <= range.UsageMax
                    } else {
                        value.Anonymous.NotRange.Usage == USAGE_BATTERY_STRENGTH
                    };
                    if !is_battery {
                        continue;
                    }
                    let total = caps.InputReportByteLength as usize;
                    if total == 0 || total > 4096 {
                        continue;
                    }
                    let mut buffer = vec![0u8; total];
                    if value.ReportID != 0 {
                        buffer[0] = value.ReportID;
                    }
                    let ok = HidD_GetInputReport(
                        handle,
                        buffer.as_mut_ptr() as *mut c_void,
                        buffer.len() as u32,
                    );
                    if !ok {
                        continue;
                    }
                    let payload: &[u8] = if value.ReportID == 0 {
                        &buffer[..]
                    } else {
                        &buffer[1..]
                    };
                    let mut raw: u32 = 0;
                    let status = HidP_GetUsageValue(
                        HidP_Input,
                        USAGE_PAGE_GENERIC_DEVICE_CONTROLS,
                        value.LinkCollection,
                        USAGE_BATTERY_STRENGTH,
                        &mut raw,
                        preparsed,
                        payload.as_ptr() as *const _,
                        payload.len() as u32,
                    );
                    if status != HIDP_STATUS_SUCCESS {
                        continue;
                    }
                    if let Ok(reading) =
                        from_strength_value(raw as u64, value.BitSize, value.LogicalMax as i64)
                    {
                        found = Some(Strength {
                            battery: reading.battery,
                            report_id: value.ReportID,
                            note: reading.note,
                        });
                        break;
                    }
                }
            }
        }
        HidD_FreePreparsedData(preparsed);
        Ok(found)
    }
}
