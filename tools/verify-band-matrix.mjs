#!/usr/bin/env node
/* VOV · taskbar band geometry matrix
 *
 * Starts the app once per skin x form x align, reads the band's own evidence
 * lines (band.log: place: + hits:), and checks the box contract in
 * docs/taskbar-band-contract.md. No screenshot is involved: the window rect and
 * the hit rectangles are the renderer's real output.
 *
 *   node tools/verify-band-matrix.mjs [--quick] [--exe <path>]
 *
 * Exit 0 = every combination holds. The original skin / side / align are put
 * back before the script returns.
 */
import { execFileSync, execSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const arg = (name, fallback) => {
  const i = args.indexOf('--' + name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const QUICK = args.includes('--quick');
const EXE = path.resolve(ROOT, arg('exe', 'app/src-tauri/target/debug/vov.exe'));
const WAIT = Number(arg('wait', QUICK ? '4200' : '4700'));
const LOCAL = process.env.LOCALAPPDATA || path.join(os.homedir(), 'AppData', 'Local');
const APPDATA = process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming');
const LOG = path.join(LOCAL, 'VOV', 'band.log');
const STATE = path.join(APPDATA, 'VOV', 'state.json');
const ALIGN_FILE = path.join(LOCAL, 'VOV', 'taskbar-align.txt');
const SIDE_FILE = path.join(LOCAL, 'VOV', 'taskbar-side.txt');
const SKINS = ['void', 'aurora', 'porcelain'];
const FORMS = ['chip', 'capsule', 'ring', 'dial'];
const ALIGNS = ['left', 'center', 'right'];
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const read = (file, fallback = '') => { try { return fs.readFileSync(file, 'utf8'); } catch { return fallback; } };
const stop = () => { try { execSync('Stop-Process -Name vov -Force -ErrorAction SilentlyContinue', { stdio: 'ignore', shell: 'powershell.exe' }); } catch {} };
const logSize = () => { try { return fs.statSync(LOG).size; } catch { return 0; } };
const originalSkin = (() => { try { return JSON.parse(read(STATE, '{}')).prefs.skin || 'void'; } catch { return 'void'; } })();
const originalAlign = read(ALIGN_FILE, 'left').trim() || 'left';
const originalSide = read(SIDE_FILE, 'left').trim() || 'left';

function parseTail(from) {
  let text = '';
  try {
    const fd = fs.openSync(LOG, 'r');
    const size = fs.fstatSync(fd).size;
    const start = Math.min(from, size);
    const buffer = Buffer.alloc(size - start);
    fs.readSync(fd, buffer, 0, buffer.length, start);
    fs.closeSync(fd);
    text = buffer.toString('utf8');
  } catch {}
  const lines = text.split(/\r?\n/);
  const place = [...lines].reverse().find((line) => line.includes('\tplace: '));
  const hits = [...lines].reverse().find((line) => line.includes('\thits: '));
  return { place, hits };
}

function number(pattern, text) {
  const m = text && text.match(pattern);
  return m ? Number(m[1]) : NaN;
}

function verify(row) {
  const { place, hits, skin, form, align } = row;
  const errors = [];
  if (!place) return ['no place: line in band.log (band did not attach)'];
  if (!hits) return ['no hits: line in band.log (nothing rendered)'];
  const regionLeft = number(/region=(-?\d+)\.\.(-?\d+)/, place);
  const regionRight = number(/region=-?\d+\.\.(-?\d+)/, place);
  const appsRight = number(/apps_right=(-?\d+)/, place);
  const trayLeft = number(/tray_left=(-?\d+)/, place);
  const taskbarTop = number(/taskbar_top=(-?\d+)/, place);
  const taskbarH = number(/taskbar_h=(\d+)/, place);
  const wx = number(/\((-?\d+),(-?\d+)\)/, place);
  const wy = number(/\(-?\d+,(-?\d+)\)/, place);
  const ww = number(/\) (\d+)x(\d+) /, place);
  const wh = number(/\) \d+x(\d+) /, place);
  const dipW = number(/dip=([0-9.]+)x/, place);
  const dipH = number(/dip=[0-9.]+x([0-9.]+)/, place);
  const scale = ww / dipW;
  const inset = Math.round(8 * scale);
  if (Math.abs(ww - (regionRight - regionLeft)) > 1) errors.push(`width ${ww} != region ${regionRight - regionLeft}`);
  if (regionRight !== trayLeft - inset) errors.push(`region right ${regionRight} != tray ${trayLeft} - ${inset}`);
  if (regionLeft !== appsRight + inset) errors.push(`region left ${regionLeft} != apps ${appsRight} + ${inset}`);
  if (Math.abs(wy - (taskbarTop + inset)) > 1) errors.push(`y ${wy} != taskbar top ${taskbarTop} + ${inset} (not vertically centred)`);
  if (Math.abs(wh - Math.round(32 * scale)) > 1) errors.push(`height ${wh} != 32 DIP`);
  if (Math.abs(taskbarH - Math.round(48 * scale)) > 1) errors.push(`taskbar ${taskbarH} != 48 DIP`);
  if (Math.abs(dipH - 32) > 0.2) errors.push(`box height ${dipH} DIP != 32`);
  if (wx < 0) errors.push(`window x ${wx} < 0`);
  const body = hits.split('box=')[1] || '';
  const boxW = number(/^([0-9.]+)x/, body);
  const boxH = number(/^[0-9.]+x([0-9.]+)/, body);
  const items = [...body.matchAll(/=\(([0-9.]+),(-?[0-9.]+),([0-9.]+),([0-9.]+)\)/g)]
    .map((m) => ({ x: Number(m[1]), y: Number(m[2]), w: Number(m[3]), h: Number(m[4]) }));
  if (!items.length) errors.push('hits line has no items: ' + JSON.stringify(hits));
  if (items.length && Math.abs(boxW - dipW) > 1) errors.push(`hits box ${boxW} != place box ${dipW}`);
  for (const item of items) {
    if (item.x < 6 - 0.6) errors.push(`item x ${item.x} < 6`);
    if (item.x + item.w > boxW - 6 + 0.6) errors.push(`item right ${item.x + item.w} > ${boxW - 6}`);
    if (item.y < -0.1) errors.push(`item y ${item.y} < 0`);
    if (item.y + item.h > boxH + 0.6) errors.push(`item y+h ${item.y + item.h} > ${boxH}`);
    if (Math.abs(item.y + item.h / 2 - boxH / 2) > 0.6) errors.push(`item centre ${item.y + item.h / 2} != ${boxH / 2}`);
  }
  if (items.length) {
    const first = Math.min(...items.map((i) => i.x));
    const last = Math.max(...items.map((i) => i.x + i.w));
    if (align === 'left' && Math.abs(first - 6) > 0.6) errors.push(`left align first x ${first} != 6`);
    if (align === 'right' && Math.abs(last - (boxW - 6)) > 0.6) errors.push(`right align last ${last} != ${boxW - 6}`);
    if (align === 'center' && Math.abs((first + last) / 2 - boxW / 2) > 0.6) errors.push(`centre align row ${(first + last) / 2} != ${boxW / 2}`);
  }
  return errors;
}

async function run(skin, form, align) {
  stop();
  await sleep(500);
  const from = logSize();
  const child = spawn(EXE, ['--band-debug', '--boot-trace', `--band-skin=${skin}`, `--band-form=${form}`, `--band-align=${align}`], { cwd: path.dirname(EXE), stdio: 'ignore' });
  child.on('error', () => {});
  await sleep(WAIT);
  const tail = parseTail(from);
  stop();
  return { skin, form, align, ...tail };
}

const rows = [];
const failures = [];
const combos = [];
for (const skin of SKINS) for (const form of FORMS) for (const align of ALIGNS) combos.push({ skin, form, align });
const ONLY = arg('only', '');
let selected = QUICK ? combos.filter((c, i) => i % 4 === 0) : combos;
if (ONLY) selected = combos.filter((c) => (c.skin + '/' + c.form + '/' + c.align).startsWith(ONLY));
for (const combo of selected) {
  const row = await run(combo.skin, combo.form, combo.align);
  const errors = verify(row);
  rows.push({ ...row, errors });
  const mark = errors.length ? 'FAIL' : 'PASS';
  const place = (row.place || '').split('\t')[1] || '';
  console.log(`${mark} ${combo.skin}/${combo.form}/${combo.align}  ${place}`);
  for (const error of errors) console.log('      ' + error);
  if (errors.length) failures.push(combo);
}

/* Put the owner's skin, side and align back. --band-skin writes the preference;
   side and align are files, but running the same commands is the honest path. */
stop();
await sleep(400);
spawn(EXE, [`--band-skin=${originalSkin}`, `--band-side=${originalSide}`, `--band-align=${originalAlign}`, '--boot-trace'], { cwd: path.dirname(EXE), stdio: 'ignore', detached: true }).unref();
await sleep(3200);
stop();

console.log('');
console.log(`${rows.length} combinations, ${rows.length - failures.length} passed, ${failures.length} failed`);
if (failures.length) { console.log('failed: ' + failures.map((f) => `${f.skin}/${f.form}/${f.align}`).join(', ')); process.exit(1); }
