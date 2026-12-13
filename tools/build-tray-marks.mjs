#!/usr/bin/env node
// Build assets/tray/brand-marks.bin from the marks the UI already draws.
//
// `app/ui/brand-marks.js` is the single source of truth for which brand has
// which mark: the taskbar chips, the panel and now the tray icon all draw the
// same path data, so a mark can never drift between the UI and the tray.
//
// The tray paints a 24 px icon at 150% scaling, so each mark is rasterised to
// the box it actually occupies on that canvas and stored as an 8-bit coverage
// mask; the colour is decided at draw time (white base, level colour fill).
//
// Requires sharp (generation-time only, never shipped):
//   npm install --no-save sharp
// Run: node tools/build-tray-marks.mjs

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import {
  ART_24, ART_32, ART_CHARGING, BOLT_24, BOLT_32, BRAND_IDS, COMPACT_IDS,
  expectedLength, pack, standaloneSvg,
} from './tray-marks-core.mjs';

const require = createRequire(import.meta.url);
const sharp = require('sharp');

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const markSource = fs.readFileSync(path.join(root, 'app', 'ui', 'brand-marks.js'), 'utf8');
const logoDir = path.join(root, 'design', 'prototypes', 'logos');
const outDir = path.join(root, 'assets', 'tray');

// The UI module only needs a `window`; running it here keeps the tray and the
// chips on one implementation instead of a second copy of the path data.
const sandbox = {};
new Function('window', markSource)(sandbox);
const brandMark = sandbox.brandMark;
const brandMarkCompact = sandbox.brandMarkCompact;
if (typeof brandMark !== 'function') throw new Error('app/ui/brand-marks.js did not expose brandMark()');
// The stored order has to match the sheet, otherwise every mask lands on the
// wrong brand. The module exports the ids it really has, so a drift fails here
// instead of silently painting a Razer snake on a Logitech mouse.
// The stored order has to match the sheet, otherwise every mask lands on the
// wrong brand. The module exports the ids it really has, plus the neutral
// fallback tile the tray appends here.
const moduleIds = (sandbox.BRAND_IDS || []).concat(['any']);
if (!Array.isArray(moduleIds) || moduleIds.length !== BRAND_IDS.length ||
  BRAND_IDS.some((id, index) => moduleIds[index] !== id)) {
  throw new Error('tray-marks-core BRAND_IDS is out of sync with app/ui/brand-marks.js (' +
    BRAND_IDS.length + ' vs ' + moduleIds.length + ')');
}

/** The svg for one brand at one box size, small-size substitute where needed. */
function markSvg(id, px) {
  const compact = COMPACT_IDS.includes(id) && typeof brandMarkCompact === 'function';
  return standaloneSvg(compact ? brandMarkCompact(id, px) : brandMark(id, px), px);
}

/**
 * Rasterise one svg to a square coverage mask.
 *
 * The coverage is gamma-lifted because a 24 px icon only has ~20 px for the
 * mark: thin strokes (Razer's snakes, Nintendo's wordmark) come out of the
 * rasteriser at 30-40% average coverage and would read as dim grey on the dark
 * taskbar. Lift keeps solid areas solid and pulls the antialiased edges up.
 */
async function maskOf(svg, box) {
  const { data, info } = await sharp(Buffer.from(svg), { density: 512 })
    .resize(box, box, { fit: 'contain', background: { r: 0, g: 0, b: 0, alpha: 0 } })
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  if (info.width !== box || info.height !== box) throw new Error(`rendered ${info.width}x${info.height}`);
  const mask = Buffer.alloc(box * box);
  for (let i = 0; i < box * box; i += 1) {
    const alpha = data[i * 4 + 3];
    mask[i] = alpha === 0 ? 0 : Math.round(255 * Math.pow(alpha / 255, 0.45));
  }
  return mask;
}

/** The lightning bolt: reuses the bolt path from the project's own icon set. */
function boltSvg() {
  const source = fs.readFileSync(path.join(root, 'assets', 'icons', 'color-05-bolt.svg'), 'utf8');
  const match = source.match(/<path d="(M110 44[^"]+)"/);
  if (!match) throw new Error('bolt path not found in assets/icons/color-05-bolt.svg');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="60 40 104 128"><path d="${match[1]}" fill="#fff"/></svg>`;
}

const records = [];
for (const id of BRAND_IDS) {
  records.push({
    id,
    maskCharging: await maskOf(markSvg(id, ART_CHARGING), ART_CHARGING),
    mask24: await maskOf(markSvg(id, ART_24), ART_24),
    mask28: await maskOf(markSvg(id, ART_32), ART_32),
  });
}
const bolt = boltSvg();
const bolt24 = await maskOf(bolt, BOLT_24);
const bolt28 = await maskOf(bolt, BOLT_32);

const bin = pack({ records, bolt24, bolt28 });
const expected = expectedLength(records.length);
if (bin.length !== expected) throw new Error(`packed ${bin.length} bytes, expected ${expected}`);
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'brand-marks.bin'), bin);

/** Contact sheet: every mark at the mask size it is drawn at, white on dark. */
const zoom = 5;
const cell = 44;
const cols = 5;
const rows = Math.ceil(records.length / cols);
const width = cols * cell;
const height = rows * cell;
const sheet = Buffer.alloc(width * height * 3);
for (let i = 0; i < width * height; i += 1) {
  sheet[i * 3] = 0x1f; sheet[i * 3 + 1] = 0x23; sheet[i * 3 + 2] = 0x30;
}
for (let n = 0; n < records.length; n += 1) {
  const ox = (n % cols) * cell + 4;
  const oy = Math.floor(n / cols) * cell + 4;
  for (let y = 0; y < ART_24; y += 1) {
    for (let x = 0; x < ART_24; x += 1) {
      const a = records[n].mask24[y * ART_24 + x] / 255;
      if (a === 0) continue;
      for (let zy = 0; zy < zoom; zy += 1) {
        for (let zx = 0; zx < zoom; zx += 1) {
          const px = ox + x * zoom + zx;
          const py = oy + y * zoom + zy;
          if (px >= width || py >= height) continue;
          const idx = (py * width + px) * 3;
          sheet[idx] = Math.round(sheet[idx] * (1 - a) + 0xf2 * a);
          sheet[idx + 1] = Math.round(sheet[idx + 1] * (1 - a) + 0xf4 * a);
          sheet[idx + 2] = Math.round(sheet[idx + 2] * (1 - a) + 0xf7 * a);
        }
      }
    }
  }
}
await sharp(sheet, { raw: { width, height, channels: 3 } })
  .png()
  .toFile(path.join(outDir, 'brand-marks-preview.png'));

console.log(`wrote ${bin.length} bytes for ${records.length} marks -> assets/tray/brand-marks.bin`);
