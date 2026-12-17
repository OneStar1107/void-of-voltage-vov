/* ==========================================================================
   VOV · SETTINGS · PORCELAIN — eight pages, one printed document.
   Every number comes from RP; every control writes a real preference; every
   capability that is not wired yet says so in the row instead of pretending.
   Classic script, no modules, one IIFE, nothing leaks but window.VOVSettings.
   ========================================================================== */
(function () {
  'use strict';

  /* ---------------- static maps ---------------- */
  var SECTIONS = [
    ['devices', 'navDevices', '01', 'DEVICES'],
    ['look', 'navLook', '02', 'APPEARANCE'],
    ['widget', 'navWidget', '03', 'WIDGETS'],
    ['alert', 'navAlert', '04', 'ALERTS'],
    ['read', 'navRead', '05', 'READING'],
    ['general', 'navGeneral', '06', 'GENERAL'],
    ['stats', 'navStats', '07', 'HISTORY'],
    ['about', 'navAbout', '08', 'ABOUT']
  ];
  var FORMS = [['chip', 'formChip'], ['capsule', 'formCapsule'], ['ring', 'formRing'], ['dial', 'formDial']];
  var WFORM = { multi: 'wMulti', ring: 'wRing', squircle: 'wSquircle', capsule: 'wCapsule', battery: 'wBattery', digits: 'wDigits' };
  var SKINCOL = { void: ['#0A0A0C', '#FF002C'], aurora: ['#F5F5F7', '#1D1D1F'], porcelain: ['#FAFAF8', '#141414'] };
  var NUMKEYS = { threshold: 1, refreshMin: 1 };

  var TI = {
    mouse: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><rect x="7" y="3" width="10" height="18" rx="5"/><path d="M12 3v6"/></svg>',
    keyboard: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><rect x="2.5" y="7" width="19" height="10" rx="2"/><path d="M6 10h1M10 10h1M14 10h1M18 10h1M7 14h10"/></svg>',
    headset: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="2.5" y="13" width="4" height="7" rx="2"/><rect x="17.5" y="13" width="4" height="7" rx="2"/></svg>',
    gamepad: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><path d="M6 8h12a4 4 0 0 1 4 4.4l-.6 4A3 3 0 0 1 16 19l-2-2h-4l-2 2a3 3 0 0 1-5.4-2.6l-.6-4A4 4 0 0 1 6 8Z"/><path d="M8 12v2M7 13h2M16 12.4h.01M18 14.4h.01"/></svg>',
    receiver: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true"><rect x="3" y="10" width="18" height="8" rx="2"/><path d="M8 6c1-1.3 2.6-2 4-2s3 .7 4 2"/><path d="M10 8.5c.6-.6 1.2-.9 2-.9s1.4.3 2 .9"/></svg>'
  };
  var PET_SVG = {
    slime: '<path d="M9 37c0-14 6.7-24 15-24s15 10 15 24"/><path d="M8 37h32"/><circle cx="19" cy="27" r="1.3" fill="currentColor" stroke="none"/><circle cx="29" cy="27" r="1.3" fill="currentColor" stroke="none"/><path d="M20.5 32c1.8 1.6 5.2 1.6 7 0"/><path d="M14.5 20.5c1.8-3 4.6-4.7 7.6-5"/>',
    ghost: '<path d="M12 38V20a12 12 0 0 1 24 0v18l-3-2-3 2-3-2-3 2-3-2-3 2-3-2-3 2Z"/><circle cx="19" cy="22" r="1.4" fill="currentColor" stroke="none"/><circle cx="29" cy="22" r="1.4" fill="currentColor" stroke="none"/><path d="M22 27c1.2 1 2.8 1 4 0"/>',
    cat: '<path d="M13 24 14.5 12l7 4.6a13.5 13.5 0 0 1 5 0l7-4.6L35 24a11 11 0 1 1-22 0Z"/><circle cx="19" cy="25" r="1.3" fill="currentColor" stroke="none"/><circle cx="29" cy="25" r="1.3" fill="currentColor" stroke="none"/><path d="M24 28.5v2.6"/><path d="M21.7 31.4c1.4 1.4 3.2 1.4 4.6 0"/><path d="M11.5 28h5M11.5 31h5M31.5 28h5M31.5 31h5"/>',
    robot: '<rect x="12" y="16" width="24" height="22" rx="3"/><path d="M24 16v-5M21 11h6"/><circle cx="19" cy="25" r="1.6" fill="currentColor" stroke="none"/><circle cx="29" cy="25" r="1.6" fill="currentColor" stroke="none"/><path d="M20 31h8"/><path d="M8 24v6M40 24v6"/>'
  };

  /* ---------------- state that must survive a re-render ---------------- */
  var ui = {
    boot: false, fatal: false, renaming: null, renameDraft: '', statsDays: 7, statsDev: null,
    metrics: null, metricsState: 0, metricsBusy: false, metricsSettled: false, resetArmed: false, focusKey: null, cur: 'devices',
    // vov_taskbar_metrics: the one width/side/theme the real band lays its slots
    // out in. null until it answers; the plate then draws an em dash instead of a
    // guessed row (the old 543 default was the source of the drift).
    bandMetrics: null,
    bandMetricsError: false,
    // The persistent live-widget iframe and the config it last drew, and the
    // same for the six specimen frames (the pinned form is not part of the key).
    wframeKey: '',
    wcardKey: ''
  };
  var MSG = {};
  var ruleSeen = {};
  var ALERTS = { data: {}, load: {}, busy: {}, err: {}, pending: 0 };
  var LOW = { draft: {}, busy: {}, msg: {} };
  var ALERTUI = { open: {} };
  var HIST = { id: null, points: null, loading: false, error: '', seq: 0 };

  function invokeRaw(command, args) {
    var t = window.__TAURI__;
    if (!t || !t.core || typeof t.core.invoke !== 'function') {
      return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
    }
    return t.core.invoke(command, args || {});
  }
  function lowOverride(dev) {
    var map = (RP.prefs && RP.prefs.lowThresholds) || {};
    return dev && Object.prototype.hasOwnProperty.call(map, dev.id) ? Number(map[dev.id]) : null;
  }
  function globalThreshold() {
    var n = Number((RP.prefs || {}).threshold);
    return isFinite(n) ? n : 20;
  }
  function lowInputOf(id) {
    var list = document.querySelectorAll('[data-low-input]');
    for (var i = 0; i < list.length; i++) if (list[i].getAttribute('data-low-input') === id) return list[i];
    return null;
  }
  function alertStatusText(st) {
    if (!st) return '';
    if (st.mutedUntilCharge) return L('已静音，充电后恢复', 'Muted until charging');
    var until = Number(st.snoozeUntil || 0);
    if (until > Date.now()) return L('稍后提醒至 ' + RP.time(until), 'Snoozed until ' + RP.time(until));
    return '';
  }
  function ensureAlertActions() {
    RP.devices.forEach(function (d) {
      var id = d.id;
      if (ALERTS.load[id] || Object.prototype.hasOwnProperty.call(ALERTS.data, id)) return;
      ALERTS.load[id] = true;
      ALERTS.pending += 1;
      invokeRaw('vov_alert_actions', { deviceId: id }).then(function (st) {
        delete ALERTS.load[id];
        ALERTS.data[id] = st || {};
        ALERTS.pending = Math.max(0, ALERTS.pending - 1);
        if (!ALERTS.pending) render();
      }, function () {
        delete ALERTS.load[id];
        ALERTS.data[id] = {};
        ALERTS.pending = Math.max(0, ALERTS.pending - 1);
        if (!ALERTS.pending) render();
      });
    });
  }
  function alertAction(id, kind) {
    var command = kind === 'snooze' ? 'vov_alert_snooze' : kind === 'mute' ? 'vov_alert_mute' : 'vov_alert_clear';
    var args = kind === 'snooze' ? { deviceId: id, minutes: 30 } : { deviceId: id };
    ALERTS.busy[id] = true;
    delete ALERTS.err[id];
    render();
    invokeRaw(command, args).then(function () {
      return invokeRaw('vov_alert_actions', { deviceId: id });
    }).then(function (st) {
      ALERTS.busy[id] = false;
      ALERTS.data[id] = st || {};
      render();
    }).catch(function (e) {
      ALERTS.busy[id] = false;
      ALERTS.err[id] = L('提醒操作失败：', 'Alert action failed: ') + errText(e);
      render();
    });
  }
  function lowSave(id) {
    var input = lowInputOf(id);
    var raw = String(input ? input.value : (LOW.draft[id] || '')).trim();
    var value = Number(raw);
    if (!raw || !Number.isInteger(value) || value < 5 || value > 50) {
      LOW.msg[id] = { text: L('请输入 5–50 的整数', 'Enter a whole number from 5 to 50'), kind: 'err' };
      render();
      return;
    }
    LOW.busy[id] = true;
    delete LOW.msg[id];
    render();
    invokeRaw('vov_set_low_threshold', { deviceId: id, threshold: value }).then(function () {
      LOW.busy[id] = false;
      delete LOW.draft[id];
      LOW.msg[id] = { text: L('已保存', 'Saved'), kind: 'ok' };
      return RP.reload ? RP.reload() : null;
    }).then(function () { render(); }).catch(function (e) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('保存失败：', 'Save failed: ') + errText(e), kind: 'err' };
      render();
    });
  }
  function lowClear(id) {
    LOW.busy[id] = true;
    delete LOW.msg[id];
    render();
    invokeRaw('vov_set_low_threshold', { deviceId: id, threshold: null }).then(function () {
      LOW.busy[id] = false;
      delete LOW.draft[id];
      LOW.msg[id] = { text: L('已恢复全局默认值', 'Restored to the global default'), kind: 'ok' };
      return RP.reload ? RP.reload() : null;
    }).then(function () { render(); }).catch(function (e) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('恢复失败：', 'Restore failed: ') + errText(e), kind: 'err' };
      render();
    });
  }
  function alertToggle(id) {
    if (LOW.busy[id] || ALERTS.busy[id]) return;
    var open = !!ALERTUI.open[id] || !!LOW.msg[id] || !!ALERTS.err[id];
    if (open) {
      delete ALERTUI.open[id];
      delete LOW.msg[id];
      delete ALERTS.err[id];
    } else {
      ALERTUI.open[id] = true;
    }
    render();
  }
  function loadHistory48(id, force) {
    if (!id) {
      HIST.id = null; HIST.points = null; HIST.loading = false; HIST.error = ''; HIST.seq += 1;
      return;
    }
    if (!force && HIST.id === id && (HIST.loading || HIST.points !== null || HIST.error)) return;
    var keep = force && HIST.id === id ? HIST.points : null;
    HIST.id = id; HIST.points = keep; HIST.loading = true; HIST.error = ''; HIST.seq += 1;
    var seq = HIST.seq;
    invokeRaw('vov_history48', { deviceId: id }).then(function (rows) {
      if (seq !== HIST.seq) return;
      HIST.loading = false;
      HIST.points = Array.isArray(rows) ? rows : [];
      render();
    }).catch(function (e) {
      if (seq !== HIST.seq) return;
      HIST.loading = false;
      HIST.error = errText(e);
      render();
    });
  }
  function history48Stamp(ts) {
    var d = new Date(ts);
    function pad(v) { return (v < 10 ? '0' : '') + v; }
    return (d.getMonth() + 1) + '/' + d.getDate() + ' ' + pad(d.getHours()) + ':' + pad(d.getMinutes());
  }
  function history48Svg(rawPoints, threshold) {
    var bucket = 5 * 60 * 1000;
    var points = [];
    (rawPoints || []).forEach(function (p) {
      if (!p || !isFinite(Number(p.t)) || !isFinite(Number(p.last))) return;
      var last = Math.max(0, Math.min(100, Number(p.last)));
      var min = isFinite(Number(p.min)) ? Number(p.min) : last;
      var max = isFinite(Number(p.max)) ? Number(p.max) : last;
      points.push({ t: Number(p.t), min: Math.max(0, Math.min(100, Math.min(min, last))), max: Math.max(0, Math.min(100, Math.max(max, last))), last: last, samples: Number(p.samples) || 0 });
    });
    points.sort(function (a, b) { return a.t - b.t; });
    if (!points.length) return '';
    var latest = points[points.length - 1];
    var end = Math.max(Date.now(), latest.t + bucket);
    var start = end - 48 * 3600 * 1000;
    if (latest.t < start) { end = latest.t + bucket; start = end - 48 * 3600 * 1000; }
    if (points[0].t < start) { start = points[0].t; end = Math.max(end, start + 48 * 3600 * 1000); }
    var W = 640, H = 112, LEFT = 6, R = 634, T = 8, B = 88;
    function xOf(t) { var r = ((t + bucket / 2) - start) / (end - start); return LEFT + Math.max(0, Math.min(1, r)) * (R - LEFT); }
    function yOf(v) { return T + (1 - Math.max(0, Math.min(100, v)) / 100) * (B - T); }
    var bars = [], segs = [], d = '', prevT = null;
    points.forEach(function (p) {
      var x = xOf(p.t);
      var yTop = yOf(p.max), yBot = yOf(p.min);
      bars.push('<rect class="bar' + (p.last <= threshold ? ' low' : '') + '" x="' + (x - 1).toFixed(1) + '" y="' + yTop.toFixed(1) + '" width="2" height="' + Math.max(1, yBot - yTop).toFixed(1) + '"/>');
      if (prevT != null && p.t - prevT > bucket * 2) { if (d) segs.push(d); d = ''; }
      d += (d ? ' L' : 'M') + x.toFixed(1) + ' ' + yOf(p.last).toFixed(1);
      prevT = p.t;
    });
    if (d) segs.push(d);
    var yy = yOf(threshold).toFixed(1);
    return '<svg class="p48-svg" viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="none" role="img" aria-label="' + esc(L('最近 48 小时电量', 'Battery level, last 48 hours')) + '">' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(100).toFixed(1) + '" x2="' + R + '" y2="' + yOf(100).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(50).toFixed(1) + '" x2="' + R + '" y2="' + yOf(50).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(0).toFixed(1) + '" x2="' + R + '" y2="' + yOf(0).toFixed(1) + '"/>' +
      '<line class="thr" x1="' + LEFT + '" y1="' + yy + '" x2="' + R + '" y2="' + yy + '"/>' +
      bars.join('') + segs.map(function (s) { return '<path class="ln" d="' + s + '"/>'; }).join('') + '</svg>';
  }
  function history48Html(dev) {
    var id = dev ? dev.id : null;
    loadHistory48(id, false);
    var head = '<div class="p48-head"><b>' + esc(L('最近 48 小时', 'Last 48 hours')) + '</b>';
    if (id) head += '<button type="button" data-act="historyRefresh" data-k="h48"' + (HIST.loading ? ' disabled' : '') + '>' + esc(L('刷新', 'Refresh')) + '</button>';
    head += '</div>';
    if (!dev) return head + '<div class="p48-empty">' + esc(L('没有可显示的设备', 'No device to show')) + '</div>';
    if (HIST.loading && HIST.points === null) return head + '<div class="p48-empty">' + esc(L('加载中…', 'Loading…')) + '</div>';
    if (HIST.error && HIST.points === null) return head + '<div class="p48-empty">' + esc(L('读取失败：', 'Load failed: ') + HIST.error) + '</div>';
    var valid = (HIST.points || []).filter(function (p) { return p && isFinite(Number(p.t)) && isFinite(Number(p.last)); });
    if (!valid.length) return head + '<div class="p48-empty">' + esc(L('还没有 48 小时历史数据', 'No 48-hour history yet')) + '</div>';
    var ov = lowOverride(dev);
    var threshold = ov == null ? globalThreshold() : ov;
    var lastPoint = valid.reduce(function (a, b) { return Number(b.t) >= Number(a.t) ? b : a; });
    var minP = valid.reduce(function (a, b) { return Number(b.t) <= Number(a.t) ? b : a; });
    var latest = Number(lastPoint.last);
    var samples = valid.reduce(function (n, p) { return n + (Number(p.samples) || 0); }, 0);
    var meta = HIST.loading ? L('加载中…', 'Loading…')
      : L('最新 ' + latest + '% · 共 ' + samples + ' 次读数', 'Latest ' + latest + '% · ' + samples + ' readings');
    var anchor = HIST.points.length ? Math.max(Date.now(), Number(lastPoint.t) + 5 * 60 * 1000) : Date.now();
    var start = anchor - 48 * 3600 * 1000;
    if (Number(lastPoint.t) < start) { anchor = Number(lastPoint.t) + 5 * 60 * 1000; start = anchor - 48 * 3600 * 1000; }
    var firstT = Number(minP.t);
    if (firstT < start) { start = firstT; anchor = Math.max(anchor, start + 48 * 3600 * 1000); }
    return head + '<div class="p48-meta">' + esc(meta) + '</div>' +
      '<div class="p48-box">' + history48Svg(valid, threshold) +
      '<div class="p48-axis"><span>' + esc(history48Stamp(start)) + '</span><span>' + esc(history48Stamp((start + anchor) / 2)) + '</span><span>' + esc(history48Stamp(anchor)) + '</span></div></div>' +
      (HIST.error ? '<div class="p-toolmsg err">' + esc(L('刷新失败：', 'Refresh failed: ') + HIST.error) + '</div>' : '');
  }

  /* ---------------- helpers ---------------- */
  function L(zh, en) { return RP.lang === 'en' ? en : zh; }
  function T(k, v) { return RP.t(k, v); }
  function esc(s) { return RP.escape(s); }
  function get(k) { return (RP.prefs || {})[k]; }
  function on(k) { return !!get(k); }
  /* Preferences whose factory value is true: an absent key must not read as
     off, or the switch would show the opposite of what the shell does. */
  function onDef(k, def) {
    var v = get(k);
    return v === undefined || v === null ? !!def : !!v;
  }
  /* ---------------- one device order for every preview ----------------

     The single order source is RP.visible(): the Rust device table order, which
     is the order the user arranged by dragging in the panel. Nothing here sorts
     by pinning — pinning only decides the band's slot cap and the panel's
     "pinned" tab — so the panel list, the real taskbar band, the PLATE preview
     and the desktop widget all read one order:

       panel ledger        RP.visible(), every device, that order
       real taskbar band   bandDevices() + VOVBand.fit(w, side from Rust)
       PLATE preview       bandDevices() + VOVBand.fit(same w, side, form, skin)
       desktop widget      widget-common.js W.scoped(): the same order, narrowed
                           by the featured filter, multi drawing the first four —
                           and here it is that very page inside #wpreview. */

  /* Exactly the list the band hands to VOVBand.fit. */
  function bandDevices() {
    return RP.bandScope();
  }

  /* The widget's own scope: RP.widgetSlots is the list the desktop widget paints
     (level, per-device widget switch, featured), so the preview cannot promise a
     device the window would not draw. */
  function widgetDevices() {
    return RP.widgetSlots();
  }

  /* Pinned dark, same rule as the other two settings pages: a preview plate is
     part of this skin's own page and never follows Windows' light/dark mode. */
  function bandThemeOf() { return 'dark'; }

  /* The band, fitted by the one pure rule the real band calls. Real metrics win
     whenever valid; before they arrive or on failure, draw the same real devices
     at a fallback width without storing it in ui.bandMetrics. */
  var BAND_FALLBACK_WIDTH = 360;
  function bandHtml(form) {
    var metrics = ui.bandMetrics;
    var real = metrics ? Number(metrics.bandWidth) : NaN;
    var width = isFinite(real) && real > 0 ? real : BAND_FALLBACK_WIDTH;
    if (!window.VOVBand) return '';
    return VOVBand.fit(bandDevices(), {
      form: form,
      skin: 'porcelain',
      width: width,
      side: metrics && metrics.side === 'right' ? 'right' : 'left',
      theme: bandThemeOf(),
      open: false,
      watermark: true
    }).html;
  }

  function bandEmptyHtml() {
    return '<span class="mini" aria-hidden="true">' + (ui.bandMetricsError ? '\u2014' : '') + '</span>';
  }

  /* The first device of the band, in band order: the sample each form card draws. */
  function firstDev() { return bandDevices()[0] || null; }
  function devById(id) { return RP.byId(id); }
  function errText(e) {
    var m = e && e.message ? e.message : String(e == null ? '' : e);
    m = m.replace(/^Error:\s*/, '').replace(/\s+/g, ' ').trim();
    return m || L('未知原因', 'unknown reason');
  }
  function plugSvg() {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v4"/></svg>';
  }
  /* A failed line carries the action that failed as `retry`, and the slot
     renders the next step next to the reason. The button replays that action
     through the same act() dispatcher a click would use. */
  function msgInner(item) {
    if (!item) return '';
    var again = item.retry
      ? '<button type="button" class="msgretry" data-act="msgretry" data-v="' + esc(item.retry) +
        '">' + esc(L('重试', 'Retry')) + '</button>'
      : '';
    return esc(item.text) + again;
  }
  function msgSlot(key) {
    var item = MSG[key];
    return '<span class="msg' + (item && item.kind ? ' ' + item.kind : '') + '" data-msg="' + key + '" role="status">' +
      msgInner(item) + '</span>';
  }
  function setMsg(key, text, kind, retry) {
    MSG[key] = text ? { text: text, kind: kind || '', retry: retry || '' } : null;
    var nodes = document.querySelectorAll('[data-msg="' + key + '"]');
    for (var i = 0; i < nodes.length; i++) {
      nodes[i].innerHTML = msgInner(MSG[key]);
      nodes[i].className = 'msg' + (text && kind ? ' ' + kind : '');
    }
  }
  function toast(tag, title, body) {
    var box = document.getElementById('toasts');
    if (!box) return;
    var el = document.createElement('div');
    el.className = 'toast prc-ink';
    el.setAttribute('role', 'status');
    el.innerHTML = '<div class="tk">' + esc(tag) + '</div><b>' + esc(title) + '</b><span>' + esc(body) + '</span><div class="bar"></div>';
    box.appendChild(el);
    setTimeout(function () { if (el.parentNode) el.parentNode.removeChild(el); }, 6000);
  }

  /* ---------------- preference writes ---------------- */
  function commit(key, value, msgKey, okText) {
    var p;
    try { p = RP.setPref(key, value); } catch (e) {
      if (msgKey) setMsg(msgKey, L('写入失败：', 'Write failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function () {
      if (msgKey && MSG[msgKey] && MSG[msgKey].kind === 'bad') setMsg(msgKey, '');
      if (msgKey && okText) setMsg(msgKey, okText, 'ok');
    }, function (e) {
      if (msgKey) setMsg(msgKey, L('写入失败：', 'Write failed: ') + errText(e), 'bad');
      toast(L('没写进去', 'NOT SAVED'), key, errText(e));
    });
  }

  /* ---------------- atoms ---------------- */
  function lab(key, opts) {
    opts = opts || {};
    var vars = opts.vars || null;
    if (opts.count !== undefined && opts.count !== null) vars = { n: opts.count };
    var h = '<span>' + esc(vars ? T(key, vars) : T(key)) + '</span>';
    if (opts.hint) h += '<i>' + esc(T(opts.hint)) + '</i>';
    else if (opts.hintText) h += '<i>' + esc(opts.hintText) + '</i>';
    return h;
  }
  function cl(labelHtml, controlHtml, opts) {
    opts = opts || {};
    var d = '';
    if (opts.desc) d = ' title="' + esc(opts.desc) + '" aria-description="' + esc(opts.desc) + '"';
    return '<div class="cl"' + d + '><div class="cl-l">' + labelHtml + '</div>' +
      '<div class="cl-r' + (opts.wide ? ' wide' : '') + '">' + controlHtml + (opts.msg ? msgSlot(opts.msg) : '') + '</div></div>';
  }
  function sw(key, label, def) {
    var state = onDef(key, def);
    return '<span class="ckwrap"><button type="button" class="ck' + (state ? ' on' : '') + '" role="switch" aria-checked="' +
      (state ? 'true' : 'false') + '" aria-label="' + esc(label) + '" data-act="toggle" data-v="' + key +
      '" data-d="' + (def ? '1' : '0') + '" data-k="t:' + key + '">' + (state ? '✓' : '') + '</button>' +
      '<span aria-hidden="true">' + esc(state ? T('on') : T('off')) + '</span></span>';
  }
  function lockSw(label) {
    return '<span class="ckwrap"><button type="button" class="ck on" role="switch" aria-checked="true" aria-disabled="true" aria-label="' +
      esc(label) + '">✓</button>' +
      '<span aria-hidden="true">' + esc(T('on')) + '</span></span>';
  }
  function seg(key, value, options, label) {
    var body = options.map(function (o) {
      var hit = String(value) === String(o[0]);
      return '<button type="button" data-act="seg" data-k="s:' + key + '" data-v="' + esc(o[0]) + '" aria-pressed="' +
        (hit ? 'true' : 'false') + '" class="' + (hit ? 'on' : '') + '">' + esc(o[1]) + '</button>';
    }).join('');
    return '<div class="nums" role="group" aria-label="' + esc(label) + '">' + body + '</div>';
  }
  function button(act, value, text, cls) {
    return '<button type="button" class="btn ' + (cls || '') + '" data-act="' + act + '"' +
      (value === null || value === undefined ? '' : ' data-v="' + esc(value) + '"') +
      '>' + esc(text) + '</button>';
  }
  function mini(text) { return '<span class="mini">' + esc(text) + '</span>'; }
  function brandMark(dev, size) {
    return '<span class="bmark-w">' + RP.brandMark((dev && dev.brand) || 'unknown', size || 13) + '</span>';
  }
  function pctCell(dev) {
    var p = RP.fmtPct(dev);
    return p === '\u2014' || p === '\u221e' ? p : p + '<u>%</u>';
  }
  /* Per-device display surfaces: the three switches every ledger row carries.
     chipShow / trayShow / widgetShow are the snapshot's own fields (absent means
     yes, the Rust default), and a press writes through RP.setDeviceSurface. The
     row then repaints from the vov://state snapshot — never from a local guess,
     so a rejected write cannot leave the sheet showing a state the shell never
     took. */
  function surfaceOn(dev, surface) {
    if (!dev) return true;
    if (surface === 'tray') return dev.trayShow !== false;
    if (surface === 'chip') return dev.chipShow !== false;
    return dev.widgetShow !== false;
  }
  function surfaceCell(dev, surface) {
    if (!dev || dev.hidden) return '<div class="l-sf"></div>';
    var on = surfaceOn(dev, surface);
    var label = surface === 'tray' ? L('托盘', 'Tray')
      : surface === 'chip' ? L('任务栏', 'Taskbar') : T('surfWidget');
    var aria = surface === 'widget' ? T('devWidget') : label;
    return '<div class="l-sf"><button type="button" class="ck' + (on ? ' on' : '') + '" role="switch" aria-checked="' +
      (on ? 'true' : 'false') + '" aria-label="' + esc(aria) + '" title="' + esc(label) +
      '" data-act="surface" data-v="' + esc(dev.id) + '|' + surface + '" data-k="y:' + esc(dev.id) + ':' + surface + '">' +
      (on ? '✓' : '') + '</button></div>';
  }
  /* The ledger's column head: 托盘 / 任务栏 / 小组件 printed once for the table
     instead of repeated on every row. Each switch still carries the same words
     as its own accessible name. */
  function ledgerHead() {
    return '<div class="l-hd" aria-hidden="true"><span></span><span>' + esc(L('设备', 'Device')) +
      '</span><span>' + esc(L('电量', 'Charge')) + '</span><span>' + esc(L('状态', 'State')) + '</span>' +
      '<span>' + esc(L('托盘', 'Tray')) + '</span><span>' + esc(L('任务栏', 'Taskbar')) + '</span>' +
      '<span>' + esc(T('surfWidget')) + '</span><span></span></div>';
  }
  function doSurface(dev, surface) {
    if (!dev || (surface !== 'tray' && surface !== 'chip' && surface !== 'widget')) return;
    if (typeof RP.setDeviceSurface !== 'function') {
      setMsg('surface', L('这一版外壳没有开放逐设备的托盘 / 任务栏 / 小组件开关。',
        'This shell build does not expose the per-device tray / taskbar / widget switches.'), 'bad');
      return;
    }
    var p;
    try { p = RP.setDeviceSurface(dev.id, surface, !surfaceOn(dev, surface)); } catch (e) {
      setMsg('surface', L('写入失败：', 'Write failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) { setMsg('surface', L('外壳没有回报结果。', 'The shell reported no result.'), 'bad'); return; }
    p.then(function () { setMsg('surface', ''); }, function (e) {
      setMsg('surface', L('写入失败：', 'Write failed: ') + errText(e), 'bad');
    });
  }
  function boltMark(dev) {
    if (RP.stateOf(dev) !== 'charging') return '';
    return '<span class="mk-bolt" aria-hidden="true"><svg viewBox="5.2 2 13 20" fill="currentColor" aria-hidden="true"><path d="M13.6 2 5.2 13.4h5.1L8.9 22l8.6-11.4h-5.2L13.6 2Z"/></svg></span>';
  }
  function plugMark(dev) {
    if (RP.stateOf(dev) !== 'wired') return '';
    return '<span class="mk-wire" aria-hidden="true">' + plugSvg() + '</span>';
  }
  function trustKey(t) {
    return t === 'verified' ? 'trustVerified' : t === 'documented' ? 'trustDocumented' : t === 'estimated' ? 'trustEstimated' : 'trustUnknown';
  }
  function chapter(no, key, en, extra) {
    return '<section class="ch" id="' + SECTIONS[parseInt(no, 10) - 1][0] + '">' +
      '<span class="ch-rule" data-ch="' + no + '"></span>' +
      '<div class="ch-h"><span class="ch-no">' + no + '</span><h2>' + esc(T(key)) + '</h2>' +
      (extra || '') + '<span class="ch-en">' + en + '</span></div>';
  }

  /* ---------------- shapes: ring, dial, band items, widgets ---------------- */
  function pt(c, r, a) {
    var rad = (a - 90) * Math.PI / 180;
    return [c + Math.cos(rad) * r, c + Math.sin(rad) * r];
  }
  function arcPath(c, r, a0, a1) {
    var s = pt(c, r, a0), e = pt(c, r, a1);
    var lg = Math.abs(a1 - a0) > 180 ? 1 : 0;
    return 'M' + s[0].toFixed(2) + ' ' + s[1].toFixed(2) + 'A' + r + ' ' + r + ' 0 ' + lg + ' 1 ' + e[0].toFixed(2) + ' ' + e[1].toFixed(2);
  }
  var SEG_BOUNDS = [[0, 33], [33, 66], [66, 100]];
  function segArcSet(c, r, w, p, color) {
    p = Math.max(0, Math.min(100, p == null ? 0 : p));
    var s = '', i, a0, lo, hi, f;
    for (i = 0; i < 3; i++) {
      a0 = 3 + i * 120;
      lo = SEG_BOUNDS[i][0]; hi = SEG_BOUNDS[i][1];
      f = Math.max(0, Math.min(1, (p - lo) / (hi - lo)));
      s += '<path d="' + arcPath(c, r, a0, a0 + 114) + '" fill="none" stroke="#E6E6E2" stroke-width="' + w + '" stroke-linecap="butt"/>';
      if (f > 0.004) {
        s += '<path d="' + arcPath(c, r, a0, a0 + 114 * f) + '" fill="none" stroke="' + (color || 'currentColor') + '" stroke-width="' +
          w + '" stroke-linecap="' + (f > 0.995 ? 'butt' : 'round') + '"/>';
      }
    }
    return s;
  }
  function ringSVG(p, segStyle) {
    if (segStyle) {
      return '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="11.05" fill="none" stroke="rgba(20,20,20,.22)" stroke-width="0.6"/>' +
        segArcSet(12, 8.05, 2, p) + '</svg>';
    }
    var C = 12, r = 8.05, span = Math.min(358, 3.6 * Math.max(0, Math.min(100, p))), a0 = 5, a1 = a0 + span;
    var s = '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="11.05" fill="none" stroke="rgba(20,20,20,.22)" stroke-width="0.6"/>';
    s += '<circle cx="12" cy="12" r="8.05" fill="none" stroke="#E6E6E2" stroke-width="2"/>';
    if (span > 1) {
      if (span > 12) {
        var mid = a0 + span * 0.56;
        s += '<path d="' + arcPath(C, r, a0, mid - 1.6) + '" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>';
        s += '<path d="' + arcPath(C, r + 0.3, mid + 1.6, a1) + '" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" opacity=".82"/>';
        s += '<path d="' + arcPath(C, r + 0.72, a0 + 2, a0 + span * 0.6) + '" fill="none" stroke="currentColor" stroke-width="0.55" stroke-linecap="round" opacity=".32"/>';
      } else {
        s += '<path d="' + arcPath(C, r, a0, a1) + '" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>';
      }
      var e1 = pt(C, 9.3, a1), e0 = pt(C, 7.0, a1), d0 = pt(C, r, a0);
      s += '<line x1="' + e0[0].toFixed(2) + '" y1="' + e0[1].toFixed(2) + '" x2="' + e1[0].toFixed(2) + '" y2="' + e1[1].toFixed(2) +
        '" stroke="currentColor" stroke-width="0.8" stroke-linecap="round"/>';
      s += '<circle cx="' + d0[0].toFixed(2) + '" cy="' + d0[1].toFixed(2) + '" r="0.5" fill="currentColor"/>';
    }
    return s + '</svg>';
  }
  function dialSVG() {
    var C = 15, i, a, maj, p1, p2, s = '<svg viewBox="0 0 30 30" aria-hidden="true">';
    for (i = 0; i < 12; i++) {
      a = -120 + i * (240 / 11);
      maj = (i % 3 === 0 || i === 11);
      p1 = pt(C, maj ? 9.15 : 9.75, a);
      p2 = pt(C, 11.85, a);
      /* Minor ticks are the dial's scale, not decoration: #ADADA6 was
         2.2 : 1 on paper, this clears 3 : 1. */
      s += '<line x1="' + p1[0].toFixed(2) + '" y1="' + p1[1].toFixed(2) + '" x2="' + p2[0].toFixed(2) + '" y2="' + p2[1].toFixed(2) +
        '" stroke="' + (maj ? '#3A3A37' : '#8A8A85') + '" stroke-width="' + (maj ? 1.7 : 1.15) + '" stroke-linecap="butt"/>';
    }
    s += '<circle cx="15" cy="15" r="0.85" fill="currentColor"/>';
    return s + '</svg>';
  }
  function bandItem(dev, form) {
    var s = RP.stateOf(dev), low = s === 'low', wired = s === 'wired', p = wired ? 100 : (dev.battery == null ? 0 : dev.battery);
    form = form || get('trayForm') || 'chip';
    var mk = s === 'full' ? '<span class="mk">✓</span>' : s === 'asleep' ? '<span class="mk">·</span>' : s === 'unknown' ? '<span class="mk">–</span>' : '';
    var cls = (low ? ' low' : '') + (s === 'asleep' ? ' asleep' : '') + (wired ? ' wired' : '');
    if (form === 'capsule') {
      return '<span class="b-caps' + cls + '">' + brandMark(dev, 12) + '<b>' + RP.fmtPct(dev) + boltMark(dev) + plugMark(dev) + '</b>' +
        '<span class="cb"><i style="width:' + p + '%"></i></span>' + mk + '</span>';
    }
    if (form === 'ring') {
      return '<span class="b-ring' + cls + '">' + ringSVG(p, get('ringStyle') === 'segmented') +
        '<span class="brc"><b>' + RP.fmtPct(dev) + (wired ? plugMark(dev) : '') + '</b>' + (dev.battery == null ? '' : '<u>%</u>') + '</span></span>';
    }
    if (form === 'dial') {
      var nd = (-120 + 240 * p / 100).toFixed(1);
      return '<span class="b-dial' + cls + '">' + dialSVG() +
        '<span class="nd" style="--deg:' + nd + 'deg;transform:rotate(' + nd + 'deg)"></span>' +
        '<span class="bdc"><b>' + RP.fmtPct(dev) + (wired ? plugMark(dev) : '') + '</b>' + (dev.battery == null ? '' : '<u>%</u>') + '</span></span>';
    }
    return '<span class="b-chip' + cls + '">' + brandMark(dev, 13) +
      '<span class="bnw"><b class="bn">' + RP.fmtPct(dev) + (dev.battery == null ? '' : '<u>%</u>') + boltMark(dev) + plugMark(dev) + mk + '</b>' +
      '<span class="bu" style="width:' + (12 + p * 0.14).toFixed(0) + 'px"></span></span></span>';
  }
  function petPicker(cur) {
    var preview = cur !== 'none'
      ? '<span class="petbig" aria-hidden="true">' + VOVPets.svg(cur, 'porcelain', 42) + '</span>'
      : '';
    return '<span class="petsel" role="group" aria-label="' + esc(T('pet')) + '">' +
      '<button type="button" data-act="seg" data-k="s:pet" data-v="none" class="' + (cur === 'none' ? 'on' : '') +
      '" aria-pressed="' + (cur === 'none') + '">' + esc(T('petNone')) + '</button>' +
      RP.PETS.map(function (q) {
        var name = RP.lang === 'en' ? q.en : q.zh;
        return '<button type="button" data-act="seg" data-k="s:pet" data-v="' + q.id + '" class="' + (cur === q.id ? 'on' : '') +
          '" aria-pressed="' + (cur === q.id) + '" aria-label="' + esc(name) + '" title="' + esc(name) + '">' +
          VOVPets.svg(q.id, 'porcelain', 22) + '</button>';
      }).join('') + '</span>' + preview;
  }

  /* ---------------- the live widget preview is the real widget page ----------------

     The settings preview and the desktop widget must never be two drawings of
     one thing, so the preview IS the desktop widget: widget-porcelain.html in a
     same-origin iframe, reading the same RP snapshot and the same prefs. It is
     one persistent node, declared outside #doc (settings-porcelain.html) because
     render() rebuilds that subtree on every state event; it is anchored over the
     #doc slot and only moved when the slot scrolls or the form/size changes.

     The four regions compared on this page therefore share one order source —
     the Rust device table order, i.e. RP.visible() → bandDevices()/widgetDevices()
     — and each draws with the real renderer instead of a copy:

       ledger device list  RP.visible(), every device, that order
       real taskbar band   bandDevices() + VOVBand.fit(w, side from Rust)
       PLATE preview       bandDevices() + VOVBand.fit(same w, side, form, skin)
       desktop widget      widget-common.js W.scoped(): same order, narrowed by
                           the featured filter, multi drawing the first four —
                           here and on the desktop alike (both are this page). */

  var WIDGET_PAGE = 'widget-porcelain.html?embed=1';
  var WIDGET_SCRIPT = 'widget-porcelain.js';
  var wprev = document.getElementById('wpreview');
  var wframe = null;
  var wframeBox = null;
  var wframeRetry = 0;

  /* Everything the widget page reads from prefs: when this changes the frame has
     to redraw; when it does not, the frame is left alone (no reload, no flash). */
  function widgetKey(withForm) {
    var prefs = RP.prefs || {};
    // The prefs the widget page draws from, plus the snapshot it draws: a battery
    // reading, a pin or a hide changes the card too, so it belongs in the key.
    var data = RP.visible().map(function (d) {
      return d.id + ':' + d.battery + ':' + d.state + ':' + (d.pinned ? 1 : 0);
    }).join(',');
    return [withForm === false ? '' : prefs.widgetForm, prefs.widgetSize, prefs.widgetFilter,
      prefs.displayMode, prefs.pet, prefs.ringStyle, prefs.pairedName, RP.lang, data].join('|');
  }

  /* The frame's own inset: widget-common.js pads its body by 8px on each side, so
     the window is the stage plus 16. Measured from the frame instead of copying
     the BASE/FACTOR table, so the preview cannot drift from widget-common.js. */
  function boxOf(frame) {
    var win = frame && frame.contentWindow;
    var doc = null;
    try { doc = win && win.document; } catch (error) { return null; }
    if (!doc || doc.readyState !== 'complete') return null;
    var stage = doc.getElementById('stage');
    if (!stage) return null;
    // Read what widget-common.js layout() wrote instead of the rendered box: the
    // frame can be hidden (slot scrolled away), and a hidden iframe has no layout
    // to measure, so getBoundingClientRect() would answer 0.
    var w = parseFloat(stage.style.width);
    var h = parseFloat(stage.style.height);
    var k = parseFloat(stage.style.zoom) || 1;
    var pad = parseFloat(doc.body.style.padding) || 0;
    if (!(w > 1) || !(h > 1)) return null;
    return { w: Math.ceil(w * k) + pad * 2, h: Math.ceil(h * k) + pad * 2 };
  }

  /* The embedded copy is a picture, not a window, so it drops the drag grip. */
  function dressFrameOf(frame) {
    var win = frame && frame.contentWindow;
    var doc = null;
    try { doc = win && win.document; } catch (error) { return; }
    if (!doc || !doc.head || doc.getElementById('vov-embed-style')) return;
    var style = doc.createElement('style');
    style.id = 'vov-embed-style';
    style.textContent = '.grip{display:none!important}';
    doc.head.appendChild(style);
  }

  /* Redraw the embedded widget from the current prefs without reloading it:
     appending a fresh copy of the page's own skin script runs its IIFE again,
     which calls W.boot(render) and repaints the stage in place. That is the only
     hook the widget page offers today — widget-common.js bind() returns early in
     embed mode, so the frame does not subscribe to snapshot events itself. */
  function redrawFrameOf(frame) {
    var win = frame && frame.contentWindow;
    var doc = null;
    var ready = false;
    try { doc = win && win.document; ready = !!(win && win.W); } catch (error) { return false; }
    if (!doc || doc.readyState !== 'complete' || !ready) return false;
    // Drop the copies older redraws left behind: the appended script stays in
    // the frame document after it has run, and a state event can arrive many
    // times per minute.
    Array.prototype.forEach.call(doc.querySelectorAll('script[data-vov-redraw]'), function (old) {
      if (old.parentNode) old.parentNode.removeChild(old);
    });
    var script = doc.createElement('script');
    script.src = WIDGET_SCRIPT;
    script.setAttribute('data-vov-redraw', '1');
    doc.body.appendChild(script);
    return true;
  }

  /* widget-common.js sizes its stage from the prefs when the page repaints, and
     the repaint we trigger lands a task or two later, so the box measured right
     after a form change is still the previous form's. Re-measure for a few
     frames until the frame has taken the new size. */
  function remeasureSoon() {
    var attempt = 0;
    (function again() {
      attempt += 1;
      wframeBox = null;
      syncWidgetPreview();
      if (attempt < 8) window.setTimeout(again, 60);
    })();
  }

  /* Park the frame over the #doc slot. The document column is wide enough that
     the widget usually draws 1:1; CSS zoom (a real reflow, never transform:
     scale) only steps in when a large form would not fit. */
  function syncWidgetPreview() {
    if (!wprev) return;
    var docEl = document.getElementById('doc');
    var scroller = document.getElementById('docScroll');
    var slot = docEl && docEl.querySelector('[data-wslot]');
    if (!slot || !scroller) { wprev.classList.remove('on'); return; }
    if (!wframe) {
      wframe = document.createElement('iframe');
      wframe.className = 'wprev';
      wframe.title = L('小组件实时预览', 'Live widget preview');
      wframe.setAttribute('tabindex', '-1');
      wframe.setAttribute('scrolling', 'no');
      wframe.setAttribute('frameborder', '0');
      wframe.addEventListener('load', function () {
        wframeBox = null;
        dressFrameOf(wframe);
        syncWidgetPreview();
      });
      wframe.src = WIDGET_PAGE;
      wprev.appendChild(wframe);
    }
    var key = widgetKey();
    if (key !== ui.wframeKey) {
      ui.wframeKey = key;
      wframeBox = null;
      redrawFrameOf(wframe);
      remeasureSoon();
    }
    if (!wframeBox) wframeBox = boxOf(wframe);
    var box = wframeBox;
    if (!box) {
      // The frame has not painted its stage yet: reserve the slot's default
      // height, hide the overlay, and look again on the next frame.
      wprev.classList.remove('on');
      if (wframeRetry < 40) {
        wframeRetry += 1;
        window.requestAnimationFrame(syncWidgetPreview);
      }
      return;
    }
    wframeRetry = 0;
    var anchor = slot.getBoundingClientRect();
    var view = scroller.getBoundingClientRect();
    // The anchor must be wholly inside the document scroller, or the fixed
    // overlay would sit on the masthead / the paper's edge.
    if (anchor.top < view.top - 1 || anchor.bottom > view.bottom + 1) {
      wprev.classList.remove('on');
      return;
    }
    var scale = Math.min(1, Math.max(0.2, (anchor.width - 4) / box.w));
    var w = Math.round(box.w * scale);
    var h = Math.round(box.h * scale);
    wframe.style.width = box.w + 'px';
    wframe.style.height = box.h + 'px';
    wframe.style.zoom = String(Math.round(scale * 1000) / 1000);
    wprev.style.left = Math.round(anchor.left + Math.max(0, (anchor.width - w) / 2)) + 'px';
    wprev.style.top = Math.round(anchor.top) + 'px';
    wprev.style.width = w + 'px';
    wprev.style.height = h + 'px';
    // Reserve the measured height so the caption sits right under the frame.
    var want = h + 'px';
    if (slot.style.height !== want) slot.style.height = want;
    wprev.classList.add('on');
  }


  /* ---------------- the six form cards are the real widget page too ----------------

     Each card embeds widget-porcelain.html?embed=1&form=<form>, so the paper's
     six specimens are the desktop widget itself rather than five hand-drawn
     copies. Six persistent nodes live outside the rebuilt document (see #wcards
     in settings-porcelain.html); a frame is created the first time its card
     scrolls into view and reused afterwards. The card's button keeps the click:
     the frames take no pointer events. */

  var WFORMS = ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'];
  var wcards = document.getElementById('wcards');
  var wcardNodes = {};   // form -> { host, frame, box, retry }

  function cardSlot(form) {
    return document.querySelector('.wsamples [data-wcard="' + form + '"]');
  }

  function makeCard(form) {
    var node = { host: document.createElement('div'), frame: null, box: null, retry: 0 };
    node.host.className = 'wcardprev';
    node.host.setAttribute('aria-hidden', 'true');
    var frame = document.createElement('iframe');
    frame.className = 'wcardframe';
    frame.title = T('wForm');
    frame.setAttribute('tabindex', '-1');
    frame.setAttribute('scrolling', 'no');
    frame.setAttribute('frameborder', '0');
    frame.addEventListener('load', function () {
      dressFrameOf(frame);
      node.box = null;
      /* The widget document publishes its geometry table during its own boot,
         which can finish after this load event. Reading it once left the card
         blank forever, so it is re-tried on a short backoff. */
      var tries = 0;
      (function attempt() {
        syncWidgetCards();
        if (node.box) return;
        tries += 1;
        if (tries < 16) window.setTimeout(attempt, 60);
      })();
    });
    // ?form= pins one form for this frame; widget-common.js W.form() prefers it.
    frame.src = WIDGET_PAGE + '&form=' + form;
    node.host.appendChild(frame);
    node.frame = frame;
    wcards.appendChild(node.host);
    wcardNodes[form] = node;
    return node;
  }

  /* One geometry pass over the six cards: the hosts are position:fixed, so they
     are re-parked on their slot on every render, scroll and resize — written
     synchronously with the scroll so they never trail the paper by a frame. */
  function syncWidgetCards() {
    if (!wcards) return;
    /* Only the widget page has card slots. Leaving it must release the six
       preview documents too: they are live widget pages, and a skin switch
       navigates this window while they would otherwise still be running —
       six extra WebView2 renderers between the UI thread and a navigation. */
    /* PORCELAIN's slots are .wsamples, not .wforms: this guard used to look for
       VOID's class, so it removed the six hosts on every pass and the paper's
       specimens stayed blank forever. Ask for the slot attribute itself. */
    if (!doc.querySelector('[data-wcard]')) {
      Object.keys(wcardNodes).forEach(function (form) {
        var node = wcardNodes[form];
        if (node && node.host && node.host.parentNode) node.host.parentNode.removeChild(node.host);
      });
      wcardNodes = {};
      return;
    }
    var scroller = document.getElementById('docScroll');
    var bounds = scroller ? scroller.getBoundingClientRect() : null;
    WFORMS.forEach(function (form) {
      var node = wcardNodes[form];
      var slot = cardSlot(form);
      if (!slot) { if (node) node.host.classList.remove('on'); return; }
      var rect = slot.getBoundingClientRect();
      var inside = rect.width > 8 && rect.height > 8 && (!bounds ||
        (rect.bottom > bounds.top && rect.top < bounds.bottom &&
          rect.right > bounds.left && rect.left < bounds.right));
      if (!inside) { if (node) node.host.classList.remove('on'); return; }
      if (!node) node = makeCard(form);
      if (!node.box) node.box = boxOf(node.frame);
      if (!node.box) {
        node.host.classList.remove('on');
        if (node.retry < 40) {
          node.retry += 1;
          window.requestAnimationFrame(syncWidgetCards);
        }
        return;
      }
      node.retry = 0;
      var box = node.box;
      // 2px of slack: the frame is whole-pixel zoomed, and a rounded edge would
      // otherwise shave the last line of the card.
      var scale = Math.min(1, (rect.width - 2) / box.w, (rect.height - 2) / box.h);
      node.frame.style.width = box.w + 'px';
      node.frame.style.height = box.h + 'px';
      node.frame.style.zoom = String(Math.round(scale * 1000) / 1000);
      node.host.style.left = Math.round(rect.left + (rect.width - box.w * scale) / 2) + 'px';
      node.host.style.top = Math.round(rect.top + (rect.height - box.h * scale) / 2) + 'px';
      node.host.style.width = Math.round(box.w * scale) + 'px';
      node.host.style.height = Math.round(box.h * scale) + 'px';
      node.host.classList.add('on');
    });
  }

  /* Same rule as the live preview: redraw on the prefs/data the widget draws
     from, leave the frames alone otherwise. The pinned form is not one of them. */
  function redrawCards() {
    var key = widgetKey(false);
    if (key === ui.wcardKey) return;
    ui.wcardKey = key;
    WFORMS.forEach(function (form) {
      var node = wcardNodes[form];
      if (!node) return;
      redrawFrameOf(node.frame);
      node.box = null;
    });
    cardsRemeasure();
  }

  function cardsRemeasure() {
    var attempt = 0;
    (function again() {
      attempt += 1;
      syncWidgetCards();
      if (attempt < 8) window.setTimeout(again, 60);
    })();
  }

  /* #doc is rebuilt on every render, so the specimens under the frames are new
     nodes each time; only the frames themselves persist. */
  function paintCards() {
    redrawCards();
    syncWidgetCards();
  }

  /* ---------------- 01 devices ---------------- */
  function ledgerTools(dev) {
    var id = dev.id;
    var ov = lowOverride(dev);
    var globalT = globalThreshold();
    var draft = Object.prototype.hasOwnProperty.call(LOW.draft, id) ? LOW.draft[id] : (ov == null ? '' : String(ov));
    var lowBusy = !!LOW.busy[id];
    var actBusy = !!ALERTS.busy[id];
    var stateText = alertStatusText(ALERTS.data[id]);
    var lowMsg = LOW.msg[id];
    var alertErr = ALERTS.err[id];
    var busy = lowBusy || actBusy;
    var open = !!ALERTUI.open[id] || busy || !!lowMsg || !!alertErr;
    var summary = ov == null
      ? L('低电提醒 · 继承全局 ' + globalT + '%', 'Low alert · Global ' + globalT + '%')
      : L('自定义 ' + ov + '%', 'Custom ' + ov + '%');
    if (stateText) summary += ' · ' + stateText;
    var panelId = 'p-alert-panel-' + id;
    var panel = open
      ? '<div class="p-expand" id="' + esc(panelId) + '">' +
      '<div class="p-low"><span class="p-lab">' + esc(L('低电阈值', 'Low threshold')) + '</span>' +
      '<input type="number" min="5" max="50" step="1" inputmode="numeric" data-low-input="' + esc(id) + '" data-k="lt:' + esc(id) + '" value="' + esc(draft) +
      '" placeholder="' + esc(L('全局' + globalT, 'Global ' + globalT)) + '" title="' + esc(L('全局默认 ' + globalT + '%', 'Global default ' + globalT + '%')) +
      '" aria-label="' + esc(L('低电阈值（留空继承全局 ' + globalT + '%）', 'Low threshold (blank inherits global ' + globalT + '%)') + ' · ' + RP.nameOf(dev)) + '"><span>%</span>' +
      '<button type="button" class="p-btn" data-act="lowSave" data-v="' + esc(id) + '" data-k="ls:' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('保存', 'Save')) + '</button>' +
      '<button type="button" class="p-btn" data-act="lowClear" data-v="' + esc(id) + '" data-k="lc:' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('恢复全局', 'Restore global')) + '</button></div>' +
      '<div class="p-alerts">' +
      '<button type="button" class="p-btn" data-act="alertSnooze" data-v="' + esc(id) + '" data-k="as:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('稍后 30 分钟', 'Snooze 30 min')) + '</button>' +
      '<button type="button" class="p-btn" data-act="alertMute" data-v="' + esc(id) + '" data-k="am:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('静音到充电', 'Mute until charging')) + '</button>' +
      '<button type="button" class="p-btn" data-act="alertClear" data-v="' + esc(id) + '" data-k="ac:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('清除提醒状态', 'Clear alert state')) + '</button></div>' +
      (lowMsg || alertErr ? '<div class="p-toolmsg ' + (alertErr ? 'err' : esc(lowMsg.kind)) + '">' + esc(alertErr || lowMsg.text) + '</div>' : '') +
      '</div>'
      : '';
    return '<div class="l-extra" data-devtools="' + esc(id) + '" data-open="' + (open ? 'true' : 'false') + '">' +
      '<div class="p-sum"><span class="p-summary">' + esc(summary) + '</span>' +
      '<button type="button" class="p-btn p-sumbtn" data-act="alertToggle" data-v="' + esc(id) + '" data-k="at:' + esc(id) + '" aria-expanded="' + (open ? 'true' : 'false') + '"' +
      (open ? ' aria-controls="' + esc(panelId) + '"' : '') + (busy ? ' disabled' : '') + '>' + esc(open ? L('收起', 'Collapse') : L('设置', 'Settings')) + '</button></div>' +
      panel +
      '</div>';
  }

  function ledgerRow(dev, isHidden) {
    var s = RP.stateOf(dev), low = s === 'low', ren = ui.renaming === dev.id;
    var cls = 'l-row' + (low ? ' low' : '') + (s === 'asleep' ? ' asleep' : '') + (s === 'unknown' ? ' unk' : '') + (s === 'wired' ? ' wired' : '');
    var nameHtml = ren
      ? '<input class="nmin" id="renameInput" type="text" value="' + esc(ui.renameDraft) + '" maxlength="32" data-k="r:' + dev.id +
        '" data-rename="' + dev.id + '" aria-label="' + esc(T('devRename')) + '" autocomplete="off" spellcheck="false">'
      : '<button type="button" class="nm" data-act="rename" data-v="' + dev.id + '" data-k="n:' + dev.id + '" title="' + esc(T('devRename')) + '">' +
        esc(RP.nameOf(dev)) + '</button>';
    var sub = (isHidden ? T('stDisconnected') : RP.typeLabel(dev)) + ' · ' + T(trustKey(dev.trust || 'unknown'));
    var stateText = isHidden ? T('stDisconnected') : (dev.stateLabel || RP.remainText(dev) || T(RP.stateKey(dev)));
    var hideSw = '<button type="button" class="ck' + (isHidden ? ' on' : '') + '" role="switch" aria-checked="' + (isHidden ? 'true' : 'false') +
      '" aria-label="' + esc(T('devHide')) + '" title="' + esc(T('devHide')) + '" data-act="hide" data-v="' + dev.id + '" data-k="h:' + dev.id + '">' +
      (isHidden ? '✓' : '') + '</button>';
    var forget = isHidden
      ? '<button type="button" class="xbtn" data-act="forget" data-v="' + dev.id + '" data-k="f:' + dev.id + '" aria-label="' + esc(T('devForget')) +
        '" title="' + esc(T('devForget')) + '">✕</button>'
      : '';
    return '<div class="' + cls + '" data-devrow="' + esc(dev.id) + '" tabindex="0"' +
      ' data-k="d:' + esc(dev.id) + '" aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown">' +
      '<div><button type="button" class="ck' + (dev.pinned ? ' on' : '') + '" role="switch" aria-checked="' + (dev.pinned ? 'true' : 'false') +
      '" aria-label="' + esc(T('devPinned')) + '" title="' + esc(T('devPinned')) + '" data-act="pin" data-v="' + dev.id + '" data-k="p:' + dev.id + '">' +
      (dev.pinned ? '✓' : '') + '</button></div>' +
      '<div class="l-mid"><div class="l-name">' + nameHtml + '<i class="ld"></i></div>' +
      '<div class="l-sub">' + brandMark(dev, 10) + '<span>' + esc(sub) + '</span></div></div>' +
      '<div class="l-num">' + pctCell(dev) + boltMark(dev) + plugMark(dev) + '</div>' +
      '<div class="l-st">' + esc(stateText) + '</div>' +
      surfaceCell(dev, 'tray') + surfaceCell(dev, 'chip') + surfaceCell(dev, 'widget') +
      '<div class="l-tools">' + hideSw + forget + '</div></div>' + ledgerTools(dev);
  }
  function secDevices() {
    var online = [], asleep = [], hidden = [];
    RP.visible().forEach(function (d) { if (RP.stateOf(d) === 'asleep') asleep.push(d); else online.push(d); });
    RP.devices.forEach(function (d) { if (d.hidden) hidden.push(d); });
    var h = chapter('01', 'navDevices', 'DEVICES');
    h += '<p class="lead">' + esc(T('devOnline', { n: online.length })) + '</p><div class="cx">';
    if (RP.visible().length) h += ledgerHead();
    if (online.length) h += online.map(function (d) { return ledgerRow(d, false); }).join('');
    else h += '<div class="l-emp">' + esc(T('noDevices')) + '<br>' + esc(T('noDevicesHint')) + '</div>';
    if (asleep.length) {
      var stale = RP.lastRead ? T('stale', { t: RP.time(RP.lastRead) }) : T('stAsleep');
      h += '<div class="l-grp"><span>' + esc(T('devAsleep', { n: asleep.length })) + '</span><span>' + esc(stale) + '</span></div>';
      h += asleep.map(function (d) { return ledgerRow(d, false); }).join('');
    }
    if (hidden.length) {
      h += '<div class="l-grp"><span>' + esc(T('hiddenSection')) + ' · ' + hidden.length + '</span><span></span></div>';
      h += hidden.map(function (d) { return ledgerRow(d, true); }).join('');
    }
    h += '<span class="msg" data-msg="rename" role="status"></span>' +
      '<span class="msg" data-msg="surface" role="status"></span>';
    h += '<div class="cta"><div class="ct"><b>' + esc(T('noBatteryCta')) + '</b><span class="msg" data-msg="rescan" role="status"></span></div>' +
      button('rescan', null, '重新扫描', '') + button('adapt-hub', null, '新设备适配…', 'solid') + button('wizard', null, '手动抓包 / 估算', '') + '</div>';
    h += '</div></section>';
    return h;
  }

  /* ---------------- 02 look ---------------- */
  function taskbarPlate() {
    // The plate IS the real taskbar band: same devices, same order, same fitting
    // rule and the same width Rust measured for the hosted band window, drawn by
    // the shared renderer in this skin's language (see bandHtml()).
    var form = get('trayForm');
    var items = bandHtml(form) || bandEmptyHtml();
    var theme = bandThemeOf();
    var when = new Date();
    var clock = RP.time() + ' \u00b7 ' + when.getFullYear() + '.' + ('0' + (when.getMonth() + 1)).slice(-2) + '.' + ('0' + when.getDate()).slice(-2);
    return '<figure class="fig"><figcaption class="figcap"><span><b>PLATE 01</b> \u2014 ' + esc(T('lookTray')) + '</span><span>' +
      esc(T(surfKey(get('surfaces')))) + ' \u00b7 ' + esc(formLabel(get('trayForm'))) + '</span></figcaption>' +
      '<div class="plate"><div class="tb" data-bandtheme="' + theme + '">' +
      '<span class="tb-start" aria-hidden="true"><i></i><i></i><i></i><i></i></span>' +
      '<span class="tb-ic" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4"/></svg></span>' +
      '<span class="tb-ic" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M3 7h6l2 2h10v10H3z"/></svg></span>' +
      '<div class="tb-band">' + items + '</div>' +
      '<span class="tb-clock" aria-label="' + esc(clock) + '"><span data-clock>' + esc(RP.time()) + '</span><b>' + esc(clock.split(' \u00b7 ')[1] || '') + '</b></span>' +
      '</div></div></figure>';
  }
  function formLabel(id) {
    for (var i = 0; i < FORMS.length; i++) if (FORMS[i][0] === id) return T(FORMS[i][1]);
    return T('formChip');
  }
  function surfKey(id) {
    return id === 'taskbar' ? 'surfTaskbar' : id === 'tray' ? 'surfTray' : 'surfBoth';
  }
  function secLook() {
    var cur = get('trayForm'), demo = firstDev();
    var specs = '<div class="specs">' + FORMS.map(function (f) {
      var hit = cur === f[0];
      return '<button type="button" class="spec' + (hit ? ' on' : '') + '" data-act="seg" data-k="s:trayForm" data-v="' + f[0] +
        '" aria-pressed="' + (hit ? 'true' : 'false') + '"><span class="sbox">' +
        (demo ? bandItem(demo, f[0]) : '<span class="mini">\u2014</span>') + '</span><em>' + esc(T(f[1])) + '</em></button>';
    }).join('') + '</div>';
    var skins = VOVSkinCards.html(get('skin'));
    var h = chapter('02', 'navLook', 'APPEARANCE');
    h += '<div class="cx">';
    h += cl(lab('lookTray'), specs, { wide: true });
    h += taskbarPlate();
    h += cl(lab('shownIn'), seg('surfaces', get('surfaces'), [['both', T('surfBoth')], ['taskbar', T('surfTaskbar')], ['tray', T('surfTray')]], T('shownIn')));
    h += cl(lab('trayGlyphLabel'), sw('trayGlyph', T('trayGlyphLabel')));
    h += cl(lab('ringStyle'), seg('ringStyle', get('ringStyle'), [['continuous', T('ringContinuous')], ['segmented', T('ringSegmented')]], T('ringStyle')));
    h += cl(lab('pairedName'), sw('pairedName', T('pairedName')));
    h += cl(lab('lookSkin'), skins, { wide: true, msg: 'skin' });
    h += cl(lab('lookDisplay'), RP.displayChooserHtml('porcelain'), { wide: true });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 03 widget ---------------- */
  function secWidget() {
    var cur = get('widgetForm');
    var samples = '<div class="wsamples">' + ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'].map(function (f) {
      var hit = cur === f;
      // Each specimen is the real widget page parked over this slot by
      // syncWidgetCards(), so the paper shows the desktop card, not a copy.
      return '<button type="button" class="wsample' + (hit ? ' on' : '') + '" data-act="seg" data-k="s:widgetForm" data-v="' + f +
        '" aria-pressed="' + (hit ? 'true' : 'false') + '"><span class="wsample-thumb" data-wcard="' + f +
        '"></span><em>' + esc(T(WFORM[f])) + '</em></button>';
    }).join('') + '</div>';
    var inert = get('widgetLocked') && get('widgetClickThrough');
    var h = chapter('03', 'navWidget', 'WIDGETS');
    h += '<div class="cx">';
    h += cl(lab('wShow'),
      '<span class="ckwrap"><button type="button" class="ck' + (RP.widgetVisible ? ' on' : '') + '" role="switch" aria-checked="' +
      (RP.widgetVisible ? 'true' : 'false') + '" aria-label="' + esc(T('wShow')) + '" data-act="widgetToggle" data-k="t:widget">' +
      (RP.widgetVisible ? '✓' : '') + '</button><span aria-hidden="true">' + esc(RP.widgetVisible ? T('on') : T('off')) +
      '</span></span>', { msg: 'widget' });
    // The live preview IS the desktop widget page, embedded (see #wpreview in
    // settings-porcelain.html): same form, size, filter and pet — and for multi
    // the same first four of the same scope, because it is that one drawing.
    // The slot only reserves room; syncWidgetPreview() parks the frame over it.
    h += '<figure class="wlive"><div class="wlive-slot" data-wslot aria-hidden="true"></div>' +
      '<figcaption><b>' + esc(L('实时预览', 'LIVE')) + '</b></figcaption></figure>';
    h += cl(lab('wForm'), samples, { wide: true });
    h += cl(lab('wSize'), seg('widgetSize', get('widgetSize'), [['s', T('sizeS')], ['m', T('sizeM')], ['l', T('sizeL')]], T('wSize')));
    var opacity = Math.max(20, Math.min(100, typeof get('widgetOpacity') === 'number' ? get('widgetOpacity') : 72));
    h += cl(lab('wOpacity'),
      '<div class="pop"><input type="range" class="pop-range" data-change="widgetOpacity" min="20" max="100" step="5" value="' + opacity +
      '" aria-label="' + esc(T('wOpacity')) + '"><span class="pop-val" data-wopacity-val>' + opacity + '%</span></div>');
    h += cl(lab('displayMode'),
      seg('displayMode', get('displayMode'), [['card', T('dispCard')], ['taskbar', T('dispTaskbar')], ['right', T('dispRight')]], T('displayMode')));
    h += cl(lab('widgetFilter'),
      seg('widgetFilter', get('widgetFilter') || 'all', [['all', T('filterAll')], ['featured', T('filterFeatured')]], T('widgetFilter')));
    h += cl(lab('wLock'), sw('widgetLocked', T('wLock')));
    h += cl(lab('wTopmost'), sw('widgetTopmost', T('wTopmost')));
    h += cl('<span>' + esc(L('位置', 'Position')) + '</span>',
      button('widgetReset', null, L('回到默认位置', 'Reset position')) + msgSlot('widgetReset'));
    h += cl(lab('wClick', { hintText: inert ? L('锁定与点穿同时开着：组件只显示，点不动。', 'Lock + click-through: the widget is display-only.') : '' }), sw('widgetClickThrough', T('wClick')));
    h += cl(lab('wAnim'), sw('widgetAnim', T('wAnim')));
    h += cl(lab('petWidget'), petPicker(get('pet') || 'none'));
    h += cl(lab('petImport'),
      button('petImport', null, T('petImport')) +
      (RP.petImage() ? button('petClear', null, T('petClear')) + mini(RP.petImage().split(/[\\/]/).pop()) : '') +
      msgSlot('petImport'));
    h += '</div></section>';
    return h;
  }

  /* ---------------- 04 alert ---------------- */
  function secAlert() {
    var th = get('threshold');
    var alertThresholdLabel = L('默认低电阈值', 'Default low threshold');
    var below = RP.visible().filter(function (d) { return d.battery != null && d.battery <= th; }).length;
    var from = get('dndFrom') || '23:00', to = get('dndTo') || '08:00';
    var h = chapter('04', 'navAlert', 'ALERTS');
    h += '<p class="lead">' + esc(T('alertOnce')) + '</p><div class="cx">';
    h += cl(lab('alertEnable'), sw('notifyEnabled', T('alertEnable')));
    h += cl('<span>' + esc(alertThresholdLabel) + '</span>',
      seg('threshold', th, [[15, '15%'], [20, '20%'], [30, '30%']], alertThresholdLabel) +
      mini(L('当前 ' + below + ' 台低于阈值', below + ' device(s) at or below now')));
    h += cl(lab('alertFull'), sw('fullAlert', T('alertFull')));
    h += cl('<span>' + esc(L('开始充电时提醒', 'Notify when charging starts')) + '</span>',
      sw('chargeAlert', L('开始充电时提醒', 'Notify when charging starts'), true));
    h += cl(lab('alertDnd'),
      sw('dndEnabled', T('alertDnd')) + '<span class="mini">' + esc(T('from')) + '</span>' +
      '<input class="tin" type="time" value="' + esc(from) + '" data-change="dndFrom" data-k="i:from" aria-label="' + esc(T('from')) + '">' +
      '<span class="mini">' + esc(T('to')) + '</span>' +
      '<input class="tin" type="time" value="' + esc(to) + '" data-change="dndTo" data-k="i:to" aria-label="' + esc(T('to')) + '">',
      { msg: 'dnd' });
    h += cl(lab('alertGame'), sw('gameDefer', T('alertGame')));
    h += '</div></section>';
    return h;
  }

  /* ---------------- 05 read ---------------- */
  function secRead() {
    var last = RP.lastRead ? T('readLast', { t: RP.time(RP.lastRead), ms: RP.lastReadMs }) : '\u2014';
    var unread = RP.visible().filter(function (d) { return d.battery == null && RP.stateOf(d) !== 'wired'; });
    var groups = {};
    RP.visible().forEach(function (d) {
      var name = String(d.provider || '\u2014').split(' · ')[0];
      groups[name] = (groups[name] || 0) + 1;
    });
    var provRows = Object.keys(groups).map(function (k) {
      return '<div><span>' + esc(k) + '</span><b>' + groups[k] + '</b></div>';
    }).join('') || '<div><span>' + esc(T('noDevices')) + '</span><b>0</b></div>';
    var h = chapter('05', 'navRead', 'READING');
    h += '<div class="cx">';
    h += cl(lab('readInterval'),
      seg('refreshMin', get('refreshMin'), [[1, '1'], [5, '5'], [15, '15'], [30, '30']], T('readInterval')) + mini('MIN'));
    h += cl(lab('readBoost'), sw('chargeBoost', T('readBoost')));
    h += cl(lab('readSleep'), sw('sleepBackoff', T('readSleep')));
    h += cl(lab('readReadOnly'), lockSw(T('readReadOnly')) +
      '<span class="badge ink">' + esc(T('readOnlyBadge')) + '</span>');
    h += cl(lab('readNow'), button('readNow', null, T('readNow')) + mini(last), { msg: 'readNow' });
    h += cl(lab('readProviders'), '<div class="prov">' + provRows + '</div>', { wide: true });
    h += cl(lab('readFail', { count: unread.length }),
      unread.length ? mini(unread.map(function (d) { return RP.nameOf(d); }).join(' · ')) : '', { msg: 'readFail' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 06 general ---------------- */
  function secGeneral() {
    var lang = RP.lang;
    var h = chapter('06', 'navGeneral', 'GENERAL');
    h += '<div class="cx">';
    h += cl(lab('genLang'), seg('langSet', lang, [['zh', T('langZh')], ['en', T('langEn')]], T('genLang')), { msg: 'lang' });
    h += cl(lab('genAutostart'), sw('autostart', T('genAutostart')), {});
    // Factory value is true, so the switch reads the preference with its
    // default instead of showing an absent key as "off".
    h += cl('<span>' + esc(L('启动时检查更新', 'Check for updates on launch')) + '</span>',
      sw('updateCheckOnLaunch', L('启动时检查更新', 'Check for updates on launch'), true));
    h += cl(lab('genStartMin'), sw('startMin', T('genStartMin')));
    h += cl(lab('genSingle'), lockSw(T('genSingle')));
    h += cl(lab('genCtrlK'), sw('ctrlK', T('genCtrlK')));
    h += cl(lab('genReduce'), sw('reduceMotion', T('genReduce')));
    h += cl(lab('resetDefaults'),
      ui.resetArmed
        ? button('resetConfirm', null, L('再点一次确认', 'Click again to reset'), 'solid') + button('resetCancel', null, T('close'))
        : button('resetAsk', null, T('resetDefaults')),
      { msg: 'reset' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 07 stats ---------------- */
  /* The empty state reports progress: the curve starts with the second daily
     record, so "1 / 2 days" is the real distance left. */
  function statsProgress(dev) {
    var days = dev ? Math.max(0, Math.min(2, dev.historyDays || 0)) : 0;
    var pct = Math.round(days / 2 * 100);
    var label = L('已记录 ' + days + ' / 2 天 · 曲线从第二天开始',
      days + ' / 2 days recorded · the curve starts on the second day');
    return '<div class="statprog" role="img" aria-label="' + esc(label) + '"><i style="width:' + pct + '%"></i></div>' +
      '<p class="mini" style="margin-top:6px">' + esc(label) + '</p>';
  }

  function statDev() {
    var id = ui.statsDev, dev = id ? devById(id) : null;
    if (dev && !dev.hidden) return dev;
    var first = RP.visible()[0] || null;
    return first;
  }
  function secStats() {
    var days = ui.statsDays === 14 ? 14 : 7;
    var dev = statDev();
    ui.statsDev = dev ? dev.id : null;
    var hist48 = history48Html(dev);
    var hist = dev ? RP.historySlots(dev, days) : [];
    var recorded = hist.filter(function (o) { return o.recorded; });
    var usable = !!(dev && RP.stateOf(dev) !== 'wired' && recorded.length);
    var avg = 0;
    var lowAll = 100;
    var highAll = 0;
    if (usable) {
      var sum = 0;
      recorded.forEach(function (o) {
        sum += o.value;
        if (o.min != null) lowAll = Math.min(lowAll, o.min);
        if (o.max != null) highAll = Math.max(highAll, o.max);
      });
      avg = Math.round(sum / recorded.length);
    }
    var h = chapter('07', 'navStats', 'HISTORY');
    h += '<div class="cx">';
    h += cl(lab('statsRange'), seg('statsDays', days, [[7, T('days7')], [14, T('days14')]], T('statsRange')));
    h += cl(lab('statsCurve'),
      '<div class="nums" role="group" aria-label="' + esc(T('statsCurve')) + '">' + RP.visible().slice(0, 6).map(function (d) {
        var hit = dev && d.id === dev.id;
        var nm = RP.nameOf(d);
        return '<button type="button" data-act="statsDev" data-v="' + d.id + '" data-k="d:' + d.id + '" aria-pressed="' + (hit ? 'true' : 'false') +
          '" class="' + (hit ? 'on' : '') + '" aria-label="' + esc(nm) + '" title="' + esc(nm + ' · ' + RP.fmtPct(d) + (RP.fmtPct(d) === '\u221e' ? '' : '%')) + '">' +
          '<span class="nmx">' + esc(nm) + '</span></button>';
      }).join('') + '</div>');
    h += '</div>';
    if (dev && RP.stateOf(dev) === 'wired') {
      h += '<div class="wiredstats"><b><span aria-hidden="true">\u221e</span> ' + esc(L('有线供电', 'Wired power')) + '</b>' +
        '<span>' + esc(L('这台设备由线缆持续供电，没有电池可测，因此没有电量曲线。',
          'This device is powered by its cable and has no battery to measure, so there is no level curve.')) + '</span></div>';
    } else if (usable) {
      h += '<div class="chartbox" role="img" aria-label="' + esc(T('statsCurve') + ' · ' + RP.nameOf(dev) + ' · ' + T(days === 14 ? 'days14' : 'days7')) + '">' +
        RP.statsSvg(hist, get('threshold')) + '</div>';
      h += '<div class="chartx" aria-hidden="true">' + hist.map(function (o) {
        return '<span>' + esc(o.today ? L('今天', 'TODAY') : ((days === 7 || o.age % 2 === 0) ? o.label : '')) + '</span>';
      }).join('') + '</div>';
      // A gap is a day without a reading; say so instead of letting the axis
      // pretend the recorded days are consecutive.
      var totalSamples = recorded.reduce(function (n, o) { return n + (o.samples || 0); }, 0);
      var sampleText = totalSamples > 0 ? L(' · 共 ' + totalSamples + ' 次读数', ' · ' + totalSamples + ' readings') : '';
      if (recorded.length < days || (totalSamples > 0 && totalSamples < recorded.length * 3)) {
        h += '<p class="mini" style="margin-top:10px">' + esc(L('已记录 ' + recorded.length + ' / ' + days + ' 天' + sampleText +
          '；空白表示那天没有读数，休眠或关机期间不补点',
          recorded.length + ' / ' + days + ' days' + sampleText +
          '; a gap means no reading (sleep or power-off adds no point)')) + '</p>';
      }
    } else {
      h += '<div class="chart" aria-hidden="true"></div>' +
        '<p class="mini" style="margin-top:10px">' + esc(T('statsEmpty')) + ' · ' + esc(T('statsEmptyHint')) + '</p>' +
        statsProgress(dev);
    }
    h += '<div class="p48">' + hist48 + '</div>';
    h += '<div class="facts">' +
      '<div><em>' + esc(T('avg')) + '</em><b>' + (usable ? avg + '<small>%</small>' +
        (highAll > lowAll ? ' <i class="mini">' + lowAll + '\u2013' + highAll + '%</i>' : '') : '\u2014') + '</b></div>' +
      '<div><em>' + esc(L('使用耗电', 'Active drain')) + '</em><b>' + (dev && RP.stateOf(dev) !== 'wired' && dev.drain
        ? (dev.drain * 24).toFixed(1) + '<small>%</small> ' + esc(L('每天', 'a day')) : '\u2014') +
        '<br><i class="mini standby" data-standby title="' + esc(RP.standby(dev).title) + '">' +
        esc(RP.standby(dev).text) + '</i>' + '</b></div>' +
      '<div><em>' + esc(T('statsLeft')) + '</em><b>' + (dev ? esc(RP.remainShort(dev) || '\u2014') : '\u2014') + '</b></div>' +
      '<div><em>' + esc(L('已记录', 'Recorded')) + '</em><b>' + (usable ? recorded.length + ' / ' + days : '\u2014') + '</b></div></div>';
    h += '</section>';
    return h;
  }

  /* ---------------- 08 about ---------------- */
  function metricText(kind) {
    var m = ui.metrics;
    if (!m) return '\u2014';
    if (kind === 'exe') return m.exeMb > 0 ? m.exeMb.toFixed(1) + ' MB' : '\u2014';
    if (kind === 'mem') return (m.memMb == null ? '\u2014' : Math.round(m.memMb)) + ' / ' +
      (m.memTreeMb == null ? '\u2014' : Math.round(m.memTreeMb)) + ' MB';
    if (kind === 'cpu') return m.cpuPct == null ? '\u2014' : m.cpuPct.toFixed(1) + '%';
    return '\u2014';
  }
  function secAbout() {
    var log = (RP.log || []).slice(0, 20);
    var app = RP.app || {};
    var h = chapter('08', 'navAbout', 'ABOUT');

    h += '<div class="facts" style="margin-top:18px">' +
      '<div><em>' + esc(T('aboutVersion')) + '</em><b>' + esc(app.version || '\u2014') + '</b></div>' +
      '<div><em>' + esc(T('aboutSize')) + '</em><b data-metric="exe">' + esc(metricText('exe')) + '</b></div>' +
      '<div><em>' + esc(L('内存', 'Memory')) + ' \u00b7 ' + esc(L('主进程 / 整树', 'main / tree')) + '</em><b data-metric="mem">' + esc(metricText('mem')) + '</b></div>' +
      '<div><em>' + esc(T('aboutCpu')) + '</em><b data-metric="cpu">' + esc(metricText('cpu')) + '</b></div></div>';
    h += '<div class="cx" style="margin-top:18px">';
    h += cl(lab('promiseTitle'), '<span class="badge ink">' + esc(T('promiseAudit')) + '</span>');
    h += cl(lab('privacyTitle'),
      '<span class="badge ink">' + esc(T('aboutNetVal')) + '</span>');
    h += cl(lab('aboutCheck'), '<div class="upd" data-upd>' + updBody() + '</div>');
    h += '</div>';
    h += '</section>';
    return h;
  }

  /* ---------------- document ---------------- */
  function renderDoc() {
    var pinnedCount = RP.pinned().length;
    var now = new Date();
    var stamp = now.getFullYear() + '.' + ('0' + (now.getMonth() + 1)).slice(-2) + '.' + ('0' + now.getDate()).slice(-2);
    var h = '<div class="kick"><i></i>PORCELAIN<i></i>' + esc(T('appName')) + '<i></i>WHITE PAPER, BLACK TYPE</div>' +
      '<h1 class="title">' + esc(T('settingsTitle')) + '</h1>' +
      '<div class="fmeta"><span>' + esc(T('devicesN', { n: RP.visible().length })) + '</span>' +
      '<span>' + esc(T('pinnedN', { n: pinnedCount })) + '</span><span>' + esc(stamp + ' ' + RP.time()) + '</span></div>';
    h += secDevices() + secLook() + secWidget() + secAlert() + secRead() + secGeneral() + secStats() + secAbout();
    h += '<div class="foot"><div class="kb"><span><kbd>Esc</kbd> ' + esc(T('close')) + '</span>' +
      '<span><kbd>Tab</kbd> ' + esc(L('按顺序走完每一行', 'walks every row in order')) + '</span></div>' +
      '</div>';
    return h;
  }
  function renderMargin() {
    var nav = document.getElementById('marginNav');
    if (nav) {
      nav.innerHTML = SECTIONS.map(function (s) {
        return '<a href="#' + s[0] + '" data-act="jump" data-v="' + s[0] + '" data-k="j:' + s[0] + '" data-sec="' + s[0] + '">' +
          '<b>' + s[2] + '</b><span>' + esc(T(s[1])) + '</span></a>';
      }).join('');
    }
    var lang = RP.lang;
    var btns = document.querySelectorAll('.lang button');
    for (var i = 0; i < btns.length; i++) {
      var hit = btns[i].getAttribute('data-v') === lang;
      btns[i].classList.toggle('on', hit);
      btns[i].setAttribute('aria-pressed', hit ? 'true' : 'false');
    }
    var badge = document.getElementById('roBadge');
    if (badge) badge.textContent = T('readOnlyBadge');
    // The stamp's label follows the page language; the ESC hint never changes.
    var closeBtn = document.getElementById('closeBtn');
    if (closeBtn) {
      closeBtn.setAttribute('aria-label', L('关闭设置（Esc）', 'Close settings (Esc)'));
      closeBtn.setAttribute('title', L('关闭设置（Esc）', 'Close settings (Esc)'));
      var closeLabel = document.getElementById('closeLabel');
      if (closeLabel) closeLabel.textContent = L('关闭', 'Close');
      var minBtn = document.getElementById('minBtn');
      if (minBtn) {
        minBtn.setAttribute('aria-label', L('最小化设置', 'Minimize settings'));
        minBtn.setAttribute('title', L('最小化设置', 'Minimize settings'));
        var minLabel = document.getElementById('minLabel');
        if (minLabel) minLabel.textContent = L('最小化', 'Minimize');
      }
    }
  }

  function render() {
    if (!ui.boot || ui.fatal) return;
    document.documentElement.lang = RP.lang;
    document.body.classList.toggle('reduce', on('reduceMotion'));
    var scroller = document.getElementById('docScroll');
    var keepTop = scroller ? scroller.scrollTop : 0;
    var ae = document.activeElement;
    ui.focusKey = ae && ae.getAttribute ? ae.getAttribute('data-k') : null;
    var doc = document.getElementById('doc');
    if (doc) doc.innerHTML = renderDoc();
    ensureAlertActions();
    renderMargin();
    if (scroller) scroller.scrollTop = keepTop;
    // #doc was just rebuilt: re-anchor the persistent widget frame over its slot,
    // and the six specimen frames over theirs.
    syncWidgetPreview();
    paintCards();
    renderWizard();
    bindRules();
    restoreFocus();
    updateCurrent();
  }
  function restoreFocus() {
    if (ui.renaming) {
      var input = document.getElementById('renameInput');
      if (input) {
        input.focus({ preventScroll: true });
        if (!ui.renameFocused) { input.select(); ui.renameFocused = true; }
        return;
      }
    }
    ui.renameFocused = false;
    if (!ui.focusKey) return;
    var target = document.querySelector('[data-k="' + ui.focusKey + '"]');
    ui.focusKey = null;
    if (target && target.focus) target.focus({ preventScroll: true });
  }

  /* ---------------- chapter rules + current section ---------------- */
  var observer = null;
  function bindRules() {
    var rules = document.querySelectorAll('.ch-rule');
    var still = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (still || !window.IntersectionObserver) {
      for (var i = 0; i < rules.length; i++) rules[i].classList.add('sig-rule');
      return;
    }
    if (observer) observer.disconnect();
    var scroller = document.getElementById('docScroll');
    observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (!en.isIntersecting) return;
        ruleSeen[en.target.getAttribute('data-ch')] = true;
        en.target.classList.add('sig-rule');
        observer.unobserve(en.target);
      });
    }, { root: scroller || null, rootMargin: '-6% 0px -70% 0px', threshold: 0 });
    for (var j = 0; j < rules.length; j++) {
      if (ruleSeen[rules[j].getAttribute('data-ch')]) rules[j].classList.add('sig-rule');
      else observer.observe(rules[j]);
    }
  }
  var currentFrame = 0;
  function updateCurrent() {
    var scroller = document.getElementById('docScroll');
    if (!scroller) return;
    var top = scroller.getBoundingClientRect().top;
    var best = SECTIONS[0][0];
    for (var i = 0; i < SECTIONS.length; i++) {
      var el = document.getElementById(SECTIONS[i][0]);
      if (!el) continue;
      if (el.getBoundingClientRect().top - top <= 80) best = SECTIONS[i][0];
    }
    /* The last chapter is shorter than the pane, so its heading can never reach
       the reading line. Reaching the bottom of the scroll means the last chapter. */
    var maxScroll = scroller.scrollHeight - scroller.clientHeight;
    if (maxScroll > 0 && scroller.scrollTop >= maxScroll - 2) best = SECTIONS[SECTIONS.length - 1][0];
    var previous = ui.cur;
    ui.cur = best;
    RP.settingsPage(best);
    var links = document.querySelectorAll('.margin a');
    for (var k = 0; k < links.length; k++) {
      var isOn = links[k].getAttribute('data-sec') === best;
      links[k].classList.toggle('on', isOn);
      /* The margin shows the section by colour only; screen readers need the
         state on the element (the other two skins already do this). */
      if (isOn) links[k].setAttribute('aria-current', 'true');
      else links[k].removeAttribute('aria-current');
    }
    if (best === 'about' && previous !== 'about') loadMetrics();
  }
  function onScroll() {
    if (currentFrame) return;
    currentFrame = window.requestAnimationFrame(function () { currentFrame = 0; updateCurrent(); });
  }
  function jump(id) {
    var el = document.getElementById(id);
    if (!el) return;
    var still = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    try { el.scrollIntoView({ block: 'start', behavior: still ? 'auto' : 'smooth' }); }
    catch (e) { el.scrollIntoView(); }
    ui.cur = id;
    RP.settingsPage(id);
    if (id === 'about') loadMetrics();
    updateCurrent();
  }

  /* ---------------- metrics (About) ---------------- */
  function applyMetrics() {
    var nodes = document.querySelectorAll('[data-metric]');
    for (var i = 0; i < nodes.length; i++) {
      nodes[i].textContent = metricText(nodes[i].getAttribute('data-metric'));
    }
  }
  function loadMetrics() {
    if (ui.metricsBusy) return;
    ui.metricsBusy = true;
    ui.metricsState = 1;
    var p;
    try { p = RP.appMetrics(); } catch (e) { ui.metricsBusy = false; ui.metricsState = 3; applyMetrics(); return; }
    if (!p || !p.then) { ui.metricsBusy = false; ui.metricsState = 3; applyMetrics(); return; }
    p.then(function (m) {
      ui.metricsBusy = false; ui.metrics = m || null; ui.metricsState = 2; applyMetrics();
      if (!ui.metricsSettled) {
        ui.metricsSettled = true;
        window.setTimeout(loadMetrics, 1800);
      }
    },
      function () { ui.metricsBusy = false; ui.metrics = null; ui.metricsState = 3; applyMetrics(); });
  }

  /* ---------------- clipboard ---------------- */


  /* ---------------- adapt wizard ----------------
     One printed form, three steps, all wired to the real commands
     (RP.scan / RP.wizardParseCapture / RP.wizardFinish / RP.wizardSet).
     A failed call prints its real reason in the sheet; nothing is invented. */

  var WIZ = {
    open: false,
    step: 1,
    deviceId: null,
    probeId: null,
    path: null,
    hours: 6,
    hoursOk: true,
    captureText: '',
    capture: null,
    captureMsg: '',
    captureKind: '',
    parsing: false,
    scanning: false,
    scan: null,
    scanError: '',
    busy: false,
    applied: false,
    error: '',
    copied: false
  };

  function wizRoot() {
    var node = document.getElementById('vovwiz');
    if (!node) {
      node = document.createElement('div');
      node.id = 'vovwiz';
      node.className = 'vovwiz';
      document.body.appendChild(node);
    }
    return node;
  }

  function wizTrustKey(trust) {
    return trust === 'verified' ? 'trustVerified'
      : trust === 'documented' ? 'trustDocumented'
        : trust === 'estimated' ? 'trustEstimated' : 'trustUnknown';
  }

  function wizProtoText(code) {
    if (code === 'asus-omni') return 'ASUS Omni';
    if (code === 'hidpp') return 'HID++';
    if (code === 'hid-battery') return L('标准 HID 电池', 'Standard HID battery');
    if (code === 'unsupported') return L('不支持', 'Unsupported');
    return String(code || '');
  }

  function wizHoursValue(raw) {
    var value = Number(raw);
    return isFinite(value) && value >= 1 && value <= 200 ? value : null;
  }

  /* Documented estimate rule (12-hour reference runtime) shared by the three
     skins; stored as trust = estimated and labelled as an estimate. */
  function wizEstPct(hours) {
    return Math.max(1, Math.min(96, Math.round(hours / 12 * 100)));
  }

  function wizProbe() {
    var list = (WIZ.scan && WIZ.scan.devices) || [];
    for (var i = 0; i < list.length; i++) if (list[i].id === WIZ.probeId) return list[i];
    return null;
  }

  function wizName() {
    if (WIZ.deviceId) {
      var device = RP.byId(WIZ.deviceId);
      if (device) return RP.nameOf(device);
    }
    var probe = wizProbe();
    return probe ? String(probe.product || probe.id || '') : '';
  }

  function wizReading() {
    if (WIZ.path === 'capture') {
      if (WIZ.capture && WIZ.capture.ok && typeof WIZ.capture.battery === 'number') {
        return { battery: Math.max(0, Math.min(100, Math.round(WIZ.capture.battery))), trust: 'verified' };
      }
      return null;
    }
    if (WIZ.path === 'estimate' && wizHoursValue(WIZ.hours) != null) {
      return { battery: wizEstPct(WIZ.hours), trust: 'estimated' };
    }
    return null;
  }

  function wizPathLabel() {
    return WIZ.path === 'estimate' ? T('wizPathEstimate')
      : WIZ.path === 'capture' ? T('wizPathCapture')
        : WIZ.path === 'ai' ? T('wizPathAi') : T('wizStep2');
  }

  function wizSavedPath() {
    if (WIZ.path) return wizPathLabel();
    return T(['wizStep1', 'wizStep2', 'wizStep3'][Math.max(0, Math.min(2, WIZ.step - 1))]);
  }

  function wizCanNext() {
    if (WIZ.busy || WIZ.parsing || WIZ.scanning) return false;
    if (WIZ.step === 1) return !!(WIZ.deviceId || WIZ.probeId);
    if (WIZ.step === 2) {
      if (!WIZ.path) return false;
      if (WIZ.path === 'estimate') return WIZ.hoursOk && wizHoursValue(WIZ.hours) != null;
      if (WIZ.path === 'capture') return !!(WIZ.capture && WIZ.capture.ok);
      return true;
    }
    return false;
  }

  function wizCanFinish() {
    return !WIZ.busy && !WIZ.parsing && wizReading() != null;
  }

  function wizPersist(patch) {
    var body = { step: WIZ.step };
    if (WIZ.deviceId) body.deviceId = WIZ.deviceId;
    body.path = WIZ.path || null;
    /* store.rs accepts 0..=168 hours while the wizard accepts 1..=200: a larger
       value stays in this session instead of being rejected by the write. */
    if (WIZ.hoursOk && WIZ.hours > 0 && WIZ.hours <= 168) body.hours = WIZ.hours;
    if (patch) Object.keys(patch).forEach(function (key) { body[key] = patch[key]; });
    return RP.wizardSet(body);
  }

/* While the sheet is open the document behind it is inert, so Tab walks the
     wizard controls only. Esc still closes the settings window. */
  function wizInert(on) {
    var shell = document.querySelector('.shell');
    if (shell) shell.inert = !!on;
  }

  function wizFocus(selector) {
    var node = wizRoot().querySelector(selector);
    if (!node || !node.focus) return;
    try { node.focus({ preventScroll: true }); } catch (error) { node.focus(); }
  }

  function openWizard(deviceId) {
    var saved = RP.wizard || {};
    WIZ.open = true;
    WIZ.step = Number(saved.step) >= 1 && Number(saved.step) <= 3 ? Number(saved.step) : 1;
    WIZ.path = saved.path === 'estimate' || saved.path === 'capture' || saved.path === 'ai' ? saved.path : null;
    WIZ.hours = wizHoursValue(saved.hours) || 6;
    WIZ.hoursOk = true;
    WIZ.deviceId = null;
    WIZ.probeId = null;
    WIZ.capture = null;
    WIZ.captureText = '';
    WIZ.captureMsg = '';
    WIZ.captureKind = '';
    WIZ.error = '';
    WIZ.applied = false;
    WIZ.busy = false;
    WIZ.copied = false;
    WIZ.scan = null;
    WIZ.scanError = '';
    WIZ.scanning = false;
    var want = deviceId || saved.deviceId || '';
    if (want && RP.byId(want)) WIZ.deviceId = want;
    if (!WIZ.deviceId) {
      var unreadable = RP.visible().filter(function (device) { return device.battery == null && RP.stateOf(device) !== 'wired'; });
      var first = unreadable[0] || RP.visible()[0] || RP.devices[0] || null;
      WIZ.deviceId = first ? first.id : null;
    }
    renderWizard();
    wizFocus('[data-k="w:scan"]');
  }

  function closeWizard() {
    WIZ.open = false;
    renderWizard();
  }

  function wizMove(delta) {
    if (WIZ.busy) return;
    var target = Math.max(1, Math.min(3, WIZ.step + delta));
    if (target === WIZ.step) return;
    WIZ.busy = true;
    WIZ.error = '';
    renderWizard();
    wizPersist({ step: target }).then(function () {
      WIZ.busy = false;
      WIZ.step = target;
      renderWizard();
      wizFocus('[data-k="w:next"]');
    }).catch(function (error) {
      WIZ.busy = false;
      WIZ.error = L('步骤没保存：', 'Step not saved: ') + errText(error);
      renderWizard();
    });
  }

  function wizScanOnce() {
    if (typeof RP.scan !== 'function') {
      return Promise.reject(new Error(L('rp.js 没有 RP.scan：扫描命令还没接进来',
        'rp.js has no RP.scan: the scan command is not wired yet')));
    }
    return Promise.resolve(RP.scan()).then(function (result) {
      WIZ.scan = result || { devices: [], errors: [] };
      return RP.reload().catch(function () { return null; });
    });
  }

  function wizDoScan() {
    if (WIZ.scanning) return;
    WIZ.scanning = true;
    WIZ.scanError = '';
    renderWizard();
    wizScanOnce().then(function () {
      WIZ.scanning = false;
      renderWizard();
      wizFocus('[data-k="w:scan"]');
    }).catch(function (error) {
      WIZ.scanning = false;
      WIZ.scanError = errText(error);
      renderWizard();
    });
  }

  function wizPickDevice(id) {
    if (!id) return;
    WIZ.deviceId = id;
    WIZ.probeId = null;
    WIZ.capture = null;
    WIZ.captureMsg = '';
    WIZ.captureKind = '';
    WIZ.applied = false;
    WIZ.error = '';
    renderWizard();
    wizPersist({ deviceId: id }).catch(function () { /* the step works unsaved too */ });
  }

  function wizPickProbe(id) {
    var list = (WIZ.scan && WIZ.scan.devices) || [];
    var probe = null;
    for (var i = 0; i < list.length; i++) if (list[i].id === id) probe = list[i];
    if (!probe || probe.protocol === 'unsupported') return;
    WIZ.probeId = id;
    WIZ.deviceId = probe.knownDeviceId && RP.byId(probe.knownDeviceId) ? probe.knownDeviceId : null;
    WIZ.capture = null;
    WIZ.captureMsg = '';
    WIZ.captureKind = '';
    WIZ.applied = false;
    WIZ.error = '';
    renderWizard();
    if (WIZ.deviceId) wizPersist({ deviceId: WIZ.deviceId }).catch(function () {});
  }

  function wizPickPath(path) {
    if (path !== 'estimate' && path !== 'capture' && path !== 'ai') return;
    WIZ.path = path;
    WIZ.error = '';
    renderWizard();
    wizPersist({ path: path }).catch(function () { /* the step works unsaved too */ });
    wizFocus('[data-act="wizHours"], [data-act="wizReport"], [data-act="wizCopy"]');
  }

  function wizSetHours(input) {
    var value = wizHoursValue(input ? input.value : WIZ.hours);
    WIZ.hoursOk = value != null;
    if (WIZ.hoursOk) WIZ.hours = value;
    var root = wizRoot();
    var preview = root.querySelector('[data-wz="preview"]');
    if (preview) preview.textContent = WIZ.hoursOk ? '\u2248 ' + wizEstPct(WIZ.hours) + '%' : '\u2014';
    var message = root.querySelector('[data-wz="hourserr"]');
    if (message) {
      message.textContent = WIZ.hoursOk ? '' : T('wizHoursRange');
      message.className = 'msg' + (WIZ.hoursOk ? '' : ' bad');
    }
    var next = root.querySelector('[data-act="wizNext"]');
    if (next) next.disabled = !wizCanNext();
  }

  function wizCommitHours(input) {
    var value = wizHoursValue(input ? input.value : WIZ.hours);
    WIZ.hoursOk = value != null;
    if (!WIZ.hoursOk) return;
    WIZ.hours = value;
    wizPersist({}).catch(function () { /* the session value still drives the estimate */ });
  }

  function wizParse() {
    if (WIZ.parsing) return;
    var input = wizRoot().querySelector('[data-act="wizReport"]');
    var text = input ? String(input.value || '') : WIZ.captureText;
    WIZ.captureText = text;
    WIZ.captureMsg = '';
    WIZ.captureKind = '';
    if (!text.trim()) {
      WIZ.capture = null;
      WIZ.captureMsg = T('wizCaptureEmpty');
      WIZ.captureKind = 'bad';
      renderWizard();
      wizFocus('[data-act="wizReport"]');
      return;
    }
    if (typeof RP.wizardParseCapture !== 'function') {
      WIZ.capture = null;
      WIZ.captureMsg = L('rp.js 没有 RP.wizardParseCapture：解析命令还没接进来',
        'rp.js has no RP.wizardParseCapture: the parse command is not wired yet');
      WIZ.captureKind = 'bad';
      renderWizard();
      return;
    }
    WIZ.parsing = true;
    WIZ.error = '';
    renderWizard();
    Promise.resolve(RP.wizardParseCapture(text)).then(function (result) {
      WIZ.parsing = false;
      WIZ.capture = result || null;
      if (result && result.ok && typeof result.battery === 'number') {
        WIZ.captureMsg = T('wizRealRead', { pct: Math.round(result.battery) });
        WIZ.captureKind = 'ok';
      } else {
        WIZ.captureMsg = T('wizCaptureFail', {
          reason: String((result && result.reason) || L('未知原因', 'unknown reason'))
        });
        WIZ.captureKind = 'bad';
      }
      renderWizard();
      wizFocus('[data-act="wizParse"]');
    }).catch(function (error) {
      WIZ.parsing = false;
      WIZ.capture = null;
      WIZ.captureMsg = T('wizCaptureFail', { reason: errText(error) });
      WIZ.captureKind = 'bad';
      renderWizard();
    });
  }

  function wizPromptText() {
    var probe = wizProbe();
    var device = WIZ.deviceId ? RP.byId(WIZ.deviceId) : null;
    var vidpid = (device && device.vidpid) || (probe && probe.vidpid) || '';
    return 'Adapt a 2.4 GHz device battery report for VOV. VOV is read-only.\n' +
      'Device: ' + (wizName() || 'unknown receiver') + (vidpid ? ' (' + vidpid + ')' : '') + '\n' +
      'VOV only ever sends queries: never write lighting, DPI, polling rate, macros or firmware.\n' +
      'Give me, in order:\n' +
      '1) which HID collection and usage page to open for this receiver;\n' +
      '2) a byte-level decode of one report that carries the battery level, including where the charging flag lives;\n' +
      '3) a provider skeleton that answers one reading at a time and rejects any report it does not recognise.';
  }

  function wizCopy() {
    var text = wizPromptText();
    var ok = function () {
      WIZ.copied = true;
      toast(L('已复制', 'COPIED'), T('wizCopyPrompt'), T('saved'));
      renderWizard();
      wizFocus('[data-act="wizCopy"]');
    };
    var bad = function (why) {
      WIZ.error = L('复制失败：', 'Copy failed: ') + errText(why);
      renderWizard();
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(ok, function () { wizCopyFallback(text, ok, bad); });
      return;
    }
    wizCopyFallback(text, ok, bad);
  }

  function wizCopyFallback(text, ok, bad) {
    try {
      var area = document.createElement('textarea');
      area.value = text;
      area.setAttribute('readonly', '');
      area.style.position = 'fixed';
      area.style.left = '-9999px';
      area.style.top = '0';
      document.body.appendChild(area);
      area.select();
      var done = document.execCommand('copy');
      document.body.removeChild(area);
      if (done) ok();
      else bad('execCommand("copy") returned false');
    } catch (error) {
      bad(error);
    }
  }

  function wizApply() {
    if (WIZ.busy) return;
    var reading = wizReading();
    if (!reading) {
      WIZ.error = T('wizVerifyFail');
      renderWizard();
      return;
    }
    if (typeof RP.wizardFinish !== 'function') {
      WIZ.error = L('rp.js 没有 RP.wizardFinish：写入命令还没接进来',
        'rp.js has no RP.wizardFinish: the write command is not wired yet');
      renderWizard();
      return;
    }
    WIZ.busy = true;
    WIZ.error = '';
    renderWizard();
    Promise.resolve(RP.wizardFinish({
      deviceId: WIZ.deviceId || null,
      probeId: WIZ.probeId || null,
      battery: reading.battery,
      hours: WIZ.hoursOk ? WIZ.hours : 0,
      path: WIZ.path
    })).then(function () {
      WIZ.busy = false;
      WIZ.applied = true;
      WIZ.step = 1;
      WIZ.capture = null;
      WIZ.captureText = '';
      WIZ.captureMsg = '';
      WIZ.captureKind = '';
      WIZ.error = '';
      renderWizard();
      toast(L('已写入', 'WRITTEN'), T('wizApplied'), wizName());
      wizPersist({ step: 1 }).catch(function () { /* the device row is already written */ });
      wizFocus('[data-k="w:next"]');
    }).catch(function (error) {
      WIZ.busy = false;
      WIZ.error = L('写入失败：', 'Write failed: ') + errText(error);
      renderWizard();
    });
  }

  /* ---------- wizard markup ---------- */

  function wizSteps() {
    var items = [[1, 'wizStep1'], [2, 'wizStep2'], [3, 'wizStep3']];
    return '<div class="psteps">' + items.map(function (item) {
      var on = WIZ.step === item[0];
      var done = WIZ.step > item[0];
      return '<div class="' + (on ? 'on' : done ? 'done' : '') + '"><b>' +
        (done ? '\u2713' : String(item[0])) + '</b><span>' + esc(T(item[1])) + '</span></div>';
    }).join('') + '</div>';
  }

  function wizDeviceRow(device) {
    var on = WIZ.deviceId === device.id && !WIZ.probeId;
    var br = RP.brandOf(device);
    var pct = RP.fmtPct(device);
    var meta = [RP.typeLabel(device), device.provider || '', pct === '\u2014' ? L('读不到', 'no reading') : (pct === '\u221e' ? pct : pct + '%')];
    return '<button type="button" class="prow' + (on ? ' on' : '') + '" data-act="wizDev" data-v="' + esc(device.id) +
      '" data-k="w:dev:' + esc(device.id) + '" aria-pressed="' + on + '">' +
      '<span class="radio">' + (on ? '<i></i>' : '') + '</span>' +
      '<span class="lg" style="--bc:' + esc(br.color) + '">' + RP.brandMark(device.brand, 15) + '</span>' +
      '<span class="ptx"><b>' + esc(RP.nameOf(device)) +
      (device.hidden ? ' <em class="wflag">' + esc(L('已隐藏', 'hidden')) + '</em>' : '') + '</b>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span></span>' +
      '<span class="wtr">' + esc(T(wizTrustKey(device.trust))) + '</span></button>';
  }

  function wizProbeRow(probe) {
    var on = WIZ.probeId === probe.id;
    var unsupported = probe.protocol === 'unsupported';
    var known = probe.knownDeviceId ? RP.byId(probe.knownDeviceId) : null;
    var meta = [wizProtoText(probe.protocol)];
    if (probe.vidpid) meta.push(probe.vidpid);
    if (probe.battery != null) meta.push(Math.round(probe.battery) + '%');
    if (known) meta.push(L('设备表里已有', 'already in the device list'));
    return '<button type="button" class="prow probe' + (on ? ' on' : '') + '" data-act="wizProbe" data-v="' + esc(probe.id) +
      '" data-k="w:probe:' + esc(probe.id) + '" aria-pressed="' + on + '"' +
      (unsupported ? ' disabled aria-disabled="true"' : '') + '>' +
      '<span class="radio">' + (on ? '<i></i>' : '') + '</span>' +
      '<span class="lg plain">' + RP.brandMark(String(probe.brand || '').toLowerCase(), 15) + '</span>' +
      '<span class="ptx"><b>' + esc(probe.product || probe.id) + '</b>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span>' +
      (probe.note ? '<span class="wnote">' + esc(probe.note) + '</span>' : '') + '</span>' +
      '<span class="wtr">' + esc(unsupported ? L('不支持', 'Unsupported') : wizProtoText(probe.protocol)) + '</span></button>';
  }

  function wizScanStatus() {
    if (WIZ.scanning) {
      return '<span class="msg" role="status">' + esc(T('scanRunning', {
        n: (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0
      })) + '</span>';
    }
    if (WIZ.scanError) {
      return '<span class="msg bad" role="status">' + esc(T('wizScanFail', { reason: WIZ.scanError })) + '</span>';
    }
    if (!WIZ.scan) return '';
    var found = (WIZ.scan.devices || []).length;
    var out = '<span class="msg' + (found ? '' : ' bad') + '" role="status">' +
      esc(found ? T('wizScanFound', { n: found }) : T('wizScanNone')) + '</span>';
    if (WIZ.scan.errors && WIZ.scan.errors.length) {
      out += '<span class="msg bad">' + esc(WIZ.scan.errors.join(' \u00b7 ')) + '</span>';
    }
    return out;
  }

  function wizStepOne() {
    var probes = (WIZ.scan && WIZ.scan.devices) || [];
    var rows = RP.devices.map(wizDeviceRow).join('');
    if (!RP.devices.length) rows = '<div class="wempty">' + esc(T('noDevicesHint')) + '</div>';
    var detected = probes.length
      ? probes.map(wizProbeRow).join('')
      : (WIZ.scan ? '<div class="wempty">' + esc(T('wizScanNone')) + '</div>' : '');
    return '<div class="plist">' + rows + '</div>' +
      '<div class="wgrp"><span>' + esc(T('wizDetected')) + '</span><em>' + esc(T('wizProto')) + '</em></div>' +
      (detected ? '<div class="plist">' + detected + '</div>' : detected) +
      '<div class="wscan"><button type="button" class="btn" data-act="wizScan" data-k="w:scan"' +
      (WIZ.scanning ? ' disabled' : '') + '>' +
      esc(WIZ.scanning ? T('scanRunning', { n: probes.length }) : T('rescan')) + '</button>' + wizScanStatus() + '</div>' +
      '<p class="whint">' + esc(T('addDeviceHint')) + '</p>';
  }

  function wizStepTwo() {
    var paths = [
      ['estimate', T('wizPathEstimate'), T('wizPathEstimateSub'), false],
      ['capture', T('wizPathCapture'), T('wizPathCaptureSub'), true],
      ['ai', T('wizPathAi'), T('wizPathAiSub'), false]
    ];
    var head = '<div class="popts">' + paths.map(function (item, index) {
      var on = WIZ.path === item[0];
      return '<button type="button" class="opt' + (on ? ' on' : '') + '" data-act="wizPath" data-v="' + item[0] +
        '" data-k="w:path:' + item[0] + '" aria-pressed="' + on + '">' +
        '<span class="on-no">0' + (index + 1) + '</span>' +
        '<span class="otx"><b>' + esc(item[1]) + (item[3] ? '<em>' + esc(T('wizRecommended')) + '</em>' : '') + '</b>' +
        '<span>' + esc(item[2]) + '</span></span>' +
        '<span class="radio">' + (on ? '<i></i>' : '') + '</span></button>';
    }).join('') + '</div>';

    var body = '';
    if (WIZ.path === 'estimate') {
      body = '<div class="wbox"><p>' + esc(T('wizEstimateBody')) + '</p>' +
        '<label class="flabel" for="wizHours">' + esc(T('wizHours')) + '</label>' +
        '<div class="wf"><input class="ul" id="wizHours" type="number" min="1" max="200" step="1" value="' +
        esc(WIZ.hoursOk ? WIZ.hours : '') + '" data-act="wizHours" data-k="w:hours" aria-label="' + esc(T('wizHours')) +
        '" aria-describedby="wizHoursErr">' +
        '<span class="wprev" data-wz="preview">' + (WIZ.hoursOk ? '\u2248 ' + wizEstPct(WIZ.hours) + '%' : '\u2014') + '</span></div>' +
        '<span class="msg' + (WIZ.hoursOk ? '' : ' bad') + '" id="wizHoursErr" data-wz="hourserr" role="status">' +
        (WIZ.hoursOk ? '' : esc(T('wizHoursRange'))) + '</span></div>';
    } else if (WIZ.path === 'capture') {
      body = '<div class="wbox"><p>' + esc(T('wizCaptureBody')) + '</p>' +
        '<label class="flabel" for="wizReport">REPORT</label>' +
        '<textarea class="wa" id="wizReport" rows="3" data-act="wizReport" data-k="w:report" placeholder="0x02 06 00 ..." aria-label="' +
        esc(L('HID 报文', 'HID report')) + '">' + esc(WIZ.captureText) + '</textarea>' +
        '<div class="wf"><button type="button" class="btn" data-act="wizParse" data-k="w:parse"' +
        (WIZ.parsing ? ' disabled' : '') + '>' +
        esc(WIZ.parsing ? L('解析中…', 'Parsing…') : L('解析', 'Parse')) + '</button>' +
        '<span class="msg' + (WIZ.captureKind ? ' ' + WIZ.captureKind : '') + '" role="status">' + esc(WIZ.captureMsg) + '</span></div>' +
        (WIZ.capture && WIZ.capture.example && WIZ.captureKind === 'bad'
          ? '<pre class="wex" aria-label="' + esc(L('示例报文', 'Example report')) + '">' + esc(WIZ.capture.example) + '</pre>'
          : '') +
        '</div>';
    } else if (WIZ.path === 'ai') {
      body = '<div class="wbox"><p>' + esc(T('wizAiBody')) + '</p>' +
        '<label class="flabel" for="wizPrompt">PROMPT</label>' +
        '<textarea class="wa wmono" id="wizPrompt" rows="5" readonly data-act="wizPrompt" data-k="w:prompt" aria-label="' +
        esc(T('wizCopyPrompt')) + '">' + esc(wizPromptText()) + '</textarea>' +
        '<div class="wf"><button type="button" class="btn" data-act="wizCopy" data-k="w:copy">' + esc(T('wizCopyPrompt')) +
        '</button><span class="msg ok" role="status">' + esc(WIZ.copied ? T('saved') : '') + '</span></div></div>';
    }
    return head + body;
  }

  function wizStepThree() {
    var reading = wizReading();
    var out = '<div class="wbox wfirst"><p>' + esc(T('wizVerify')) + '</p>';
    if (reading) {
      out += '<div class="done"><b>' + reading.battery + '<u>%</u></b>' +
        '<span>' + esc(T('wizTrust', { t: T(wizTrustKey(reading.trust)) })) + '</span>' +
        '<p>' + esc(T('wizDoneBody')) + '</p></div>';
    } else {
      out += '<p class="msg bad" role="status">' + esc(T('wizVerifyFail')) + '</p>';
    }
    out += '<p class="whint">' + esc(T('trustHint')) + '</p></div>';
    return out;
  }

  function wizMarkup() {
    var body = WIZ.step === 1 ? wizStepOne() : WIZ.step === 2 ? wizStepTwo() : wizStepThree();
    var stamp = WIZ.step === 3 && wizReading() ? '<span class="stamp prc-stamp">' + esc(L('已就绪', 'READY')) + '</span>' : '';
    var sel = WIZ.deviceId ? RP.byId(WIZ.deviceId) : null;
    var who = '<span class="mini wzwho">' + (sel ? brandMark(sel, 12) : '') +
      esc(wizName() || T('wizPick')) + '</span>';
    var foot = '<div class="pfoot">' + who + '<span class="sp"></span>' +
      '<button type="button" class="btn" data-act="wizClose" data-k="w:cancel">' + esc(T('wizCancel')) + '</button>' +
      (WIZ.step > 1
        ? '<button type="button" class="btn" data-act="wizBack" data-k="w:back"' + (WIZ.busy ? ' disabled' : '') + '>' +
          esc(T('wizPrev')) + '</button>'
        : '') +
      (WIZ.step < 3
        ? '<button type="button" class="btn solid" data-act="wizNext" data-k="w:next"' + (wizCanNext() ? '' : ' disabled') + '>' +
          esc(T('wizNext')) + '</button>'
        : '<button type="button" class="btn solid" data-act="wizFinish" data-k="w:finish"' + (wizCanFinish() ? '' : ' disabled') + '>' +
          esc(WIZ.busy ? L('写入中…', 'Writing…') : T('wizFinish')) + '</button>') +
      stamp + '</div>';
    return '<div class="paper prc-ink" role="dialog" aria-modal="true" aria-label="' + esc(T('wizTitle')) + '">' +
      '<div class="ph"><div class="phd"><div class="kick"><i></i>FORM 09 / ADAPTATION</div>' +
      '<h3>' + esc(T('wizTitle')) + '</h3></div>' +
      '<button type="button" class="iconbtn" data-act="wizClose" data-k="w:x" aria-label="' + esc(T('close')) + '">\u2715</button></div>' +
      wizSteps() +
      '<div class="psave"><i></i>' + esc(T('wizSaved', { n: WIZ.step, p: wizSavedPath() })) + '</div>' +
      (WIZ.applied ? '<div class="wapplied" role="status">' + esc(T('wizApplied')) + '</div>' : '') +
      (WIZ.error ? '<div class="werr" role="status">' + esc(WIZ.error) + '</div>' : '') +
      '<div class="pbody">' + body + '</div>' + foot + '</div>';
  }

  function renderWizard() {
    var root = wizRoot();
    if (!WIZ.open) {
      root.className = 'vovwiz';
      root.innerHTML = '';
      wizInert(false);
      return;
    }
    root.className = 'vovwiz on';
    wizInert(true);
    var scrolled = 0;
    var body = root.querySelector('.pbody');
    if (body) scrolled = body.scrollTop;
    root.innerHTML = wizMarkup();
    body = root.querySelector('.pbody');
    if (body) body.scrollTop = scrolled;
  }

  /* ---------------- actions ---------------- */
  function toggleKey(key, def) { commit(key, !onDef(key, def), key); }
  function segWrite(key, raw) {
    if (key === 'langSet') {
      var p = RP.setLang(raw);
      if (p && p.then) p.then(null, function (e) { setMsg('lang', L('语言写入失败：', 'Language write failed: ') + errText(e), 'bad'); });
      return;
    }
    if (key === 'statsDays') { ui.statsDays = String(raw) === '14' ? 14 : 7; render(); return; }
    var value = NUMKEYS[key] ? parseInt(raw, 10) : raw;
    if (NUMKEYS[key] && isNaN(value)) return;
    if (key === 'threshold' || key === 'refreshMin') { commit(key, value, key); render(); return; }
    commit(key, value, key);
  }
  var rescanClearTimer = 0;
  function scheduleRescanClear() {
    if (rescanClearTimer) clearTimeout(rescanClearTimer);
    rescanClearTimer = setTimeout(function () {
      rescanClearTimer = 0;
      setMsg('rescan', '', '');
    }, 3000);
  }
  function doRescan() {
    setMsg('rescan', T('scanRunning', { n: 0 }), '');
    wizScanOnce().then(function () {
      var found = (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0;
      setMsg('rescan', found ? T('wizScanFound', { n: found }) : T('wizScanNone'), found ? 'ok' : 'bad');
      scheduleRescanClear();
    }, function (error) {
      setMsg('rescan', T('wizScanFail', { reason: errText(error) }), 'bad', 'rescan');
      scheduleRescanClear();
    });
  }
  function doWizard() {
    openWizard();
  }
  function doRefresh() {
    var p;
    try { p = RP.refresh(); } catch (e) {
      setMsg('readNow', L('这次没有读到任何设备：', 'Nothing was read this time: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function () {
      setMsg('readNow', L('已刷新。', 'Refreshed.'), 'ok');
    }, function (e) {
      var last = RP.lastRead ? T('readLast', { t: RP.time(RP.lastRead), ms: RP.lastReadMs }) : '\u2014';
      setMsg('readNow', L('本次未读取（保留上次结果：' + last + '）。原因：',
        'Nothing read this time (last kept: ' + last + '). Reason: ') + errText(e), 'bad', 'readNow');
    });
  }
  function doReset() {
    var p;
    try { p = RP.resetPrefs(); } catch (e) {
      setMsg('reset', L('恢复失败：', 'Reset failed: ') + errText(e), 'bad');
      return;
    }
    ui.resetArmed = false;
    if (!p || !p.then) return;
    p.then(function () {
      setMsg('reset', '', '');
      toast(L('已恢复默认', 'DEFAULTS RESTORED'), T('resetDefaults'), L('每个偏好都回到出厂值，皮肤也一起回到出厂设置。', 'Every preference is back to its factory value, skin included.'));
      render();
    }, function (e) {
      setMsg('reset', L('恢复失败：', 'Recovery failed: ') + errText(e), 'bad');
      render();
    });
  }
  /* ---------------- update check ----------------
     The one networked feature, and it belongs to the shell: this page draws the
     UpdateStatus it is handed and calls updateCheck / updateApply. Every word on
     the row comes from a real field (state / latest / bytes / checkedAt / error),
     and a failed attempt always lands on a button that can be pressed again — no
     state spins forever, and a window that was closed recovers through
     updateState. */
  var UP = { status: null, listening: false };

  function updApi() {
    return !!(RP && typeof RP.updateCheck === 'function' && typeof RP.updateApply === 'function' &&
      typeof RP.updateState === 'function');
  }
  function updBytes(n) {
    var v = Number(n);
    if (!isFinite(v) || v < 0) v = 0;
    if (v < 1024) return v + ' B';
    if (v < 1048576) return (v / 1024).toFixed(1) + ' KB';
    return (v / 1048576).toFixed(1) + ' MB';
  }
  function updPct(s) {
    var size = Number(s && s.sizeBytes);
    if (!isFinite(size) || size <= 0) return null;
    return Math.max(0, Math.min(100, Math.round((Number(s.downloadedBytes) || 0) / size * 100)));
  }
  function updLine(kind, text) {
    return '<span class="upd-st' + (kind ? ' ' + kind : '') + '">' + esc(text) + '</span>';
  }
  function updVerNow() {
    var s = UP.status || {};
    return s.current || (RP.app || {}).version || '';
  }
  /* The update actions are the only controls inside this block, and paintUpdate()
     replaces the block in place — so each one carries a stable focus key. */
  function updBtn(act, text, cls) {
    return '<button type="button" class="btn ' + (cls || '') + '" data-act="' + act +
      '" data-k="u:' + act + '">' + esc(text) + '</button>';
  }

  /* One block per state. Each says what the shell is doing and, where there is
     something to press, exactly one primary action. */
  function updBody() {
    if (!updApi()) {
      return '<div class="upd-h">' + updLine('bad', L(
        '这一版外壳没有开放更新通道，所以这一行不会假装检查过。',
        'This shell build exposes no update channel, so this row will not pretend to have checked.')) + '</div>';
    }
    var s = UP.status || { state: 'idle' };
    var st = s.state || 'idle';
    var cur = updVerNow();
    var h = '<div class="upd-h">';
    var bar = '';
    var acts = '';
    if (st === 'checking') {
      h += updLine('live', L('正在检查最新发行版…', 'Checking the latest release…'));
      bar = '<span class="upd-bar live" aria-hidden="true"><i></i></span>';
    } else if (st === 'available') {
      // The number only appears when the shell named one; an em dash would read
      // like a broken value next to a sentence that already says "available".
      if (s.latest) h += '<b class="upd-ver">' + esc(s.latest) + '</b>';
      h += updLine('ok', L('新版本可用；当前 ' + cur + '。', 'A newer release is available; you are on ' + cur + '.'));
      acts = updBtn('updateApply', L('下载并安装', 'Download and install'), 'solid') +
        updBtn('checkUpdate', L('再检查一次', 'Check again'));
    } else if (st === 'downloading') {
      var pct = updPct(s);
      h += updLine('live', pct === null
        ? L('已下载 ' + updBytes(s.downloadedBytes) + '（总大小未知）。',
          'Downloaded ' + updBytes(s.downloadedBytes) + ' (total size unknown).')
        : L('已下载 ' + updBytes(s.downloadedBytes) + ' / ' + updBytes(s.sizeBytes) + '（' + pct + '%）。',
          'Downloaded ' + updBytes(s.downloadedBytes) + ' / ' + updBytes(s.sizeBytes) + ' (' + pct + '%).'));
      bar = '<span class="upd-bar" aria-hidden="true"><i style="width:' + (pct === null ? 10 : pct) + '%"></i></span>';
    } else if (st === 'ready') {
      h += updLine('ok', L('下载完成，正在安装…', 'Downloaded; installing…'));
      bar = '<span class="upd-bar" aria-hidden="true"><i style="width:100%"></i></span>';
    } else if (st === 'installing') {
      h += updLine('live', L('正在安装，VOV 会自动重启。', 'Installing now; VOV restarts itself.'));
      bar = '<span class="upd-bar" aria-hidden="true"><i style="width:100%"></i></span>';
    } else if (st === 'latest') {
      h += updLine('ok', L('已是最新（当前 ' + cur + '）。', 'Up to date (you are on ' + cur + ').'));
      acts = updBtn('checkUpdate', L('再检查一次', 'Check again'));
    } else if (st === 'failed') {
      h += updLine('bad', s.error ? String(s.error)
        : L('检查失败，外壳没有给出原因。', 'The check failed and the shell reported no reason.'));
      acts = updBtn('checkUpdate', L('重试', 'Retry'));
    } else {
      h += updLine('', L('还没有检查过。', 'Not checked yet.'));
      acts = updBtn('checkUpdate', T('aboutCheck'));
    }
    h += '</div>' + bar + '<div class="upd-a">' + acts + '</div>' +
      '<p class="upd-n">' + esc(L('只在检查与下载时访问 GitHub。', 'Reaches GitHub only while checking or downloading.')) +
      (s.checkedAt ? ' · ' + esc(L('检查于 ', 'checked at ') + RP.time(s.checkedAt)) : '') + '</p>';
    return h;
  }

  /* Repaint only this block: a download can emit many frames, and rebuilding the
     whole document for each of them would throw the reader's place away. */
  function paintUpdate() {
    var box = document.querySelector('[data-upd]');
    if (!box) return;
    var active = document.activeElement;
    var key = active && active.getAttribute ? active.getAttribute('data-k') : null;
    box.innerHTML = updBody();
    // Only this block's own buttons are restored: re-focusing a control from
    // elsewhere in the document would move the reader's focus.
    if (key && key.indexOf('u:') === 0) {
      var again = document.querySelector('[data-k="' + key + '"]');
      if (again && again.focus) again.focus({ preventScroll: true });
    }
  }
  /* The shell may hand over the status itself or the vov://update event that
     carries it (rp.js forwards the raw event to every listener), so both are
     accepted. Anything without a state leaves the row as it was — a payload that
     failed to serialize must not wipe a real status off the page. */
  function updAdopt(status) {
    if (status && status.payload && typeof status.payload === 'object') status = status.payload;
    if (!status || typeof status !== 'object' || !status.state) { paintUpdate(); return; }
    UP.status = status;
    paintUpdate();
  }
  function updFail(error) {
    UP.status = {
      state: 'failed', current: (RP.app || {}).version || '', latest: null, assetName: null,
      downloadedBytes: 0, sizeBytes: null, notes: null, publishedAt: null,
      error: errText(error), checkedAt: Date.now()
    };
    paintUpdate();
  }
  function updBegin(state) {
    UP.status = {
      state: state, current: (RP.app || {}).version || '', latest: null, assetName: null,
      downloadedBytes: 0, sizeBytes: null, notes: null, publishedAt: null, error: null
    };
    paintUpdate();
  }
  function doCheckUpdate() {
    if (!updApi()) { paintUpdate(); return; }
    updBegin('checking');
    var p;
    try { p = RP.updateCheck(); } catch (e) { updFail(e); return; }
    if (!p || !p.then) { updFail(new Error('E_UPDATE: the shell returned no status')); return; }
    p.then(updAdopt, updFail);
  }
  /* No local "starting" state: until the shell answers, the row keeps saying a
     newer release is available and the button stays pressable, so a request that
     never answers cannot leave the row spinning. */
  function doUpdateApply() {
    if (!updApi()) { paintUpdate(); return; }
    var p;
    try { p = RP.updateApply(); } catch (e) { updFail(e); return; }
    if (!p || !p.then) { updFail(new Error('E_UPDATE: the shell returned no status')); return; }
    p.then(updAdopt, updFail);
  }
  function doPetImport() {
    setMsg('petImport', L('打开文件选择…', 'Opening the picker…'), '');
    RP.pickPetImage().then(function () {
      setMsg('petImport', L('已换上新图片（PNG/GIF/WebP/JPEG，≤4 MB）', 'New image in place (PNG/GIF/WebP/JPEG, ≤4 MB)'), 'ok');
      render();
    }).catch(function (e) {
      var text = String((e && e.message) || e);
      setMsg('petImport', text.indexOf('cancelled') >= 0 ? L('已取消选择', 'Picker cancelled')
        : L('导入失败：', 'Import failed: ') + text, 'bad');
      render();
    });
  }
  function doPetClear() {
    RP.clearPetImage().then(function () {
      setMsg('petImport', L('已移除自定义图片', 'Custom image removed'), 'ok');
      render();
    }).catch(function (e) { setMsg('petImport', L('移除失败：', 'Remove failed: ') + errText(e), 'bad'); });
  }
  function doWidgetToggle() {
    var next = !RP.widgetVisible;
    var p = next ? RP.showWidget() : RP.hideWidget();
    if (p && p.catch) {
      p.catch(function (e) { setMsg('widget', L('切换失败：', 'Switch failed: ') + errText(e), 'bad'); });
    }
  }
  function doRenameStart(id) {
    var dev = devById(id);
    if (!dev) return;
    ui.renaming = id;
    ui.renameDraft = RP.nameOf(dev);
    ui.renameFocused = false;
    render();
  }
  function doRenameCommit() {
    var id = ui.renaming;
    if (!id) return;
    var value = String(ui.renameDraft || '').replace(/^\s+|\s+$/g, '').slice(0, 32);
    if (!value) {
      setMsg('rename', L('名字不能为空。', 'The name cannot be empty.'), 'bad');
      return;
    }
    var p;
    try { p = RP.rename(id, value); } catch (e) {
      setMsg('rename', L('改名失败：', 'Rename failed: ') + errText(e), 'bad');
      return;
    }
    ui.renaming = null;
    render();
    if (!p || !p.then) return;
    p.then(function () { setMsg('rename', ''); }, function (e) {
      setMsg('rename', L('改名失败：', 'Rename failed: ') + errText(e), 'bad');
    });
  }
  function doRenameCancel() {
    ui.renaming = null;
    ui.renameDraft = '';
    render();
  }
  function doSkin(id) {
    if (get('skin') === id) return;
    setMsg('skin', L('正在切换到 ' + id + '，本窗口会被新皮肤接管…', 'Switching to ' + id + '; the new skin takes over this window…'), '');
    var p;
    try { p = RP.setPref('skin', id); } catch (e) {
      setMsg('skin', L('切换失败：', 'Switch failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(null, function (e) { setMsg('skin', L('切换失败：', 'Switch failed: ') + errText(e), 'bad'); });
  }

  function act(name, value) {
    switch (name) {
      case 'lang':
        var lp = RP.setLang(value);
        if (lp && lp.then) lp.then(null, function (e) { toast(L('语言没切换', 'LANGUAGE NOT CHANGED'), T('genLang'), errText(e)); });
        break;
      case 'jump': jump(value); break;
      case 'close': RP.hideSettings().catch(function () { /* the shell may already be closing */ }); break;
      case 'minimize': RP.minimizeSettings().catch(function () { /* the window may already be down */ }); break;
      case 'pin': var pd = devById(value); if (pd) RP.pin(pd.id, !pd.pinned); break;
      case 'hide': var hd = devById(value); if (hd) RP.hide(hd.id, !hd.hidden); break;
      case 'forget': if (value) RP.forget(value); break;
      case 'rename': doRenameStart(value); break;
      case 'rescan': doRescan(); break;
      case 'msgretry':
        if (value === 'rescan') doRescan();
        else if (value === 'readNow') doRefresh();
        break;
      case 'wizard': doWizard(); break;
      case 'adapt-ai': RP.showAdapt(); break;
      case 'adapt-hub': if (window.VOVHelp && VOVHelp.adaptHub) VOVHelp.adaptHub.open(); else RP.showAdapt(); break;
      case 'wizClose': closeWizard(); break;
      case 'wizNext': wizMove(1); break;
      case 'wizBack': wizMove(-1); break;
      case 'wizDev': wizPickDevice(value); break;
      case 'wizProbe': wizPickProbe(value); break;
      case 'wizPath': wizPickPath(value); break;
      case 'wizScan': wizDoScan(); break;
      case 'wizParse': wizParse(); break;
      case 'wizCopy': wizCopy(); break;
      case 'wizFinish': wizApply(); break;
      case 'skin': doSkin(value); break;
      case 'readNow': doRefresh(); break;
      case 'resetAsk': ui.resetArmed = true; render(); break;
      case 'resetCancel': ui.resetArmed = false; setMsg('reset', ''); render(); break;
      case 'resetConfirm': doReset(); break;
      case 'checkUpdate': doCheckUpdate(); break;
      case 'updateApply': doUpdateApply(); break;
      case 'surface': {
        var bits = String(value || '').split('|');
        var sdev = bits[0] ? devById(bits[0]) : null;
        if (sdev) doSurface(sdev, bits[1]);
        break;
      }
      case 'petImport': doPetImport(); break;
      case 'petClear': doPetClear(); break;
      case 'widgetToggle': doWidgetToggle(); break;
      case 'widgetReset': {
        var reset = RP.resetWidgetPosition();
        if (reset && reset.catch) {
          reset.catch(function (e) { setMsg('widgetReset', L('重置失败：', 'Reset failed: ') + errText(e), 'bad'); });
        }
        setMsg('widgetReset', L('已回到默认位置', 'Back at the default corner'), 'ok');
        break;
      }
      case 'statsDev':
        ui.statsDev = value;
        HIST.id = null; HIST.points = null; HIST.error = ''; HIST.loading = false; HIST.seq += 1;
        render();
        break;
      case 'lowSave': lowSave(value); break;
      case 'lowClear': lowClear(value); break;
      case 'alertSnooze': alertAction(value, 'snooze'); break;
      case 'alertMute': alertAction(value, 'mute'); break;
      case 'alertClear': alertAction(value, 'clear'); break;
      case 'alertToggle': alertToggle(value); break;
      case 'historyRefresh':
        if (ui.statsDev) loadHistory48(ui.statsDev, true);
        render();
        break;
      default: break;
    }
  }


  /* ---------------- device order: drag + Alt+↑/↓ ----------------
     The order is Rust's: RP.devices is the table order and RP.reorder() wants the
     COMPLETE id list, hidden devices included. The sheet groups rows by state
     (online / asleep / hidden), so a drop is spliced against the full table —
     take the row out, put it back before or after the row it was dropped on —
     never against what is on screen: re-serialising the rendered groups would
     move every sleeping device to the end of the taskbar band. */

  // until: the moment after which the click that closes a drag is no longer
  // owed one swallow. A timestamp, not a flag — nothing has to be reset.
  var DRAG = { id: '', target: '', after: false, x: 0, y: 0, on: false, pointer: null, until: 0 };

  function fullOrder() {
    return RP.devices.map(function (dev) { return dev.id; });
  }

  function orderWith(order, id, targetId, after) {
    var rest = order.filter(function (item) { return item !== id; });
    var at = rest.indexOf(targetId);
    if (at < 0) return order.slice();
    return rest.slice(0, at + (after ? 1 : 0)).concat([id], rest.slice(at + (after ? 1 : 0)));
  }

  /* One write path for both the pointer and the keyboard. Nothing moves on the
     sheet before the shell answers, so a rejected write cannot leave an order
     Rust never accepted: the failure branch re-renders the table and says why. */
  function writeOrder(ids) {
    // Nothing moved (a drop back into the same gap): no round trip, no repaint.
    if (ids.join() === fullOrder().join()) { render(); return Promise.resolve(); }
    var call = RP.reorder(ids);
    return call.then(render, function (error) {
      render();
      toast('err', L('顺序没有写进去', 'Order not saved'), errText(error));
    });
  }

  function devRowOf(node) {
    return node && node.closest ? node.closest('[data-devrow]') : null;
  }

  function devRows() {
    return Array.prototype.slice.call(document.querySelectorAll('#doc [data-devrow]'));
  }

  function dropSpot(rows, clientY, dragged) {
    var best = null;
    var bestGap = Infinity;
    rows.forEach(function (row) {
      if (row === dragged) return;
      var box = row.getBoundingClientRect();
      if (!box.height) return;
      var gap = clientY < box.top ? box.top - clientY : clientY > box.bottom ? clientY - box.bottom : 0;
      if (gap < bestGap) {
        bestGap = gap;
        best = { row: row, after: gap === 0 ? clientY > box.top + box.height / 2 : clientY > box.bottom };
      }
    });
    return best;
  }

  function clearDropLine() {
    Array.prototype.forEach.call(document.querySelectorAll('.drop-above, .drop-below'), function (row) {
      row.classList.remove('drop-above');
      row.classList.remove('drop-below');
    });
    DRAG.target = '';
  }

  function markDropLine(spot) {
    clearDropLine();
    if (!spot) return;
    spot.row.classList.add(spot.after ? 'drop-below' : 'drop-above');
    DRAG.target = spot.row.getAttribute('data-devrow');
    DRAG.after = spot.after;
  }

  /* No rAF loop: the sheet only budges while the pointer sits in the top or
     bottom band, and only on the pointer's own movement. */
  function dragScroll(clientY) {
    var scroller = document.getElementById('docScroll');
    if (!scroller) return;
    if (clientY < 76) scroller.scrollTop -= 16;
    else if (clientY > window.innerHeight - 76) scroller.scrollTop += 16;
  }

  function endDrag() {
    if (DRAG.row) {
      DRAG.row.classList.remove('dragging');
      DRAG.row = null;
    }
    clearDropLine();
    var doc = document.getElementById('doc');
    if (doc) doc.classList.remove('reorder');
    DRAG.id = '';
    DRAG.pointer = null;
    DRAG.on = false;
  }

  document.addEventListener('pointerdown', function (e) {
    // A press is a new interaction: whatever swallow was still owed is void.
    DRAG.until = 0;
    DRAG.id = '';
    if (e.button !== 0) return;
    var row = devRowOf(e.target);
    if (!row || ui.renaming) return;
    // Text fields keep the pointer (selection inside the rename box).
    if (e.target.closest('input, textarea, select')) return;
    DRAG.id = row.getAttribute('data-devrow');
    DRAG.row = row;
    DRAG.pointer = e.pointerId;
    DRAG.x = e.clientX;
    DRAG.y = e.clientY;
    DRAG.on = false;
  });

  document.addEventListener('pointermove', function (e) {
    if (!DRAG.id) return;
    if (DRAG.pointer !== null && e.pointerId !== DRAG.pointer) return;
    if (!DRAG.on) {
      // A short press stays a press: only 4px of travel turns it into a drag,
      // so the row's own buttons keep their click.
      if (Math.abs(e.clientX - DRAG.x) < 4 && Math.abs(e.clientY - DRAG.y) < 4) return;
      DRAG.on = true;
      DRAG.row.classList.add('dragging');
      var doc = document.getElementById('doc');
      if (doc) doc.classList.add('reorder');
      try { DRAG.row.setPointerCapture(e.pointerId); } catch (error) { /* synthetic pointer */ }
    }
    e.preventDefault();
    dragScroll(e.clientY);
    markDropLine(dropSpot(devRows(), e.clientY, DRAG.row));
  });

  function finishDrag(commit) {
    if (!DRAG.id) return;
    var moved = DRAG.on;
    var id = DRAG.id;
    var target = DRAG.target;
    var after = DRAG.after;
    endDrag();
    if (!moved) return;
    // The click that follows this pointerup belongs to the drag, not to a row
    // control: one click inside a row, within half a second of the drop, is the
    // drag's own click.
    DRAG.until = Date.now() + 500;
    if (!commit || !target || target === id) { render(); return; }
    writeOrder(orderWith(fullOrder(), id, target, after));
  }

  document.addEventListener('pointerup', function () { finishDrag(true); });
  document.addEventListener('pointercancel', function () { finishDrag(false); });

  document.addEventListener('keydown', function (e) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    var row = devRowOf(e.target);
    if (!row) return;
    e.preventDefault();
    var id = row.getAttribute('data-devrow');
    var rows = devRows();
    var at = rows.indexOf(row);
    var neighbour = at < 0 ? null : rows[at + (e.key === 'ArrowDown' ? 1 : -1)];
    if (!neighbour) return;
    writeOrder(orderWith(fullOrder(), id, neighbour.getAttribute('data-devrow'), e.key === 'ArrowDown'));
  });

  /* ---------------- events ---------------- */
  document.addEventListener('click', function (e) {
    // The click that closes a row drag is not a button press — and only a click
    // that lands in a row can be that click, so buttons elsewhere stay live.
    if (Date.now() < DRAG.until && e.target.closest && e.target.closest('[data-devrow]')) {
      DRAG.until = 0;
      return;
    }
    var node = e.target && e.target.closest ? e.target.closest('[data-act]') : null;
    if (!node) return;
    var name = node.getAttribute('data-act');
    var value = node.getAttribute('data-v');
    if (name === 'jump') { e.preventDefault(); jump(value); return; }
    if (name === 'seg') {
      var key = String(node.getAttribute('data-k') || '').replace(/^s:/, '');
      segWrite(key, value);
      return;
    }
    // A toggle writes the opposite of what the row shows, which for a
    // factory-true preference is not the opposite of what the key holds.
    if (name === 'toggle') { toggleKey(value, node.getAttribute('data-d') === '1'); return; }
    act(name, value);
  });

  document.addEventListener('change', function (e) {
    var t = e.target;
    if (!t || !t.getAttribute) return;
    var key = t.getAttribute('data-change');
    if (!key) return;
    if (key === 'widgetOpacity') {
      var opacity = Math.max(20, Math.min(100, parseInt(t.value, 10) || 72));
      var out = t.parentNode && t.parentNode.querySelector('[data-wopacity-val]');
      if (out) out.textContent = opacity + '%';
      commit('widgetOpacity', opacity);
      return;
    }
    if (t.getAttribute('data-act') === 'wizHours') {
      wizCommitHours(t);
      return;
    }
    if (key === 'dndFrom' || key === 'dndTo') {
      var v = String(t.value || '');
      if (!/^[0-2][0-9]:[0-5][0-9]$/.test(v)) {
        setMsg('dnd', L('时间要写成 HH:MM。', 'Time must be HH:MM.'), 'bad');
        return;
      }
      commit(key, v, 'dnd');
    }
  });

  document.addEventListener('input', function (e) {
    var t = e.target;
    if (!t || !t.getAttribute) return;
    if (t.hasAttribute('data-low-input')) {
      var lowId = t.getAttribute('data-low-input');
      LOW.draft[lowId] = t.value;
      delete LOW.msg[lowId];
      return;
    }
    if (t.getAttribute('data-change') === 'widgetOpacity') {
      var live = Math.max(20, Math.min(100, parseInt(t.value, 10) || 72));
      var label = t.parentNode && t.parentNode.querySelector('[data-wopacity-val]');
      if (label) label.textContent = live + '%';
      return;
    }
    if (t.id === 'renameInput') {
      ui.renameDraft = t.value;
      return;
    }
    if (t.getAttribute('data-act') === 'wizHours') {
      wizSetHours(t);
      return;
    }
    if (t.getAttribute('data-act') === 'wizReport') WIZ.captureText = t.value;
  });

  document.addEventListener('keydown', function (e) {
    var t = e.target;
    if (t && t.getAttribute && t.hasAttribute('data-low-input') && e.key === 'Enter') {
      e.preventDefault();
      lowSave(t.getAttribute('data-low-input'));
      return;
    }
    if (t && t.id === 'renameInput') {
      if (e.key === 'Enter') { e.preventDefault(); doRenameCommit(); return; }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); doRenameCancel(); return; }
      return;
    }
    if (e.key === 'Escape' || e.key === 'Esc') {
      e.preventDefault();
      if (ui.resetArmed) { ui.resetArmed = false; setMsg('reset', ''); render(); return; }
      var p = RP.hideSettings();
      if (p && p.catch) p.catch(function () {});
    }
  });

  document.addEventListener('scroll', function (e) {
    if (e.target && e.target.id === 'docScroll') onScroll();
  }, true);

  /* ---------------- boot ---------------- */
  function fatal(error) {
    ui.boot = true;
    ui.fatal = true;
    var doc = document.getElementById('doc');
    if (!doc) return;
    doc.innerHTML = '<div class="kick"><i></i>PORCELAIN<i></i>ERROR</div>' +
      '<h1 class="title">' + esc(L('打不开设置', 'Settings cannot load')) + '</h1>' +
      '<p class="lead">' + esc(L('这一页要从应用外壳里打开：前端只通过 window.RP 读数据，没有外壳就拿不到任何读数。',
        'This page must be opened by the app shell: the front end reads through window.RP only, so without the shell there is no data.')) + '</p>' +
      '<p class="msg bad" style="border-left-color:#E4442F">' + esc(errText(error)) + '</p>';
  }

  function boot() {
    ui.boot = true;
    render();
    loadMetrics();
    // Update state: whatever the shell already knows (a launch check may still be
    // running) plus every later vov://update event. A shell without the channel
    // leaves the row saying exactly that instead of offering a dead button.
    if (updApi()) {
      RP.updateState().then(updAdopt, function () { /* keep the row on "not checked" */ });
      if (typeof RP.onUpdate === 'function' && !UP.listening) {
        UP.listening = true;
        RP.onUpdate(updAdopt).then(function (stop) { UP.unlisten = stop; },
          function () { UP.listening = false; });
      }
    }
    updateCurrent();
    var deep = /[?&]page=([a-z]+)/.exec(window.location.search || '');
    if (deep) window.setTimeout(function () {
      var target = document.getElementById(deep[1]);
      if (target) target.scrollIntoView({ block: 'start' });
      ui.cur = deep[1];
      updateCurrent();
    }, 100);
    // The plate uses the real band width once Rust answers; until then (or on
    // failure) bandHtml draws the same real devices at its fallback width. The
    // fallback is never stored as the measured ui.bandMetrics.
    RP.taskbarMetrics().then(function (metrics) {
      if (!metrics) { ui.bandMetricsError = true; render(); return; }
      ui.bandMetrics = metrics;
      ui.bandMetricsError = false;
      render();
      syncWidgetPreview();
    }).catch(function () {
      ui.bandMetricsError = true;
      render();
    });
    // The widget frame is fixed: it has to follow the document scroller (written
    // synchronously, so it moves in the same frame as the text around it).
    var scroller = document.getElementById('docScroll');
    scroller.addEventListener('scroll', function () {
      syncWidgetPreview();
      syncWidgetCards();
    }, { passive: true });
    window.addEventListener('resize', function () {
      syncWidgetPreview();
      syncWidgetCards();
    });
    window.setInterval(function () {
      var clock = document.querySelector('[data-clock]');
      if (clock) clock.textContent = RP.time();
    }, 30000);
  }

  RP.on(function () { render(); });

  if (RP.ready && RP.ready.then) {
    RP.ready.then(boot, fatal);
  } else {
    fatal(new Error('E_TAURI: window.RP.ready is unavailable'));
  }

  window.VOVSettings = {
    refresh: render,
    jump: jump,
    state: function () { return { renaming: ui.renaming, statsDays: ui.statsDays, statsDev: ui.statsDev, page: ui.cur }; }
  };
})();

/* Settings scrollbar (settings-scroll.js): the printed rail + ink block for the
   document column and the margin, replacing the native bar and its arrows. */
(function () {
  'use strict';
  function wire() {
    if (!window.VOVScroll) return;
    VOVScroll.attach(document.getElementById('docScroll'), 'porcelain');
    VOVScroll.attach(document.querySelector('.margin'), 'porcelain');
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', wire);
  else wire();
})();
