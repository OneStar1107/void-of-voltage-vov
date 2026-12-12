#!/usr/bin/env node
/* Capture the taskbar strip for every skin x form, from the real exe.
 * The band is a top-level overlay now, so the crop is the taskbar itself:
 * app buttons + band + notification area, which is exactly the evidence the
 * box contract needs. Run it once dark and once light.
 *
 *   node tools/shoot-band-matrix.mjs --exe <vov.exe> --out .dsh-meow/band-matrix/dark
 */
import { execFileSync, execSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const arg = (name, fallback) => { const i = args.indexOf('--' + name); return i >= 0 && args[i + 1] ? args[i + 1] : fallback; };
const EXE = path.resolve(arg('exe', 'app/src-tauri/target/debug/vov.exe'));
const OUT = path.resolve(ROOT, arg('out', '.dsh-meow/band-matrix/dark'));
const SKINS = ['void', 'aurora', 'porcelain'];
const FORMS = ['chip', 'capsule', 'ring', 'dial'];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const stop = () => { try { execSync('Stop-Process -Name vov -Force -ErrorAction SilentlyContinue', { shell: 'powershell.exe', stdio: 'ignore' }); } catch {} };
const read = (f, d = '') => { try { return fs.readFileSync(f, 'utf8'); } catch { return d; } };
const LOCAL = process.env.LOCALAPPDATA || path.join(process.env.USERPROFILE || '', 'AppData', 'Local');
const APPDATA = process.env.APPDATA || path.join(process.env.USERPROFILE || '', 'AppData', 'Roaming');
const originalSkin = (() => { try { return JSON.parse(read(path.join(APPDATA, 'VOV', 'state.json'), '{}')).prefs.skin || 'void'; } catch { return 'void'; } })();
const originalAlign = read(path.join(LOCAL, 'VOV', 'taskbar-align.txt'), 'left').trim() || 'left';
const originalSide = read(path.join(LOCAL, 'VOV', 'taskbar-side.txt'), 'left').trim() || 'left';
fs.mkdirSync(OUT, { recursive: true });
stop();
for (const skin of SKINS) {
  for (const form of FORMS) {
    stop();
    await sleep(450);
    const child = spawn(EXE, ['--band-skin=' + skin, '--band-form=' + form, '--band-align=right', '--boot-trace'], { cwd: path.dirname(EXE), stdio: 'ignore' });
    child.on('error', () => {});
    await sleep(4800);
    const out = path.join(OUT, skin + '-' + form + '.png');
    try {
      execFileSync('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(ROOT, 'tools', 'shoot-strip.ps1'), '-X', '1240', '-Y', '1528', '-W', '1320', '-H', '72', '-Out', out], { stdio: 'pipe' });
      console.log('OK ' + path.relative(ROOT, out));
    } catch (error) { console.log('FAIL ' + skin + '/' + form + ': ' + error.message); }
  }
}
stop();
await sleep(400);
spawn(EXE, ['--band-skin=' + originalSkin, '--band-side=' + originalSide, '--band-align=' + originalAlign, '--boot-trace'], { cwd: path.dirname(EXE), stdio: 'ignore', detached: true }).unref();
await sleep(3000);
stop();
console.log('done ' + path.relative(ROOT, OUT));