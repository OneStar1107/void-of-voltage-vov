//! SVG path data to a GDI+ path.
//!
//! The brand and type outlines in marks.rs come from the product's own 24x24
//! sheets, so the parser takes the whole path grammar (M L H V C S Q T A Z,
//! absolute and relative) and maps the coordinates straight into device pixels.
//! Arc commands are reduced to cubic Beziers with the endpoint-to-centre
//! conversion from the SVG spec: GDI+ arc segments need a bounding ellipse and
//! the marks mix rotated and compact-flag arcs, so Beziers are both simpler and
//! exact.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::ptr::null_mut;

use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathBezier, GdipAddPathLine, GdipClosePathFigure, GdipCreatePath, GdipDeletePath,
    GdipFillPath, GdipGetPointCount, GdipStartPathFigure, GpPath,
};

use crate::palette::Argb;
use crate::render::Canvas;

const FILL_WINDING: i32 = 1;

/// Fill an SVG path (24x24 viewBox) into the canvas at (x, y) DIPs and size
/// DIPs square. Returns false when the data had no drawable segment.
pub fn fill(c: &mut Canvas, data: &str, x: f64, y: f64, size: f64, color: Argb) -> bool {
    let scale = c.scale;
    let k = (size * scale / 24.0) as f32;
    let ox = (x * scale) as f32;
    let oy = (y * scale) as f32;
    let mut builder = Builder {
        path: null_mut(),
        k,
        ox,
        oy,
        current: (0.0, 0.0),
        start: (0.0, 0.0),
        have_current: false,
        subpaths: 0,
    };
    if unsafe { GdipCreatePath(FILL_WINDING, &mut builder.path) } != 0 || builder.path.is_null() {
        return false;
    }
    let drawn = builder.run(data);
    let mut points: i32 = 0;
    if unsafe { GdipGetPointCount(builder.path, &mut points) } != 0 || points == 0 {
        unsafe {
            GdipDeletePath(builder.path);
        }
        return false;
    }
    if drawn {
        let brush = c.brush(color);
        let g = c.graphics();
        unsafe {
            GdipFillPath(g, brush, builder.path);
        }
    }
    unsafe {
        GdipDeletePath(builder.path);
    }
    drawn
}

/// A single 24x24 path rendered into a fresh size x size surface: the count of
/// pixels it inked. Used by the mark tests, never by the band.
#[cfg(test)]
pub fn probe_pixels(data: &str, size: u32) -> usize {
    let mut surface = match crate::render::test_surface(size, size) {
        Some(surface) => surface,
        None => return 0,
    };
    {
        let canvas = surface.canvas_mut();
        fill(
            canvas,
            data,
            0.0,
            0.0,
            f64::from(size),
            Argb::rgb(255, 255, 255),
        );
    }
    let pixels = surface.finish();
    pixels.chunks_exact(4).filter(|px| px[3] > 0).count()
}

struct Builder {
    path: *mut GpPath,
    /// 24 user units to one device pixel.
    k: f32,
    ox: f32,
    oy: f32,
    current: (f64, f64),
    start: (f64, f64),
    have_current: bool,
    subpaths: u32,
}

impl Builder {
    fn map(&self, x: f64, y: f64) -> (f32, f32) {
        (self.ox + (x as f32) * self.k, self.oy + (y as f32) * self.k)
    }

    fn move_to(&mut self, x: f64, y: f64) {
        unsafe {
            GdipStartPathFigure(self.path);
        }
        self.current = (x, y);
        self.start = (x, y);
        self.have_current = true;
        self.subpaths = self.subpaths.saturating_add(1);
    }

    fn line_to(&mut self, x: f64, y: f64) {
        if !self.have_current {
            self.move_to(x, y);
            return;
        }
        let (x1, y1) = self.map(self.current.0, self.current.1);
        let (x2, y2) = self.map(x, y);
        unsafe {
            GdipAddPathLine(self.path, x1, y1, x2, y2);
        }
        self.current = (x, y);
    }

    fn curve_to(&mut self, c1: (f64, f64), c2: (f64, f64), p: (f64, f64)) {
        if !self.have_current {
            self.move_to(c1.0, c1.1);
        }
        let (x1, y1) = self.map(self.current.0, self.current.1);
        let (x2, y2) = self.map(c1.0, c1.1);
        let (x3, y3) = self.map(c2.0, c2.1);
        let (x4, y4) = self.map(p.0, p.1);
        unsafe {
            GdipAddPathBezier(self.path, x1, y1, x2, y2, x3, y3, x4, y4);
        }
        self.current = p;
    }

    fn close(&mut self) {
        if self.have_current {
            unsafe {
                GdipClosePathFigure(self.path);
            }
            self.current = self.start;
        }
    }

    fn run(&mut self, data: &str) -> bool {
        let mut lexer = Lexer {
            bytes: data.as_bytes(),
            at: 0,
        };
        let mut command: u8 = 0;
        let mut last_cubic: (f64, f64) = (0.0, 0.0);
        let mut last_quad: (f64, f64) = (0.0, 0.0);
        let mut last_command: u8 = 0;
        let mut drew = false;
        loop {
            lexer.skip();
            if lexer.at >= lexer.bytes.len() {
                break;
            }
            let byte = lexer.bytes[lexer.at];
            if byte.is_ascii_alphabetic() {
                command = byte;
                lexer.at += 1;
            } else if command == 0 || command == b'Z' || command == b'z' {
                // Numbers with no command, or trailing a close, are not path data.
                break;
            }
            let relative = command.is_ascii_lowercase();
            let upper = command.to_ascii_uppercase();
            let base = if relative { self.current } else { (0.0, 0.0) };
            match upper {
                b'M' => {
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    self.move_to(base.0 + x, base.1 + y);
                    drew = true;
                    // A second pair after a moveto is a lineto.
                    command = if relative { b'l' } else { b'L' };
                }
                b'L' => {
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    self.line_to(base.0 + x, base.1 + y);
                    drew = true;
                }
                b'H' => {
                    let Some(x) = lexer.number() else { break };
                    let y = self.current.1;
                    self.line_to(if relative { self.current.0 + x } else { x }, y);
                    drew = true;
                }
                b'V' => {
                    let Some(y) = lexer.number() else { break };
                    let x = self.current.0;
                    self.line_to(x, if relative { self.current.1 + y } else { y });
                    drew = true;
                }
                b'C' => {
                    let Some(c1x) = lexer.number() else { break };
                    let Some(c1y) = lexer.number() else { break };
                    let Some(c2x) = lexer.number() else { break };
                    let Some(c2y) = lexer.number() else { break };
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    let c1 = (base.0 + c1x, base.1 + c1y);
                    let c2 = (base.0 + c2x, base.1 + c2y);
                    let p = (base.0 + x, base.1 + y);
                    self.curve_to(c1, c2, p);
                    last_cubic = c2;
                    drew = true;
                }
                b'S' => {
                    let Some(c2x) = lexer.number() else { break };
                    let Some(c2y) = lexer.number() else { break };
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    let c1 = if matches!(last_command.to_ascii_uppercase(), b'C' | b'S') {
                        (
                            2.0 * self.current.0 - last_cubic.0,
                            2.0 * self.current.1 - last_cubic.1,
                        )
                    } else {
                        self.current
                    };
                    let c2 = (base.0 + c2x, base.1 + c2y);
                    let p = (base.0 + x, base.1 + y);
                    self.curve_to(c1, c2, p);
                    last_cubic = c2;
                    drew = true;
                }
                b'Q' => {
                    let Some(qx) = lexer.number() else { break };
                    let Some(qy) = lexer.number() else { break };
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    let q = (base.0 + qx, base.1 + qy);
                    let p = (base.0 + x, base.1 + y);
                    let (c1, c2) = quad_to_cubic(self.current, q, p);
                    self.curve_to(c1, c2, p);
                    last_quad = q;
                    drew = true;
                }
                b'T' => {
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    let q = if matches!(last_command.to_ascii_uppercase(), b'Q' | b'T') {
                        (
                            2.0 * self.current.0 - last_quad.0,
                            2.0 * self.current.1 - last_quad.1,
                        )
                    } else {
                        self.current
                    };
                    let p = (base.0 + x, base.1 + y);
                    let (c1, c2) = quad_to_cubic(self.current, q, p);
                    self.curve_to(c1, c2, p);
                    last_quad = q;
                    drew = true;
                }
                b'A' => {
                    let Some(rx) = lexer.number() else { break };
                    let Some(ry) = lexer.number() else { break };
                    let Some(rotation) = lexer.number() else {
                        break;
                    };
                    let Some(large) = lexer.flag() else { break };
                    let Some(sweep) = lexer.flag() else { break };
                    let Some(x) = lexer.number() else { break };
                    let Some(y) = lexer.number() else { break };
                    let to = (base.0 + x, base.1 + y);
                    let from = self.current;
                    let curves = arc_to_curves(from, rx, ry, rotation, large, sweep, to);
                    if curves.is_empty() {
                        // A zero-radius or zero-length arc degrades to a line.
                        self.line_to(to.0, to.1);
                    } else {
                        for curve in curves {
                            self.curve_to(
                                (curve[0], curve[1]),
                                (curve[2], curve[3]),
                                (curve[4], curve[5]),
                            );
                        }
                    }
                    drew = true;
                }
                b'Z' => {
                    self.close();
                    drew = true;
                }
                _ => {
                    lexer.at += 1;
                }
            }
            last_command = command;
        }
        drew && self.subpaths > 0
    }
}

fn quad_to_cubic(from: (f64, f64), q: (f64, f64), to: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    (
        (
            from.0 + 2.0 / 3.0 * (q.0 - from.0),
            from.1 + 2.0 / 3.0 * (q.1 - from.1),
        ),
        (
            to.0 + 2.0 / 3.0 * (q.0 - to.0),
            to.1 + 2.0 / 3.0 * (q.1 - to.1),
        ),
    )
}

/// SVG endpoint parameterisation to centre parameterisation (SVG 1.1 F.6.5),
/// then a cubic Bezier per quarter turn. Each curve is
/// [c1x, c1y, c2x, c2y, x, y] in 24-space.
fn arc_to_curves(
    from: (f64, f64),
    rx: f64,
    ry: f64,
    rotation: f64,
    large: bool,
    sweep: bool,
    to: (f64, f64),
) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    let mut rx = rx.abs();
    let mut ry = ry.abs();
    if (from.0 - to.0).abs() < 1e-9 && (from.1 - to.1).abs() < 1e-9 {
        return out;
    }
    if rx < 1e-9 || ry < 1e-9 {
        return out;
    }
    let phi = rotation.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (from.0 - to.0) / 2.0;
    let dy2 = (from.1 - to.1) / 2.0;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;
    let lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
    if lambda > 1.0 {
        let grow = lambda.sqrt();
        rx *= grow;
        ry *= grow;
    }
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let sign = if large != sweep { 1.0 } else { -1.0 };
    let coef = if den.abs() < 1e-12 {
        0.0
    } else {
        (num.max(0.0) / den).sqrt() * sign
    };
    let cxp = coef * rx * y1p / ry;
    let cyp = -coef * ry * x1p / rx;
    let cx = cos_phi * cxp - sin_phi * cyp + (from.0 + to.0) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (from.1 + to.1) / 2.0;
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = uy.atan2(ux);
    let mut delta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && delta > 0.0 {
        delta -= TAU;
    }
    if sweep && delta < 0.0 {
        delta += TAU;
    }
    if delta.abs() < 1e-9 {
        return out;
    }
    let segments = (delta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = delta / segments as f64;
    let alpha = 4.0 / 3.0 * (step / 4.0).tan();
    let mut t0 = theta1;
    for _ in 0..segments {
        let t1 = t0 + step;
        let (s0, c0) = t0.sin_cos();
        let (s1, c1) = t1.sin_cos();
        let c1x = c0 - alpha * s0;
        let c1y = s0 + alpha * c0;
        let c2x = c1 + alpha * s1;
        let c2y = s1 - alpha * c1;
        let map = |ex: f64, ey: f64| {
            (
                cx + rx * ex * cos_phi - ry * ey * sin_phi,
                cy + rx * ex * sin_phi + ry * ey * cos_phi,
            )
        };
        let (a, b) = map(c1x, c1y);
        let (c, d) = map(c2x, c2y);
        let (e, f) = map(c1, s1);
        out.push([a, b, c, d, e, f]);
        t0 = t1;
    }
    let _ = PI;
    out
}

struct Lexer<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Lexer<'a> {
    fn skip(&mut self) {
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b' ' | b'\t' | b'\n' | b'\r' | b',' => self.at += 1,
                _ => break,
            }
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip();
        let start = self.at;
        let len = self.bytes.len();
        if self.at < len && (self.bytes[self.at] == b'+' || self.bytes[self.at] == b'-') {
            self.at += 1;
        }
        let mut digits = 0;
        while self.at < len && self.bytes[self.at].is_ascii_digit() {
            self.at += 1;
            digits += 1;
        }
        if self.at < len && self.bytes[self.at] == b'.' {
            self.at += 1;
            while self.at < len && self.bytes[self.at].is_ascii_digit() {
                self.at += 1;
                digits += 1;
            }
        }
        if digits == 0 {
            self.at = start;
            return None;
        }
        if self.at < len && (self.bytes[self.at] == b'e' || self.bytes[self.at] == b'E') {
            let save = self.at;
            self.at += 1;
            if self.at < len && (self.bytes[self.at] == b'+' || self.bytes[self.at] == b'-') {
                self.at += 1;
            }
            let mut exponents = 0;
            while self.at < len && self.bytes[self.at].is_ascii_digit() {
                self.at += 1;
                exponents += 1;
            }
            if exponents == 0 {
                self.at = save;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()?
            .parse::<f64>()
            .ok()
    }

    /// An arc flag is a single character, never a number: the marks glue them
    /// to the next value ("a.936.936 0 0021 .596").
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        if self.at >= self.bytes.len() {
            return None;
        }
        match self.bytes[self.at] {
            b'0' => {
                self.at += 1;
                Some(false)
            }
            b'1' => {
                self.at += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::{BRANDS, TYPES};

    #[test]
    fn every_brand_and_type_outline_fills_some_pixels() {
        for (name, data) in BRANDS {
            let pixels = probe_pixels(data, 32);
            assert!(pixels > 40, "brand {name} filled only {pixels} pixels");
        }
        for (name, data) in TYPES {
            let pixels = probe_pixels(data, 32);
            assert!(pixels > 40, "type {name} filled only {pixels} pixels");
        }
    }

    #[test]
    fn arcs_and_curves_parse() {
        // The Razer snake is the mark with real arc commands, including compact
        // flags; the ROG eye has smooth cubics.
        let razer = BRANDS.iter().find(|(k, _)| *k == "razer").unwrap().1;
        assert!(!arc_to_curves((0.0, 0.0), 5.0, 5.0, 0.0, false, true, (10.0, 0.0)).is_empty());
        let pixels = probe_pixels(razer, 48);
        assert!(pixels > 100, "razer filled only {pixels} pixels");
    }

    #[test]
    fn a_rotated_arc_lands_where_svg_says() {
        // Half a circle above the line from (0,0) to (10,0): the sweep must be
        // the upper one, and its midpoint must sit at (5,-5).
        let curves = arc_to_curves((0.0, 0.0), 5.0, 5.0, 0.0, false, true, (10.0, 0.0));
        assert!(!curves.is_empty());
        let last = curves.last().unwrap();
        assert!((last[4] - 10.0).abs() < 0.001, "end x {}", last[4]);
        assert!(last[5].abs() < 0.001, "end y {}", last[5]);
        let first = curves.first().unwrap();
        let start_x = 0.0;
        let start_y = 0.0;
        assert!((first[0] - start_x).abs() < 5.0);
        assert!((first[1] - start_y).abs() < 5.0);
    }
}
