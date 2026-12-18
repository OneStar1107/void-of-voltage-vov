// Shared, dependency-free part of the tray mark pipeline.
//
// `tools/build-tray-marks.mjs` supplies the rasteriser (sharp) and calls these
// helpers, so the geometry, the key list and the binary layout live in exactly
// one place. The Rust side (app/src-tauri/src/brand_marks.rs) mirrors the
// constants below; the total length is asserted at compile time, so a mismatch
// fails the build instead of drawing garbage.

/** Mark box while charging on the 24 px canvas: smaller, so the bolt has room. */
export const ART_CHARGING = 18;
/** Mark box on the 24 px tray canvas (idle). */
export const ART_24 = 22;
/** Mark box on the 32 px tray canvas. */
export const ART_32 = 28;
/** Charging bolt box on the 24 px canvas. */
export const BOLT_24 = 11;
/** Charging bolt box on the 32 px canvas. */
export const BOLT_32 = 14;
/** Bytes per key in the record table. */
export const KEY_LEN = 12;
/** One record: key + 18x18 + 22x22 + 28x28 masks. */
export const RECORD_LEN =
  KEY_LEN + ART_CHARGING * ART_CHARGING + ART_24 * ART_24 + ART_32 * ART_32;
/** Header: magic + version + count + bolt sizes. */
export const HEADER_LEN = 8;

/**
 * Brands whose mark is a wordmark: at tray size the letters collapse into a
 * smudge, so the tray asks the UI module for the compact substitute.
 */
export const COMPACT_IDS = [];

/** Brand ids in the order they are stored. `app/ui/brand-marks.js` is the source;
 *  `build-tray-marks.mjs` asserts this list matches the module at build time. */
export const BRAND_IDS = [
  'rog', 'logitech', 'razer', 'steelseries', 'nintendo', 'xbox',
  'sony', 'kingston', 'hyperx', 'corsair', 'coolermaster', 'microsoft',
  'sennheiser', 'poly', 'cherry', 'zowie', 'dareu', 'rapoo',
  'a4tech', 'bloody', 'mchose', 'atk', 'langtu', 'qianxingzhe',
  'machenike', 'vgn', 'darmoshark', 'wooting', 'finalmouse', 'pulsar',
  'xtrfy', 'qpad', 'mionix', 'delux', 'raijintek', 'hhkb',
  'realforce', 'fl', 'iqunix', 'kzzi', 'royal', 'hexcore',
  'ajazz', 'niz', 'percent', 'owlab', 'qwertykeys', 'lemokey',
  'zirnex', 'keychron', 'matrix', 'jellykey', 'newmen', 'siberia',
  'somic', 'edifier', 'ikf', 'beyerdynamic', 'wizzar', 'moondrop',
  'roccat', 'turtlebeach', 'epos', '8bitdo', 'betop', 'flydigi',
  'gamesir', 'zhidong', 'gulikit', 'scuf', 'nacon', 'powera',
  'hori', 'mobapad', 'yihu', 'alienware', 'aigo', 'any',
];

/** A record's key: the brand id, upper-cased and space padded. */
export function keyOf(id) {
  return id.toUpperCase().padEnd(KEY_LEN, ' ').slice(0, KEY_LEN);
}

/**
 * Turn the markup `brandMark()` returns into a standalone svg that paints a
 * single colour, so only the coverage matters.
 */
export function standaloneSvg(markup, px) {
  return markup
    .replace(/currentColor/g, '#fff')
    .replace(/width="[^"]*"/, `width="${px}"`)
    .replace(/height="[^"]*"/, `height="${px}"`)
    .replace('<svg ', '<svg xmlns="http://www.w3.org/2000/svg" ');
}

/** Pack the whole table: header, bolt masks, then one record per brand. */
export function pack({ records, bolt24, bolt28 }) {
  const header = Buffer.alloc(HEADER_LEN);
  header.write('VOVM', 0, 'ascii');
  header.writeUInt8(3, 4);
  header.writeUInt8(records.length, 5);
  header.writeUInt8(BOLT_24, 6);
  header.writeUInt8(BOLT_32, 7);
  const parts = [header, bolt24, bolt28];
  for (const record of records) {
    const key = Buffer.alloc(KEY_LEN, 0x20);
    key.write(keyOf(record.id), 0, 'ascii');
    parts.push(key, record.maskCharging, record.mask24, record.mask28);
  }
  return Buffer.concat(parts);
}

/** Total file size the Rust side asserts against. */
export function expectedLength(count) {
  return HEADER_LEN + BOLT_24 * BOLT_24 + BOLT_32 * BOLT_32 + count * RECORD_LEN;
}