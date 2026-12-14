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

/// Entering `Offline` is a statement about time, not about samples: a row that
/// has stopped answering for this long is gone. Three minutes is longer than the
/// 44 s doze a 2.4G channel takes (measured: five answers in 24 s, then two
/// misses), so a sleeping device is not dragged out of its claim, and it is short
/// enough that the row cannot sit on a stale verdict for a whole refresh cycle.
pub const OFFLINE_MS: u64 = 180_000;

/// How long a `Charging` / `FullOnPower` claim may outlive the last power
/// evidence when the device has stopped answering.
///
/// Three minutes, mirroring the freshness ladder the vendor tools use (BatteryHub:
/// "delayed" at 3 min or two poll intervals, "stale" at 10 min or three): a reading
/// that old may describe the past, and a past reading must never back a claim
/// about now.
///
/// Without this a claim could survive forever: the entry gate needs consecutive
/// samples, a missing answer never advances a streak, and a 2.4G channel that
/// answers three times out of four never lets the exit gate complete. Because it
/// is checked before the [OFFLINE_MS] silence rule, a charge claim that loses its
/// device ends in `Unplugged` (the honest "it is off power now") instead of an
/// `Offline` row that still hides a stale bolt behind it.
pub const CHARGE_STALE_MS: u64 = 180_000;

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
    /// When this device last answered. Zero means "never in this process": the
    /// sentinel the machine uses to tell a device it has simply not met yet from
    /// one that answered and then went quiet. Memory only.
    last_answer_ms: u64,
    /// 上一轮这条链路是什么。有线链路既是数据也是供电（§5.1），所以「上一轮
    /// 还是有线、这一轮不是」就是「线被拔了」的直接证据，不必再等陈旧窗。
    /// 只存内存：重启后第一次采样没有「上一轮」，那时按老规则走。
    last_transport: Option<Transport>,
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
            // A resumed row starts its silence clock now: the gap while the app
            // was closed says nothing about the device that is attached now.
            last_answer_ms: now_ms,
            last_transport: None,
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

    /// When this device last answered, or 0 when it never has in this process.
    pub fn last_answer_ms(self) -> u64 {
        self.last_answer_ms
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
    // 判断要用「这一轮之前」的链路，所以先算完再记下这一轮的。
    let mut next = resolve_impl(prev, s, now_ms);
    next.last_transport = Some(s.transport);
    next
}

fn resolve_impl(prev: Watch, s: Signals, now_ms: u64) -> Watch {
    let mut next = prev;

    // An answer is the one thing that proves the device is here, and it is what
    // every silence rule below measures its window from.
    if !s.online {
        return absent(next, s, now_ms);
    }
    next.last_answer_ms = now_ms;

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

    // ② A device that contradicts its own claim is believed on the sample that
    // carried the contradiction: "not charging" from the device's own bit, or a
    // pack that is measurably falling, cannot both be true with a live
    // `Charging` verdict.
    //
    // The 90 s exit window exists so a *guess* is not withdrawn on noise. Here
    // the device spoke, and the window was doing real damage: with a 75 % answer
    // rate one FF AA in the middle of it restarted the whole count, so a mouse
    // whose cable had been pulled kept its bolt for as long as the misses kept
    // coming. The destination is whatever this sample proves (a wire that says
    // "not charging" is still ③, §5.1); only the timing changes.
    if matches!(
        next.state,
        PowerState::Charging | PowerState::FullOnPower
    ) && (s.charge_flag == Some(false) || matches!(s.trend, Some(Trend::Falling)))
        && target != next.state
    {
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

    // The same is true of the negative bit, and it is what separates "已通电"
    // from a guess. A wired device whose own byte says it is not charging has
    // told us it is on the cable but not drawing: that is ③, and it is a
    // statement about *now*, not an inference from a level that happened to
    // move. Applying it on this sample is what lets 已通电 appear the moment the
    // pack tops out or the firmware stops charging, instead of after the 90 s
    // settle that exists only to damp a guess.
    if s.charge_flag == Some(false) && target != next.state {
        enter(&mut next, target, now_ms);
        return next;
    }

    advance(&mut next, target, now_ms);
    next
}

/// One pass that did not reach the device.
///
/// The rule that shapes the whole function: a missing answer is not a verdict.
/// It may retire a claim once the *hardware* is gone (a wire, a receiver slot) or
/// once the claim has gone stale, but it never counts against a dwell that is
/// still being earned, and it never resets one.
///
/// Before this split every FF AA of a 2.4G channel called `advance(Offline)`,
/// whose first act is to clear the streak. With a measured 75 % answer rate and a
/// 60 s timer, the three consecutive samples that `PoweredIdle` / `Unplugged`
/// need were almost never reached, and a "charging" claim could survive for as
/// long as the misses kept coming. Absence of evidence now only ever moves the
/// clock forward.
fn absent(mut next: Watch, s: Signals, now_ms: u64) -> Watch {
    // ⑤: "did not answer" is Offline only while the receiver still holds the
    // device's pairing slot. Without that evidence the hardware is gone, not
    // asleep, and an "已离线" row would keep describing something that is no
    // longer attached. (The probe cannot produce this today: a candidate only
    // exists because a slot or an answer backed it. The rule is here because the
    // transport carries the fact and a future scan must be able to use it.)
    if matches!(
        s.transport,
        Transport::Rf {
            receiver_present: false
        }
    ) {
        advance(&mut next, PowerState::Unknown, now_ms);
        return next;
    }

    // 上一轮还是有线、这一轮换了链路（或有线端点整个消失）：那根线被拔了。
    // 有线链路既是数据也是供电，换掉它等于断电，不必再等 CHARGE_STALE_MS。
    // 没有这一条时，拔线后要整整三分钟才撤掉「充电中」，期间充电视角投影
    // 还会按旧速率把电量往上推（实测 66 → 77）。
    if matches!(next.last_transport, Some(Transport::Wired))
        && !matches!(s.transport, Transport::Wired)
    {
        next.streak = None;
        let target = if next.had_power {
            PowerState::Unplugged
        } else {
            PowerState::Offline
        };
        enter(&mut next, target, now_ms);
        return next;
    }

    // A device this process has never heard from has no verdict worth freezing,
    // and "no answer" is not "not charging": it stays Unknown. A streak that is
    // being earned survives the gap untouched.
    if next.last_answer_ms == 0 && next.state == PowerState::Unknown && !next.had_power {
        return next;
    }

    // The wire carries the data *and* the power, so a wired endpoint that stops
    // answering has been unplugged: the physical link every claim rested on is
    // gone. Waiting for two samples and a minute kept a stale bolt on screen for
    // exactly that minute (§5.1).
    if matches!(s.transport, Transport::Wired) {
        next.streak = None;
        let target = if next.had_power {
            PowerState::Unplugged
        } else {
            PowerState::Offline
        };
        enter(&mut next, target, now_ms);
        return next;
    }

    // A charge claim may not outlive its evidence by more than a few minutes,
    // even when the silence rules below have not fired yet.
    if matches!(
        next.state,
        PowerState::Charging | PowerState::FullOnPower
    ) && now_ms.saturating_sub(next.evidence_ms) >= CHARGE_STALE_MS
    {
        let target = if next.had_power {
            PowerState::Unplugged
        } else {
            PowerState::Unknown
        };
        enter(&mut next, target, now_ms);
        return next;
    }

    if next.state == PowerState::Offline {
        // Frozen: the last power verdict is kept, the age is on the device row
        // (`seen`) so the UI can say "已离线 · 上次 78%（12 分钟前）".
        next.streak = None;
        return next;
    }

    // Rf with a slot, or Bt: it is the *answer* that is missing, not a contrary
    // fact, so the state and the dwell keep what they have and only the clock can
    // retire them.
    if now_ms.saturating_sub(next.last_answer_ms) >= OFFLINE_MS {
        enter(&mut next, PowerState::Offline, now_ms);
    }
    next
}

/// What the available signals can prove about this one sample.
///
/// The order is the doc's, with one addition at the top: a device that
/// contradicts a live charge claim is answered first, so the contradiction is
/// what the sample means instead of something the remaining rules have to
/// out-vote. Anything left over is [PowerState::Unknown] — the state that exists
/// so the app never has to guess.
fn verdict(w: &Watch, s: &Signals, resuming: bool) -> PowerState {
    let wired = matches!(s.transport, Transport::Wired);
    let at_full = s.level == Some(100);
    let below_full = s.level.map(|level| level < 100).unwrap_or(true);
    let rising = matches!(s.trend, Some(Trend::Ascending));
    let falling = matches!(s.trend, Some(Trend::Falling));

    // ② Contrary evidence against a live charge claim. A pack cannot fall while
    // it charges, and a device that says "not charging" is not charging: either
    // fact settles the sample. Where the claim ends up is decided by the same
    // rules every other sample uses — a wire that says "not charging" is still on
    // power (§5.1), a receiver that says it is not.
    if matches!(w.state, PowerState::Charging | PowerState::FullOnPower) {
        if s.charge_flag == Some(false) {
            return not_charging(w, wired);
        }
        if falling {
            return off_power(w);
        }
    }

    // ③ S1, positive: the strongest single evidence there is. At 100 % the
    // device is on power and full, which is ② and not ① — this is what stops a
    // mouse on a charging pad from reading "charging" forever.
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

    // ⑥ S1, negative — 排在 ④ 前面。设备自己说「不在充电」是**明确陈述**，
    // 而 rising 是推断（6 小时内的上升记忆）。两者冲突时以前让 rising 赢：
    // 鼠标插线充到 66% 后拔线回到接收器，charge_flag=Some(false) 判「未充电」，
    // 下一轮 rising 又判「充电中」，状态在两者之间反复翻转 —— 界面上就是
    // 充电闪电以毫秒级一帧一帧地抽搐（2026-12-14 用户实测）。
    // 只有 `None`（没有充电位的硬件，如西伯利亚 T7）才允许 rising 下结论。
    if s.charge_flag == Some(false) {
        return not_charging(w, wired);
    }

    // ④ S4, rising: a level going up while not full can only be a charger. This
    // is the one signal that rescues hardware with no charge bit at all
    // (§3 rule 1).
    if rising && below_full {
        return PowerState::Charging;
    }

    // ⑤ S4, falling: the pack is doing the work, so the device is not on power.
    if falling {
        return off_power(w);
    }

    // ⑦ No charge bit at all. A full pack on a proven power path is ②; the wire
    // is proof (§5.1), and a machine on AC can only ever support that, never
    // create it (§3 rule 3), so the AC term appears only where it cannot upgrade
    // a wireless device on its own.
    if at_full && (wired || (w.had_power && s.ac != Some(false))) {
        return PowerState::FullOnPower;
    }

    // ⑧ Everything else: no charge bit, no trend that survived the window,
    // nothing that proves power. This is the default state of the T7 GT and of
    // every Bluetooth device on this machine, and it is the point of the
    // redesign.
    PowerState::Unknown
}

/// What the device's own "not charging" means for an online device.
fn not_charging(w: &Watch, wired: bool) -> PowerState {
    if wired {
        // §5.1: the wire that carries the data carries the power, so an online
        // wired device is on power — and it just said it is not charging. That is
        // ③ exactly: "已通电", never "已取下" while the cable is in.
        return PowerState::PoweredIdle;
    }
    if w.had_power {
        // Wireless: online proves the receiver, not the mouse. If it was on power
        // before, "not charging" now means it left the pad (§5.4 row 4).
        return PowerState::Unplugged;
    }
    // No charge bit history and no proof of power: "已通电" would be a guess and
    // "已取下" needs a history it does not have. §4.4 forbids inventing either.
    PowerState::Unknown
}

/// The device is off power: "taken off" once it has been on power, otherwise
/// nothing at all.
fn off_power(w: &Watch) -> PowerState {
    if w.had_power {
        PowerState::Unplugged
    } else {
        PowerState::Unknown
    }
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
        // `Offline` is entered by the silence rule in [absent], never earned
        // sample by sample, so a gate here would be dead weight.
        PowerState::Offline => (1, 0),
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
    fn a_wired_device_that_stops_answering_is_unplugged_at_once() {
        // The wire carries the data *and* the power, so a wired endpoint that
        // stops answering has been pulled. The old rule waited two samples and a
        // minute and then only reached Offline, which froze the claim it should
        // have withdrawn.
        let mut watch = run(Watch::unknown(), &[charge_at(70); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        watch = resolve(watch, Signals::offline(WIRE), 90_000);
        assert_eq!(watch.state(), PowerState::Unplugged, "the plug is the verdict");
        assert!(watch.had_power(), "the on-power history survives the gap");

        // The same rule retires a live ③, not only a bolt.
        let mut idle = Watch::starting_at(PowerState::PoweredIdle, 0);
        idle = resolve(idle, Signals::offline(WIRE), 30_000);
        assert_eq!(idle.state(), PowerState::Unplugged);
    }

    #[test]
    fn a_receiver_row_goes_offline_after_three_minutes_of_silence() {
        // ⑤ for a 2.4G channel that still has its pairing slot: the device is
        // asleep or switched off, not detached. The window is measured from the
        // last *answer*, so a miss never shortens it.
        let mut watch = run(Watch::unknown(), &[rf(Some(70), None); 3]);
        assert_eq!(watch.state(), PowerState::Unknown);
        watch = resolve(watch, Signals::offline(DONGLE), 90_000);
        watch = resolve(watch, Signals::offline(DONGLE), 150_000);
        assert_eq!(watch.state(), PowerState::Unknown, "still inside OFFLINE_MS");
        watch = resolve(watch, Signals::offline(DONGLE), 60_000 + OFFLINE_MS);
        assert_eq!(watch.state(), PowerState::Offline);

        // And one answer brings it back at once, without a second sample.
        watch = resolve(watch, rf(Some(70), None), 60_000 + OFFLINE_MS + 30_000);
        assert_eq!(watch.state(), PowerState::Unknown);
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
    fn a_device_that_says_not_charging_leaves_charging_on_the_same_sample() {
        // ②: the device's own bit is a statement, not an inference. The 90 s exit
        // window belongs to guesses; on an explicit "not charging" it was letting
        // the bolt outlive the cable by minutes, and one FF AA in the middle
        // restarted it.
        let watch = run(Watch::unknown(), &[charge_at(60); 3]);
        assert_eq!(watch.state(), PowerState::Charging);

        // Wireless: it left the pad, so one sample is enough.
        let wireless = resolve(watch, rf(Some(58), Some(false)), 90_000);
        assert_eq!(wireless.state(), PowerState::Unplugged, "one sample is enough");

        // Wired: the cable is still in, so the honest answer is ③, not ④.
        let wired = resolve(watch, idle(60), 90_000);
        assert_eq!(
            wired.state(),
            PowerState::PoweredIdle,
            "the wire is still power (§5.1)"
        );
    }

    #[test]
    fn a_falling_level_contradicts_a_stuck_charge_bit() {
        // ②: a pack cannot fall while it charges. The bit is stuck (the ASUS
        // receiver reports "charging" on its pad even at 100 %) but the measured
        // levels are not, and a measurement outranks a stale bit.
        let mut watch = Watch::starting_at(PowerState::Charging, 0);
        watch = resolve(
            watch,
            Signals {
                charge_flag: Some(true),
                trend: Some(Trend::Falling),
                ..Signals::online(Some(64), DONGLE)
            },
            30_000,
        );
        assert_eq!(watch.state(), PowerState::Unplugged);
        assert!(watch.had_power());
    }

    #[test]
    fn a_full_pack_that_stops_charging_leaves_full_on_power_at_once() {
        // FullOnPower is a claim too. The same contrary bit that withdraws a live
        // ① withdraws ②, on the sample that carries it — always full while the
        // cable was cut is the other way a bolt outlived its evidence.
        let mut watch = Watch::starting_at(PowerState::FullOnPower, 0);
        watch = resolve(watch, rf(Some(99), Some(false)), 30_000);
        assert_eq!(watch.state(), PowerState::Unplugged);
    }

    #[test]
    fn a_one_sample_contradiction_shows_and_the_next_answer_restores_it() {
        // The price of believing the device immediately: one contrary sample is
        // visible. It is the right price — the alternative was a claim that
        // outlived its evidence by minutes — and the next real answer puts the
        // bolt back without a dwell.
        let mut watch = run(Watch::unknown(), &[charge_at(60); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        watch = resolve(watch, idle(60), 90_000);
        assert_eq!(watch.state(), PowerState::PoweredIdle);
        watch = resolve(watch, charge_at(60), 120_000);
        assert_eq!(watch.state(), PowerState::Charging);
    }

    #[test]
    fn a_miss_between_two_answers_does_not_reset_the_dwell() {
        // Root cause 1 in one test: this mouse answers about three scans out of
        // four (measured: 6 of 8). A miss used to call `advance(Offline)`, whose
        // first act is to clear the streak, so a 60 s entry gate could never be
        // satisfied — and its absence also reset whatever claim was being left.
        fn rising(level: u8) -> Signals {
            Signals {
                trend: Some(Trend::Ascending),
                ..rf(Some(level), None)
            }
        }
        let mut watch = resolve(Watch::unknown(), rising(55), 0);
        assert_eq!(watch.state(), PowerState::Unknown, "one sample is not the gate");
        watch = resolve(watch, Signals::offline(DONGLE), 30_000);
        assert_eq!(watch.state(), PowerState::Unknown, "a miss is not a verdict");
        watch = resolve(watch, rising(55), 60_000);
        assert_eq!(
            watch.state(),
            PowerState::Charging,
            "the two-sample / 60 s gate completed straight through the miss"
        );
    }

    #[test]
    fn a_pulled_wire_retires_the_charge_claim_on_the_same_sample() {
        // 插着线在充电，然后线被拔掉、键盘换回无线。同一次采样就该撤掉充电：
        // 以前要等 CHARGE_STALE_MS（3 分钟），那三分钟里充电视角投影会把
        // 电量按旧速率往上推（实测 66 → 71 → 77，全部标「估算」）。
        const T0: u64 = 1_000;
        let charging = Signals {
            charge_flag: Some(true),
            ..Signals::online(Some(66), Transport::Wired)
        };
        let mut watch = resolve(Watch::unknown(), charging, T0);
        assert_eq!(watch.state(), PowerState::Charging);

        let pulled = Signals::offline(Transport::Rf {
            receiver_present: true,
        });
        watch = resolve(watch, pulled, T0 + 600);
        assert_eq!(
            watch.state(),
            PowerState::Unplugged,
            "a wired link that disappears is a pulled cable, not a stale claim"
        );
    }

    #[test]
    fn a_stale_charging_claim_is_retired_without_a_contradiction() {
        // Root cause 4: nothing used to retire a bolt when the device simply
        // stopped answering, because a missing answer never advances a streak.
        // A3 covers the ordinary sequence (the row is Offline after OFFLINE_MS);
        // this is the backstop the lead asked for: one pass arriving after a long
        // gap — a suspended process, a stalled watcher, a laptop resume — must not
        // find the old claim still standing.
        let watch = run(Watch::unknown(), &[charge_at(80); 3]);
        assert_eq!(watch.state(), PowerState::Charging);
        let stale = resolve(
            watch,
            Signals::offline(DONGLE),
            60_000 + CHARGE_STALE_MS + 1,
        );
        assert_eq!(
            stale.state(),
            PowerState::Unplugged,
            "a stale claim may not outlive its evidence"
        );
        assert!(stale.had_power());
    }

    /// The device's own "not charging" is a statement, not a guess: a wired row
    /// must say 已通电 on the same sample instead of after the 90 s settle.
    #[test]
    fn a_wired_not_charging_statement_shows_powered_idle_at_once() {
        let watch = Watch::starting_at(PowerState::Charging, 0);
        let out = resolve(watch, wire(Some(80), Some(false)), 30_000);
        assert_eq!(out.state, PowerState::PoweredIdle);
    }

    /// The negative bit never invents a claim out of nothing: a row that has
    /// never been on power and has no wire stays Unknown.
    #[test]
    fn a_negative_bit_on_nothing_is_still_nothing() {
        let out = resolve(Watch::unknown(), rf(Some(80), Some(false)), 30_000);
        assert_eq!(out.state(), PowerState::Unknown);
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