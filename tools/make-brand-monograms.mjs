// Generates VOV's own geometric monogram marks for brands that have no public
// vector logo. One stroke font, so every substitute mark has the same weight,
// cap height and rhythm as the official simplified marks next to it.
//
//   node tools/make-brand-monograms.mjs            # print the JS table
//   node tools/make-brand-monograms.mjs --sheet    # write a review sheet
//
// The output is pasted into app/ui/brand-marks.js under the MONO table; keep
// that file and this tool in sync by regenerating instead of hand editing.

import { pathToFileURL } from 'node:url';

const CAP_H = 12;
const ADV_W = 6.8;
const GAP = 2.2;
const STROKE = 2.0;

const DEG = Math.PI / 180;

/** Points on an ellipse, y down, angles in degrees. */
function arc(cx, cy, rx, ry, a0, a1, steps) {
  const out = [];
  for (let i = 0; i <= steps; i += 1) {
    const t = (a0 + ((a1 - a0) * i) / steps) * DEG;
    out.push([cx + rx * Math.cos(t), cy + ry * Math.sin(t)]);
  }
  return out;
}

const ring = (cx, cy, rx, ry) => arc(cx, cy, rx, ry, 0, -360, 18);

// Letter geometry on a 0..1 wide, 0..1 tall box. Each entry is a list of
// polylines; curves are sampled so the stroke stays smooth at 22 px.
const GLYPHS = {
  A: [[[0, 1], [0.5, 0], [1, 1]], [[0.19, 0.62], [0.81, 0.62]]],
  B: [[[0, 0], [0, 1]], [[0, 0], [0.7, 0], [0.9, 0.14], [0.9, 0.36], [0.7, 0.5], [0, 0.5]],
      [[0.7, 0.5], [0.93, 0.63], [0.93, 0.87], [0.7, 1], [0, 1]]],
  C: [arc(0.58, 0.5, 0.5, 0.5, -42, -318, 12)],
  D: [[[0, 0], [0, 1]], [[0, 0], [0.6, 0], [0.86, 0.13], [0.99, 0.34], [0.99, 0.66], [0.86, 0.87], [0.6, 1], [0, 1]]],
  E: [[[0.03, 0], [0.03, 1]], [[0.03, 0], [0.94, 0]], [[0.03, 0.5], [0.7, 0.5]], [[0.03, 1], [0.94, 1]]],
  F: [[[0.03, 0], [0.03, 1]], [[0.03, 0], [0.94, 0]], [[0.03, 0.5], [0.68, 0.5]]],
  G: [arc(0.58, 0.5, 0.5, 0.5, -42, -320, 12), [[0.99, 0.55], [0.6, 0.55], [0.6, 0.72]]],
  H: [[[0, 0], [0, 1]], [[1, 0], [1, 1]], [[0, 0.5], [1, 0.5]]],
  I: [[[0.5, 0], [0.5, 1]]],
  J: [[[0.92, 0], [0.92, 0.76], [0.8, 0.94], [0.52, 1], [0.22, 0.94], [0.08, 0.76]]],
  K: [[[0.02, 0], [0.02, 1]], [[0.95, 0], [0.05, 0.56]], [[0.33, 0.4], [1, 1]]],
  L: [[[0.04, 0], [0.04, 1]], [[0.04, 1], [0.92, 1]]],
  M: [[[0, 1], [0.06, 0], [0.5, 0.64], [0.94, 0], [1, 1]]],
  N: [[[0, 1], [0, 0], [1, 1], [1, 0]]],
  O: [ring(0.5, 0.5, 0.47, 0.5)],
  P: [[[0.03, 0], [0.03, 1]], [[0.03, 0], [0.7, 0], [0.93, 0.15], [0.93, 0.4], [0.7, 0.55], [0.03, 0.55]]],
  Q: [ring(0.5, 0.5, 0.47, 0.5), [[0.64, 0.64], [1.04, 1.04]]],
  R: [[[0.03, 0], [0.03, 1]], [[0.03, 0], [0.7, 0], [0.93, 0.15], [0.93, 0.4], [0.7, 0.54], [0.03, 0.54]], [[0.55, 0.54], [1.02, 1]]],
  S: [[[0.95, 0.13], [0.72, 0.02], [0.34, 0.03], [0.1, 0.2], [0.1, 0.36], [0.36, 0.48], [0.72, 0.56], [0.92, 0.72], [0.86, 0.9], [0.56, 1], [0.22, 0.97], [0.05, 0.87]]],
  T: [[[0, 0], [1, 0]], [[0.5, 0], [0.5, 1]]],
  U: [[[0, 0], [0, 0.72], [0.13, 0.92], [0.5, 1], [0.87, 0.92], [1, 0.72], [1, 0]]],
  V: [[[0, 0], [0.5, 1], [1, 0]]],
  W: [[[0, 0], [0.2, 1], [0.5, 0.36], [0.8, 1], [1, 0]]],
  X: [[[0, 0], [1, 1]], [[1, 0], [0, 1]]],
  Y: [[[0, 0], [0.5, 0.52], [1, 0]], [[0.5, 0.52], [0.5, 1]]],
  Z: [[[0, 0], [1, 0], [0, 1], [1, 1]]],
  '4': [[[0.8, 0], [0.04, 0.72], [1, 0.72]], [[0.8, 0], [0.8, 1]]],
  '8': [ring(0.5, 0.27, 0.42, 0.25), ring(0.5, 0.74, 0.46, 0.26)]
};

/** Filled capsule for one line segment: a rectangle plus two round caps. */
function capsule(x1, y1, x2, y2, r) {
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy) || 0.0001;
  const nx = (-dy / len) * r;
  const ny = (dx / len) * r;
  const f = (n) => Math.round(n * 1000) / 1000;
  const parts = [
    'M' + f(x1 + nx) + ' ' + f(y1 + ny),
    'L' + f(x2 + nx) + ' ' + f(y2 + ny),
    'L' + f(x2 - nx) + ' ' + f(y2 - ny),
    'L' + f(x1 - nx) + ' ' + f(y1 - ny) + 'Z'
  ];
  for (const [cx, cy] of [[x1, y1], [x2, y2]]) {
    parts.push('M' + f(cx - r) + ' ' + f(cy) +
      'a' + f(r) + ',' + f(r) + ' 0 1,0 ' + f(r * 2) + ',0' +
      'a' + f(r) + ',' + f(r) + ' 0 1,0 ' + f(-r * 2) + ',0Z');
  }
  return parts.join('');
}

/** All strokes of `letters`, centred in the 24x24 mark box. */
function monogram(letters) {
  const chars = [...letters];
  const total = chars.length * ADV_W + (chars.length - 1) * GAP;
  const x0 = (24 - total) / 2;
  const y0 = (24 - CAP_H) / 2;
  const r = STROKE / 2;
  let d = '';
  chars.forEach((ch, index) => {
    const glyph = GLYPHS[ch];
    if (!glyph) throw new Error('no glyph for ' + ch);
    const ox = x0 + index * (ADV_W + GAP);
    for (const polyline of glyph) {
      const points = polyline.map(([x, y]) => [ox + x * ADV_W, y0 + y * CAP_H]);
      if (points.length === 1) {
        d += capsule(points[0][0], points[0][1], points[0][0] + 0.01, points[0][1], r);
        continue;
      }
      for (let i = 1; i < points.length; i += 1) {
        d += capsule(points[i - 1][0], points[i - 1][1], points[i][0], points[i][1], r);
      }
    }
  });
  return d;
}

// Every substitute mark the product ships. Left side is the brand id used by
// app/ui/brand-marks.js and the tray table; right side is the monogram.
export const MONOGRAMS = {
  hyperx: 'HX', coolermaster: 'CM', cherry: 'CH', zowie: 'ZW', benq: 'BQ', dareu: 'D', rapoo: 'RP', a4tech: 'A4',
  bloody: 'BL', mchose: 'MC', atk: 'AK', langtu: 'LT', qianxingzhe: 'QZ',
  machenike: 'MK', vgn: 'VG', darmoshark: 'DS', wooting: 'WO', finalmouse: 'FM',
  pulsar: 'PU', xtrfy: 'XT', qpad: 'QP', mionix: 'MX', delux: 'DX',
  raijintek: 'RJ', hhkb: 'HK', realforce: 'RF', fl: 'FL', iqunix: 'IQ',
  kzzi: 'KZ', royal: 'RK', hexcore: 'HC', ajazz: 'AJ', niz: 'NZ',
  percent: 'PC', owlab: 'OW', qwertykeys: 'QK', lemokey: 'LK', zirnex: 'ZX',
  keychron: 'KC', matrix: 'MT', jellykey: 'JK', newmen: 'NM', xiberia: 'XI',
  somic: 'SM', edifier: 'ED', ikf: 'IK', beyerdynamic: 'BD', wizzar: 'WZ',
  moondrop: 'MD', roccat: 'RC', turtlebeach: 'TB', epos: 'EP', '8bitdo': '8B',
  betop: 'BT', flydigi: 'FY', gamesir: 'GS', zhidong: 'ZD', gulikit: 'GK',
  scuf: 'SC', nacon: 'NC', powera: 'PA', hori: 'HO', mobapad: 'MP', yihu: 'YH'
};

export function monogramPaths() {
  const out = {};
  for (const [id, letters] of Object.entries(MONOGRAMS)) out[id] = monogram(letters);
  return out;
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  const paths = monogramPaths();
  const lines = Object.entries(paths).map(([id, d]) =>
    '    ' + id + ': ' + JSON.stringify(d) + ',');
  if (process.argv.includes('--sheet')) {
    const tiles = Object.entries(paths).map(([id, d], i) => {
      const col = i % 8;
      const row = Math.floor(i / 8);
      return '<g transform=\"translate(' + (16 + col * 96) + ',' + (16 + row * 96) + ')\">' +
        '<rect width=\"80\" height=\"80\" rx=\"10\" fill=\"#1f2330\"/>' +
        '<path transform=\"translate(0,0) scale(3.33)\" d=\"' + d + '\" fill=\"#f2f4f7\"/>' +
        '<text x=\"40\" y=\"96\" font-family=\"Segoe UI\" font-size=\"10\" fill=\"#8a8f9c\" text-anchor=\"middle\">' + id + '</text></g>';
    });
    const rows = Math.ceil(Object.keys(paths).length / 8);
    const svg = '<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"' + (16 + 8 * 96) + '\" height=\"' + (16 + rows * 96) + '\" viewBox=\"0 0 ' + (16 + 8 * 96) + ' ' + (16 + rows * 96) + '\"><rect width=\"100%\" height=\"100%\" fill=\"#14161d\"/>' + tiles.join('') + '</svg>';
    console.log(svg);
  } else {
    console.log(lines.join('\n'));
  }
}