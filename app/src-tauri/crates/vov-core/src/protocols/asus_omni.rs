//! ASUS ROG Omni receiver reader (0B05:1ACE).
//!
//! Read-only: this driver only ever emits the three vendor *queries* documented
//! below. It never writes a lighting, DPI, polling-rate, macro or firmware
//! command, and a response it does not recognise becomes an [Error] instead of a
//! guessed number.
//!
//! # Channels
//!
//! The MI_02 function of the receiver exposes three 64-byte vendor collections,
//! each with its own numbered report id:
//!
//! | collection | usage page | report id | query the host writes     |
//! | ---------- | ---------- | --------- | ------------------------- |
//! | col01      | 0xFF02     | 0x01      | `01 A0 00 00` (pairing)   |
//! | col02      | 0xFF00     | 0x02      | `02 12 01` (keyboard)     |
//! | col03      | 0xFF01     | 0x03      | `03 12 07` (mouse)        |
//!
//! Verified on the machine this repository runs on: eight HID collections report
//! 0B05:1ACE, and the three MI_02 collections above answer with a 64-byte input
//! and a 64-byte output report. The other five are non-vendor collections
//! (0xFFC0..0xFFC2, 0x000C:0001, 0x0001:0x0080) and carry no battery.
//!
//! # Response layout (offsets include the report id in byte 0)
//!
//! A channel answers when report[1] == 0x12 and report[2] == sub. Anything else
//! is rejected. report[1..=2] == FF AA means *the device did not answer* (asleep
//! or switched off). That is not 0%: it becomes [Error::NoReading], and
//! [is_no_answer] lets a caller keep the previous value greyed out instead of
//! dropping it.
//!
//! Battery and charging offsets differ per device class, and three model families
//! move the battery byte again:
//!
//! | model           | battery | charging    | source                 |
//! | --------------- | ------- | ----------- | ---------------------- |
//! | keyboard        | [6]     | [9] == 1    | hardware + BatteryHub  |
//! | Falchion series | [11]    | [9] == 1    | documented, not tested |
//! | mouse           | [5]     | [10] != 0   | hardware + BatteryHub  |
//! | Strix Carry     | [7]     | [10] != 0   | documented, not tested |
//! | older mice      | [5]     | [10] != 0   | documented, not tested |
//!
//! The older-mouse layout reports a coarse step in 0..=4 which is multiplied by
//! 25; it is opt-in through [Model::LegacyMouse], because a mouse that really sits
//! at 3% puts the same byte on the wire and the two cannot be told apart.
//!
//! 0xFE is the "unknown" sentinel and 0 means "no reading" on both classes; both
//! become [Error::NoReading], never 0%.
//!
//! # The pairing table
//!
//! The 0xFF02 collection answers `01 A0 00 00` with a 64-byte table: byte 2 is
//! a status, byte 3 is the slot count, and the slots start at byte 5, four bytes
//! each, holding a little-endian product id. The scan stops at the first zero
//! product id. See [parse_pairing] and [parse_paired].
//!
//! There is no product-id table in this crate, so the driver never guesses a model
//! from a PID: the caller either accepts the channel default or names the model
//! explicitly with [Driver::set_model] / [Model::from_name].

use super::{Error, Reading, Step};

pub const ID: &str = "asus-omni";

/// ASUSTeK Computer Inc.
pub const VID_ASUS: u16 = 0x0B05;
/// ROG OMNI RECEIVER.
pub const PID_OMNI_RECEIVER: u16 = 0x1ACE;
/// ROG SPEEDNOVA 8K receiver. Its keyboard channel uses the same numbered
/// `02 12 01` exchange on FF00:0001 as the OMNI receiver; the mouse channel is
/// handled by the dedicated ROG mouse reader.
pub const PID_SPEEDNOVA_8K: u16 = 0x1AD0;
/// 有线直连的 Azoth X 键盘（插 USB 线时它自己出现，不再经接收器）。
/// 实测（2026-12-14）：0xFF00 / usage 1 / 65 字节，**report id 0x00**，
/// 其余字节与接收器的键盘通道完全一致（`00 12 01 00 00 00 42 …`）。
pub const PID_WIRED_KEYBOARD: u16 = 0x1C24;
/// 有线直连的 Gladius III AimPoint 鼠标（插 USB 线时出现）。
/// 实测（2026-12-14）：0xFF01 / usage 1 / 65 字节，**report id 0x00**，
/// 报文 `00 12 07 00 00 3E 02 14 3F 10 01 …` —— 0x3E = 62%，
/// 与接收器鼠标通道的 `03 12 07 …` 只差第一个字节。
pub const PID_WIRED_MOUSE: u16 = 0x1A70;
/// 有线键盘的 report id（接收器是 0x02 / 0x03，见 REPORT_KEYBOARD）。
pub const REPORT_WIRED: u8 = 0x00;

/// Keyboard channel (col02).
pub const PAGE_KEYBOARD: u16 = 0xFF00;
/// Mouse channel (col03).
pub const PAGE_MOUSE: u16 = 0xFF01;
/// Receiver pairing table (col01).
pub const PAGE_PAIRING: u16 = 0xFF02;

pub const REPORT_KEYBOARD: u8 = 0x02;
pub const REPORT_MOUSE: u8 = 0x03;
pub const REPORT_PAIRING: u8 = 0x01;

/// Opcode of a battery query and of its answer.
pub const OPCODE_QUERY: u8 = 0x12;
/// Opcode of the pairing-table query and of its answer.
pub const OPCODE_PAIRING: u8 = 0xA0;

pub const SUB_KEYBOARD: u8 = 0x01;
pub const SUB_MOUSE: u8 = 0x07;

/// Report length of every vendor channel, report id included.
pub const REPORT_LEN: usize = 64;
/// A narrow answer is a protocol failure: BatteryHub treats fewer than 11 bytes as
/// failed, and both channel layouts read at most byte 10.
pub const MIN_REPORT_LEN: usize = 11;
/// The two bytes that mean "the device did not answer".
pub const NO_ANSWER: [u8; 2] = [0xFF, 0xAA];
/// Sentinel for "the device has no level to report".
pub const LEVEL_UNKNOWN: u8 = 0xFE;

/// First byte of the pairing table that holds a slot.
pub const PAIRING_SLOT_START: usize = 5;
pub const PAIRING_SLOT_LEN: usize = 4;

/// One of the three vendor collections of the receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// The receiver's pairing table: which devices it holds, no battery.
    Pairing,
    Keyboard,
    Mouse,
}

impl Channel {
    /// The channel a collection's usage page belongs to, if any.
    pub fn from_usage_page(page: u16) -> Option<Self> {
        match page {
            PAGE_PAIRING => Some(Channel::Pairing),
            PAGE_KEYBOARD => Some(Channel::Keyboard),
            PAGE_MOUSE => Some(Channel::Mouse),
            _ => None,
        }
    }

    pub fn usage_page(self) -> u16 {
        match self {
            Channel::Pairing => PAGE_PAIRING,
            Channel::Keyboard => PAGE_KEYBOARD,
            Channel::Mouse => PAGE_MOUSE,
        }
    }

    /// The report id this collection declares.
    pub fn report_id(self) -> u8 {
        match self {
            Channel::Pairing => REPORT_PAIRING,
            Channel::Keyboard => REPORT_KEYBOARD,
            Channel::Mouse => REPORT_MOUSE,
        }
    }

    /// The report[2] sub-command of a battery answer. The pairing table has no
    /// sub-command; its second byte echoes the 0xA0 opcode instead.
    pub fn sub(self) -> Option<u8> {
        match self {
            Channel::Pairing => None,
            Channel::Keyboard => Some(SUB_KEYBOARD),
            Channel::Mouse => Some(SUB_MOUSE),
        }
    }

    /// Short ASCII name for a [Reading::note] or the state log.
    pub fn name(self) -> &'static str {
        match self {
            Channel::Pairing => "pairing",
            Channel::Keyboard => "keyboard",
            Channel::Mouse => "mouse",
        }
    }

    /// The usage page a report id is written to, for a report that already
    /// arrived and whose collection path is no longer known.
    pub fn page_for_report_id(report_id: u8) -> Option<u16> {
        match report_id {
            REPORT_PAIRING => Some(PAGE_PAIRING),
            REPORT_KEYBOARD => Some(PAGE_KEYBOARD),
            REPORT_MOUSE => Some(PAGE_MOUSE),
            _ => None,
        }
    }
}

/// Where a device class keeps its level and its charging flag.
///
/// The channel default is what the hardware answered on this machine. The three
/// model variants come from the protocol research (docs/legacy-research-rog.md,
/// section 1.2): only the battery byte moves for those families, and no hardware
/// for them was available here, so the charging byte stays at the channel's offset
/// and the whole variant is documented rather than measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Keyboard channel default: level [6], charging [9] == 1.
    Keyboard,
    /// Falchion family keyboards: level [11], charging [9] == 1.
    ///
    /// Documented only; no Falchion was available to confirm the layout.
    Falchion,
    /// Mouse channel default: level [5], charging [10] != 0.
    Mouse,
    /// Strix Carry: level [7], charging [10] != 0.
    ///
    /// Documented only; no Strix Carry was available to confirm the layout.
    StrixCarry,
    /// Older mice that report a coarse step in 0..=4, multiplied by 25.
    ///
    /// Opt-in: a modern mouse that really sits at 3% puts the same 0x03 on the
    /// wire, so this layout is never selected automatically.
    LegacyMouse,
}

impl Model {
    /// The channel default for a collection. The pairing table has no model.
    pub fn default_for(channel: Channel) -> Option<Self> {
        match channel {
            Channel::Pairing => None,
            Channel::Keyboard => Some(Model::Keyboard),
            Channel::Mouse => Some(Model::Mouse),
        }
    }

    /// Naming heuristic for the three exceptions, mirroring the way the rest of
    /// the tree turns a product name into a device kind. A name that matches
    /// nothing returns None so the caller keeps the channel default instead of
    /// inventing a layout.
    pub fn from_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if lower.contains("falchion") {
            return Some(Model::Falchion);
        }
        if lower.contains("strix carry") {
            return Some(Model::StrixCarry);
        }
        None
    }

    pub fn channel(self) -> Channel {
        match self {
            Model::Keyboard | Model::Falchion => Channel::Keyboard,
            Model::Mouse | Model::StrixCarry | Model::LegacyMouse => Channel::Mouse,
        }
    }

    /// Index of the battery byte, report id included.
    pub fn level_index(self) -> usize {
        match self {
            Model::Keyboard => 6,
            Model::Falchion => 11,
            Model::Mouse | Model::LegacyMouse => 5,
            Model::StrixCarry => 7,
        }
    }

    /// Index of the charging byte, report id included.
    pub fn charging_index(self) -> usize {
        match self.channel() {
            Channel::Keyboard => 9,
            Channel::Mouse => 10,
            Channel::Pairing => 10,
        }
    }

    /// Narrowest answer that still holds every byte this layout reads. The channel
    /// floor is [MIN_REPORT_LEN]; Falchion needs one byte more.
    pub fn min_len(self) -> usize {
        MIN_REPORT_LEN
            .max(self.level_index() + 1)
            .max(self.charging_index() + 1)
    }

    fn is_coarse(self) -> bool {
        matches!(self, Model::LegacyMouse)
    }

    fn tag(self) -> &'static str {
        match self {
            Model::Keyboard => "keyboard",
            Model::Falchion => "falchion",
            Model::Mouse => "mouse",
            Model::StrixCarry => "strix-carry",
            Model::LegacyMouse => "legacy-mouse",
        }
    }
}

/// One four-byte slot of the pairing table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairedSlot {
    /// Little-endian product id in the first two bytes.
    pub pid: u16,
    /// The whole slot, because the last two bytes are not fully explained yet.
    pub raw: [u8; PAIRING_SLOT_LEN],
}

impl PairedSlot {
    /// Byte 2 of the slot. On the unit here it is the report id of the channel
    /// that answers for this device: 0x02 keyboard, 0x03 mouse. That mapping is an
    /// observation on one receiver, so the raw slot is exposed as well.
    pub fn channel_report_id(&self) -> u8 {
        self.raw[2]
    }

    /// The usage page this slot's device answers on, when the channel byte is one
    /// this protocol knows.
    pub fn channel_page(&self) -> Option<u16> {
        Channel::page_for_report_id(self.channel_report_id())
    }

    /// Byte 3 of the slot: not decoded. 0x04 and 0x05 were seen on this unit.
    pub fn trailing(&self) -> u8 {
        self.raw[3]
    }
}

/// A decoded pairing-table answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingTable {
    /// Byte 2. 0x00 on this unit; not otherwise interpreted.
    pub status: u8,
    /// Byte 3. Equals the number of slots on this unit, but the slot scan stops at
    /// the first zero product id instead of trusting it.
    pub count: u8,
    pub slots: Vec<PairedSlot>,
}

impl PairingTable {
    pub fn pids(&self) -> Vec<u16> {
        self.slots.iter().map(|slot| slot.pid).collect()
    }
}

/// True when this collection is an ASUS Omni receiver channel this driver speaks.
///
/// Conservative on purpose: the receiver's own product id, a wired ROG keyboard,
/// or a product name that says "omni", on one of the three vendor pages.
///
/// The wired keyboard was excluded until 2026-12-14 on the belief that its 65-byte
/// unnumbered report could not be described by this layout. Measurement says
/// otherwise: `00 12 01 00 00 00 42 …` is byte-for-byte the receiver's keyboard
/// answer with report id 0x00 instead of 0x02.
pub fn matches(vid: u16, pid: u16, product: &str, usage_page: u16) -> bool {
    if vid != VID_ASUS {
        return false;
    }
    if Channel::from_usage_page(usage_page).is_none() {
        return false;
    }
    (pid == PID_OMNI_RECEIVER || (pid == PID_SPEEDNOVA_8K && usage_page == PAGE_KEYBOARD))
        || pid == PID_WIRED_KEYBOARD
        || pid == PID_WIRED_MOUSE
        || product.to_ascii_lowercase().contains("omni")
}

/// True when the answer is the receiver saying "the device did not answer".
///
/// Measured on 2026-12-10 while both paired devices were asleep (docs/charging-detection.md §11):
/// the receiver answers `FF AA` within 1–3 ms, twenty resends in four seconds never woke
/// either device, and the receiver keeps no cached level to hand back — the pairing page
/// (`01 A0` table, `01 A1` serial, `01 12 00 <n>`) carries no per-slot level, the three
/// input-only collections (0xFFC0..0xFFC2) push nothing while idle, and every collection on
/// this receiver has `feat=0`, so there is no feature report to read instead.
///
/// Callers use this to keep the previous level on screen, greyed out, instead of
/// treating the device as empty.
pub fn is_no_answer(report: &[u8]) -> bool {
    report.len() >= 3 && report[1] == NO_ANSWER[0] && report[2] == NO_ANSWER[1]
}

/// One battery query: [report id][0x12][sub], padded to 64 bytes.
pub fn query(report_id: u8, sub: u8) -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[0] = report_id;
    report[1] = OPCODE_QUERY;
    report[2] = sub;
    report
}

/// `01 A0 00 00` padded to 64 bytes: the pairing-table query.
pub fn pairing_query() -> [u8; REPORT_LEN] {
    let mut report = [0u8; REPORT_LEN];
    report[0] = REPORT_PAIRING;
    report[1] = OPCODE_PAIRING;
    report
}

/// The four-byte slots of a pairing answer, stopping at the first zero product id.
///
/// Returns an empty vector when the answer is too short to hold a slot or when it
/// is the "did not answer" pair.
pub fn parse_paired_slots(report: &[u8]) -> Vec<PairedSlot> {
    if report.len() < PAIRING_SLOT_START || is_no_answer(report) {
        return Vec::new();
    }
    let mut slots = Vec::new();
    let mut index = PAIRING_SLOT_START;
    while index + PAIRING_SLOT_LEN <= report.len() {
        let raw = [
            report[index],
            report[index + 1],
            report[index + 2],
            report[index + 3],
        ];
        let pid = u16::from_le_bytes([raw[0], raw[1]]);
        if pid == 0 {
            break;
        }
        slots.push(PairedSlot { pid, raw });
        index += PAIRING_SLOT_LEN;
    }
    slots
}

/// The product ids of a pairing answer, in slot order.
pub fn parse_paired(report: &[u8]) -> Vec<u16> {
    parse_paired_slots(report)
        .into_iter()
        .map(|slot| slot.pid)
        .collect()
}

/// Decode a pairing answer, keeping the status and count bytes.
pub fn parse_pairing(report: &[u8]) -> Result<PairingTable, Error> {
    if report.len() < PAIRING_SLOT_START {
        return Err(Error::short(report.len(), PAIRING_SLOT_START));
    }
    if is_no_answer(report) {
        return Err(Error::no_reading(
            "the receiver did not answer (FF AA): it is asleep or off",
        ));
    }
    if report[1] != OPCODE_PAIRING {
        return Err(Error::unexpected(format!(
            "pairing opcode 0x{:02X}, expected 0x{:02X}",
            report[1], OPCODE_PAIRING
        )));
    }
    Ok(PairingTable {
        status: report[2],
        count: report[3],
        slots: parse_paired_slots(report),
    })
}

/// Parse one battery answer for a model.
///
/// Every rejection carries its reason: a wrong report id, a wrong opcode, a wrong
/// sub-command, the FF AA "did not answer" pair, the 0xFE sentinel, a zero level and
/// an out-of-range level are all distinct, because the wizard shows them.
pub fn parse_reading(report: &[u8], model: Model) -> Result<Reading, Error> {
    let channel = model.channel();
    let need = model.min_len();
    if report.len() < need {
        return Err(Error::short(report.len(), need));
    }
    if is_no_answer(report) {
        return Err(Error::no_reading(format!(
            "{} channel FF AA: the device did not answer (asleep or off)",
            channel.name()
        )));
    }
    // A wired ROG keyboard answers the keyboard layout with report id 0x00
    // (no numbering); behind the receiver the same bytes carry 0x02 / 0x03.
    let want_id = channel.report_id();
    if report[0] != want_id && report[0] != REPORT_WIRED {
        return Err(Error::unexpected(format!(
            "report id 0x{:02X}, this channel is 0x{:02X}",
            report[0], want_id
        )));
    }
    if report[1] != OPCODE_QUERY {
        return Err(Error::unexpected(format!(
            "opcode 0x{:02X}, expected 0x{:02X}",
            report[1], OPCODE_QUERY
        )));
    }
    let want_sub = channel.sub().unwrap_or(SUB_KEYBOARD);
    if report[2] != want_sub {
        return Err(Error::unexpected(format!(
            "sub-command 0x{:02X}, the {} channel uses 0x{:02X}",
            report[2],
            channel.name(),
            want_sub
        )));
    }

    let index = model.level_index();
    let raw = report[index];
    if raw == LEVEL_UNKNOWN {
        return Err(Error::no_reading(format!(
            "byte {index} is 0xFE, the device has no level to report"
        )));
    }
    let battery = if model.is_coarse() {
        if raw > 4 {
            return Err(Error::OutOfRange(raw as i64));
        }
        if raw == 0 {
            return Err(Error::no_reading(
                "coarse level 0: the device reports no charge step",
            ));
        }
        raw * 25
    } else {
        if raw == 0 {
            return Err(Error::no_reading(format!(
                "byte {index} is 0: the device reports no level, which is not 0%"
            )));
        }
        if raw > 100 {
            return Err(Error::OutOfRange(raw as i64));
        }
        raw
    };

    // A real charge bit, per the layout table at the top of this file
    // (keyboard [9] == 1, mouse [10] != 0, both from hardware plus BatteryHub),
    // so this is `Some` and not a guess.
    let charge_index = model.charging_index();
    let charging = if channel == Channel::Keyboard {
        report[charge_index] == 1
    } else {
        report[charge_index] != 0
    };

    let mut note = format!(
        "ASUS Omni {} {}% at byte {index} [{}]",
        channel.name(),
        battery,
        model.tag()
    );
    note.push_str(if charging {
        " charging"
    } else {
        " not charging"
    });
    Ok(Reading::new(battery, Some(charging), note))
}

/// One conversation with one receiver channel.
///
/// The transport hands over the collection it opened, so the usage page decides
/// which query this driver sends. [Driver::feed] does not require
/// [Driver::start] to have run first: the wizard decodes a pasted capture by
/// building a driver and calling feed directly.
#[derive(Clone, Debug)]
pub struct Driver {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub product: String,
    model: Option<Model>,
    table: Option<PairingTable>,
    finished: bool,
}

impl Driver {
    pub fn new(vid: u16, pid: u16, usage_page: u16, product: &str) -> Self {
        let channel = Channel::from_usage_page(usage_page);
        Self {
            vid,
            pid,
            usage_page,
            product: product.to_string(),
            model: channel.and_then(Model::default_for),
            table: None,
            finished: false,
        }
    }

    /// Pick a model variant for the model exceptions. Rejects a layout that belongs
    /// to another channel, so a Falchion layout can never be applied to the mouse
    /// collection.
    pub fn set_model(&mut self, model: Model) -> Result<(), Error> {
        match Channel::from_usage_page(self.usage_page) {
            Some(channel) if channel == model.channel() => {
                self.model = Some(model);
                Ok(())
            }
            Some(channel) => Err(Error::unexpected(format!(
                "a {} layout cannot read the {} channel",
                model.tag(),
                channel.name()
            ))),
            None => Err(Error::unexpected(format!(
                "usage page 0x{:04X} is not an ASUS Omni vendor channel",
                self.usage_page
            ))),
        }
    }

    /// Builder form of [Driver::set_model]; an invalid pairing keeps the channel
    /// default, which is what a transport wants when it only has a product name.
    pub fn with_model(mut self, model: Model) -> Self {
        let _ = self.set_model(model);
        self
    }

    /// The channel this driver speaks, from its usage page.
    pub fn channel(&self) -> Option<Channel> {
        Channel::from_usage_page(self.usage_page)
    }

    /// The report id this endpoint answers with. A wired ROG keyboard reports the
    /// keyboard layout unnumbered (0x00); everything behind the receiver is
    /// numbered by its channel.
    pub fn report_id(&self) -> u8 {
        if self.pid == PID_WIRED_KEYBOARD || self.pid == PID_WIRED_MOUSE {
            REPORT_WIRED
        } else {
            self.channel().map(|channel| channel.report_id()).unwrap_or(0)
        }
    }

    /// The layout in use, once one is known.
    pub fn model(&self) -> Option<Model> {
        self.model
    }

    /// The pairing table of the last answer, for a caller that needs the product
    /// ids even though the table itself is not a battery reading.
    pub fn pairing_table(&self) -> Option<&PairingTable> {
        self.table.as_ref()
    }

    pub fn start(&mut self) -> Step {
        self.finished = false;
        match self.channel() {
            Some(Channel::Pairing) => Step::Send(pairing_query().to_vec()),
            Some(Channel::Keyboard) => {
                Step::Send(query(self.report_id(), SUB_KEYBOARD).to_vec())
            }
            Some(Channel::Mouse) => Step::Send(query(self.report_id(), SUB_MOUSE).to_vec()),
            None => Step::Fail(Error::unexpected(format!(
                "usage page 0x{:04X} is not an ASUS Omni vendor channel",
                self.usage_page
            ))),
        }
    }

    pub fn feed(&mut self, report: &[u8]) -> Step {
        if self.finished {
            return Step::Fail(Error::unexpected("driver already finished"));
        }
        let channel = match self.channel() {
            Some(channel) => channel,
            None => {
                return Step::Fail(Error::unexpected(format!(
                    "usage page 0x{:04X} is not an ASUS Omni vendor channel",
                    self.usage_page
                )))
            }
        };
        if report.len() < MIN_REPORT_LEN {
            return Step::Fail(Error::short(report.len(), MIN_REPORT_LEN));
        }
        if is_no_answer(report) {
            self.finished = true;
            return Step::Fail(Error::no_reading(format!(
                "{} channel FF AA: the device did not answer (asleep or off)",
                channel.name()
            )));
        }
        if report[0] != self.report_id() {
            return Step::Fail(Error::unexpected(format!(
                "report id 0x{:02X}, the {} channel is 0x{:02X}",
                report[0],
                channel.name(),
                self.report_id()
            )));
        }
        match channel {
            Channel::Pairing => match parse_pairing(report) {
                Ok(table) => {
                    self.finished = true;
                    let pids: Vec<String> = table
                        .slots
                        .iter()
                        .map(|slot| format!("{:04X}", slot.pid))
                        .collect();
                    self.table = Some(table);
                    if pids.is_empty() {
                        Step::Fail(Error::no_reading(
                            "the pairing table is empty: no device is paired to this receiver",
                        ))
                    } else {
                        Step::Fail(Error::no_reading(format!(
                            "the pairing table is not a battery: {} device(s) {}; read the battery on the 0xFF00/0xFF01 channel",
                            pids.len(),
                            pids.join(" ")
                        )))
                    }
                }
                Err(error) => Step::Fail(error),
            },
            _ => {
                let model = match self.model {
                    Some(model) => model,
                    None => {
                        return Step::Fail(Error::unexpected(format!(
                            "no layout for usage page 0x{:04X}",
                            self.usage_page
                        )))
                    }
                };
                self.finished = true;
                match parse_reading(report, model) {
                    Ok(reading) => Step::Done(reading),
                    Err(error) => Step::Fail(error),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocols::parse_hex;

    /// The exact 64 bytes the mouse channel answered on the machine this
    /// repository runs on: report 0x03, opcode 0x12, sub 0x07, level 0x3D at byte
    /// 5 and 0x00 at byte 10. Captured 14 times in a row with the same prefix.
    const MOUSE_AWAKE: &str = "03 12 07 00 00 3D 02 14 0A 0F 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00";

    /// The exact 64 bytes the pairing channel answered, twice in a row:
    /// status 0x00 at byte 2, count 0x02 at byte 3, then two slots from byte 5.
    const PAIRING_TABLE: &str = "01 A0 00 02 00 25 1C 02 04 72 1A 03 05 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00";

    fn bytes(hex: &str) -> Vec<u8> {
        let parsed = parse_hex(hex).expect("the fixture is hex");
        assert_eq!(parsed.len(), REPORT_LEN, "the fixture is a full 64-byte report");
        parsed
    }

    /// A real channel prefix padded to the 64-byte report the transport reads.
    fn report64(prefix: &[u8]) -> Vec<u8> {
        let mut report = prefix.to_vec();
        report.resize(REPORT_LEN, 0);
        report
    }

    // ---------------------------------------------------------------- mouse

    #[test]
    fn mouse_channel_from_hardware_parses_61_percent() {
        let report = bytes(MOUSE_AWAKE);
        let reading = parse_reading(&report, Model::Mouse).expect("a valid mouse answer");
        assert_eq!(reading.battery, 61);
        assert_eq!(reading.charging, Some(false), "byte 10 was 0x00, so it is not charging");
        assert!(reading.note.is_ascii(), "the note must be ASCII: {}", reading.note);
        assert!(reading.note.contains("mouse"), "note {}", reading.note);
        assert!(reading.note.contains("61"), "note {}", reading.note);
    }

    #[test]
    fn mouse_answer_is_stable_while_byte_8_moves() {
        // Bytes 8 moved between samples (0x0A / 0x02 / 0x10); the level byte did
        // not. This is why byte 5 is the level and byte 8 is not.
        for moving in [0x0Au8, 0x02, 0x10] {
            let mut report = bytes(MOUSE_AWAKE);
            report[8] = moving;
            let reading = parse_reading(&report, Model::Mouse).expect("still a valid answer");
            assert_eq!(reading.battery, 61, "byte 8 = 0x{moving:02X}");
        }
    }

    #[test]
    fn mouse_charging_flag_follows_byte_10() {
        let mut report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0, 42, 0, 0, 0, 0, 0]);
        assert_eq!(
            parse_reading(&report, Model::Mouse).unwrap().charging,
            Some(false)
        );
        report[10] = 1;
        assert_eq!(
            parse_reading(&report, Model::Mouse).unwrap().charging,
            Some(true)
        );
    }

    // ------------------------------------------------------- no answer / FF AA

    #[test]
    fn keyboard_channel_ff_aa_is_no_answer_not_zero_percent() {
        let report = report64(&[REPORT_KEYBOARD, 0xFF, 0xAA]);
        assert!(is_no_answer(&report));
        match parse_reading(&report, Model::Keyboard) {
            Err(Error::NoReading(detail)) => {
                assert!(detail.contains("FF AA"), "detail {detail}");
                assert!(detail.contains("did not answer"), "detail {detail}");
            }
            other => panic!("expected NoReading, got {other:?}"),
        }
    }

    #[test]
    fn pairing_channel_ff_aa_is_no_answer() {
        let report = report64(&[REPORT_PAIRING, 0xFF, 0xAA]);
        assert!(is_no_answer(&report));
        assert!(matches!(parse_pairing(&report), Err(Error::NoReading(_))));
        assert!(parse_paired(&report).is_empty());
    }

    #[test]
    fn driver_fails_with_no_answer_for_the_keyboard_channel() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_KEYBOARD, "ROG OMNI RECEIVER");
        let report = report64(&[REPORT_KEYBOARD, 0xFF, 0xAA]);
        match driver.feed(&report) {
            Step::Fail(Error::NoReading(detail)) => assert!(detail.contains("did not answer")),
            other => panic!("expected NoReading, got {other:?}"),
        }
    }

    // --------------------------------------------------------------- rejects

    #[test]
    fn narrow_answer_is_a_short_report() {
        let report = [REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0];
        match parse_reading(&report, Model::Mouse) {
            Err(Error::ShortReport { got, need }) => {
                assert_eq!(got, 5);
                assert_eq!(need, MIN_REPORT_LEN);
            }
            other => panic!("expected ShortReport, got {other:?}"),
        }
    }

    #[test]
    fn wrong_sub_command_is_rejected() {
        // Sub 0x01 is the keyboard channel's sub-command, delivered on the mouse
        // channel: the answer cannot belong to this query.
        let report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_KEYBOARD, 0, 0, 61]);
        match parse_reading(&report, Model::Mouse) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("sub-command"), "detail {detail}");
                assert!(detail.contains("0x01"), "detail {detail}");
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn wrong_report_id_is_rejected() {
        let report = report64(&[REPORT_KEYBOARD, OPCODE_QUERY, SUB_MOUSE, 0, 0, 61]);
        match parse_reading(&report, Model::Mouse) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("report id"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn wrong_opcode_is_rejected() {
        let report = report64(&[REPORT_MOUSE, OPCODE_PAIRING, SUB_MOUSE, 0, 0, 61]);
        assert!(matches!(
            parse_reading(&report, Model::Mouse),
            Err(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn unknown_sentinel_is_not_a_level() {
        let mut report = bytes(MOUSE_AWAKE);
        report[5] = LEVEL_UNKNOWN;
        match parse_reading(&report, Model::Mouse) {
            Err(Error::NoReading(detail)) => assert!(detail.contains("0xFE"), "detail {detail}"),
            other => panic!("expected NoReading, got {other:?}"),
        }
    }

    #[test]
    fn zero_level_is_not_zero_percent() {
        let mut report = bytes(MOUSE_AWAKE);
        report[5] = 0;
        match parse_reading(&report, Model::Mouse) {
            Err(Error::NoReading(detail)) => {
                assert!(detail.contains("not 0%"), "detail {detail}")
            }
            other => panic!("expected NoReading, got {other:?}"),
        }
    }

    #[test]
    fn level_above_100_is_out_of_range() {
        let mut report = bytes(MOUSE_AWAKE);
        report[5] = 180;
        assert_eq!(
            parse_reading(&report, Model::Mouse),
            Err(Error::OutOfRange(180))
        );
    }

    // ------------------------------------------------------ keyboard layouts

    #[test]
    fn keyboard_channel_reads_byte_6_and_charges_on_byte_9() {
        // No keyboard packet could be captured here: the keyboard channel answered
        // FF AA on every attempt. This fixture is the documented layout, not a
        // hardware capture.
        let report = report64(&[
            REPORT_KEYBOARD,
            OPCODE_QUERY,
            SUB_KEYBOARD,
            0,
            0,
            0,
            94,
            0,
            0,
            1,
        ]);
        let reading = parse_reading(&report, Model::Keyboard).expect("valid keyboard answer");
        assert_eq!(reading.battery, 94);
        assert_eq!(reading.charging, Some(true));
        assert!(reading.note.contains("keyboard"), "note {}", reading.note);
    }

    #[test]
    fn falchion_moves_the_level_to_byte_11() {
        // Documented layout, no Falchion hardware available here.
        let mut report = report64(&[
            REPORT_KEYBOARD,
            OPCODE_QUERY,
            SUB_KEYBOARD,
            0,
            0,
            0,
            0,
            0,
            0,
            1,
            0,
            80,
        ]);
        let reading = parse_reading(&report, Model::Falchion).expect("valid Falchion answer");
        assert_eq!(reading.battery, 80, "byte 6 is 0 and must be ignored");
        assert_eq!(reading.charging, Some(true), "the charging byte stays at 9");

        report.truncate(MIN_REPORT_LEN);
        assert_eq!(
            parse_reading(&report, Model::Falchion),
            Err(Error::ShortReport {
                got: MIN_REPORT_LEN,
                need: 12
            }),
            "byte 11 does not exist in an 11-byte answer"
        );
    }

    #[test]
    fn strix_carry_reads_byte_7() {
        // Documented layout, no Strix Carry hardware available here.
        let report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0, 61, 0, 37]);
        let reading = parse_reading(&report, Model::StrixCarry).expect("valid Strix Carry answer");
        assert_eq!(reading.battery, 37);
    }

    #[test]
    fn legacy_mouse_steps_are_multiplied_by_25() {
        // Documented layout: a coarse step in 0..=4.
        for (step, want) in [(1u8, 25u8), (2, 50), (3, 75), (4, 100)] {
            let report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0, step]);
            let reading = parse_reading(&report, Model::LegacyMouse).expect("valid coarse answer");
            assert_eq!(reading.battery, want, "step {step}");
        }
        let report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0, 0]);
        assert!(matches!(
            parse_reading(&report, Model::LegacyMouse),
            Err(Error::NoReading(_))
        ));
    }

    #[test]
    fn a_modern_mouse_is_never_treated_as_coarse() {
        // The same byte 0x03: 3% on a modern mouse, step 3 (75%) on an old one.
        let report = report64(&[REPORT_MOUSE, OPCODE_QUERY, SUB_MOUSE, 0, 0, 0x03]);
        assert_eq!(parse_reading(&report, Model::Mouse).unwrap().battery, 3);
        assert_eq!(
            parse_reading(&report, Model::LegacyMouse).unwrap().battery,
            75
        );
    }

    // ------------------------------------------------------------ matching

    #[test]
    fn matches_the_receiver_channels_only() {
        for page in [PAGE_KEYBOARD, PAGE_MOUSE, PAGE_PAIRING] {
            assert!(matches(VID_ASUS, PID_OMNI_RECEIVER, "", page), "page 0x{page:04X}");
        }
        // Another vendor, and an ASUS boot collection, are not this protocol.
        assert!(!matches(0x046D, PID_OMNI_RECEIVER, "", PAGE_KEYBOARD));
        assert!(!matches(VID_ASUS, PID_OMNI_RECEIVER, "", 0x0001));
        assert!(!matches(VID_ASUS, PID_OMNI_RECEIVER, "", 0xFFC0));
        // A receiver whose pid we do not know yet is claimed by its name.
        assert!(matches(VID_ASUS, 0x1234, "ROG OMNI RECEIVER", PAGE_KEYBOARD));
        assert!(!matches(VID_ASUS, 0x1234, "ROG FALCHION", PAGE_KEYBOARD));
        assert!(!matches(VID_ASUS, 0x1234, "", PAGE_KEYBOARD));
    }

    #[test]
    fn report_ids_map_back_to_pages() {
        assert_eq!(Channel::page_for_report_id(REPORT_KEYBOARD), Some(PAGE_KEYBOARD));
        assert_eq!(Channel::page_for_report_id(REPORT_MOUSE), Some(PAGE_MOUSE));
        assert_eq!(Channel::page_for_report_id(REPORT_PAIRING), Some(PAGE_PAIRING));
        assert_eq!(Channel::page_for_report_id(0x00), None);
    }

    // ------------------------------------------------------ pairing table

    #[test]
    fn pairing_table_from_hardware_lists_two_pids() {
        let report = bytes(PAIRING_TABLE);
        let table = parse_pairing(&report).expect("a valid pairing answer");
        assert_eq!(table.status, 0x00);
        assert_eq!(table.count, 0x02);
        assert_eq!(table.pids(), vec![0x1C25, 0x1A72]);
        assert_eq!(parse_paired(&report), vec![0x1C25, 0x1A72]);
        assert_eq!(table.slots.len(), 2);

        assert_eq!(table.slots[0].raw, [0x25, 0x1C, 0x02, 0x04]);
        assert_eq!(table.slots[0].channel_report_id(), REPORT_KEYBOARD);
        assert_eq!(table.slots[0].channel_page(), Some(PAGE_KEYBOARD));
        assert_eq!(table.slots[0].trailing(), 0x04);

        assert_eq!(table.slots[1].raw, [0x72, 0x1A, 0x03, 0x05]);
        assert_eq!(table.slots[1].channel_report_id(), REPORT_MOUSE);
        assert_eq!(table.slots[1].channel_page(), Some(PAGE_MOUSE));
        assert_eq!(table.slots[1].trailing(), 0x05);
    }

    #[test]
    fn pairing_scan_stops_at_a_zero_pid() {
        let mut prefix = vec![REPORT_PAIRING, OPCODE_PAIRING, 0x00, 0x02, 0x00];
        prefix.extend_from_slice(&[0x25, 0x1C, 0x02, 0x04]);
        prefix.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        // A third, non-zero slot after the terminator must not be read, and the
        // count byte is not what ends the scan.
        prefix.extend_from_slice(&[0x72, 0x1A, 0x03, 0x05]);
        let report = report64(&prefix);
        assert_eq!(parse_paired(&report), vec![0x1C25]);
    }

    #[test]
    fn pairing_answer_must_echo_the_pairing_opcode() {
        let mut report = bytes(PAIRING_TABLE);
        report[1] = OPCODE_QUERY;
        match parse_pairing(&report) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("pairing opcode"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    // -------------------------------------------------------------- drivers

    #[test]
    fn driver_sends_the_queries_that_were_actually_written() {
        let mut keyboard =
            Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_KEYBOARD, "ROG OMNI RECEIVER");
        match keyboard.start() {
            Step::Send(report) => {
                assert_eq!(report.len(), REPORT_LEN);
                assert_eq!(&report[..3], &[0x02, 0x12, 0x01]);
                assert!(report[3..].iter().all(|byte| *byte == 0));
            }
            other => panic!("expected Send, got {other:?}"),
        }

        let mut mouse = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_MOUSE, "ROG OMNI RECEIVER");
        match mouse.start() {
            Step::Send(report) => assert_eq!(&report[..3], &[0x03, 0x12, 0x07]),
            other => panic!("expected Send, got {other:?}"),
        }

        let mut pairing =
            Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_PAIRING, "ROG OMNI RECEIVER");
        match pairing.start() {
            Step::Send(report) => {
                assert_eq!(report.len(), REPORT_LEN);
                assert_eq!(&report[..4], &[0x01, 0xA0, 0x00, 0x00]);
            }
            other => panic!("expected Send, got {other:?}"),
        }
    }

    #[test]
    fn driver_mouse_query_builders_match_the_captured_tx() {
        assert_eq!(query(REPORT_MOUSE, SUB_MOUSE).to_vec(), {
            let mut want = vec![0u8; REPORT_LEN];
            want[0] = 0x03;
            want[1] = 0x12;
            want[2] = 0x07;
            want
        });
        assert_eq!(pairing_query().to_vec(), {
            let mut want = vec![0u8; REPORT_LEN];
            want[0] = 0x01;
            want[1] = 0xA0;
            want
        });
    }

    #[test]
    fn driver_mouse_channel_produces_a_reading() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_MOUSE, "ROG OMNI RECEIVER");
        assert!(matches!(driver.start(), Step::Send(_)));
        match driver.feed(&bytes(MOUSE_AWAKE)) {
            Step::Done(reading) => assert_eq!(reading.battery, 61),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn feed_works_without_start_for_a_pasted_capture() {
        // app/src-tauri/src/probe.rs builds a driver from the first byte of a pasted
        // capture and calls feed straight away.
        let page = Channel::page_for_report_id(REPORT_MOUSE).expect("mouse page");
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, page, "");
        match driver.feed(&bytes(MOUSE_AWAKE)) {
            Step::Done(reading) => assert_eq!(reading.battery, 61),
            other => panic!("expected Done, got {other:?}"),
        }
    }

    #[test]
    fn driver_pairing_channel_reports_the_table_but_no_battery() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_PAIRING, "ROG OMNI RECEIVER");
        assert_eq!(driver.model(), None, "the pairing table has no layout");
        match driver.feed(&bytes(PAIRING_TABLE)) {
            Step::Fail(Error::NoReading(detail)) => {
                assert!(detail.contains("1C25"), "detail {detail}");
                assert!(detail.contains("1A72"), "detail {detail}");
                assert!(detail.contains("not a battery"), "detail {detail}");
            }
            other => panic!("expected NoReading, got {other:?}"),
        }
        let table = driver.pairing_table().expect("the table survives the Fail");
        assert_eq!(table.pids(), vec![0x1C25, 0x1A72]);
    }

    #[test]
    fn driver_rejects_an_unknown_usage_page() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, 0x0001, "ROG OMNI RECEIVER");
        assert!(matches!(driver.start(), Step::Fail(Error::Unexpected { .. })));
        assert!(matches!(
            driver.feed(&report64(&[0x01, 0x12, 0x01])),
            Step::Fail(Error::Unexpected { .. })
        ));
    }

    #[test]
    fn driver_refuses_a_second_answer_after_it_settled() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_MOUSE, "ROG OMNI RECEIVER");
        assert!(matches!(driver.feed(&bytes(MOUSE_AWAKE)), Step::Done(_)));
        match driver.feed(&bytes(MOUSE_AWAKE)) {
            Step::Fail(Error::Unexpected { detail }) => {
                assert!(detail.contains("already finished"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
    }

    #[test]
    fn set_model_refuses_a_layout_from_another_channel() {
        let mut driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_MOUSE, "ROG OMNI RECEIVER");
        assert_eq!(driver.model(), Some(Model::Mouse));
        assert!(driver.set_model(Model::StrixCarry).is_ok());
        assert_eq!(driver.model(), Some(Model::StrixCarry));
        match driver.set_model(Model::Falchion) {
            Err(Error::Unexpected { detail }) => {
                assert!(detail.contains("cannot read"), "detail {detail}")
            }
            other => panic!("expected Unexpected, got {other:?}"),
        }
        assert_eq!(driver.model(), Some(Model::StrixCarry), "the old layout is kept");
    }

    #[test]
    fn with_model_keeps_the_default_when_the_layout_is_wrong() {
        let driver = Driver::new(VID_ASUS, PID_OMNI_RECEIVER, PAGE_KEYBOARD, "")
            .with_model(Model::LegacyMouse);
        assert_eq!(driver.model(), Some(Model::Keyboard));
    }

    #[test]
    fn model_names_map_to_the_documented_exceptions() {
        assert_eq!(Model::from_name("ROG Falchion RX Low Profile"), Some(Model::Falchion));
        assert_eq!(Model::from_name("ROG Strix Carry"), Some(Model::StrixCarry));
        assert_eq!(Model::from_name("ROG Harpe II Ace"), None);
        assert_eq!(Model::default_for(Channel::Pairing), None);
        assert_eq!(Model::default_for(Channel::Keyboard), Some(Model::Keyboard));
        assert_eq!(Model::default_for(Channel::Mouse), Some(Model::Mouse));
    }
}
