//! The band's data model and its one fitting rule.
//!
//! Widths are DIPs (CSS pixels at 100%). The renderer multiplies by `scale` only
//! when it allocates a bitmap, so every number a caller passes in and every
//! rectangle it reads back is a CSS pixel, matching the stylesheet and the
//! settings previews that draw the same row.

use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Skin {
    Void,
    Aurora,
    Porcelain,
}

impl Skin {
    pub fn key(self) -> &'static str {
        match self {
            Skin::Void => "void",
            Skin::Aurora => "aurora",
            Skin::Porcelain => "porcelain",
        }
    }

    pub fn parse(value: &str) -> Skin {
        match value {
            "aurora" => Skin::Aurora,
            "porcelain" => Skin::Porcelain,
            _ => Skin::Void,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Chip,
    Capsule,
    Ring,
    Dial,
}

impl Form {
    pub fn key(self) -> &'static str {
        match self {
            Form::Chip => "chip",
            Form::Capsule => "capsule",
            Form::Ring => "ring",
            Form::Dial => "dial",
        }
    }

    pub fn parse(value: &str) -> Form {
        match value {
            "capsule" => Form::Capsule,
            "ring" => Form::Ring,
            "dial" => Form::Dial,
            _ => Form::Chip,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn key(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }

    pub fn parse(value: &str) -> Theme {
        if value == "light" {
            Theme::Light
        } else {
            Theme::Dark
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn parse(value: &str) -> Side {
        if value == "right" {
            Side::Right
        } else {
            Side::Left
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Align {
    pub fn parse(value: &str) -> Align {
        match value {
            "center" => Align::Center,
            "right" => Align::Right,
            _ => Align::Left,
        }
    }
}

/// The six-state power mark plus "no reading". The word is never painted in the
/// band; the state decides the ink, the bolt / tick / question mark and the
/// sleeping lamp, and the hover label carries the sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Ok,
    Low,
    Charging,
    Full,
    Asleep,
    Connecting,
    /// USB-powered only: ∞ + plug badge + full cold rail, never a percentage.
    Wired,
    Unknown,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Low => "low",
            State::Charging => "charging",
            State::Full => "full",
            State::Asleep => "asleep",
            State::Connecting => "connecting",
            State::Wired => "wired",
            State::Unknown => "unknown",
        }
    }

    pub fn parse(value: &str) -> State {
        match value {
            "low" => State::Low,
            "charging" => State::Charging,
            "full" => State::Full,
            "asleep" => State::Asleep,
            "connecting" => State::Connecting,
            "wired" => State::Wired,
            "unknown" => State::Unknown,
            // 未连接 / 连接超时：绝不能被当成 Ok（绿色在线）。归入 Unknown 的中性暗色。
            "unlinked" | "disconnected" => State::Unknown,
            _ => State::Ok,
        }
    }

    /// The trim that dims to 38% while a device is asleep.
    pub fn dimmed(self) -> bool {
        self == State::Asleep
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RingStyle {
    Continuous,
    Segmented,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandDevice {
    pub id: String,
    /// The resolved display name for the current language.
    pub name: String,
    /// The brand key used by marks::BRANDS ("rog", "logitech", ...).
    pub brand: String,
    /// The device-type key used by marks::TYPES ("mouse", "keyboard", ...).
    pub kind: String,
    /// 0..100, or None when no level was ever measured. None never draws 0%.
    pub pct: Option<f64>,
    /// The digits only ("82" or the em dash), so the renderer never formats.
    pub pct_text: String,
    pub state: State,
    /// The full hover sentence ("ROG 战刃 3 AP · 82% · 正在充电"), built by the
    /// host from the localized snapshot.
    pub tip: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandModel {
    pub skin: Skin,
    pub form: Form,
    pub theme: Theme,
    pub side: Side,
    pub align: Align,
    pub ring: RingStyle,
    pub reduce_motion: bool,
    /// DPI scale of the taskbar (1.0 at 96 dpi).
    pub scale: f64,
    /// Client width in DIPs: the box the row is laid out in.
    pub width_dip: f64,
    /// Client height in DIPs (the host asks for 54).
    pub height_dip: f64,
    /// "还没有设备" in the current language, drawn when the row is empty.
    pub empty_text: String,
    /// Already filtered (chipShow, a level exists) and in snapshot order, and
    /// already capped by the caller when it needs fewer rows.
    pub devices: Vec<BandDevice>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandHit {
    pub id: String,
    /// Client coordinates in DIPs, not device pixels.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One composited frame: premultiplied BGRA, top-down, width * 4 bytes per row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BandFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub hits: Vec<BandHit>,
    /// True when the model had no device to draw, so the caller can tell an
    /// empty row from a frame that only happens to be transparent.
    pub empty: bool,
}

/// Width one item of a form occupies in a row, per skin, in DIPs. These are the
/// fixed plates' min-widths from vov-band.css; the renderer grows a plate that
/// needs more room, and the safety pass drops a device rather than clipping one.
/// The table is the enlarged one: 26 DIP chip / capsule plates and 28 / 30 DIP
/// instruments, sized so the band's 32 DIP row carries them without cropping.
pub fn slot(form: Form, skin: Skin) -> f64 {
    match (form, skin) {
        (Form::Chip, Skin::Void) => 74.0,
        (Form::Chip, Skin::Aurora) => 78.0,
        (Form::Chip, Skin::Porcelain) => 78.0,
        (Form::Capsule, Skin::Void) => 92.0,
        (Form::Capsule, Skin::Aurora) => 112.0,
        (Form::Capsule, Skin::Porcelain) => 88.0,
        (Form::Ring, _) => 28.0,
        (Form::Dial, _) => 30.0,
    }
}

/// The column gap per skin: VOID packs like a rack, AURORA breathes, PORCELAIN
/// sets like a line of printed labels.
pub fn gap(skin: Skin) -> f64 {
    match skin {
        Skin::Void => 3.0,
        Skin::Aurora => 6.0,
        Skin::Porcelain => 4.0,
    }
}

/// The band row's own horizontal padding in DIPs (taskbar.css: padding: 0 6px).
pub const BAND_PAD: f64 = 12.0;
/// The band ceiling: up to six devices; the width loop below still fits fewer
/// whenever the measured strip is too narrow for six slots.
pub const DEVICE_CAP: usize = 6;
const FIT_EPSILON: f64 = 0.5;

/// How many items fit a band of width DIPs. Pure: the same arguments give the
/// same answer in the renderer, the settings preview and the tests.
pub fn fit_count(count: usize, form: Form, skin: Skin, width: f64) -> usize {
    if count == 0 {
        return 0;
    }
    let item = slot(form, skin);
    let gap = gap(skin);
    let room = (if width.is_finite() && width > 0.0 { width } else { 544.0 } - BAND_PAD).max(0.0);
    let limit = count.min(DEVICE_CAP);
    for n in (1..=limit).rev() {
        let need = n as f64 * item + (n.saturating_sub(1)) as f64 * gap;
        if need <= room + FIT_EPSILON {
            return n;
        }
    }
    1
}

/// A stable fingerprint of everything the pixels depend on. The host uses it to
/// serve the cached first frame instead of re-rendering an identical row.
pub fn signature(model: &BandModel) -> u64 {
    let mut hasher = Fnv1a::default();
    model.skin.key().hash(&mut hasher);
    model.form.key().hash(&mut hasher);
    model.theme.key().hash(&mut hasher);
    model.side.hash(&mut hasher);
    model.align.hash(&mut hasher);
    model.ring.hash(&mut hasher);
    model.reduce_motion.hash(&mut hasher);
    model.scale.to_bits().hash(&mut hasher);
    model.width_dip.round().to_bits().hash(&mut hasher);
    model.height_dip.round().to_bits().hash(&mut hasher);
    model.empty_text.hash(&mut hasher);
    model.devices.len().hash(&mut hasher);
    for device in &model.devices {
        device.id.hash(&mut hasher);
        device.name.hash(&mut hasher);
        device.brand.hash(&mut hasher);
        device.kind.hash(&mut hasher);
        device.pct.map(|value| value.round() as i32).hash(&mut hasher);
        device.pct_text.hash(&mut hasher);
        device.state.key().hash(&mut hasher);
        device.tip.hash(&mut hasher);
    }
    hasher.finish()
}

/// FNV-1a, 64 bit. The frame cache needs a cheap fingerprint, not a security
/// hash; the standard library's SipHash would do but makes the number unstable
/// between builds, which is the one thing a boot-time comparison must not be.
struct Fnv1a(u64);

impl Default for Fnv1a {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for Fnv1a {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_is_six_and_the_width_loop_drops_one_at_a_time() {
        assert_eq!(fit_count(9, Form::Chip, Skin::Void, 4000.0), 6);
        // 4 x 74 + 3 x 3 = 305; the room is width - 12.
        assert_eq!(fit_count(4, Form::Chip, Skin::Void, 12.0 + 305.0), 4);
        assert_eq!(fit_count(4, Form::Chip, Skin::Void, 12.0 + 304.0), 3);
        // Every narrower band still draws one item instead of an empty row.
        assert_eq!(fit_count(4, Form::Chip, Skin::Void, 10.0), 1);
        assert_eq!(fit_count(0, Form::Chip, Skin::Void, 900.0), 0);
    }

    #[test]
    fn the_slot_table_is_the_enlarged_one() {
        assert_eq!(slot(Form::Chip, Skin::Void), 74.0);
        assert_eq!(slot(Form::Chip, Skin::Aurora), 78.0);
        assert_eq!(slot(Form::Chip, Skin::Porcelain), 78.0);
        assert_eq!(slot(Form::Capsule, Skin::Void), 92.0);
        assert_eq!(slot(Form::Capsule, Skin::Aurora), 112.0);
        assert_eq!(slot(Form::Capsule, Skin::Porcelain), 88.0);
        assert_eq!(slot(Form::Ring, Skin::Void), 28.0);
        assert_eq!(slot(Form::Dial, Skin::Porcelain), 30.0);
    }

    #[test]
    fn the_reserved_right_strip_holds_what_the_new_slots_promise() {
        // The right strip reserves up to 480 DIP (WIDTH_RIGHT_DIP), clamped to
        // the measured free area. Four VOID capsules are 4*92 + 3*3 + 12 = 389;
        // four AURORA capsules are 4*112 + 3*6 + 12 = 478 <= 480.
        assert_eq!(fit_count(4, Form::Capsule, Skin::Void, 420.0), 4);
        assert_eq!(fit_count(4, Form::Capsule, Skin::Aurora, 420.0), 3);
        assert_eq!(fit_count(4, Form::Capsule, Skin::Aurora, 480.0), 4);
        assert_eq!(fit_count(6, Form::Chip, Skin::Void, 543.0), 6);
        // The default width still carries four of every flat form.
        assert_eq!(fit_count(4, Form::Capsule, Skin::Aurora, 544.0), 4);
        assert_eq!(fit_count(4, Form::Ring, Skin::Aurora, 544.0), 4);
        assert_eq!(fit_count(4, Form::Dial, Skin::Aurora, 544.0), 4);
    }

    #[test]
    fn the_signature_changes_with_a_reading_and_not_with_a_redraw() {
        let mut model = BandModel {
            skin: Skin::Void,
            form: Form::Chip,
            theme: Theme::Dark,
            side: Side::Left,
            align: Align::Left,
            ring: RingStyle::Continuous,
            reduce_motion: false,
            scale: 1.5,
            width_dip: 420.0,
            height_dip: 54.0,
            empty_text: "还没有设备".to_string(),
            devices: vec![BandDevice {
                id: "hid-1".to_string(),
                name: "ROG".to_string(),
                brand: "rog".to_string(),
                kind: "mouse".to_string(),
                pct: Some(82.0),
                pct_text: "82".to_string(),
                state: State::Ok,
                tip: "ROG · 82% · 电量充足".to_string(),
            }],
        };
        let first = signature(&model);
        assert_eq!(first, signature(&model));
        model.devices[0].pct = Some(81.0);
        assert_ne!(first, signature(&model));
    }
}
