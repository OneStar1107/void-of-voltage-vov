//! Uncompressed BMP output for the preview frames.
//!
//! The band's frame is premultiplied BGRA; a BMP wants straight alpha, so the
//! writer undoes the premultiplication. The headers are written by hand because
//! a 32-bit bitmap that keeps its alpha needs BITMAPV4HEADER plus BI_BITFIELDS,
//! which the older BITMAPINFOHEADER cannot express.

use std::io;
use std::path::Path;

use crate::model::{BandFrame, Theme};

const FILE_HEADER: u32 = 14;
const V4_HEADER: u32 = 108;

/// Write one frame as a 32-bit BMP that keeps its alpha channel.
pub fn write_bmp(path: &Path, frame: &BandFrame) -> io::Result<()> {
    let mut straight = Vec::with_capacity(frame.pixels.len());
    for px in frame.pixels.chunks_exact(4) {
        let alpha = u32::from(px[3]);
        if alpha == 0 {
            straight.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        let unb =
            |value: u8| -> u8 { ((u32::from(value) * 255 + alpha / 2) / alpha).min(255) as u8 };
        straight.extend_from_slice(&[unb(px[0]), unb(px[1]), unb(px[2]), px[3]]);
    }
    write_bgra(path, frame.width, frame.height, &straight)
}

/// Write straight-alpha BGRA pixels as a 32-bit BMP. The height is written
/// negative, so the file is top-down like the frame buffer.
pub fn write_bgra(path: &Path, width: u32, height: u32, pixels: &[u8]) -> io::Result<()> {
    let stride = width * 4;
    let image_size = stride * height;
    let offset = FILE_HEADER + V4_HEADER;
    let mut out = Vec::with_capacity((offset + image_size) as usize);
    // BITMAPFILEHEADER
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(offset + image_size).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    // BITMAPV4HEADER
    out.extend_from_slice(&V4_HEADER.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0x00FF_0000u32.to_le_bytes());
    out.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
    out.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
    out.extend_from_slice(&0xFF00_0000u32.to_le_bytes());
    out.extend_from_slice(&0x7352_4742u32.to_le_bytes()); // LCS_sRGB
    out.extend_from_slice(&[0u8; 36]);
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    debug_assert_eq!(out.len(), offset as usize);
    for row in 0..height {
        let start = (row * stride) as usize;
        let end = start + stride as usize;
        out.extend_from_slice(&pixels[start..end.min(pixels.len())]);
    }
    std::fs::write(path, out)
}

/// Stack frames vertically with a gap between them, each composited over the
/// taskbar colour of its theme: that is what the band looks like in place, and
/// it is the only background on which both the dark-theme light ink and the
/// light-theme dark ink can be checked in one image.
pub fn contact_sheet(frames: &[(BandFrame, [u8; 3])], gap: u32) -> (u32, u32, Vec<u8>) {
    let width = frames
        .iter()
        .map(|(frame, _)| frame.width)
        .max()
        .unwrap_or(1);
    let mut height = gap;
    for (frame, _) in frames {
        height += frame.height + gap;
    }
    let mut out = vec![0u8; (width * height * 4) as usize];
    let mut y0 = gap;
    for (frame, background) in frames {
        for y in 0..frame.height {
            for x in 0..frame.width {
                let at = ((y * frame.width + x) * 4) as usize;
                let alpha = u32::from(frame.pixels[at + 3]);
                let over = |channel: u8, bg: u8| -> u8 {
                    let value = u32::from(channel) + u32::from(bg) * (255 - alpha) / 255;
                    value.min(255) as u8
                };
                let target = (((y0 + y) * width + x) * 4) as usize;
                out[target] = over(frame.pixels[at], background[2]);
                out[target + 1] = over(frame.pixels[at + 1], background[1]);
                out[target + 2] = over(frame.pixels[at + 2], background[0]);
                out[target + 3] = 255;
            }
        }
        y0 += frame.height + gap;
    }
    (width, height, out)
}

/// The taskbar colour a theme is composited over in the contact sheet.
pub fn theme_background(theme: Theme) -> [u8; 3] {
    if theme == Theme::Dark {
        [0x15, 0x16, 0x1a]
    } else {
        [0xff, 0xff, 0xff]
    }
}
