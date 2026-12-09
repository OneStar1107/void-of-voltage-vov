#!/usr/bin/env node
// Generate app/src-tauri/src/type_marks.rs from tools/type-glyphs.mjs.
//
// The tray draws each device's type badge from a baked coverage mask: no image
// decoder, no font engine, nothing scaled at runtime. Every badge is rasterised
// at each size it is drawn at, so the 13 px and 10 px versions are not the same
// pixels resampled twice.
//
// Run: node tools/build-type-marks.mjs

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { GLYPHS, TYPE_SIZES, rasterize } from './type-glyphs.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const out = path.join(root, 'app', 'src-tauri', 'src', 'type_marks.rs');

const badges = [];
for (const size of TYPE_SIZES) {
  for (const glyph of GLYPHS) {
    const mask = rasterize(glyph.polys, size);
    const solid = mask.reduce((sum, value) => sum + (value > 128 ? 1 : 0), 0);
    if (solid < 6) {
      throw new Error(glyph.id + ' at ' + size + ' px has only ' + solid + ' solid pixels');
    }
    const bytes = Array.from(mask);
    const rows = [];
    for (let i = 0; i < bytes.length; i += 24) rows.push('    ' + bytes.slice(i, i + 24).join(', ') + ',');
    badges.push({
      name: glyph.id + '_' + size,
      kind: glyph.id.toLowerCase(),
      size,
      solid,
      body: rows.join('\n'),
    });
  }
}

const lines = [];
lines.push('//! Device-type badges for the tray icons. **Generated - do not edit.**');
lines.push('//!');
lines.push('//! tools/build-type-marks.mjs rasterises the polygons in tools/type-glyphs.mjs');
lines.push('//! at every size the tray draws, so a badge is never scaled at runtime and no');
lines.push('//! image decoder or font engine is needed. Re-run the script after changing a');
lines.push('//! shape or a size.');
lines.push('');
lines.push('/// One square coverage mask: 0 empty, 255 solid, row major.');
lines.push('#[derive(Clone, Copy)]');
lines.push('pub struct Sprite {');
lines.push('    pub px: u8,');
lines.push('    pub alpha: &\'static [u8],');
lines.push('}');
lines.push('');
for (const badge of badges) {
  const area = badge.size * badge.size;
  lines.push('/// ' + badge.kind + ' at ' + badge.size + ' px (' + badge.solid + ' solid px)');
  lines.push('const ' + badge.name + ': [u8; ' + area + '] = [');
  lines.push(badge.body);
  lines.push('];');
  lines.push('');
}
lines.push('/// Map a device type and a badge box to its mask. An unknown type or a box');
lines.push('/// that was never rasterised returns None, so the caller keeps the mark alone');
lines.push('/// instead of stretching another size.');
lines.push('pub fn sprite_for(kind: &str, px: u8) -> Option<Sprite> {');
lines.push('    let kind = kind.trim().to_ascii_lowercase();');
lines.push('    let mask: &\'static [u8] = match (kind.as_str(), px) {');
for (const badge of badges) {
  lines.push('        (' + JSON.stringify(badge.kind) + ', ' + badge.size + ') => &' + badge.name + ',');
}
lines.push('        _ => return None,');
lines.push('    };');
lines.push('    Some(Sprite {');
lines.push('        px,');
lines.push('        alpha: mask,');
lines.push('    })');
lines.push('}');
lines.push('');
lines.push('const _: () = assert!(MOUSE_13.len() == 13 * 13);');
lines.push('');

fs.writeFileSync(out, lines.join('\n'), 'utf8');
console.log('wrote ' + path.relative(root, out) + ' (' + badges.length + ' masks at ' + TYPE_SIZES.join('/') + ' px)');