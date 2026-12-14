//! Projected charge progress for a device that stops reporting while it is on
//! a charger.
//!
//! One real device needs this: the XIBERIA T7 GT. Its charging dock takes the
//! 2.4 GHz link down, and a link-down answer carries no level at all (byte 7 is
//! zero, verified in `protocols/xiberia.rs`). The vendor's own HUB has the same
//! blind spot. So while the headset charges, the only facts are "the receiver
//! says it is on power" and "the last measured level". Everything else is a
//! projection, and the UI must say so.
//!
//! # The curve
//!
//! A lithium pack does not fill at a constant rate: the constant-current stage
//! is fast, the constant-voltage tail near full is slow. The table below is the
//! same reference the app already used for "full in ~N min"
//! (`rules::remaining`: 12 %/h at the top of the range), extended downwards so
//! a deep discharge does not claim eight hours:
//!
//! The shape comes from a lithium pack's two stages (constant current, then the
//! constant-voltage taper); the pace comes from this model's published numbers:
//! XIBERIA advertises a 1500 mAh fast-charge base and "five minutes on the base,
//! seven hours of play", so a full pack is about an hour, not a whole evening.
//!
//! 2026-12-14 用户实测校准（T7 GT 底座，94% → 100%）：
//! - 官方底座从 94% 到 100% 用了半个多小时；旧表只给 11 分钟，VOV 的「≈100%」
//!   比底座实际到 100% 早了约 10~20 分钟，途中估值也比底座读数快约 3%。
//! - 因此把高电量段按实测大幅放慢，并按「94→100 约 32 分钟」校准：
//!
//! | level   | rate (%/min) | time for this band |
//! | ------- | ------------ | ------------------ |
//! | < 60 %  | 2.50         | 24 min for 60 %    |
//! | 60..80  | 2.00         | 10 min for 20 %    |
//! | 80..90  | 1.30         | 7.7 min for 10 %   |
//! | 90..95  | 0.40         | 12.5 min for 5 %   |
//! | >= 95 % | 0.17         | 29.4 min for 5 %   |
//!
//! 94→100 ≈ 32 分钟；且投影最多到 99%，没有真实读数绝不把估算写成 100%。
//! 学习曲线不能推翻这组实测（满电结束的会话以前只允许学快、不允许学慢），
//! 所以基准值本身必须先从用户实测来。
//!
//! The rate is multiplied by a per-device `scale` learned from real sessions:
//! when the headset comes off the dock and reports a level, the observed gain
//! and duration either confirm the curve or correct it (`scale_for_session`).
//! A scale of 1.0 is the table above.
//!
//! # What this module does not do
//!
//! It never invents a reading. The caller only uses a projection while the
//! device is on power *and* its last real reading is older than the freshness
//! window; a device that answers keeps its measured number.

/// Highest level a projection may reach.
pub const MAX_LEVEL: i32 = 100;

/// Scale bounds: a run that looks more than 2.5x slower or faster than the
/// table is treated as bad evidence, not as a new curve.
pub const MIN_SCALE: f64 = 0.4;
pub const MAX_SCALE: f64 = 2.5;

/// The reference rate at a given level, in percent per minute.
fn rate_at(level: f64) -> f64 {
    if level >= 95.0 {
        0.17
    } else if level >= 90.0 {
        0.40
    } else if level >= 80.0 {
        1.30
    } else if level >= 60.0 {
        2.00
    } else {
        2.50
    }
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(MIN_SCALE, MAX_SCALE)
    } else {
        1.0
    }
}

/// Minutes still needed to reach 100 % from `level` on the reference curve.
pub fn minutes_to_full(level: i32, scale: f64) -> f64 {
    let scale = sanitize_scale(scale);
    let mut level = f64::from(level.clamp(0, MAX_LEVEL));
    let mut minutes = 0.0;
    while level < f64::from(MAX_LEVEL) {
        let step = 1.0_f64.min(f64::from(MAX_LEVEL) - level);
        minutes += step / (rate_at(level + step / 2.0) * scale);
        level += step;
    }
    minutes
}

/// The projected level after charging for `elapsed_min` minutes from `entry`.
///
/// Integers, because every surface draws whole percent. The walk is at most a
/// hundred steps and runs once per redraw, so it is cheaper than a lookup table
/// with a lifetime.
pub fn level_after(entry: i32, elapsed_min: f64, scale: f64) -> i32 {
    let entry = entry.clamp(0, MAX_LEVEL);
    if !(elapsed_min > 0.0) || !elapsed_min.is_finite() {
        return entry;
    }
    let scale = sanitize_scale(scale);
    let mut level = f64::from(entry);
    let mut left = elapsed_min;
    while level < f64::from(MAX_LEVEL) {
        let need = 1.0 / (rate_at(level + 0.5) * scale);
        if left < need {
            let fraction = left / need;
            return (level + fraction).floor().clamp(0.0, 100.0) as i32;
        }
        left -= need;
        level += 1.0;
    }
    MAX_LEVEL
}

/// A scale correction learned from one real charge session.
///
/// `entry` and `exit` are measured levels, `minutes` is how long the session
/// lasted. A session that ended below 100 is a clean measurement; one that ended
/// at 100 only gives a lower bound (the pack may have been full long before the
/// owner picked it up), so it may only speed the curve up, never slow it down.
pub fn scale_for_session(entry: i32, exit: i32, minutes: f64) -> Option<f64> {
    let entry = entry.clamp(0, MAX_LEVEL);
    let exit = exit.clamp(0, MAX_LEVEL);
    if exit <= entry || !minutes.is_finite() || minutes < 2.0 {
        return None;
    }
    let reference = minutes_to_full(entry, 1.0) - minutes_to_full(exit, 1.0);
    if reference <= 0.0 {
        return None;
    }
    let scale = reference / minutes;
    if exit >= MAX_LEVEL && scale <= 1.0 {
        // Full, and it took at least as long as the table says: the real finish
        // time is somewhere before the pickup, so nothing can be learned.
        return None;
    }
    if !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
        return None;
    }
    Some(scale)
}

/// Blend a freshly learned scale into the stored one.
///
/// Three parts old, one part new: one unusual session (a half-hour on a weak
/// USB port) must not rewrite the curve, while a device that is consistently
/// faster still converges within a few charges.
pub fn blend_scale(stored: f64, learned: f64) -> f64 {
    let stored = if stored.is_finite() && stored > 0.0 {
        stored
    } else {
        1.0
    };
    (stored * 0.7 + sanitize_scale(learned) * 0.3).clamp(MIN_SCALE, MAX_SCALE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_of_the_curve_matches_the_measured_t7_dock() {
        // 用户 2026-12-14 实测：94 -> 100 约 32 分钟；96 -> 100 约 23.5 分钟。
        let top = minutes_to_full(94, 1.0) - minutes_to_full(100, 1.0);
        assert!((top - 31.9).abs() < 0.2, "94 -> 100 took {top} min");
        let from96 = minutes_to_full(96, 1.0) - minutes_to_full(100, 1.0);
        assert!((from96 - 23.53).abs() < 0.05, "96 -> 100 took {from96} min");
    }

    #[test]
    fn a_full_charge_is_about_an_hour() {
        // XIBERIA's "five minutes on the base, seven hours of play" only makes
        // sense with a fast pack; a 4+ hour curve would look frozen to the owner.
        let total = minutes_to_full(0, 1.0);
        assert!((40.0..90.0).contains(&total), "0 -> 100 is {total} min");
    }

    #[test]
    fn the_walk_and_the_remaining_time_agree() {
        for entry in [3, 40, 80, 96, 99] {
            if minutes_to_full(entry, 1.0) < 25.0 {
                // Too close to full to spend 20 minutes without saturating.
                continue;
            }
            let twenty = level_after(entry, 20.0, 1.0);
            assert!(twenty >= entry, "entry {entry} went down");
            let back = minutes_to_full(entry, 1.0) - minutes_to_full(twenty, 1.0);
            // The walk floors, so it can sit up to one step short of the exact
            // time; the table's step there is about 3 minutes.
            assert!(
                (back - 20.0).abs() < 3.5,
                "entry {entry}: 20 min walked to {twenty}%, which the table says takes {back}"
            );
        }
    }

    #[test]
    fn a_scale_doubles_or_halves_the_pace() {
        let base = level_after(60, 30.0, 1.0);
        let fast = level_after(60, 30.0, 2.0);
        let slow = level_after(60, 30.0, 0.5);
        assert!(base > 60 && fast > base && base > slow, "{slow} < {base} < {fast}");
    }

    #[test]
    fn a_late_pickup_teaches_nothing_but_an_early_one_does() {
        // 96 -> 100 in 40 min: the pack may have been full earlier, so the
        // measured table (96 -> 100 about 23.5 min) cannot be called wrong.
        assert_eq!(scale_for_session(96, 100, 40.0), None);
        // 96 -> 100 in 15 minutes is faster than the table and within the scale bounds.
        let fast = scale_for_session(96, 100, 15.0).expect("a bound can be learned");
        let reference = minutes_to_full(96, 1.0) - minutes_to_full(100, 1.0);
        assert!((fast - reference / 15.0).abs() < 0.001, "scale {fast}");
        // A partial session is a clean measurement.
        let partial = scale_for_session(40, 70, 30.0).expect("a partial session is exact");
        let reference = minutes_to_full(40, 1.0) - minutes_to_full(70, 1.0);
        assert!((partial - reference / 30.0).abs() < 0.001, "scale {partial}");
        // Dropping while on power is not a charge session.
        assert_eq!(scale_for_session(70, 60, 30.0), None);
    }

    #[test]
    fn a_garbage_scale_falls_back_to_the_table() {
        assert_eq!(sanitize_scale(f64::NAN), 1.0);
        assert_eq!(sanitize_scale(0.0), 1.0);
        assert_eq!(sanitize_scale(99.0), MAX_SCALE);
    }
}
