//! Brand marks for the per-device tray icons.
//!
//! The marks are not a tray-only set: `app/ui/brand-marks.js` is the single
//! source of truth, and the same path data draws the taskbar chips, the panel
//! and these icons. `tools/build-tray-marks.mjs` evaluates that module,
//! rasterises every mark to the boxes it occupies on the tray canvas and packs
//! the coverage masks into `assets/tray/brand-marks.bin`. Nothing is decoded or
//! scaled at runtime, and a mark can never drift between the UI and the tray.
//!
//! File layout (little endian where it matters, no alignment):
//!
//! ```text
//! 0    "VOVM"
//! 4    u8  format version (3)
//! 5    u8  record count
//! 6    u8  charging bolt box on the 24 px canvas
//! 7    u8  charging bolt box on the 32 px canvas
//! 8    bolt mask (11 x 11)
//! 129  bolt mask (14 x 14)
//! 325  record 0
//! 325 + n * 1604  record n
//!
//! record = key[12] || mask(18 x 18) || mask(22 x 22) || mask(28 x 28)
//! ```
//!
//! Three mark sizes, because the charging icon shrinks the mark to leave the
//! top-right corner to the bolt: 18 px while charging, 22 px idle on the 24 px
//! canvas Windows asks for at 150% scaling, 28 px on the 32 px canvas used at
//! higher DPIs.

/// Mark box while charging, so the bolt has a clear corner.
pub const ART_CHARGING: u8 = 18;
/// Mark box for an idle icon on the 24 px canvas.
pub const ART_24: u8 = 22;
/// Mark box on the 32 px canvas.
pub const ART_32: u8 = 28;
/// Charging bolt box on the 24 px canvas.
pub const BOLT_24: u8 = 11;
/// Charging bolt box on the 32 px canvas.
pub const BOLT_32: u8 = 14;

const KEY_LEN: usize = 12;
const HEADER: usize = 8;
const BOLTS: usize = (BOLT_24 as usize).pow(2) + (BOLT_32 as usize).pow(2);
const SMALL: usize = (ART_CHARGING as usize).pow(2);
const NORMAL: usize = (ART_24 as usize).pow(2);
const RECORD: usize = KEY_LEN + SMALL + NORMAL + (ART_32 as usize).pow(2);

const BIN: &[u8] = include_bytes!("../../../assets/tray/brand-marks.bin");

/// The table is checked at compile time, so a stale or truncated
/// `brand-marks.bin` fails the build instead of drawing nonsense in the tray.
const _: () = {
    assert!(BIN.len() > HEADER, "brand-marks.bin is truncated");
    assert!(BIN[0] == b'V' && BIN[1] == b'O' && BIN[2] == b'V' && BIN[3] == b'M');
    assert!(BIN[4] == 3, "unsupported brand-marks.bin version");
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

/// Abbreviations from `app/data/brands.json` that do not spell the mark id.
/// Everything else is the id itself, upper-cased: the table stores one record
/// per brand and the lookup only needs that key.
const ALIASES: &[(&str, &str)] = &[
    ("LOG", "LOGITECH"),
    ("LOGI", "LOGITECH"),
    ("RAZ", "RAZER"),
    ("RZR", "RAZER"),
    ("SSC", "STEELSERIES"),
    ("SS", "STEELSERIES"),
    ("NS", "NINTENDO"),
    ("NIN", "NINTENDO"),
    ("SWITCH", "NINTENDO"),
    ("XBX", "XBOX"),
    ("MCH", "MCHOSE"),
    ("SNY", "SONY"),
    ("PS", "SONY"),
    ("XIB", "SIBERIA"),
    ("SIB", "SIBERIA"),
    ("FLY", "FLYDIGI"),
    ("HPX", "HYPERX"),
    ("CM", "COOLERMASTER"),
    ("MS", "MICROSOFT"),
    ("SEN", "SENNHEISER"),
    ("PLY", "POLY"),
];

/// The key stored in the table for `brand`: the id upper-cased, or one of the
/// abbreviations above. Returns `None` for anything that cannot be a key, so an
/// empty or malformed brand falls back to the neutral tile instead of scanning
/// the table for it.
fn key_for(brand: &str) -> Option<String> {
    let key = brand.trim().to_ascii_uppercase();
    if key.is_empty() || key.len() > KEY_LEN {
        return None;
    }
    if let Some((_, target)) = ALIASES.iter().find(|(alias, _)| *alias == key) {
        return Some((*target).to_string());
    }
    if !key.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    Some(key)
}

/// Offset of a mask inside a record, by the box size it was rendered at.
fn art_offset(art: u8) -> Option<usize> {
    match art {
        ART_CHARGING => Some(KEY_LEN),
        ART_24 => Some(KEY_LEN + SMALL),
        ART_32 => Some(KEY_LEN + SMALL + NORMAL),
        _ => None,
    }
}

fn record_alpha(index: usize, art: u8) -> Option<Sprite> {
    let offset = art_offset(art)?;
    let base = HEADER + BOLTS + index * RECORD;
    let start = base + offset;
    let len = (art as usize).pow(2);
    let alpha = BIN.get(start..start + len)?;
    Some(Sprite { px: art, alpha })
}

fn lookup(key: &str, art: u8) -> Option<Sprite> {
    let count = BIN[5] as usize;
    for index in 0..count {
        let base = HEADER + BOLTS + index * RECORD;
        let stored = BIN.get(base..base + KEY_LEN)?;
        let want = key.as_bytes();
        if stored.starts_with(want) && stored[want.len()..].iter().all(|byte| *byte == b' ') {
            return record_alpha(index, art);
        }
    }
    None
}
/// Return the mask for `brand` rendered in an `art` px box (18, 22 or 28).
/// Brands the table does not know fall back to the neutral `any` tile rather
/// than to an invented logo; an unsupported box returns `None` so the caller
/// keeps the shell's own placeholder instead of stretching a mask.
pub fn sprite_for(brand: &str, art: u8) -> Option<Sprite> {
    key_for(brand)
        .as_deref()
        .and_then(|key| lookup(key, art))
        .or_else(|| lookup(ANY, art))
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
    fn every_record_has_ink_at_every_size() {
        for key in keys() {
            for art in [ART_CHARGING, ART_24, ART_32] {
                let sprite = sprite_for(&key, art)
                    .unwrap_or_else(|| panic!("{key} missing at {art} px"));
                assert_eq!(sprite.alpha.len(), (sprite.px as usize).pow(2));
                let ink = sprite.alpha.iter().filter(|value| **value > 40).count();
                assert!(ink > 20, "{key} at {art} px has only {ink} ink pixels");
            }
        }
    }

    #[test]
    fn abbreviations_from_the_brand_table_land_on_their_mark() {
        assert!(sprite_for("ROG", ART_24).is_some());
        assert!(sprite_for("MCH", ART_24).is_some());
        assert!(sprite_for("XIB", ART_24).is_some());
        assert!(sprite_for("SNY", ART_24).is_some());
        assert_eq!(
            sprite_for("MCH", ART_24).map(|s| s.alpha.as_ptr()),
            sprite_for("mchose", ART_24).map(|s| s.alpha.as_ptr())
        );
    }

    #[test]
    fn unknown_brand_falls_back_to_the_neutral_tile() {
        let unknown = sprite_for("NO-SUCH-BRAND", ART_24).expect("fallback tile");
        let any = sprite_for(ANY, ART_24).expect("any tile");
        assert_eq!(unknown.alpha.as_ptr(), any.alpha.as_ptr());
        assert!(sprite_for("ROG", 20).is_none(), "unsupported box must not stretch");
    }

    #[test]
    fn charging_bolt_exists_for_both_canvases() {
        for (canvas, px) in [(24u8, BOLT_24), (32u8, BOLT_32)] {
            let bolt = bolt_for(canvas).expect("bolt");
            assert_eq!(bolt.px, px);
            let ink = bolt.alpha.iter().filter(|value| **value > 40).count();
            assert!(ink > 10, "bolt at {canvas} px has only {ink} ink pixels");
        }
        assert!(bolt_for(16).is_none());
    }
}
