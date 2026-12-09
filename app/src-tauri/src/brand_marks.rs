//! Brand marks for the per-device tray icons.
//!
//! The marks are not a tray-only set: `app/ui/brand-marks.js` is the single
//! source of truth, and the same path data draws the taskbar chips, the panel
//! and these icons. `tools/build-tray-marks.mjs` evaluates that module,
//! rasterises every mark to the box it occupies on the tray canvas and packs
//! the coverage masks into `assets/tray/brand-marks.bin`. Nothing is decoded or
//! scaled at runtime, and a mark can never drift between the UI and the tray.
//!
//! File layout (little endian where it matters, no alignment):
//!
//! ```text
//! 0   "VOVM"
//! 4   u8  format version (2)
//! 5   u8  record count
//! 6   u8  charging bolt box on the 24 px canvas
//! 7   u8  charging bolt box on the 32 px canvas
//! 8   bolt mask (11 x 11)
//! 129 bolt mask (14 x 14)
//! 325 record 0
//! 325 + n * 1280  record n
//!
//! record = key[12] (ASCII, space padded) || mask(22 x 22) || mask(28 x 28)
//! ```
//!
//! 22 px is the mark box on the 24 px canvas Windows asks for at 150% scaling;
//! 28 px is the box on the 32 px canvas used at higher DPIs. Both are square and
//! row-major, so drawing is a straight lookup with no interpolation.

/// Mark box on the 24 px tray canvas.
pub const MARK_24: u8 = 22;
/// Mark box on the 32 px tray canvas.
pub const MARK_32: u8 = 28;
/// Charging bolt box on the 24 px canvas.
pub const BOLT_24: u8 = 11;
/// Charging bolt box on the 32 px canvas.
pub const BOLT_32: u8 = 14;

const KEY_LEN: usize = 12;
const HEADER: usize = 8;
const BOLTS: usize = (BOLT_24 as usize).pow(2) + (BOLT_32 as usize).pow(2);
const RECORD: usize = KEY_LEN + (MARK_24 as usize).pow(2) + (MARK_32 as usize).pow(2);

const BIN: &[u8] = include_bytes!("../../../assets/tray/brand-marks.bin");

/// The table is checked at compile time, so a stale or truncated
/// `brand-marks.bin` fails the build instead of drawing nonsense in the tray.
const _: () = {
    assert!(BIN.len() > HEADER, "brand-marks.bin is truncated");
    assert!(BIN[0] == b'V' && BIN[1] == b'O' && BIN[2] == b'V' && BIN[3] == b'M');
    assert!(BIN[4] == 2, "unsupported brand-marks.bin version");
    assert!(BIN[6] as usize == BOLT_24 as usize, "bolt size mismatch");
    assert!(BIN[7] as usize == BOLT_32 as usize, "bolt size mismatch");
    assert!(
        BIN.len() == HEADER + BOLTS + BIN[5] as usize * RECORD,
        "brand-marks.bin size mismatch"
    );
};

/// One square coverage mask, ready to blit.
#[derive(Clone, Copy)]
pub struct Sprite {
    /// Width and height of the square mask.
    pub px: u8,
    /// Row-major coverage: 0 empty, 255 solid.
    pub alpha: &'static [u8],
}

/// The key the tray shows for a brand whose mark is not known: the neutral
/// rounded tile with a dash, the same mark the chips use.
const ANY: &str = "ANY";

/// Map the brand abbreviation the core hands over to the key stored in the
/// table. The abbreviations come from `app/data/brands.json` ("ROG", "LOG",
/// "SSC" ...), and the longer ids and names are accepted too so a caller with
/// only a display string still lands on the right mark.
fn key_for(brand: &str) -> Option<&'static str> {
    let key = brand.trim().to_ascii_uppercase();
    Some(match key.as_str() {
        "ROG" | "ASUSROG" | "ASUS ROG" | "REPUBLIC OF GAMERS" | "REPUBLICOFGAMERS" => "ROG",
        "LOG" | "LOGI" | "LOGITECH" => "LOGITECH",
        "RAZ" | "RZR" | "RAZER" => "RAZER",
        "SSC" | "SS" | "STEELSERIES" | "STEEL SERIES" => "STEELSERIES",
        "NS" | "NIN" | "NINTENDO" | "SWITCH" => "NINTENDO",
        "XBX" | "XBOX" => "XBOX",
        "MCH" | "MCHOSE" => "MCHOSE",
        "SNY" | "SONY" => "SONY",
        "XIB" | "SIB" | "XIBERIA" | "SIBERIA" => "SIBERIA",
        _ => return None,
    })
}

fn record_alpha(index: usize, canvas: u8) -> Option<Sprite> {
    let art = match canvas {
        24 => MARK_24 as usize,
        32 => MARK_32 as usize,
        _ => return None,
    };
    let base = HEADER + BOLTS + index * RECORD;
    let start = if canvas == 24 {
        base + KEY_LEN
    } else {
        base + KEY_LEN + (MARK_24 as usize).pow(2)
    };
    let alpha = BIN.get(start..start + art * art)?;
    Some(Sprite { px: art as u8, alpha })
}

fn lookup(key: &str, canvas: u8) -> Option<Sprite> {
    let count = BIN[5] as usize;
    for index in 0..count {
        let base = HEADER + BOLTS + index * RECORD;
        let stored = BIN.get(base..base + KEY_LEN)?;
        let want = key.as_bytes();
        if stored.starts_with(want) && stored[want.len()..].iter().all(|byte| *byte == b' ') {
            return record_alpha(index, canvas);
        }
    }
    None
}

/// Return the mask for `brand` drawn on a `canvas` px tray icon. Brands the
/// table does not know fall back to the neutral `any` tile rather than to an
/// invented logo, and an unsupported canvas returns `None` so the caller keeps
/// the shell's own placeholder instead of stretching a mask.
pub fn sprite_for(brand: &str, canvas: u8) -> Option<Sprite> {
    match key_for(brand).and_then(|key| lookup(key, canvas)) {
        Some(sprite) => Some(sprite),
        None => lookup(ANY, canvas),
    }
}

/// The charging bolt that sits in the top-right corner while a device charges.
pub fn bolt_for(canvas: u8) -> Option<Sprite> {
    let (box_px, start) = match canvas {
        24 => (BOLT_24 as usize, HEADER),
        32 => (BOLT_32 as usize, HEADER + (BOLT_24 as usize).pow(2)),
        _ => return None,
    };
    let alpha = BIN.get(start..start + box_px * box_px)?;
    Some(Sprite { px: box_px as u8, alpha })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<String> {
        (0..BIN[5] as usize)
            .filter_map(|index| {
                let base = HEADER + BOLTS + index * RECORD;
                std::str::from_utf8(BIN.get(base..base + KEY_LEN)?)
                    .ok()
                    .map(|key| key.trim_end().to_string())
            })
            .collect()
    }

    #[test]
    fn every_record_has_ink_at_both_sizes() {
        for key in keys() {
            for canvas in [24u8, 32u8] {
                let sprite = sprite_for(&key, canvas)
                    .unwrap_or_else(|| panic!("{key} missing at {canvas}"));
                assert_eq!(sprite.alpha.len(), (sprite.px as usize).pow(2));
                let ink = sprite.alpha.iter().filter(|value| **value > 40).count();
                assert!(ink > 20, "{key} at {canvas} px has only {ink} ink pixels");
            }
        }
    }

    #[test]
    fn abbreviations_from_the_brand_table_land_on_their_mark() {
        assert!(sprite_for("ROG", 24).is_some());
        assert!(sprite_for("MCH", 24).is_some());
        assert!(sprite_for("XIB", 24).is_some());
        assert!(sprite_for("SNY", 24).is_some());
        assert_eq!(
            sprite_for("MCH", 24).map(|s| s.alpha.as_ptr()),
            sprite_for("mchose", 24).map(|s| s.alpha.as_ptr())
        );
    }

    #[test]
    fn unknown_brand_falls_back_to_the_neutral_tile() {
        let unknown = sprite_for("NO-SUCH-BRAND", 24).expect("fallback tile");
        let any = sprite_for(ANY, 24).expect("any tile");
        assert_eq!(unknown.alpha.as_ptr(), any.alpha.as_ptr());
        assert!(sprite_for("ROG", 16).is_none(), "unsupported canvas must not stretch");
    }

    #[test]
    fn bolt_masks_exist_for_both_canvases() {
        for (canvas, px) in [(24u8, BOLT_24), (32u8, BOLT_32)] {
            let bolt = bolt_for(canvas).expect("bolt");
            assert_eq!(bolt.px, px);
            let ink = bolt.alpha.iter().filter(|value| **value > 40).count();
            assert!(ink > 10, "bolt at {canvas} px has only {ink} ink pixels");
        }
        assert!(bolt_for(16).is_none());
    }
}
