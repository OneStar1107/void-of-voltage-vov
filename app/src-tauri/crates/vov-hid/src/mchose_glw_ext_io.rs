//! Live read-only queries for the MCHOSE GLW extension models (G75 V2, K99 V3, K87S).
//!
//! Byte layouts and admission gates live in
//! `vov_core::protocols::mchose_glw_ext`.

use std::time::{Duration, Instant};

use vov_core::protocols::mchose_glw_ext::{self, Model, Row};
use vov_core::protocols::Reading;

use crate::hid;

const READ_WINDOW_MS: u64 = 1_000;

fn exchange(
    device: &hid::Device,
    info: &hid::DeviceInfo,
    row: &Row,
    input_id: u8,
    command: u8,
    offset: u16,
    length: u8,
    deadline: Instant,
) -> Result<Vec<u8>, String> {
    let frame = mchose_glw_ext::request(command, offset, length)
        .map_err(|error| format!("E_MCHOSE_GLW_EXT: {}", error.text()))?;
    device.write_report(&frame)?;
    let mut last = "no reply".to_string();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let step = left.as_millis().clamp(20, 140) as u32;
        match device.read_report(65, step) {
            Ok(reply) => {
                let parsed = match row.model {
                    Model::K87S => mchose_glw_ext::parse_k87s_reply(
                        &reply, input_id, command, offset, length,
                    )
                    .map(|data| data.to_vec()),
                    _ => mchose_glw_ext::parse_func_reply(&reply, input_id)
                        .map(|payload| payload.to_vec()),
                };
                match parsed {
                    Ok(data) => return Ok(data),
                    Err(error) => last = error.text(),
                }
            }
            Err(error) => last = error,
        }
    }
    Err(format!(
        "E_MCHOSE_GLW_EXT: {} command {command:02X} offset {offset} length {length} got no valid reply: {last}",
        row.name
    ))
}

pub fn query(info: &hid::DeviceInfo) -> Result<Reading, String> {
    let Some(row) = mchose_glw_ext::row_for(
        info.vid, info.pid, info.usage_page, info.usage, &info.product,
    ) else {
        return Err("E_MCHOSE_GLW_EXT: not an allowlisted MCHOSE G75 V2 / K99 V3 / K87S collection".to_string());
    };
    if !mchose_glw_ext::is_candidate(
        row,
        info.input_len,
        info.output_len,
        info.feature_len,
        &info.input_report_ids,
        &info.output_report_ids,
        &info.path,
    ) {
        return Err(format!(
            "E_MCHOSE_GLW_EXT: {} failed exact descriptor/capacity/interface gate",
            row.name
        ));
    }
    let input_id = info.input_report_ids.first().copied().unwrap_or(0);
    let device = hid::open(&info.path)?;
    let deadline = Instant::now() + Duration::from_millis(READ_WINDOW_MS);
    match row.model {
        Model::G75V2 | Model::K99V3 => {
            let payload = exchange(
                &device, info, row, input_id, mchose_glw_ext::CMD_CONFIG, 0, mchose_glw_ext::CONFIG_LEN, deadline,
            )?;
            mchose_glw_ext::parse_func_battery(&payload, row.model)
                .map_err(|error| format!("E_MCHOSE_GLW_EXT: {}", error.text()))
        }
        Model::K87S => {
            let base = exchange(
                &device, info, row, input_id, mchose_glw_ext::CMD_BASE, 0, mchose_glw_ext::BASE_LEN, deadline,
            )?;
            let profile = mchose_glw_ext::k87s_active_profile(&base)
                .map_err(|error| format!("E_MCHOSE_GLW_EXT: {}", error.text()))?;
            let offset = u16::from(profile) * mchose_glw_ext::PROFILE_STRIDE;
            let mut config = exchange(
                &device, info, row, input_id, mchose_glw_ext::CMD_CONFIG, offset, mchose_glw_ext::CONFIG_LEN, deadline,
            )?;
            let tail = exchange(
                &device, info, row, input_id, mchose_glw_ext::CMD_CONFIG,
                offset + u16::from(mchose_glw_ext::CONFIG_LEN), mchose_glw_ext::TAIL_LEN, deadline,
            )?;
            config.extend_from_slice(&tail);
            mchose_glw_ext::parse_k87s_battery(&config)
                .map_err(|error| format!("E_MCHOSE_GLW_EXT: {}", error.text()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::DeviceInfo;

    fn info(product: &str, input: u16, output: u16, feature: u16, ids: &[u8], path: &str) -> DeviceInfo {
        DeviceInfo {
            path: path.to_string(),
            key: "group-a".to_string(),
            vid: mchose_glw_ext::VID,
            pid: mchose_glw_ext::PID,
            product: product.to_string(),
            usage_page: mchose_glw_ext::PAGE,
            usage: mchose_glw_ext::USAGE,
            input_len: input,
            output_len: output,
            feature_len: feature,
            input_report_ids: ids.to_vec(),
            output_report_ids: vec![0],
        }
    }

    #[test]
    fn wrong_product_capacities_ids_interface_or_feature_are_refused_before_io() {
        let k99_path = r"\\?\hid#vid_3837&pid_3033&mi_01&col01#a";
        for bad in [
            info("MCHOSE G87 V2 2.4G", 65, 65, 0, &[0], k99_path),
            info("MCHOSE K99 V3 2.4G", 64, 65, 0, &[0], k99_path),
            info("MCHOSE K99 V3 2.4G", 65, 65, 1, &[0], k99_path),
            info("MCHOSE K99 V3 2.4G", 65, 65, 0, &[1], k99_path),
            info("MCHOSE K99 V3 2.4G", 65, 65, 0, &[0], r"\\?\hid#vid_3837&pid_3033&mi_00&col01#a"),
            info("MCHOSE G75 V2 2.4G", 65, 65, 0, &[1], k99_path),
            info("MCHOSE G75 V2 2.4G", 65, 65, 64, &[0], k99_path),
            info("MCHOSE K87S 2.4G", 65, 65, 0, &[], k99_path),
        ] {
            let error = query(&bad).unwrap_err();
            assert!(error.starts_with("E_MCHOSE_GLW_EXT:"), "{error}");
            assert!(!error.contains("E_HID"), "guard must refuse before opening: {error}");
        }
    }
}