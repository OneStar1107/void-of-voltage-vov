use crate::error::VovError;
use crate::i18n::I18n;
use crate::model::{Device, DeviceState, HistoryPoint, Lang, Remaining};
use crate::prefs::Prefs;
use crate::samples::Sample;

pub const MAX_TASKBAR_SLOTS: usize = 6;
pub const LOG_CAP: usize = 200;
pub const NOTIFICATION_CAP: usize = 8;
pub const UNKNOWN_PERCENT: &str = "\u{2014}";

/// PRD 7.1: unknown -> connecting -> asleep -> charging -> full -> low -> ok.
///
/// `Connecting` comes first because it is the only state that says "do not
/// trust the number you are about to draw": the device stopped answering a
/// moment ago and the link is being rebuilt. A device that is asleep but has no
/// reading is Unknown, not Asleep.
pub fn state_of(device: &Device, low_threshold: i32) -> DeviceState {
    if device.connecting {
        return DeviceState::Connecting;
    }
    if device.wired_only && device.battery.is_none() && !device.asleep {
        return DeviceState::Wired;
    }
    let Some(battery) = device.battery else {
        return DeviceState::Unknown;
    };
    if device.asleep {
        return DeviceState::Asleep;
    }
    if device.charging {
        return DeviceState::Charging;
    }
    if battery >= 100 {
        return DeviceState::Full;
    }
    if battery <= low_threshold {
        return DeviceState::Low;
    }
    DeviceState::Ok
}

/// No percent sign: the UI owns the unit. null renders as an em dash and can
/// never become "0".
pub fn fmt_pct(device: &Device) -> String {
    match device.battery {
        Some(battery) => battery.to_string(),
        None => UNKNOWN_PERCENT.to_string(),
    }
}

pub fn remaining(device: &Device) -> Option<Remaining> {
    let battery = device.battery?;
    if device.asleep {
        return None;
    }
    if device.charging {
        let minutes = (((100 - battery) as f64) / 12.0 * 60.0).round().max(0.0) as i64;
        return Some(Remaining {
            charging: true,
            minutes,
        });
    }
    let rate = if device.drain > 0.0 {
        device.drain
    } else {
        2.0
    };
    let minutes = (battery as f64 / rate * 60.0).round().max(0.0) as i64;
    Some(Remaining {
        charging: false,
        minutes,
    })
}

pub fn remain_text(i18n: &I18n, lang: Lang, device: &Device) -> Result<String, VovError> {
    let Some(rest) = remaining(device) else {
        return Ok(String::new());
    };
    if rest.charging {
        let minutes = rest.minutes.to_string();
        return i18n.t(lang, "toFull", &[("m", minutes.as_str())]);
    }
    remain_text_minutes(i18n, lang, rest.minutes)
}

/// The "N days H hours left" sentence for a minute count.
///
/// Split out because the runtime forecast may come from the learned curve
/// instead of [remaining]'s table value; the copy contract is the same either
/// way, and keeping one formatter means the panel, the stats page and the
/// tooltip can never word the same estimate differently.
pub fn remain_text_minutes(
    i18n: &I18n,
    lang: Lang,
    minutes: i64,
) -> Result<String, VovError> {
    let minutes = minutes.max(0);
    let days = minutes / 1440;
    let hours = (minutes % 1440) / 60;
    if days >= 1 {
        let d = days.to_string();
        let h = hours.to_string();
        return i18n.t(lang, "remainDays", &[("d", d.as_str()), ("h", h.as_str())]);
    }
    let h = hours.max(1).to_string();
    i18n.t(lang, "remainHours", &[("h", h.as_str())])
}

pub fn parse_hhmm(value: &str) -> Option<u32> {
    let (hour, minute) = value.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 {
        return None;
    }
    let hour: u32 = hour.parse().ok()?;
    let minute: u32 = minute.parse().ok()?;
    if hour > 23 || minute > 59 {
        return None;
    }
    Some(hour * 60 + minute)
}

/// Quiet hours support windows that cross midnight (for example 23:00 -> 08:00).
pub fn in_dnd(prefs: &Prefs, minutes_of_day: u32) -> bool {
    if !prefs.dnd_enabled {
        return false;
    }
    let start = parse_hhmm(&prefs.dnd_from).unwrap_or(0);
    let end = parse_hhmm(&prefs.dnd_to).unwrap_or(0);
    let now = minutes_of_day % 1440;
    if start <= end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

pub fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Format a UTC millisecond timestamp as local HH:MM. The caller supplies the
/// current UTC offset in minutes (the shell reads it from the OS; tests pass 0),
/// so the domain crate has no platform/timezone dependency.
pub fn format_hhmm(timestamp_ms: i64, utc_offset_minutes: i32) -> String {
    let local_seconds =
        timestamp_ms.div_euclid(1000) + (utc_offset_minutes as i64).saturating_mul(60);
    let seconds_of_day = local_seconds.rem_euclid(86_400);
    format!(
        "{:02}:{:02}",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60
    )
}

pub fn minutes_of_day(timestamp_ms: i64, utc_offset_minutes: i32) -> u32 {
    let local_seconds =
        timestamp_ms.div_euclid(1000) + (utc_offset_minutes as i64).saturating_mul(60);
    (local_seconds.rem_euclid(86_400) / 60) as u32
}

/// The real curve for one device, built only from measurements that happened.
///
/// This replaced a seeded LCG that drew a plausible 14-day series from the
/// device id: fake data, which the project's hard rules forbid and which would
/// have made the trend meaningless. Now:
///
/// * fewer than two samples returns an empty series, and the UI shows "not
///   enough data yet" instead of a line nobody measured;
/// * up to `points` buckets are cut from the newest samples, and each bucket
///   reports its **newest measured** value (never an average of invented ones);
/// * `day` is the age of that bucket in whole days, so a ring that only covers
///   the last hour honestly reports one bucket at day 0.
pub fn history(samples: &[Sample], points: usize) -> Vec<HistoryPoint> {
    let points = if points == 0 { 14 } else { points };
    if samples.len() < 2 || points == 0 {
        return Vec::new();
    }
    let newest = match samples.last() {
        Some(sample) => sample.t_ms,
        None => return Vec::new(),
    };
    let mut out = Vec::with_capacity(points.min(samples.len()));
    // Fewer samples than buckets: report each one, oldest first.
    let buckets = points.min(samples.len());
    for bucket in 0..buckets {
        let start = bucket * samples.len() / buckets;
        let end = (((bucket + 1) * samples.len() / buckets).max(start + 1)).min(samples.len());
        let bucket = &samples[start..end];
        let Some(sample) = bucket.last() else {
            continue;
        };
        // The range inside the bucket, so even the hour-wide fallback can show a
        // charge and a discharge as a band instead of one dead number.
        let low = bucket.iter().map(|item| item.level).min();
        let high = bucket.iter().map(|item| item.level).max();
        out.push(HistoryPoint {
            day: (newest.saturating_sub(sample.t_ms) / 86_400_000) as i64,
            value: i32::from(sample.level),
            min: low.map(i32::from).unwrap_or(i32::from(sample.level)),
            max: high.map(i32::from).unwrap_or(i32::from(sample.level)),
            samples: u32::try_from(end - start).unwrap_or(0),
        });
    }
    out
}
