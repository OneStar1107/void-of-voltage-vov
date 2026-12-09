//! Brand marks for the per-device tray icons.
//!
//! Each mark is one of the vendor SVGs shipped with the design prototype
//! (`design/prototypes/logos/`), rasterised ahead of time by
//! `tools/build-tray-marks.mjs` into an 8-bit
//! coverage mask and embedded from `assets/tray/brand-marks.bin`. The marks are
//! the vendors' trademarks, used only to label the matching device; see
//! `TRADEMARK.md`. Only coverage is stored: the colour comes from the device's
//! brand accent at draw time, the
//! same way the chip in the panel is tinted, so one mask serves every brand hue.
//! Nothing is decoded or scaled at runtime, so a mark is never blurrier than the
//! mask that was embedded.
//!
//! File layout (no alignment, all little endian where it matters):
//!
//! ```text
//! 0  "VOVM"
//! 4  u8   format version (1)
//! 5  u8   record count
//! 6  u8   reserved
//! 7  u8   reserved
//! 8  record 0
//! 8 + n * RECORD  record n
//!
//! record = key[8] (ASCII, space padded) || mask(20 x 20) || mask(28 x 28)
//! ```
//!
//! 20 px is the mark box on the 24 px tray canvas Windows asks for at 150%
//! scaling; 28 px is the box on the 32 px canvas used at higher DPIs. Both are
//! square and row-major, so drawing is a straight lookup.

/// Mark size on the 24 px tray canvas.
pub const ART_24: u8 = 20;
/// Mark size on the 32 px tray canvas.
pub const ART_32: u8 = 28;

const KEY_LEN: usize = 8;
const RECORD: usize = KEY_LEN + (ART_24 as usize * ART_24 as usize) + (ART_32 as usize * ART_32 as usize);

const BIN: &[u8] = include_bytes!("../../../assets/tray/brand-marks.bin");

/// The embedded table is checked at compile time, so a stale or truncated
/// `brand-marks.bin` fails the build instead of drawing nonsense in the tray.
const _: () = {
    assert!(BIN.len() > 8, "brand-marks.bin is truncated");
    assert!(BIN[0] == b'V' && BIN[1] == b'O' && BIN[2] == b'V' && BIN[3] == b'M');
    assert!(BIN[4] == 1, "unsupported brand-marks.bin version");
    assert!(BIN.len() == 8 + BIN[5] as usize * RECORD, "brand-marks.bin size mismatch");
};

/// One brand's mask, ready to blit.
#[derive(Clone, Copy)]
pub struct Sprite {
    /// Width and height of the square mask.
    pub px: u8,
    /// Row-major coverage: 0 empty, 255 solid.
    pub alpha: &'static [u8],
}

/// Map the device's brand abbreviation to the key stored in the table.
///
/// The app carries the short code the panel shows ("ROG", "RAZ", "LOG"), and
/// the longer vendor names are accepted as aliases so a caller that only has a
/// display name still lands on the right mark. Brands with no mark of their own
/// return `None`, and the caller draws the neutral battery instead of inventing
/// a logo for them.
fn key_for(brand: &str) -> Option<&'static str> {
    let key = brand.trim().to_ascii_uppercase();
    Some(match key.as_str() {
        "ROG" | "ASUSROG" | "ASUS ROG" | "REPUBLIC" | "REPUBLIC OF GAMERS" | "REPUBLICOFGAMERS" => "REPUBLIC",
        "ASUS" => "ASUS",
        "RAZ" | "RZR" | "RAZER" => "RAZER",
        // The gaming "G" is what the Logitech mice and keyboards in the seed
        // data carry; the plain "logi" wordmark is stored as its own record for
        // the day a non-gaming Logitech device shows up.
        "LOG" | "LOGI" | "LOGITECH" | "LOGITECG" | "LOGITECHG" | "G" => "LOGITECG",
        "SS" | "SSC" | "STEELSERIES" | "STEEL SERIES" | "STEELSER" => "STEELSER",
        "HYP" | "HX" | "HYPERX" | "HYPER X" => "HYPERX",
        "COR" | "CORSAIR" => "CORSAIR",
        "NS" | "NIN" | "NINTENDO" | "SWITCH" => "NINTENDO",
        "XBX" | "XBOX" => "XBOX",
        "SNY" | "SONY" => "SONY",
        "PS" | "PLAYSTATION" | "PLAYSTAT" => "PLAYSTAT",
        _ => return None,
    })
}

/// Return the mask for `brand` drawn on a `canvas` px tray icon.
///
/// Only the two canvases that exist are accepted; any other size returns `None`
/// so the caller falls back to the neutral battery rather than stretching a mask.
pub fn sprite_for(brand: &str, canvas: u8) -> Option<Sprite> {
    let want = key_for(brand)?;
    let art = match canvas {
        24 => ART_24 as usize,
        32 => ART_32 as usize,
        _ => return None,
    };
    let count = *BIN.get(5)? as usize;
    for index in 0..count {
        let base = 8 + index * RECORD;
        let key = BIN.get(base..base + KEY_LEN)?;
        // Keys are stored space padded to eight bytes, so a short key such as
        // "ASUS" matches its record rather than a longer one that starts the same.
        if !key.starts_with(want.as_bytes())
            || !key[want.len()..].iter().all(|byte| *byte == b' ' || *byte == 0)
        {
            continue;
        }
        let art24 = ART_24 as usize * ART_24 as usize;
        let start = if canvas == 24 {
            base + KEY_LEN
        } else {
            base + KEY_LEN + art24
        };
        let alpha = BIN.get(start..start + art * art)?;
        return Some(Sprite { px: art as u8, alpha });
    }
    None
}

/// The brands the embedded table can draw. Test-only: the icon path looks a
/// mark up by brand, never the other way round.
#[cfg(test)]
pub fn known_keys() -> Vec<String> {
    let count = BIN[5] as usize;
    (0..count)
        .filter_map(|index| {
            let base = 8 + index * RECORD;
            let bytes = BIN.get(base..base + KEY_LEN)?;
            std::str::from_utf8(bytes).ok().map(|key| key.trim_end().to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_record_is_non_empty_and_correctly_sized() {
        for key in known_keys() {
            for canvas in [24u8, 32u8] {
                let sprite = sprite_for(&key, canvas).unwrap_or_else(|| panic!("{key} missing at {canvas}"));
                assert_eq!(sprite.alpha.len(), (sprite.px as usize).pow(2));
                let ink = sprite.alpha.iter().filter(|value| **value > 40).count();
                assert!(ink > 20, "{key} at {canvas} px has only {ink} ink pixels");
            }
        }
    }

    #[test]
    fn aliases_land_on_the_same_mark() {
        assert_eq!(key_for("ROG"), key_for("Republic of Gamers"));
        assert_eq!(key_for(" raz "), key_for("RAZER"));
        assert_eq!(key_for("log"), key_for("Logitech"));
        assert_eq!(key_for("mchose"), None);
        assert_eq!(key_for("siberia"), None);
    }

    #[test]
    fn unknown_brand_and_canvas_have_no_sprite() {
        assert!(sprite_for("NO-SUCH-BRAND", 24).is_none());
        assert!(sprite_for("RAZER", 16).is_none());
        assert!(sprite_for("RAZER", 24).is_some());
        assert!(sprite_for("RAZER", 32).is_some());
    }
}
