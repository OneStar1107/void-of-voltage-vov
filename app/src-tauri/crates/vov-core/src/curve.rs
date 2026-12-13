//! Learned discharge pace for every device.
//!
//! The charge side of the model lives in [crate::charge]. This module is its
//! mirror: a pack's runtime is measured the only way a read-only tool can
//! measure it — two real levels, the wall-clock gap between them, and no power
//! in between.
//!
//! # Why not one global number
//!
//! The shipped table guessed 2 %/h for everything. A headset at 80 % that dies
//! in two hours and a mouse at 80 % that lasts a week are the same row to that
//! number. Every device now learns its own pace from its own drops, and the
//! number only gets more specific as the owner keeps using it.
//!
//! # What the evidence is worth
//!
//! A drop is only a measurement when the device really spoke twice and the
//! window is wide enough that one percent of rounding noise cannot dominate
//! (`MIN_MINUTES`). Short gaps are ignored rather than blended in; a session
//! that crosses a charger is never discharge evidence at all (the store knows
//! the power history and passes `stayed_off_power`).

/// Shortest window that can carry a discharge measurement.
pub const MIN_MINUTES: f64 = 20.0;

/// Plausible pace bounds in percent per hour. Below is "practically idle",
/// above is a broken sample (a ten-percent drop in twenty minutes on a headset
/// that lasts days would otherwise poison the estimate forever).
pub const MIN_RATE: f64 = 0.05;
pub const MAX_RATE: f64 = 120.0;

/// Percent per hour from one measured drop, or None when the window proves
/// nothing.
pub fn drain_per_hour(from: i32, to: i32, minutes: f64) -> Option<f64> {
    if from <= to || !minutes.is_finite() || minutes < MIN_MINUTES {
        return None;
    }
    let rate = f64::from(from - to) / (minutes / 60.0);
    if (MIN_RATE..=MAX_RATE).contains(&rate) {
        Some(rate)
    } else {
        None
    }
}

/// Blend a new measurement into the stored pace.
///
/// Four parts old, one part new: normal use is a long chain of short drops, and
/// one unusual session (a long idle afternoon, a game that drains fast) must
/// nudge the number, not replace it.
pub fn blend_drain(stored: f64, learned: f64) -> f64 {
    let learned = learned.clamp(MIN_RATE, MAX_RATE);
    if !stored.is_finite() || stored <= 0.0 {
        return learned;
    }
    (stored * 0.8 + learned * 0.2).clamp(MIN_RATE, MAX_RATE)
}

/// Minutes a measured level is expected to last at `rate` percent per hour.
pub fn minutes_left(level: i32, rate: f64) -> i64 {
    let rate = if rate.is_finite() && rate > 0.0 {
        rate.clamp(MIN_RATE, MAX_RATE)
    } else {
        2.0
    };
    (f64::from(level.clamp(0, 100)) / rate * 60.0).round().max(0.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_over_a_wide_window_is_a_rate() {
        // 80 -> 70 over 10 hours is 1 %/h.
        let rate = drain_per_hour(80, 70, 600.0).expect("a rate");
        assert!((rate - 1.0).abs() < 1e-9, "{rate}");
        // 80 -> 76 over 2 hours is 2 %/h.
        let rate = drain_per_hour(80, 76, 120.0).expect("a rate");
        assert!((rate - 2.0).abs() < 1e-9, "{rate}");
    }

    #[test]
    fn a_narrow_window_proves_nothing() {
        // Rounding alone moves a percent in ten minutes; that is noise.
        assert_eq!(drain_per_hour(80, 79, 10.0), None);
        assert_eq!(drain_per_hour(80, 80, 600.0), None);
        assert_eq!(drain_per_hour(70, 80, 600.0), None);
    }

    #[test]
    fn an_impossible_sample_is_rejected_instead_of_poisoning_the_row() {
        // 90 -> 10 in 20 minutes would be 240 %/h.
        assert_eq!(drain_per_hour(90, 10, 20.0), None);
    }

    #[test]
    fn blending_needs_many_samples_to_move_far() {
        let once = blend_drain(2.0, 10.0);
        assert!(once > 2.0 && once < 4.0, "{once}");
        let learned_from_nothing = blend_drain(0.0, 3.5);
        assert!((learned_from_nothing - 3.5).abs() < 1e-9);
        // Garbage still lands inside the plausible band.
        assert_eq!(blend_drain(0.0, -5.0), MIN_RATE);
        assert_eq!(blend_drain(0.0, 1e9), MAX_RATE);
    }

    #[test]
    fn a_full_pack_at_two_percent_an_hour_lasts_fifty_hours() {
        assert_eq!(minutes_left(100, 2.0), 3000);
        assert_eq!(minutes_left(0, 2.0), 0);
    }
}
