//! Power inference: the six-state machine of `docs/charging-detection.md` §4.
//!
//! # Why this module exists
//!
//! A protocol charge bit is not a power state. Most devices on this machine have
//! no charge bit at all (XIBERIA T7, every Bluetooth peripheral: see the signal
//! table, §3), one of them (ASUS Omni) reports "charging" forever while it sits
//! on a pad at 100 %, and every one of them sometimes stops answering. Treating
//! "no answer" or "no such field" as "not charging" is the bug this module ends:
//! here the absence of evidence produces [PowerState::Unknown], never a negative
//! claim.
//!
//! # Purity
//!
//! [resolve] is a pure function of (previous [Watch], [Signals], now). The clock
//! is a parameter and nothing here touches the OS, a file or a global, so the
//! whole state machine — including the hysteresis — is testable without
//! hardware. Hysteresis needs to remember how long a new verdict has been seen,
//! so the accumulator travels *inside* [Watch]; [Watch::state] is the six-state
//! value that gets persisted, and the rest is bookkeeping that a restart may
//! honestly forget.

use crate::model::PowerState;
use crate::samples::Trend;

/// The refresh cadence the thresholds below are tuned for. The machine does not
/// assume it (every window is measured from real timestamps), but the doc's
/// sample counts were chosen against 30 s.
pub const SAMPLE_CADENCE_MS: u64 = 30_000;

/// Entering `Charging`: 2 samples and 60 s (§4.3①: entry 60 s).
pub const ENTER_SAMPLES: u8 = 2;
pub const ENTER_MS: u64 = 60_000;

/// Entering `FullOnPower`: 2 samples and 120 s (§4.3②: entry 120 s).
pub const FULL_SAMPLES: u8 = 2;
pub const FULL_MS: u64 = 120_000;

/// Entering `PoweredIdle` / `Unplugged`: 3 samples and 90 s (§4.3③④).
pub const SETTLE_SAMPLES: u8 = 3;
pub const SETTLE_MS: u64 = 90_000;

/// Entering `Offline`: 2 samples and 60 s (§4.3⑤: a 2.4G device dozes off for
/// 44 s at a time, so one missed answer is not "offline").
pub const OFFLINE_SAMPLES: u8 = 2;
pub const OFFLINE_MS: u64 = 60_000;

/// `Unplugged` memory period (§4.3④): ten minutes without a fresh verdict and
/// "taken off" stops being a fact about now.
pub const UNPLUGGED_MEMORY_MS: u64 = 600_000;

/// How the bytes reach the device. It decides what "online" proves: a wire also
/// carries power, a receiver only proves the dongle is plugged in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// USB cable: the same physical act that makes it online also powers it.
    Wired,
    /// 2.4G receiver. `receiver_present` is the pairing-table evidence: a
    /// channel that answers "FF AA" while its product id still sits in the
    /// receiver's table is asleep, one with no slot is gone (§4.3⑤).
    Rf { receiver_present: bool },
    /// Bluetooth: Windows publishes a cached level and nothing about power.
    Bt,
}

impl Transport {
    /// Map the probe's `conn` string onto a transport, so the shell never has to
    /// know the enum's shape.
    pub fn from_conn(conn: &str, receiver_present: bool) -> Self {
        match conn {
            "usb" => Transport::Wired,
            "bt" => Transport::Bt,
            _ => Transport::Rf { receiver_present },
        }
    }
}

/// One normalised observation: exactly the signals §4.2 allows, no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signals {
    /// S3: did this pass get an answer (or does Windows say it is connected).
    pub online: bool,
    /// S1: the device's own charge bit. `None` means the protocol has no such
    /// field — it is never `Some(false)` standing in for "unknown".
    pub charge_flag: Option<bool>,
    /// The level this pass measured, or the cached last one.
    pub level: Option<u8>,
    /// S4: direction of the real samples, from [crate::samples::trend].
    pub trend: Option<Trend>,
    /// S5: the machine is on AC. A veto-only signal (§3 rule 3): it can never
    /// create evidence, and it must not veto a live USB port either (§5.1).
    pub ac: Option<bool>,
    pub transport: Transport,
}

impl Signals {
    /// A pass that reached the device, with no S1 and no trend yet.
    pub fn online(level: Option<u8>, transport: Transport) -> Self {
        Self {
            online: true,
            charge_flag: None,
            level,
            trend: None,
            ac: None,
            transport,
        }
    }

    /// A pass that could not reach the device.
    pub fn offline(transport: Transport) -> Self {
        Self {
            online: false,
            charge_flag: None,
            level: None,
            trend: None,
            ac: None,
            transport,
        }
    }
}

/// What one new verdict has to survive before it becomes the state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Streak {
    target: PowerState,
    samples: u8,
    first_ms: u64,
}

/// The six-state answer plus the hysteresis bookkeeping it needs.
///
/// [Watch::state] is the persisted value. Everything else — the streak, the
/// on-power history, the timestamp of the last real verdict — is memory that
/// makes the machine refuse to flap; a restart may lose it, and losing it only
/// means the next verdict has to be seen again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch {
    state: PowerState,
    /// When [Watch::state] was entered.
    since_ms: u64,
    /// When the device last gave a charge verdict that could carry evidence.
    evidence_ms: u64,
    /// It has been on power at least once. `Unplugged` needs this: "taken off"
    /// is a change, so a device that was never on may not claim it (§4.4).
    had_power: bool,
    streak: Option<Streak>,
}

impl Watch {
    /// A device we know nothing about yet.
    pub fn unknown() -> Self {
        Self::starting_at(PowerState::Unknown, 0)
    }

    /// Resume from a persisted state. The hysteresis memory starts empty, which
    /// is the honest cost of a restart.
    pub fn starting_at(state: PowerState, now_ms: u64) -> Self {
        Self {
            state,
            since_ms: now_ms,
            evidence_ms: now_ms,
            // `Unplugged` means "it was on power and is not now", so the history
            // it names is true by definition when it is resumed from disk.
            had_power: matches!(
                state,
                PowerState::Charging
                    | PowerState::FullOnPower
                    | PowerState::PoweredIdle
                    | PowerState::Unplugged
            ),
            streak: None,
        }
    }

    pub fn state(self) -> PowerState {
        self.state
    }

    pub fn since_ms(self) -> u64 {
        self.since_ms
    }

    pub fn evidence_ms(self) -> u64 {
        self.evidence_ms
    }

    /// It has been on power at least once this session.
    pub fn had_power(self) -> bool {
        self.had_power
    }
}

impl Default for Watch {
    fn default() -> Self {
        Self::unknown()
    }
}

/// One sample in, the next [Watch] out.
///
/// This is the only entry point, and it is pure: same inputs, same output.
pub fn resolve(prev: Watch, s: Signals, now_ms: u64) -> Watch {
    let mut next = prev;

    // ---- the device did not answer ---------------------------------------
    if !s.online {
        // A device that was never reached has no power history worth freezing,
        // and "no answer" is not "not charging": it stays Unknown.
        if matches!(next.state, PowerState::Unknown) {
            next.streak = None;
            return next;
        }
        // ⑤: "did not answer" is Offline only while the receiver still holds the
        // device's pairing slot. Without that evidence the hardware is gone, not
        // asleep, and an "已离线" row would keep describing something that is no
        // longer attached. (The probe cannot produce this today: a candidate only
        // exists because a slot or an answer backed it. The rule is here because
        // the transport carries the fact and a future scan must be able to use
        // it.)
        if matches!(
            s.transport,
            Transport::Rf {
                receiver_present: false
            }
        ) {
            advance(&mut next, PowerState::Unknown, now_ms);
            return next;
        }
        if next.state == PowerState::Offline {
            // Frozen: the last power verdict is kept, the age is on the device
            // row (`seen`) so the UI can say "已离线 · 上次 78%（12 分钟前）".
            next.streak = None;
            return next;
        }
        advance(&mut next, PowerState::Offline, now_ms);
        return next;
    }

    // ---- the device answered ---------------------------------------------
    let resuming = next.state == PowerState::Offline;
    // A charge verdict is fresh evidence, whichever way it points.
    if s.charge_flag.is_some() {
        next.evidence_ms = now_ms;
    }

    // ④'s memory period: "taken off" is inferred from a moment that has passed,
    // so ten minutes without a fresh verdict retires it.
    if next.state == PowerState::Unplugged
        && now_ms.saturating_sub(next.evidence_ms) > UNPLUGGED_MEMORY_MS
    {
        next.state = PowerState::Unknown;
        next.since_ms = now_ms;
        next.had_power = false;
        next.streak = None;
    }

    let mut target = verdict(&next, &s, resuming);

    // ④'s memory period, the other half: while a claim is inside its window it
    // is not withdrawn just because a pass carried no power evidence at all. It
    // is withdrawn by contrary evidence, or by the window expiring above.
    if next.state == PowerState::Unplugged
        && target == PowerState::Unknown
        && now_ms.saturating_sub(next.evidence_ms) <= UNPLUGGED_MEMORY_MS
    {
        target = PowerState::Unplugged;
    }

    if resuming {
        // ⑤: Offline ends on the first answer that comes back — waiting for a
        // second sample would keep a device that already answered in the dark.
        enter(&mut next, target, now_ms);
        return next;
    }

    // A charge bit that says "charging" is a statement, not an inference. The
    // 60 s dwell of ① exists so a *guess* (a level that rose) does not flap; a
    // device that reports the bit has already told us the fact at the moment it
    // happened, and waiting for a second sample is what made a mouse sit on its
    // pad for one refresh interval before the row showed a bolt.
    if s.charge_flag == Some(true)
        && target == PowerState::Charging
        && next.state != PowerState::Charging
    {
        enter(&mut next, target, now_ms);
        return next;
    }

    advance(&mut next, target, now_ms);
    next
}

/// What the available signals can prove about this one sample.
///
/// The order is the doc's: the device's own charge bit, then a rising level,
/// then an explicit "not charging", then a full level on proven power. Anything
/// left over is [PowerState::Unknown] — the state that exists so the app never
/// has to guess.
fn verdict(w: &Watch, s: &Signals, resuming: bool) -> PowerState {
    let wired = matches!(s.transport, Transport::Wired);
    let at_full = s.level == Some(100);
    let below_full = s.level.map(|level| level < 100).unwrap_or(true);
    let rising = matches!(s.trend, Some(Trend::Ascending));
    let falling = matches!(s.trend, Some(Trend::Falling));

    // S1, positive: the strongest single evidence there is. At 100 % the device
    // is on power and full, which is ② and not ① — this is what stops a mouse
    // on a charging pad from reading "charging" forever.
    //
    // Coming back from Offline we do not jump straight to FullOnPower (§4.4): the
    // 100 % we saw while it was away may be a cached number, so it has to be
    // re-earned from Charging.
    if s.charge_flag == Some(true) {
        if at_full && !resuming {
            return PowerState::FullOnPower;
        }
        return PowerState::Charging;
    }

    // S4, rising: a level going up while not full can only be a charger. This is
    // the one signal that rescues hardware with no charge bit at all (§3 rule 1).
    if rising && below_full {
        return PowerState::Charging;
    }

    // S4, falling: the pack is doing the work, so the device is not on power.
    if falling {
        return if w.had_power {
            PowerState::Unplugged
        } else {
            PowerState::Unknown
        };
    }

    // S1, negative: a positive statement, unlike `None`. Only this branch may
    // ever produce "not charging".
    if s.charge_flag == Some(false) {
        if wired {
            // §5.1: the wire that carries the data carries the power, so an
            // online wired device is on power — and it just said it is not
            // charging. That is ③ exactly.
            return PowerState::PoweredIdle;
        }
        // Wireless: online proves the receiver, not the mouse. If it was on
        // power before, "not charging" now means it left the pad (§5.4 row 4).
        return if w.had_power {
            PowerState::Unplugged
        } else {
            // No charge bit history and no proof of power: "已通电" would be a
            // guess and "已取下" needs a history it does not have. §4.4 forbids
            // inventing either.
            PowerState::Unknown
        };
    }

    // No charge bit at all. A full pack on a proven power path is ②; the wire is
    // proof (§5.1), and a machine on AC can only ever support that, never create
    // it (§3 rule 3), so the AC term appears only where it cannot upgrade a
    // wireless device on its own.
    if at_full && (wired || (w.had_power && s.ac != Some(false))) {
        return PowerState::FullOnPower;
    }

    // Everything else: no charge bit, no trend that survived the window, nothing
    // that proves power. This is the default state of the T7 GT and of every
    // Bluetooth device on this machine, and it is the point of the redesign.
    PowerState::Unknown
}

/// Enter `target` because its gate is satisfied.
fn enter(next: &mut Watch, target: PowerState, now_ms: u64) {
    if matches!(
        target,
        PowerState::Charging | PowerState::FullOnPower | PowerState::PoweredIdle
    ) {
        next.had_power = true;
    }
    if !matches!(target, PowerState::Offline | PowerState::Unknown) {
        next.evidence_ms = now_ms;
    }
    next.state = target;
    next.since_ms = now_ms;
    next.streak = None;
}

/// Count this sample towards `target` and move only when both conditions hold:
/// enough samples *and* enough wall clock.
fn advance(next: &mut Watch, target: PowerState, now_ms: u64) {
    if target == next.state {
        next.streak = None;
        return;
    }
    let (need_samples, need_ms) = gate(target);
    let streak = match next.streak {
        Some(streak) if streak.target == target => Streak {
            target,
            samples: streak.samples.saturating_add(1),
            first_ms: streak.first_ms,
        },
        _ => Streak {
            target,
            samples: 1,
            first_ms: now_ms,
        },
    };
    let ready =
        streak.samples >= need_samples && now_ms.saturating_sub(streak.first_ms) >= need_ms;
    next.streak = Some(streak);
    if ready {
        enter(next, target, now_ms);
    }
}

/// The per-target hysteresis window (§4.3). Entering a claim that needs more
/// evidence is slower than leaving it, so the UI never flickers.
fn gate(target: PowerState) -> (u8, u64) {
    match target {
        PowerState::Charging => (ENTER_SAMPLES, ENTER_MS),
        PowerState::FullOnPower => (FULL_SAMPLES, FULL_MS),
        PowerState::PoweredIdle | PowerState::Unplugged => (SETTLE_SAMPLES, SETTLE_MS),
        PowerState::Offline => (OFFLINE_SAMPLES, OFFLINE_MS),
        PowerState::Unknown => (1, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PowerState;

    const WIRE: Transport = Transport::Wired;
    const DONGLE: Transport = Transport::Rf {
        receiver_present: true,
    };

    fn wire(level: Option<u8>, flag: Option<bool>) -> Signals {
        Signals {
            charge_flag: flag,
            ..Signals::online(level, WIRE)
        }
    }

    fn rf(level: Option<u8>, flag: Option<bool>) -> Signals {
        Signals {
            charge_flag: flag,
            ..Signals::online(level, DONGLE)
        }
    }

    /// Feed one signal every 30 s, starting at t = 0, and stop at the last one.
    fn run(start: Watch, signals: &[Signals]) -> Watch {
        let mut watch = start;
        for (index, signal) in signals.iter().enumerate() {
            watch = resolve(watch, *signal, index as u64 * SAMPLE_CADENCE_MS);
        }
        watch
    }

    fn charge_at(level: u8) -> Signals {
        wire(Some(level), Some(true))
    }

    fn idle(level: u8) -> Signals {
        wire(Some(level), Some(false))
    }

    // ---- the table, row by row -------------------------------------------

    #[test]
    fn a_charge_bit_enters_charging_on_the_first_sample() {
        // A proven charge bit is evidence, not a guess: the row lights up on the
        // sample that carried it (0.6.0 waited for a second sample a minute
        // later, and with no timer running that second sample never came).
        let one = resolve(Watch::unknown(), charge_at(55), 0);
        assert_eq!(one.state(), PowerState::Charging);
    }

    #[test]
    fn a_rising_level_still_needs_two_samples_and_sixty_seconds() {
        // The dwell still guards every *inferred* charging verdict (§4.3①).
        fn rising(level: u8) -> Signals {
            Signals {
                trend: Some(Trend::Ascending),
                ..wire(Some(level), None)
            }
        }
        let one = resolve(Watch::unknown(), rising(55), 0);
        assert_eq!(one.state(), PowerState::Unknown);
        let one = resolve(one, rising(55), 30_000);
        assert_eq!(one.state(), PowerState::Unknown, "60 s not reached yet");
        let one = resolve(one, rising(55), 60_000);
        assert_eq!(one.state(), PowerState::Charging);
    }

    #[test]
    fn charging_holds_at_one_hundred_until_the_dwell_expires() {
        // 100 % with the charge bit set is ②, but only after 120 s: before that
        // the honest reading is still ①.
        let mut watch = run(Watch::unknown(), &[charge_at(99), charge_at(99), charge_at(99)]);
        assert_eq!(watch.state(), PowerState::Charging);
        for step in 1..=4 {
            watch = resolve(watch, charge_at(100), 60_000 + step * 30_000);
        }
        assert_eq!(watch.state(), PowerState::Charging, "90 s of full is not yet ②");
        watch = resolve(watch, charge_at(100), 60_000 + 5 * 30_000);
        assert_eq!(watch.state(), PowerState::FullOnPower);
    }

    #[test]
    fn full_on_power_exits_the_moment_the_level_drops() {
        let mut watch = Watch::starting_at(PowerState::FullOnPower, 0);
        watch = resolve(watch, charge_at(99), 30_000);
        // Exit is instant (§4.3②: 满 -> 不满 is a hard fact), but entering ①
        // again still needs its own gate.
        watch = resolve(watch, charge_at(99), 60_000);
        watch = resolve(watch, charge_at(99), 90_000);
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn powered_idle_needs_an_explicit_no_from_the_device() {
        // §4.3③: only S1 == Some(false) may enter this state. A wire alone, or a
        // `None`, may not.
        let mut watch = run(Watch::unknown(), &[wire(Some(80), None); 8]);
        assert_eq!(watch.state(), PowerState::Unknown, "no charge bit, no claim");

        watch = run(Watch::unknown(), &[idle(80); 4]);
        assert_eq!(watch.state(), PowerState::PoweredIdle);
    }

    #[test]
    fn unplugged_requires_having_been_on_power() {
        // A wireless device that never showed on-power evidence and reports "not
        // charging" is a battery device on a desk: we cannot say 已取下.
        let never = run(Watch::unknown(), &[rf(Some(60), Some(false)); 6]);
        assert_eq!(never.state(), PowerState::Unknown);

        // One that was charging and then reports "not charging" has left the pad.
        let mut watch = run(Watch::unknown(), &[rf(Some(60), Some(true)); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        for step in 0..4 {
            watch = resolve(watch, rf(Some(58), Some(false)), 90_000 + step * 30_000);
        }
        assert_eq!(watch.state(), PowerState::Unplugged);
    }

    #[test]
    fn offline_needs_two_missed_samples_and_freezes_the_verdict() {
        let mut watch = run(Watch::unknown(), &[charge_at(70); 3]);
        assert_eq!(watch.state(), PowerState::Charging);

        watch = resolve(watch, Signals::offline(WIRE), 90_000);
        assert_eq!(watch.state(), PowerState::Charging, "one miss is a doze");
        watch = resolve(watch, Signals::offline(WIRE), 120_000);
        assert_eq!(watch.state(), PowerState::Charging, "two samples is not 60 s");
        watch = resolve(watch, Signals::offline(WIRE), 150_000);
        assert_eq!(watch.state(), PowerState::Offline);
        assert!(watch.had_power(), "the on-power history survives the gap");

        // And one answer brings it back at once.
        watch = resolve(watch, charge_at(70), 180_000);
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn a_receiver_without_the_pairing_slot_means_absent_not_offline() {
        let mut watch = run(Watch::unknown(), &[charge_at(70); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        // The dongle no longer lists this device: nothing to be offline about.
        let gone = Signals::offline(Transport::Rf {
            receiver_present: false,
        });
        watch = resolve(watch, gone, 90_000);
        assert_eq!(watch.state(), PowerState::Unknown);
    }

    #[test]
    fn a_device_never_seen_stays_unknown_while_offline() {
        let mut watch = Watch::unknown();
        for step in 0..6 {
            watch = resolve(watch, Signals::offline(WIRE), step * 30_000);
        }
        assert_eq!(watch.state(), PowerState::Unknown);
    }

    #[test]
    fn unknown_never_becomes_not_charging_without_a_verdict() {
        // The red line. A protocol with no charge bit (T7, Bluetooth), an online
        // device, a level, a flat trend: none of it may ever produce "not
        // charging". There is no code path from `None` to ②③④.
        let mut watch = Watch::unknown();
        for step in 0..20u64 {
            watch = resolve(
                watch,
                Signals {
                    trend: Some(Trend::Flat),
                    ..Signals::online(Some(78), DONGLE)
                },
                step * 30_000,
            );
        }
        assert_eq!(watch.state(), PowerState::Unknown);
        assert!(!watch.had_power());

        // At 100 % on a dongle it is still not ②: nothing proves power.
        let mut watch = Watch::unknown();
        for step in 0..20u64 {
            watch = resolve(
                watch,
                Signals {
                    trend: Some(Trend::Flat),
                    ..Signals::online(Some(100), DONGLE)
                },
                step * 30_000,
            );
        }
        assert_eq!(watch.state(), PowerState::Unknown);
    }

    #[test]
    fn a_wire_at_one_hundred_is_full_on_power() {
        // §5.1: online + wired means physically plugged, so 100 % needs no charge
        // bit to be ②.
        let mut watch = Watch::unknown();
        for step in 0..6u64 {
            watch = resolve(watch, Signals::online(Some(100), WIRE), step * 30_000);
        }
        assert_eq!(watch.state(), PowerState::FullOnPower);
    }

    #[test]
    fn the_machine_ac_state_can_never_create_power_evidence() {
        // §3 rule 3: S5 is veto-only. On its own it must change nothing.
        let mut watch = Watch::unknown();
        for step in 0..20u64 {
            watch = resolve(
                watch,
                Signals {
                    ac: Some(true),
                    ..Signals::online(Some(64), DONGLE)
                },
                step * 30_000,
            );
        }
        assert_eq!(watch.state(), PowerState::Unknown);
    }

    #[test]
    fn a_rising_level_is_enough_without_a_charge_bit() {
        // S4 rescues hardware with no charge bit (§3 rule 1).
        let mut watch = Watch::unknown();
        for step in 0..4u64 {
            watch = resolve(
                watch,
                Signals {
                    trend: Some(Trend::Ascending),
                    ..Signals::online(Some(41 + step as u8), DONGLE)
                },
                step * 30_000,
            );
        }
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn a_falling_level_means_the_battery_is_doing_the_work() {
        // The device has no charge bit at all: the only evidence that it is off
        // power is the level going down.
        let mut watch = Watch::starting_at(PowerState::Charging, 0);
        // ④ still owns its own gate: "taken off" is a claim, so it needs the
        // 3-sample / 90 s window even when the level is plainly going down.
        for step in 0..4u64 {
            watch = resolve(
                watch,
                Signals {
                    trend: Some(Trend::Falling),
                    ..Signals::online(Some(69 - step as u8), DONGLE)
                },
                30_000 + step * 30_000,
            );
        }
        assert_eq!(watch.state(), PowerState::Unplugged);
    }

    #[test]
    fn a_device_woken_from_offline_may_not_jump_to_full() {
        // §4.4: the 100 % seen while it was away may be a cached number.
        let mut watch = Watch::starting_at(PowerState::Offline, 0);
        watch = resolve(watch, charge_at(100), 30_000);
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn unplugged_retires_after_ten_minutes_without_a_verdict() {
        let mut watch = Watch::starting_at(PowerState::Unplugged, 0);
        // The device keeps answering but has lost its charge bit: no fresh
        // verdict, so the claim has to expire.
        watch = resolve(watch, rf(Some(50), None), 300_000);
        assert_eq!(watch.state(), PowerState::Unplugged, "still inside the window");
        watch = resolve(watch, rf(Some(50), None), UNPLUGGED_MEMORY_MS + 1);
        assert_eq!(watch.state(), PowerState::Unknown);
        assert!(!watch.had_power());
    }

    #[test]
    fn a_sustained_verdict_keeps_unplugged_alive() {
        let mut watch = Watch::starting_at(PowerState::Unplugged, 0);
        for step in 1..40u64 {
            watch = resolve(watch, rf(Some(50), Some(false)), step * 30_000);
        }
        assert_eq!(watch.state(), PowerState::Unplugged);
    }

    #[test]
    fn leaving_charging_slower_than_entering_it() {
        // §4.3①: exit needs 3 samples and 90 s, so the UI does not flash.
        let mut watch = run(Watch::unknown(), &[charge_at(60); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        watch = resolve(watch, idle(60), 90_000);
        assert_eq!(watch.state(), PowerState::Charging);
        watch = resolve(watch, idle(60), 120_000);
        assert_eq!(watch.state(), PowerState::Charging, "two samples is not three");
        watch = resolve(watch, idle(60), 180_000);
        assert_eq!(watch.state(), PowerState::PoweredIdle);
    }

    #[test]
    fn a_flicker_of_one_sample_never_moves_the_state() {
        let mut watch = run(Watch::unknown(), &[charge_at(60); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        // One "not charging" answer, then back to charging: no visible change.
        watch = resolve(watch, idle(60), 90_000);
        watch = resolve(watch, charge_at(60), 120_000);
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn resolve_is_pure_and_idempotent_for_one_window() {
        let prev = Watch::starting_at(PowerState::Offline, 0);
        let first = resolve(prev, charge_at(50), 30_000);
        let second = resolve(prev, charge_at(50), 30_000);
        assert_eq!(first, second, "same inputs, same output");
        // And a state that is already right does not move or age.
        let steady = resolve(first, charge_at(50), 60_000);
        assert_eq!(steady.state(), first.state());
        assert_eq!(steady.since_ms(), first.since_ms());
    }

    #[test]
    fn every_state_has_a_phrase_and_only_one_draws_a_bolt() {
        for state in [
            PowerState::Charging,
            PowerState::FullOnPower,
            PowerState::PoweredIdle,
            PowerState::Unplugged,
            PowerState::Offline,
            PowerState::Unknown,
        ] {
            assert!(state.power_key().starts_with("pw"));
            assert_eq!(state.is_charging(), state == PowerState::Charging);
        }
    }

    #[test]
    fn an_old_state_file_reads_back_as_unknown() {
        // The bug in one line: no `power` field must never mean "not charging".
        let raw = r#"{"id":"d1","name":{"zh":"a","en":"a"},"brand":"rog","type":"mouse",
            "conn":"rf","bt":"2.4G","battery":80,"charging":false,"asleep":false,
            "pinned":false,"trust":"verified","drain":1.0,"provider":"test",
            "vidpid":"0B05:1ACE","seen":0}"#;
        let device: crate::model::Device = serde_json::from_str(raw).expect("old row");
        assert_eq!(device.power, PowerState::Unknown);
    }
}
