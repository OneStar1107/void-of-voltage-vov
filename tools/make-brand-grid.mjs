#!/usr/bin/env node
// Brand-mark sheets for the README.
//
//   node tools/make-brand-grid.mjs      (needs sharp: npm install --no-save sharp)
//
// Both images come from files the product already ships, so a sheet can never
// show a mark the tray would not draw:
//
//   assets/readme/brand-marks.png        every brand x four ink states x dark/light,
//                                        blitted from the 22 px tray masks.
//   assets/readme/brand-marks-list.png   the same set at 96 px with names, drawn from
//                                        the path data in app/ui/brand-marks.js.
//
// The grid keeps the real canvas: a 24 px cell, the mark in its 22 px box, then a
// 2x nearest upscale so the pixels stay the pixels. Only the labels are vector.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import {
  BRAND_IDS, expectedLength, KEY_LEN, HEADER_LEN, BOLT_24, BOLT_32, RECORD_LEN,
  ART_CHARGING, ART_24,
} from './tray-marks-core.mjs';

const require = createRequire(import.meta.url);
const sharp = require('sharp');

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const bin = fs.readFileSync(path.join(root, 'assets', 'tray', 'brand-marks.bin'));
if (bin.length !== expectedLength(bin[5])) throw new Error('brand-marks.bin is stale');
const count = bin[5];
const brands = JSON.parse(fs.readFileSync(path.join(root, 'app', 'data', 'brands.json'), 'utf8'));
const RECORD0 = HEADER_LEN + BOLT_24 * BOLT_24 + BOLT_32 * BOLT_32;

const keyAt = (index) =>
  bin.toString('ascii', RECORD0 + index * RECORD_LEN, RECORD0 + index * RECORD_LEN + KEY_LEN).trimEnd().toLowerCase();
const maskAt = (index) => {
  const start = RECORD0 + index * RECORD_LEN + KEY_LEN + ART_CHARGING * ART_CHARGING;
  return bin.subarray(start, start + ART_24 * ART_24);
};

// Only real brands: the round tile with a dash is the 'no brand' fallback and
// listing it as a brand would be a lie.
const ids = [];
for (let i = 0; i < count; i += 1) if (keyAt(i) !== 'any') ids.push(i);

function blank(width, height, hex) {
  const buffer = Buffer.alloc(width * height * 3);
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  for (let i = 0; i < width * height; i += 1) {
    buffer[i * 3] = r; buffer[i * 3 + 1] = g; buffer[i * 3 + 2] = b;
  }
  return buffer;
}

function blit(buffer, width, height, mask, ox, oy, hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  for (let y = 0; y < ART_24; y += 1) {
    for (let x = 0; x < ART_24; x += 1) {
      const a = mask[y * ART_24 + x] / 255;
      if (a === 0) continue;
      const px = ox + x;
      const py = oy + y;
      if (px < 0 || py < 0 || px >= width || py >= height) continue;
      const at = (py * width + px) * 3;
      buffer[at] = Math.round(buffer[at] * (1 - a) + r * a);
      buffer[at + 1] = Math.round(buffer[at + 1] * (1 - a) + g * a);
      buffer[at + 2] = Math.round(buffer[at + 2] * (1 - a) + b * a);
    }
  }
}

const COLS = 25;
const CELL = 28;
const PAD = 14;
const HEAD = 40;
const GAP = 14;
const LEVELS = 4;
const blocks = Math.ceil(ids.length / COLS);
const width = PAD * 2 + COLS * CELL;
const blockH = LEVELS * CELL + 12;
const panelH = HEAD + blocks * blockH + PAD;
const height = panelH * 2 + GAP;
const sheet = blank(width, height, '#0F1117');
const INK = {
  dark: ['#F2F4F7', '#FF5A5F', '#F2C14E', '#4ED37A'],
  light: ['#171A21', '#C2181E', '#8A5A00', '#17663A'],
};
const SWATCH = ['#F2F4F7', '#FF5A5F', '#F2C14E', '#4ED37A'];
const PANEL_BG = { dark: '#0F1117', light: '#F7F8FA' };

for (const [panelIndex, panel] of ['dark', 'light'].entries()) {
  const top = panelIndex * (panelH + GAP);
  const base = blank(width, panelH, PANEL_BG[panel]);
  base.copy(sheet, top * width * 3, 0, base.length);
  ids.forEach((index, slot) => {
    const block = Math.floor(slot / COLS);
    const col = slot % COLS;
    for (let level = 0; level < LEVELS; level += 1) {
      const ox = PAD + col * CELL + Math.floor((CELL - ART_24) / 2);
      const oy = top + HEAD + block * blockH + level * CELL + Math.floor((CELL - ART_24) / 2);
      blit(sheet, width, height, maskAt(index), ox, oy, INK[panel][level]);
    }
  });
}

const SCALE = 2;
const legend = ['无读数', '≤20%', '21–50%', '51–100%'];
const textFor = (panel, y) => {
  const dark = panel === 'dark';
  const color = dark ? '#8A90A0' : '#6B6F7A';
  const title = dark ? '深色任务栏' : '浅色任务栏';
  const swatch = dark ? SWATCH : INK.light;
  const items = legend.map((label, i) => {
    const x = PAD + 6 + i * 132;
    return '<circle cx="' + x + '" cy="' + (y - 4) + '" r="4" fill="' + swatch[i] + '"/>' +
      '<text x="' + (x + 10) + '" y="' + y + '" font-family="Segoe UI" font-size="11" fill="' + color + '">' + label + '</text>';
  }).join('');
  return items + '<text x="' + (width - PAD) + '" y="' + y + '" text-anchor="end" font-family="Segoe UI" font-size="11" fill="' + color + '">' + title + '</text>';
};
const overlay = '<svg xmlns="http://www.w3.org/2000/svg" width="' + width * SCALE + '" height="' + height * SCALE + '">' +
  '<g transform="scale(' + SCALE + ')">' +
  textFor('dark', 24) +
  '<g transform="translate(0,' + (panelH + GAP) + ')">' + textFor('light', 24) + '</g>' +
  '</g></svg>';
const overlayPng = await sharp(Buffer.from(overlay), { density: 72 })
  .resize(width * SCALE, height * SCALE)
  .png()
  .toBuffer();

await sharp(sheet, { raw: { width, height, channels: 3 } })
  .resize(width * SCALE, height * SCALE, { kernel: 'nearest' })
  .composite([{ input: overlayPng, top: 0, left: 0 }])
  .png()
  .toFile(path.join(root, 'assets', 'readme', 'brand-marks.png'));
console.log('brand-marks.png', width * SCALE, 'x', height * SCALE, '(', ids.length, 'brands )');

/* ---------- labelled catalogue, drawn from the path data at 96 px ---------- */
const markSource = fs.readFileSync(path.join(root, 'app', 'ui', 'brand-marks.js'), 'utf8');
const sandbox = {};
new Function('window', markSource)(sandbox);
const idList = BRAND_IDS.filter((id) => id !== 'any');
const nameOf = (id) => (brands[id] && brands[id].en) || id;
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;');
function catalogue(bg, inkColor, label, note) {
  const perRow = 13;
  const cell = 118;
  const rows = Math.ceil(idList.length / perRow);
  const head = 52;
  const w = perRow * cell;
  const h = head + rows * cell + 10;
  const tiles = idList.map((id, i) => {
    const cx = (i % perRow) * cell + cell / 2;
    const top = head + Math.floor(i / perRow) * cell;
    const data = /d="([^"]+)"/.exec(sandbox.brandMark(id, 24))[1];
    return '<path transform="translate(' + (cx - 48) + ',' + top + ') scale(4)" d="' + data + '" fill="' + inkColor + '"/>' +
      '<text x="' + cx + '" y="' + (top + 108) + '" font-family="Segoe UI" font-size="12" fill="' + note + '" text-anchor="middle">' + esc(nameOf(id)) + '</text>';
  }).join('');
  return { w, h, svg: '<g><rect width="' + w + '" height="' + h + '" fill="' + bg + '"/>' +
    '<text x="20" y="32" font-family="Segoe UI" font-size="17" font-weight="600" fill="' + inkColor + '">' + label + '</text>' + tiles + '</g>' };
}
const darkCat = catalogue('#0F1117', '#F2F4F7', 'VOV · 品牌标 · 深色任务栏', '#8A90A0');
const lightCat = catalogue('#F7F8FA', '#171A21', 'VOV · 品牌标 · 浅色任务栏', '#6B6F7A');
const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="' + darkCat.w + '" height="' + (darkCat.h + lightCat.h) + '">' + darkCat.svg +
  '<g transform="translate(0,' + darkCat.h + ')">' + lightCat.svg + '</g></svg>';
await sharp(Buffer.from(svg), { density: 96 })
  .png()
  .toFile(path.join(root, 'assets', 'readme', 'brand-marks-list.png'));
console.log('brand-marks-list.png', idList.length, 'brands');