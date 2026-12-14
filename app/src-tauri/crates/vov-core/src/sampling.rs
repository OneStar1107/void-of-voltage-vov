//! Unified sampling contract and the single pure presence rule.
//!
//! `vov-hid` adapters report *facts* about one poll: a new verdict, a known
//! heartbeat, a real miss, or a deferred (not attempted) round. They never decide
//! whether a device is asleep. That decision lives here, as a pure function of
//! explicit evidence, timestamps and a per-device policy, and is executed by
//! `StateStore::apply_sample` — the one place hardware samples are written.

use crate::power::Transport;

/// What one poll actually produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleStatus {
    /// A new conclusion read this round: at least one of battery/charge is Some.
    Verdict,
    /// A known frame/heartbeat read this round, carrying no conclusion.
    Alive,
    /// The adapter really tried and got no usable answer this round.
    Miss,
    /// Not attempted, or only a cache/cooldown hit. Produces no evidence.
    Deferred,
}

/// Whether this poll could reach/read the device's state channel at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChannelState {
    /// The attempt reached a channel (even if the device gave no verdict/answer).
    #[default]
    Reachable,
    /// The state/data channel itself is unreachable: not connected, service
    /// missing, endpoint gone, or the read failed/timed out.
    Unreachable,
}

/// One normalised observation produced by a protocol adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// 0..=100; unknown is None and is never encoded as 0%.
    pub battery: Option<u8>,
    /// The device's own charge bit; a protocol without one reports None.
    pub charge: Option<bool>,
    pub status: SampleStatus,
    /// Newly obtained evidence, not a value VOV itself kept from an older poll.
    pub fresh: bool,
    /// When the hardware frame/property was obtained. None for Miss/Deferred.
    pub sampled_at_ms: Option<u64>,
    /// This poll round's tick time.
    pub polled_at_ms: u64,
    pub transport: Transport,
    /// Existing verified | documented | estimated | unknown vocabulary.
    pub trust: String,
    /// Display/log label only. Logic must never branch on this string.
    pub provider: String,
    /// Result of comparing multiple signal sources for the same poll.
    pub consistency: Consistency,
    /// Whether the state/data channel could be reached this poll.
    pub channel: ChannelState,
}

/// Outcome of comparing the primary hardware reading with other sources.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Consistency {
    /// Only one source had a value (or only the primary exists).
    #[default]
    Single,
    /// Multiple sources agreed within [CONSISTENCY_TOLERANCE_PP].
    Agree,
    /// Sources disagreed: the conflicting level is not presented.
    Conflict,
    /// A primary conclusion frame existed but carried no level this poll.
    Missing,
}

/// Vendor frames and the OS-cached PnP value are sampled at slightly different
/// moments (measured 77 vs 78). One percentage point is ordinary skew; more is a
/// real conflict.
pub const CONSISTENCY_TOLERANCE_PP: u8 = 1;

/// Another source's statement about the same device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceReading {
    pub source: String,
    pub battery: Option<u8>,
    pub charge: Option<bool>,
}

/// Compare a primary level with a secondary source. On agreement the primary
/// (hardware frame) value is kept; on a conflict the level is withheld so the
/// UI keeps showing the last real value plus the transition instead of picking
/// an arbitrary number. A missing primary level never takes the cached secondary.
pub fn reconcile_battery(primary: Option<u8>, secondary: Option<u8>) -> (Option<u8>, Consistency) {
    match (primary, secondary) {
        (Some(p), Some(s)) => {
            if p.abs_diff(s) <= CONSISTENCY_TOLERANCE_PP {
                (Some(p), Consistency::Agree)
            } else {
                (None, Consistency::Conflict)
            }
        }
        (Some(p), None) => (Some(p), Consistency::Single),
        (None, _) => (None, Consistency::Missing),
    }
}

/// Reconcile a Sample against another source and record the outcome. Primary
/// charge evidence is never overwritten by a secondary source; contradictory
/// charge bits are recorded as a Conflict while the device's own bit stays.
pub fn reconcile_sample(mut primary: Sample, secondary: Option<&SourceReading>) -> Sample {
    if primary.status == SampleStatus::Verdict {
        if let Some(secondary) = secondary {
            let (level, mut consistency) = reconcile_battery(primary.battery, secondary.battery);
            if let (Some(own), Some(other)) = (primary.charge, secondary.charge) {
                if own != other {
                    consistency = Consistency::Conflict;
                }
            }
            primary.battery = level;
            primary.consistency = consistency;
        }
    }
    primary
}

/// Which contract invariant was broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleError(pub &'static str);

impl std::fmt::Display for SampleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for SampleError {}

impl Sample {
    pub fn verdict(
        battery: Option<u8>,
        charge: Option<bool>,
        sampled_at_ms: u64,
        polled_at_ms: u64,
        transport: Transport,
        trust: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        Self {
            battery: battery.map(|level| level.min(100)),
            charge,
            status: SampleStatus::Verdict,
            fresh: true,
            sampled_at_ms: Some(sampled_at_ms),
            polled_at_ms,
            transport,
            trust: trust.into(),
            provider: provider.into(),
            consistency: Consistency::Single,
            channel: ChannelState::Reachable,
        }
    }

    pub fn alive(
        sampled_at_ms: u64,
        polled_at_ms: u64,
        transport: Transport,
        trust: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        Self {
            battery: None,
            charge: None,
            status: SampleStatus::Alive,
            fresh: true,
            sampled_at_ms: Some(sampled_at_ms),
            polled_at_ms,
            transport,
            trust: trust.into(),
            provider: provider.into(),
            consistency: Consistency::Single,
            channel: ChannelState::Reachable,
        }
    }

    pub fn miss(
        polled_at_ms: u64,
        transport: Transport,
        trust: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        Self {
            battery: None,
            charge: None,
            status: SampleStatus::Miss,
            fresh: false,
            sampled_at_ms: None,
            polled_at_ms,
            transport,
            trust: trust.into(),
            provider: provider.into(),
            consistency: Consistency::Single,
            channel: ChannelState::Reachable,
        }
    }

    pub fn deferred(
        polled_at_ms: u64,
        transport: Transport,
        trust: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        Self {
            battery: None,
            charge: None,
            status: SampleStatus::Deferred,
            fresh: false,
            sampled_at_ms: None,
            polled_at_ms,
            transport,
            trust: trust.into(),
            provider: provider.into(),
            consistency: Consistency::Single,
            channel: ChannelState::Reachable,
        }
    }

    /// Mark a Miss as a failed/unreachable channel read.
    pub fn unreachable(mut self) -> Self {
        if self.status == SampleStatus::Miss {
            self.channel = ChannelState::Unreachable;
        }
        self
    }

    /// Shorthand for a real attempt whose state channel was unreachable.
    pub fn miss_unreachable(
        polled_at_ms: u64,
        transport: Transport,
        trust: impl Into<String>,
        provider: impl Into<String>,
    ) -> Self {
        Self::miss(polled_at_ms, transport, trust, provider).unreachable()
    }

    /// The hard contract. Checked by `StateStore::apply_sample` on every write.
    pub fn validate(&self) -> Result<(), SampleError> {
        if self.battery.is_some_and(|level| level > 100) {
            return Err(SampleError("battery must be 0..=100"));
        }
        match self.status {
            SampleStatus::Verdict => {
                if self.sampled_at_ms.is_none() {
                    return Err(SampleError("Verdict needs sampled_at_ms"));
                }
                if self.battery.is_none() && self.charge.is_none() {
                    return Err(SampleError("Verdict needs battery or charge"));
                }
            }
            SampleStatus::Alive => {
                if self.battery.is_some() || self.charge.is_some() {
                    return Err(SampleError("Alive cannot carry battery or charge"));
                }
                if !self.fresh || self.sampled_at_ms.is_none() {
                    return Err(SampleError("Alive must be fresh and timestamped"));
                }
            }
            SampleStatus::Miss | SampleStatus::Deferred => {
                if self.battery.is_some() || self.charge.is_some() {
                    return Err(SampleError("Miss/Deferred cannot carry values"));
                }
                if self.fresh || self.sampled_at_ms.is_some() {
                    return Err(SampleError("Miss/Deferred carry no fresh evidence"));
                }
            }
        }
        if self.channel == ChannelState::Unreachable && self.status != SampleStatus::Miss {
            return Err(SampleError("only Miss can report an unreachable channel"));
        }
        Ok(())
    }
}

/// Device class profile for presence timing, from the transport + declared type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresenceProfile {
    Standard,
    BluetoothKeyboard,
    BluetoothMouse,
}

/// Thresholds of the single presence rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresencePolicy {
    pub profile: PresenceProfile,
    pub fast_pass_gap_ms: u64,
    pub fast_misses: u8,
    pub slow_misses: u8,
    pub quick_silent_ms: u64,
    pub slow_silent_ms: u64,
    pub connect_misses: u8,
    pub connect_min_silent_ms: u64,
    pub connect_max_ms: u64,
    /// BLE profiles: real failed/empty retries required before sleep/unreachable.
    pub sleep_misses: u8,
    /// Silence since the last answer before a miss may enter connecting.
    pub connect_after_ms: u64,
    /// Time spent in connecting with no device activity before timeout.
    pub asleep_after_ms: u64,
    /// Recent per-device activity holds a connecting row from timing out.
    pub activity_hold_ms: u64,
}

impl PresencePolicy {
    pub fn standard() -> Self {
        Self {
            profile: PresenceProfile::Standard,
            fast_pass_gap_ms: 2_500,
            fast_misses: 4,
            slow_misses: 3,
            quick_silent_ms: 90_000,
            slow_silent_ms: 45_000,
            connect_misses: 2,
            connect_min_silent_ms: 3_500,
            connect_max_ms: 60_000,
            sleep_misses: 2,
            connect_after_ms: 0,
            asleep_after_ms: 0,
            activity_hold_ms: 10_000,
        }
    }

    /// BLE keyboard: the first real miss inserts connecting; three failed/empty
    /// retries plus the dwell with NO device activity may time out. There is no
    /// fixed "no frame for 10 s -> asleep" rule.
    pub fn bluetooth_keyboard() -> Self {
        Self {
            profile: PresenceProfile::BluetoothKeyboard,
            connect_misses: 1,
            sleep_misses: 3,
            connect_after_ms: 0,
            asleep_after_ms: 4_000,
            activity_hold_ms: 5_000,
            ..Self::standard()
        }
    }

    pub fn bluetooth_mouse() -> Self {
        Self {
            profile: PresenceProfile::BluetoothMouse,
            connect_misses: 1,
            sleep_misses: 3,
            connect_after_ms: 0,
            asleep_after_ms: 6_000,
            activity_hold_ms: 5_000,
            ..Self::standard()
        }
    }

    /// Adapter-declared transport + device type choose the profile.
    pub fn for_device(transport: Transport, device_type: &str) -> Self {
        match (transport, device_type) {
            (Transport::Bt, "keyboard") => Self::bluetooth_keyboard(),
            (Transport::Bt, "mouse") => Self::bluetooth_mouse(),
            _ => Self::standard(),
        }
    }
}

/// Per-device, memory-only presence state. Persisted fields stay on Device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresenceMemory {
    pub misses: u8,
    pub last_attempt_ms: u64,
    pub last_answer_ms: u64,
    pub last_measured_ms: u64,
    /// When the last accepted Verdict was read (any field).
    pub last_verdict_ms: u64,
    pub connecting: bool,
    pub asleep: bool,
    /// State/data channel is unreachable or reads failed past the threshold.
    pub unreachable: bool,
    /// Whether the latest failed attempt was an unreachable-channel/empty retry.
    pub last_fail_unreachable: bool,
    /// When the current connecting transition began.
    pub connecting_since_ms: u64,
    /// Last real per-device input activity seen by the shell.
    pub last_active_ms: u64,
    /// Whether the row has a real level to reveal while connecting.
    pub has_level: bool,
}

pub enum PresenceInput<'a> {
    Sample(&'a Sample),
    Tick { at_ms: u64 },
    /// Real input activity on this device (Raw Input). It never invents a
    /// reading and never makes a row online; it starts a wake attempt and holds
    /// a connecting row from timing out while the device is in use.
    Activity { at_ms: u64 },
}

/// What a step changed. Only `accepted_verdict` permits updating measurements;
/// `answered` is true for a fresh Verdict or Alive (only Verdict is a read).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresenceEffect {
    pub accepted_verdict: bool,
    pub answered: bool,
    pub woke: bool,
    pub entered_connecting: bool,
    pub entered_asleep: bool,
    pub entered_unreachable: bool,
}

fn age(now_ms: u64, older_ms: u64) -> u64 {
    now_ms.saturating_sub(older_ms)
}

fn recently_active(prev: &PresenceMemory, now_ms: u64, policy: &PresencePolicy) -> bool {
    prev.last_active_ms > 0 && age(now_ms, prev.last_active_ms) <= policy.activity_hold_ms
}

/// Advance the pure presence rule.
///
/// Priority after fresh evidence: charging/discharging (device's own charge
/// verdict) > online > asleep > unreachable/disconnected. "Connecting" is the
/// transition inserted before any degradation and can only be finished by a
/// fresh Verdict; retries that keep failing/time out end in unavailable
/// (unreachable channel) or asleep (reachable channel with no answer).
pub fn step(
    prev: PresenceMemory,
    input: PresenceInput<'_>,
    now_ms: u64,
    policy: &PresencePolicy,
) -> (PresenceMemory, PresenceEffect) {
    let mut next = prev;
    let mut effect = PresenceEffect::default();
    let sample = match input {
        PresenceInput::Activity { at_ms } => {
            next.last_active_ms = prev.last_active_ms.max(at_ms);
            if prev.asleep || prev.unreachable {
                // Device in use again: show the transitional state with the last
                // real level/time while the watcher re-reads it. Only a fresh
                // Verdict may make it online/charging again.
                next.asleep = false;
                next.unreachable = false;
                next.connecting = true;
                next.connecting_since_ms = at_ms;
                next.misses = 0;
                effect.entered_connecting = true;
            }
            return (next, effect);
        }
        PresenceInput::Tick { at_ms } => return step_tick(prev, at_ms, now_ms.max(at_ms), policy, effect),
        PresenceInput::Sample(sample) => sample,
    };
    match sample.status {
        SampleStatus::Deferred => step_tick(prev, now_ms, now_ms, policy, effect),
        SampleStatus::Verdict => {
            let sampled = sample.sampled_at_ms.unwrap_or(now_ms);
            let older = prev.last_measured_ms > 0 && sampled < prev.last_measured_ms;
            if !sample.fresh || sample.validate().is_err() || older {
                // Late/out-of-order or forged verdicts are not evidence about now.
                return step_tick(prev, now_ms, now_ms, policy, effect);
            }
            effect.accepted_verdict = true;
            effect.answered = true;
            effect.woke = prev.asleep || prev.connecting || prev.unreachable;
            next.misses = 0;
            next.last_attempt_ms = sample.polled_at_ms;
            next.last_answer_ms = prev.last_answer_ms.max(sampled);
            next.last_verdict_ms = prev.last_verdict_ms.max(sampled);
            if sample.battery.is_some() {
                next.last_measured_ms = prev.last_measured_ms.max(sampled);
                next.has_level = true;
            }
            next.connecting = false;
            next.asleep = false;
            next.unreachable = false;
            next.last_fail_unreachable = false;
            next.connecting_since_ms = 0;
            (next, effect)
        }
        SampleStatus::Alive => {
            if !sample.fresh || sample.sampled_at_ms.is_none() || sample.validate().is_err() {
                return step_tick(prev, now_ms, now_ms, policy, effect);
            }
            let sampled = sample.sampled_at_ms.unwrap_or(now_ms);
            effect.answered = true;
            next.last_attempt_ms = sample.polled_at_ms;
            next.last_answer_ms = prev.last_answer_ms.max(sampled);
            if prev.asleep {
                // Heartbeats keep a sleeping device asleep (without activity);
                // only a Verdict wakes it.
                next.misses = 0;
                next.asleep = true;
                next.connecting = false;
                next.connecting_since_ms = 0;
            } else if prev.unreachable {
                // Channel back (heartbeat) but no fresh reading: connecting and
                // count this empty retry until a Verdict proves the state.
                next.misses = prev.misses.saturating_add(1).max(1);
                next.last_fail_unreachable = true;
                next.unreachable = false;
                next.asleep = false;
                next.connecting = true;
                next.connecting_since_ms = now_ms;
                effect.entered_connecting = true;
            } else if prev.connecting {
                // Talking, but no fresh conclusion yet: stay in the transition,
                // count the empty retry; never present the old value online.
                next.misses = prev.misses.saturating_add(1);
                next.last_fail_unreachable = true;
                next.asleep = false;
                next.connecting = true;
                if matches!(
                    policy.profile,
                    PresenceProfile::BluetoothKeyboard | PresenceProfile::BluetoothMouse
                ) && !recently_active(&next, now_ms, policy)
                    && age(now_ms, next.connecting_since_ms) >= policy.asleep_after_ms
                    && next.misses >= policy.sleep_misses
                {
                    next.connecting = false;
                    next.connecting_since_ms = 0;
                    next.unreachable = true;
                    next.asleep = false;
                }
            } else {
                next.misses = 0;
                next.asleep = false;
                next.connecting = false;
                next.unreachable = false;
            }
            effect.entered_unreachable = next.unreachable && !prev.unreachable;
            (next, effect)
        }
        SampleStatus::Miss => {
            next.last_attempt_ms = sample.polled_at_ms;
            next.misses = prev.misses.saturating_add(1);
            next.last_fail_unreachable = sample.channel == ChannelState::Unreachable;
            let active = recently_active(&prev, now_ms, policy);
            if prev.unreachable {
                // Keep the lowest-priority unavailable state until real evidence
                // arrives (Verdict/Alive/Activity move through connecting).
                next.unreachable = true;
                next.asleep = false;
                next.connecting = false;
                next.connecting_since_ms = 0;
                return (next, effect);
            }
            match policy.profile {
                PresenceProfile::Standard => {
                    let silent_since_answer = age(now_ms, prev.last_answer_ms);
                    let raw_connecting = !prev.asleep
                        && prev.last_answer_ms > 0
                        && next.misses >= policy.connect_misses
                        && silent_since_answer >= policy.connect_min_silent_ms
                        && silent_since_answer <= policy.connect_max_ms
                        && prev.has_level;
                    let gap = age(now_ms, prev.last_attempt_ms);
                    let mut asleep_now = if raw_connecting {
                        false
                    } else if prev.connecting {
                        true
                    } else if prev.asleep {
                        true
                    } else if next.misses >= 2 && age(now_ms, prev.last_measured_ms) >= policy.quick_silent_ms {
                        true
                    } else if gap > 0 && gap <= policy.fast_pass_gap_ms {
                        next.misses >= policy.fast_misses
                    } else {
                        next.misses >= policy.slow_misses && age(now_ms, prev.last_measured_ms) >= policy.slow_silent_ms
                    };
                    let mut connecting_now = raw_connecting;
                    if active && !prev.asleep && asleep_now && !connecting_now {
                        // An in-use device that stops answering is reconnecting,
                        // never asleep; the transition still requires a Verdict.
                        connecting_now = true;
                        asleep_now = false;
                    }
                    if asleep_now && next.last_fail_unreachable {
                        // A failed/unreachable read channel becomes explicitly
                        // unavailable; a reachable channel with no answer is sleep.
                        next.connecting = false;
                        next.asleep = false;
                        next.unreachable = true;
                        next.connecting_since_ms = 0;
                    } else {
                        next.unreachable = false;
                        next.connecting = connecting_now;
                        next.asleep = asleep_now;
                        if next.connecting && !prev.connecting {
                            next.connecting_since_ms = now_ms;
                        } else if !next.connecting {
                            next.connecting_since_ms = 0;
                        }
                    }
                }
                PresenceProfile::BluetoothKeyboard | PresenceProfile::BluetoothMouse => {
                    if prev.asleep {
                        next.asleep = true;
                        next.connecting = false;
                        next.connecting_since_ms = 0;
                    } else {
                        let wants_connecting = prev.connecting
                            || (next.misses >= policy.connect_misses
                                && age(now_ms, prev.last_answer_ms) >= policy.connect_after_ms);
                        if wants_connecting {
                            next.connecting = true;
                            next.asleep = false;
                            if !prev.connecting {
                                next.connecting_since_ms = now_ms;
                            }
                            let since = next.connecting_since_ms;
                            if !active
                                && age(now_ms, since) >= policy.asleep_after_ms
                                && next.misses >= policy.sleep_misses
                            {
                                next.connecting = false;
                                next.connecting_since_ms = 0;
                                if next.last_fail_unreachable {
                                    next.unreachable = true;
                                    next.asleep = false;
                                } else {
                                    next.unreachable = false;
                                    next.asleep = true;
                                }
                            }
                        } else {
                            next.connecting = false;
                            next.asleep = false;
                            next.unreachable = false;
                            next.connecting_since_ms = 0;
                        }
                    }
                }
            }
            effect.entered_connecting = next.connecting && !prev.connecting;
            effect.entered_asleep = next.asleep && !prev.asleep;
            effect.entered_unreachable = next.unreachable && !prev.unreachable;
            (next, effect)
        }
    }
}

fn step_tick(
    prev: PresenceMemory,
    at_ms: u64,
    now_ms: u64,
    policy: &PresencePolicy,
    mut effect: PresenceEffect,
) -> (PresenceMemory, PresenceEffect) {
    let mut next = prev;
    let active = recently_active(&prev, at_ms, policy);
    match policy.profile {
        PresenceProfile::Standard => {
            if prev.connecting && !active && age(now_ms, prev.last_answer_ms) > policy.connect_max_ms {
                next.connecting = false;
                next.connecting_since_ms = 0;
                if prev.last_fail_unreachable {
                    next.unreachable = true;
                    next.asleep = false;
                } else {
                    next.unreachable = false;
                    next.asleep = true;
                }
            }
        }
        PresenceProfile::BluetoothKeyboard | PresenceProfile::BluetoothMouse => {
            if prev.asleep {
                next.connecting = false;
            } else {
                let mut connecting = prev.connecting;
                let mut since = prev.connecting_since_ms;
                if !connecting && prev.misses >= policy.connect_misses {
                    connecting = true;
                    since = at_ms;
                }
                if connecting {
                    next.connecting = true;
                    next.asleep = false;
                    next.connecting_since_ms = since;
                    if !active
                        && age(at_ms, since) >= policy.asleep_after_ms
                        && prev.misses >= policy.sleep_misses
                    {
                        next.connecting = false;
                        next.connecting_since_ms = 0;
                        if prev.last_fail_unreachable {
                            next.unreachable = true;
                            next.asleep = false;
                        } else {
                            next.unreachable = false;
                            next.asleep = true;
                        }
                    }
                }
            }
        }
    }
    effect.entered_connecting = next.connecting && !prev.connecting;
    effect.entered_asleep = next.asleep && !prev.asleep;
    effect.entered_unreachable = next.unreachable && !prev.unreachable;
    (next, effect)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RF: Transport = Transport::Rf { receiver_present: true };

    fn verdict(level: Option<u8>, charge: Option<bool>, sampled: u64, polled: u64) -> Sample {
        Sample::verdict(level, charge, sampled, polled, RF, "verified", "test")
    }

    fn awake_at(t: u64) -> PresenceMemory {
        PresenceMemory {
            last_attempt_ms: t,
            last_answer_ms: t,
            last_measured_ms: t,
            last_verdict_ms: t,
            has_level: true,
            ..PresenceMemory::default()
        }
    }

    #[test]
    fn constructors_satisfy_the_contract_and_direct_violations_are_rejected() {
        assert!(verdict(Some(77), Some(true), 10, 11).validate().is_ok());
        assert!(Sample::alive(10, 11, RF, "documented", "p").validate().is_ok());
        assert!(Sample::miss(11, RF, "documented", "p").validate().is_ok());
        assert!(Sample::deferred(11, RF, "documented", "p").validate().is_ok());
        let empty_verdict = Sample { status: SampleStatus::Verdict, ..verdict(None, None, 10, 10) };
        assert!(empty_verdict.validate().is_err());
        let alive_with_level = Sample { battery: Some(50), ..Sample::alive(10, 10, RF, "documented", "p") };
        assert!(alive_with_level.validate().is_err());
        let miss_with_value = Sample { charge: Some(false), ..Sample::miss(10, RF, "documented", "p") };
        assert!(miss_with_value.validate().is_err());
        let old_verdict = Sample { fresh: true, ..Sample::miss(10, RF, "documented", "p") };
        assert!(old_verdict.validate().is_err());
        let missing_time = Sample { sampled_at_ms: None, ..verdict(Some(50), None, 10, 10) };
        assert!(missing_time.validate().is_err());
        let over = Sample { battery: Some(101), ..verdict(Some(50), None, 10, 10) };
        assert!(over.validate().is_err());
    }

    #[test]
    fn on_power_is_a_charge_only_verdict_without_a_fake_zero() {
        let sample = verdict(None, Some(true), 100, 100);
        assert_eq!(sample.status, SampleStatus::Verdict);
        assert_eq!(sample.battery, None);
        assert_eq!(sample.charge, Some(true));
        assert!(sample.fresh);
    }

    #[test]
    fn a_heartbeat_keeps_an_awake_device_online_without_a_reading() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { misses: 2, ..awake_at(1_000) };
        let alive = Sample::alive(10_000, 10_000, RF, "documented", "p");
        let (next, effect) = step(prev, PresenceInput::Sample(&alive), 10_000, &policy);
        assert!(!next.asleep);
        assert!(!next.connecting);
        assert_eq!(next.misses, 0);
        assert_eq!(next.last_answer_ms, 10_000);
        assert_eq!(next.last_measured_ms, 1_000, "alive is not a measurement");
        assert!(effect.answered);
        assert!(!effect.accepted_verdict, "alive never produces a reading");
    }

    #[test]
    fn a_heartbeat_never_wakes_an_asleep_device() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { asleep: true, ..awake_at(1_000) };
        let alive = Sample::alive(10_000, 10_000, RF, "documented", "p");
        let (next, effect) = step(prev, PresenceInput::Sample(&alive), 10_000, &policy);
        assert!(next.asleep);
        assert!(!effect.woke);
        assert!(!effect.accepted_verdict);
        assert_eq!(next.last_measured_ms, 1_000);
    }

    #[test]
    fn a_fresh_verdict_wakes_and_is_the_only_accepted_reading() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { asleep: true, connecting: false, misses: 3, ..awake_at(1_000) };
        let fresh = verdict(Some(88), Some(true), 20_000, 20_000);
        let (next, effect) = step(prev, PresenceInput::Sample(&fresh), 20_000, &policy);
        assert!(!next.asleep);
        assert!(!next.connecting);
        assert_eq!(next.misses, 0);
        assert_eq!(next.last_measured_ms, 20_000);
        assert!(effect.accepted_verdict);
        assert!(effect.woke);
    }

    #[test]
    fn an_old_or_out_of_order_verdict_is_not_evidence_about_now() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { misses: 3, ..awake_at(50_000) };
        let stale = verdict(Some(88), Some(true), 10_000, 10_000);
        let (next, effect) = step(prev, PresenceInput::Sample(&stale), 60_000, &policy);
        assert!(!effect.accepted_verdict);
        assert!(!effect.answered);
        assert_eq!(next.last_measured_ms, 50_000, "the measurement clock never moves back");
        assert_eq!(next.last_answer_ms, 50_000);
        assert_eq!(next.misses, 3, "old evidence does not clear real misses");
        assert!(!next.asleep, "a stale verdict does not itself change presence");
    }

    #[test]
    fn deferred_ticks_add_no_evidence_but_finish_a_timed_out_wait() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { connecting: true, ..awake_at(1_000) };
        let deferred = Sample::deferred(10_000, RF, "documented", "p");
        let (next, effect) = step(prev, PresenceInput::Sample(&deferred), 10_000, &policy);
        assert_eq!(next.misses, prev.misses, "deferred is not a miss");
        assert!(next.connecting, "still inside the wait");
        assert!(!effect.entered_asleep);
        let (late, effect) = step(next, PresenceInput::Tick { at_ms: 62_000 }, 62_000, &policy);
        assert!(late.asleep);
        assert!(!late.connecting);
        assert!(effect.entered_asleep);
    }

    #[test]
    fn deferred_never_wakes_or_extends_the_answer_clock() {
        let policy = PresencePolicy::standard();
        let prev = PresenceMemory { asleep: true, last_answer_ms: 1_000, ..awake_at(1_000) };
        let deferred = Sample::deferred(99_000, RF, "documented", "p");
        let (next, effect) = step(prev, PresenceInput::Sample(&deferred), 99_000, &policy);
        assert!(next.asleep);
        assert_eq!(next.last_answer_ms, 1_000);
        assert!(!effect.woke);
        assert!(!effect.answered);
    }

    #[test]
    fn bluetooth_heartbeats_keep_a_mouse_online_past_any_fixed_silence_window() {
        for policy in [PresencePolicy::bluetooth_keyboard(), PresencePolicy::bluetooth_mouse()] {
            let mut memory = awake_at(1_000);
            // 10 分钟里只有心跳、没有任何 12 07 结论帧：仍然在线，不判休眠。
            for tick in 1..=600u64 {
                let at = 1_000 + tick * 1_000;
                let alive = Sample::alive(at, at, Transport::Bt, "documented", "p");
                let (next, effect) = step(memory, PresenceInput::Sample(&alive), at, &policy);
                assert!(!next.asleep, "alive heartbeats keep the row online");
                assert!(!next.connecting);
                assert!(!effect.accepted_verdict);
                memory = next;
            }
        }
    }

    #[test]
    fn bluetooth_misses_insert_connecting_before_asleep_and_activity_holds_connecting() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let mut memory = awake_at(1_000);
        let miss = |t: u64| Sample::miss(t, Transport::Bt, "documented", "p");
        let (next, effect) = step(memory, PresenceInput::Sample(&miss(1_500)), 1_500, &mouse);
        assert!(next.connecting, "the first real miss inserts the connecting transition");
        assert!(!next.asleep, "connecting is always shown before asleep/unreachable");
        assert!(effect.entered_connecting);
        assert_eq!(next.connecting_since_ms, 1_500);
        assert_eq!(next.misses, 1);
        memory = next;
        memory = step(memory, PresenceInput::Sample(&miss(2_000)), 2_000, &mouse).0;
        assert!(memory.connecting, "still retrying, fewer than three failed attempts");
        assert!(!memory.asleep && !memory.unreachable);

        // While the user is active on this device (Raw Input), repeated misses
        // hold the transition at connecting: no fixed seconds can sleep it.
        for t in [3_000u64, 4_000, 5_000, 6_000, 7_000, 8_000, 9_000, 10_000] {
            let (active, _) = step(memory, PresenceInput::Activity { at_ms: t - 150 }, t - 150, &mouse);
            memory = active;
            let (next, _) = step(memory, PresenceInput::Sample(&miss(t)), t, &mouse);
            assert!(next.connecting && !next.asleep, "active device at t={t} is never asleep");
            memory = next;
        }
        // Activity stops. With >=3 real failed attempts, the dwell elapsed while
        // still in connecting, and no activity, a reachable-channel miss ages to
        // asleep (an unreachable channel would become unavailable instead).
        let (next, effect) = step(memory, PresenceInput::Tick { at_ms: 15_500 }, 15_500, &mouse);
        assert!(next.asleep, "idle connecting with real retries ends in asleep");
        assert!(!next.connecting);
        assert!(effect.entered_asleep);
    }

    #[test]
    fn activity_wakes_an_asleep_row_into_connecting_not_online_and_only_a_verdict_finishes_it() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let prev = PresenceMemory { asleep: true, ..awake_at(1_000) };
        let (next, effect) = step(prev, PresenceInput::Activity { at_ms: 5_000 }, 5_000, &mouse);
        assert!(next.connecting, "activity starts a wake attempt as connecting");
        assert!(!next.asleep, "connecting is not asleep, but also not online yet");
        assert!(effect.entered_connecting);
        assert_eq!(next.last_measured_ms, 1_000, "the last real level/time is preserved");
        // A heartbeat proves the link is talking but is not a fresh conclusion:
        // it must not turn the old level into online.
        let alive = Sample::alive(5_200, 5_200, Transport::Bt, "documented", "p");
        let (held, effect) = step(next, PresenceInput::Sample(&alive), 5_200, &mouse);
        assert!(held.connecting, "alive keeps connecting instead of showing the old value online");
        assert!(!held.asleep);
        assert!(!effect.accepted_verdict);
        assert_eq!(held.last_measured_ms, 1_000);
        // A fresh verdict carries charge bit + level and finishes the transition.
        let fresh = Sample::verdict(Some(85), Some(true), 5_300, 5_300, Transport::Bt, "documented", "p");
        let (online, effect) = step(held, PresenceInput::Sample(&fresh), 5_300, &mouse);
        assert!(!online.connecting && !online.asleep);
        assert!(effect.accepted_verdict);
        assert!(effect.woke);
        assert_eq!(online.last_measured_ms, 5_300);
    }

    #[test]
    fn a_heartbeat_only_row_counts_empty_retries_and_times_out_to_unreachable() {
        let keyboard = PresencePolicy::bluetooth_keyboard();
        let mut memory = awake_at(1_000);
        let miss = |t: u64| Sample::miss(t, Transport::Bt, "documented", "p");
        memory = step(memory, PresenceInput::Sample(&miss(1_500)), 1_500, &keyboard).0;
        assert!(memory.connecting && memory.connecting_since_ms == 1_500);
        // Heartbeats prove the channel is talking, but they are retries without a
        // fresh verdict: they keep connecting (never online) and count toward the
        // failure threshold; after the dwell with no activity -> unavailable.
        for t in [2_000u64, 3_000, 4_000, 5_000] {
            let alive = Sample::alive(t, t, Transport::Bt, "documented", "p");
            memory = step(memory, PresenceInput::Sample(&alive), t, &keyboard).0;
            assert!(memory.connecting && !memory.asleep && !memory.unreachable, "at t={t}");
        }
        assert_eq!(memory.misses, 5, "first miss + four empty heartbeat retries");
        let alive = Sample::alive(5_600, 5_600, Transport::Bt, "documented", "p");
        let (next, effect) = step(memory, PresenceInput::Sample(&alive), 5_600, &keyboard);
        assert!(next.unreachable && !next.connecting && !next.asleep);
        assert!(effect.entered_unreachable);
    }

    #[test]
    fn bluetooth_cooldown_deferred_ticks_still_age_accumulated_misses_into_sleep() {
        let keyboard = PresencePolicy::bluetooth_keyboard();
        let mut memory = awake_at(1_000);
        // 三次真实 miss 之后适配器进入冷却/缓存，只会返回 Deferred。
        for t in [1_500u64, 2_000, 2_500] {
            let (next, _) = step(memory, PresenceInput::Sample(&Sample::miss(t, Transport::Bt, "documented", "p")), t, &keyboard);
            memory = next;
        }
        let (next, effect) = step(memory, PresenceInput::Sample(&Sample::deferred(11_000, Transport::Bt, "documented", "p")), 11_000, &keyboard);
        assert!(next.asleep);
        assert!(effect.entered_asleep);
        assert_eq!(next.misses, 3, "deferred adds nothing");
    }

    #[test]
    fn a_charging_capable_policy_has_no_charging_input_so_it_can_still_sleep() {
        let policy = PresencePolicy::standard();
        let mut memory = awake_at(1_000);
        // 充电中的行收到 4 次 500ms 快档 miss：与是否充电无关，按证据判休眠。
        for t in [1_500u64, 2_000, 2_500, 3_000] {
            let (next, _) = step(memory, PresenceInput::Sample(&Sample::miss(t, RF, "verified", "p")), t, &policy);
            memory = next;
        }
        assert!(memory.asleep);
    }
    #[test]
    fn two_sources_agree_within_one_point_and_the_primary_hardware_level_wins() {
        assert_eq!(reconcile_battery(Some(77), Some(78)), (Some(77), Consistency::Agree));
        assert_eq!(reconcile_battery(Some(77), Some(77)), (Some(77), Consistency::Agree));
        assert_eq!(reconcile_battery(Some(77), None), (Some(77), Consistency::Single));
    }

    #[test]
    fn a_real_conflict_withholds_the_level_but_keeps_the_primary_charge_evidence() {
        assert_eq!(reconcile_battery(Some(77), Some(60)), (None, Consistency::Conflict));
        let primary = Sample::verdict(Some(77), Some(true), 100, 100, Transport::Bt, "documented", "asus");
        let other = SourceReading { source: "windows-pnp".to_string(), battery: Some(60), charge: None };
        let reconciled = reconcile_sample(primary, Some(&other));
        assert_eq!(reconciled.battery, None, "conflicting levels are not presented");
        assert_eq!(reconciled.charge, Some(true), "charge bit evidence is priority evidence");
        assert_eq!(reconciled.consistency, Consistency::Conflict);
        assert_eq!(reconciled.status, SampleStatus::Verdict);
        assert!(reconciled.validate().is_ok());
    }

    #[test]
    fn a_missing_primary_level_never_borrows_a_cached_secondary_value() {
        assert_eq!(reconcile_battery(None, Some(78)), (None, Consistency::Missing));
        let primary = Sample::verdict(None, Some(false), 100, 100, Transport::Bt, "documented", "asus");
        let cached = SourceReading { source: "windows-pnp".to_string(), battery: Some(78), charge: None };
        let reconciled = reconcile_sample(primary, Some(&cached));
        assert_eq!(reconciled.battery, None, "cached PnP cannot fill a missing vendor level");
        assert_eq!(reconciled.consistency, Consistency::Missing);
        assert_eq!(reconciled.charge, Some(false));
    }

    #[test]
    fn contradictory_charge_bits_are_flagged_while_the_device_bit_stays_authoritative() {
        let primary = Sample::verdict(Some(80), Some(true), 100, 100, Transport::Bt, "documented", "asus");
        let other = SourceReading { source: "other".to_string(), battery: Some(80), charge: Some(false) };
        let reconciled = reconcile_sample(primary, Some(&other));
        assert_eq!(reconciled.consistency, Consistency::Conflict);
        assert_eq!(reconciled.charge, Some(true), "primary charge evidence wins");
        assert_eq!(reconciled.battery, Some(80));
    }


    // ---- channel reachability: failure threshold vs connecting transition -------

    fn miss_unreachable(t: u64) -> Sample {
        Sample::miss_unreachable(t, Transport::Bt, "documented", "p")
    }

    #[test]
    fn an_unreachable_channel_miss_goes_through_connecting_then_unreachable_not_asleep() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let mut memory = awake_at(1_000);
        let (next, effect) = step(memory, PresenceInput::Sample(&miss_unreachable(1_500)), 1_500, &mouse);
        assert!(next.connecting, "a failed read first shows connecting, not unavailable");
        assert!(!next.unreachable && !next.asleep);
        assert!(effect.entered_connecting);
        assert_eq!(next.connecting_since_ms, 1_500);
        assert_eq!(next.misses, 1);
        memory = next;
        let (still, _) = step(memory, PresenceInput::Sample(&miss_unreachable(2_000)), 2_000, &mouse);
        assert!(still.connecting, "retrying before the failure threshold");
        assert!(!still.unreachable);
        assert_eq!(still.misses, 2);
        // Third real failure + dwell elapsed, inactive: unavailable, not asleep/online.
        let (final_state, effect) = step(still, PresenceInput::Sample(&miss_unreachable(8_000)), 8_000, &mouse);
        assert!(final_state.unreachable);
        assert!(!final_state.asleep);
        assert!(!final_state.connecting);
        assert!(effect.entered_unreachable);
        assert!(!effect.entered_asleep);
    }

    #[test]
    fn a_reachable_channel_with_no_answer_still_follows_the_asleep_path() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let mut memory = awake_at(1_000);
        memory = step(memory, PresenceInput::Sample(&Sample::miss(1_500, Transport::Bt, "documented", "p")), 1_500, &mouse).0;
        memory = step(memory, PresenceInput::Sample(&Sample::miss(2_000, Transport::Bt, "documented", "p")), 2_000, &mouse).0;
        assert!(memory.connecting);
        let (next, effect) = step(memory, PresenceInput::Sample(&Sample::miss(8_000, Transport::Bt, "documented", "p")), 8_000, &mouse);
        assert!(next.asleep, "reachable channel + no answer can mean the peripheral slept");
        assert!(!next.unreachable);
        assert!(effect.entered_asleep);
        assert!(!effect.entered_unreachable);
    }

    #[test]
    fn unreachable_is_not_cleared_by_deferred_and_a_heartbeat_only_moves_it_to_connecting() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let prev = PresenceMemory {
            unreachable: true,
            last_fail_unreachable: true,
            ..awake_at(1_000)
        };
        let (still, _) = step(prev, PresenceInput::Sample(&Sample::deferred(9_000, Transport::Bt, "documented", "p")), 9_000, &mouse);
        assert!(still.unreachable && !still.connecting && !still.asleep);
        let alive = Sample::alive(10_000, 10_000, Transport::Bt, "documented", "p");
        let (back, effect) = step(still, PresenceInput::Sample(&alive), 10_000, &mouse);
        assert!(!back.unreachable);
        assert!(back.connecting, "a heartbeat proves the channel is back but not a fresh reading");
        assert!(effect.entered_connecting);
        assert!(!effect.accepted_verdict);
        let fresh = Sample::verdict(Some(88), Some(true), 10_500, 10_500, Transport::Bt, "documented", "p");
        let (online, effect) = step(back, PresenceInput::Sample(&fresh), 10_500, &mouse);
        assert!(online.last_fail_unreachable == false);
        assert!(!online.unreachable && !online.connecting && !online.asleep);
        assert!(effect.accepted_verdict);
    }

    #[test]
    fn activity_on_an_unreachable_row_starts_connecting_without_restoring_the_old_value() {
        let mouse = PresencePolicy::bluetooth_mouse();
        let prev = PresenceMemory {
            unreachable: true,
            last_fail_unreachable: true,
            ..awake_at(1_000)
        };
        let (next, effect) = step(prev, PresenceInput::Activity { at_ms: 20_000 }, 20_000, &mouse);
        assert!(next.connecting && !next.unreachable && !next.asleep);
        assert!(effect.entered_connecting);
        assert_eq!(next.last_measured_ms, 1_000, "last true reading time is preserved");
    }

    #[test]
    fn standard_profile_channel_failures_end_unreachable_not_asleep() {
        let policy = PresencePolicy::standard();
        let mut memory = PresenceMemory { last_answer_ms: 1_000, last_attempt_ms: 1_000, ..awake_at(1_000) };
        let miss = |t: u64| Sample::miss_unreachable(t, RF, "verified", "p");
        memory = step(memory, PresenceInput::Sample(&miss(4_000)), 4_000, &policy).0;
        memory = step(memory, PresenceInput::Sample(&miss(7_000)), 7_000, &policy).0;
        assert!(memory.connecting);
        let (gone, effect) = step(memory, PresenceInput::Sample(&miss(70_000)), 70_000, &policy);
        assert!(gone.unreachable);
        assert!(!gone.asleep && !gone.connecting);
        assert!(effect.entered_unreachable);
    }

    #[test]
    fn only_miss_can_report_an_unreachable_channel() {
        let good = miss_unreachable(10);
        assert!(good.validate().is_ok());
        let bad = Sample { status: SampleStatus::Alive, ..good };
        assert!(bad.validate().is_err());
    }

}
