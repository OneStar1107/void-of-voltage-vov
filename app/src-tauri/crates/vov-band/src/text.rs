//! GDI+ text: measurement and drawing with the band's four families.
//!
//! The band's own numbers are 7.2-12.5 px, so the two things that matter are
//! the hinted grayscale rasteriser (ClearType needs an opaque background and the
//! band is transparent) and putting the ink where the stylesheet would put it.
//! GDI+ reports a line box, not an ink box, so the vertical anchor is taken from
//! the glyph outlines of the same face (GdipAddPathString plus path bounds) and
//! the advance comes from GdipMeasureString with the typographic format, which
//! has no side padding.
//!
//! Fonts and string formats are cached per thread: the host re-renders on every
//! battery change and must never create a font per glyph.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::{GetDC, ReleaseDC, DEFAULT_CHARSET, HDC, LOGFONTW};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathString, GdipCreateFontFamilyFromName, GdipCreateFontFromLogfontW, GdipCreatePath,
    GdipDeleteFont, GdipDeleteFontFamily, GdipDeletePath, GdipDrawString, GdipGetFamily,
    GdipGetFontStyle, GdipGetPathWorldBounds, GdipMeasureString,
    GdipStringFormatGetGenericTypographic, GpFont, GpFontFamily, GpPath, GpStringFormat, RectF,
};

use crate::palette::Argb;
use crate::render::Canvas;

/// The four faces the band draws. The empty line is the only thing on the UI
/// family; the figure is sans, mono or serif by skin.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Sans,
    Mono,
    Serif,
    Ui,
}

impl Face {
    /// The CSS font stacks, in order. The first name that exists on this machine
    /// wins, and the same resolution is used for measuring and drawing.
    fn candidates(self) -> &'static [&'static str] {
        match self {
            Face::Sans => &[
                "Segoe UI Variable Display",
                "Segoe UI",
                "Microsoft YaHei UI",
            ],
            Face::Mono => &["Cascadia Mono", "Consolas"],
            Face::Serif => &["Iowan Old Style", "Palatino Linotype", "Georgia", "SimSun"],
            Face::Ui => &["Segoe UI", "Microsoft YaHei UI"],
        }
    }
}

/// One text run: family, size in DIPs and GDI weight (300 / 400 / 500 / 600).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextParams {
    pub face: Face,
    pub px: f64,
    pub weight: i32,
}

impl TextParams {
    pub fn new(face: Face, px: f64, weight: i32) -> Self {
        Self { face, px, weight }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FontKey {
    face: Face,
    px_milli: i32,
    weight: i32,
    scale_milli: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct InkKey {
    font: FontKey,
    /// A hash of the string is enough: the cached value is one f32 and a
    /// collision would only move a glyph by a fraction of a pixel.
    text: u64,
}

struct FontEntry {
    font: *mut GpFont,
    family: *mut GpFontFamily,
    style: i32,
}

impl Drop for FontEntry {
    fn drop(&mut self) {
        unsafe {
            if !self.family.is_null() {
                GdipDeleteFontFamily(self.family);
            }
            if !self.font.is_null() {
                GdipDeleteFont(self.font);
            }
        }
    }
}

struct State {
    names: HashMap<Face, Option<Vec<u16>>>,
    fonts: HashMap<FontKey, FontEntry>,
    ink: HashMap<InkKey, f32>,
    format: *mut GpStringFormat,
    /// GDI+ rejects a LOGFONT with a null HDC (Status 2), so every thread keeps
    /// one screen DC for the fonts it builds.
    hdc: HDC,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::new());
}

impl State {
    fn new() -> Self {
        crate::render::ensure_startup();
        let mut format: *mut GpStringFormat = null_mut();
        // The typographic format is the measuring and drawing format with no
        // side padding, so a measured advance is the advance the browser uses.
        unsafe {
            GdipStringFormatGetGenericTypographic(&mut format);
        }
        let hdc = unsafe { GetDC(null_mut()) };
        Self {
            names: HashMap::new(),
            fonts: HashMap::new(),
            ink: HashMap::new(),
            format,
            hdc,
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if !self.format.is_null() {
            unsafe {
                windows_sys::Win32::Graphics::GdiPlus::GdipDeleteStringFormat(self.format);
            }
        }
        // Fonts must go before the DC they were built on.
        self.fonts.clear();
        if !self.hdc.is_null() {
            unsafe {
                ReleaseDC(null_mut(), self.hdc);
            }
            self.hdc = null_mut();
        }
    }
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|cell| f(&mut cell.borrow_mut()))
}

fn wide(name: &str) -> Vec<u16> {
    let mut out: Vec<u16> = name.encode_utf16().take(31).collect();
    out.push(0);
    out
}

fn resolve(st: &mut State, face: Face) -> Option<Vec<u16>> {
    if let Some(found) = st.names.get(&face) {
        return found.clone();
    }
    let mut resolved = None;
    for candidate in face.candidates() {
        let name = wide(candidate);
        let mut family: *mut GpFontFamily = null_mut();
        let status =
            unsafe { GdipCreateFontFamilyFromName(name.as_ptr(), null_mut(), &mut family) };
        if status == 0 && !family.is_null() {
            unsafe {
                GdipDeleteFontFamily(family);
            }
            resolved = Some(name);
            break;
        }
    }
    st.names.insert(face, resolved.clone());
    resolved
}

fn key(scale: f64, p: TextParams) -> FontKey {
    FontKey {
        face: p.face,
        px_milli: (p.px * 1000.0).round() as i32,
        weight: p.weight,
        scale_milli: (scale * 1000.0).round() as i32,
    }
}

/// Build (or find) the font row for this key. Returns copies of the raw
/// pointers so callers can use them without holding a borrow of the state.
fn font_row(
    st: &mut State,
    k: FontKey,
    p: TextParams,
    scale: f64,
) -> Option<(*mut GpFont, *mut GpFontFamily, i32)> {
    if let Some(entry) = st.fonts.get(&k) {
        return Some((entry.font, entry.family, entry.style));
    }
    let name = resolve(st, p.face)?;
    let mut logfont = LOGFONTW {
        // Negative means character height in pixels, which is what CSS px is.
        lfHeight: -((p.px * scale).round().max(1.0) as i32),
        lfWidth: 0,
        lfEscapement: 0,
        lfOrientation: 0,
        lfWeight: p.weight,
        lfItalic: 0,
        lfUnderline: 0,
        lfStrikeOut: 0,
        lfCharSet: DEFAULT_CHARSET as u8,
        lfOutPrecision: 0,
        lfClipPrecision: 0,
        lfQuality: 4, // ANTIALIASED_QUALITY
        lfPitchAndFamily: 0,
        lfFaceName: [0; 32],
    };
    for (slot, unit) in logfont.lfFaceName.iter_mut().zip(name.iter()) {
        *slot = *unit;
    }
    let mut font: *mut GpFont = null_mut();
    let status = unsafe { GdipCreateFontFromLogfontW(st.hdc, &logfont, &mut font) };
    if status != 0 || font.is_null() {
        return None;
    }
    let mut family: *mut GpFontFamily = null_mut();
    let mut style: i32 = 0;
    unsafe {
        GdipGetFamily(font, &mut family);
        GdipGetFontStyle(font, &mut style);
    }
    st.fonts.insert(
        k,
        FontEntry {
            font,
            family,
            style,
        },
    );
    Some((font, family, style))
}

fn measure_advance(
    g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics,
    font: *mut GpFont,
    format: *mut GpStringFormat,
    text: &[u16],
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let rect = RectF {
        X: 0.0,
        Y: 0.0,
        Width: 4000.0,
        Height: 4000.0,
    };
    let mut bounds = RectF::default();
    let mut fitted: i32 = 0;
    let mut lines: i32 = 0;
    unsafe {
        GdipMeasureString(
            g,
            text.as_ptr(),
            text.len() as i32,
            font,
            &rect,
            format,
            &mut bounds,
            &mut fitted,
            &mut lines,
        );
    }
    bounds.Width.max(0.0)
}

fn hash_text(text: &[u16]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for unit in text {
        hash ^= u64::from(*unit);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn outline_bounds(
    st: &mut State,
    family: *mut GpFontFamily,
    style: i32,
    text: &[u16],
    p: TextParams,
    scale: f64,
) -> RectF {
    if family.is_null() || text.is_empty() {
        return RectF::default();
    }
    let mut path: *mut GpPath = null_mut();
    if unsafe { GdipCreatePath(1, &mut path) } != 0 || path.is_null() {
        return RectF::default();
    }
    let rect = RectF {
        X: 0.0,
        Y: 0.0,
        Width: 4000.0,
        Height: 4000.0,
    };
    let mut bounds = RectF::default();
    unsafe {
        GdipAddPathString(
            path,
            text.as_ptr(),
            text.len() as i32,
            family,
            style,
            (p.px * scale) as f32,
            &rect,
            st.format,
        );
        GdipGetPathWorldBounds(path, &mut bounds, null_mut(), null_mut());
        GdipDeletePath(path);
    }
    bounds
}

/// The vertical centre of a string's glyph outlines, in device pixels, measured
/// down from the layout rectangle's top. GdipDrawString puts the same layout at
/// the same origin, so this is the anchor that keeps the ink on the row's centre
/// line instead of the line box's.
fn ink_center(
    st: &mut State,
    k: FontKey,
    family: *mut GpFontFamily,
    style: i32,
    text: &[u16],
    p: TextParams,
    scale: f64,
) -> f32 {
    let ink_key = InkKey {
        font: k,
        text: hash_text(text),
    };
    if let Some(found) = st.ink.get(&ink_key) {
        return *found;
    }
    let bounds = outline_bounds(st, family, style, text, p, scale);
    let center = bounds.Y + bounds.Height / 2.0;
    let center = if center.is_finite() { center } else { 0.0 };
    st.ink.insert(ink_key, center);
    center
}

/// Advance width of a string in DIPs, letter spacing included (CSS adds the
/// spacing after every character, the last one too).
pub fn width(c: &Canvas, p: TextParams, text: &str, spacing: f64) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let scale = c.scale;
    let g = c.graphics();
    let k = key(scale, p);
    let mut total = 0.0f32;
    let mut count = 0.0f64;
    with_state(|st| {
        let format = st.format;
        let Some((font, _, _)) = font_row(st, k, p, scale) else {
            return;
        };
        for ch in text.chars() {
            let mut buf = [0u16; 2];
            let units = ch.encode_utf16(&mut buf);
            total += measure_advance(g, font, format, units);
            count += 1.0;
        }
    });
    f64::from(total) / scale + spacing * count
}

/// Draw a string with its glyph outlines centred vertically on ink_center_y.
/// Returns the advance width in DIPs so a caller can chain runs.
pub fn draw(
    c: &mut Canvas,
    p: TextParams,
    text: &str,
    x: f64,
    ink_center_y: f64,
    spacing: f64,
    color: Argb,
) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let scale = c.scale;
    let g = c.graphics();
    let brush = c.brush(color);
    let k = key(scale, p);
    let all: Vec<u16> = text.encode_utf16().collect();
    let mut x_dev = (x * scale) as f32;
    let mut advance = 0.0f64;
    with_state(|st| {
        let format = st.format;
        let Some((font, family, style)) = font_row(st, k, p, scale) else {
            return;
        };
        let center = ink_center(st, k, family, style, &all, p, scale);
        let top = (ink_center_y * scale) as f32 - center;
        for ch in text.chars() {
            let mut buf = [0u16; 2];
            let units = ch.encode_utf16(&mut buf);
            let rect = RectF {
                X: x_dev,
                Y: top,
                Width: 4000.0,
                Height: 4000.0,
            };
            unsafe {
                GdipDrawString(
                    g,
                    units.as_ptr(),
                    units.len() as i32,
                    font,
                    &rect,
                    format,
                    brush,
                );
            }
            let step = measure_advance(g, font, format, units) + (spacing * scale) as f32;
            x_dev += step;
            advance += f64::from(step);
        }
    });
    advance / scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::test_surface;

    #[test]
    fn a_glyph_is_measured_and_inked() {
        let mut surface = match test_surface(64, 32) {
            Some(surface) => surface,
            None => return,
        };
        let params = TextParams::new(Face::Mono, 11.0, 600);
        let measured = {
            let canvas = surface.canvas();
            width(&canvas, params, "82", 0.11)
        };
        assert!(measured > 6.0, "advance too small: {measured}");
        assert!(measured < 30.0, "advance too large: {measured}");
        {
            let canvas = surface.canvas_mut();
            draw(
                canvas,
                params,
                "82",
                4.0,
                16.0,
                0.11,
                Argb::rgb(255, 255, 255),
            );
        }
        let pixels = surface.finish();
        let inked = pixels.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(inked > 20, "text drew almost nothing: {inked} pixels");
    }

    #[test]
    fn a_known_face_resolves() {
        with_state(|st| {
            assert!(
                resolve(st, Face::Sans).is_some(),
                "no sans face on this machine"
            );
            assert!(
                resolve(st, Face::Mono).is_some(),
                "no mono face on this machine"
            );
        });
    }
}
