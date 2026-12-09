import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, '..');
const CORE = path.join(ROOT, 'design', 'prototypes', 'core.js');
const OUT = path.join(ROOT, 'app', 'data');
const src = fs.readFileSync(CORE, 'utf8');
fs.mkdirSync(OUT, { recursive: true });

function literalAfter(text, marker, open = '{', close = '}') {
  const i = text.indexOf(marker);
  if (i < 0) throw new Error('marker not found: ' + marker);
  const start = text.indexOf(open, i);
  let depth = 0, quote = null;
  for (let j = start; j < text.length; j++) {
    const c = text[j];
    if (quote) {
      if (c === '\\') { j++; continue; }
      if (c === quote) quote = null;
      continue;
    }
    if (c === '/' && text[j + 1] === '/') { while (j < text.length && text[j] !== '\n') j++; continue; }
    if (c === '/' && text[j + 1] === '*') { const end = text.indexOf('*/', j + 2); j = end < 0 ? text.length : end + 1; continue; }
    if (c === '"' || c === "'" || c === '`') { quote = c; continue; }
    if (c === open) depth++;
    else if (c === close) { depth--; if (depth === 0) return text.slice(start, j + 1); }
  }
  throw new Error('unbalanced literal: ' + marker);
}
const parse = (marker) => new Function('return (' + literalAfter(src, marker) + ')')();
const write = (name, data) => {
  fs.writeFileSync(path.join(OUT, name), JSON.stringify(data, null, 2) + '\n', 'utf8');
  const n = Array.isArray(data) ? data.length : Object.keys(data).length;
  console.log('wrote', name, '(' + n + ' entries)');
};

/* ---------- brand ---------- */
const brands = parse('var BRANDS =');
write('brands.json', brands);

/* ---------- devices ---------- */
const devices = new Function('return (' + literalAfter(src, 'var DEFAULT_DEVICES =', '[', ']') + ')')();
const hosts = parse('var HOSTS =');
const DEVICE_SCHEMA = {
  $comment: '设备对象合同。battery 为 null 表示未知（UI 必须显示 —，不得显示 0%）。',
  fields: {
    id: 'string，稳定主键，不要用名称当主键',
    name: '{ zh, en } 本地化名称，用户可改（≤32 字）',
    brand: 'brands.json 的 key',
    type: 'mouse | keyboard | headset | gamepad | receiver',
    conn: 'rf | bt | usb | multi',
    bt: '连接方式展示文案，例如 2.4G / Bluetooth / Lightspeed',
    battery: '0-100 整数，或 null = 读不到',
    charging: 'boolean，是否正在充电',
    asleep: 'boolean，休眠（保留旧读数并置灰、标注时间）',
    pinned: 'boolean，是否固定到任务栏',
    trust: 'verified | documented | estimated | unknown，读数可信度来源',
    drain: 'number，每小时耗电百分比估计，用于剩余时间与曲线',
    provider: '读取实现说明：协议 + 命令，例如 HID++ 2.0 · 0x1001',
    vidpid: 'USB VID:PID，大写十六进制',
    seen: '分钟数，上次成功读到的相对时间',
    hidden: 'boolean 可选，用户隐藏的设备',
    host: 'string 可选，已配对主机名'
  }
};
write('devices.seed.json', { hosts, schema: DEVICE_SCHEMA, devices });

/* ---------- prefs ---------- */
const prefs = parse('var DEFAULT_PREFS =');
const PREF_OPTIONS = {
  lang: ['zh', 'en'],
  trayForm: ['chip', 'capsule', 'ring', 'dial'],
  panelAccent: [0, 1, 2],
  widgetForm: ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'],
  widgetSize: ['s', 'm', 'l'],
  widgetFilter: ['all', 'featured'],
  ringStyle: ['continuous', 'segmented'],
  displayMode: ['card', 'taskbar', 'right', 'icon'],
  surfaces: ['both', 'taskbar', 'tray'],
  pet: ['none', 'slime', 'ghost', 'cat', 'robot'],
  density: ['normal', 'dense'],
  refreshMin: [1, 5, 15, 30],
  threshold: [15, 20, 30],
  panelOpacity: 'number 60-100',
  dndFrom: 'HH:MM', dndTo: 'HH:MM'
};
write('prefs.default.json', { defaults: prefs, options: PREF_OPTIONS });

/* ---------- i18n ---------- */
const i18n = parse('var I18N =');
const zh = {}, en = {}, keys = {};
for (const [k, v] of Object.entries(i18n)) { zh[k] = v.zh; en[k] = v.en; keys[k] = v; }
write('i18n.json', { source: 'design/prototypes/core.js · var I18N', keyCount: Object.keys(zh).length, zh, en, full: keys });

/* ---------- pets / skins / types ---------- */
write('pets.json', new Function('return (' + literalAfter(src, 'var PETS =', '[', ']') + ')')());
write('skins.json', new Function('return (' + literalAfter(src, 'SKINS:', '[', ']') + ')')());
write('device-types.json', parse('var TYPE_LABEL ='));

/* ---------- storage + meta ---------- */
const K = parse('var K =');
const hash = crypto.createHash('sha256').update(src).digest('hex');
write('meta.json', {
  product: { name: 'Void Of Voltage', short: 'VOV', legacyNames: ['ROG POWER', '外设电量', 'Peripheral Power'] },
  generatedBy: 'tools/extract-data.mjs',
  generatedAt: new Date().toISOString(),
  engine: { file: 'design/prototypes/core.js', bytes: src.length, sha256: hash, skins: ['void', 'aurora', 'porcelain'] },
  storageKeys: K,
  constraints: {
    readOnly: prefs.readOnly === true,
    telemetry: prefs.telemetry === false,
    maxTaskbarSlots: 6,
    unknownBatteryIsNullNotZero: true,
    states: ['ok', 'low', 'charging', 'full', 'asleep', 'unknown'],
    skinCount: 3,
    settingsPages: 8,
    wizardSteps: 3
  }
});
console.log('core.js sha256:', hash);
console.log('i18n keys:', Object.keys(zh).length);
