//! GDI+ frame renderer.
//!
//! Produces premultiplied BGRA for UpdateLayeredWindow; the layout inside is the
//! same flex row the settings preview draws (see vov-band.css and vov-band.js).
//! Everything here is measured from the stylesheet's own numbers: the item's
//! padding box, the flex gap, the brand mark's size, the figure's family/size/
//! weight/letter-spacing, the level mark's own geometry. Nothing is hard-coded
//! to one reading, so "100%" plus a bolt fits the widest plate by construction.

use std::collections::HashMap;
use std::ptr::null_mut;

use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipCreateBitmapFromScan0, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill,
    GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDisposeImage,
    GdipDrawArc, GdipDrawEllipse, GdipDrawLine, GdipDrawPath, GdipFillEllipse, GdipFillPath,
    GdipFillRectangle, GdipGetImageGraphicsContext, GdipGraphicsClear, GdipSetPenLineCap197819,
    GdipSetPixelOffsetMode, GdipSetSmoothingMode, GdipSetTextRenderingHint, GdiplusStartup,
    GdiplusStartupInput, GdiplusStartupOutput, GpBitmap, GpBrush, GpGraphics, GpImage, GpPath,
    GpPen, GpSolidFill, LineCapFlat, LineCapRound, PixelOffsetModeHalf, SmoothingModeAntiAlias,
    TextRenderingHintAntiAliasGridFit,
};

use crate::model::{
    fit_count, gap as row_gap, slot, Align, BandDevice, BandFrame, BandHit, BandModel, Form,
    RingStyle, Skin, State, BAND_PAD,
};
use crate::palette::{palette, Argb, Ink};
use crate::svgpath;
use crate::text::{self, Face, TextParams};

pub(crate) const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
const FILL_WINDING: i32 = 1;
const UNIT_PIXEL: i32 = 2;
/// Ring and dial boxes in DIPs (vov-band.css `.vb-ring» / `.vb-dial»). The item
/// height is its own diameter, so the row centres it in whatever height the host
/// reports instead of clipping a fixed 36 DIP row.
const RING_SIZE: f64 = 28.0;
const DIAL_SIZE: f64 = 30.0;
/// The bolt glyph from vov-band.js, 24x24.
const BOLT: &str = "M13.4 2 5 13.2h4.9L8.6 22 19 10.4h-5.2L13.4 2Z";
/// AURORA's chip arc, from vov-band.js: viewBox 100x7.
const ARC: [(f64, f64); 4] = [(2.0, 5.7), (24.0, 1.2), (76.0, 1.2), (98.0, 5.7)];

/// Start GDI+ once per thread. The renderer may be called from the host's main
/// thread and from the test harness's worker threads, and GDI+ keeps per-thread
/// text state, so the token is thread local and never shut down (the process
/// exits with it).
pub(crate) fn ensure_startup() -> bool {
    thread_local! {
        static READY: std::cell::Cell<Option<bool>> = std::cell::Cell::new(None);
    }
    READY.with(|cell| {
        if let Some(value) = cell.get() {
            return value;
        }
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token: usize = 0;
        let mut output = GdiplusStartupOutput::default();
        let status = unsafe { GdiplusStartup(&mut token, &input, &mut output) };
        let ok = status == 0;
        cell.set(Some(ok));
        ok
    })
}

fn argb(color: Argb) -> u32 {
    (u32::from(color.a) << 24)
        | (u32::from(color.r) << 16)
        | (u32::from(color.g) << 8)
        | u32::from(color.b)
}

fn dim(color: Argb, asleep: bool) -> Argb {
    if asleep {
        color.scaled_alpha(0.38)
    } else {
        color
    }
}

/// The drawing surface: a GDI+ bitmap wrapped around the frame buffer plus the
/// brush and pen caches. One per frame; brushes and pens are freed on drop.
pub(crate) struct Canvas {
    g: *mut GpGraphics,
    pub(crate) scale: f64,
    brushes: HashMap<u32, *mut GpBrush>,
    pens: HashMap<(u32, u32, i32), *mut GpPen>,
    released: bool,
}

impl Canvas {
    pub(crate) fn graphics(&self) -> *mut GpGraphics {
        self.g
    }

    fn dev(&self, value: f64) -> f32 {
        (value * self.scale) as f32
    }

    pub(crate) fn brush(&mut self, color: Argb) -> *mut GpBrush {
        let key = argb(color);
        if let Some(found) = self.brushes.get(&key) {
            return *found;
        }
        let mut brush: *mut GpSolidFill = null_mut();
        let status = unsafe { GdipCreateSolidFill(key, &mut brush) };
        let brush = if status == 0 && !brush.is_null() {
            brush as *mut GpBrush
        } else {
            null_mut()
        };
        self.brushes.insert(key, brush);
        brush
    }

    fn pen(&mut self, color: Argb, width: f64, round: bool) -> *mut GpPen {
        let width_key = (width * self.scale * 64.0).round().max(1.0) as u32;
        let cap = if round { LineCapRound } else { LineCapFlat };
        let key = (argb(color), width_key, cap);
        if let Some(found) = self.pens.get(&key) {
            return *found;
        }
        let mut pen: *mut GpPen = null_mut();
        let status =
            unsafe { GdipCreatePen1(argb(color), width_key as f32 / 64.0, UNIT_PIXEL, &mut pen) };
        if status == 0 && !pen.is_null() {
            unsafe {
                GdipSetPenLineCap197819(pen, cap, cap, 0);
            }
        } else {
            pen = null_mut();
        }
        self.pens.insert(key, pen);
        pen
    }

    pub(crate) fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Argb) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let g = self.g;
        let brush = self.brush(color);
        if brush.is_null() {
            return;
        }
        unsafe {
            GdipFillRectangle(g, brush, self.dev(x), self.dev(y), self.dev(w), self.dev(h));
        }
    }

    pub(crate) fn fill_round_rect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, color: Argb) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let path = round_rect_path(self, x, y, w, h, r);
        if path.is_null() {
            return;
        }
        let g = self.g;
        let brush = self.brush(color);
        unsafe {
            if !brush.is_null() {
                GdipFillPath(g, brush, path);
            }
            GdipDeletePath(path);
        }
    }

    pub(crate) fn stroke_round_rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        width: f64,
        color: Argb,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let path = round_rect_path(self, x, y, w, h, r);
        if path.is_null() {
            return;
        }
        self.stroke_path(path, width, color, false);
        unsafe {
            GdipDeletePath(path);
        }
    }

    pub(crate) fn fill_circle(&mut self, cx: f64, cy: f64, radius: f64, color: Argb) {
        if radius <= 0.0 {
            return;
        }
        let g = self.g;
        let brush = self.brush(color);
        if brush.is_null() {
            return;
        }
        unsafe {
            GdipFillEllipse(
                g,
                brush,
                self.dev(cx - radius),
                self.dev(cy - radius),
                self.dev(radius * 2.0),
                self.dev(radius * 2.0),
            );
        }
    }

    pub(crate) fn stroke_circle(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        width: f64,
        color: Argb,
        round: bool,
    ) {
        if radius <= 0.0 {
            return;
        }
        let g = self.g;
        let pen = self.pen(color, width, round);
        if pen.is_null() {
            return;
        }
        unsafe {
            GdipDrawEllipse(
                g,
                pen,
                self.dev(cx - radius),
                self.dev(cy - radius),
                self.dev(radius * 2.0),
                self.dev(radius * 2.0),
            );
        }
    }

    pub(crate) fn line(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        width: f64,
        color: Argb,
        round: bool,
    ) {
        let g = self.g;
        let pen = self.pen(color, width, round);
        if pen.is_null() {
            return;
        }
        unsafe {
            GdipDrawLine(
                g,
                pen,
                self.dev(x1),
                self.dev(y1),
                self.dev(x2),
                self.dev(y2),
            );
        }
    }

    /// Stroke one arc of a circle. Angles are degrees, 0 at 3 o'clock, positive
    /// clockwise, the same convention SVG and CSS use.
    pub(crate) fn arc(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        start: f64,
        sweep: f64,
        width: f64,
        color: Argb,
        round: bool,
    ) {
        if radius <= 0.0 || sweep.abs() < 0.01 {
            return;
        }
        let g = self.g;
        let pen = self.pen(color, width, round);
        if pen.is_null() {
            return;
        }
        unsafe {
            GdipDrawArc(
                g,
                pen,
                self.dev(cx - radius),
                self.dev(cy - radius),
                self.dev(radius * 2.0),
                self.dev(radius * 2.0),
                start as f32,
                sweep as f32,
            );
        }
    }

    fn stroke_path(&mut self, path: *mut GpPath, width: f64, color: Argb, round: bool) {
        let g = self.g;
        let pen = self.pen(color, width, round);
        if pen.is_null() {
            return;
        }
        unsafe {
            GdipDrawPath(g, pen, path);
        }
    }

    fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        unsafe {
            for (_, brush) in self.brushes.drain() {
                if !brush.is_null() {
                    GdipDeleteBrush(brush);
                }
            }
            for (_, pen) in self.pens.drain() {
                if !pen.is_null() {
                    GdipDeletePen(pen);
                }
            }
            if !self.g.is_null() {
                GdipDeleteGraphics(self.g);
                self.g = null_mut();
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.release();
    }
}

fn round_rect_path(c: &Canvas, x: f64, y: f64, w: f64, h: f64, r: f64) -> *mut GpPath {
    let mut path: *mut GpPath = null_mut();
    if unsafe { GdipCreatePath(FILL_WINDING, &mut path) } != 0 || path.is_null() {
        return null_mut();
    }
    let radius = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let (x0, y0, w0, h0) = (c.dev(x), c.dev(y), c.dev(w), c.dev(h));
    let d = c.dev(radius) * 2.0;
    unsafe {
        if radius <= 0.0 {
            // A square corner still needs a path so every caller has one shape.
            windows_sys::Win32::Graphics::GdiPlus::GdipAddPathRectangle(path, x0, y0, w0, h0);
        } else {
            // GDI+ connects each arc to the current point, so four arcs and a
            // close are the rounded rectangle.
            GdipAddPathArc(path, x0 + w0 - d, y0, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x0 + w0 - d, y0 + h0 - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x0, y0 + h0 - d, d, d, 90.0, 90.0);
            GdipAddPathArc(path, x0, y0, d, d, 180.0, 90.0);
            windows_sys::Win32::Graphics::GdiPlus::GdipClosePathFigure(path);
        }
    }
    path
}

/// A GDI+ bitmap over a caller-owned buffer. GDI+ writes straight ARGB; the
/// frame is premultiplied when it is handed back.
pub(crate) struct Surface {
    pixels: Vec<u8>,
    bmp: *mut GpBitmap,
    canvas: Canvas,
    width: u32,
    height: u32,
}

impl Surface {
    fn new(width: u32, height: u32, scale: f64) -> Option<Surface> {
        if width == 0 || height == 0 || !ensure_startup() {
            return None;
        }
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let mut bmp: *mut GpBitmap = null_mut();
        let stride = (width * 4) as i32;
        let status = unsafe {
            GdipCreateBitmapFromScan0(
                width as i32,
                height as i32,
                stride,
                PIXEL_FORMAT_32BPP_ARGB,
                pixels.as_mut_ptr(),
                &mut bmp,
            )
        };
        if status != 0 || bmp.is_null() {
            return None;
        }
        let mut graphics: *mut GpGraphics = null_mut();
        let status = unsafe { GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut graphics) };
        if status != 0 || graphics.is_null() {
            unsafe {
                GdipDisposeImage(bmp as *mut GpImage);
            }
            return None;
        }
        unsafe {
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
            // The frame is transparent, so ClearType would fringe every glyph
            // with colour; the grid-fit grayscale hint is the crisp one here.
            GdipSetTextRenderingHint(graphics, TextRenderingHintAntiAliasGridFit);
            GdipGraphicsClear(graphics, 0);
        }
        Some(Surface {
            pixels,
            bmp,
            canvas: Canvas {
                g: graphics,
                scale,
                brushes: HashMap::new(),
                pens: HashMap::new(),
                released: false,
            },
            width,
            height,
        })
    }

    #[cfg(test)]
    pub(crate) fn canvas(&self) -> &Canvas {
        &self.canvas
    }

    pub(crate) fn canvas_mut(&mut self) -> &mut Canvas {
        &mut self.canvas
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        self.canvas.release();
        unsafe {
            GdipDisposeImage(self.bmp as *mut GpImage);
        }
        self.bmp = null_mut();
        premultiply(&mut self.pixels);
        let _ = (self.width, self.height);
        std::mem::take(&mut self.pixels)
    }
}

/// GDI+ leaves straight alpha; UpdateLayeredWindow wants premultiplied BGRA.
fn premultiply(pixels: &mut [u8]) {
    for px in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(px[3]);
        if alpha == 255 {
            continue;
        }
        if alpha == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        px[0] = ((u32::from(px[0]) * alpha + 127) / 255) as u8;
        px[1] = ((u32::from(px[1]) * alpha + 127) / 255) as u8;
        px[2] = ((u32::from(px[2]) * alpha + 127) / 255) as u8;
    }
}

#[cfg(test)]
pub(crate) fn test_surface(width: u32, height: u32) -> Option<Surface> {
    Surface::new(width, height, 1.0)
}

/// A percentage glyph that follows the figure (CSS .vb-num u).
#[derive(Clone, Copy)]
struct UnitSpec {
    font: TextParams,
    margin_left: f64,
    margin_top: f64,
}

/// The six-state power mark that follows the figure.
#[derive(Clone, Copy)]
enum Glyph {
    Bolt(f64),
    Check(f64),
    Question(f64),
}

#[derive(Clone)]
enum El {
    Mark {
        size: f64,
    },
    Figure {
        font: TextParams,
        spacing: f64,
        unit: Option<UnitSpec>,
        stack: Option<f64>,
    },
    State(Glyph),
    Bar {
        w: f64,
        h: f64,
        radius: f64,
    },
}

#[derive(Clone, Copy)]
enum Rail {
    Gauge {
        left: f64,
        right: f64,
        bottom: f64,
        h: f64,
        radius: f64,
    },
    Arc {
        left: f64,
        right: f64,
        bottom: f64,
        h: f64,
    },
}

#[derive(Clone)]
struct ItemSpec {
    h: f64,
    min_w: f64,
    /// top, right, bottom, left, as the CSS shorthand writes them.
    pad: [f64; 4],
    gap: f64,
    border: bool,
    ground: bool,
    els: Vec<El>,
    rail: Option<Rail>,
    wm: Option<f64>,
}

struct Item {
    index: usize,
    spec: ItemSpec,
    w: f64,
    els: Vec<(El, f64, f64)>,
}

fn figure_text(dev: &BandDevice) -> &str {
    if dev.pct_text.is_empty() {
        "\u{2014}"
    } else {
        &dev.pct_text
    }
}

fn push_state(els: &mut Vec<El>, dev: &BandDevice, num_px: f64, bolt: f64) {
    match dev.state {
        State::Charging => els.push(El::State(Glyph::Bolt(bolt))),
        State::Full => els.push(El::State(Glyph::Check(num_px * 0.8))),
        State::Unknown => els.push(El::State(Glyph::Question(num_px * 0.9))),
        _ => {}
    }
}

fn num_params(skin: Skin, form: Form) -> TextParams {
    match (skin, form) {
        (Skin::Void, Form::Capsule) => TextParams::new(Face::Mono, 12.5, 600),
        (Skin::Void, Form::Ring) => TextParams::new(Face::Mono, 8.6, 600),
        (Skin::Void, Form::Dial) => TextParams::new(Face::Mono, 8.4, 600),
        (Skin::Void, _) => TextParams::new(Face::Mono, 13.0, 600),
        (Skin::Aurora, Form::Capsule) => TextParams::new(Face::Sans, 13.5, 300),
        (Skin::Aurora, Form::Ring) => TextParams::new(Face::Sans, 8.9, 500),
        (Skin::Aurora, Form::Dial) => TextParams::new(Face::Sans, 8.7, 500),
        (Skin::Aurora, _) => TextParams::new(Face::Sans, 14.0, 300),
        (Skin::Porcelain, Form::Capsule) => TextParams::new(Face::Serif, 13.0, 400),
        (Skin::Porcelain, Form::Ring) => TextParams::new(Face::Serif, 9.1, 400),
        (Skin::Porcelain, Form::Dial) => TextParams::new(Face::Serif, 9.1, 400),
        (Skin::Porcelain, _) => TextParams::new(Face::Serif, 14.5, 400),
    }
}

fn num_spacing(skin: Skin) -> f64 {
    match skin {
        Skin::Void => 0.01,
        Skin::Aurora => -0.03,
        Skin::Porcelain => -0.01,
    }
}

fn item_spec(model: &BandModel, dev: &BandDevice) -> ItemSpec {
    let skin = model.skin;
    let num = num_params(skin, model.form);
    let spacing = num.px * num_spacing(skin);
    let mut els: Vec<El> = Vec::new();
    let mut spec = ItemSpec {
        h: 26.0,
        min_w: 0.0,
        pad: [0.0, 0.0, 0.0, 0.0],
        gap: 0.0,
        border: false,
        ground: false,
        els: Vec::new(),
        rail: None,
        wm: None,
    };
    if dev.state == State::Wired && matches!(model.form, Form::Chip | Form::Capsule) {
        // Wired-only variant: same plate box and mark as the battery form, with
        // the figure slot holding ∞, no unit, no state glyph, and a full rail.
        // The chip was approved in 0.11.7; the capsule is its pill-shaped sibling
        // (same figure language, the pill's own edge/ground/bar from the table).
        let capsule = model.form == Form::Capsule;
        match skin {
            Skin::Void => {
                spec.h = 26.0;
                spec.min_w = if capsule { 92.0 } else { 74.0 };
                spec.pad = if capsule {
                    [0.0, 7.0, 0.0, 3.5]
                } else {
                    [0.0, 18.0, 4.0, 6.0]
                };
                spec.gap = 3.5;
                spec.border = capsule;
                if !capsule {
                    spec.rail = Some(Rail::Gauge {
                        left: 5.0,
                        right: 5.0,
                        bottom: 4.0,
                        h: 2.5,
                        radius: 1.25,
                    });
                    spec.wm = Some(21.0);
                }
                els.push(El::Mark { size: 15.0 });
                els.push(El::Figure {
                    font: TextParams::new(Face::Sans, 15.0, 700),
                    spacing: 0.0,
                    unit: None,
                    stack: None,
                });
                if capsule {
                    els.push(El::Bar {
                        w: 19.0,
                        h: 2.5,
                        radius: 0.0,
                    });
                }
            }
            Skin::Aurora => {
                spec.h = 26.0;
                spec.min_w = if capsule { 112.0 } else { 78.0 };
                spec.pad = if capsule {
                    [0.0, 9.5, 0.0, 7.0]
                } else {
                    [0.0, 20.0, 5.0, 6.0]
                };
                spec.gap = 4.5;
                spec.border = capsule;
                spec.ground = capsule;
                if !capsule {
                    spec.rail = Some(Rail::Arc {
                        left: 8.0,
                        right: 8.0,
                        bottom: 2.5,
                        h: 4.5,
                    });
                    spec.wm = Some(20.0);
                }
                els.push(El::Mark {
                    size: if capsule { 17.0 } else { 16.0 },
                });
                els.push(El::Figure {
                    font: TextParams::new(Face::Sans, 17.0, 500),
                    spacing: 0.0,
                    unit: None,
                    stack: None,
                });
                if capsule {
                    els.push(El::Bar {
                        w: 23.5,
                        h: 3.0,
                        radius: 1.5,
                    });
                }
            }
            Skin::Porcelain => {
                spec.h = 26.0;
                spec.min_w = if capsule { 0.0 } else { 78.0 };
                spec.pad = if capsule {
                    [0.0, 9.5, 0.0, 3.5]
                } else {
                    [0.0, 19.0, 0.0, 6.0]
                };
                spec.gap = 4.5;
                spec.border = capsule;
                if !capsule {
                    spec.wm = Some(21.0);
                }
                els.push(El::Mark {
                    size: if capsule { 16.0 } else { 15.0 },
                });
                els.push(El::Figure {
                    font: TextParams::new(Face::Serif, 17.0, 400),
                    spacing: 0.0,
                    unit: None,
                    stack: Some(if capsule { 2.4 } else { 1.2 }),
                });
            }
        }
        spec.els = els;
        return spec;
    }
    let unit = |px_ratio: f64, ml_ratio: f64, mt_ratio: f64| {
        let px = num.px * px_ratio;
        UnitSpec {
            font: TextParams::new(num.face, px, num.weight),
            margin_left: px * ml_ratio,
            margin_top: px * mt_ratio,
        }
    };
    match (model.form, skin) {
        (Form::Chip, Skin::Void) => {
            spec.h = 26.0;
            spec.min_w = 74.0;
            spec.pad = [0.0, 18.0, 4.0, 6.0];
            spec.gap = 3.5;
            spec.rail = Some(Rail::Gauge {
                left: 5.0,
                right: 5.0,
                bottom: 4.0,
                h: 2.5,
                radius: 1.25,
            });
            spec.wm = Some(21.0);
            els.push(El::Mark { size: 15.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: Some(unit(0.62, 0.06, 0.0)),
                stack: None,
            });
            push_state(&mut els, dev, num.px, 9.5);
        }
        (Form::Chip, Skin::Aurora) => {
            spec.h = 26.0;
            spec.min_w = 78.0;
            spec.pad = [0.0, 20.0, 5.0, 6.0];
            spec.gap = 4.5;
            spec.rail = Some(Rail::Arc {
                left: 8.0,
                right: 8.0,
                bottom: 2.5,
                h: 4.5,
            });
            spec.wm = Some(20.0);
            els.push(El::Mark { size: 16.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: Some(unit(0.56, 0.08, 0.16)),
                stack: None,
            });
            push_state(&mut els, dev, num.px, 9.5);
        }
        (Form::Chip, Skin::Porcelain) => {
            spec.h = 26.0;
            spec.min_w = 78.0;
            spec.pad = [0.0, 19.0, 0.0, 6.0];
            spec.gap = 4.5;
            spec.wm = Some(21.0);
            els.push(El::Mark { size: 15.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: Some(unit(0.68, 0.04, 0.0)),
                stack: Some(1.2),
            });
            push_state(&mut els, dev, num.px, 9.5);
        }
        (Form::Capsule, Skin::Void) => {
            spec.h = 26.0;
            spec.min_w = 92.0;
            spec.pad = [0.0, 7.0, 0.0, 3.5];
            spec.gap = 3.5;
            spec.border = true;
            els.push(El::Mark { size: 15.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: None,
                stack: None,
            });
            push_state(&mut els, dev, num.px, 9.0);
            els.push(El::Bar {
                w: 19.0,
                h: 2.5,
                radius: 0.0,
            });
        }
        (Form::Capsule, Skin::Aurora) => {
            spec.h = 26.0;
            spec.min_w = 112.0;
            spec.pad = [0.0, 9.5, 0.0, 7.0];
            spec.gap = 4.5;
            spec.border = true;
            spec.ground = true;
            els.push(El::Mark { size: 17.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: Some(unit(0.5, 0.08, 0.2)),
                stack: None,
            });
            push_state(&mut els, dev, num.px, 9.5);
            els.push(El::Bar {
                w: 23.5,
                h: 3.0,
                radius: 1.5,
            });
        }
        (Form::Capsule, Skin::Porcelain) => {
            spec.h = 26.0;
            spec.min_w = 0.0;
            spec.pad = [0.0, 9.5, 0.0, 3.5];
            spec.gap = 4.5;
            spec.border = true;
            els.push(El::Mark { size: 16.0 });
            els.push(El::Figure {
                font: num,
                spacing,
                unit: None,
                stack: Some(2.4),
            });
            push_state(&mut els, dev, num.px, 9.5);
        }
        (Form::Ring, _) => {
            spec.h = RING_SIZE;
            spec.min_w = slot(Form::Ring, skin);
        }
        (Form::Dial, _) => {
            spec.h = DIAL_SIZE;
            spec.min_w = slot(Form::Dial, skin);
        }
    }
    spec.els = els;
    spec
}

/// The waiting figure: three dots, sized by the form the way the stylesheet
/// sizes them.
struct Dots {
    dot: f64,
    gap: f64,
    min_w: f64,
    square: bool,
}

fn dots_for(form: Form, skin: Skin) -> Dots {
    match form {
        Form::Ring | Form::Dial => Dots {
            dot: 3.0,
            gap: 1.8,
            min_w: 15.0,
            square: false,
        },
        _ => {
            if skin == Skin::Porcelain {
                Dots {
                    dot: 3.0,
                    gap: 3.0,
                    min_w: 26.0,
                    square: true,
                }
            } else {
                Dots {
                    dot: 5.3,
                    gap: 3.0,
                    min_w: 26.0,
                    square: false,
                }
            }
        }
    }
}

fn el_width(c: &Canvas, model: &BandModel, dev: &BandDevice, el: &El) -> f64 {
    match el {
        El::Mark { size } => *size,
        El::Figure {
            font,
            spacing,
            unit,
            ..
        } => {
            if dev.state == State::Connecting {
                return dots_for(model.form, model.skin).min_w;
            }
            let mut width = text::width(c, *font, figure_text(dev), *spacing);
            if let Some(unit) = unit {
                width += unit.margin_left + text::width(c, unit.font, "%", *spacing);
            }
            width
        }
        El::State(glyph) => match glyph {
            Glyph::Bolt(size) => *size,
            Glyph::Check(px) => {
                text::width(c, TextParams::new(Face::Sans, *px, 400), "\u{2713}", 0.0)
            }
            Glyph::Question(px) => text::width(c, TextParams::new(Face::Sans, *px, 400), "?", 0.0),
        },
        El::Bar { w, .. } => *w,
    }
}

fn build_item(c: &Canvas, model: &BandModel, dev: &BandDevice, index: usize) -> Item {
    let spec = item_spec(model, dev);
    let mut cursor = spec.pad[3];
    let mut placed: Vec<(El, f64, f64)> = Vec::new();
    for (position, el) in spec.els.iter().enumerate() {
        if position > 0 {
            cursor += spec.gap;
        }
        let width = el_width(c, model, dev, el);
        placed.push((el.clone(), cursor, width));
        cursor += width;
    }
    let w = (cursor + spec.pad[1]).max(spec.min_w);
    Item {
        index,
        spec,
        w,
        els: placed,
    }
}

/// The level ink: the three-tone scale, or the muted track when nothing was
/// measured, or the waiting ink while a device is being re-reached.
fn level_ink(ink: Ink, pct: Option<f64>) -> Argb {
    match pct {
        Some(value) if value <= 20.0 => ink.lv_low,
        Some(value) if value < 50.0 => ink.lv_mid,
        Some(_) => ink.lv_high,
        None => ink.mut2,
    }
}

fn number_ink(ink: Ink, dev: &BandDevice) -> Argb {
    match dev.state {
        State::Connecting => ink.link,
        State::Asleep => ink.mut_,
        State::Wired => ink.wired,
        State::Unknown => ink.mut2,
        _ => match dev.pct {
            Some(value) if value <= 20.0 => ink.lv_low,
            Some(_) => ink.ink,
            None => ink.mut2,
        },
    }
}

#[derive(Clone, Copy, PartialEq)]
enum RailMode {
    Fill,
    Empty,
    Dashed,
}

struct Paint {
    ink: Ink,
    lv: Argb,
    frac: f64,
    mode: RailMode,
    asleep: bool,
    connecting: bool,
    num: Argb,
    mark: Argb,
    state_ink: Argb,
    wired: bool,
}

fn paint_for(model: &BandModel, ink: Ink, dev: &BandDevice) -> Paint {
    let wired = dev.state == State::Wired;
    let frac = if wired {
        1.0
    } else {
        dev.pct
            .map(|value| (value / 100.0).clamp(0.0, 1.0))
            .unwrap_or(0.0)
    };
    let mode = if wired {
        RailMode::Fill
    } else { match dev.state {
        State::Connecting => RailMode::Dashed,
        State::Unknown => RailMode::Empty,
        _ => {
            if dev.pct.is_some() {
                RailMode::Fill
            } else {
                RailMode::Empty
            }
        }
    } };
    let connecting = dev.state == State::Connecting;
    let mut mark = ink.ink;
    if model.skin == Skin::Aurora {
        mark = mark.scaled_alpha(0.95);
    }
    if connecting {
        mark = mark.scaled_alpha(0.82);
    }
    let state_ink = match dev.state {
        State::Charging => ink.bolt,
        State::Full => ink.mut_,
        State::Unknown => ink.mut2,
        _ => ink.mut_,
    };
    Paint {
        ink,
        lv: if wired { ink.wired } else { level_ink(ink, dev.pct) },
        frac,
        mode,
        asleep: dev.state == State::Asleep,
        connecting,
        num: if wired { ink.wired } else { number_ink(ink, dev) },
        mark,
        state_ink,
        wired,
    }
}

fn dashes_horizontal(
    c: &mut Canvas,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: Argb,
    on: f64,
    off: f64,
) {
    let mut cursor = 0.0;
    while cursor < w {
        let length = on.min(w - cursor);
        c.fill_round_rect(x + cursor, y, length, h, radius.min(length / 2.0), color);
        cursor += on + off;
    }
}

use windows_sys::Win32::Graphics::GdiPlus::{GdipDrawLines, PointF};

fn brand_path(key: &str) -> Option<&'static str> {
    if let Some(found) = crate::marks::BRANDS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, data)| *data)
    {
        return Some(found);
    }
    // The host sends the key in the sheet's own case, but a stray "ROG" must
    // still find the eye instead of falling back to the placeholder square.
    let lowered = key.to_ascii_lowercase();
    crate::marks::BRANDS
        .iter()
        .find(|(name, _)| *name == lowered)
        .map(|(_, data)| *data)
}

fn type_path(key: &str) -> &'static str {
    if let Some(found) = crate::marks::TYPES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, data)| *data)
    {
        return found;
    }
    let lowered = key.to_ascii_lowercase();
    if let Some(found) = crate::marks::TYPES
        .iter()
        .find(|(name, _)| *name == lowered)
        .map(|(_, data)| *data)
    {
        return found;
    }
    // The spec's fallback: an unknown device kind draws the mouse outline.
    crate::marks::TYPES
        .iter()
        .find(|(name, _)| *name == "mouse")
        .map(|(_, data)| *data)
        .unwrap_or("")
}

/// brand-marks.js draws this for a brand it has no outline for: a rounded square
/// with a bar, stroked rather than filled.
fn draw_brand_fallback(c: &mut Canvas, x: f64, y: f64, size: f64, color: Argb) {
    let k = size / 24.0;
    c.stroke_round_rect(
        x + 4.0 * k,
        y + 4.0 * k,
        16.0 * k,
        16.0 * k,
        4.0 * k,
        1.65 * k,
        color,
    );
    c.line(
        x + 9.0 * k,
        y + 12.0 * k,
        x + 15.0 * k,
        y + 12.0 * k,
        1.65 * k,
        color,
        true,
    );
}

fn draw_dots(c: &mut Canvas, dots: &Dots, x: f64, width: f64, center_y: f64, color: Argb) {
    let total = dots.dot * 3.0 + dots.gap * 2.0;
    let start = x + (width - total).max(0.0) / 2.0;
    for i in 0..3 {
        let dx = start + i as f64 * (dots.dot + dots.gap);
        if dots.square {
            c.fill_rect(dx, center_y - dots.dot / 2.0, dots.dot, dots.dot, color);
        } else {
            c.fill_circle(dx + dots.dot / 2.0, center_y, dots.dot / 2.0, color);
        }
    }
}

fn draw_el(
    c: &mut Canvas,
    model: &BandModel,
    p: &Paint,
    el: &El,
    x: f64,
    width: f64,
    center_y: f64,
    dev: &BandDevice,
) {
    match el {
        El::Mark { size } => {
            let color = dim(p.mark, p.asleep);
            let top = center_y - size / 2.0;
            match brand_path(&dev.brand) {
                Some(data) => {
                    svgpath::fill(c, data, x, top, *size, color);
                }
                None => draw_brand_fallback(c, x, top, *size, color),
            }
        }
        El::Figure {
            font,
            spacing,
            unit,
            stack,
        } => {
            if dev.state == State::Connecting {
                let dots = dots_for(model.form, model.skin);
                let color = p.num.with_alpha((f64::from(p.num.a) * 0.55).round() as u8);
                draw_dots(c, &dots, x, width, center_y, color);
                return;
            }
            let mut text_center = center_y;
            if let Some(gap) = stack {
                let stack_h = font.px + gap + 1.0;
                text_center = center_y - stack_h / 2.0 + font.px / 2.0;
            }
            let digits = text::draw(c, *font, figure_text(dev), x, text_center, *spacing, p.num);
            if let Some(unit) = unit {
                let ux = x + digits + unit.margin_left;
                let uy = text_center - font.px / 2.0 + unit.margin_top + unit.font.px / 2.0;
                text::draw(c, unit.font, "%", ux, uy, *spacing, p.ink.mut2);
            }
            if let Some(gap) = stack {
                let ratio = 0.6 + 0.4 * p.frac;
                let rule_w = (width * ratio).max(0.0);
                let rule_y = text_center + font.px / 2.0 + gap;
                let base = if p.mode == RailMode::Empty {
                    p.lv.with_alpha(89) // .vb.unk .vb-rule { opacity: .35 }
                } else {
                    p.lv.with_alpha((f64::from(p.lv.a) * 0.92).round() as u8)
                };
                c.fill_rect(x, rule_y, rule_w, 1.0, dim(base, p.asleep));
            }
        }
        El::State(glyph) => {
            let color = dim(p.state_ink, p.asleep);
            match glyph {
                Glyph::Bolt(size) => {
                    svgpath::fill(c, BOLT, x, center_y - size / 2.0, *size, color);
                }
                Glyph::Check(px) => {
                    text::draw(
                        c,
                        TextParams::new(Face::Sans, *px, 400),
                        "\u{2713}",
                        x,
                        center_y,
                        0.0,
                        color,
                    );
                }
                Glyph::Question(px) => {
                    text::draw(
                        c,
                        TextParams::new(Face::Sans, *px, 400),
                        "?",
                        x,
                        center_y,
                        0.0,
                        color,
                    );
                }
            }
        }
        El::Bar {
            w,
            h,
            radius: bar_radius,
        } => {
            let top = center_y - h / 2.0;
            c.fill_round_rect(x, top, *w, *h, *bar_radius, dim(p.ink.track, p.asleep));
            match p.mode {
                RailMode::Fill => {
                    let fill = *w * p.frac;
                    if fill > 0.0 {
                        let radius = bar_radius.min(fill / 2.0);
                        c.fill_round_rect(x, top, fill, *h, radius, dim(p.lv, p.asleep));
                    }
                }
                RailMode::Dashed => {
                    let color = dim(p.ink.link.scaled_alpha(0.85), p.asleep);
                    dashes_horizontal(c, x, top, *w, *h, *bar_radius, color, 5.0, 4.0);
                }
                RailMode::Empty => {}
            }
        }
    }
}

fn cubic_point(
    p0: (f64, f64),
    c1: (f64, f64),
    c2: (f64, f64),
    p3: (f64, f64),
    t: f64,
) -> (f64, f64) {
    let mt = 1.0 - t;
    let a = mt * mt * mt;
    let b = 3.0 * mt * mt * t;
    let c = 3.0 * mt * t * t;
    let d = t * t * t;
    (
        a * p0.0 + b * c1.0 + c * c2.0 + d * p3.0,
        a * p0.1 + b * c1.1 + c * c2.1 + d * p3.1,
    )
}

fn sample_cubic(
    p0: (f64, f64),
    c1: (f64, f64),
    c2: (f64, f64),
    p3: (f64, f64),
    steps: usize,
) -> Vec<(f64, f64)> {
    let steps = steps.max(2);
    (0..=steps)
        .map(|i| cubic_point(p0, c1, c2, p3, i as f64 / steps as f64))
        .collect()
}

fn arc_points(bx: f64, by: f64, bw: f64, bh: f64) -> Vec<(f64, f64)> {
    let map = |i: usize| (bx + ARC[i].0 / 100.0 * bw, by + ARC[i].1 / 7.0 * bh);
    sample_cubic(map(0), map(1), map(2), map(3), 48)
}

fn cumulative(pts: &[(f64, f64)]) -> Vec<f64> {
    let mut out = Vec::with_capacity(pts.len());
    out.push(0.0);
    let mut total = 0.0;
    for pair in pts.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        total += (dx * dx + dy * dy).sqrt();
        out.push(total);
    }
    out
}

fn point_at(pts: &[(f64, f64)], cum: &[f64], at: f64) -> (f64, f64) {
    if pts.is_empty() {
        return (0.0, 0.0);
    }
    let at = at.max(0.0);
    for i in 0..pts.len().saturating_sub(1) {
        if cum[i + 1] >= at {
            let span = cum[i + 1] - cum[i];
            let t = if span <= 1e-9 {
                0.0
            } else {
                (at - cum[i]) / span
            };
            let x = pts[i].0 + (pts[i + 1].0 - pts[i].0) * t;
            let y = pts[i].1 + (pts[i + 1].1 - pts[i].1) * t;
            return (x, y);
        }
    }
    *pts.last().unwrap()
}

fn polyline_range(pts: &[(f64, f64)], cum: &[f64], from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    if pts.len() < 2 || to <= from {
        return out;
    }
    out.push(point_at(pts, cum, from));
    for i in 1..pts.len() {
        if cum[i] > from && cum[i] < to {
            out.push(pts[i]);
        }
    }
    out.push(point_at(pts, cum, to));
    out
}

fn stroke_polyline(c: &mut Canvas, pts: &[(f64, f64)], width: f64, color: Argb, round: bool) {
    if pts.len() < 2 {
        return;
    }
    let device: Vec<PointF> = pts
        .iter()
        .map(|(x, y)| PointF {
            X: c.dev(*x),
            Y: c.dev(*y),
        })
        .collect();
    let g = c.graphics();
    let pen = c.pen(color, width, round);
    if pen.is_null() {
        return;
    }
    unsafe {
        GdipDrawLines(g, pen, device.as_ptr(), device.len() as i32);
    }
}

fn dashed_circle(
    c: &mut Canvas,
    cx: f64,
    cy: f64,
    radius: f64,
    width: f64,
    start: f64,
    on: f64,
    off: f64,
    color: Argb,
    round: bool,
) {
    let circ = std::f64::consts::TAU * radius.max(0.01);
    let on_deg = (on / circ) * 360.0;
    let off_deg = (off / circ) * 360.0;
    let mut at = start;
    let end = start + 360.0;
    while at < end - 0.001 {
        let sweep = on_deg.min(end - at);
        c.arc(cx, cy, radius, at, sweep, width, color, round);
        at += on_deg + off_deg;
    }
}

fn draw_rail(
    c: &mut Canvas,
    rail: Rail,
    p: &Paint,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    right_inset: Option<f64>,
) {
    match rail {
        Rail::Gauge {
            left,
            right,
            bottom,
            h: bar_h,
            radius,
        } => {
            let right = right_inset.unwrap_or(right);
            let gx = x + left;
            let gw = (w - left - right).max(0.0);
            let gy = y + h - bottom - bar_h;
            c.fill_round_rect(gx, gy, gw, bar_h, radius, dim(p.ink.track, p.asleep));
            match p.mode {
                RailMode::Fill => {
                    let fill = gw * p.frac;
                    if fill > 0.0 {
                        let radius = radius.min(fill / 2.0);
                        c.fill_round_rect(gx, gy, fill, bar_h, radius, dim(p.lv, p.asleep));
                    }
                }
                RailMode::Dashed => {
                    let color = dim(p.ink.link.scaled_alpha(0.85), p.asleep);
                    dashes_horizontal(c, gx, gy, gw, bar_h, radius, color, 5.0, 4.0);
                }
                RailMode::Empty => {}
            }
        }
        Rail::Arc {
            left,
            right,
            bottom,
            h: box_h,
        } => {
            let right = right_inset.unwrap_or(right);
            let bx = x + left;
            let bw = (w - left - right).max(0.0);
            let by = y + h - bottom - box_h;
            let pts = arc_points(bx, by, bw, box_h);
            let cum = cumulative(&pts);
            let total = *cum.last().unwrap_or(&0.0);
            if !p.wired {
                let track = dim(p.ink.mut_.scaled_alpha(0.34), p.asleep);
                stroke_polyline(c, &pts, 1.0, track, false);
            }
            match p.mode {
                RailMode::Fill => {
                    let upto = total * p.frac;
                    if upto > 0.05 {
                        let part = polyline_range(&pts, &cum, 0.0, upto);
                        stroke_polyline(c, &part, 1.0, dim(p.lv, p.asleep), false);
                    }
                }
                RailMode::Dashed => {
                    // The stylesheet dashes 12 on / 8 off on a pathLength of 100.
                    let color = dim(p.ink.link.scaled_alpha(0.85), p.asleep);
                    let mut at = 0.0;
                    while at < total {
                        let part = polyline_range(&pts, &cum, at, (at + total * 0.12).min(total));
                        stroke_polyline(c, &part, 1.0, color, false);
                        at += total * 0.20;
                    }
                }
                RailMode::Empty => {}
            }
        }
    }
}

fn seg_arcs(c: &mut Canvas, p: &Paint, cx: f64, cy: f64, radius: f64, width: f64, track: Argb) {
    let span = 120.0 - 8.0;
    for i in 0..3 {
        let start = -90.0 + i as f64 * 120.0 + 4.0;
        c.arc(cx, cy, radius, start, span, width, track, false);
        let part = ((p.frac * 100.0 - i as f64 * 100.0 / 3.0) / (100.0 / 3.0)).clamp(0.0, 1.0);
        if part > 0.004 {
            c.arc(
                cx,
                cy,
                radius,
                start,
                span * part,
                width,
                dim(p.lv, p.asleep),
                false,
            );
        }
    }
}

fn draw_wait_ring(c: &mut Canvas, skin: Skin, p: &Paint, cx: f64, cy: f64) {
    let (radius, width) = match skin {
        Skin::Aurora => (10.62, 1.73),
        Skin::Porcelain => (9.8, 1.19),
        Skin::Void => (11.2, 1.40),
    };
    if skin == Skin::Porcelain {
        c.stroke_circle(
            cx,
            cy,
            12.95,
            0.59,
            dim(p.ink.ink.scaled_alpha(0.55), p.asleep),
            false,
        );
    }
    c.stroke_circle(
        cx,
        cy,
        radius,
        width,
        dim(p.ink.mut_.scaled_alpha(0.34), p.asleep),
        false,
    );
    dashed_circle(
        c,
        cx,
        cy,
        radius,
        width + 0.76,
        -90.0,
        7.0,
        14.0,
        dim(p.ink.link, p.asleep),
        skin != Skin::Void,
    );
}

fn draw_ring_number(
    c: &mut Canvas,
    model: &BandModel,
    p: &Paint,
    dev: &BandDevice,
    cx: f64,
    cy: f64,
) {
    let num = num_params(model.skin, Form::Ring);
    let spacing = num.px * num_spacing(model.skin);
    if p.connecting {
        let dots = dots_for(Form::Ring, model.skin);
        let color = p.num.with_alpha((f64::from(p.num.a) * 0.55).round() as u8);
        draw_dots(c, &dots, cx - dots.min_w / 2.0, dots.min_w, cy, color);
        return;
    }
    let text = figure_text(dev);
    let width = text::width(c, num, text, spacing);
    text::draw(c, num, text, cx - width / 2.0, cy, spacing, p.num);
}

fn draw_ring(c: &mut Canvas, model: &BandModel, p: &Paint, dev: &BandDevice, x: f64, y: f64) {
    let cx = x + RING_SIZE / 2.0;
    let cy = y + RING_SIZE / 2.0;
    let segmented = model.ring == RingStyle::Segmented;
    if p.connecting {
        draw_wait_ring(c, model.skin, p, cx, cy);
        draw_ring_number(c, model, p, dev, cx, cy);
        return;
    }
    match model.skin {
        Skin::Void => {
            for i in 0..12 {
                let deg = if segmented {
                    let group = i / 4;
                    let index = i % 4;
                    -90.0 + group as f64 * 120.0 + 6.0 + index as f64 * 24.0
                } else {
                    -90.0 + i as f64 * 30.0
                };
                let lit = (i + 1) as f64 / 12.0 <= p.frac + 0.02;
                let (sin, cos) = deg.to_radians().sin_cos();
                let color = if lit {
                    dim(p.lv.scaled_alpha(0.95), p.asleep)
                } else {
                    dim(p.ink.ink.scaled_alpha(0.22), p.asleep)
                };
                c.line(
                    cx + 10.85 * cos,
                    cy + 10.85 * sin,
                    cx + 12.72 * cos,
                    cy + 12.72 * sin,
                    1.46,
                    color,
                    false,
                );
            }
        }
        Skin::Aurora => {
            let track = dim(p.ink.mut_.scaled_alpha(0.34), p.asleep);
            if segmented {
                seg_arcs(c, p, cx, cy, 10.38, 1.73, track);
            } else {
                if !p.wired {
                    c.stroke_circle(cx, cy, 10.62, 1.73, track, false);
                }
                if p.frac > 0.0 {
                    c.arc(
                        cx,
                        cy,
                        10.62,
                        -90.0,
                        360.0 * p.frac,
                        4.10,
                        dim(p.lv.scaled_alpha(0.16), p.asleep),
                        true,
                    );
                    c.arc(
                        cx,
                        cy,
                        10.62,
                        -90.0,
                        360.0 * p.frac,
                        1.73,
                        dim(p.lv, p.asleep),
                        true,
                    );
                }
            }
        }
        Skin::Porcelain => {
            c.stroke_circle(
                cx,
                cy,
                12.95,
                0.59,
                dim(p.ink.ink.scaled_alpha(0.55), p.asleep),
                false,
            );
            let track = dim(p.ink.mut_.scaled_alpha(0.34), p.asleep);
            if segmented {
                seg_arcs(c, p, cx, cy, 9.8, 1.51, track);
            } else {
                c.stroke_circle(cx, cy, 9.8, 1.19, track, false);
                if p.frac > 0.0 {
                    c.arc(
                        cx,
                        cy,
                        9.8,
                        -90.0,
                        360.0 * p.frac,
                        1.62,
                        dim(p.lv, p.asleep),
                        true,
                    );
                }
            }
        }
    }
    draw_ring_number(c, model, p, dev, cx, cy);
}

fn draw_dial(c: &mut Canvas, model: &BandModel, p: &Paint, dev: &BandDevice, x: f64, y: f64) {
    let skin = model.skin;
    let cx = x + DIAL_SIZE / 2.0;
    let cy = y + DIAL_SIZE / 2.0;
    if !p.connecting {
        if skin == Skin::Aurora && p.frac > 0.0 {
            c.arc(
                cx,
                cy,
                10.85,
                150.0,
                240.0 * p.frac,
                2.4,
                dim(p.lv.scaled_alpha(0.34), p.asleep),
                true,
            );
        }
        if skin == Skin::Porcelain {
            c.stroke_circle(
                cx,
                cy,
                13.95,
                0.54,
                dim(p.ink.ink.scaled_alpha(0.55), p.asleep),
                false,
            );
        }
    }
    for i in 0..12 {
        let angle = (150.0 + 240.0 * i as f64 / 12.0).to_radians();
        let major = i % 3 == 0 || i == 11;
        let inner = if major { 9.7 } else { 11.1 };
        let outer = if skin == Skin::Porcelain { 13.15 } else { 12.9 };
        let width = if major { 1.4 } else { 0.9 };
        let alpha = if major { 0.82 } else { 0.42 };
        let (sin, cos) = angle.sin_cos();
        c.line(
            cx + inner * cos,
            cy + inner * sin,
            cx + outer * cos,
            cy + outer * sin,
            width,
            dim(p.ink.ink.scaled_alpha(alpha), p.asleep),
            false,
        );
    }
    if p.connecting {
        dashed_circle(
            c,
            cx,
            cy,
            8.3,
            1.6,
            -90.0,
            8.0,
            14.0,
            dim(p.ink.link, p.asleep),
            skin != Skin::Void,
        );
    } else if dev.pct.is_some() || p.wired {
        let angle = (240.0 + 240.0 * p.frac).to_radians();
        let length = if skin == Skin::Porcelain { 8.5 } else { 8.8 };
        let width = if skin == Skin::Porcelain { 1.1 } else { 1.5 };
        c.line(
            cx,
            cy,
            cx + angle.sin() * length,
            cy - angle.cos() * length,
            width,
            dim(p.lv, p.asleep),
            skin != Skin::Porcelain,
        );
    }
    let num = num_params(skin, Form::Dial);
    let spacing = num.px * num_spacing(skin);
    let center_y = y + DIAL_SIZE - 2.5 - num.px / 2.0;
    if p.connecting {
        let dots = dots_for(Form::Dial, skin);
        let color = p.num.with_alpha((f64::from(p.num.a) * 0.55).round() as u8);
        draw_dots(c, &dots, cx - dots.min_w / 2.0, dots.min_w, center_y, color);
    } else {
        let text = figure_text(dev);
        let width = text::width(c, num, text, spacing);
        text::draw(c, num, text, cx - width / 2.0, center_y, spacing, p.num);
    }
}

/// A filled cold circle with a hairline plug: the one wired-only badge shared
/// by chip/capsule (at the brand mark's top-right) and ring/dial (at the
/// instrument's top-right). Radius 4.5 DIP everywhere, a positioned annotation
/// that never changes the slot width.
fn draw_plug_badge(c: &mut Canvas, ink: Ink, bx: f64, cy: f64) {
    c.fill_circle(bx, cy, 4.5, ink.wired);
    let lw = 1.05;
    // Two prongs, a small rounded body and the cable stem.
    c.line(bx - 1.2, cy - 2.9, bx - 1.2, cy - 1.3, lw, ink.wired_on, true);
    c.line(bx + 1.2, cy - 2.9, bx + 1.2, cy - 1.3, lw, ink.wired_on, true);
    c.stroke_round_rect(bx - 2.2, cy - 1.3, 4.4, 2.9, 1.2, lw, ink.wired_on);
    c.line(bx, cy + 1.6, bx, cy + 3.1, lw, ink.wired_on, true);
}

fn draw_wire_badge(
    c: &mut Canvas,
    ink: Ink,
    item: &Item,
    x: f64,
    border: f64,
    center_y: f64,
) {
    let Some((_, offset, mark_w)) = item.els.iter().find(|(el, _, _)| matches!(el, El::Mark { .. }))
    else {
        return;
    };
    let bx = x + border + offset + mark_w + 0.5;
    let cy = center_y - mark_w / 2.0 + 0.5;
    draw_plug_badge(c, ink, bx, cy);
}

fn draw_item(
    c: &mut Canvas,
    model: &BandModel,
    ink: Ink,
    item: &Item,
    x: f64,
    y: f64,
    dev: &BandDevice,
    flush_right: bool,
) {
    let paint = paint_for(model, ink, dev);
    if model.form == Form::Ring {
        draw_ring(c, model, &paint, dev, x, y);
        if paint.wired {
            draw_plug_badge(c, ink, x + RING_SIZE - 2.5, y + 2.5);
        }
        return;
    }
    if model.form == Form::Dial {
        draw_dial(c, model, &paint, dev, x, y);
        if paint.wired {
            draw_plug_badge(c, ink, x + DIAL_SIZE - 2.5, y + 2.5);
        }
        return;
    }
    let h = item.spec.h;
    if item.spec.ground {
        c.fill_round_rect(x, y, item.w, h, h / 2.0, ink.pill);
    }
    if item.spec.border {
        // vov-band.css .vb-cap.low is the low *state*, not the low level: a
        // 3% device that is charging keeps the ordinary edge.
        let color = if model.skin == Skin::Aurora {
            if dev.state == State::Low {
                pill_low(ink)
            } else {
                ink.pill_line
            }
        } else {
            ink.line
        };
        c.stroke_round_rect(
            x + 0.5,
            y + 0.5,
            item.w - 1.0,
            h - 1.0,
            (h - 1.0) / 2.0,
            1.0,
            color,
        );
    }
    if let Some(size) = item.spec.wm {
        let alpha = (255.0f64 * 0.17).round() as u8;
        let data = type_path(&dev.kind);
        svgpath::fill(
            c,
            data,
            x + item.w - 1.0 - size,
            y + 3.0,
            size,
            ink.ink.with_alpha(alpha),
        );
    }
    if let Some(rail) = item.spec.rail {
        // The last chip of a right-aligned row lets its rail run to the band's
        // edge, which the host puts exactly on Start / TrayNotifyWnd. Without
        // this the rail stopped 5-8 DIP short and image 2's gutter came back,
        // even though the slot itself was flush.
        draw_rail(
            c,
            rail,
            &paint,
            x,
            y,
            item.w,
            h,
            if flush_right { Some(0.0) } else { None },
        );
    }
    let border = if item.spec.border { 1.0 } else { 0.0 };
    let content_h = (h - item.spec.pad[0] - item.spec.pad[2] - border * 2.0).max(0.0);
    let center_y = y + border + item.spec.pad[0] + content_h / 2.0;
    for (el, offset, width) in &item.els {
        let ex = x + border + *offset;
        draw_el(c, model, &paint, el, ex, *width, center_y, dev);
    }
    if paint.wired && (model.form == Form::Chip || model.form == Form::Capsule) {
        draw_wire_badge(c, ink, item, x, border, center_y);
    }
    if paint.asleep && model.form == Form::Chip {
        // .vb.asleep.vb-chip::before: a 5x5 content box with a 1px border at
        // (1,1), so the ring's outer edge is 7x7.
        let lamp = ink.mut_.scaled_alpha(0.9);
        c.stroke_circle(x + 4.5, y + 4.5, 3.0, 1.0, lamp, false);
    }
}

/// vov-band.css --vb-pill-low: the AURORA capsule's edge while the reading is
/// low. The palette deliberately carries no field for it (it is a state edge,
/// not an ink token), so the two stylesheet values live here.
fn pill_low(ink: Ink) -> Argb {
    if ink.is_dark {
        Argb::rgba(0xff, 0x6b, 0x62, 115)
    } else {
        Argb::rgba(0xc4, 0x1e, 0x32, 128)
    }
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// How many items fit the band, with the page's second safety pass: if the
/// measured row (which can grow past the slot table when a reading is wide) does
/// not fit, drop the last device and relayout.
fn layout(c: &Canvas, model: &BandModel) -> Vec<Item> {
    let total = model.devices.len();
    let mut count = fit_count(total, model.form, model.skin, model.width_dip).min(total);
    if count == 0 {
        return Vec::new();
    }
    loop {
        let items: Vec<Item> = (0..count)
            .map(|index| build_item(c, model, &model.devices[index], index))
            .collect();
        let row: f64 = items.iter().map(|item| item.w).sum::<f64>()
            + row_gap(model.skin) * count.saturating_sub(1) as f64;
        if row <= model.width_dip - BAND_PAD + 0.5 || count <= 1 {
            return items;
        }
        count -= 1;
    }
}

fn draw_empty(c: &mut Canvas, model: &BandModel, ink: Ink) {
    if model.empty_text.is_empty() {
        return;
    }
    // The empty line is its own 26 DIP item, centred in the band the same way a
    // plate is (vov-band.css .vb-empty: 12px, letter-spacing .01em).
    let center_y = model.height_dip / 2.0;
    let params = TextParams::new(Face::Ui, 12.0, 400);
    text::draw(
        c,
        params,
        &model.empty_text,
        6.0,
        center_y,
        12.0 * 0.01,
        ink.mut_,
    );
}

/// Render one frame: premultiplied BGRA, top-down, exactly
/// round(width_dip * scale) x round(height_dip * scale) device pixels.
pub fn render(model: &BandModel) -> BandFrame {
    let scale = if model.scale.is_finite() && model.scale > 0.0 {
        model.scale
    } else {
        1.0
    };
    let width = (model.width_dip * scale).round().max(1.0) as u32;
    let height = (model.height_dip * scale).round().max(1.0) as u32;
    let mut frame = BandFrame {
        width,
        height,
        pixels: vec![0u8; width as usize * height as usize * 4],
        hits: Vec::new(),
        empty: model.devices.is_empty(),
    };
    let Some(mut surface) = Surface::new(width, height, scale) else {
        return frame;
    };
    let ink = palette(model.skin, model.theme);
    let mut hits: Vec<BandHit> = Vec::new();
    {
        let c = surface.canvas_mut();
        if model.devices.is_empty() {
            draw_empty(c, model, ink);
            frame.empty = true;
        } else {
            let items = layout(c, model);
            if !items.is_empty() {
                let row_width = items.iter().map(|item| item.w).sum::<f64>()
                    + row_gap(model.skin) * items.len().saturating_sub(1) as f64;
                // The row is flush on the edge alignment names: left-aligned
                // chips start at the window's left edge, right-aligned chips end
                // on its right edge (which the host places exactly on Start or
                // TrayNotifyWnd). Only a centred row keeps symmetric air. The
                // old 6 DIP trailing pad on every edge was the second half of the
                // 21 px gutter the owner measured at 150%.
                let x0 = match model.align {
                    Align::Left => 0.0,
                    Align::Center => (model.width_dip - row_width) / 2.0,
                    Align::Right => model.width_dip - row_width,
                }
                .max(0.0);
                let mut cursor = x0;
                let last = items.len().saturating_sub(1);
                for (position, item) in items.iter().enumerate() {
                    let device = &model.devices[item.index];
                    // Each instrument centres itself in the band: a 30 DIP dial
                    // still has a pixel of air in a 32 DIP band, and no row is
                    // clipped to a fixed 36 DIP box.
                    let top = (model.height_dip - item.spec.h) / 2.0;
                    let flush_right = model.align == Align::Right && position == last;
                    draw_item(c, model, ink, item, cursor, top, device, flush_right);
                    hits.push(BandHit {
                        id: device.id.clone(),
                        x: round1(cursor),
                        y: round1(top),
                        w: round1(item.w),
                        h: round1(item.spec.h),
                    });
                    cursor += item.w + row_gap(model.skin);
                }
            }
        }
    }
    frame.hits = hits;
    frame.pixels = surface.finish();
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Align, RingStyle, Side, Theme};

    fn device(id: &str, brand: &str, kind: &str, pct: Option<f64>, state: State) -> BandDevice {
        BandDevice {
            id: id.to_string(),
            name: id.to_string(),
            brand: brand.to_string(),
            kind: kind.to_string(),
            pct,
            pct_text: match pct {
                Some(value) => format!("{}", value.round() as i64),
                None => "\u{2014}".to_string(),
            },
            state,
            tip: String::new(),
        }
    }

    /// The four devices the preview frames are rendered with: two ROG channels,
    /// a XIBERIA headset that is asleep on a 15% reading, and a charging pad.
    fn sample() -> Vec<BandDevice> {
        vec![
            device("hid-0b05-1a72", "rog", "mouse", Some(82.0), State::Ok),
            device("hid-0b05-1c25", "rog", "keyboard", Some(100.0), State::Full),
            device("hid-36f9-f009", "siberia", "headset", Some(15.0), State::Asleep),
            device("hid-045e-0b13", "xbox", "gamepad", Some(3.0), State::Charging),
        ]
    }

    fn model(form: Form, skin: Skin, theme: Theme, devices: Vec<BandDevice>) -> BandModel {
        BandModel {
            skin,
            form,
            theme,
            side: Side::Left,
            align: Align::Left,
            ring: RingStyle::Continuous,
            reduce_motion: false,
            scale: 1.5,
            width_dip: 420.0,
            height_dip: 54.0,
            empty_text: "\u{8fd8}\u{6ca1}\u{6709}\u{8bbe}\u{5907}".to_string(),
            devices,
        }
    }

    fn pixel(frame: &BandFrame, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * frame.width + x) * 4) as usize;
        [
            frame.pixels[at],
            frame.pixels[at + 1],
            frame.pixels[at + 2],
            frame.pixels[at + 3],
        ]
    }

    #[test]
    fn the_frame_is_the_scaled_band_and_hits_follow_snapshot_order() {
        let frame = render(&model(Form::Chip, Skin::Void, Theme::Dark, sample()));
        assert_eq!(frame.width, 630);
        assert_eq!(frame.height, 81);
        assert!(!frame.empty);
        assert_eq!(frame.hits.len(), 4);
        for (index, hit) in frame.hits.iter().enumerate() {
            assert!(hit.x >= 0.0 && hit.y >= 0.0, "hit {index} negative");
            assert!(
                hit.x + hit.w <= 420.0 + 0.2,
                "hit {index} overflows the band"
            );
            assert!(
                hit.y + hit.h <= 54.0 + 0.2,
                "hit {index} overflows the height"
            );
            assert!(hit.w > 20.0, "hit {index} is not a plate");
        }
        for pair in frame.hits.windows(2) {
            assert!(pair[0].x < pair[1].x, "hits are not in drawing order");
        }
    }

    #[test]
    fn a_charging_chip_paints_the_bolt_colour() {
        let frame = render(&model(
            Form::Chip,
            Skin::Void,
            Theme::Dark,
            vec![device("x", "xbox", "gamepad", Some(55.0), State::Charging)],
        ));
        let bolt = palette(Skin::Void, Theme::Dark).bolt;
        let mut found = false;
        for px in frame.pixels.chunks_exact(4) {
            let alpha = f64::from(px[3]);
            if alpha < 140.0 {
                continue;
            }
            let b = f64::from(px[0]) * 255.0 / alpha;
            let g = f64::from(px[1]) * 255.0 / alpha;
            let r = f64::from(px[2]) * 255.0 / alpha;
            if (r - f64::from(bolt.r)).abs() < 30.0
                && (g - f64::from(bolt.g)).abs() < 30.0
                && (b - f64::from(bolt.b)).abs() < 30.0
            {
                found = true;
                break;
            }
        }
        assert!(found, "a charging chip drew no bolt-coloured pixel");
    }

    #[test]
    fn the_gauge_shows_the_reading() {
        let full = render(&model(
            Form::Chip,
            Skin::Void,
            Theme::Dark,
            vec![device("a", "rog", "mouse", Some(100.0), State::Ok)],
        ));
        let low = render(&model(
            Form::Chip,
            Skin::Void,
            Theme::Dark,
            vec![device("a", "rog", "mouse", Some(5.0), State::Low)],
        ));
        // The chip is 74 wide and 26 tall; the gauge is inset 5 and sits 4 up
        // from the bottom, 2.5 tall.
        let left = full.hits[0].x;
        let top = full.hits[0].y;
        let x = ((left + 74.0 - 5.0 - 3.0) * 1.5) as u32;
        let y = ((top + 26.0 - 4.0 - 1.25) * 1.5) as u32;
        let filled = pixel(&full, x, y);
        let empty = pixel(&low, x, y);
        assert!(filled[3] > 200, "the 100% gauge is not filled: {filled:?}");
        assert!(empty[3] < 120, "the 5% gauge is still filled: {empty:?}");
        assert_ne!(filled, empty);
    }

    #[test]
    fn every_skin_form_and_theme_draws_ink() {
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                for theme in [Theme::Dark, Theme::Light] {
                    let frame = render(&model(form, skin, theme, sample()));
                    let inked = frame.pixels.chunks_exact(4).filter(|px| px[3] > 0).count();
                    assert!(
                        inked > 300,
                        "{skin:?} {form:?} {theme:?} drew only {inked} pixels"
                    );
                }
            }
        }
    }

    #[test]
    fn every_state_draws_without_panicking() {
        for state in [
            State::Ok,
            State::Low,
            State::Charging,
            State::Full,
            State::Asleep,
            State::Connecting,
            State::Unknown,
        ] {
            for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
                for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                    let pct = match state {
                        State::Unknown => None,
                        _ => Some(42.0),
                    };
                    let frame = render(&model(
                        form,
                        skin,
                        Theme::Dark,
                        vec![device("d", "razer", "mouse", pct, state)],
                    ));
                    let inked = frame.pixels.chunks_exact(4).filter(|px| px[3] > 0).count();
                    assert!(
                        inked > 40,
                        "{state:?} {form:?} {skin:?} drew {inked} pixels"
                    );
                }
            }
        }
    }

    #[test]
    fn the_segmented_ring_and_its_continuous_twin_differ() {
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            let mut seg = model(
                Form::Ring,
                skin,
                Theme::Dark,
                vec![device("d", "rog", "mouse", Some(80.0), State::Ok)],
            );
            seg.ring = RingStyle::Segmented;
            let segmented = render(&seg);
            let continuous = render(&model(
                Form::Ring,
                skin,
                Theme::Dark,
                vec![device("d", "rog", "mouse", Some(80.0), State::Ok)],
            ));
            let seg_ink = segmented
                .pixels
                .chunks_exact(4)
                .filter(|px| px[3] > 0)
                .count();
            assert!(
                seg_ink > 200,
                "{skin:?} segmented ring drew {seg_ink} pixels"
            );
            assert_ne!(
                segmented.pixels, continuous.pixels,
                "{skin:?} segmented ring is identical to the continuous one"
            );
        }
    }

    #[test]
    fn frames_are_premultiplied_and_a_bare_empty_row_is_clear() {
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            let frame = render(&model(Form::Chip, skin, Theme::Light, sample()));
            for px in frame.pixels.chunks_exact(4) {
                assert!(px[0] <= px[3], "blue over alpha: {px:?}");
                assert!(px[1] <= px[3], "green over alpha: {px:?}");
                assert!(px[2] <= px[3], "red over alpha: {px:?}");
            }
        }
        let mut bare = model(Form::Chip, Skin::Void, Theme::Dark, Vec::new());
        bare.empty_text.clear();
        let frame = render(&bare);
        assert!(frame.empty);
        assert!(frame.hits.is_empty());
        assert!(
            frame.pixels.iter().all(|byte| *byte == 0),
            "empty row is not clear"
        );
    }

    #[test]
    fn an_empty_row_draws_the_no_device_line() {
        let frame = render(&model(Form::Chip, Skin::Void, Theme::Dark, Vec::new()));
        assert!(frame.empty);
        assert!(frame.hits.is_empty());
        let inked = frame.pixels.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(inked > 20, "the empty line drew {inked} pixels");
    }

    #[test]
    fn glyph_edges_carry_partial_alpha() {
        let frame = render(&model(Form::Chip, Skin::Void, Theme::Dark, sample()));
        let partial = frame
            .pixels
            .chunks_exact(4)
            .filter(|px| px[3] > 0 && px[3] < 255)
            .count();
        assert!(
            partial > 40,
            "glyphs came out with binary alpha: {partial} partial pixels"
        );
        let opaque = frame
            .pixels
            .chunks_exact(4)
            .filter(|px| px[3] == 255)
            .count();
        assert!(opaque > 20, "nothing is fully opaque: {opaque} pixels");
    }

    #[test]
    fn the_widest_reading_is_not_clipped_by_its_plate() {
        // 100% plus a bolt is the widest reading the band can draw. The plate is
        // content sized with the stylesheet's min-width, so the ink must end
        // inside the reported hit rectangle in every skin and both flat forms.
        let minimum = |skin: Skin, form: Form| -> f64 {
            match (form, skin) {
                (Form::Chip, Skin::Void) => 74.0,
                (Form::Chip, Skin::Aurora) => 78.0,
                (Form::Chip, Skin::Porcelain) => 78.0,
                (Form::Capsule, Skin::Void) => 92.0,
                (Form::Capsule, Skin::Aurora) => 112.0,
                (Form::Capsule, Skin::Porcelain) => 0.0,
                (Form::Ring, _) => 28.0,
                (Form::Dial, _) => 30.0,
            }
        };
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule] {
                let frame = render(&model(
                    form,
                    skin,
                    Theme::Dark,
                    vec![device(
                        "d",
                        "logitech",
                        "keyboard",
                        Some(100.0),
                        State::Charging,
                    )],
                ));
                let hit = &frame.hits[0];
                assert!(
                    hit.w >= minimum(skin, form) - 0.1,
                    "{skin:?} {form:?} shrank below its min-width: {}",
                    hit.w
                );
                let right = ((hit.x + hit.w) * 1.5).ceil() as u32;
                let mut inked_right = 0u32;
                for y in 0..frame.height {
                    for x in 0..frame.width {
                        if pixel(&frame, x, y)[3] > 0 {
                            inked_right = inked_right.max(x);
                        }
                    }
                }
                assert!(
                    inked_right < right,
                    "{skin:?} {form:?} painted past its plate: ink at {inked_right} >= {right}"
                );
            }
        }
    }

    #[test]
    fn a_projected_level_stays_inside_its_plate() {
        // A docked headset's number carries the approximation sign ("≈97"), one
        // glyph wider than the widest reading the old test covered. It must still
        // be content-sized, never clipped by the plate.
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule] {
                let mut dev = device("d", "xiberia", "headset", Some(97.0), State::Charging);
                dev.pct_text = "\u{2248}97".to_string();
                let frame = render(&model(form, skin, Theme::Dark, vec![dev]));
                let hit = &frame.hits[0];
                let right = ((hit.x + hit.w) * 1.5).ceil() as u32;
                let mut inked_right = 0u32;
                for y in 0..frame.height {
                    for x in 0..frame.width {
                        if pixel(&frame, x, y)[3] > 0 {
                            inked_right = inked_right.max(x);
                        }
                    }
                }
                assert!(
                    inked_right < right,
                    "{skin:?} {form:?} painted past its plate: ink at {inked_right} >= {right}"
                );
            }
        }
    }

    #[test]
    fn every_row_stays_inside_a_narrow_band() {
        // 120 DIP cannot hold four VOID chips (4 x 62 + 3 x 3 + 12 = 269), so the
        // row must drop devices instead of overflowing.
        for form in [Form::Chip, Form::Capsule] {
            let mut narrow = model(form, Skin::Void, Theme::Dark, sample());
            narrow.width_dip = 120.0;
            let frame = render(&narrow);
            assert!(!frame.hits.is_empty());
            for hit in &frame.hits {
                assert!(
                    hit.x + hit.w <= 120.0 + 0.5,
                    "{form:?} overflowed a 120 DIP band: {:?}",
                    hit
                );
            }
        }
    }

    #[test]
    fn align_keeps_the_row_flush_on_its_named_edge() {
        let mut left = model(Form::Chip, Skin::Void, Theme::Dark, sample());
        left.devices.truncate(1);
        left.align = Align::Left;
        let left = render(&left);
        // Flush left: the first plate starts at pixel 0, not at the old 6 DIP pad.
        assert!(left.hits[0].x.abs() < 0.2);
        let mut right = model(Form::Chip, Skin::Void, Theme::Dark, sample());
        right.devices.truncate(1);
        right.align = Align::Right;
        let right = render(&right);
        // Flush right: the last plate ends exactly on the window edge the host
        // puts on Start / TrayNotifyWnd. This is the 0.9.4.1.0.3 contract; the
        // old assertion required a 6 DIP trailing pad.
        assert!((right.hits[0].x + right.hits[0].w - 420.0).abs() < 0.2);
    }

    /// The band's alignment contract, on the real 32 DIP row: three skins, four
    /// forms, three alignments and one to four devices. Every hit stays inside
    /// the 6 DIP side pad, and every instrument centres itself vertically in the
    /// band instead of being clipped by a fixed row height.

    #[test]
    fn the_last_right_aligned_chip_rail_reaches_the_band_edge() {
        // Image 2's gutter: the slot was flush but the rail stopped 5 DIP short.
        // The last chip of a right-aligned row now draws its rail to the edge;
        // the muted track is ~34% alpha, well above the 17% type watermark that
        // also lives near the right edge.
        let mut m = model(
            Form::Chip,
            Skin::Void,
            Theme::Dark,
            vec![device("d", "logitech", "mouse", Some(100.0), State::Ok)],
        );
        m.width_dip = 200.0;
        m.height_dip = 32.0;
        m.align = Align::Right;
        let frame = render(&m);
        let scale = frame.height as f64 / 32.0;
        // 100% fills the whole gauge. The gauge centre is below the 17% type
        // watermark, whose alpha is 41 like the track; the bright fill is 255,
        // so only the flushed rail can put opaque pixels this close to the edge.
        let y = ((3.0 + 26.0 - 4.0 - 2.5 / 2.0) * scale) as u32;
        let mut max_alpha = 0u8;
        for x in (frame.width.saturating_sub(6))..frame.width {
            let index = ((y.min(frame.height - 1) * frame.width + x) * 4 + 3) as usize;
            max_alpha = max_alpha.max(frame.pixels[index]);
        }
        assert!(
            max_alpha >= 200,
            "the last rail stopped before the edge: max alpha {max_alpha} near x={}",
            frame.width
        );
    }

    #[test]
    fn every_skin_form_and_align_keeps_the_row_inside_the_band() {
        let width = 720.0;
        let height = 32.0;
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                for align in [Align::Left, Align::Center, Align::Right] {
                    for count in 1..=4 {
                        let mut m =
                            model(form, skin, Theme::Dark, sample()[..count].to_vec());
                        m.width_dip = width;
                        m.height_dip = height;
                        m.align = align;
                        m.scale = 1.0;
                        let frame = render(&m);
                        assert_eq!(
                            frame.hits.len(),
                            count,
                            "{skin:?} {form:?} {align:?} drew {} of {count}",
                            frame.hits.len()
                        );
                        for hit in &frame.hits {
                            assert!(
                                hit.x >= -0.5,
                                "{skin:?} {form:?} {align:?} starts at {}",
                                hit.x
                            );
                            assert!(
                                hit.x + hit.w <= width + 0.5,
                                "{skin:?} {form:?} {align:?} ends at {}",
                                hit.x + hit.w
                            );
                            assert!(hit.y >= -0.5, "negative top: {hit:?}");
                            assert!(
                                hit.y + hit.h <= height + 0.5,
                                "{skin:?} {form:?} {align:?} overflows the band: {hit:?}"
                            );
                            assert!(
                                (hit.y + hit.h / 2.0 - height / 2.0).abs() <= 0.5,
                                "{skin:?} {form:?} {align:?} is not vertically centred: {hit:?}"
                            );
                        }
                        let first = &frame.hits[0];
                        let last = frame.hits.last().expect("a hit");
                        match align {
                            Align::Left => assert!(
                                first.x.abs() <= 0.5,
                                "{skin:?} {form:?} left row starts at {}",
                                first.x
                            ),
                            Align::Right => assert!(
                                (last.x + last.w - width).abs() <= 0.5,
                                "{skin:?} {form:?} right row ends at {}",
                                last.x + last.w
                            ),
                            Align::Center => {
                                let row_center =
                                    (first.x + last.x + last.w) / 2.0;
                                assert!(
                                    (row_center - width / 2.0).abs() <= 0.5,
                                    "{skin:?} {form:?} centre row sits at {row_center}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// The host's real box: 488.7 x 32 DIP at 150%. This is the frame that the
    /// taskbar uploads, so it must carry ink for every skin and form and every
    /// hit must be centred in the 32 DIP row (a 30 DIP dial leaves 1 DIP above
    /// and below instead of being clipped by the deleted 36 DIP row).
    #[test]
    fn a_thirty_two_dip_band_draws_ink_for_every_skin_and_form() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/vov-band-frames");
        std::fs::create_dir_all(&root).expect("frame directory");
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                let mut m = model(form, skin, Theme::Dark, sample());
                m.width_dip = 488.67;
                m.height_dip = 32.0;
                m.scale = 1.5;
                let frame = render(&m);
                assert_eq!(frame.width, 733);
                assert_eq!(frame.height, 48);
                let inked = frame.pixels.chunks_exact(4).filter(|px| px[3] > 0).count();
                assert!(
                    inked > 200,
                    "{skin:?} {form:?} drew only {inked} pixels in the real band box"
                );
                for hit in &frame.hits {
                    assert!(
                        (hit.y + hit.h / 2.0 - 16.0).abs() <= 0.5,
                        "{skin:?} {form:?} is not centred in the 32 DIP box: {hit:?}"
                    );
                }
                crate::bmp::write_bmp(
                    &root.join(format!("{}-{}.bmp", skin.key(), form.key())),
                    &frame,
                )
                .expect("write band frame");
            }
        }
    }

    #[test]
    fn writes_preview_frames() {
        if std::env::var("VOV_BAND_WRITE_FRAMES").ok().as_deref() != Some("1") {
            return;
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../.dsh-meow/band-frames");
        std::fs::create_dir_all(&root).expect("preview directory");
        let mut frames: Vec<(BandFrame, [u8; 3])> = Vec::new();
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                for theme in [Theme::Dark, Theme::Light] {
                    let frame = render(&model(form, skin, theme, sample()));
                    let name = format!("{}-{}-{}.bmp", skin.key(), form.key(), theme.key());
                    crate::bmp::write_bmp(&root.join(name), &frame).expect("bmp");
                    frames.push((frame, crate::bmp::theme_background(theme)));
                }
            }
        }
        // The projected level is the only reading wider than "100%" (it carries
        // the approximation sign); one frame exists so the glyph can be eyeballed
        // instead of trusted.
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            let mut projected = device("d", "xiberia", "headset", Some(97.0), State::Charging);
            projected.pct_text = "\u{2248}97".to_string();
            let frame = render(&model(Form::Chip, skin, Theme::Dark, vec![projected]));
            let name = format!("{}-chip-estimate.bmp", skin.key());
            crate::bmp::write_bmp(&root.join(name), &frame).expect("bmp");
        }
        let (width, height, pixels) = crate::bmp::contact_sheet(&frames, 8);
        crate::bmp::write_bgra(&root.join("contact-sheet.bmp"), width, height, &pixels)
            .expect("contact sheet");
    }
    #[test]
    fn wired_renders_infinity_on_every_skin_form_and_theme() {
        assert_eq!(State::parse("wired"), State::Wired);
        for skin in [Skin::Void, Skin::Aurora, Skin::Porcelain] {
            for form in [Form::Chip, Form::Capsule, Form::Ring, Form::Dial] {
                for theme in [Theme::Dark, Theme::Light] {
                    let mut wired = device("wired", "rog", "keyboard", None, State::Wired);
                    wired.pct_text = "\u{221e}".to_string();
                    let mut m = model(form, skin, theme, vec![wired]);
                    m.width_dip = 488.0;
                    m.height_dip = 32.0;
                    let frame = render(&m);
                    assert!(!frame.empty, "wired {form:?} is not the empty row");
                    assert_eq!(frame.hits.len(), 1, "wired {form:?} hit count");
                    assert!(
                        frame.hits[0].w >= 24.0,
                        "wired {form:?} keeps a drawable slot for {skin:?}/{theme:?}"
                    );
                    if form == Form::Chip {
                        assert!(
                            frame.hits[0].w >= slot(Form::Chip, skin),
                            "wired chip keeps the slot width for {skin:?}/{theme:?}"
                        );
                    }
                    // Every wired form must actually paint the cold wired ink
                    // (∞ figure / full rail / ticks / plug badge), not the
                    // neutral unknown grey it used before the linkage pass.
                    let wired = palette(skin, theme).wired;
                    let want = [wired.b, wired.g, wired.r, 0xff];
                    let painted = frame
                        .pixels
                        .chunks_exact(4)
                        .filter(|px| px[0] == want[0] && px[1] == want[1] && px[2] == want[2] && px[3] == want[3])
                        .count();
                    assert!(
                        painted > 6,
                        "wired {form:?} paints only {painted} wired-ink pixels for {skin:?}/{theme:?}"
                    );
                }
            }
        }
    }
}
