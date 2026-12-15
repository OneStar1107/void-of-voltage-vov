//! The band's light and dark palettes, one pair per skin.
//!
//! These are the CSS custom properties of vov-band.css, translated to ARGB so
//! the renderer draws the same ink the settings preview shows. Every colour with
//! an alpha below 255 (the rail, the glass pill) stays translucent: the host
//! composites the frame over the live taskbar, so the bar's own blur shows
//! through instead of a guessed flat colour.

use crate::model::{Skin, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Argb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Argb {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// The same ink at a different alpha (for the 38% sleeping trim and the
    /// 17% watermark).
    pub fn with_alpha(self, alpha: u8) -> Self {
        Self { a: alpha, ..self }
    }

    pub fn scaled_alpha(self, factor: f32) -> Self {
        let a = (self.a as f32 * factor).round().clamp(0.0, 255.0) as u8;
        Self { a, ..self }
    }
}

/// The ink set a skin draws with. Shared names, different values per theme; the
/// field names are the CSS tokens so a stylesheet change maps 1:1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub is_dark: bool,
    /// Text and marks.
    pub ink: Argb,
    /// Secondary words (state marks, the sleeping lamp).
    pub mut_: Argb,
    /// Tertiary words (unit glyph, unknown mark).
    pub mut2: Argb,
    pub bad: Argb,
    pub bolt: Argb,
    /// Hairlines and outlines (the capsule edge).
    pub line: Argb,
    /// Every unfilled rail: the chip gauge, the capsule bar, the arc track.
    pub track: Argb,
    pub glass: Argb,
    pub lv_low: Argb,
    pub lv_mid: Argb,
    pub lv_high: Argb,
    /// The waiting ink: neither a level nor the charging bolt.
    pub link: Argb,
    pub pill: Argb,
    pub pill_line: Argb,
    /// Wired-only power state: the ∞ figure, full rail and plug badge share this.
    pub wired: Argb,
    /// The plug glyph inside the filled badge.
    pub wired_on: Argb,
}

/// The palette of a skin on a dark or light taskbar.
pub fn palette(_skin: Skin, theme: Theme) -> Ink {
    if theme == Theme::Light {
        Ink {
            is_dark: false,
            ink: Argb::rgb(0x1d, 0x1d, 0x1f),
            mut_: Argb::rgb(0x5c, 0x5c, 0x63),
            mut2: Argb::rgb(0x6e, 0x6e, 0x76),
            bad: Argb::rgb(0xc4, 0x1e, 0x32),
            bolt: Argb::rgb(0x1b, 0x6f, 0xa8),
            line: Argb::rgba(0x1d, 0x1d, 0x1f, 46),
            track: Argb::rgba(0x1d, 0x1d, 0x1f, 41),
            glass: Argb::rgba(0xff, 0xff, 0xff, 158),
            lv_low: Argb::rgb(0xc4, 0x1e, 0x32),
            lv_mid: Argb::rgb(0x8a, 0x56, 0x00),
            lv_high: Argb::rgb(0x1b, 0x6f, 0xa8),
            link: Argb::rgb(0x4c, 0x6b, 0x7e),
            pill: Argb::rgba(0x1d, 0x1d, 0x1f, 11),
            pill_line: Argb::rgba(0x1d, 0x1d, 0x1f, 51),
            wired: Argb::rgb(0x0b, 0x7a, 0x70),
            wired_on: Argb::rgb(0xff, 0xff, 0xff),
        }
    } else {
        Ink {
            is_dark: true,
            ink: Argb::rgb(0xf5, 0xf5, 0xf7),
            mut_: Argb::rgb(0xa3, 0xa3, 0xae),
            mut2: Argb::rgb(0x8f, 0x8f, 0x9b),
            bad: Argb::rgb(0xff, 0x6b, 0x7d),
            bolt: Argb::rgb(0x7f, 0xd8, 0xff),
            line: Argb::rgba(0xff, 0xff, 0xff, 41),
            track: Argb::rgba(0xff, 0xff, 0xff, 41),
            glass: Argb::rgba(0xff, 0xff, 0xff, 20),
            lv_low: Argb::rgb(0xff, 0x8a, 0x96),
            lv_mid: Argb::rgb(0xff, 0xc8, 0x62),
            lv_high: Argb::rgb(0x9f, 0xd8, 0xff),
            link: Argb::rgb(0xa8, 0xc0, 0xd0),
            pill: Argb::rgba(0xff, 0xff, 0xff, 36),
            pill_line: Argb::rgba(0xff, 0xff, 0xff, 56),
            wired: Argb::rgb(0x66, 0xe0, 0xcf),
            wired_on: Argb::rgb(0x06, 0x17, 0x1a),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance, for the ink pairs the band actually paints on
    /// the bar. The band follows the taskbar (it never paints its own plate), so
    /// these are the numbers that matter: text vs the bar's own ink, not vs a
    /// card the band does not draw.
    fn luminance(color: Argb) -> f64 {
        fn channel(value: u8) -> f64 {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    }

    fn contrast(a: Argb, b: Argb) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        let (light, dark) = if la > lb { (la, lb) } else { (lb, la) };
        (light + 0.05) / (dark + 0.05)
    }

    #[test]
    fn every_ink_pair_keeps_the_documented_contrast() {
        // The taskbar materials the designs were measured against: #15161A dark,
        // #FFFFFF light (vov-band.css documents 7.9:1 / 5.2:1 for --vb-link).
        let dark_bar = Argb::rgb(0x15, 0x16, 0x1a);
        let light_bar = Argb::rgb(0xff, 0xff, 0xff);
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            let dark = palette(skin, Theme::Dark);
            assert!(contrast(dark.ink, dark_bar) >= 7.0, "{skin:?} dark ink");
            assert!(contrast(dark.mut_, dark_bar) >= 4.5, "{skin:?} dark mut");
            assert!(contrast(dark.mut2, dark_bar) >= 4.5, "{skin:?} dark mut2");
            assert!(contrast(dark.link, dark_bar) >= 4.5, "{skin:?} dark link");
            let light = palette(skin, Theme::Light);
            assert!(contrast(light.ink, light_bar) >= 7.0, "{skin:?} light ink");
            assert!(contrast(light.mut_, light_bar) >= 4.5, "{skin:?} light mut");
            assert!(contrast(light.mut2, light_bar) >= 4.5, "{skin:?} light mut2");
            assert!(contrast(light.link, light_bar) >= 4.5, "{skin:?} light link");
        }
    }
}
