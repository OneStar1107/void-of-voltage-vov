/* ==========================================================================
   VOV · 设备诊断覆盖层（T2）
   window.VOVHelp.diag = { open(opts), close(), isOpen() }
   - Snapshot：只读快照（vov_diag_snapshot），可复制 / 存桌面 / 进入引导式。
   - Guided：Pick → Match → Normal → Off → On → Plug/Unplug → Extend → Complete / Failed。
   - 状态机只观察 VOV 已有采样与枚举；不新开轮询，不发送厂商命令。
   - 所有文案走 L(zh, en)；颜色全部来自当前皮肤 CSS 变量并带 fallback。
   ========================================================================== */
(function (global) {
  'use strict';

  var doc = global.document;
  var FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])';
  var STAGE_OF = { Off: 'power_off', On: 'power_on', Plug: 'plugged', Unplug: 'unplugged' };

  /* ---------- icons (inline SVG, currentColor) ---------- */
  var ICON = {
    wave: '<svg class="vd-wave" viewBox="0 0 24 14" width="22" height="13" aria-hidden="true" focusable="false"><path d="M1 7h2.2l1.5-4 1.9 8 2-9 1.9 9 1.9-6.5 1.5 4.5 1.4-3 1.4 3H23" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    close: '<svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M3.6 3.6l8.8 8.8M12.4 3.6l-8.8 8.8"/></svg>',
    tick: '<svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2.3 6.3l2.4 2.4 5-5.3"/></svg>',
    check: '<svg class="vd-check" viewBox="0 0 16 16" width="13" height="13" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.3 8.4l3.1 3.1 6.3-6.9"/></svg>',
    bigCheck: '<svg viewBox="0 0 32 32" width="27" height="27" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><path d="M7 16.6l6 6 12-13.2"/></svg>',
    device: '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="5.2" y="2.4" width="9.6" height="15.2" rx="4.6"/><path d="M10 3v4.6"/></svg>',
    shield: '<svg viewBox="0 0 20 20" width="15" height="15" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M10 2.4l6.2 2.4v4.6c0 3.8-2.5 6.9-6.2 8.2-3.7-1.3-6.2-4.4-6.2-8.2V4.8z"/><path d="M7.3 9.9l2 2 3.4-3.9"/></svg>',
    info: '<svg viewBox="0 0 20 20" width="15" height="15" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="10" cy="10" r="7.4"/><path d="M10 9v4.4"/><circle cx="10" cy="6.4" r=".7" fill="currentColor" stroke="none"/></svg>',
    alert: '<svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M10 2.6l7.6 13.4H2.4z"/><path d="M10 8v3.8"/><circle cx="10" cy="14" r=".7" fill="currentColor" stroke="none"/></svg>',
    alertBig: '<svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 4.2l12 21.2H4z"/><path d="M16 12.2v6.4"/><circle cx="16" cy="22" r="1" fill="currentColor" stroke="none"/></svg>',
    power: '<svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M16 4v12.5"/><path d="M9.6 8.4a9.3 9.3 0 1 0 12.8 0"/></svg>',
    plug: '<svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.5v7.2M20 4.5v7.2M8.6 11.7h14.8v3.1a7.4 7.4 0 0 1-14.8 0z"/><path d="M16 22.2v5.3"/></svg>',
    unplug: '<svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 16h7.2M20.3 16h7.2"/><path d="M12.6 10.2l3.4 5.8-3.4 5.8M19.4 10.2L16 16l3.4 5.8"/></svg>',
    report: '<svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4.5h11l5 5v18H8z"/><path d="M19 4.8V10h4.8"/><path d="M12 15h8M12 19.2h8M12 23.4h5"/></svg>'
  };

  /* ---------- state ---------- */
  var S = {
    open: false, gen: 0, opts: null, view: 'Snapshot', loading: false,
    busy: false, busyLabel: '', note: null, lastError: '', retry: null, failedFrom: '',
    hints: null, snapshot: null,
    pick: { target: 'all', conn: 'auto', devices: [], candidates: [], hintEntry: null },
    selection: null, flow: ['Off', 'On', 'Plug', 'Unplug', 'Extend'], stepIndex: 0,
    session: null, sessionId: '', active: false, startedAt: 0, endedAt: 0,
    refInput: '', refPct: null, refMsg: '', refErr: '',
    skippedAny: false, broad: false, matchedReconnect: false,
    watch: null, confirmClose: false, focusBeforeConfirm: null,
    showReport: false, saveBusy: false, useBusy: false, copyBusy: false, delivered: false,
    root: null, card: null, inert: [], lastFocus: null, onKeydown: null, rpUnsub: null,
    lang: 'zh', entering: false, lastAnimView: null, lastRailStates: null, pendingRailStates: null,
    devSig: '', lastBuiltView: null
  };

  /* ---------- language / escape / basic helpers ---------- */
  function isEn() {
    try { if (doc && doc.documentElement && doc.documentElement.lang === 'en') return true; } catch (error) { /* no document yet */ }
    return !!(global.RP && global.RP.lang === 'en');
  }

  function L(zh, en) { return isEn() ? en : zh; }

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }

  function errText(error) {
    if (!error) return L('未知错误', 'Unknown error');
    if (typeof error === 'string') return error;
    return String(error.message || error);
  }

  function isCurrent(gen) { return !!(S.open && gen === S.gen); }

  function invokeTauri(command, args) {
    var tauri = global.__TAURI__;
    var fn = tauri && tauri.core && tauri.core.invoke;
    if (typeof fn !== 'function') {
      return Promise.reject(new Error(L('诊断需要在 VOV 应用内打开。', 'Diagnostics must be opened inside the VOV app.')));
    }
    try { return Promise.resolve(fn(command, args || {})); } catch (error) { return Promise.reject(error); }
  }

  function normalizeConn(value) {
    var raw = String(value == null ? '' : value).trim().toLowerCase();
    if (raw === 'rf' || raw === '2.4g' || raw === '24g' || raw === 'wireless') return 'rf';
    if (raw === 'bt' || raw === 'ble' || raw === 'bluetooth' || raw === '蓝牙') return 'bt';
    if (raw === 'usb' || raw === 'wired' || raw === '有线') return 'usb';
    return '';
  }

  function connLabel(conn) {
    if (conn === 'rf') return '2.4G';
    if (conn === 'bt') return L('蓝牙', 'Bluetooth');
    if (conn === 'usb') return L('有线', 'Wired');
    if (conn === 'multi') return L('多模', 'Multi');
    return L('自动', 'Auto');
  }

  function kindLabel(kind) {
    var raw = String(kind == null ? '' : kind).trim().toLowerCase();
    if (raw === 'mouse') return L('鼠标', 'Mouse');
    if (raw === 'keyboard') return L('键盘', 'Keyboard');
    if (raw === 'headset' || raw === 'headphone' || raw === 'headphones') return L('耳机', 'Headset');
    if (raw === 'gamepad' || raw === 'controller') return L('手柄', 'Gamepad');
    if (raw === 'audio') return L('音频', 'Audio');
    if (!raw || raw === 'unknown') return L('未知', 'Unknown');
    return String(kind);
  }

  function cleanHints(hints) {
    if (!hints || typeof hints !== 'object') return null;
    var out = {};
    var brand = hints.brand == null ? '' : String(hints.brand).trim();
    var model = hints.model == null ? '' : String(hints.model).trim();
    var kind = hints.kind == null ? '' : String(hints.kind).trim();
    var conn = normalizeConn(hints.conn);
    if (brand) out.brand = brand;
    if (model) out.model = model;
    if (kind) out.kind = kind;
    if (conn) out.conn = conn;
    return Object.keys(out).length ? out : null;
  }

  function hintLabel(hints) {
    if (!hints) return '';
    return [hints.brand, hints.model].filter(Boolean).join(' ');
  }

  function hintDetails(hints) {
    if (!hints) return [];
    var out = [];
    if (hints.brand) out.push(L('品牌 ', 'Brand ') + hints.brand);
    if (hints.model) out.push(L('型号 ', 'Model ') + hints.model);
    if (hints.conn) out.push(L('连接 ', 'Connection ') + connLabel(hints.conn));
    if (hints.kind) out.push(L('类型 ', 'Type ') + kindLabel(hints.kind));
    return out;
  }

  function hintChips(hints) {
    return hintDetails(hints).map(function (line) { return '<span class="vd-chip">' + esc(line) + '</span>'; }).join('');
  }

  function formatBytes(bytes) {
    var n = Number(bytes);
    if (!isFinite(n) || n < 0) n = 0;
    n = Math.round(n);
    if (n < 1024) return n + ' B';
    var kb = n / 1024;
    return (kb < 100 ? kb.toFixed(1) : String(Math.round(kb))) + ' KB';
  }

  function utf8Bytes(text) {
    var str = String(text == null ? '' : text);
    try {
      if (typeof global.TextEncoder === 'function') return new global.TextEncoder().encode(str).length;
    } catch (error) { /* fall through to the UTF-8 encode trick */ }
    try { return encodeURIComponent(str).replace(/%[0-9A-F]{2}|./g, 'x').length; } catch (error) { return str.length; }
  }

  function getSessionInfo(session) {
    var text = session && typeof session.report === 'string' ? session.report : '';
    var bytes = session && isFinite(Number(session.bytes)) ? Number(session.bytes) : utf8Bytes(text);
    var interfaces = session && isFinite(Number(session.interfaces)) ? Number(session.interfaces) : 0;
    var devices = session && isFinite(Number(session.devices)) ? Number(session.devices) : 0;
    var truncated = !!(session && session.truncated);
    return { text: text, bytes: bytes, interfaces: interfaces, devices: devices, truncated: truncated };
  }

  function sessionMs(session) {
    var info = session && typeof session.report === 'string' ? session.report : '';
    var first = info.split('\n')[0] || '';
    var hit = /\bms=(\d+)/.exec(first);
    return hit ? Number(hit[1]) : 0;
  }

  function formatDuration(ms) {
    var total = Math.max(0, Math.round((Number(ms) || 0) / 1000));
    var minutes = Math.floor(total / 60);
    var seconds = total % 60;
    return minutes + ':' + (seconds < 10 ? '0' : '') + seconds;
  }

  function pad(value, width) {
    var s = String(value);
    while (s.length < (width || 2)) s = '0' + s;
    return s;
  }

  function fileNameNow() {
    var d = new Date();
    return 'VOV-Diagnostics-' + d.getFullYear() + pad(d.getMonth() + 1) + pad(d.getDate()) + '-' +
      pad(d.getHours()) + pad(d.getMinutes()) + pad(d.getSeconds()) + '-' + pad(d.getMilliseconds(), 3) + '.txt';
  }

  /* ---------- RP / device helpers ---------- */
  function collectDevices() {
    var rp = global.RP;
    if (!rp || typeof rp.devices === 'undefined' || !Array.isArray(rp.devices)) return [];
    var out = [];
    for (var i = 0; i < rp.devices.length; i++) {
      var d = rp.devices[i];
      if (d && !d.hidden && d.id != null) out.push(d);
    }
    return out;
  }

  function deviceName(device) {
    if (!device) return '';
    if (global.RP && typeof global.RP.nameOf === 'function') {
      try { var named = global.RP.nameOf(device); if (named) return String(named); } catch (error) { /* fall back to raw fields */ }
    }
    if (device.nameText) return String(device.nameText);
    if (device.name && typeof device.name === 'object') return String(device.name[S.lang] || device.name.zh || device.name.en || '');
    return String(device.name || L('未知设备', 'Unknown device'));
  }

  function deviceNames(device) {
    var out = [];
    function add(value) { if (value) out.push(String(value).trim().toLowerCase()); }
    if (!device) return out;
    add(device.nameText);
    if (device.name && typeof device.name === 'object') { add(device.name.zh); add(device.name.en); } else add(device.name);
    try { if (global.RP && typeof global.RP.nameOf === 'function') add(global.RP.nameOf(device)); } catch (error) { /* ignore lookup failure */ }
    return out;
  }

  function batteryText(device) {
    if (!device) return '\u2014';
    if (global.RP && typeof global.RP.fmtPct === 'function') {
      try {
        var text = global.RP.fmtPct(device);
        if (text != null && String(text) !== '\u2014') return String(text) + '%';
      } catch (error) { /* fall back to the raw field */ }
    }
    var raw = device.battery;
    if (raw == null || raw === '') return '\u2014';
    var num = Number(raw);
    return isFinite(num) ? String(num) + '%' : '\u2014';
  }

  function brandMarkHtml(device) {
    try {
      if (global.RP && typeof global.RP.brandMark === 'function' && device && device.brand) {
        var mark = global.RP.brandMark(device.brand, 20);
        if (mark) return mark;
      }
    } catch (error) { /* generic glyph below */ }
    return ICON.device;
  }

  function findPickDevice(id) {
    for (var i = 0; i < S.pick.devices.length; i++) {
      if (String(S.pick.devices[i].id) === String(id)) return S.pick.devices[i];
    }
    return null;
  }

  function findDeviceByHints(hints) {
    if (!hints || !hints.model) return null;
    var target = String(hints.model).trim().toLowerCase();
    if (!target) return null;
    var list = collectDevices();
    for (var i = 0; i < list.length; i++) {
      if (deviceNames(list[i]).indexOf(target) >= 0) return list[i];
    }
    return null;
  }

  function vidpidLiveCount(vidpid) {
    var target = String(vidpid || '').toLowerCase();
    if (!target) return 0;
    var list = collectDevices();
    var count = 0;
    for (var i = 0; i < list.length; i++) {
      var d = list[i];
      if (String(d.vidpid || '').toLowerCase() !== target) continue;
      if (d.state === 'offline') continue;
      count += 1;
    }
    return count;
  }

  function devicesSig() {
    var list = collectDevices();
    var parts = [];
    for (var i = 0; i < list.length; i++) {
      var d = list[i];
      parts.push([d.id, d.conn, d.battery, d.state, deviceName(d)].join('|'));
    }
    return parts.join(';');
  }

  function canAutoMatch() {
    return !!(S.selection && S.selection.vidpid && global.RP && typeof global.RP.on === 'function');
  }

  function flowFor(conn) {
    return conn === 'usb' ? ['Off', 'On', 'Unplug', 'Plug', 'Extend'] : ['Off', 'On', 'Plug', 'Unplug', 'Extend'];
  }

  /* ---------- clipboard ---------- */
  function copyText(text) {
    return new Promise(function (resolve, reject) {
      function fallback() {
        var ta = null;
        try {
          ta = doc.createElement('textarea');
          ta.value = String(text);
          ta.setAttribute('readonly', '');
          ta.setAttribute('aria-hidden', 'true');
          ta.tabIndex = -1;
          ta.style.position = 'fixed';
          ta.style.left = '-9999px';
          ta.style.top = '0';
          ta.style.opacity = '0';
          (S.root || doc.body).appendChild(ta);
          ta.focus();
          ta.select();
          try { ta.setSelectionRange(0, ta.value.length); } catch (error) { /* select() already covered it */ }
          var ok = false;
          try { ok = doc.execCommand('copy'); } catch (error) { ok = false; }
          if (ta.parentNode) ta.parentNode.removeChild(ta);
          if (ok) resolve(); else reject(new Error('copy failed'));
        } catch (error) {
          if (ta && ta.parentNode) ta.parentNode.removeChild(ta);
          reject(error);
        }
      }
      try {
        if (global.navigator && global.navigator.clipboard && typeof global.navigator.clipboard.writeText === 'function') {
          var pending = global.navigator.clipboard.writeText(String(text));
          if (pending && typeof pending.then === 'function') pending.then(function () { resolve(); }, fallback);
          else resolve();
        } else fallback();
      } catch (error) { fallback(); }
    });
  }

  function selectReportPre(id) {
    if (!S.root) return;
    var pre = S.root.querySelector('#' + id);
    if (!pre) return;
    try {
      if (pre.scrollIntoView) pre.scrollIntoView({ block: 'nearest' });
      var range = doc.createRange();
      range.selectNodeContents(pre);
      var sel = global.getSelection();
      if (sel) { sel.removeAllRanges(); sel.addRange(range); }
      pre.focus({ preventScroll: true });
    } catch (error) { /* selection is a best-effort fallback; the note still tells the user */ }
  }

  /* ---------- focus management ---------- */
  function isVisible(el) {
    if (!el) return false;
    try {
      if (el.getClientRects().length === 0) return false;
      var box = el.getBoundingClientRect();
      return box.width >= 1 && box.height >= 1;
    } catch (error) { return false; }
  }

  function focusablesIn(scope) {
    if (!scope) return [];
    var all = scope.querySelectorAll(FOCUSABLE);
    var out = [];
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (el.disabled) continue;
      if (el.getAttribute('aria-hidden') === 'true') continue;
      if (!isVisible(el)) continue;
      out.push(el);
    }
    return out;
  }

  function captureFocusKey() {
    var active = doc.activeElement;
    if (active && S.root && S.root.contains(active) && active.getAttribute) {
      var key = active.getAttribute('data-focus');
      if (key) return key;
    }
    return null;
  }

  function findFocusNode(key) {
    if (!S.root || !key) return null;
    var nodes = S.root.querySelectorAll('[data-focus]');
    for (var i = 0; i < nodes.length; i++) {
      if (nodes[i].getAttribute('data-focus') === key) return nodes[i];
    }
    return null;
  }

  function restoreFocus(key) {
    if (!S.open || !S.root) return;
    var card = S.root.querySelector('.vd-card');
    var confirm = S.confirmClose ? S.root.querySelector('.vd-confirm') : null;
    if ((S.busy || S.useBusy || S.copyBusy || S.saveBusy) && !S.confirmClose && card) {
      try { card.focus({ preventScroll: true }); } catch (error) { /* focus stays where it was */ }
      return;
    }
    var el = null;
    if (key) {
      var found = findFocusNode(key);
      if (found && !found.disabled && isVisible(found)) el = found;
    }
    if (!el && confirm) el = findFocusNode('confirmKeep');
    if (!el && !confirm) {
      el = findFocusNode('primary');
      if (el && (el.disabled || !isVisible(el))) el = null;
    }
    if (!el && !confirm) {
      el = findFocusNode('close');
      if (el && (el.disabled || !isVisible(el))) el = null;
    }
    if (!el) {
      var scope = confirm || card;
      var list = focusablesIn(scope);
      if (list.length) el = list[0];
    }
    if (!el) el = confirm || card;
    if (el && typeof el.focus === 'function') {
      try { el.focus({ preventScroll: true }); } catch (error) { try { el.focus(); } catch (e2) { /* non-focusable target */ } }
    }
  }

  function moveFocusTab(shift, scope) {
    var list = focusablesIn(scope);
    if (!list.length) {
      var root = S.confirmClose ? S.root.querySelector('.vd-confirm') : S.root.querySelector('.vd-card');
      if (root) { try { root.focus(); } catch (error) { /* nothing to focus */ } }
      return;
    }
    var active = doc.activeElement;
    var index = list.indexOf(active);
    var next;
    if (shift) next = index <= 0 ? list[list.length - 1] : list[index - 1];
    else next = (index < 0 || index === list.length - 1) ? list[0] : list[index + 1];
    try { next.focus(); } catch (error) { /* focus call on a detached node */ }
  }

  /* ---------- view fragments ---------- */
  function animCls() { return S.entering ? ' vd-enter' : ''; }

  function topHtml() {
    return '<header class="vd-top">' + ICON.wave +
      '<h2 class="vd-title" id="vd-title">' + esc(L('设备诊断', 'Device diagnostics')) + '</h2>' +
      '<span class="vd-spacer"></span>' +
      '<button type="button" class="vd-x" data-act="close" data-focus="close" aria-label="' + esc(L('关闭诊断', 'Close diagnostics')) + '" title="' + esc(L('关闭', 'Close')) + '"><span class="vd-x-ico">' + ICON.close + '</span><span class="vd-x-tx">' + esc(L('关闭', 'Close')) + '</span></button>' +
      '</header>';
  }

  function railState() {
    var node = ['wait', 'wait', 'wait'];
    var sub = null;
    var v = S.view;
    if (v === 'Snapshot' || v === 'Pick' || v === 'Match') node[0] = 'now';
    else if (v === 'Normal' || v === 'Off' || v === 'On' || v === 'Plug' || v === 'Unplug' || v === 'Extend') {
      node[0] = 'done';
      node[1] = 'now';
      sub = { index: recordingIndex(), total: 6 };
    } else if (v === 'Complete') {
      node[0] = 'done'; node[1] = 'done'; node[2] = 'done';
    } else if (v === 'Failed') {
      var from = S.failedFrom || '';
      if (from === 'Normal' || from === 'Off' || from === 'On' || from === 'Plug' || from === 'Unplug' || from === 'Extend' || from === 'Complete') {
        node[0] = 'done'; node[1] = 'err';
      } else {
        node[0] = 'err';
      }
    }
    return { node: node, sub: sub };
  }

  function recordingIndex() {
    if (S.view === 'Normal') return 0;
    if (S.view === 'Extend') return 5;
    var idx = S.flow.indexOf(S.view);
    return idx >= 0 ? idx + 1 : 0;
  }

  function railHtml() {
    var state = railState();
    var labels = [L('准备', 'Prepare'), L('采集', 'Record'), L('完成', 'Done')];
    var srLabels = {
      done: L('已完成', 'Done'), now: L('当前步骤', 'Current step'),
      err: L('出错', 'Failed'), wait: L('未开始', 'Pending')
    };
    var prev = S.lastRailStates || ['wait', 'wait', 'wait'];
    var items = '';
    for (var i = 0; i < 3; i++) {
      var st = state.node[i];
      var newlyDone = prev[i] !== 'done' && st === 'done';
      var cls = 'vd-step is-' + st;
      var cur = st === 'now' ? ' aria-current="step"' : '';
      var check = '<svg class="vd-check' + (newlyDone ? ' vd-check-anim' : '') + '" viewBox="0 0 16 16" width="13" height="13" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.3 8.4l3.1 3.1 6.3-6.9"/></svg>';
      var nodeInner = st === 'done' ? check : '<span class="vd-num">' + (i + 1) + '</span>';
      var dots = '';
      if (i === 1 && state.sub) {
        var d = '';
        for (var k = 0; k < state.sub.total; k++) {
          var dc = k < state.sub.index ? 'done' : (k === state.sub.index ? 'now' : '');
          d += '<i class="' + dc + '"></i>';
        }
        dots = '<span class="vd-dots" aria-hidden="true">' + d + '</span>';
      }
      items += '<li class="' + cls + '"' + cur + '>' +
        '<span class="vd-node" aria-hidden="true">' + nodeInner + '</span>' +
        '<span class="vd-steptx"><span class="vd-steplabel">' + esc(labels[i]) + '</span>' + dots +
        '<span class="vd-sr">' + esc(srLabels[st] || '') + '</span></span></li>';
    }
    S.pendingRailStates = state.node.slice();
    return '<aside class="vd-rail" aria-label="' + esc(L('诊断步骤', 'Diagnostic steps')) + '"><ol class="vd-steps">' + items + '</ol></aside>';
  }

  function noteHtml() {
    if (!S.note) return '';
    var err = S.note.kind === 'err';
    return '<div class="vd-note ' + (err ? 'err' : 'ok') + '" role="' + (err ? 'alert' : 'status') + '"' +
      (S.note.title ? ' title="' + esc(S.note.title) + '"' : '') + '>' + esc(S.note.text) + '</div>';
  }

  function statsHtml(info, showTrunc) {
    var cells = [
      [L('设备', 'Devices'), String(info.devices)],
      [L('接口', 'Interfaces'), String(info.interfaces)],
      [L('大小', 'Size'), formatBytes(info.bytes)]
    ];
    var out = '<div class="vd-stats">' + cells.map(function (cell) {
      return '<div class="vd-stat"><span class="vd-stat-l">' + esc(cell[0]) + '</span><b class="vd-stat-v">' + esc(cell[1]) + '</b></div>';
    }).join('') + '</div>';
    if (showTrunc && info.truncated) {
      out += '<div class="vd-warn">' + ICON.alert + '<span>' + esc(L('采集提前停止，记录不完整（报告已截断）。', 'Collection stopped early \u2014 the report is truncated.')) + '</span></div>';
    }
    return out;
  }

  function primaryBtn(act, label, busy, extraDisabled) {
    var disabled = !!busy || !!extraDisabled || S.busy;
    return '<button type="button" class="vd-btn vd-btn--primary" data-act="' + act + '" data-focus="primary"' +
      (disabled ? ' disabled' : '') + ' aria-busy="' + (busy ? 'true' : 'false') + '">' +
      (busy ? '<span class="vd-spin vd-spin-s" aria-hidden="true"></span>' : '') +
      '<span>' + esc(label) + '</span></button>';
  }

  function disabledAttr() { return S.busy ? ' disabled' : ''; }

  function hintEntryFrom(hints) {
    var h = hints || {};
    var label = hintLabel(h) || L('工单指定的设备', 'Device from the ticket');
    var meta = [];
    if (h.conn) meta.push(connLabel(h.conn));
    if (h.kind) meta.push(kindLabel(h.kind));
    meta.push(L('使用工单提示', 'Use ticket hints'));
    return { label: label, meta: meta.join(' \u00b7 ') };
  }

  function rowButton(key, on, iconHtml, title, meta, focusKey) {
    return '<button type="button" class="vd-row' + (on ? ' on' : '') + '" data-act="pick-target" data-target="' + esc(key) +
      '" data-focus="target:' + esc(focusKey) + '" aria-pressed="' + (on ? 'true' : 'false') + '"' +
      (title ? ' title="' + esc(title) + '"' : '') + '>' +
      '<span class="vd-rowicon" aria-hidden="true">' + iconHtml + '</span>' +
      '<span class="vd-rowtx"><b>' + esc(title) + '</b><span>' + esc(meta) + '</span></span>' +
      '<span class="vd-radio" aria-hidden="true">' + (on ? ICON.tick : '') + '</span></button>';
  }

  /* ---------- views ---------- */
  function viewSnapshot() {
    var body = '<div class="vd-view vd-view-snapshot' + animCls() + '">' +
      '<h3 class="vd-h" id="vd-viewtitle">' + esc(L('设备快照', 'Device snapshot')) + '</h3>' +
      '<p class="vd-sub">' + esc(L('读取 VOV 已有的读数与接口信息，不触发新的设备查询。', "Reads VOV's existing readings and interface metadata without querying devices.")) + '</p>';
    var foot = '';
    if (S.loading) {
      body += '<div class="vd-loading" role="status" aria-live="polite"><span class="vd-spin" aria-hidden="true"></span><span>' + esc(L('正在读取快照…', 'Reading snapshot\u2026')) + '</span></div></div>';
      foot = noteHtml() + '<div class="vd-footrow"><button type="button" class="vd-btn" data-act="close" data-focus="primary">' + esc(L('关闭', 'Close')) + '</button></div>';
      return { body: body, foot: foot };
    }
    if (S.snapshot) {
      var info = getSessionInfo(S.snapshot);
      if (S.hints) body += '<div class="vd-hintchips">' + hintChips(S.hints) + '</div>';
      body += statsHtml(info, true);
      body += '<div class="vd-prehead"><span>' + esc(L('报告预览', 'Report preview')) + '</span><span class="vd-mono">VOV-DIAG v1</span></div>';
      body += '<pre class="vd-pre" id="vd-snapshotpre" tabindex="0" aria-label="' + esc(L('快照报告预览', 'Snapshot report preview')) + '">' + esc(info.text) + '</pre>';
    }
    body += '</div>';
    foot = noteHtml() +
      '<div class="vd-footrow">' +
        '<button type="button" class="vd-btn" data-act="snapshot-copy" data-focus="copy"' + (S.copyBusy ? ' disabled' : '') + '>' + esc(L('复制快照', 'Copy snapshot')) + '</button>' +
        '<button type="button" class="vd-btn" data-act="save" data-focus="save"' + (S.saveBusy ? ' disabled' : '') + '>' + esc(S.saveBusy ? L('保存中…', 'Saving\u2026') : L('存到桌面', 'Save to Desktop')) + '</button>' +
      '</div>' +
      '<div class="vd-footrow">' +
        '<button type="button" class="vd-btn" data-act="close" data-focus="closebtn">' + esc(L('关闭', 'Close')) + '</button>' +
        '<button type="button" class="vd-btn vd-btn--primary" data-act="start-guided" data-focus="primary">' + esc(L('开始引导式诊断', 'Start guided diagnosis')) + '</button>' +
      '</div>';
    return { body: body, foot: foot };
  }

  function viewPick() {
    var p = S.pick;
    var body = '<div class="vd-view' + animCls() + '">' +
      '<h3 class="vd-h" id="vd-viewtitle">' + esc(L('选择设备', 'Choose a device')) + '</h3>' +
      '<p class="vd-sub">' + esc(L('选择要诊断的外设，连接方式会带入采集提示。', 'Pick the peripheral to diagnose; its connection is carried into the report hints.')) + '</p>';
    body += '<div class="vd-grouphead"><span>' + esc(L('目标设备', 'Target device')) + '</span><span class="vd-count">' +
      esc(p.devices.length ? L(p.devices.length + ' 台已发现', p.devices.length + ' found') : L('无已发现设备', 'None found')) + '</span></div>';
    body += '<div class="vd-list" role="group" aria-label="' + esc(L('目标设备', 'Target device')) + '">';
    if (p.hintEntry) {
      body += rowButton('hint', p.target === 'hint', ICON.shield, p.hintEntry.label, p.hintEntry.meta, 'hint');
    }
    for (var i = 0; i < p.devices.length; i++) {
      var d = p.devices[i];
      var key = 'device:' + d.id;
      var meta = [d.vidpid || '\u2014', connLabel(d.conn), batteryText(d)].join(' \u00b7 ');
      body += rowButton(key, p.target === key, brandMarkHtml(d), deviceName(d), meta, key);
    }
    body += '</div>';
    if (p.candidates.length) {
      body += '<div class="vd-grouphead"><span>' + esc(L('未识别的 HID 设备', 'Unrecognised HID devices')) + '</span><span class="vd-count">' + p.candidates.length + '</span></div>';
      body += '<div class="vd-list" role="group" aria-label="' + esc(L('未识别的 HID 设备', 'Unrecognised HID devices')) + '">';
      for (var c = 0; c < p.candidates.length; c++) {
        var cand = p.candidates[c];
        var ckey = 'cand:' + c;
        var cmeta = [cand.vidpid || '\u2014', kindLabel(cand.kind)].join(' \u00b7 ');
        body += rowButton(ckey, p.target === ckey, ICON.device, cand.product || L('未知设备', 'Unknown device'), cmeta, ckey);
      }
      body += '</div>';
    }
    if (!p.devices.length && !p.candidates.length && !p.hintEntry) {
      body += '<div class="vd-empty">' + esc(L('当前没有已发现的设备，可直接进行「未识别 / 全部设备」的诊断。', 'No devices are currently listed; run the unrecognised / all-devices diagnostic instead.')) + '</div>';
    }
    body += '<div class="vd-list vd-list-all" role="group" aria-label="' + esc(L('全部设备', 'All devices')) + '">' +
      rowButton('all', p.target === 'all', ICON.wave, L('未识别 / 全部设备', 'Unrecognised / all devices'), L('不锁定具体设备，直接记录当前状态', 'Do not lock a device; record the current state'), 'all') +
      '</div>';
    body += '<div class="vd-connrow"><span class="vd-grouplabel" id="vd-connlabel">' + esc(L('连接方式', 'Connection')) + '</span>' +
      '<div class="vd-caps" role="group" aria-labelledby="vd-connlabel">' +
      [['auto', L('自动', 'Auto')], ['rf', '2.4G'], ['bt', L('蓝牙', 'Bluetooth')], ['usb', L('有线', 'Wired')]].map(function (pair) {
        var on = p.conn === pair[0];
        return '<button type="button" class="vd-cap' + (on ? ' on' : '') + '" data-act="pick-conn" data-conn="' + pair[0] +
          '" data-focus="conn:' + pair[0] + '" aria-pressed="' + (on ? 'true' : 'false') + '">' + esc(pair[1]) + '</button>';
      }).join('') + '</div></div></div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      '<button type="button" class="vd-btn" data-act="close" data-focus="pickclose"' + disabledAttr() + '>' + esc(L('关闭', 'Close')) + '</button>' +
      primaryBtn('pick-start', S.busy ? (S.busyLabel || L('正在开始…', 'Starting\u2026')) : L('开始诊断', 'Start diagnostic'), S.busy) +
      '</div>';
    return { body: body, foot: foot };
  }

  function matchCopy(conn) {
    if (conn === 'rf') {
      return {
        instruction: L('拔下无线接收器，再插回', 'Unplug the wireless receiver, then plug it back in'),
        title: L('重新连接设备', 'Reconnect the device')
      };
    }
    if (conn === 'bt') {
      return {
        instruction: L('断开蓝牙，再重新连接', 'Disconnect Bluetooth, then reconnect'),
        title: L('重新连接设备', 'Reconnect the device')
      };
    }
    if (conn === 'usb') {
      return {
        instruction: L('拔下连接线，再插回', 'Unplug the cable, then plug it back in'),
        title: L('重新连接设备', 'Reconnect the device')
      };
    }
    return {
      instruction: L('断开设备的连接，再重新连接', 'Disconnect the device, then reconnect it'),
      title: L('重新连接设备', 'Reconnect the device')
    };
  }

  function viewMatch() {
    var sel = S.selection || {};
    var copy = matchCopy(sel.conn || 'auto');
    var canAuto = canAutoMatch() && !!S.watch;
    var body = '<div class="vd-view' + animCls() + '">' +
      '<h3 class="vd-h" id="vd-viewtitle">' + esc(copy.title) + '</h3>' +
      '<p class="vd-sub">' + esc(copy.instruction) + '</p>';
    var details = hintDetails(sel.hints).join(' \u00b7 ');
    body += '<div class="vd-target"><span class="vd-target-ic" aria-hidden="true">' + ICON.device + '</span>' +
      '<div class="vd-target-tx"><b>' + esc(sel.label || L('目标设备', 'Target device')) + '</b>' +
      (details ? '<span>' + esc(details) + '</span>' : '') + '</div></div>';
    var waitTitle;
    if (S.watch && S.watch.sawAbsent) waitTitle = L('已检测到断开，等待重新出现…', 'Disconnect seen \u2014 waiting for it to return\u2026');
    else if (canAuto) waitTitle = L('正在等待设备重新连接…', 'Waiting for the device to reconnect\u2026');
    else waitTitle = L('重新连接后继续', 'Continue after reconnecting');
    var waitSub = canAuto
      ? L('检测到重新连接后自动继续；若未自动继续，可跳过此步。', 'Continues automatically when the device returns; if it does not, skip this step.')
      : L('完成后点击「跳过并全面诊断」继续记录当前状态。', 'When done, choose "Skip and run full diagnostics" to record the current state.');
    body += '<div class="vd-wait' + (canAuto ? ' is-live' : '') + '" role="status" aria-live="polite">' +
      '<span class="vd-radar" aria-hidden="true"><i></i></span>' +
      '<b>' + esc(waitTitle) + '</b><span>' + esc(waitSub) + '</span></div></div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      '<button type="button" class="vd-btn" data-act="match-back" data-focus="back"' + disabledAttr() + '>' + esc(L('返回', 'Back')) + '</button>' +
      primaryBtn('match-skip', S.busy ? (S.busyLabel || L('正在开始…', 'Starting\u2026')) : L('跳过并全面诊断', 'Skip and run full diagnostics'), S.busy) +
      '</div>';
    return { body: body, foot: foot };
  }

  function viewNormal() {
    var info = getSessionInfo(S.session);
    var body = '<div class="vd-view' + animCls() + '">' +
      '<h3 class="vd-h" id="vd-viewtitle">' + esc(L('已记录当前状态', 'Current state recorded')) + '</h3>' +
      '<p class="vd-sub">' + esc(L('基线快照已记录。可填写官方驱动显示的电量作为对照，然后继续。', "Baseline captured. Optionally add the vendor app's reading as a reference, then continue.")) + '</p>' +
      statsHtml(info, true) +
      '<div class="vd-refcard">' +
        '<label class="vd-lab" for="vd-ref">' + esc(L('官方驱动电量（可选）', 'Official app battery (optional)')) + '</label>' +
        '<div class="vd-refrow">' +
          '<span class="vd-refin"><input id="vd-ref" data-role="refInput" data-focus="refInput" type="text" inputmode="numeric" maxlength="3" autocomplete="off" spellcheck="false" value="' + esc(S.refInput) + '" aria-label="' + esc(L('官方驱动电量 0 到 100', 'Official battery reading 0 to 100')) + '"' + (S.busy ? ' disabled' : '') + '><i>%</i></span>' +
          '<button type="button" class="vd-btn vd-btn--soft" data-act="ref-record" data-focus="refBtn"' + disabledAttr() + '>' + esc(L('记录', 'Record')) + '</button>' +
        '</div>' +
        '<div class="vd-refmsg' + (S.refErr ? ' err' : (S.refMsg ? ' ok' : '')) + '" role="status" aria-live="polite">' + esc(S.refErr ? S.refErr : S.refMsg) + '</div>' +
      '</div></div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      primaryBtn('normal-next', S.busy ? (S.busyLabel || L('正在记录…', 'Recording\u2026')) : L('下一步', 'Next'), S.busy) +
      '</div>';
    return { body: body, foot: foot };
  }

  function stepCopy(view, conn) {
    if (view === 'Off') {
      return {
        icon: ICON.power,
        title: L('关闭设备电源', 'Turn the device off'),
        sub: L('将设备电源关闭，完成后点击下方按钮。', 'Switch the device off, then confirm below.'),
        hint: L('若设备无法手动关闭，可跳过此步，报告中会标记 skipped。', 'If you cannot power it off, skip this step \u2014 the report records skipped=true.'),
        done: L('已关闭', 'Switched off')
      };
    }
    if (view === 'On') {
      return {
        icon: ICON.power,
        title: L('重新打开并连接设备', 'Turn it back on and reconnect'),
        sub: L('打开设备并重新连接，完成后点击下方按钮。', 'Power the device on and reconnect it, then confirm below.'),
        hint: L('若设备自动连接较慢，可稍等几秒再确认。', 'If reconnection is slow, wait a few seconds before confirming.'),
        done: L('已连接', 'Connected')
      };
    }
    if (view === 'Plug') {
      if (conn === 'usb') {
        return {
          icon: ICON.plug,
          title: L('插回连接线', 'Plug the cable back in'),
          sub: L('把数据线插回设备，完成后点击下方按钮。', 'Reconnect the cable to the device, then confirm below.'),
          hint: L('插好后系统可能需要几秒识别设备。', 'The system may take a few seconds to recognise the device.'),
          done: L('已插回', 'Plugged back in')
        };
      }
      if (conn === 'rf' || conn === 'bt') {
        return {
          icon: ICON.plug,
          title: L('插入充电线', 'Connect the charging cable'),
          sub: L('给设备接上充电线，完成后点击下方按钮。', 'Connect the charging cable to the device, then confirm below.'),
          hint: L('不需要等到电量变化，接好后即可确认。', 'You do not need to wait for the level to change.'),
          done: L('已插入', 'Connected')
        };
      }
      return {
        icon: ICON.plug,
        title: L('插上或拔下连接线', 'Plug in or unplug the cable'),
        sub: L('改变一次设备的供电或连接状态，完成后点击「已切换」。', "Change the device's power or connection once, then choose \"Switched\"."),
        hint: L('连接方式未确定，因此按钮记录为「已切换」。', 'The connection type is unknown, so this is recorded as a state switch.'),
        done: L('已切换', 'Switched')
      };
    }
    if (conn === 'usb') {
      return {
        icon: ICON.unplug,
        title: L('拔下连接线', 'Unplug the cable'),
        sub: L('从设备上拔下数据线，完成后点击下方按钮。', 'Unplug the cable from the device, then confirm below.'),
        hint: L('拔下后可等待几秒再继续。', 'You can wait a few seconds after unplugging.'),
        done: L('已拔掉', 'Unplugged')
      };
    }
    if (conn === 'rf' || conn === 'bt') {
      return {
        icon: ICON.unplug,
        title: L('拔掉充电线', 'Disconnect the charging cable'),
        sub: L('从设备上拔下充电线，完成后点击下方按钮。', 'Remove the charging cable from the device, then confirm below.'),
        hint: L('拔掉后设备应恢复到电池供电。', 'The device should return to battery power after unplugging.'),
        done: L('已拔掉', 'Unplugged')
      };
    }
    return {
      icon: ICON.unplug,
      title: L('恢复原来的连接', 'Restore the original connection'),
      sub: L('把设备恢复到之前的状态，完成后点击「已恢复」。', 'Return the device to its previous state, then choose "Restored".'),
      hint: L('连接方式未确定，因此按钮记录为「已恢复」。', 'The connection type is unknown, so this is recorded as restored.'),
      done: L('已恢复', 'Restored')
    };
  }

  function viewStep() {
    var conn = (S.selection && S.selection.conn) || 'auto';
    var copy = stepCopy(S.view, conn);
    var stepNo = 1 + S.flow.indexOf(S.view) + 1;
    var total = 1 + S.flow.length;
    var body = '<div class="vd-view' + animCls() + '">' +
      '<div class="vd-stephead"><span class="vd-kicker">' + esc(L('步骤 ', 'Step ') + stepNo + ' / ' + total) + '</span></div>' +
      '<div class="vd-art" aria-hidden="true">' + copy.icon + '</div>' +
      '<h3 class="vd-h vd-h-c" id="vd-viewtitle">' + esc(copy.title) + '</h3>' +
      '<p class="vd-sub vd-sub-c">' + esc(copy.sub) + '</p>' +
      '<div class="vd-hint">' + ICON.info + '<span>' + esc(copy.hint) + '</span></div>' +
      '</div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      '<button type="button" class="vd-btn" data-act="step-skip" data-focus="skip"' + disabledAttr() + '>' + esc(L('跳过', 'Skip')) + '</button>' +
      primaryBtn('step-done', S.busy ? (S.busyLabel || L('正在记录…', 'Recording\u2026')) : copy.done, S.busy) +
      '</div>';
    return { body: body, foot: foot };
  }

  function viewExtend() {
    var body = '<div class="vd-view' + animCls() + '">' +
      '<div class="vd-art vd-art-accent" aria-hidden="true">' + ICON.report + '</div>' +
      '<h3 class="vd-h vd-h-c" id="vd-viewtitle">' + esc(L('可以生成报告了', 'Ready to generate the report')) + '</h3>' +
      '<p class="vd-sub vd-sub-c">' + esc(L('点击「生成诊断报告」完成记录并生成最终报告。', 'Choose "Generate diagnostic report" to finish and build the final report.')) + '</p>' +
      '<div class="vd-hint">' + ICON.info + '<span>' + esc(L('正在排查电量不更新？保持 VOV 运行，等待一次电量变化后再生成，报告会记录当前设备状态。', 'Investigating a stale battery reading? Keep VOV running until the level changes once, then generate \u2014 the report records the device state.')) + '</span></div>' +
      '</div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      primaryBtn('extend-generate', S.busy ? L('正在生成报告…', 'Generating report\u2026') : L('生成诊断报告', 'Generate diagnostic report'), S.busy) +
      '</div>';
    return { body: body, foot: foot };
  }

  function viewComplete() {
    var info = getSessionInfo(S.session);
    var title;
    if (S.broad) title = L('全面诊断报告已生成', 'Comprehensive report ready');
    else if (S.skippedAny) title = L('部分诊断报告已生成', 'Partial report ready');
    else title = L('诊断报告已生成', 'Diagnostic report ready');
    var ms = sessionMs(S.session) || Math.max(0, (S.endedAt || Date.now()) - (S.startedAt || Date.now()));
    var metaLine = L('时长 ', 'Duration ') + formatDuration(ms) + ' \u00b7 ' + formatBytes(info.bytes);
    var body = '<div class="vd-view' + animCls() + '">' +
      '<div class="vd-donewrap"><span class="vd-donecircle" aria-hidden="true">' + ICON.bigCheck + '</span></div>' +
      '<h3 class="vd-h vd-h-c" id="vd-viewtitle">' + esc(title) + '</h3>' +
      '<p class="vd-done-meta">' + esc(metaLine) + '</p>' +
      '<p class="vd-done-sub">' + esc(L(info.devices + ' 台设备 \u00b7 ' + info.interfaces + ' 个接口', info.devices + ' devices \u00b7 ' + info.interfaces + ' interfaces')) + '</p>';
    if (info.truncated) {
      body += '<div class="vd-warn">' + ICON.alert + '<span>' + esc(L('采集提前停止，记录不完整（报告已截断）。', 'Collection stopped early \u2014 the report is truncated.')) + '</span></div>';
    }
    if (info.bytes >= 60000) {
      body += '<div class="vd-hint">' + ICON.info + '<span>' + esc(L('报告较大，建议先存到桌面，再以 .txt 附件提交。', 'The report is large; save it to the Desktop and attach the .txt file.')) + '</span></div>';
    }
    body += '<p class="vd-privacy">' + ICON.shield + '<span>' + esc(L('可能包含其他外设信息，分享前请核对。', 'May contain information about other peripherals \u2014 review before sharing.')) + '</span></p>';
    body += '<div class="vd-revealrow"><button type="button" class="vd-linkbtn" data-act="toggle-report" data-focus="toggleReport" aria-expanded="' + (S.showReport ? 'true' : 'false') + '" aria-controls="vd-finalpre">' +
      esc(S.showReport ? L('隐藏报告', 'Hide report') : L('查看报告', 'View report')) + '</button></div>';
    if (S.showReport) {
      body += '<pre class="vd-pre" id="vd-finalpre" tabindex="0" aria-label="' + esc(L('诊断报告', 'Diagnostic report')) + '">' + esc(info.text) + '</pre>';
    }
    body += '</div>';
    var hasDone = !!(S.opts && typeof S.opts.onDone === 'function');
    var primaryLabel;
    if (hasDone) primaryLabel = S.useBusy ? L('正在应用…', 'Applying\u2026') : L('使用这份报告', 'Use this report');
    else primaryLabel = S.copyBusy ? L('正在复制…', 'Copying\u2026') : L('复制完整报告', 'Copy full report');
    var foot = noteHtml() + '<div class="vd-footrow">' +
      '<button type="button" class="vd-btn" data-act="save" data-focus="save"' + (S.saveBusy ? ' disabled' : '') + '>' +
      (S.saveBusy ? '<span class="vd-spin vd-spin-s" aria-hidden="true"></span>' : '') +
      '<span>' + esc(S.saveBusy ? L('保存中…', 'Saving\u2026') : L('存到桌面', 'Save to Desktop')) + '</span></button>' +
      (hasDone ? primaryBtn('use', primaryLabel, S.useBusy) : primaryBtn('copy', primaryLabel, S.copyBusy)) +
      '</div>';
    return { body: body, foot: foot };
  }

  function viewFailed() {
    var canRetry = typeof S.retry === 'function';
    var body = '<div class="vd-view' + animCls() + '">' +
      '<div class="vd-art vd-art-err" aria-hidden="true">' + ICON.alertBig + '</div>' +
      '<h3 class="vd-h vd-h-c" id="vd-viewtitle">' + esc(L('诊断失败', 'Diagnostic failed')) + '</h3>' +
      '<p class="vd-sub vd-sub-c">' + esc(L('请检查连接后重试。', 'Check the connection and try again.')) + '</p>' +
      (S.lastError ? '<div class="vd-errbox" role="alert">' + esc(S.lastError) + '</div>' : '') +
      '</div>';
    var foot = noteHtml() + '<div class="vd-footrow">' +
      (canRetry ? '<button type="button" class="vd-btn" data-act="retry" data-focus="retry">' + esc(L('重试', 'Retry')) + '</button>' : '') +
      '<button type="button" class="vd-btn vd-btn--primary" data-act="close" data-focus="primary">' + esc(L('关闭', 'Close')) + '</button>' +
      '</div>';
    return { body: body, foot: foot };
  }

  function confirmHtml() {
    if (!S.confirmClose) return '';
    return '<div class="vd-confirmlayer">' +
      '<div class="vd-confirm" role="alertdialog" aria-modal="true" aria-labelledby="vd-confirmtitle" aria-describedby="vd-confirmbody" tabindex="-1">' +
      '<h3 id="vd-confirmtitle">' + esc(L('结束诊断？', 'End this diagnostic?')) + '</h3>' +
      '<p id="vd-confirmbody">' + esc(L('诊断正在采集，关闭后本次记录将不会保留。', 'Collection is in progress. If you close now, this recording will be discarded.')) + '</p>' +
      '<div class="vd-confirmbtns">' +
      '<button type="button" class="vd-btn" data-act="confirm-keep" data-focus="confirmKeep">' + esc(L('继续诊断', 'Keep diagnosing')) + '</button>' +
      '<button type="button" class="vd-btn vd-btn--danger" data-act="confirm-close" data-focus="confirmClose">' + esc(L('关闭并放弃', 'Close and discard')) + '</button>' +
      '</div></div></div>';
  }

  function buildView() {
    if (S.view === 'Snapshot') return viewSnapshot();
    if (S.view === 'Pick') return viewPick();
    if (S.view === 'Match') return viewMatch();
    if (S.view === 'Normal') return viewNormal();
    if (S.view === 'Off' || S.view === 'On' || S.view === 'Plug' || S.view === 'Unplug') return viewStep();
    if (S.view === 'Extend') return viewExtend();
    if (S.view === 'Complete') return viewComplete();
    return viewFailed();
  }

  function buildCardInner() {
    var parts = buildView();
    return topHtml() +
      '<div class="vd-main">' + railHtml() +
      '<div class="vd-col"><div class="vd-body" id="vd-body">' + parts.body + '</div>' +
      '<footer class="vd-foot" id="vd-foot">' + parts.foot + '</footer></div></div>' +
      confirmHtml();
  }

  /* ---------- render ---------- */
  var diagScrollRails = [];
  function clearDiagScrollbars() {
    for (var i = 0; i < diagScrollRails.length; i++) {
      var rail = diagScrollRails[i];
      if (rail && rail.parentNode) rail.parentNode.removeChild(rail);
    }
    diagScrollRails = [];
    var stale = document.querySelectorAll('.vovdiag-sb');
    for (var j = 0; j < stale.length; j++) {
      if (stale[j] && stale[j].parentNode) stale[j].parentNode.removeChild(stale[j]);
    }
  }
  function attachDiagScrollbars() {
    clearDiagScrollbars();
    if (!S.root) return;
    var skin = S.root.getAttribute('data-skin');
    if (skin !== 'aurora' && skin !== 'porcelain') return;
    if (!global.VOVScroll || typeof global.VOVScroll.attach !== 'function') return;
    var hosts = S.root.querySelectorAll('.vd-body, .vd-pre');
    for (var i = 0; i < hosts.length; i++) {
      try {
        var rail = global.VOVScroll.attach(hosts[i], skin);
        if (rail) {
          rail.classList.add('vovdiag-sb');
          rail.style.zIndex = '610';
          diagScrollRails.push(rail);
        }
      } catch (error) { /* custom bar is decorative; native fallback stays usable */ }
    }
  }

  function render(focusKey) {
    if (!S.open || !S.root) return;
    var override = focusKey;
    var key = override === undefined ? captureFocusKey() : override;
    var oldBody = S.root.querySelector('.vd-body');
    var oldPre = S.root.querySelector('.vd-pre');
    var bodyScroll = oldBody ? oldBody.scrollTop : 0;
    var preScroll = oldPre ? oldPre.scrollTop : 0;
    var viewChanged = S.view !== S.lastBuiltView;
    S.entering = S.view !== S.lastAnimView;
    var html = buildCardInner();
    var card = S.root.querySelector('.vd-card');
    if (!card) return;
    card.innerHTML = html;
    S.lastAnimView = S.view;
    S.lastBuiltView = S.view;
    if (S.pendingRailStates) { S.lastRailStates = S.pendingRailStates; S.pendingRailStates = null; }
    S.root.setAttribute('data-view', S.view);
    var newBody = S.root.querySelector('.vd-body');
    if (newBody) newBody.scrollTop = viewChanged ? 0 : bodyScroll;
    if (!viewChanged) {
      var newPre = S.root.querySelector('.vd-pre');
      if (newPre && oldPre) newPre.scrollTop = preScroll;
    }
    attachDiagScrollbars();
    restoreFocus(key);
  }

  /* ---------- operations ---------- */
  function loadSnapshot() {
    if (!S.open || !S.root) return;
    var gen = S.gen;
    S.view = 'Snapshot'; S.loading = true; S.snapshot = null; S.busy = false; S.busyLabel = '';
    S.note = null; S.showReport = false; S.lastError = ''; S.retry = null; S.confirmClose = false;
    S.copyBusy = false; S.saveBusy = false;
    S.failedFrom = '';
    render(null);
    var hints = S.hints || null;
    invokeTauri('vov_diag_snapshot', { hints: hints }).then(function (res) {
      if (!isCurrent(gen)) return;
      S.loading = false;
      S.snapshot = res || { sessionId: '', report: '', bytes: 0, interfaces: 0, devices: 0, truncated: false };
      S.note = null;
      render(null);
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.loading = false;
      fail(errText(error), loadSnapshot, 'Snapshot');
    });
  }

  function refreshPickDevices() {
    var before = S.pick.target;
    S.pick.devices = collectDevices();
    S.devSig = devicesSig();
    if (before && before.indexOf('device:') === 0) {
      if (!findPickDevice(before.slice(7))) {
        if (S.pick.devices.length) {
          S.pick.target = 'device:' + S.pick.devices[0].id;
          S.pick.conn = normalizeConn(S.pick.devices[0].conn) || 'auto';
        } else {
          S.pick.target = 'all';
          S.pick.conn = 'auto';
        }
      }
    }
  }

  function enterPick(options) {
    options = options || {};
    S.view = 'Pick'; S.busy = false; S.busyLabel = ''; S.note = null; S.showReport = false;
    S.refErr = ''; S.refMsg = ''; S.lastError = ''; S.retry = null; S.failedFrom = '';
    S.copyBusy = false; S.saveBusy = false; S.useBusy = false; S.confirmClose = false;
    stopWatch();
    S.pick.devices = collectDevices();
    S.pick.candidates = [];
    S.pick.hintEntry = S.hints ? hintEntryFrom(S.hints) : null;
    var deviceBefore = options.target && options.target.indexOf('device:') === 0 ? findPickDevice(options.target.slice(7)) : null;
    if (options.target) {
      S.pick.target = options.target;
      if (options.target === 'hint' && S.hints) S.pick.conn = normalizeConn(S.hints.conn) || 'auto';
      else if (deviceBefore) S.pick.conn = normalizeConn(deviceBefore.conn) || 'auto';
      else if (options.target === 'all') S.pick.conn = 'auto';
    } else if (S.pick.hintEntry) {
      S.pick.target = 'hint';
      S.pick.conn = normalizeConn(S.hints.conn) || 'auto';
    } else if (S.pick.devices.length) {
      S.pick.target = 'device:' + S.pick.devices[0].id;
      S.pick.conn = normalizeConn(S.pick.devices[0].conn) || 'auto';
    } else {
      S.pick.target = 'all';
      S.pick.conn = 'auto';
    }
    if (S.pick.target === 'hint' && !S.pick.hintEntry) S.pick.target = S.pick.devices.length ? 'device:' + S.pick.devices[0].id : 'all';
    if (S.pick.target && S.pick.target.indexOf('device:') === 0 && !findPickDevice(S.pick.target.slice(7))) {
      S.pick.target = S.pick.devices.length ? 'device:' + S.pick.devices[0].id : 'all';
    }
    S.devSig = devicesSig();
    render(null);
    loadCandidates(S.gen);
    scheduleReadyRefresh();
  }

  function scheduleReadyRefresh() {
    var rp = global.RP;
    if (!rp || !rp.ready || typeof rp.ready.then !== 'function') return;
    var gen = S.gen;
    rp.ready.then(function () {
      if (!isCurrent(gen) || S.view !== 'Pick' || S.busy || S.confirmClose) return;
      var hadNone = S.pick.devices.length === 0;
      refreshPickDevices();
      if (hadNone && S.pick.devices.length && S.pick.target === 'all' && !S.pick.hintEntry) {
        S.pick.target = 'device:' + S.pick.devices[0].id;
        S.pick.conn = normalizeConn(S.pick.devices[0].conn) || 'auto';
      }
      render();
      loadCandidates(gen);
    }).catch(function (error) { console.warn('diag: RP ready failed', error); });
  }

  function loadCandidates(gen) {
    var tauri = global.__TAURI__;
    var fn = tauri && tauri.core && tauri.core.invoke;
    if (typeof fn !== 'function') return;
    var pending;
    try { pending = fn('vov_adapt_candidates', {}); } catch (error) { console.warn('diag: candidates unavailable', error); return; }
    Promise.resolve(pending).then(function (list) {
      if (!isCurrent(gen) || !Array.isArray(list)) return;
      var known = {};
      S.pick.devices.forEach(function (d) { if (d.vidpid) known[String(d.vidpid).toLowerCase()] = true; });
      var seen = {};
      var out = [];
      for (var i = 0; i < list.length && out.length < 6; i++) {
        var c = list[i];
        if (!c || !c.vidpid) continue;
        var vid = String(c.vidpid).toLowerCase();
        if (known[vid]) continue;
        var dedupe = vid + '|' + String(c.product || '');
        if (seen[dedupe]) continue;
        seen[dedupe] = true;
        out.push({ vidpid: c.vidpid, product: c.product || '', kind: c.kind || '', known: c.known || [] });
      }
      S.pick.candidates = out;
      if (S.view === 'Pick' && !S.confirmClose) {
        if (S.pick.target && S.pick.target.indexOf('cand:') === 0) {
          var idx = Number(S.pick.target.slice(5));
          if (!out[idx]) S.pick.target = 'all';
        }
        render();
      }
    }).catch(function (error) { console.warn('diag: candidates unavailable', error); });
  }

  function pickTarget(key) {
    if (!key) return;
    S.pick.target = key;
    if (key.indexOf('device:') === 0) {
      var d = findPickDevice(key.slice(7));
      if (d) S.pick.conn = normalizeConn(d.conn) || 'auto';
    } else if (key === 'hint') {
      S.pick.conn = (S.hints && normalizeConn(S.hints.conn)) || 'auto';
    } else if (key === 'all') {
      S.pick.conn = 'auto';
    } else if (key.indexOf('cand:') === 0) {
      var c = S.pick.candidates[Number(key.slice(5))];
      if (c) {
        var knownConn = c.known && c.known[0] && normalizeConn(c.known[0].conn);
        S.pick.conn = knownConn || 'auto';
      }
    }
    render('target:' + key);
  }

  function buildSelectionFromPick() {
    var p = S.pick;
    var target = p.target || 'all';
    var conn = p.conn || 'auto';
    if (target === 'all') {
      return {
        targetKey: 'all', conn: conn, broad: true,
        hints: conn !== 'auto' ? { conn: conn } : null,
        vidpid: '', label: L('未识别 / 全部设备', 'Unrecognised / all devices'), hintLocked: false
      };
    }
    if (target === 'hint') {
      var base = cleanHints(S.hints) || {};
      var h = cleanHints({ brand: base.brand, model: base.model, kind: base.kind, conn: conn !== 'auto' ? conn : undefined });
      return {
        targetKey: 'hint', conn: conn, broad: false, hints: h,
        vidpid: '', label: hintLabel(h) || L('工单指定的设备', 'Device from the ticket'), hintLocked: true
      };
    }
    if (target.indexOf('device:') === 0) {
      var d = findPickDevice(target.slice(7));
      if (!d) return null;
      var name = deviceName(d);
      return {
        targetKey: target, conn: conn, broad: false,
        hints: cleanHints({ brand: d.brand && d.brand !== 'unknown' ? d.brand : '', model: name, kind: d.type || '', conn: conn !== 'auto' ? conn : undefined }),
        vidpid: d.vidpid || '', label: name, hintLocked: false
      };
    }
    if (target.indexOf('cand:') === 0) {
      var c = p.candidates[Number(target.slice(5))];
      if (!c) return null;
      var cname = c.product || c.vidpid || L('未识别的 HID 设备', 'Unrecognised HID device');
      return {
        targetKey: target, conn: conn, broad: false,
        hints: cleanHints({ model: c.product || '', kind: c.kind || '', conn: conn !== 'auto' ? conn : undefined }),
        vidpid: c.vidpid || '', label: cname, hintLocked: false
      };
    }
    return null;
  }

  function selectionFromHints(hints) {
    var h = cleanHints(hints) || {};
    var conn = normalizeConn(h.conn) || 'auto';
    var matched = findDeviceByHints(h);
    var vidpid = matched ? (matched.vidpid || '') : '';
    if (conn === 'auto' && matched) conn = normalizeConn(matched.conn) || 'auto';
    var merged = cleanHints({
      brand: h.brand, model: h.model, kind: h.kind,
      conn: h.conn ? h.conn : (conn !== 'auto' ? conn : undefined)
    });
    return {
      targetKey: 'hint', conn: conn, broad: false, hints: merged, vidpid: vidpid,
      label: hintLabel(merged) || L('工单指定的设备', 'Device from the ticket'), hintLocked: true
    };
  }

  function startFromPick() {
    if (S.busy) return;
    var sel = buildSelectionFromPick();
    if (!sel) return;
    S.selection = sel;
    S.broad = !!sel.broad;
    S.skippedAny = false;
    S.matchedReconnect = false;
    S.refInput = ''; S.refPct = null; S.refMsg = ''; S.refErr = '';
    S.note = null; S.showReport = false; S.lastError = ''; S.retry = null;
    S.flow = flowFor(sel.conn);
    S.startedAt = 0; S.endedAt = 0; S.session = null; S.sessionId = ''; S.active = false;
    if (S.broad) {
      /* Broadcast mode (unrecognised / all devices): record the baseline directly,
         without forcing a disconnect/reconnect dance the user did not ask for. */
      S.view = 'Pick';
      beginSession({ recordReconnect: false, skippedReconnect: false });
    } else {
      enterMatch();
    }
  }

  /* ---------- Match / reconnect watching ---------- */
  function startWatch() {
    S.watch = null;
    if (!canAutoMatch()) return;
    var live = vidpidLiveCount(S.selection.vidpid);
    S.watch = { vidpid: String(S.selection.vidpid).toLowerCase(), sawAbsent: live === 0, matched: false };
  }

  function stopWatch() { S.watch = null; }

  function enterMatch() {
    S.view = 'Match'; S.note = null; S.busy = false; S.busyLabel = ''; S.showReport = false;
    S.matchedReconnect = false; S.lastError = ''; S.retry = null; S.failedFrom = '';
    S.copyBusy = false; S.saveBusy = false; S.useBusy = false; S.confirmClose = false;
    startWatch();
    render(null);
  }

  function backToPick() {
    if (S.busy) return;
    var sel = S.selection;
    var target = sel && sel.targetKey ? sel.targetKey : '';
    stopWatch();
    enterPick({ target: target || (S.pick.target || '') });
  }

  function skipMatch() {
    if (S.busy) return;
    beginSession({ recordReconnect: true, skippedReconnect: true });
  }

  function onReconnectDetected() {
    if (S.view !== 'Match' || S.busy) return;
    if (S.watch) S.watch.matched = true;
    beginSession({ recordReconnect: true, skippedReconnect: false });
  }

  function beginSession(opt) {
    opt = opt || {};
    if (S.busy) return;
    cleanupActiveSession();
    S.busy = true; S.busyLabel = L('正在开始记录…', 'Starting recording\u2026'); S.note = null;
    var gen = S.gen;
    var hints = (S.selection && S.selection.hints) || null;
    render(S.view === 'Match' ? 'primary' : null);
    invokeTauri('vov_diag_begin', { hints: hints }).then(function (res) {
      if (!isCurrent(gen)) {
        if (res && res.sessionId) invokeTauri('vov_diag_cancel', { sessionId: res.sessionId }).catch(function () { /* closed while beginning */ });
        return;
      }
      S.session = res || null;
      S.sessionId = res && res.sessionId ? String(res.sessionId) : '';
      S.active = !!S.sessionId;
      if (opt.recordReconnect) {
        return invokeTauri('vov_diag_stage', {
          sessionId: S.sessionId, stage: 'reconnected', skipped: !!opt.skippedReconnect, refPct: null
        }).then(function (after) {
          if (!isCurrent(gen)) return;
          S.session = after || S.session;
          finishBegin(opt);
        });
      }
      finishBegin(opt);
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.busy = false; S.busyLabel = '';
      var from = S.view === 'Match' ? 'Match' : (S.view === 'Pick' ? 'Pick' : S.view);
      fail(errText(error), function () { beginSession(opt); }, from);
    });
  }

  function finishBegin(opt) {
    S.busy = false; S.busyLabel = '';
    S.startedAt = Date.now();
    S.stepIndex = 0;
    S.skippedAny = !!(opt.recordReconnect && opt.skippedReconnect);
    S.matchedReconnect = !!(opt.recordReconnect && !opt.skippedReconnect);
    S.note = null; S.showReport = false; S.lastError = ''; S.retry = null; S.failedFrom = '';
    stopWatch();
    S.view = 'Normal';
    render(null);
  }

  /* ---------- Normal ---------- */
  function recordReference() {
    if (S.busy) return;
    var raw = String(S.refInput == null ? '' : S.refInput).trim();
    var n = /^\d{1,3}$/.test(raw) ? parseInt(raw, 10) : NaN;
    if (!isFinite(n) || n < 0 || n > 100) {
      S.refErr = L('请输入 0–100', 'Enter a value from 0 to 100');
      S.refMsg = '';
      render('refInput');
      return;
    }
    var gen = S.gen;
    S.busy = true; S.busyLabel = L('正在记录…', 'Recording\u2026'); S.refErr = ''; S.refMsg = ''; S.note = null;
    render('refInput');
    invokeTauri('vov_diag_stage', { sessionId: S.sessionId, stage: 'baseline', skipped: false, refPct: n }).then(function (res) {
      if (!isCurrent(gen)) return;
      S.session = res || S.session;
      S.busy = false; S.busyLabel = '';
      S.refPct = n; S.refInput = String(n);
      S.refMsg = L('已记录 ' + n + '%', 'Recorded ' + n + '%');
      S.refErr = '';
      render('refInput');
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.busy = false; S.busyLabel = '';
      fail(errText(error), function () { recordReference(); }, 'Normal');
    });
  }

  function goNextFromNormal() {
    if (S.busy) return;
    S.refErr = ''; S.note = null; S.showReport = false;
    S.stepIndex = 0;
    S.view = S.flow[0] || 'Extend';
    render(null);
  }

  /* ---------- stages ---------- */
  function completeStep(skipped) {
    runStage(S.view, skipped);
  }

  function runStage(viewName, skipped) {
    var stage = STAGE_OF[viewName];
    if (!stage || S.busy) return;
    var gen = S.gen;
    var currentView = viewName;
    S.busy = true;
    S.busyLabel = skipped ? L('正在跳过…', 'Skipping\u2026') : L('正在记录…', 'Recording\u2026');
    S.note = null; S.showReport = false;
    if (S.view !== currentView) S.view = currentView;
    render(S.view === viewName ? 'primary' : null);
    invokeTauri('vov_diag_stage', { sessionId: S.sessionId, stage: stage, skipped: !!skipped, refPct: null }).then(function (res) {
      if (!isCurrent(gen)) return;
      S.session = res || S.session;
      S.busy = false; S.busyLabel = '';
      if (skipped) S.skippedAny = true;
      S.stepIndex = Math.min(S.flow.length, S.stepIndex + 1);
      var nextName = S.flow[S.stepIndex];
      S.view = nextName === 'Extend' || !nextName ? 'Extend' : nextName;
      render(null);
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.busy = false; S.busyLabel = '';
      fail(errText(error), function () { runStage(currentView, skipped); }, currentView);
    });
  }

  function finishReport() {
    if (S.busy) return;
    var gen = S.gen;
    var sid = S.sessionId || '';
    S.busy = true; S.busyLabel = L('正在生成报告…', 'Generating report\u2026');
    S.note = null; S.showReport = false; S.refErr = ''; S.refMsg = '';
    if (S.view === 'Extend') render('primary'); else render(null);
    // vov_diag_finish records the single finish stage and closes the session.
    invokeTauri('vov_diag_finish', { sessionId: sid }).then(function (final) {
      if (!isCurrent(gen)) return;
      S.session = final || S.session;
      S.active = false; S.sessionId = '';
      S.busy = false; S.busyLabel = '';
      S.endedAt = Date.now();
      S.showReport = false; S.note = null; S.lastError = ''; S.retry = null; S.failedFrom = '';
      S.copyBusy = false; S.saveBusy = false; S.useBusy = false;
      S.view = 'Complete';
      render(null);
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.busy = false; S.busyLabel = '';
      fail(errText(error), finishReport, 'Extend');
    });
  }

  /* ---------- report actions ---------- */
  function sourceSession() {
    return S.view === 'Snapshot' ? S.snapshot : S.session;
  }

  function copyCurrentReport() {
    var isSnap = S.view === 'Snapshot';
    var info = getSessionInfo(sourceSession());
    if (!info.text) return;
    var gen = S.gen;
    var focusKey = captureFocusKey() || (isSnap ? 'copy' : 'primary');
    S.copyBusy = true; S.note = null;
    render(focusKey);
    copyText(info.text).then(function () {
      if (!isCurrent(gen)) return;
      S.copyBusy = false;
      S.note = { kind: 'ok', text: isSnap ? L('已复制快照', 'Snapshot copied') : L('已复制完整报告', 'Full report copied') };
      render(focusKey);
    }).catch(function () {
      if (!isCurrent(gen)) return;
      S.copyBusy = false;
      S.showReport = true;
      S.note = {
        kind: 'err',
        text: isSnap
          ? L('自动复制失败，已展开报告，请手动全选复制。', 'Automatic copy failed \u2014 select the expanded report and copy it manually.')
          : L('自动复制失败，已展开报告全文，请按 Ctrl+C 复制。', 'Automatic copy failed \u2014 the full report is expanded; press Ctrl+C to copy it.')
      };
      render(focusKey);
      selectReportPre(isSnap ? 'vd-snapshotpre' : 'vd-finalpre');
    });
  }

  function saveCurrentReport() {
    if (S.saveBusy) return;
    var info = getSessionInfo(sourceSession());
    if (!info.text) return;
    var gen = S.gen;
    var focusKey = captureFocusKey() || 'save';
    S.saveBusy = true; S.note = null;
    render(focusKey);
    invokeTauri('vov_diag_save', { text: info.text, fileName: fileNameNow() }).then(function (path) {
      if (!isCurrent(gen)) return;
      S.saveBusy = false;
      var full = String(path == null ? '' : path);
      var base = full.split(/[\\/]/).pop() || full;
      S.note = { kind: 'ok', text: L('已保存到桌面：', 'Saved to Desktop: ') + base, title: full };
      render(focusKey);
    }).catch(function (error) {
      if (!isCurrent(gen)) return;
      S.saveBusy = false;
      S.note = { kind: 'err', text: L('保存失败：', 'Save failed: ') + errText(error) };
      render(focusKey);
    });
  }

  function useReport() {
    if (S.useBusy) return;
    if (!S.opts || typeof S.opts.onDone !== 'function') return;
    var info = getSessionInfo(S.session);
    if (!info.text) return;
    var gen = S.gen;
    var onDone = S.opts.onDone;
    var focusKey = captureFocusKey() || 'primary';
    S.useBusy = true; S.note = null;
    render('primary');
    var result;
    try { result = onDone(info); } catch (error) { handleUseError(error, gen, focusKey); return; }
    Promise.resolve(result).then(function () {
      if (!isCurrent(gen)) return;
      S.delivered = true;
      S.useBusy = false;
      forceClose(false);
    }).catch(function (error) { handleUseError(error, gen, focusKey); });
  }

  function handleUseError(error, gen, focusKey) {
    if (!isCurrent(gen)) return;
    S.useBusy = false;
    S.note = { kind: 'err', text: L('无法使用这份报告：', 'Could not use this report: ') + errText(error) };
    render(focusKey);
  }

  function fail(message, retryFn, fromView) {
    S.lastError = message || L('未知错误', 'Unknown error');
    S.retry = typeof retryFn === 'function' ? retryFn : null;
    S.failedFrom = fromView || S.view;
    S.view = 'Failed';
    S.busy = false; S.busyLabel = ''; S.loading = false; S.confirmClose = false; S.note = null;
    S.copyBusy = false; S.saveBusy = false; S.useBusy = false;
    render(null);
  }

  function retryAction() {
    var fn = S.retry;
    var from = S.failedFrom;
    S.retry = null; S.lastError = ''; S.note = null; S.confirmClose = false;
    if (typeof fn !== 'function') {
      if (S.selection && !S.sessionId && from === 'Match') enterMatch();
      else enterPick({});
      return;
    }
    if (from) S.view = from;
    fn();
  }

  /* ---------- session cleanup / close ---------- */
  function cleanupActiveSession() {
    var id = S.sessionId;
    if (S.active && id) {
      invokeTauri('vov_diag_cancel', { sessionId: id }).catch(function (error) { console.warn('diag: cancel failed', error); });
    }
    S.active = false;
    S.sessionId = '';
  }

  function inCollection() {
    if (!S.active || !S.sessionId) return false;
    return ['Normal', 'Off', 'On', 'Plug', 'Unplug', 'Extend'].indexOf(S.view) >= 0;
  }

  function requestClose() {
    if (!S.open) return;
    if (inCollection()) {
      S.focusBeforeConfirm = captureFocusKey() || 'close';
      S.confirmClose = true;
      render('confirmKeep');
      return;
    }
    forceClose(true);
  }

  function forceClose(notifyCancel) {
    if (!S.open) return;
    var opts = S.opts || {};
    var delivered = !!S.delivered;
    var failedClose = S.view === 'Failed';
    var failedError = S.lastError;
    S.gen += 1;
    S.confirmClose = false;
    cleanupActiveSession();
    stopWatch();
    clearDiagScrollbars();
    if (S.rpUnsub) { try { S.rpUnsub(); } catch (error) { /* already unsubscribed */ } S.rpUnsub = null; }
    if (S.onKeydown) {
      try { doc.removeEventListener('keydown', S.onKeydown, true); } catch (error) { /* document gone */ }
      S.onKeydown = null;
    }
    var ownedRoot = S.root;
    if (ownedRoot) {
      ownedRoot.removeEventListener('click', onClick);
      ownedRoot.removeEventListener('input', onInput);
    }
    (S.inert || []).forEach(function (item) {
      try {
        if (item.had) item.el.setAttribute('inert', item.value == null ? '' : item.value);
        else item.el.removeAttribute('inert');
      } catch (error) { /* element may have been replaced while the overlay was open */ }
    });
    S.inert = [];
    if (ownedRoot && ownedRoot.parentNode) ownedRoot.parentNode.removeChild(ownedRoot);
    var card = S.card;
    S.root = null; S.card = null;
    var last = S.lastFocus;
    S.lastFocus = null;
    S.open = false;
    S.view = 'Snapshot'; S.loading = false; S.busy = false; S.useBusy = false; S.copyBusy = false; S.saveBusy = false;
    if (card) { try { card.innerHTML = ''; } catch (error) { /* detached */ } }
    if (last && doc.contains(last) && typeof last.focus === 'function') {
      try { last.focus({ preventScroll: true }); } catch (error) { try { last.focus(); } catch (e2) { /* focus target gone */ } }
    }
    if (notifyCancel && !delivered && typeof opts.onCancel === 'function') {
      try {
        /* A close from the Failed surface is a failed run, not a plain cancel:
           ticket callers keep their previous report and may show their own
           notice. Ordinary cancellation keeps the no-argument contract. */
        var res = failedClose ? opts.onCancel({ reason: 'failed', error: failedError }) : opts.onCancel();
        if (res && typeof res.catch === 'function') res.catch(function (error) { console.warn('diag: onCancel failed', error); });
      } catch (error) { console.warn('diag: onCancel failed', error); }
    }
  }

  /* ---------- events ---------- */
  function onInput(ev) {
    var t = ev.target;
    if (!t || !t.getAttribute || t.getAttribute('data-role') !== 'refInput') return;
    var cleaned = String(t.value == null ? '' : t.value).replace(/[^\d]/g, '').slice(0, 3);
    S.refInput = cleaned;
    if (t.value !== cleaned) t.value = cleaned;
  }

  function onClick(ev) {
    if (!S.open || !S.root) return;
    // Keep every click in the overlay away from the settings page's document-level
    // [data-act] delegate, whose "close" action would close the whole settings window.
    ev.stopPropagation();
    if (ev.target === S.root) return; // blank backdrop click must not close the diagnostics dialog
    var t = ev.target && ev.target.closest ? ev.target.closest('[data-act]') : null;
    if (!t || !S.root.contains(t) || t.disabled) return;
    var act = t.getAttribute('data-act');
    if (act === 'close') { requestClose(); return; }
    if (act === 'backdrop') { requestClose(); return; }
    if (act === 'confirm-keep') { S.confirmClose = false; render(S.focusBeforeConfirm || 'close'); return; }
    if (act === 'confirm-close') { forceClose(true); return; }
    if (act === 'snapshot-copy' || act === 'copy') { copyCurrentReport(); return; }
    if (act === 'save') { saveCurrentReport(); return; }
    if (act === 'start-guided') { enterPick({}); return; }
    if (act === 'pick-target') { pickTarget(t.getAttribute('data-target')); return; }
    if (act === 'pick-conn') {
      S.pick.conn = t.getAttribute('data-conn') || 'auto';
      render('conn:' + S.pick.conn);
      return;
    }
    if (act === 'pick-start') { startFromPick(); return; }
    if (act === 'match-back') { backToPick(); return; }
    if (act === 'match-skip') { skipMatch(); return; }
    if (act === 'ref-record') { recordReference(); return; }
    if (act === 'normal-next') { goNextFromNormal(); return; }
    if (act === 'step-done') { completeStep(false); return; }
    if (act === 'step-skip') { completeStep(true); return; }
    if (act === 'extend-generate') { finishReport(); return; }
    if (act === 'toggle-report') { S.showReport = !S.showReport; render('toggleReport'); return; }
    if (act === 'use') { useReport(); return; }
    if (act === 'retry') { retryAction(); return; }
  }

  function onDocKeydown(ev) {
    if (!S.open) return;
    var key = ev.key;
    if (key === 'Escape' || key === 'Esc') {
      ev.preventDefault();
      ev.stopPropagation();
      if (typeof ev.stopImmediatePropagation === 'function') ev.stopImmediatePropagation();
      if (S.confirmClose) {
        S.confirmClose = false;
        render(S.focusBeforeConfirm || 'close');
      } else {
        requestClose();
      }
      return;
    }
    if (key === 'Tab') {
      var scope = S.confirmClose ? S.root.querySelector('.vd-confirm') : S.root.querySelector('.vd-card');
      if (scope) {
        ev.preventDefault();
        ev.stopPropagation();
        if (typeof ev.stopImmediatePropagation === 'function') ev.stopImmediatePropagation();
        moveFocusTab(!!ev.shiftKey, scope);
      }
      return;
    }
    if (key === 'Enter' && ev.target && ev.target.getAttribute && ev.target.getAttribute('data-role') === 'refInput') {
      ev.preventDefault();
      ev.stopPropagation();
      if (typeof ev.stopImmediatePropagation === 'function') ev.stopImmediatePropagation();
      recordReference();
    }
  }

  function handleRpUpdate() {
    if (!S.open) return;
    var lang = isEn() ? 'en' : 'zh';
    var langChanged = lang !== S.lang;
    if (langChanged) S.lang = lang;
    if (S.view === 'Match' && S.watch && !S.busy && !S.confirmClose) {
      var live = vidpidLiveCount(S.watch.vidpid);
      if (live === 0) {
        if (!S.watch.sawAbsent) {
          S.watch.sawAbsent = true;
          render();
        }
      } else if (S.watch.sawAbsent && !S.watch.matched) {
        S.watch.matched = true;
        onReconnectDetected();
        return;
      }
    }
    var sig = devicesSig();
    var changed = sig !== S.devSig;
    if (changed) {
      S.devSig = sig;
      if (S.view === 'Pick' && !S.busy && !S.confirmClose) {
        refreshPickDevices();
        render();
        return;
      }
    }
    if (langChanged && !S.confirmClose) render();
  }

  /* ---------- open ---------- */
  function open(optsArg) {
    optsArg = optsArg || {};
    if (S.open) forceClose(true);
    if (!doc || !doc.body) return;
    S.gen += 1;
    var gen = S.gen;
    var opts = {
      hints: cleanHints(optsArg.hints),
      mode: optsArg.mode === 'guided' ? 'guided' : 'snapshot',
      onDone: typeof optsArg.onDone === 'function' ? optsArg.onDone : null,
      onCancel: typeof optsArg.onCancel === 'function' ? optsArg.onCancel : null
    };
    S.opts = opts;
    S.hints = opts.hints;
    S.lang = isEn() ? 'en' : 'zh';
    S.delivered = false;
    S.lastFocus = doc.activeElement;
    S.lastAnimView = null;
    S.lastBuiltView = null;
    S.lastRailStates = null;
    S.pendingRailStates = null;
    S.entering = false;
    S.loading = false; S.busy = false; S.busyLabel = ''; S.note = null;
    S.lastError = ''; S.retry = null; S.failedFrom = '';
    S.snapshot = null; S.session = null; S.sessionId = ''; S.active = false;
    S.startedAt = 0; S.endedAt = 0;
    S.refInput = ''; S.refPct = null; S.refMsg = ''; S.refErr = '';
    S.skippedAny = false; S.broad = false; S.matchedReconnect = false;
    S.watch = null; S.confirmClose = false; S.focusBeforeConfirm = null;
    S.showReport = false; S.saveBusy = false; S.useBusy = false; S.copyBusy = false;
    S.selection = null; S.stepIndex = 0;
    S.flow = ['Off', 'On', 'Plug', 'Unplug', 'Extend'];
    S.pick = { target: 'all', conn: 'auto', devices: [], candidates: [], hintEntry: null };
    S.devSig = '';
    S.rpUnsub = null;
    S.onKeydown = null;
    S.inert = [];

    var root = doc.createElement('div');
    root.id = 'vov-diag-overlay';
    root.className = 'vovdiag';
    var skin = (doc.body && doc.body.getAttribute('data-skin')) || '';
    if (!/^(void|aurora|porcelain)$/.test(skin)) {
      var sm = /settings-(void|aurora|porcelain)\.html/i.exec((global.location && global.location.pathname) || '');
      skin = sm ? sm[1].toLowerCase() : 'void';
    }
    root.setAttribute('data-skin', skin);
    root.setAttribute('data-view', 'Snapshot');
    root.innerHTML = '<section class="vd-card" role="dialog" aria-modal="true" aria-labelledby="vd-title" tabindex="-1"></section>';
    S.root = root;
    S.card = root.querySelector('.vd-card');

    /* Everything already in body becomes inert while the modal is on top; the
       previous attribute is restored verbatim on close so a lower layer (for
       example the ticket sheet that opened diagnostics) is left as it was. */
    var inertItems = [];
    for (var i = 0; i < doc.body.children.length; i++) {
      var child = doc.body.children[i];
      if (!child || child === root) continue;
      inertItems.push({ el: child, had: child.hasAttribute('inert'), value: child.getAttribute('inert') });
      try { child.setAttribute('inert', ''); } catch (error) { /* non-element or unsupported inert */ }
    }
    S.inert = inertItems;
    doc.body.appendChild(root);

    S.onKeydown = onDocKeydown;
    doc.addEventListener('keydown', S.onKeydown, true);
    root.addEventListener('click', onClick);
    root.addEventListener('input', onInput);
    if (global.RP && typeof global.RP.on === 'function') {
      try { S.rpUnsub = global.RP.on(handleRpUpdate); } catch (error) { console.warn('diag: RP subscribe failed', error); }
    }
    S.open = true;

    var guided = opts.mode === 'guided' || typeof opts.onDone === 'function';
    if (guided) {
      if (S.hints) {
        S.selection = selectionFromHints(S.hints);
        S.broad = false;
        S.skippedAny = false;
        S.flow = flowFor(S.selection.conn);
        enterMatch();
      } else {
        enterPick({});
      }
    } else {
      loadSnapshot();
    }
    try { global.VOVHelp = global.VOVHelp || {}; } catch (error) { /* window may be frozen in tests */ }
  }

  function close() {
    forceClose(true);
  }

  function isOpen() {
    return !!(S.open && S.root);
  }

  /* Expose only the contract surface plus the read-only isOpen() that sibling
     overlays use to give Esc priority to whoever is on top. */
  try {
    global.VOVHelp = global.VOVHelp || {};
    global.VOVHelp.diag = { open: open, close: close, isOpen: isOpen };
  } catch (error) { console.warn('diag: cannot register VOVHelp.diag', error); }
})(window);
