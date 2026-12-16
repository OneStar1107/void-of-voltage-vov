//! VOV's native taskbar band.
//!
//! The band used to be a transparent WebView2 page. Everything it drew is here
//! instead: the layout that decides which chips fit, the two light/dark
//! palettes, the SVG path parser for the brand and device marks, and a GDI+
//! renderer that produces a premultiplied BGRA frame the host can upload with
//! `UpdateLayeredWindow`.
//!
//! This crate has no Tauri and no WebView dependency: it renders a frame from a
//! [BandModel] and returns the chip rectangles the hover label hit-tests
//! against, so the whole surface can be tested without a taskbar.

mod bmp;
mod marks;
mod model;
mod palette;
mod parts;
mod render;
mod svgpath;
mod text;

pub use model::{
    fit_count, gap, signature, slot, Align, BandDevice, BandFrame, BandHit, BandModel, Form,
    RingStyle, Side, Skin, State, Theme,
};
pub use parts::{band_primary_indices, BandPartRow};
pub use bmp::{contact_sheet, theme_background, write_bmp, write_bgra};
pub use palette::{palette, Argb, Ink};
pub use render::render;
