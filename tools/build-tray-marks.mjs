#!/usr/bin/env node
// Build assets/tray/brand-marks.bin from design/prototypes/logos/*.svg.
//
// The tray icon is 24 px on a 150% taskbar, so every mark is rasterised to the
// two sizes the icon can use and stored as an 8-bit alpha mask: the colour is
// decided at runtime from the device's brand accent, exactly like the chip in
// the panel. PNG/PNG-ish decoding at runtime is not needed, and the binary is
// small enough to embed with include_bytes!.
//
// Requires sharp (generation-time only): npm install --no-save sharp
// Run: node tools/build-tray-marks.mjs

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import sharp from 'sharp';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const logoDir = path.join(root, 'design', 'prototypes', 'logos');
const outDir = path.join(root, 'assets', 'tray');

// File stem -> tray key. Eight bytes, A-Z0-9 only: the key is stored verbatim.
const keys = [
  ['ASUS', 'asus.svg'],
  ['CORSAIR', 'corsair.svg'],
  ['HYPERX', 'hyperx.svg'],
  ['LOGITECH', 'logitech.svg'],
  ['LOGITECG', 'logitechg.svg'],
  ['NINTENDO', 'nintendo.svg'],
  ['PLAYSTAT', 'playstation.svg'],
  ['RAZER', 'razer.svg'],
  ['REPUBLIC', 'republicofgamers.svg'],
  ['SONY', 'sony.svg'],
  ['STEELSER', 'steelseries.svg'],
  ['XBOX', 'xbox.svg'],
];

// Art sizes: 20 px for the 24 px tray canvas, 18 px for the 32 px canvas.
// The tray paints a 24 px icon at 150% scaling, so 20 px is the size that is
// actually used on this machine; 18 px is the room the 32 px canvas leaves once
// the percentage digits sit beside the mark.
const SIZES = [20, 18];

async function maskOf(file, size) {
  const source = fs.readFileSync(path.join(logoDir, file));
  const { data, info } = await sharp(source, { density: 384 })
    .resize(size, size, { fit: 'contain', background: { r: 0, g: 0, b: 0, alpha: 0 } })
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  if (info.width !== size || info.height !== size) throw new Error(`${file}: rendered ${info.width}x${info.height}`);
  const out = Buffer.alloc(size * size);
  for (let i = 0; i < size * size; i += 1) out[i] = data[i * 4 + 3];
  return out;
}

const header = Buffer.alloc(8);
header.write('VOVM', 0, 'ascii');
header.writeUInt8(1, 4);            // format version
header.writeUInt8(keys.length, 5);  // record count
// bytes 6..7 reserved, zero

const masks = [];
for (const [key, file] of keys) {
  if (!fs.existsSync(path.join(logoDir, file))) throw new Error(`missing ${file}`);
  const bySize = {};
  for (const size of SIZES) bySize[size] = await maskOf(file, size);
  masks.push({ key, bySize });
}

const parts = [header];
for (const { key, bySize } of masks) {
  const keyBytes = Buffer.alloc(8, 0x20); // space padded, so the key reads as text
  keyBytes.write(key, 0, 'ascii');
  parts.push(keyBytes);
  for (const size of SIZES) parts.push(bySize[size]);
}

fs.mkdirSync(outDir, { recursive: true });
const bin = Buffer.concat(parts);
fs.writeFileSync(path.join(outDir, 'brand-marks.bin'), bin);

// Human-readable contact sheet, white on the taskbar's own dark tone, with each
// mark at the size the tray actually paints.
const zoom = 6;
const cell = 120;
const cols = 4;
const rows = Math.ceil(masks.length / cols);
const width = cols * cell;
const height = rows * cell;
const sheet = Buffer.alloc(width * height * 3, 0x1f);
for (let i = 0; i < width * height; i += 1) { sheet[i * 3] = 0x1f; sheet[i * 3 + 1] = 0x23; sheet[i * 3 + 2] = 0x30; }
for (let n = 0; n < masks.length; n++) {
  const { bySize } = masks[n];
  const cx = (n % cols) * cell;
  const cy = Math.floor(n / cols) * cell;
  for (const size of SIZES) {
    const src = bySize[size];
    const ox = cx + 8 + (size === 24 ? 0 : 34);
    const oy = cy + 8;
    for (let y = 0; y < size; y += 1) {
      for (let x = 0; x < size; x += 1) {
        const a = src[y * size + x] / 255;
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
}
await sharp(sheet, { raw: { width, height, channels: 3 } })
  .png()
  .toFile(path.join(outDir, 'brand-marks-preview.png'));

console.log(`wrote ${bin.length} bytes for ${masks.length} marks -> assets/tray/brand-marks.bin`);
