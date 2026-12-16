#!/usr/bin/env node
/* VOV · linkage check
 *
 * The three skins are three documents drawing one state. Every regression the
 * owner has reported since 0.9 was a link that only one side knew about: a skin
 * that did not load a shared script, a settings page that counted devices with
 * its own filter, a tooltip state with no colour, a preference nothing reads.
 * This script is the gate for that class of defect: it reads the shipped files
 * and fails when one surface stops agreeing with the others.
 *
 * Run: node tools/linkage-check.mjs        (exit 0 = every link holds)
 *
 * Rules it enforces
 *   1. i18n: zh and en carry the same keys, and every literal key a page asks
 *      for exists (a missing key throws at paint time).
 *   2. Every page that draws device state subscribes to vov://state, directly or
 *      through the shared shell (widget-common's boot).
 *   3. One definition per surface list: only rp.js may decide chipShow /
 *      widgetShow; the pages ask RP.bandScope() / RP.widgetScope(). The panel
 *      keeps listing every device on purpose (it is the ledger and the only
 *      place a device switched off everywhere is still reachable), so it must
 *      not filter either.
 *   4. Skin parity: the three settings documents load the same shared scripts,
 *      the three widget documents load the same shared scripts, the three menus
 *      offer the same actions, the three widgets draw the same forms, and the
 *      three panels answer the same events.
 *   5. Preferences: every key a settings page writes exists in
 *      prefs.default.json, and every key in it is read somewhere. A key with no
 *      reader is a switch that does nothing.
 *   6. The native taskbar band is wired: band_host.rs hosts a GDI+ renderer, the old
 *      page is gone, and every vov://state broadcast is followed by a band refresh.
 *   7. Status colours: every state the shell emits has a rule in tooltip.html.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/* VOV_LINK_ROOT lets the self-test run the same checks against a scratch copy. */
const ROOT = process.env.VOV_LINK_ROOT
  ? path.resolve(process.env.VOV_LINK_ROOT)
  : path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const UI = path.join(ROOT, 'app', 'ui');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const readUI = (name) => fs.readFileSync(path.join(UI, name), 'utf8');
const has = (text, needle) => text.indexOf(needle) !== -1;
/* Comments explain the rule ("only rp.js may test chipShow"); they are not code. */
const code = (text) => text.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:])\/\/[^\n]*/g, '$1');
const uniq = (list) => [...new Set(list)];
const same = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);

const results = [];
function check(id, ok, details) {
  results.push({ id, ok: !!ok, details: details || [] });
}

const prefsDoc = JSON.parse(read('app/data/prefs.default.json'));
const prefKeys = Object.keys(prefsDoc.defaults);
const i18n = JSON.parse(read('app/data/i18n.json'));
const zh = Object.keys(i18n.zh);
const en = Object.keys(i18n.en);

const uiFiles = fs.readdirSync(UI);
/* A missing page would make readUI throw half way through the run; report it as
   the first failing check instead, so the exit code still means "not linked". */
const REQUIRED = [
  'rp.js', 'vov-band.js', 'widget-common.js', 'panel.js', 'aurora.js', 'porcelain.js',
  'settings-void.js', 'settings-aurora.js', 'settings-porcelain.js',
  'widget-void.js', 'widget-aurora.js', 'widget-porcelain.js',
  'panel.html', 'aurora.html', 'porcelain.html', 'tooltip.html',
  'settings-void.html', 'settings-aurora.html', 'settings-porcelain.html',
  'widget-void.html', 'widget-aurora.html', 'widget-porcelain.html',
  'menu-void.html', 'menu-aurora.html', 'menu-porcelain.html'
];
const absent = REQUIRED.filter((name) => !uiFiles.includes(name));
if (absent.length) {
  console.log('FAIL  files-present\n      missing: ' + absent.join(', '));
  process.exit(1);
}
const js = (name) => readUI(name);
const JS = uiFiles.filter((f) => f.endsWith('.js'));
const SETTINGS = ['settings-void.js', 'settings-aurora.js', 'settings-porcelain.js'];
const WIDGETS = ['widget-void.js', 'widget-aurora.js', 'widget-porcelain.js'];
const PANELS = ['panel.js', 'aurora.js', 'porcelain.js'];
const MENUS_HTML = ['menu-void.html', 'menu-aurora.html', 'menu-porcelain.html'];

/* 1. i18n ---------------------------------------------------------------- */
check('i18n-key-parity', same([...zh].sort(), [...en].sort()),
  [ 'zh ' + zh.length + ' / en ' + en.length ]);
const i18nMissing = [];
for (const f of JS) {
  const text = js(f);
  const rx = /\b(?:RP\.t|t|T)\(\s*['"]([A-Za-z][A-Za-z0-9]*)['"]/g;
  let m;
  while ((m = rx.exec(text))) {
    if (!i18n.zh[m[1]] || !i18n.en[m[1]]) i18nMissing.push(f + ':' + m[1]);
  }
}
check('i18n-used-keys-exist', i18nMissing.length === 0, i18nMissing.slice(0, 12));

/* 2. state subscription -------------------------------------------------- */
const subscribed = {
  'panel.js': /RP\.on\(/,
  'aurora.js': /RP\.on\(/,
  'porcelain.js': /RP\.on\(/,
  'settings-void.js': /RP\.(on|subscribe)\(/,
  'settings-aurora.js': /RP\.(on|subscribe)\(/,
  'settings-porcelain.js': /RP\.(on|subscribe)\(/,
  'widget-void.js': /W\.boot\(/,
  'widget-aurora.js': /W\.boot\(/,
  'widget-porcelain.js': /W\.boot\(/
};
const noSub = Object.keys(subscribed).filter((f) => !subscribed[f].test(js(f)));
check('every-surface-hears-state', noSub.length === 0, noSub);

/* 3. one scope definition ------------------------------------------------ */
/* The settings pages own the switches, so they are the one place allowed to read
   the flags; every surface that LISTS devices must ask RP instead. */
const scopeFiles = [...PANELS, 'widget-common.js', 'vov-band.js'];
const scopeLeaks = [];
for (const f of scopeFiles) {
  const text = code(js(f));
  /* A property read is the normal form, so this has to match '.chipShow' too;
     a plain word boundary would miss exactly the hand-rolled filter it hunts. */
  if (/\bchipShow\b/.test(text) || /\bwidgetShow\b/.test(text)) scopeLeaks.push(f);
}
const rpText = js('rp.js');
check('scope-defined-once', scopeLeaks.length === 0 && has(rpText, 'bandScope: function') && has(rpText, 'widgetScope: function'),
  scopeLeaks.length ? scopeLeaks.map((f) => f + ' still tests chipShow/widgetShow') : [ 'rp.js owns both scopes' ]);
/* The panel is the ledger: it must keep the full visible list. */
const panelFilters = PANELS.filter((f) => /RP\.visible\(\)\.filter\([^)]*(chipShow|widgetShow)/.test(js(f)));
check('panel-keeps-the-ledger', panelFilters.length === 0, panelFilters);

/* 4. skin parity --------------------------------------------------------- */
const SHARED_SETTINGS = ['brand-marks.js', 'type-marks.js', 'rp.js', 'audit.js', 'vov-pets.js', 'vov-band.js', 'vov-skin-cards.js'];
const settingsHtml = ['settings-void.html', 'settings-aurora.html', 'settings-porcelain.html'];
const missingSettingsScripts = [];
for (const f of settingsHtml) {
  const text = readUI(f);
  for (const need of SHARED_SETTINGS) if (!text.includes(need)) missingSettingsScripts.push(f + ' missing ' + need);
}
check('settings-load-one-bundle', missingSettingsScripts.length === 0, missingSettingsScripts);

const SHARED_WIDGET = ['rp.js', 'brand-marks.js', 'vov-pets.js', 'widget-common.js'];
const missingWidgetScripts = [];
for (const skin of ['void', 'aurora', 'porcelain']) {
  const text = readUI('widget-' + skin + '.html');
  for (const need of SHARED_WIDGET) if (!text.includes(need)) missingWidgetScripts.push('widget-' + skin + '.html missing ' + need);
  if (!text.includes('widget-' + skin + '.css')) missingWidgetScripts.push('widget-' + skin + '.html wrong stylesheet');
}
check('widgets-load-one-bundle', missingWidgetScripts.length === 0, missingWidgetScripts);

const menuActs = MENUS_HTML.map((f) => uniq([...readUI(f).matchAll(/data-act="([^"]+)"/g)].map((m) => m[1])).sort());
check('menus-offer-the-same-actions', menuActs.every((acts) => same(acts, menuActs[0])),
  menuActs.map((acts, i) => MENUS_HTML[i] + ': ' + acts.join(',')));

const widgetForms = WIDGETS.map((f) => uniq([...js(f).matchAll(/form\s*===\s*'([a-z]+)'/g)].map((m) => m[1])).sort());
check('widgets-draw-the-same-forms', widgetForms.every((forms) => same(forms, widgetForms[0])),
  widgetForms.map((forms, i) => WIDGETS[i] + ': ' + forms.join(',')));

const panelEvents = ['onPanelShown', 'panelFocusTarget', 'onPanelFocus', 'hidePanel', 'showSettings', 'panelOrder', 'RP.pin('];
const panelMissing = [];
for (const f of PANELS) {
  const text = js(f);
  for (const need of panelEvents) if (!text.includes(need)) panelMissing.push(f + ' missing ' + need);
}
check('panels-answer-the-same-events', panelMissing.length === 0, panelMissing);

/* The "全部 / 桌面" filter is gone (0.9.4.0.1.3): the panel is one list, and the
   pin is the panel's "lock on top". A filter creeping back in would split the
   list again, so its vocabulary is banned by name. */
const filterLeaks = [...PANELS, 'panel.html', 'rp.js']
  .filter((f) => /filterPinned|data-filter|onPanelFilter|panelFilter|noPinned/.test(js(f)));
check('panels-have-no-filter', filterLeaks.length === 0, filterLeaks);

/* Each skin names its sections differently (PAGES / inline array / SECTIONS), but
   every one of them keys the nav with the same i18n names: compare those. */
const sectionIds = SETTINGS.map((f) => uniq([...js(f).matchAll(/'(nav(?:Devices|Look|Widget|Alert|Read|General|Stats|About))'/g)]
  .map((m) => m[1])).join(','));
check('settings-have-the-same-sections', sectionIds.every((ids) => ids === sectionIds[0]),
  sectionIds.map((ids, i) => SETTINGS[i] + ': ' + ids));

/* 5. preferences --------------------------------------------------------- */
const writtenKeys = new Set();
for (const f of SETTINGS) {
  const text = js(f);
  const rx = /\b(?:setPref|written)\(\s*'([A-Za-z][A-Za-z0-9]*)'/g;
  let m;
  while ((m = rx.exec(text))) writtenKeys.add(m[1]);
}
const unknownWritten = [...writtenKeys].filter((k) => !prefKeys.includes(k));
check('settings-write-known-prefs', unknownWritten.length === 0, unknownWritten);

/* A key nothing reads is a switch that does nothing. Retired keys are listed
   here with the reason, so a new key cannot join them silently. */
const RETIRED = {
  miniBar: 'retired in 0.1.0: the mini bar is gone, the key stays in the data contract',
  followSystem: 'never built: the taskbar band and the tray always follow the Windows mode'
};
const pythonCore = fs.existsSync(path.join(ROOT, 'app', 'src-tauri', 'crates', 'vov-core', 'src'))
  ? fs.readdirSync(path.join(ROOT, 'app', 'src-tauri', 'crates', 'vov-core', 'src')).filter((f) => f.endsWith('.rs'))
  : [];
const shellRs = fs.readdirSync(path.join(ROOT, 'app', 'src-tauri', 'src')).filter((f) => f.endsWith('.rs'));
/* prefs.rs is the definition, not a reader: a key that only appears there (and
   in the JSON) is a switch nothing acts on. */
const rustSources = [
  ...pythonCore.filter((f) => f !== 'prefs.rs').map((f) => fs.readFileSync(path.join(ROOT, 'app', 'src-tauri', 'crates', 'vov-core', 'src', f), 'utf8')),
  ...shellRs.map((f) => fs.readFileSync(path.join(ROOT, 'app', 'src-tauri', 'src', f), 'utf8'))
];
const rustText = rustSources.join('\n');
const allUiText = JS.map(js).join('\n');
const camel = (snake) => snake.replace(/_([a-z])/g, (_, c) => c.toUpperCase());
const unread = [];
for (const key of prefKeys) {
  if (RETIRED[key]) continue;
  const snake = key.replace(/([A-Z])/g, '_$1').toLowerCase();
  const inUi = allUiText.includes("'" + key + "'") || allUiText.includes('.' + key);
  const inRust = new RegExp('\\b' + snake + '\\b').test(rustText);
  if (!inUi && !inRust) unread.push(key + ' (' + camel(snake) + ')');
}
check('every-pref-is-read', unread.length === 0, unread);

/* The floating-icon display mode was removed. The three settings pages,
   prefs.default.json and the widget runtime must agree on the three live
   placements, and none may keep the retired badge. */
const displayModes = (prefsDoc.options.displayMode || []).join(',');
const modesLeft = [];
for (const f of SETTINGS) {
  const text = js(f);
  const start = text.indexOf("seg('displayMode'");
  if (start === -1) { modesLeft.push(f + ' missing displayMode'); continue; }
  const head = text.slice(start);
  const end = head.indexOf(']]');
  const modes = end === -1 ? [] : uniq([...head.slice(0, end + 2).matchAll(/\['([a-z]+)'\s*,/g)].map((m) => m[1]));
  if (!same(modes, ['card', 'taskbar', 'right'])) modesLeft.push(f + ': ' + modes.join(','));
  if (/dispIcon/.test(text)) modesLeft.push(f + ' still asks for dispIcon');
}
if (displayModes !== 'card,taskbar,right') modesLeft.push('prefs options: ' + displayModes);
if (i18n.zh.dispIcon || i18n.en.dispIcon || (i18n.full && i18n.full.dispIcon)) modesLeft.push('i18n still carries dispIcon');
for (const f of WIDGETS.concat(['widget-common.js'])) {
  if (/\bisIcon\b|\biconBox\b|ICON_BOX|iconMarkup/.test(code(js(f)))) modesLeft.push(f + ' still has the icon runtime');
}
for (const f of ['widget-void.css', 'widget-aurora.css', 'widget-porcelain.css']) {
  if (/mode-icon|iconbadge/.test(readUI(f))) modesLeft.push(f + ' still has icon styles');
}
if (/\bICON_BOX\b|==\s*"icon"/.test(read('app/src-tauri/src/widget.rs'))) modesLeft.push('widget.rs still has icon placement');
check('retired-icon-display-mode-stays-gone', modesLeft.length === 0,
  modesLeft.length ? modesLeft : ['prefs + 3 skins offer card, taskbar, right only']);

/* The widget's outer surface is shadowless: the old blurred shadows were wider
   than the window's 8 px transparent margin, so screenshots showed them cut off
   at the right and bottom edges. Inset highlights are fine. */
function outerShadows(css) {
  const bad = [];
  const rx = /([^{}]+)\{([^{}]*)\}/g;
  let m;
  while ((m = rx.exec(code(css)))) {
    const sel = m[1];
    if (!/(^|[ ,>+~])\.(card|pill|strip)(?![a-zA-Z0-9_-])/.test(sel)) continue;
    for (const hit of m[2].matchAll(/box-shadow\s*:\s*([^;]+)/g)) {
      const value = hit[1].trim();
      if (value === 'none') continue;
      const parts = [];
      let depth = 0, cur = '';
      for (const ch of value) {
        if (ch === '(') depth += 1;
        if (ch === ')') depth -= 1;
        if (ch === ',' && depth === 0) { parts.push(cur); cur = ''; } else cur += ch;
      }
      parts.push(cur);
      for (const part of parts) {
        const p = part.trim();
        if (p && !/^inset\b/.test(p)) bad.push(sel.trim().replace(/\s+/g, ' ') + ' → ' + p.slice(0, 70));
      }
    }
  }
  return bad;
}
const shadowLeft = [];
for (const f of ['widget-void.css', 'widget-aurora.css', 'widget-porcelain.css']) {
  for (const hit of outerShadows(readUI(f))) shadowLeft.push(f + ': ' + hit);
}
check('widget-surface-shadows-are-gone', shadowLeft.length === 0,
  shadowLeft.length ? shadowLeft.slice(0, 12) : ['card / pill / strip carry no outer shadow']);

/* The always-on-top switch is shared by all three skins, off by default, and
   the shell actually applies it to the widget window. */
const widgetRs = read('app/src-tauri/src/widget.rs');
const topmostWired =
  prefsDoc.defaults.widgetTopmost === false &&
  !!i18n.zh.wTopmost && !!i18n.en.wTopmost &&
  SETTINGS.every((f) => js(f).includes('widgetTopmost')) &&
  /widget_topmost/.test(read('app/src-tauri/crates/vov-core/src/prefs.rs')) &&
  /\.always_on_top\(snapshot\.prefs\.widget_topmost\)/.test(widgetRs) &&
  /set_always_on_top\(want_top\)/.test(widgetRs) &&
  /is_always_on_top\(\)/.test(widgetRs);
check('widget-topmost-is-wired', topmostWired,
  topmostWired ? ['default off · 3 skins · window applied'] : ['topmost pref / UI / shell read are out of step']);

/* Minimize keeps the real minimized window (so the VOV taskbar button stays);
   close still hides it and removes the button. */
const commandsRs = read('app/src-tauri/src/commands.rs');
const panelRs = read('app/src-tauri/src/panel.rs');
function commandBody(name) {
  const start = commandsRs.indexOf('pub fn ' + name);
  if (start === -1) return '';
  const end = commandsRs.indexOf('#[tauri::command]', start + 1);
  return commandsRs.slice(start, end === -1 ? start + 500 : end);
}
const minStart = panelRs.indexOf('pub fn minimize_settings');
const minBody = minStart === -1 ? '' : panelRs.slice(minStart, minStart + 500);
const buildStart = panelRs.indexOf('fn create_settings');
const buildBody = buildStart === -1 ? '' : panelRs.slice(buildStart, buildStart + 1200);
const minimizeOk =
  commandBody('vov_settings_minimize').includes('panel::minimize_settings') &&
  !commandBody('vov_settings_minimize').includes('close_settings') &&
  commandBody('vov_settings_hide').includes('close_settings') &&
  /window\.minimize\(\)/.test(minBody) &&
  !/skip_taskbar\(true\)/.test(buildBody);
check('settings-minimize-keeps-taskbar', minimizeOk,
  minimizeOk ? ['minimize = window.minimize(); close = hide'] : ['settings minimize/close contract drifted']);

/* 6. native taskbar band ------------------------------------------------- */
/* The band used to be a page (taskbar.html). It is a GDI+ renderer now, hosted
   by band_host.rs, so a state broadcast that forgets to repaint it would leave
   stale chips on the taskbar with no page error to notice. The old page must
   stay gone: a deleted capability that still ships the document is a second
   renderer waiting to be loaded. */
const SRC = path.join(ROOT, 'app', 'src-tauri', 'src');
const shellSources = fs.existsSync(SRC)
  ? fs.readdirSync(SRC).filter((f) => f.endsWith('.rs')).map((f) => [f, fs.readFileSync(path.join(SRC, f), 'utf8')])
  : [];
const stateEmits = shellSources.reduce((n, [, text]) => n + (text.match(/emit\("vov:\/\/state"/g) || []).length, 0);
const bandRefreshes = shellSources.reduce((n, [, text]) => n + (text.match(/band_host::refresh/g) || []).length, 0);
const bandHost = shellSources.find(([f]) => f === 'band_host.rs');
const renderer = fs.existsSync(path.join(ROOT, 'app', 'src-tauri', 'crates', 'vov-band', 'src', 'render.rs'));
const oldPages = ['taskbar.html', 'taskbar.js', 'taskbar.css'].filter((f) => uiFiles.includes(f));
check('native-band-is-wired',
  !!bandHost && renderer && oldPages.length === 0 && stateEmits > 0 && bandRefreshes >= stateEmits
    && has(bandHost[1], 'UpdateLayeredWindow') && has(bandHost[1], 'vov_band::render'),
  [
    'state emits ' + stateEmits + ', band refreshes ' + bandRefreshes,
    'band_host.rs ' + (bandHost ? 'present' : 'MISSING') + ', renderer ' + (renderer ? 'present' : 'MISSING'),
    oldPages.length ? 'old page still present: ' + oldPages.join(', ') : 'old page removed'
  ]);
/* The previews still draw the same row with VOVBand, so the shared stylesheet
   and renderer script must stay part of the shipped UI. */
check('band-previews-keep-the-shared-renderer',
  uiFiles.includes('vov-band.js') && uiFiles.includes('vov-band.css') && has(js('vov-band.js'), 'global.VOVBand ='),
  ['vov-band.js/css are the preview renderer']);

/* 8. taskbar band contract ---------------------------------------------- */
/* The band's box and its four plate sizes are one contract. Three files carry
   the same numbers (the Rust model, the preview renderer in JS, and the
   stylesheet), and a future change that edits one of them must fail here
   instead of shipping a band that is smaller than its own region again. The old
   0.9.4.1.0.1 defect: a 54 DIP request clamped to a 48 px slot anchored at the
   taskbar's top edge, leaving a 242 px hole before the notification area.
   The numbers live in the code below, not in a separate document: a contract
   that a doc can drift away from is not a contract. */
const CONTRACT = {
  void: { chip: 74, capsule: 92, ring: 28, dial: 30 },
  aurora: { chip: 78, capsule: 112, ring: 28, dial: 30 },
  porcelain: { chip: 78, capsule: 88, ring: 28, dial: 30 }
};
const modelRs = fs.existsSync(path.join(ROOT, 'app/src-tauri/crates/vov-band/src/model.rs'))
  ? read('app/src-tauri/crates/vov-band/src/model.rs') : '';
const rustSlots = {};
for (const [, form, skin, value] of modelRs.matchAll(/\(Form::(Chip|Capsule|Ring|Dial),\s*Skin::(Void|Aurora|Porcelain)\)\s*=>\s*([0-9.]+)/g)) {
  rustSlots[skin.toLowerCase()] = rustSlots[skin.toLowerCase()] || {};
  rustSlots[skin.toLowerCase()][form.toLowerCase()] = Number(value);
}
/* Ring and dial are written as (Form::Ring, _) => 28.0. */
for (const [, form, value] of modelRs.matchAll(/\(Form::(Ring|Dial),\s*_\)\s*=>\s*([0-9.]+)/g)) {
  for (const skin of ['void', 'aurora', 'porcelain']) {
    rustSlots[skin] = rustSlots[skin] || {};
    rustSlots[skin][form.toLowerCase()] = Number(value);
  }
}
const jsBand = js('vov-band.js');
const slotBlock = (jsBand.match(/var SLOT = \{([\s\S]*?)\};/) || [])[1] || '';
const jsSlots = {};
for (const [, skin, body] of slotBlock.matchAll(/(void|aurora|porcelain):\s*\{([^}]*)\}/g)) {
  jsSlots[skin] = {};
  for (const [, form, value] of body.matchAll(/(chip|capsule|ring|dial):\s*(\d+)/g)) {
    jsSlots[skin][form] = Number(value);
  }
}
const slotMismatch = [];
for (const skin of ['void', 'aurora', 'porcelain']) {
  for (const form of ['chip', 'capsule', 'ring', 'dial']) {
    const want = CONTRACT[skin][form];
    if (!rustSlots[skin] || rustSlots[skin][form] !== want) slotMismatch.push('model.rs ' + skin + '.' + form + ' = ' + (rustSlots[skin] || {})[form] + ', want ' + want);
    if (!jsSlots[skin] || jsSlots[skin][form] !== want) slotMismatch.push('vov-band.js ' + skin + '.' + form + ' = ' + (jsSlots[skin] || {})[form] + ', want ' + want);
  }
}
const bandHostRs = shellSources.find(([name]) => name === 'band_host.rs');
const hostText = bandHostRs ? bandHostRs[1] : '';
const boxRules = [
  ['height is the 32 DIP content strip', /HEIGHT_DIP:\s*f64\s*=\s*32\.0/.test(hostText)],
  ['the 8 DIP inset is a constant', /TASKBAR_INSET_DIP:\s*f64\s*=\s*8\.0/.test(hostText)],
  ['placement centres the window vertically', /\(taskbar_h\s*-\s*h\)\s*\/\s*2/.test(hostText)],
  ['the right edge keeps the 2 px optical gap', /right_gap_px\.max\(0\)/.test(hostText)
    && /RIGHT_GAP_PX/.test(hostText)],
  ['the left strip stops exactly at the app group (no inner inset)', /\(tb_left\s*\+\s*inset,\s*apps\.left\)/.test(hostText)
    && !/apps\.left\s*-\s*inset/.test(hostText)],
  ['the right strip starts after the app buttons', /\(\s*apps\.right\s*\+\s*inset,\s*right\)/.test(hostText)],
  ['a fullscreen window hides the whole band', /crate::fullscreen::active\(\)/.test(hostText)],
  ['a button right of the app group bounds the strip', /apps\.neighbor/.test(hostText)],
  ['a hidden band names its reason', /fn hide_band/.test(hostText)],
  ['the band is owned by the taskbar, not topmost', /SetWindowLongPtrW\(hwnd, GWLP_HWNDPARENT/.test(hostText)
    && !/HWND_TOPMOST/.test(hostText)],
  ['the z-order keeper exists and is called', /fn keep_above_taskbar/.test(hostText)
    && /keep_above_taskbar\(hwnd,/.test(hostText)],
  ['a click starts the fast z-order burst', /fn start_raise_burst/.test(hostText)
    && /fn raise_now/.test(hostText)],
  ['a band with no free strip is hidden and loses its hits', /hidden_for_space/.test(hostText)
    && /record\.hits\.clear\(\)/.test(hostText)],
  ['the watchdog re-asserts the box', /fn start_watch/.test(hostText)]
];
const brokenBox = boxRules.filter(([, ok]) => !ok).map(([name]) => name);
check('band-contract',
  slotMismatch.length === 0 && brokenBox.length === 0,
  [
    ...slotMismatch,
    ...brokenBox.map((name) => 'band_host.rs: ' + name)
  ]);

/* The chip row is flush on the edge its alignment names. The host puts that edge
   exactly on Start (left strip) or TrayNotifyWnd (right strip), so a trailing
   6 DIP pad in the renderer would reintroduce the gutter in image 2/3. */
const renderRs = fs.existsSync(path.join(ROOT, 'app/src-tauri/crates/vov-band/src/render.rs'))
  ? read('app/src-tauri/crates/vov-band/src/render.rs') : '';
check('band-chips-are-flush',
  /Align::Left\s*=>\s*0\.0/.test(renderRs)
    && /Align::Right\s*=>\s*model\.width_dip\s*-\s*row_width/.test(renderRs)
    && !/model\.width_dip\s*-\s*6\.0\s*-\s*row_width/.test(renderRs),
  ['render.rs must start a left row at 0 and end a right row on width_dip']);

/* A right strip may only be right-aligned; the clamp has to exist in Rust (the
   menu hides the choices, the command rejects them, and the band reads the
   normalized value) and in all three menu pages. */
const taskbarRs = shellSources.find(([f]) => f === 'taskbar.rs');
const taskbarText = taskbarRs ? taskbarRs[1] : '';
const menuPages = uiFiles.filter((f) => /^menu-(void|aurora|porcelain)\.js$/.test(f));
check('right-strip-is-right-aligned',
  /fn effective_align/.test(taskbarText)
    && /if side == "right"/.test(taskbarText)
    && menuPages.length === 3
    && menuPages.every((name) => {
      const text = readUI(name);
      return text.includes("state.side === 'right'") && text.includes('align:left') && text.includes('align:center');
    }),
  ['taskbar.rs effective_align + three menu pages hiding align:left/center on the right strip']);

/* 7. status colours ------------------------------------------------------ */
const states = ['ok', 'low', 'charging', 'full', 'asleep', 'unknown', 'connecting', 'wired'];
const tooltip = readUI('tooltip.html');
const missingStates = states.filter((s) => !new RegExp('\\.d\\.' + s + '\\b').test(tooltip));
check('tooltip-paints-every-state', missingStates.length === 0, missingStates);

/* 8. wired-only power flows through every surface -------------------------- */
/* The wired state is not a chip-only decoration: a device powered by its USB
   cable has no percentage, so every list, instrument and row must still draw
   it (as ∞ + plug mark + cold accent) instead of dropping it or printing % .
   This gate turns a future one-surface-only change into a red build. */
const wiredJs = code(js('vov-band.js'));
const widgetCommonJs = code(readUI('widget-common.js'));
const panelJs = ['panel.js', 'aurora.js', 'porcelain.js'].map((f) => code(readUI(f)));
const panelCss = ['panel.css', 'aurora.css', 'porcelain.css'].map((f) => readUI(f));
const settingsJs = ['settings-void.js', 'settings-aurora.js', 'settings-porcelain.js'].map((f) => code(readUI(f)));
const tooltipRs = shellSources.find(([f]) => f === 'tooltip.rs');
const trayRs = shellSources.find(([f]) => f === 'traydev.rs');
const wiredRules = [
  ['band lists wired on every form', /rawPct\(device\)\s*!=\s*null\s*\|\|\s*wired\(device\)/.test(wiredJs) && !/form === 'chip' && wired/.test(wiredJs)],
  ['band has wired chip/capsule/ring/dial markup', /function wiredChip/.test(wiredJs) && /function plugBadge/.test(wiredJs) && /var isWired = wired\(device\)/.test(wiredJs) && (wiredJs.match(/plugBadge\(/g) || []).length >= 4],
  ['band css gives ring/dial their own wired face', /\.vb-chip\.wired \.vb-inf/.test(readUI('vov-band.css')) && /\.vb-cap\.wired \.vb-inf/.test(readUI('vov-band.css')) && /\.vb-plug-corner/.test(readUI('vov-band.css'))],
  ['native band renders wired capsule', /State::Wired && matches!\(model\.form, Form::Chip \| Form::Capsule\)/.test(renderRs)],
  ['native band badges ring and dial', /draw_plug_badge\(c, ink, x \+ RING_SIZE/.test(renderRs) && /draw_plug_badge\(c, ink, x \+ DIAL_SIZE/.test(renderRs) && /draw_wire_badge\(c, ink, item/.test(renderRs)],
  ['widgets fill and mark wired in every form', /if \(wired\(d\)\) return 100;/.test(widgetCommonJs) && /if \(wired\(d\)\) return plug\(px\);/.test(widgetCommonJs) && widgetCommonJs.includes('wired: wired')],
  ['all three panels draw a wired mark and accent', panelJs.every((t) => /wired/.test(t)) && panelCss.every((t) => /--wired:/.test(t) && /\.wired/.test(t))],
  ['all three settings rows and stats handle wired', settingsJs.every((t, i) => /wired/.test(t) && (i === 0 ? /statsWired/.test(t) : /wiredstats/.test(t)))],
  ['native tooltip dot knows wired', !!tooltipRs && /"wired" => wired/.test(tooltipRs[1])],
  ['tray device icon paints wired', !!trayRs && /device\.wired/.test(trayRs[1]) && /if wired \{ Some\(100\.0\) \} else \{ pct \}/.test(trayRs[1])]
];
check('wired-power-flows-everywhere', wiredRules.every(([, ok]) => ok), wiredRules.filter(([, ok]) => !ok).map(([name]) => name));

/* 9. scrollbars are the settings scrollbar on every adapter skin ------------- */
/* The AI adapter assistant used to paint a native bar with its own dim colours.
   The owner asked for the current skin's settings bar: VOID's 8px square native
   bar, AURORA's glass capsule and PORCELAIN's printed margin rule. Each skin now
   has one shared scroll-*.css read by both windows, and AURORA / PORCELAIN attach
   the same settings-scroll.js overlay. This gate turns a one-window restyle into
   a red build. */
const SCROLL_PARITY = [
  ['void', '.doc', 'scroll-void.css', /\.doc::-webkit-scrollbar\s*\{\s*width:\s*8px;?\s*\}/, ['--mut2', 'border-radius: 0', '--mut']],
  ['aurora', '.pane', 'scroll-aurora.css', /\.sb-rail\s*\{[^}]*width:\s*9px/, ['width: 7px;', 'border-radius: 999px', 'rgba(29, 29, 31, .2)', '.sb-thumb.drag']],
  ['porcelain', '.docscroll', 'scroll-porcelain.css', /\.sb-rail\{[^}]*width:8px/, ['width:4px', 'var(--line2)', 'var(--ink)']]
];
const scrollProblems = [];
const adaptJs = code(readUI('adapt.js'));
for (const [skin, host, cssName, railRx, tokens] of SCROLL_PARITY) {
  const settingsHtmlText = readUI('settings-' + skin + '.html');
  const adaptHtmlText = readUI('adapt-' + skin + '.html');
  for (const [who, text] of [['settings-' + skin + '.html', settingsHtmlText], ['adapt-' + skin + '.html', adaptHtmlText]]) {
    if (!text.includes('href="' + cssName + '"')) scrollProblems.push(who + ' does not load ' + cssName);
  }
  if (!uiFiles.includes(cssName)) { scrollProblems.push('missing ' + cssName); continue; }
  const cssText = readUI(cssName);
  if (!railRx.test(cssText)) scrollProblems.push(cssName + ' lost the ' + skin + ' rail style');
  for (const token of tokens) if (!cssText.includes(token)) scrollProblems.push(cssName + ' missing ' + token);
  const skinCss = readUI('settings-' + skin + '.css') + readUI('adapt-' + skin + '.css');
  if (/scrollbar-color\s*:/.test(skinCss)) scrollProblems.push(skin + ' CSS sets scrollbar-color, which overrides the shared bar');
  const privateRule = /\.sb-(rail|thumb)/.test(skinCss) || (skin === 'void' ? /\.doc::-webkit-scrollbar/.test(skinCss) : false);
  if (privateRule) scrollProblems.push(skin + ' CSS keeps a private scrollbar rule instead of the shared file');
  if (skin !== 'void') {
    if (!adaptHtmlText.includes('src="settings-scroll.js"')) scrollProblems.push('adapt-' + skin + '.html does not load settings-scroll.js');
    if (!/VOVScroll\.attach\(host,\s*skin\)/.test(adaptJs) || !adaptJs.includes("querySelector('" + host + "')")) {
      scrollProblems.push('adapt.js does not attach VOVScroll to ' + host + ' for ' + skin);
    }
  }
}
if (!adaptJs.includes('wireScrollbar()')) scrollProblems.push('adapt.js never calls wireScrollbar()');
if (!readUI('settings-scroll.js').includes('nestedScroll(host, e.target, e.deltaY)')) scrollProblems.push('settings-scroll.js lost the nested scroller guard');
check('adapt-scrollbars-are-settings-scrollbars', scrollProblems.length === 0, scrollProblems);

/* report ----------------------------------------------------------------- */
let failed = 0;
for (const r of results) {
  const mark = r.ok ? 'PASS' : 'FAIL';
  if (!r.ok) failed += 1;
  console.log(mark.padEnd(5) + r.id + (r.details && r.details.length ? '\n      ' + r.details.join('\n      ') : ''));
}
console.log('\n' + results.length + ' checks, ' + (results.length - failed) + ' passed, ' + failed + ' failed');
process.exit(failed ? 1 : 0);
