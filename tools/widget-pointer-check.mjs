#!/usr/bin/env node
/* VOV · widget pointer contract check
 *
 * Loads the shipped app/ui/widget-common.js in a minimal DOM shim and drives the
 * real bind() handler with press/move/release sequences. A click (inside the 4 px
 * slop) must open the panel; a drag must move the widget and must never open the
 * panel on release, even when the pointer ends where it started.
 *
 * Run: node tools/widget-pointer-check.mjs   (exit 0 = every gesture holds)
 */
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const SOURCE = fs.readFileSync(path.join(ROOT, 'app', 'ui', 'widget-common.js'), 'utf8');

function harness(prefs) {
  const calls = [];
  const docListeners = new Map();
  const winListeners = new Map();
  const add = (map) => (type, fn) => { if (!map.has(type)) map.set(type, []); map.get(type).push(fn); };
  const remove = (map) => (type, fn) => {
    const list = map.get(type);
    if (!list) return;
    const index = list.indexOf(fn);
    if (index !== -1) list.splice(index, 1);
  };
  const doc = {
    addEventListener: add(docListeners),
    removeEventListener: remove(docListeners),
    body: { classList: { add() {} } },
  };
  const win = {
    addEventListener: add(winListeners),
    removeEventListener: remove(winListeners),
    RP: {
      prefs: Object.assign({ widgetLocked: false }, prefs || {}),
      subscribe() {},
    },
    __TAURI__: { core: { invoke(command) { calls.push(command); return Promise.resolve(); } } },
  };
  const sandbox = { window: win, document: doc, location: { search: '' }, console, Promise };
  vm.createContext(sandbox);
  vm.runInContext(SOURCE, sandbox, { filename: 'widget-common.js' });
  win.W.bind(function () {});
  const fire = (type, event) => {
    const list = (docListeners.get(type) || []).slice();
    for (const fn of list) fn(Object.assign({ button: 0, target: { closest: () => null } }, event));
    const winList = (winListeners.get(type) || []).slice();
    for (const fn of winList) fn(event);
  };
  return { calls, fire, win };
}

let failed = 0;
function scenario(name, prefs, steps, expect) {
  const h = harness(prefs);
  for (const [type, x, y, extra] of steps) h.fire(type, Object.assign({ clientX: x, clientY: y }, extra || {}));
  const got = h.calls.slice();
  const ok = got.length === expect.length && got.every((cmd, i) => cmd === expect[i]);
  console.log((ok ? 'PASS ' : 'FAIL ') + name + '  calls=' + JSON.stringify(got));
  if (!ok) failed += 1;
}

scenario('click opens the panel', {}, [
  ['pointerdown', 100, 100], ['pointerup', 102, 101],
], ['vov_widget_open_panel']);
scenario('tiny jitter inside the slop is still a click', {}, [
  ['pointerdown', 100, 100], ['pointermove', 102, 101], ['pointerup', 103, 103],
], ['vov_widget_open_panel']);
scenario('drag past the slop moves the widget and never opens the panel', {}, [
  ['pointerdown', 100, 100], ['pointermove', 140, 120], ['pointermove', 240, 180], ['pointerup', 240, 180],
], ['vov_widget_drag']);
scenario('drag that ends where it began still never opens the panel', {}, [
  ['pointerdown', 100, 100], ['pointermove', 150, 100], ['pointermove', 100, 100], ['pointerup', 100, 100],
], ['vov_widget_drag']);
scenario('exactly 4 px is a drag, not a click', {}, [
  ['pointerdown', 100, 100], ['pointermove', 104, 100], ['pointerup', 104, 100],
], ['vov_widget_drag']);
scenario('locked click still opens the panel', { widgetLocked: true }, [
  ['pointerdown', 100, 100], ['pointerup', 101, 100],
], ['vov_widget_open_panel']);
scenario('locked press with movement does nothing', { widgetLocked: true }, [
  ['pointerdown', 100, 100], ['pointermove', 160, 160], ['pointerup', 160, 160],
], []);
scenario('right button is ignored', {}, [
  ['pointerdown', 100, 100, { button: 2 }], ['pointerup', 100, 100, { button: 2 }],
], []);
scenario('press on a control is ignored', {}, [
  ['pointerdown', 100, 100, { target: { closest: () => ({}) } }], ['pointerup', 100, 100],
], []);
scenario('no panel after pointercancel', {}, [
  ['pointerdown', 100, 100], ['pointercancel', 100, 100], ['pointerup', 100, 100],
], []);
console.log('\n' + (failed ? failed + ' failed' : 'all widget pointer gestures passed'));
process.exit(failed ? 1 : 0);
