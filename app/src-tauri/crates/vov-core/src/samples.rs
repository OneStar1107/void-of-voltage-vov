//! Real sampling: one fixed ring per device, and a trend that refuses to guess.
//!
//! This module exists because the old `rules::history` invented its curve from a
//! seeded random walk (`docs/charging-detection.md` §1.4). A number the app never
//! measured is fake data, which the project's hard rules forbid, so the curve now
//! comes from readings that actually happened and an empty ring means "not enough
//! data yet" instead of a plausible-looking line.
//!
//! Everything here is a pure value type: no clock, no IO, no globals. Time is a
//! parameter, so the trend and the ring are testable without a device.

use serde::{Deserialize, Serialize};

/// One measured level, at the millisecond it was measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub t_ms: u64,
    pub level: u8,
}

/// How many samples one device keeps. 120 points at the 30 s refresh cadence is
/// one hour of real history; older points fall off the front.
pub const CAPACITY: usize = 120;

/// A trend is only allowed to look at this much of the newest history.
pub const WINDOW_MS: u64 = 30 * 60 * 1_000;

/// Two points at the ends of a window are not a trend: the ring must cover at
/// least this long before it may answer.
pub const MIN_SPAN_MS: u64 = 2 * 60 * 1_000;

/// How far the level has to move before it counts as movement at all, in percent
/// points. A 1 % wobble is noise on every battery gauge here.
pub const MIN_STEP: i32 = 2;

/// At least this many samples inside the window.
pub const MIN_POINTS: usize = 3;

/// The direction a level is moving.
///
/// `Unknown` is not an error: it is the honest answer when there is not enough
/// recent history, and it is the only possible answer at 100 %, where a reading
/// has no room to rise and a flat line therefore proves nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trend {
    Ascending,
    Flat,
    Falling,
    Unknown,
}

impl Trend {
    pub fn as_str(self) -> &'static str {
        match self {
            Trend::Ascending => "ascending",
            Trend::Flat => "flat",
            Trend::Falling => "falling",
            Trend::Unknown => "unknown",
        }
    }
}

/// The fixed-capacity ring of one device's real readings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Samples {
    points: Vec<Sample>,
}

impl Samples {
    pub fn with_capacity() -> Self {
        Self {
            points: Vec::with_capacity(CAPACITY),
        }
    }

    /// Append one reading, dropping the oldest once the ring is full.
    pub fn push(&mut self, t_ms: u64, level: u8) {
        // A sample that arrives sooner than the same second cannot add
        // information, and a backwards clock must not reorder the ring.
        if let Some(last) = self.points.last() {
            if t_ms < last.t_ms {
                return;
            }
            if t_ms == last.t_ms {
                self.points.pop();
            }
        }
        self.points.push(Sample {
            t_ms,
            level: level.min(100),
        });
        if self.points.len() > CAPACITY {
            let drop = self.points.len() - CAPACITY;
            self.points.drain(0..drop);
        }
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn as_slice(&self) -> &[Sample] {
        &self.points
    }

    pub fn last(&self) -> Option<Sample> {
        self.points.last().copied()
    }

    /// The trend of this ring, using only the newest [WINDOW_MS].
    pub fn trend(&self) -> Trend {
        trend(&self.points)
    }

    /// Drop one device's history, for a row the user forgot.
    pub fn clear(&mut self) {
        self.points.clear();
    }
}

/// The direction the levels moved, or [Trend::Unknown] when that cannot be said.
///
/// Rules, in order:
/// * fewer than [MIN_POINTS] samples inside the newest [WINDOW_MS] -> `Unknown`;
/// * the window's span shorter than [MIN_SPAN_MS] -> `Unknown`;
/// * newest level at 100 % -> `Unknown`. A pack that is full cannot show a rise,
///   so a flat line there is not evidence of anything (this is the one place the
///   doc insists on "cannot tell" over "flat");
/// * movement of at least [MIN_STEP] points up -> `Ascending`, down -> `Falling`;
/// * anything smaller -> `Flat`.
pub fn trend(samples: &[Sample]) -> Trend {
    let Some(last) = samples.last() else {
        return Trend::Unknown;
    };
    let window_start = last.t_ms.saturating_sub(WINDOW_MS);
    let window: Vec<Sample> = samples
        .iter()
        .copied()
        .filter(|sample| sample.t_ms >= window_start)
        .collect();
    if window.len() < MIN_POINTS {
        return Trend::Unknown;
    }
    let first = window[0];
    let newest = window[window.len() - 1];
    if newest.t_ms.saturating_sub(first.t_ms) < MIN_SPAN_MS {
        return Trend::Unknown;
    }
    if newest.level >= 100 {
        return Trend::Unknown;
    }
    let delta = i32::from(newest.level) - i32::from(first.level);
    if delta >= MIN_STEP {
        return Trend::Ascending;
    }
    if delta <= -MIN_STEP {
        return Trend::Falling;
    }
    Trend::Flat
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t_ms: u64, level: u8) -> Sample {
        Sample { t_ms, level }
    }

    /// 30 s cadence, exactly what the refresh loop produces.
    fn series(start_ms: u64, levels: &[u8]) -> Vec<Sample> {
        levels
            .iter()
            .enumerate()
            .map(|(index, level)| at(start_ms + index as u64 * 30_000, *level))
            .collect()
    }

    #[test]
    fn one_point_is_never_a_trend() {
        assert_eq!(trend(&[]), Trend::Unknown);
        assert_eq!(trend(&[at(0, 50)]), Trend::Unknown);
        assert_eq!(trend(&series(0, &[50, 51])), Trend::Unknown);
    }

    #[test]
    fn a_rise_of_two_points_is_ascending() {
        let points = series(0, &[40, 41, 42, 43, 44, 45]);
        assert_eq!(trend(&points), Trend::Ascending);
    }

    #[test]
    fn a_drop_of_two_points_is_falling() {
        let points = series(0, &[60, 59, 58, 57, 56, 55]);
        assert_eq!(trend(&points), Trend::Falling);
    }

    #[test]
    fn a_one_point_wobble_is_flat() {
        let points = series(0, &[50, 51, 50, 51, 50, 51]);
        assert_eq!(trend(&points), Trend::Flat);
    }

    #[test]
    fn a_full_pack_is_never_ascending() {
        // 100 % cannot rise, so identical full readings say nothing.
        assert_eq!(
            trend(&series(0, &[100, 100, 100, 100, 100, 100])),
            Trend::Unknown
        );
    }

    #[test]
    fn one_bucket_of_rise_is_not_yet_a_trend() {
        // +1 % over the window is noise, not a rise.
        assert_eq!(
            trend(&series(0, &[50, 50, 50, 50, 50, 51])),
            Trend::Flat
        );
    }

    #[test]
    fn samples_spread_too_far_apart_are_not_a_window() {
        // Four points, but 2 h apart: only the last one is inside the window.
        let points = vec![at(0, 40), at(3_600_000, 45), at(7_200_000, 50), at(10_800_000, 55)];
        assert_eq!(trend(&points), Trend::Unknown);
    }

    #[test]
    fn a_window_shorter_than_the_minimum_span_is_unknown() {
        // Five samples inside 100 s: enough points, not enough time.
        let points = vec![
            at(0, 40),
            at(25_000, 41),
            at(50_000, 42),
            at(75_000, 43),
            at(100_000, 44),
        ];
        assert_eq!(trend(&points), Trend::Unknown);
    }

    #[test]
    fn old_points_outside_the_window_do_not_decide_the_trend() {
        // A climb an hour ago, then a drop inside the window.
        let mut points = series(0, &[10, 20, 30, 40, 50, 60]);
        let base = 3_600_000;
        points.extend(series(base, &[70, 69, 68, 67, 66, 65]));
        assert_eq!(trend(&points), Trend::Falling);
    }

    #[test]
    fn the_ring_keeps_exactly_its_capacity() {
        let mut ring = Samples::with_capacity();
        for index in 0..(CAPACITY + 10) {
            ring.push(index as u64 * 30_000, 50);
        }
        assert_eq!(ring.len(), CAPACITY);
        assert_eq!(ring.last().expect("last").t_ms, (CAPACITY as u64 + 9) * 30_000);
        assert_eq!(ring.as_slice()[0].t_ms, 10 * 30_000);
    }

    #[test]
    fn a_repeated_timestamp_replaces_the_previous_point() {
        let mut ring = Samples::with_capacity();
        ring.push(1_000, 40);
        ring.push(1_000, 41);
        assert_eq!(ring.len(), 1);
        assert_eq!(ring.last().expect("last").level, 41);
    }

    #[test]
    fn a_backwards_clock_is_ignored_instead_of_reordering_the_ring() {
        let mut ring = Samples::with_capacity();
        ring.push(5_000, 40);
        ring.push(4_000, 90);
        assert_eq!(ring.len(), 1);
        assert_eq!(ring.last().expect("last").level, 40);
    }

    #[test]
    fn a_reading_above_hundred_is_kept_at_hundred() {
        let mut ring = Samples::with_capacity();
        ring.push(0, 200);
        assert_eq!(ring.last().expect("last").level, 100);
    }
}
