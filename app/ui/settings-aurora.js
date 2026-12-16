/* ==========================================================================
   VOV · settings · AURORA
   8 pages. Every control reads RP and writes RP.setPref (immediate persist).
   The few switches the shell does not honour yet say so in a plain inline
   line, never a fake success. No number is invented here: everything renders
   from the snapshot.
   ========================================================================== */
(function () {
  'use strict';

  var PAGES = [
    ['devices', 'navDevices'],
    ['look', 'navLook'],
    ['widget', 'navWidget'],
    ['alert', 'navAlert'],
    ['read', 'navRead'],
    ['general', 'navGeneral'],
    ['stats', 'navStats'],
    ['about', 'navAbout']
  ];

  var NIC = {
    devices: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><rect x="2.5" y="5" width="19" height="11" rx="2.5"/><path d="M9 20h6M12 16v4"/></svg>',
    look: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4"/></svg>',
    widget: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><rect x="3" y="3" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="3" width="7.5" height="7.5" rx="2"/><rect x="3" y="13.5" width="7.5" height="7.5" rx="2"/><rect x="13.5" y="13.5" width="7.5" height="7.5" rx="2"/></svg>',
    alert: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M6 9a6 6 0 0 1 12 0c0 4 1.5 5.5 2 6H4c.5-.5 2-2 2-6Z"/><path d="M10 19a2 2 0 0 0 4 0"/></svg>',
    read: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M20 12a8 8 0 1 1-2.4-5.7"/><path d="M20 4v4h-4"/></svg>',
    general: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4 7h10M18 7h2M4 17h4M12 17h8"/><circle cx="16" cy="7" r="2.2"/><circle cx="10" cy="17" r="2.2"/></svg>',
    stats: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>',
    about: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.5h.01"/></svg>'
  };

  var I_PIN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17.5l-6-5.2c3.2-1.1 4.4-3.6 4.4-6.3h3.2c0 2.7 1.2 5.2 4.4 6.3l-6 5.2Z"/><path d="M12 17.5V21"/></svg>';
  var I_EYE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M2.5 12S6 6 12 6s9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6Z"/><circle cx="12" cy="12" r="2.6"/></svg>';
  var I_EYE_OFF = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M4 4l16 16"/><path d="M9.6 6.5A9.7 9.7 0 0 1 12 6c6 0 9.5 6 9.5 6a17 17 0 0 1-3.1 3.6M6.4 8.2A17 17 0 0 0 2.5 12S6 18 12 18a9.6 9.6 0 0 0 3.4-.6"/></svg>';
  var I_TRASH = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13"/><path d="M10 11v5M14 11v5"/></svg>';
  var I_INFO = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><circle cx="12" cy="12" r="9"/><path d="M12 8h.01M11 12h1v4h1"/></svg>';
  var I_WARN = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M12 3l9.5 17H2.5L12 3Z"/><path d="M12 9v5M12 17h.01"/></svg>';

  var state = {
    page: 'devices',
    renameId: null,
    renameDraft: null,
    renameBusy: false,
    forgetArm: null,
    resetArm: false,
    statsRange: 7,
    statsDev: null,
    metrics: null,
    metricsErr: '',
    metricsAt: 0,
    metricsSettled: false,
    /* The real band's width in CSS px, from vov_taskbar_metrics (the hosted
       window's outer size / scale factor). 0 means "not measured yet": the band
       previews then draw nothing for a frame or two instead of guessing 543 and
       promising a slot the real band would never draw. */
    bandWidth: 0,
    bandSide: 'left',
    /* The band's own default is right (chips next to Start / the tray); starting
       the preview on 'left' made the first frame disagree with Rust for one
       paint after opening the page. */
    bandAlign: 'right',
    bandErr: '',
    pvBuilt: false,
    widgetSig: '',
    widgetSeq: 0,
    widgetErr: '',
    widgetFrame: null,
    widgetTimer: 0,
    /* the six form-tile iframes and the layer that keeps them across renders */
    formLayer: null,
    formFrames: null,
    placeTimer: 0,
    /* The order a drop just wrote, held on screen until the snapshot matches it. */
    pendingOrder: null,
    /* The last UpdateStatus the shell sent (updateState / onUpdate). null means
       nothing has been asked yet, so the card says so instead of guessing. */
    update: null,
    /* A click is in flight between the press and the first status: it only
       disables the button, it never claims a state the shell has not sent. */
    updBusy: false,
    exportPath: '',
    copied: false,
    msg: null
  };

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

  function lowOverride(d) {
    var map = (RP.prefs && RP.prefs.lowThresholds) || {};
    return d && Object.prototype.hasOwnProperty.call(map, d.id) ? Number(map[d.id]) : null;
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
    }).catch(function (err) {
      ALERTS.busy[id] = false;
      ALERTS.err[id] = L('提醒操作失败：', 'Alert action failed: ') + errText(err);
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
    }).then(function () { render(); }).catch(function (err) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('保存失败：', 'Save failed: ') + errText(err), kind: 'err' };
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
    }).then(function () { render(); }).catch(function (err) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('恢复失败：', 'Restore failed: ') + errText(err), kind: 'err' };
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
    }).catch(function (err) {
      if (seq !== HIST.seq) return;
      HIST.loading = false;
      HIST.error = errText(err);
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
    function xOf(t) {
      var r = ((t + bucket / 2) - start) / (end - start);
      return LEFT + Math.max(0, Math.min(1, r)) * (R - LEFT);
    }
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
    return '<svg class="a48-svg" viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="none" role="img" aria-label="' + esc(L('最近 48 小时电量', 'Battery level, last 48 hours')) + '">' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(100).toFixed(1) + '" x2="' + R + '" y2="' + yOf(100).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(50).toFixed(1) + '" x2="' + R + '" y2="' + yOf(50).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(0).toFixed(1) + '" x2="' + R + '" y2="' + yOf(0).toFixed(1) + '"/>' +
      '<line class="thr" x1="' + LEFT + '" y1="' + yy + '" x2="' + R + '" y2="' + yy + '"/>' +
      bars.join('') + segs.map(function (s) { return '<path class="ln" d="' + s + '"/>'; }).join('') + '</svg>';
  }
  function history48Card(device) {
    var id = device ? device.id : null;
    loadHistory48(id, false);
    var head = '<div class="a48-head"><b>' + esc(L('最近 48 小时', 'Last 48 hours')) + '</b>';
    if (id) head += '<button type="button" class="abtn" data-act="historyRefresh" data-f="btn:historyRefresh"' + (HIST.loading ? ' disabled' : '') + '>' + esc(L('刷新', 'Refresh')) + '</button>';
    head += '</div>';
    if (!device) return head + '<div class="a48-empty">' + esc(L('没有可显示的设备', 'No device to show')) + '</div>';
    if (HIST.loading && HIST.points === null) return head + '<div class="a48-empty">' + esc(L('加载中…', 'Loading…')) + '</div>';
    if (HIST.error && HIST.points === null) return head + '<div class="a48-empty">' + esc(L('读取失败：', 'Load failed: ') + HIST.error) + '</div>';
    var valid = (HIST.points || []).filter(function (p) { return p && isFinite(Number(p.t)) && isFinite(Number(p.last)); });
    if (!valid.length) return head + '<div class="a48-empty">' + esc(L('还没有 48 小时历史数据', 'No 48-hour history yet')) + '</div>';
    var ov = lowOverride(device);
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
    return head + '<div class="a48-meta" style="text-align:left">' + esc(meta) + '</div>' +
      '<div class="a48-box">' + history48Svg(valid, threshold) +
      '<div class="a48-axis"><span>' + esc(history48Stamp(start)) + '</span><span>' + esc(history48Stamp((start + anchor) / 2)) + '</span><span>' + esc(history48Stamp(anchor)) + '</span></div></div>' +
      (HIST.error ? '<div class="a-toolmsg err">' + esc(L('刷新失败：', 'Refresh failed: ') + HIST.error) + '</div>' : '');
  }

  /* direct entry: settings-aurora.html?page=look (same idea as the prototype) */
  (function () {
    var m = /[?&]page=([a-z]+)/.exec(window.location.search || '');
    if (!m) return;
    for (var i = 0; i < PAGES.length; i++) if (PAGES[i][0] === m[1]) state.page = m[1];
  })();

  var heroEl = document.getElementById('hero');
  var headTitle = document.getElementById('headTitle');
  var headSub = document.getElementById('headSub');
  var navEl = document.getElementById('nav');
  var paneEl = document.getElementById('pane');
  var pvEl = document.getElementById('preview');
  var toastsEl = document.getElementById('toasts');

  /* ---------- small helpers ---------- */
  function esc(v) { return RP.escape(v == null ? '' : v); }
  function t(key, vars) { return RP.t(key, vars); }
  function L(zh, en) { return RP.lang === 'en' ? en : zh; }
  function errText(err) {
    if (err == null) return 'E_UNKNOWN';
    if (typeof err === 'string') return err;
    if (err.message) return String(err.message);
    return String(err);
  }
  function plugSvg() {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v4"/></svg>';
  }
  function appVersion() { return RP.app && RP.app.version ? RP.app.version : '\u2014'; }
  function minDev() {
    var list = RP.visible();
    var best = null;
    list.forEach(function (d) {
      if (d.battery == null) return;
      if (!best || d.battery < best.battery) best = d;
    });
    return best || list[0] || null;
  }
  /* The header instrument is pinned to the first device of the panel's 在线
     section: RP.visible() is the Rust table order (the order the list draws),
     and a sleeping device is the only thing the list puts below the line. It
     used to follow the lowest level, so the header named a sleeping keyboard
     while a live mouse sat at the top of the list. With nothing online the
     first visible row stands in; an empty table keeps the em dash. */
  function heroDev() {
    var list = RP.visible();
    /* The instrument is a band chip drawn by VOVBand.fit(), which drops a device
       whose taskbar switch is off. Picking such a device rendered the "no
       devices" chip in the header: the one place where the header and the band
       would disagree. Prefer the first online row that the band can draw, then
       the first visible row that it can draw. */
    for (var i = 0; i < list.length; i += 1) {
      if (RP.stateOf(list[i]) !== 'asleep' && list[i].chipShow !== false) return list[i];
    }
    for (var j = 0; j < list.length; j += 1) {
      if (list[j].chipShow !== false) return list[j];
    }
    return list[0] || null;
  }
  function stColor(d) {
    if (!d || d.battery == null) return '#8E8E96';
    var s = RP.stateOf(d);
    /* Gauge arcs are graphics (3 : 1), and these are also the only state ink
       on the preview: the old #FF9F0A / #34C759 were 2.06 / 2.22 : 1. */
    if (s === 'low') return d.battery <= 10 ? '#D22F27' : '#A86600';
    if (s === 'charging' || s === 'full') return '#1D7A35';
    if (s === 'asleep') return '#8E8E96';
    return '#1D1D1F';
  }
  function needle(p) {
    var v = Math.max(0, Math.min(100, p == null ? 0 : p));
    return (-120 + v * 2.4).toFixed(2);
  }
  function pctCls(d) {
    var p = RP.fmtPct(d);
    if (p === '\u2014') return 'unk';
    var s = RP.stateOf(d);
    if (s === 'wired') return 'wired';
    if (s === 'low') return (d.battery != null && d.battery <= 10) ? 'bad' : 'mid';
    if (s === 'asleep' || s === 'unknown') return 'unk';
    return 'ok';
  }

  /* ---------- inline messages (honest, never a fake success) ---------- */
  /* A failed message names the action that can be retried with `retry`: the
     button it renders is the next step, so a warning never ends in a dead end. */
  function say(act, zh, en, kind, retry) {
    state.msg = { act: act, k: null, vars: null, zh: zh, en: en, kind: kind || '', retry: retry || '' };
    render();
  }
  function sayKey(act, key, vars, kind, retry) {
    state.msg = { act: act, k: key, vars: vars || null, zh: '', en: '', kind: kind || '', retry: retry || '' };
    render();
  }
  function failAt(act, zhPrefix, enPrefix, err) {
    var m = errText(err);
    say(act, zhPrefix + m, enPrefix + m, 'warn');
  }
  function msgText(m) { return m.k ? t(m.k, m.vars) : L(m.zh, m.en); }
  function noteFor(act, fallback) {
    var m = state.msg;
    if (m && m.act === act) {
      var again = m.retry
        ? '<button type="button" class="msgretry" data-act="msgretry" data-v="' + esc(m.retry) +
          '">' + esc(L('重试', 'Retry')) + '</button>'
        : '';
      return '<span class="snote' + (m.kind === 'warn' ? ' warn' : '') + '" role="status">' + esc(msgText(m)) + again + '</span>';
    }
    return fallback || '';
  }
  function toast(title, body, kind) {
    if (!toastsEl) return;
    while (toastsEl.children.length > 2) toastsEl.removeChild(toastsEl.firstChild);
    var node = document.createElement('div');
    node.className = 'toast ' + (kind || '');
    node.innerHTML = '<b>' + esc(title) + '</b>' + (body ? '<span>' + esc(body) + '</span>' : '');
    toastsEl.appendChild(node);
    window.setTimeout(function () {
      node.className = node.className + ' out';
      window.setTimeout(function () { if (node.parentNode) node.parentNode.removeChild(node); }, 260);
    }, kind === 'bad' ? 7000 : 4400);
  }

  /* ---------- ring / band / widget drawing (real values only) ---------- */
  var RID = 0;
  function ringSvg(size, p, color, sw, style) {
    var cx = size / 2;
    var w = sw || Math.max(2, size * 0.075);
    var r = size / 2 - w / 2 - size * 0.04;
    var c = 2 * Math.PI * r;
    var v = p == null ? 0 : Math.max(0, Math.min(100, p));
    var out = '<svg viewBox="0 0 ' + size + ' ' + size + '" width="' + size + '" height="' + size + '" aria-hidden="true">';
    if (style === 'segmented') {
      /* Three arcs, each with its own pale track, and an 8 degree gap. A single
         full circle under two hairlines read as one continuous ring on AURORA's
         white sheet, which is why "三段弧" looked like it was missing. */
      var GAP = 8, step = 100 / 3, span = c / 3 - c * GAP / 360;
      for (var i = 0; i < 3; i++) {
        var fill = Math.max(0, Math.min(1, (v - i * step) / step));
        var rot = (-90 + i * 120 + GAP / 2).toFixed(2);
        out += '<circle cx="' + cx + '" cy="' + cx + '" r="' + r.toFixed(2) + '" fill="none" stroke="rgba(29,29,31,.10)" stroke-width="' + w.toFixed(2) + '" stroke-linecap="butt" stroke-dasharray="' + span.toFixed(2) + ' ' + (c - span).toFixed(2) + '" transform="rotate(' + rot + ' ' + cx + ' ' + cx + ')"/>';
        if (fill <= 0) continue;
        out += '<circle cx="' + cx + '" cy="' + cx + '" r="' + r.toFixed(2) + '" fill="none" stroke="' + color + '" stroke-width="' + w.toFixed(2) + '" stroke-linecap="butt" stroke-dasharray="' + (span * fill).toFixed(2) + ' ' + (c - span * fill).toFixed(2) + '" transform="rotate(' + rot + ' ' + cx + ' ' + cx + ')"/>';
      }
    } else {
      /* Continuous: the pale track is drawn on every run, fill or not. */
      out += '<circle cx="' + cx + '" cy="' + cx + '" r="' + r.toFixed(2) + '" fill="none" stroke="rgba(29,29,31,.10)" stroke-width="' + w.toFixed(2) + '"/>';
      if (v > 0) {
        RID++;
        var gid = 'sg' + RID;
        out += '<defs><linearGradient id="' + gid + '" x1="0" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="' + color + '" stop-opacity=".95"/><stop offset="1" stop-color="' + color + '" stop-opacity=".55"/></linearGradient></defs>';
        out += '<circle cx="' + cx + '" cy="' + cx + '" r="' + r.toFixed(2) + '" fill="none" stroke="url(#' + gid + ')" stroke-width="' + w.toFixed(2) + '" stroke-linecap="round" stroke-dasharray="' + (c * v / 100).toFixed(2) + ' ' + c.toFixed(2) + '" transform="rotate(-90 ' + cx + ' ' + cx + ')"/>';
      }
    }
    return out + '</svg>';
  }

  function bandItem(d) {
    var prefs = RP.prefs || {};
    var form = prefs.trayForm || 'chip';
    var num = RP.fmtPct(d);
    var unit = d.battery == null ? '' : '<i>%</i>';
    var color = stColor(d);
    var low = RP.stateOf(d) === 'low' ? ' low' : '';
    var bm = RP.brandMark(d.brand, form === 'capsule' ? 13 : 14);
    if (form === 'capsule') {
      return '<span class="bd bcap' + low + '"><span class="bi">' + bm + '</span><b>' + esc(num) + unit + '</b>' +
        '<span class="pb"><i style="width:' + (d.battery == null ? 0 : d.battery) + '%"></i></span></span>';
    }
    if (form === 'ring') {
      return '<span class="bd' + low + '"><span class="bring">' + ringSvg(24, d.battery, color, 2.6, prefs.ringStyle) + '<b>' + esc(num) + '</b></span></span>';
    }
    if (form === 'dial') {
      return '<span class="bd' + low + '"><span class="bdial">' + ringSvg(26, d.battery, color, 1.5, prefs.ringStyle) +
        '<i class="dn" style="transform:rotate(' + needle(d.battery) + 'deg)"></i><i class="pivot"></i><b>' + esc(num) + '</b></span></span>';
    }
    return '<span class="bd' + low + '"><span class="bi">' + bm + '</span><b>' + esc(num) + unit + '</b></span>';
  }

  /* THE widget device list, read by the settings page AND by the embedded live
     preview, so neither can invent its own order or its own filter. It is
     RP.widgetScope(), the same helper widget-common.js scoped() uses for the
     desktop window:
       source  RP.devices = the Rust device table in the order the panel was
               dragged into. Nothing here re-sorts.
       filter  hidden out, no level out, the per-device widget switch, then
               "featured" keeps the pinned ones.
     The multi form then takes the first 4 of THIS list on both sides. */
  function widgetList() {
    return RP.widgetScope();
  }

  /* One picture of the band, for the real bar and for both previews. The real
     metrics width wins whenever it is valid; before it arrives or after an
     error, fit the same real devices at a readable fallback width without
     writing that fallback into state.bandWidth. */
  var BAND_FALLBACK_WIDTH = 360;
  function bandFit(form) {
    if (!window.VOVBand) return null;
    var real = Number(state.bandWidth);
    var width = isFinite(real) && real > 0 ? real : BAND_FALLBACK_WIDTH;
    return VOVBand.fit(RP.visible(), {
      form: form,
      skin: 'aurora',
      width: width,
      side: state.bandSide === 'right' ? 'right' : 'left',
      /* Pinned dark: a settings strip is part of this page, not a mirror of
         Windows' current mode. Only the hosted band follows the taskbar. */
      theme: 'dark',
      open: false,
      watermark: true
    });
  }
  /* The appearance card's specimen is fitted to the row it lives in, at 1:1.
     It used to draw the real bar's width and then zoom the whole drawing down to
     the row; at ~0.25 that turned two chips into unreadable scratches. Fitting
     the row instead keeps the plates, figures and marks legible; the note under
     the card says the real bar is wider. */
  function bandSpecimen(form, room, side) {
    if (!window.VOVBand || !(room > 0)) return '';
    return VOVBand.fit(RP.visible(), {
      form: form,
      skin: 'aurora',
      width: room,
      /* The appearance row draws a strip the way Windows does: the batch sits
         at the right end of the bar. The slot limit is the right side's, so the
         strip cannot promise a plate the real bar would drop. */
      side: side === 'right' ? 'right' : 'left',
      theme: 'dark',
      open: false,
      watermark: true,
      max: 4
    }).html;
  }
  /* The six form choices are the widget page itself, one pinned form per frame
     (?form=… overrides the preference inside that frame), so a tile cannot show
     a form, an order or a reading the desktop window does not. The hand-drawn
     specimen that used to live here was the second renderer, and it drifted.
     A frame that is moved in the DOM is reloaded, so the six frames live in
     their own layer and are positioned over their tile: same nodes for the whole
     session, no reload when the page re-renders. Coordinates are content-space,
     so the layer scrolls with the pane for free. */
  var FORM_LIST = ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'];

  /* The rendered page lives in this wrapper so the tile layer can stay a
     sibling of it: render() replaces the page, never the layer. */
  var paneHostEl = null;
  function paneHost() {
    if (!paneHostEl) {
      paneHostEl = document.createElement('div');
      paneHostEl.className = 'paneHost';
      paneEl.appendChild(paneHostEl);
    }
    return paneHostEl;
  }
  function formLayer() {
    var el = state.formLayer;
    if (!el) {
      el = document.createElement('div');
      el.id = 'wfLayer';
      el.className = 'wfLayer';
      el.setAttribute('aria-hidden', 'true');
      el.style.display = 'none';
      state.formLayer = el;
    }
    if (el.parentNode !== paneEl) paneEl.appendChild(el);
    return el;
  }
  /* Built on the first paint of the widget page, then kept: leaving the page
     hides the layer instead of tearing six frames down and building them again. */
  function formFrames() {
    if (state.formFrames) return state.formFrames;
    var layer = formLayer();
    var map = {};
    FORM_LIST.forEach(function (fm) {
      /* The slot is what moves; the frame keeps a zero offset inside it. zoom
         would otherwise scale the frame's own left/top as well, and the tile
         would land somewhere else than the box it was measured against. */
      var slot = document.createElement('div');
      slot.className = 'wslot';
      var f = document.createElement('iframe');
      f.className = 'wmini';
      f.setAttribute('data-form', fm);
      f.setAttribute('scrolling', 'no');
      f.setAttribute('frameborder', '0');
      f.setAttribute('tabindex', '-1');
      f.setAttribute('aria-hidden', 'true');
      f.setAttribute('title', wformLabel(fm));
      f.addEventListener('load', function () { placeFormTiles(); });
      /* The six tiles choose a FORM; in icon display mode the real page would
         draw the icon badge in all six and the chooser would stop choosing.
         ?mode=card pins the tile page to the card (the live preview keeps the
         real mode), so the tiles keep meaning what they say. */
      f.setAttribute('src', 'widget-aurora.html?embed=1&form=' + fm + '&mode=card');
      slot.appendChild(f);
      layer.appendChild(slot);
      map[fm] = f;
    });
    state.formFrames = map;
    return map;
  }
  /* Each frame is asked for its own box (base x size factor + the page's 16px of
     transparent padding), then zoomed to the space its tile gives it. zoom, not
     transform: the frame lays out smaller, so the digits stay crisp. */
  function placeFormTiles() {
    var tiles = paneEl.querySelectorAll('.formtile[data-form]');
    if (!tiles.length) {
      /* Leaving the widget page tears the six preview frames down instead of
         parking them hidden: each is a live widget document, and a skin switch
         navigates this whole window while they would otherwise still be
         running. One preview frame is enough company for a navigation. */
      if (state.formLayer) {
        state.formLayer.style.display = 'none';
        state.formLayer.innerHTML = '';
      }
      state.formFrames = null;
      return;
    }
    var layer = formLayer();
    formFrames();
    layer.style.display = '';
    var pr = paneEl.getBoundingClientRect();
    var ox = pr.left + paneEl.clientLeft - paneEl.scrollLeft;
    var oy = pr.top + paneEl.clientTop - paneEl.scrollTop;
    for (var i = 0; i < tiles.length; i++) {
      var tile = tiles[i];
      var fm = tile.getAttribute('data-form');
      var frame = state.formFrames[fm];
      var box = tile.querySelector('.fmini');
      if (!frame || !box) continue;
      var W = frame.contentWindow && frame.contentWindow.W;
      var base = W && W.BASE && W.BASE[fm];
      if (!base) continue;  /* not loaded yet; its load handler places it */
      var k = typeof W.factor === 'function' ? W.factor() : 1;
      /* The frame is exactly the card: in an embed the runtime drops its 8 px
         shadow margin, and the old hard-coded +16 then left a transparent band
         around a card that no longer had a shadow to put there. */
      var pad = W && W.pad != null ? W.pad : 8;
      var w = Math.ceil(base[0] * k) + pad * 2;
      var h = Math.ceil(base[1] * k) + pad * 2;
      var r = box.getBoundingClientRect();
      var z = Math.floor(Math.max(0.2, Math.min(1, r.width / w, r.height / h)) * 1000) / 1000;
      var slot = frame.parentNode;
      frame.style.width = w + 'px';
      frame.style.height = h + 'px';
      frame.style.zoom = z;
      slot.style.left = Math.round(r.left - ox + (r.width - w * z) / 2) + 'px';
      slot.style.top = Math.round(r.top - oy + (r.height - h * z) / 2) + 'px';
      slot.style.width = Math.round(w * z) + 'px';
      slot.style.height = Math.round(h * z) + 'px';
      frame.style.visibility = 'visible';
    }
  }

  /* The header instrument is the real band's own chip/capsule/ring/dial, not a
     second drawing of it: VOVBand.fit() paints the exact node the taskbar paints,
     and fitHero() scales that node into the header row (44 px high, 88 wide at
     most) so it never grows into the sidebar or pushes the title past the
     sidebar's right edge. The old hand-drawn hero-ring /
     hero-cap / hero-chip trio was the one place that could disagree with the
     bar, and all four forms did. */
  function heroInstrument(d) {
    var form = (RP.prefs && RP.prefs.trayForm) || 'chip';
    if (!d || !window.VOVBand) {
      return '<div class="hero-instr" data-form="' + esc(form) + '"><b class="hero-dash">\u2014</b></div>';
    }
    /* width just has to be wide enough for one plate; fit() then draws exactly
       that plate and no second decision is taken here. A light theme because the
       header pill is white glass in both Windows modes. */
    var fit = VOVBand.fit([d], {
      form: form, skin: 'aurora', width: 220, side: 'left', theme: 'light',
      open: false, watermark: true, passive: true
    });
    return '<div class="hero-instr" data-form="' + esc(form) + '">' +
      '<span class="hero-scale">' + (fit && fit.count ? fit.html : '') + '</span></div>';
  }

  /* Scale the freshly painted band node to the header instrument. Measured, not
     assumed: the four forms have four different heights in vov-band.css, and a
     hard-coded zoom would make the capsule and the ring disagree again. */
  function fitHero() {
    var scale = heroEl.querySelector('.hero-scale');
    var vb = scale && scale.querySelector('.vb');
    if (!scale || !vb) return;
    scale.style.zoom = '1';
    var box = vb.getBoundingClientRect();
    if (!box.width || !box.height) return;
    /* The header is 68 px tall and the nav starts right under it. 44 px is the
       height cap; 88 px is the width cap that keeps the "设置" title inside the
       172 px sidebar column (UIA: title right must stay under the nav's right
       edge). Both chip and capsule are width-limited, so this is the knob the
       owner asked to turn: 0.9.2.3.4 takes another 5 px off it. */
    var zoom = Math.min(44 / box.height, 88 / box.width);
    scale.style.zoom = zoom.toFixed(3);
  }

  /* ---------- reusable markup ---------- */
  function card(title, body, hint, hintId) {
    return '<section class="scard"><div class="scardh"><h4>' + esc(title) + '</h4>' +
      (hint ? '<span' + (hintId ? ' id="' + esc(hintId) + '"' : '') + '>' + esc(hint) + '</span>' : '') +
      '</div>' + body + '</section>';
  }
  function row(key, label, ctrl, hint, block) {
    /* A block row whose card title already names it passes no label at all: an
       empty <b> would still be one line of markup saying nothing. */
    return '<div class="srow' + (block ? ' block' : '') + '" data-row="' + key + '">' +
      '<div class="sl">' + (label ? '<b>' + esc(label) + '</b>' : '') +
      (hint ? '<span>' + esc(hint) + '</span>' : '') + '</div>' +
      '<div class="sc">' + ctrl + '</div></div>' + noteFor(key, '');
  }
  function seg(key, act, value, opts, small) {
    var h = '<div class="seg' + (small ? ' sm' : '') + '" role="group">';
    h += opts.map(function (o) {
      var on = String(value) === String(o[0]);
      return '<button type="button" data-act="' + act + '" data-k="' + esc(key) + '" data-v="' + esc(o[0]) + '"' +
        ' data-f="seg:' + key + ':' + esc(o[0]) + '"' + (on ? ' class="on"' : '') +
        ' aria-pressed="' + on + '">' + esc(o[1]) + '</button>';
    }).join('');
    return h + '</div>';
  }
  function tgl(key, label) {
    var on = !!RP.getPref(key);
    return '<button type="button" class="switch' + (on ? ' on' : '') + '" data-act="toggle" data-v="' + key + '"' +
      ' data-f="tgl:' + key + '" role="switch" aria-checked="' + on + '" aria-label="' + esc(label) + '"><i></i></button>';
  }
  /* A switch whose pref is missing from an older state file still draws the state
     the shell really behaves with: the caller's default stands in for the key. */
  function tglDef(key, label, dflt) {
    var raw = RP.getPref(key);
    var on = raw === undefined || raw === null ? !!dflt : !!raw;
    return '<button type="button" class="switch' + (on ? ' on' : '') + '" data-act="toggle" data-v="' + key + '"' +
      ' data-f="tgl:' + key + '" role="switch" aria-checked="' + on + '" aria-label="' + esc(label) + '"><i></i></button>';
  }

  function widgetTgl(label) {
    var on = RP.widgetVisible;
    return '<button type="button" class="switch' + (on ? ' on' : '') + '" data-act="widgetToggle" data-f="tgl:widget"' +
      ' role="switch" aria-checked="' + on + '" aria-label="' + esc(label) + '"><i></i></button>';
  }
  function lockedTgl(label) {
    return '<span class="switch on locked" role="switch" aria-checked="true" aria-disabled="true" aria-label="' + esc(label) + '"><i></i></span>';
  }
  function btn(act, label, extra) {
    return '<button type="button" class="btn ' + (extra || '') + '" data-act="' + act + '" data-f="btn:' + act + '">' + esc(label) + '</button>';
  }
  function note(zh, en, warn) {
    return '<div class="note' + (warn ? ' warn' : '') + '">' + (warn ? I_WARN : I_INFO) + '<span>' + esc(L(zh, en)) + '</span></div>';
  }
  function noteKey(key, warn) {
    return '<div class="note' + (warn ? ' warn' : '') + '">' + (warn ? I_WARN : I_INFO) + '<span>' + esc(t(key)) + '</span></div>';
  }
  function formLabel(f) {
    return t({ chip: 'formChip', capsule: 'formCapsule', ring: 'formRing', dial: 'formDial' }[f] || 'formChip');
  }
  function wformLabel(f) {
    return t({ multi: 'wMulti', ring: 'wRing', squircle: 'wSquircle', capsule: 'wCapsule', battery: 'wBattery', digits: 'wDigits' }[f] || 'wMulti');
  }
  function sizeLabel(s) {
    return t({ s: 'sizeS', m: 'sizeM', l: 'sizeL' }[s] || 'sizeM');
  }

  /* ---------- page 1: devices ----------
     Three per-device surface flags live in the device table (chipShow / trayShow
     / widgetShow, true when the key is absent). Every surface reads them from the
     same snapshot, so a switch here is never flipped locally: the write goes to
     Rust and the row redraws when vov://state comes back with what happened. */
  function surfBtn(d, surface, on, label, aria) {
    return '<button type="button" class="srf' + (on ? ' on' : '') + '" data-act="surface" data-v="' + esc(d.id) + '"' +
      ' data-surface="' + surface + '" data-f="surf:' + esc(d.id) + ':' + surface + '"' +
      ' aria-pressed="' + on + '" aria-label="' + esc(aria) + ' · ' + esc(RP.nameOf(d)) + '">' + esc(label) + '</button>';
  }
  function surfCell(d) {
    var tray = d.trayShow !== false;
    var chip = d.chipShow !== false;
    var widget = d.widgetShow !== false;
    return '<div class="sdevsurf" role="group" aria-label="' + esc(L('显示位置', 'Where it shows')) + '">' +
      surfBtn(d, 'tray', tray, L('托盘', 'Tray'), L('在托盘显示', 'Show in the tray')) +
      surfBtn(d, 'chip', chip, L('任务栏', 'Taskbar'), L('在任务栏电量区显示', 'Show in the taskbar band')) +
      surfBtn(d, 'widget', widget, t('surfWidget'), t('devWidget')) +
      '</div>';
  }
  function setSurface(id, surface, on) {
    var write = RP.setDeviceSurface;
    if (typeof write !== 'function') {
      say('surf:' + id, '这个开关的写入接口还没接上，设备没有改动。',
        'The write call behind this switch is not wired up yet; nothing was changed.', 'warn');
      return;
    }
    write.call(RP, id, surface, on).catch(function (err) {
      failAt('surf:' + id, L('保存失败：', 'Save failed: '), L('保存失败：', 'Save failed: '), err);
    });
  }

  function devTools(d) {
    var id = d.id;
    var ov = lowOverride(d);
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
    var panelId = 'a-alert-panel-' + id;
    var panel = open
      ? '<div class="a-expand" id="' + esc(panelId) + '">' +
      '<div class="a-devlow"><span class="a-lab">' + esc(L('低电阈值', 'Low threshold')) + '</span>' +
      '<input type="number" min="5" max="50" step="1" inputmode="numeric" data-low-input="' + esc(id) + '" data-f="low:' + esc(id) + '" value="' + esc(draft) +
      '" placeholder="' + esc(L('全局' + globalT, 'Global ' + globalT)) + '" title="' + esc(L('全局默认 ' + globalT + '%', 'Global default ' + globalT + '%')) +
      '" aria-label="' + esc(L('低电阈值（留空继承全局 ' + globalT + '%）', 'Low threshold (blank inherits global ' + globalT + '%)') + ' · ' + RP.nameOf(d)) + '"><span>%</span>' +
      '<button type="button" class="btn" data-act="lowSave" data-v="' + esc(id) + '" data-f="lowsave:' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('保存', 'Save')) + '</button>' +
      '<button type="button" class="btn" data-act="lowClear" data-v="' + esc(id) + '" data-f="lowclear:' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('恢复全局', 'Restore global')) + '</button></div>' +
      '<div class="a-devalerts">' +
      '<button type="button" class="btn" data-act="alertSnooze" data-v="' + esc(id) + '" data-f="snooze:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('稍后 30 分钟', 'Snooze 30 min')) + '</button>' +
      '<button type="button" class="btn" data-act="alertMute" data-v="' + esc(id) + '" data-f="mute:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('静音到充电', 'Mute until charging')) + '</button>' +
      '<button type="button" class="btn" data-act="alertClear" data-v="' + esc(id) + '" data-f="clearalert:' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('清除提醒状态', 'Clear alert state')) + '</button></div>' +
      (lowMsg || alertErr ? '<div class="a-toolmsg ' + (alertErr ? 'err' : esc(lowMsg.kind)) + '">' + esc(alertErr || lowMsg.text) + '</div>' : '') +
      '</div>'
      : '';
    return '<div class="sdev-tools" data-devtools="' + esc(id) + '" data-open="' + (open ? 'true' : 'false') + '">' +
      '<div class="a-sum"><span class="a-summary">' + esc(summary) + '</span>' +
      '<button type="button" class="btn a-sumbtn" data-act="alertToggle" data-v="' + esc(id) + '" data-f="alerttoggle:' + esc(id) + '" aria-expanded="' + (open ? 'true' : 'false') + '"' +
      (open ? ' aria-controls="' + esc(panelId) + '"' : '') + (busy ? ' disabled' : '') + '>' + esc(open ? L('收起', 'Collapse') : L('设置', 'Settings')) + '</button></div>' +
      panel +
      '</div>';
  }

  function devRow(d) {
    var brand = RP.brandOf(d);
    var pct = RP.fmtPct(d);
    var editing = state.renameId === d.id;
    var name;
    if (editing) {
      var draft = state.renameDraft == null ? RP.nameOf(d) : state.renameDraft;
      name = '<input class="textinput" type="text" maxlength="32" autocomplete="off" spellcheck="false"' +
        ' data-act="renameInput" data-v="' + esc(d.id) + '" data-f="rename:' + esc(d.id) + '"' +
        ' value="' + esc(draft) + '" aria-label="' + esc(t('devRename')) + '" aria-describedby="nameLimit">';
    } else {
      name = '<button type="button" class="nmbtn" data-act="renameStart" data-v="' + esc(d.id) + '"' +
        ' data-f="nm:' + esc(d.id) + '" title="' + esc(t('devRename')) + '"' +
        ' aria-label="' + esc(t('devRename')) + '">' + esc(RP.nameOf(d)) + '</button>';
    }
    var sub = [RP.typeLabel(d), d.bt, d.stateLabel || t(RP.stateKey(d))];
    if (d.hostText) sub.push(d.hostText);
    var pinnedOn = !!d.pinned;
    var forgetArmed = state.forgetArm === d.id;
    var wired = RP.stateOf(d) === 'wired';
    var h = '<div class="sdev' + (d.hidden ? ' hid' : '') + (wired ? ' wired' : '') + '" data-dev="' + esc(d.id) + '" aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown">' +
      '<span class="sicon" style="--bc:' + esc(brand.color) + '">' + RP.brandMark(d.brand, 18) +
        (wired ? '<i class="swire" aria-hidden="true">' + plugSvg() + '</i>' : '') + '</span>' +
      '<div class="sinfo"><span class="au-line">' + name + '</span>' +
      '<span class="sub">' + esc(sub.filter(Boolean).join(' \u00b7 ')) + '</span></div>' +
      '<b class="spct ' + pctCls(d) + '">' + esc(pct) + (pct === '\u2014' || pct === '\u221e' ? '' : '%') + '</b>' +
      (d.hidden ? '' : surfCell(d)) +
      '<div class="sacts">' +
      '<button type="button" data-act="pin" data-v="' + esc(d.id) + '" data-f="pin:' + esc(d.id) + '"' + (pinnedOn ? ' class="on"' : '') +
      ' title="' + esc(t('devPinned')) + '" aria-label="' + esc(t('devPinned')) + '" aria-pressed="' + pinnedOn + '">' + I_PIN + '</button>' +
      (d.hidden
        ? '<button type="button" class="unhide" data-act="unhide" data-v="' + esc(d.id) + '" data-f="vis:' + esc(d.id) + '"' +
          ' title="' + esc(L('恢复显示', 'Show again')) + '" aria-label="' + esc(L('恢复显示', 'Show again')) + '">' +
          esc(L('显示', 'Show')) + '</button>'
        : '<button type="button" data-act="hide" data-v="' + esc(d.id) + '" data-f="vis:' + esc(d.id) + '"' +
          ' title="' + esc(t('devHide')) + '" aria-label="' + esc(t('devHide')) + '">' + I_EYE + '</button>') +
      '<button type="button" data-act="forget" data-v="' + esc(d.id) + '" data-f="del:' + esc(d.id) + '"' + (forgetArmed ? ' class="on"' : '') +
      ' title="' + esc(forgetArmed ? L('再点一次移除', 'Click again to remove') : t('devForget')) + '"' +
      ' aria-label="' + esc(t('devForget')) + '">' + I_TRASH + '</button>' +
      '</div></div>';
    if (editing) {
      h += '<span class="snote" id="nameLimit">' + esc(L('最多 32 个字符', 'Up to 32 characters')) + '</span>';
    }
    if (forgetArmed) {
      h += '<span class="snote warn" role="status">' +
        esc(L('再点一次移除按钮，这只会删掉本机记录。', 'Click remove again \u2014 this only deletes the local record.')) + '</span>';
    }
    return h + devTools(d) + noteFor('rename:' + d.id, '') + noteFor('surf:' + d.id, '');
  }

  /* The optimistic order: rows follow the order a drop just wrote until Rust's
     table agrees, so a rejection visibly snaps back instead of only logging. */
  function orderedDevices(list) {
    var pending = state.pendingOrder;
    if (!pending) return list;
    var rank = {};
    pending.forEach(function (id, at) { rank[id] = at; });
    return list.slice().sort(function (a, b) {
      var ra = rank[a.id] === undefined ? 1e6 : rank[a.id];
      var rb = rank[b.id] === undefined ? 1e6 : rank[b.id];
      return ra - rb;
    });
  }

  function pageDevices() {
    var vis = orderedDevices(RP.visible());
    var online = vis.filter(function (d) { return RP.stateOf(d) !== 'asleep'; });
    var asleep = vis.filter(function (d) { return RP.stateOf(d) === 'asleep'; });
    var hidden = orderedDevices(RP.devices.filter(function (d) { return d.hidden; }));
    var h = noteFor('order', '');
    /* The hint only appears beside real rows: an empty list keeps its own empty
       state, and three switches with no device to act on would be a lie. */
    if (vis.length || hidden.length) {
      /* One line covers the two chips; when the whole tray or the whole band is
         off in Appearance, the same line also says those chips cannot act. */
      var surfs = (RP.prefs || {}).surfaces;
      var tailZh = surfs === 'taskbar'
        ? '整个托盘已在「外观」里关掉，逐设备托盘开关这时不生效。'
        : (surfs === 'tray' ? '任务栏电量区已在「外观」里关掉，逐设备任务栏开关这时不生效。' : '');
      var tailEn = surfs === 'taskbar'
        ? 'The whole tray is off in Appearance, so the per-device tray switches cannot act right now.'
        : (surfs === 'tray' ? 'The taskbar band is off in Appearance, so the per-device taskbar switches cannot act right now.' : '');
      /* Only the state-dependent sentence is a note: why a per-device switch
         cannot act right now. The rest ("each device can...") only repeated the
         three chips on every row. */
      if (tailZh || tailEn) h += note(tailZh, tailEn, true);
    }
    h += card(t('devOnline', { n: online.length }), online.map(devRow).join('') ||
      '<div class="empty">' + esc(t('noDevicesHint')) + '</div>', '');
    h += card(t('devAsleep', { n: asleep.length }), asleep.map(devRow).join('') ||
      '<div class="empty">' + esc(t('allAsleepHint')) + '</div>');
    if (hidden.length) h += card(t('hiddenSection'), hidden.map(devRow).join(''));
    h += card(t('devDetected'),
      row('rescan', t('addDevice'), btn('rescan', t('rescan')), ''), '');
    h += card(t('noBatteryCta'),
      '<div class="cta">' + btn('wizard', t('adaptNow'), 'solid') + btn('adapt-ai', L('AI 适配助手', 'AI adapter'), '') + '</div>' +
      noteFor('wizard', ''));
    return h;
  }

  /* ---------- device order: a drag, and Alt+Up/Down as its keyboard twin ----------
     The list is split into derived sections (online / asleep / hidden), so a drop
     is translated back into the one order Rust stores: the complete device table
     with the dragged id placed in front of the row it was dropped on. That is the
     rule the panel and the other two skins already use, so a drag here and a drag
     there cannot end up as two different orders. */
  var drag = null;
  var dropLine = null;
  var orderSuppress = false;

  function devRows() {
    return Array.prototype.slice.call(paneEl.querySelectorAll('.sdev'));
  }
  function rowOfDev(id) {
    var all = devRows();
    for (var i = 0; i < all.length; i++) if (all[i].getAttribute('data-dev') === id) return all[i];
    return null;
  }
  /* Only rows the table can actually re-order: a hidden device is not part of
     RP.visible(), so it has no slot of its own to be dropped into. */
  function draggable(row) {
    if (!row || state.renameId) return false;
    var dev = RP.byId(row.getAttribute('data-dev'));
    return !!dev && !dev.hidden;
  }
  function sectionRows(row) {
    var out = [];
    var parent = row.parentNode;
    for (var i = 0; i < parent.children.length; i++) {
      if (parent.children[i].classList.contains('sdev')) out.push(parent.children[i]);
    }
    return out;
  }
  function visibleRest(id) {
    return RP.visible().map(function (d) { return d.id; }).filter(function (other) { return other !== id; });
  }
  function sameOrder(a, b) {
    if (a.length !== b.length) return false;
    for (var i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  /* The complete id list with `id` at slot `index` of the visible order; hidden
     rows keep their position relative to the visible ones. */
  function reorderedIds(id, index) {
    var visible = visibleRest(id);
    index = Math.max(0, Math.min(visible.length, index));
    visible.splice(index, 0, id);
    var rest = RP.devices.map(function (d) { return d.id; }).filter(function (other) { return other !== id; });
    var after = visible[visible.indexOf(id) + 1];
    var at = after === undefined ? rest.length : rest.indexOf(after);
    if (at < 0) at = rest.length;
    rest.splice(at, 0, id);
    return rest;
  }
  function commitOrder(id, index) {
    var before = RP.devices.map(function (d) { return d.id; });
    var ids = reorderedIds(id, index);
    if (sameOrder(ids, before)) return;
    state.pendingOrder = ids;
    if (state.msg && state.msg.act === 'order') state.msg = null;
    render();
    RP.reorder(ids).then(function () {
      /* Keep the dropped order until the table really matches it, so a bare ack
         cannot flash the old order back for one frame. */
      if (sameOrder(RP.devices.map(function (d) { return d.id; }), ids)) state.pendingOrder = null;
      render();
    }).catch(function (err) {
      state.pendingOrder = null;      // fall back to the order Rust really has
      failAt('order', L('排序未保存：', 'Order not saved: '), L('排序未保存：', 'Order not saved: '), err);
    });
  }

  /* Where a drop at y lands inside the dragged row's own card: the row it goes in
     front of (null = end of that card) and the slot index the table receives. */
  function dropSlot(y) {
    var rows = sectionRows(drag.row).filter(function (row) { return row !== drag.row; });
    var reduced = visibleRest(drag.id);
    var before = null;
    for (var i = 0; i < rows.length; i++) {
      var rect = rows[i].getBoundingClientRect();
      if (y < rect.top + rect.height / 2) { before = rows[i]; break; }
    }
    var lastRow = rows[rows.length - 1];
    var index = before
      ? reduced.indexOf(before.getAttribute('data-dev'))
      : (lastRow ? reduced.indexOf(lastRow.getAttribute('data-dev')) + 1 : 0);
    return { before: before, last: lastRow, index: Math.max(0, index) };
  }
  function ensureDropLine() {
    if (!dropLine || dropLine.parentNode !== paneEl) {
      dropLine = document.createElement('div');
      dropLine.className = 'dropline';
      dropLine.setAttribute('aria-hidden', 'true');
      paneEl.appendChild(dropLine);
    }
    return dropLine;
  }
  function paintDropLine(slot) {
    var line = ensureDropLine();
    var anchor = slot.before || slot.last;
    if (!anchor) { line.style.display = 'none'; return; }
    var rect = anchor.getBoundingClientRect();
    var box = paneEl.getBoundingClientRect();
    var left = box.left + paneEl.clientLeft - paneEl.scrollLeft;
    var top = box.top + paneEl.clientTop - paneEl.scrollTop;
    line.style.width = Math.round(rect.width) + 'px';
    line.style.transform = 'translate(' + Math.round(rect.left - left) + 'px,' +
      Math.round((slot.before ? rect.top : rect.bottom) - top - 1) + 'px)';
    line.style.display = 'block';
  }
  function dropIndexAt(y) { return dropSlot(y).index; }

  function startDrag() {
    drag.active = true;
    drag.row.classList.add('dragging');
    paneEl.classList.add('is-reordering');
    ensureDropLine();
  }
  function stopDrag() {
    if (!drag) return;
    var row = drag.row;
    drag = null;
    if (row) row.classList.remove('dragging');
    paneEl.classList.remove('is-reordering');
    if (dropLine) dropLine.style.display = 'none';
  }
  /* The keyboard twin of a drop: trade places with the neighbour inside the same
     section, then write the complete order the same way a drop does. */
  function moveRowBy(id, dir) {
    var row = rowOfDev(id);
    if (!draggable(row)) return;
    var rows = sectionRows(row);
    var pos = rows.indexOf(row);
    var target = rows[pos + dir];
    if (!target) return;
    var reduced = visibleRest(id);
    var before = dir < 0 ? target : (rows[pos + 2] || null);
    var index = before
      ? reduced.indexOf(before.getAttribute('data-dev'))
      : reduced.indexOf(target.getAttribute('data-dev')) + 1;
    commitOrder(id, index < 0 ? reduced.length : index);
  }

  /* A press only becomes a drag after 4px of travel, so a short tap on the name
     still opens rename and a tap on pin / hide / remove keeps its own click. */
  paneEl.addEventListener('pointerdown', function (event) {
    if (event.button !== 0) return;
    var el = event.target;
    var row = el && el.closest ? el.closest('.sdev') : null;
    if (!row || !draggable(row)) return;
    if (el.closest('.sacts') || el.closest('.sdevsurf')) return;
    drag = {
      id: row.getAttribute('data-dev'), row: row, pointerId: event.pointerId,
      x: event.clientX, y: event.clientY, active: false
    };
  });
  document.addEventListener('pointermove', function (event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) {
      var dx = event.clientX - drag.x;
      var dy = event.clientY - drag.y;
      if (dx * dx + dy * dy <= 16) return;
      startDrag();
    }
    if (event.cancelable) event.preventDefault();     // no text selection mid-drag
    paintDropLine(dropSlot(event.clientY));
    /* No rAF loop: the pane scrolls while the pointer keeps moving near an edge. */
    var box = paneEl.getBoundingClientRect();
    if (event.clientY < box.top + 36) paneEl.scrollTop -= 14;
    else if (event.clientY > box.bottom - 36) paneEl.scrollTop += 14;
  }, { passive: false });
  document.addEventListener('pointerup', function (event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.active) { drag = null; return; }        // a short press stays a click
    var index = dropIndexAt(event.clientY);
    var id = drag.id;
    stopDrag();
    orderSuppress = true;
    window.setTimeout(function () { orderSuppress = false; }, 0);
    commitOrder(id, index);
  });
  document.addEventListener('pointercancel', function (event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    stopDrag();
  });
  /* The window can be hidden mid-drag and the pointerup never arrives. */
  window.addEventListener('blur', function () { stopDrag(); });

  /* ---------- page 2: appearance ---------- */
  function pageLook() {
    var prefs = RP.prefs || {};
    var forms = [['chip', t('formChip')], ['capsule', t('formCapsule')], ['ring', t('formRing')], ['dial', t('formDial')]];
    var bandTheme = 'dark';
    /* The specimen beside the form selector is the real band, not a shrunken
       one: fit() at the band's own width, so it lists the same devices in the
       same order as the taskbar (the old cap of 3 was a second opinion). */
    var paneW = (paneEl && paneEl.clientWidth) || 720;
    /* First paint estimate only; fitBandSpecimens() re-fits to the strip's real
       width once the row is laid out. */
    var band = bandSpecimen(prefs.trayForm, Math.max(120, paneW - 150), state.bandSide);
    var demo = minDev();
    var demoP = demo && demo.battery != null ? demo.battery : 62;
    // The style preview must show the arcs themselves even when the sample
    // device is asleep: a grey asleep reading hides the very shape being chosen.
    var demoColor = !demo || demo.battery == null || RP.stateOf(demo) === 'asleep'
      ? '#6E8BFF'
      : stColor(demo);
    var h = '';

    /* The strip is a miniature of the bar, not a floating row of plates: a full
       width, Windows' own mark at the left, the batch at the right end and the
       clock last. The owner asked for this after seeing the bare chips sit at
       the left of a 292 px plate: a taskbar preview has to look like a taskbar,
       and the batch is right-aligned in both 图二 (short) and 图三 (long). */
    h += card(t('lookTray'),
      row('trayForm', '', '<div class="ctlleft">' + seg('trayForm', 'seg', prefs.trayForm, forms) + '</div>', '', true) +
      '<div class="bandcap">' + esc(t('taskbar')) + '</div>' +
      '<div class="bandbar" data-theme="' + bandTheme + '" data-align="' + (state.bandAlign || 'right') + '">' +
      '<span class="tbwin" aria-hidden="true"><i></i><i></i><i></i><i></i></span>' +
      '<span class="vovband-wrap" data-theme="' + bandTheme + '">' + band + '</span>' +
      '<span class="clock" data-clock aria-hidden="true">' + esc(RP.time(Date.now())) + '</span>' +
      '</div>', '');
    /* Block layout: the two buttons and the preview ring need the full column, or
       the preview gets squeezed to nothing and "三段弧" looks like it never drew. */
    h += card(t('ringStyle'),
      '<div class="srow block" data-row="ringStyle">' +
      '<div class="sc"><div class="ringctl">' +
      seg('ringStyle', 'seg', prefs.ringStyle, [['continuous', t('ringContinuous')], ['segmented', t('ringSegmented')]], true) +
      '<span class="ringdemo" aria-hidden="true">' + ringSvg(46, demoP, demoColor, 4.2, prefs.ringStyle) +
      '</span></div></div></div>' + noteFor('ringStyle', ''), '');

    /* No accent picker in this card any more: AURORA is glacier blue and nothing
       else, so --accent is fixed in this page's :root (and in aurora.css) and
       there is no second colour to choose. The card ends on the tray glyph -
       no empty row where the dots were. */
    h += card(t('lookPanel'),
      row('pairedName', t('pairedName'), tgl('pairedName', t('pairedName')),
        prefs.pairedName && RP.visible()[0] && RP.visible()[0].hostText ? RP.visible()[0].hostText : '') +
      row('surfaces', L('任务栏与托盘', 'Taskbar & tray'),
        seg('surfaces', 'seg', prefs.surfaces,
          [['both', t('surfBoth')], ['taskbar', t('surfTaskbar')], ['tray', t('surfTray')]]), '') +
      row('trayGlyph', t('trayGlyphLabel'), tgl('trayGlyph', t('trayGlyphLabel')), ''), '');

    h += card(t('lookSkin'),
      VOVSkinCards.html(prefs.skin || 'aurora') + noteFor('skin', ''), '');

    h += card(L('显示与主题', 'Display & theme'),
      '<div class="srow block" data-row="displayTarget"><div class="sl"><b>' + esc(t('lookDisplay')) + '</b></div>' +
      '<div class="sc">' + RP.displayChooserHtml('aurora') + '</div></div>' + noteFor('displayTarget', ''));
    return h;
  }

  /* ---------- page 3: widgets ---------- */
  function petPicker(cur) {
    var h = '<span class="petsel" role="group" aria-label="' + esc(t('pet')) + '">';
    h += '<button type="button" data-act="pet" data-v="none" data-f="pet:none"' + (cur === 'none' ? ' class="on"' : '') +
      ' aria-pressed="' + (cur === 'none') + '">' + esc(t('petNone')) + '</button>';
    h += RP.PETS.map(function (p) {
      var label = RP.lang === 'en' ? p.en : p.zh;
      var on = cur === p.id;
      return '<button type="button" data-act="pet" data-v="' + esc(p.id) + '" data-f="pet:' + esc(p.id) + '"' +
        (on ? ' class="on"' : '') + ' aria-label="' + esc(label) + '" aria-pressed="' + on + '" title="' + esc(label) + '">' +
        '<span class="glyph" aria-hidden="true">' + VOVPets.svg(p.id, 'aurora', 22) + '</span></button>';
    }).join('');
    /* The row is the control only: every button already draws its own character
       at 22px. The standalone 44px specimen that sat next to it was the black
       blob in the screenshot, so it is gone - no second, larger copy. */
    return '<span class="petwrapx">' + h + '</span>';
  }

  /* The three size boxes draw the window each size really gives the current
     form. Before the preview frame has booted there is no geometry table (the
     runtime inside the frame owns it), so a neutral set keeps the row from
     collapsing and syncSizeBoxes() redraws it the moment the table exists. */
  var SIZE_KEYS = ['s', 'm', 'l'];
  function sizeBoxes() {
    var prefs = RP.prefs || {};
    var g = SIZE_KEYS.map(function (k) { return sizeGeom(k); });
    var maxW = 0, maxH = 0;
    g.forEach(function (x) { if (x) { maxW = Math.max(maxW, x.w); maxH = Math.max(maxH, x.h); } });
    /* Scale the biggest window down to 96 x 56: the row keeps the card's width
       and the three rects still differ in both directions. */
    var scale = maxW ? Math.min(1, 96 / maxW, 56 / maxH) : 0;
    return SIZE_KEYS.map(function (key, i) {
      var on = prefs.widgetSize === key;
      var x = g[i];
      var w = x ? Math.max(26, Math.round(x.w * scale)) : [58, 70, 86][i];
      var h = x ? Math.max(15, Math.round(x.h * scale)) : [30, 36, 44][i];
      return '<button type="button" class="sizebox' + (on ? ' on' : '') + '" data-act="widgetSize" data-v="' + key + '"' +
        ' data-f="ws:' + key + '" aria-pressed="' + on + '">' +
        '<span class="szw" style="width:' + w + 'px;height:' + h + 'px"></span>' +
        '<b>' + esc(sizeLabel(key)) + '</b></button>';
    }).join('');
  }
  function sizeReadout() {
    var prefs = RP.prefs || {};
    var g = sizeGeom();
    if (g && g.icon) return L('图标模式', 'Icon mode') + ' · ' + g.w + 'px';
    return sizeLabel(prefs.widgetSize) + (g ? ' · ' + g.w + 'px' : '');
  }
  /* Redraw the size card from the live geometry (the frame's own W table).
     Patched in place, not re-rendered: a focused size button keeps its focus
     when the frame finishes booting. Idempotent, and a no-op off this page. */
  function syncSizeBoxes() {
    if (state.page !== 'widget') return;
    var row = paneEl.querySelector('.sizerow');
    if (!row) return;
    var hint = document.getElementById('sizeHint');
    if (hint) hint.textContent = sizeReadout();
    var g = SIZE_KEYS.map(function (k) { return sizeGeom(k); });
    var maxW = 0, maxH = 0;
    g.forEach(function (x) { if (x) { maxW = Math.max(maxW, x.w); maxH = Math.max(maxH, x.h); } });
    if (!maxW) return;
    var scale = Math.min(1, 96 / maxW, 56 / maxH);
    var buttons = row.querySelectorAll('.sizebox');
    Array.prototype.forEach.call(buttons, function (btn, i) {
      var x = g[i];
      var rect = btn.querySelector('.szw');
      if (!x || !rect) return;
      rect.style.width = Math.max(26, Math.round(x.w * scale)) + 'px';
      rect.style.height = Math.max(15, Math.round(x.h * scale)) + 'px';
    });
  }

  function pageWidget() {
    var prefs = RP.prefs || {};
    /* Four slots is the shape every form draws; the count must be what is
       actually drawn, not what the filter would allow. */
    var shownN = Math.min(4, widgetList().length);
    /* Only the hit target and the label are markup here: the drawing is the real
       widget page, positioned over .fmini by placeFormTiles(). */
    var tiles = FORM_LIST.map(function (fm) {
      var on = prefs.widgetForm === fm;
      return '<button type="button" class="formtile' + (on ? ' on' : '') + '" data-act="widgetForm" data-v="' + fm + '"' +
        ' data-form="' + fm + '" data-f="wf:' + fm + '" aria-pressed="' + on + '">' +
        '<span class="fmini"></span><b>' + esc(wformLabel(fm)) + '</b></button>';
    }).join('');
    /* Three windows, not three labels: each box draws the card the size really
       gives this form (the same table the preview frame reports), and the card
       header prints the current width in px. 中 and 大 cannot be two names for
       one box any more. */
    var sizes = sizeBoxes();
    var opacity = Math.max(20, Math.min(100, typeof prefs.widgetOpacity === 'number' ? prefs.widgetOpacity : 72));
    var h = '';
    h += card(L('桌面', 'Desktop'), row('widget', t('wShow'), widgetTgl(t('wShow')), ''), '');
    h += card(t('wForm'), row('widgetForm', '', '<div class="formgrid">' + tiles + '</div>', '', true), '');
    /* No specimen of its own: the size changes the widget drawn in the preview
       column, and a second drawing here was a second opinion about both. */
    h += card(t('wSize'), row('widgetSize', '', '<div class="sizerow">' + sizes + '</div>', '', true) +
      (prefs.displayMode === 'icon'
        ? '<div class="mini sizenote">' +
          esc(L('图标模式固定 80px；尺寸在卡片、任务栏、右缘模式下生效。',
            'Icon mode is a fixed 80 px badge; size applies in card, taskbar and right-edge modes.')) +
          '</div>'
        : ''),
      sizeReadout(), 'sizeHint');
    h += card(t('wOpacity'),
      row('widgetOpacity', '', '<div class="ctlleft"><div class="aop"><input type="range" class="aop-range" data-widget-opacity min="20" max="100" step="5" value="' + opacity +
      '" aria-label="' + esc(t('wOpacity')) + '"><span class="aop-val" data-wopacity-val>' + opacity + '%</span></div></div>', '', true), '');
    h += card(t('widgetFilter'),
      row('widgetFilter', '', '<div class="ctlleft">' + seg('widgetFilter', 'seg', prefs.widgetFilter,
        [['all', t('filterAll')], ['featured', t('filterFeatured')]]) + '</div>', '', true) +
      '<div class="dmstate"><span>' + esc(L('当前显示', 'Showing')) + ' <b>' + shownN + '</b> / ' + RP.visible().length +
      ' \u00b7 ' + esc(L('已固定', 'pinned')) + ' ' + RP.pinned().length + '</span></div>', '');
    h += card(t('displayMode'),
      row('displayMode', '', '<div class="ctlleft">' + seg('displayMode', 'seg', prefs.displayMode,
        [['card', t('dispCard')], ['taskbar', t('dispTaskbar')], ['right', t('dispRight')], ['icon', t('dispIcon')]], true) + '</div>', '', true), '');
    h += card(t('petWidget'),
      row('pet', '', '<div class="ctlleft"><div class="petctl">' + petPicker(prefs.pet) + '</div></div>', '', true) +
      row('petImport', '',
        '<div class="ctlleft"><div class="petctl">' + btn('petImport', t('petImport')) +
        (RP.petImage() ? btn('petClear', t('petClear')) : '') +
        (RP.petImage() ? '<span class="mini">' + esc(RP.petImage().split(/[\\/]/).pop()) + '</span>' : '') +
        '</div><span class="mini">' + esc(L('PNG/GIF/WebP/JPEG ≤ 4 MB', 'PNG/GIF/WebP/JPEG up to 4 MB')) + '</span></div>',
        '', true), '');
    h += card(t('wLock'),
      row('widgetLocked', t('wLock'), tgl('widgetLocked', t('wLock')), '') +
      row('widgetReset', L('位置', 'Position'), btn('widgetReset', L('回到默认位置', 'Reset position')),
        '') +
      row('widgetClickThrough', t('wClick'), tgl('widgetClickThrough', t('wClick')), '') +
      row('widgetAnim', t('wAnim'), tgl('widgetAnim', t('wAnim')), ''), '');
    return h;
  }

  /* ---------- page 4: alerts ---------- */
  function pageAlert() {
    var prefs = RP.prefs || {};
    var h = '';
    h += card(t('alertEnable'),
      row('notifyEnabled', t('alertEnable'), tgl('notifyEnabled', t('alertEnable')), '') +
      row('threshold', L('默认低电阈值', 'Default low threshold'),
        seg('threshold', 'segnum', prefs.threshold, [[15, '15%'], [20, '20%'], [30, '30%']]),
        '') +
      row('fullAlert', t('alertFull'), tgl('fullAlert', t('alertFull')), '') +
      row('chargeAlert', L('开始充电时提醒', 'Notify when charging starts'),
        tglDef('chargeAlert', L('开始充电时提醒', 'Notify when charging starts'), true), ''), '');

    h += card(t('alertDnd'),
      row('dndEnabled', t('alertDnd'), tgl('dndEnabled', t('alertDnd')), '') +
      row('dndFrom', t('from') + ' / ' + t('to'),
        '<input class="timeinput" type="time" value="' + esc(prefs.dndFrom) + '" data-act="time" data-k="dndFrom"' +
        ' data-f="time:dndFrom" aria-label="' + esc(t('from')) + '">' +
        '<span class="mini">' + esc(t('to')) + '</span>' +
        '<input class="timeinput" type="time" value="' + esc(prefs.dndTo) + '" data-act="time" data-k="dndTo"' +
        ' data-f="time:dndTo" aria-label="' + esc(t('to')) + '">',
        RP.inDnd() ? t('notifDnd') : ''), '');
    h += card(t('alertGame'),
      row('gameDefer', t('alertGame'), tgl('gameDefer', t('alertGame')), ''));
    return h;
  }

  /* ---------- page 5: reading ---------- */
  function providersHtml() {
    var map = {};
    RP.visible().forEach(function (d) {
      var key = String(d.provider || '').split(' \u00b7 ')[0] || L('未识别', 'Unknown');
      map[key] = (map[key] || 0) + 1;
    });
    var keys = Object.keys(map);
    if (!keys.length) return '<div class="mini">' + esc(t('noDevices')) + '</div>';
    return keys.map(function (k) {
      return '<div class="provider"><span>' + esc(t('providerRow', { name: k, n: map[k] })) + '</span></div>';
    }).join('');
  }
  function pageRead() {
    var prefs = RP.prefs || {};
    var unread = RP.visible().filter(function (d) { return d.battery == null && RP.stateOf(d) !== 'wired'; });
    var last = RP.lastReadMs
      ? t('readLast', { t: RP.time(RP.lastRead), ms: RP.lastReadMs })
      : L('上次读取 —（还没读过）', 'Last read — (never read)');
    var h = '';
    h += card(t('readInterval'),
      row('refreshMin', t('readInterval'),
        seg('refreshMin', 'segnum', prefs.refreshMin,
          [[1, '1 min'], [5, '5 min'], [15, '15 min'], [30, '30 min']]), '') +
      row('chargeBoost', t('readBoost'), tgl('chargeBoost', t('readBoost')), '') +
      row('sleepBackoff', t('readSleep'), tgl('sleepBackoff', t('readSleep')), ''), '');
    h += card(t('readReadOnly'),
      row('readOnly', '',
        '<div class="ctlleft">' + lockedTgl(t('readReadOnly')) + '<span class="tag ver">' + esc(t('readOnlyBadge')) + '</span></div>',
        '', true), '');
    h += card(t('readNow'),
      row('readNow', '', '<div class="ctlleft">' + btn('readNow', t('refresh'), 'solid') +
        '<span class="mini">' + esc(last) + '</span></div>', '', true) +
      (unread.length ? '<div class="note warn">' + I_WARN + '<span>' +
        esc(t('readFail', { n: unread.length })) + '</span></div>' : ''), '');
    h += card(t('readProviders'), providersHtml());
    return h;
  }

  /* ---------- page 6: general ---------- */
  function pageGeneral() {
    var h = '';
    h += card(t('genLang'),
      row('lang', '', '<div class="ctlleft">' + seg('lang', 'lang', RP.lang, [['zh', t('langZh')], ['en', t('langEn')]]) +
        '</div>', '', true), '');
    h += card(t('genAutostart'),
      row('autostart', t('genAutostart'), tgl('autostart', t('genAutostart')), '') +
      row('startMin', t('genStartMin'), tgl('startMin', t('genStartMin')), '') +
      row('single', t('genSingle'), lockedTgl(t('genSingle')), ''), '');
    /* The launch check is the only network feature, so this card says so in one
       line instead of leaving the reader to guess what goes online. */
    h += card(L('更新', 'Updates'),
      row('updateCheckOnLaunch', L('启动时检查更新', 'Check for updates on launch'),
        tglDef('updateCheckOnLaunch', L('启动时检查更新', 'Check for updates on launch'), true),
        L('每次打开 VOV 会在后台静默检查一次。', 'Every launch quietly checks once in the background.')) +
      note('只在检查更新和下载安装包时访问 GitHub，其余时间不联网。',
        'GitHub is contacted only for an update check or an installer download; nothing else goes online.'), '');
    h += card(t('genCtrlK'),
      row('ctrlK', t('genCtrlK'), tgl('ctrlK', t('genCtrlK')),
        '') +
      row('reduceMotion', t('genReduce'), tgl('reduceMotion', t('genReduce')), ''), '');
    h += card(t('resetDefaults'),
      '<div class="cta"><div class="sl"><span>' +
      esc(L('全部偏好回到出厂默认，设备表不动。', 'Every pref returns to its shipped default; the device table stays.')) + '</span></div>' +
      (state.resetArm
        ? btn('resetConfirm', L('确认恢复', 'Confirm reset'), 'solid') + btn('resetCancel', L('取消', 'Cancel'))
        : btn('resetAll', t('resetDefaults'), 'danger')) + '</div>' + noteFor('reset', ''), '');
    return h;
  }

  /* ---------- page 7: stats ---------- */
  function statsDev() {
    var list = RP.visible();
    if (!list.length) return null;
    var pick = null;
    for (var i = 0; i < list.length; i++) if (list[i].id === state.statsDev) pick = list[i];
    if (!pick) {
      pick = list[0];
      state.statsDev = pick.id;
    }
    return pick;
  }
  function segLocal(key, value, opts, small) {
    return '<div class="seg' + (small ? ' sm' : '') + '" role="group">' + opts.map(function (o) {
      var on = String(value) === String(o[0]);
      return '<button type="button" data-act="local" data-k="' + key + '" data-v="' + esc(o[0]) + '"' +
        ' data-f="loc:' + key + ':' + esc(o[0]) + '"' + (on ? ' class="on"' : '') +
        ' aria-pressed="' + on + '">' + esc(o[1]) + '</button>';
    }).join('') + '</div>';
  }
  /* The empty state reports how far the collection is: the curve starts with
     the second daily record, so "1 / 2 days" is the real distance left. */
  function statsProgress(d) {
    var days = d ? Math.max(0, Math.min(2, d.historyDays || 0)) : 0;
    var pct = Math.round(days / 2 * 100);
    var label = L('已记录 ' + days + ' / 2 天 · 曲线从第二天开始',
      days + ' / 2 days recorded · the curve starts on the second day');
    return '<div class="empty">' + esc(t('statsEmptyHint')) +
      '<div class="statprog" role="img" aria-label="' + esc(label) + '"><i style="width:' + pct + '%"></i></div>' +
      '<span class="statprog-t">' + esc(label) + '</span></div>';
  }
  function statsWired() {
    return '<div class="empty wiredstats"><b><span aria-hidden="true">\u221e</span> ' + esc(L('有线供电', 'Wired power')) + '</b>' +
      '<span>' + esc(L('这台设备由线缆持续供电，没有电池可测，因此没有电量曲线。',
        'This device is powered by its cable and has no battery to measure, so there is no level curve.')) + '</span></div>';
  }

  function pageStats() {
    var list = RP.visible();
    var days = state.statsRange;
    var honest = L('曲线只画真正测到的采样，采样不足时留空。',
      'The curve only draws samples that were actually measured; too few samples leave it empty.');
    if (!list.length) {
      return card(t('statsCurve'), statsProgress(null)) + card(L('最近 48 小时', 'Last 48 hours'), history48Card(null), '');
    }
    var d = statsDev();
    var hist48 = history48Card(d);
    var hist = d ? RP.historySlots(d, days) : [];
    var pct = d ? RP.fmtPct(d) : '\u2014';
    var controls = row('statsRange', t('statsRange'),
      segLocal('statsRange', days, [[7, t('days7')], [14, t('days14')]])) +
      row('statsDev', t('devices'),
        segLocal('statsDev', d ? d.id : '', list.slice(0, 5).map(function (x) {
          return [x.id, RP.nameOf(x)];
        }), false), '');
    var recorded = hist.filter(function (x) { return x.recorded; });
    if (d && RP.stateOf(d) === 'wired') {
      return card(t('statsCurve'), controls + statsWired()) + card(L('最近 48 小时', 'Last 48 hours'), hist48, '');
    }
    if (!d || pct === '\u2014' || !recorded.length) {
      return card(t('statsCurve'), controls + statsProgress(d)) + card(L('最近 48 小时', 'Last 48 hours'), hist48, '');
    }
    var sum = 0;
    var low = 100;
    var high = 0;
    recorded.forEach(function (x) {
      sum += x.value;
      if (x.min != null) low = Math.min(low, x.min);
      if (x.max != null) high = Math.max(high, x.max);
    });
    var avg = Math.round(sum / recorded.length);
    var drainDay = d.drain ? d.drain * 24 : 0;
    var standby = RP.standby(d);
    var totalSamples = recorded.reduce(function (n, x) { return n + (x.samples || 0); }, 0);
    var sampleText = totalSamples > 0 ? L(' · 共 ' + totalSamples + ' 次读数', ' · ' + totalSamples + ' readings') : '';
    var threshold = Number(RP.getPref('threshold'));
    var coverage = L('已记录 ' + recorded.length + ' / ' + days + ' 天' + sampleText +
      '；空白表示那天没有读数，休眠或关机期间不补点',
      recorded.length + ' / ' + days + ' days' + sampleText +
      '; a gap means no reading (sleep or power-off adds no point)');
    var h = '';
    h += card(t('statsCurve'), controls +
      '<div class="chartbox">' + RP.statsSvg(hist, threshold) + '</div>' +
      '<div class="chartx">' + hist.map(function (x) {
        return '<span>' + esc(x.today ? 'D-0' : ((days === 7 || x.age % 2 === 0) ? x.label : '')) + '</span>';
      }).join('') + '</div>' +
      note(recorded.length < days || (totalSamples > 0 && totalSamples < recorded.length * 3) ? coverage : honest,
        recorded.length < days || (totalSamples > 0 && totalSamples < recorded.length * 3) ? coverage : honest,
        recorded.length < days || (totalSamples > 0 && totalSamples < recorded.length * 3)), t('drained'));
    h += card(L('最近 48 小时', 'Last 48 hours'), hist48, '');
    h += card(t('statsDrain'),
      '<div class="facts">' +
      '<div class="fact"><em>' + esc(t('statsCurve')) + '</em><b>' + esc(t('statsPct', { n: avg })) +
      (high > low ? ' <span class="mini">' + low + '\u2013' + high + '%</span>' : '') + '</b></div>' +
      '<div class="fact"><em>' + esc(L('使用耗电', 'Active drain')) + '</em><b>' +
      (drainDay > 0 ? esc(t('statsPerDay', { n: drainDay.toFixed(1) })) : '\u2014') +
      '<br><span class="mini standby" data-standby title="' + esc(standby.title) + '">' +
      esc(standby.text) + '</span>' +
      '</b></div>' +
      '<div class="fact"><em>' + esc(t('statsLeft')) + '</em><b>' + esc(RP.remainShort(d) || '\u2014') + '</b></div>' +
      '<div class="fact"><em>' + esc(L('已记录', 'Recorded')) + '</em><b>' + recorded.length + ' / ' + days + '</b></div>' +
      '</div>', '');
    return h;
  }

  /* ---------- page 8: about ---------- */
  function metric(fn) {
    if (!state.metrics) return '\u2014';
    try { return fn(state.metrics); } catch (e) { return '\u2014'; }
  }
  /* ---------- updates: one state machine, drawn from the shell's status ----------
     updateCheck / updateApply / updateState / onUpdate all resolve to the same
     camelCase status, so nothing below is invented: the version, the byte counts
     and the failure text are exactly what the shell last sent. The single local
     flag (updBusy) only disables the button between the press and the first
     status; it never claims a state of its own. */
  function updBytes(n) {
    n = Number(n) || 0;
    if (n >= 1048576) return (n / 1048576).toFixed(1) + ' MB';
    if (n >= 1024) return Math.round(n / 1024) + ' KB';
    return n + ' B';
  }
  function updCurrent() {
    return state.update && state.update.current ? String(state.update.current) : appVersion();
  }
  function updFail(message) {
    state.updBusy = false;
    state.update = {
      state: 'failed', current: updCurrent(), latest: null, assetName: null,
      downloadedBytes: 0, sizeBytes: null, notes: null, publishedAt: null,
      error: message, checkedAt: Date.now()
    };
    render();
  }
  function updButton(act, label, busy) {
    return '<button type="button" class="btn' + (busy ? '' : ' solid') + '" data-act="' + act + '" data-f="btn:' + act + '"' +
      (busy ? ' disabled' : '') + '>' + esc(label) + '</button>';
  }
  function updMarkup() {
    var u = state.update;
    var st = u && u.state ? String(u.state) : 'idle';
    var cur = updCurrent();
    var latest = u && u.latest ? String(u.latest) : '';
    var line = '';
    var bar = '';
    var meta = '';
    var action = '';
    if (st === 'checking') {
      line = L('正在向 GitHub 查询最新发行版…', 'Asking GitHub for the latest release…');
      action = updButton('checkUpdate', t('aboutChecking'), true);
    } else if (st === 'available') {
      line = L('新版本 ' + latest + '（当前 ' + cur + '）', 'Version ' + latest + ' is available (current ' + cur + ')');
      action = updButton('updateApply', L('下载并安装', 'Download and install'), state.updBusy);
    } else if (st === 'downloading') {
      var got = Number(u.downloadedBytes) || 0;
      var size = u.sizeBytes == null ? null : Number(u.sizeBytes);
      var pct = size && size > 0 ? Math.max(0, Math.min(100, Math.round(got / size * 100))) : null;
      line = pct == null
        ? L('正在下载 ' + latest + '，已下载 ' + updBytes(got), 'Downloading ' + latest + ', ' + updBytes(got) + ' so far')
        : L('正在下载 ' + latest + '，已下载 ' + updBytes(got) + ' / ' + updBytes(size) + '（' + pct + '%）',
            'Downloading ' + latest + ', ' + updBytes(got) + ' / ' + updBytes(size) + ' (' + pct + '%)');
      if (pct != null) bar = '<span class="updbar" aria-hidden="true"><i style="width:' + pct + '%"></i></span>';
      action = updButton('updateApply', L('下载中…', 'Downloading…'), true);
    } else if (st === 'ready') {
      line = L('安装包已下载完成（' + updBytes(u.sizeBytes == null ? u.downloadedBytes : u.sizeBytes) + '）。',
        'The installer is downloaded (' + updBytes(u.sizeBytes == null ? u.downloadedBytes : u.sizeBytes) + ').');
      action = updButton('updateApply', L('安装并重启', 'Install and restart'), state.updBusy);
    } else if (st === 'installing') {
      line = L('正在安装，VOV 会自动重启。', 'Installing — VOV restarts on its own.');
      action = updButton('updateApply', L('安装中…', 'Installing…'), true);
    } else if (st === 'latest') {
      line = L('已是最新（当前 ' + cur + '）', 'Up to date (current ' + cur + ')');
      action = updButton('checkUpdate', t('aboutCheck'), state.updBusy);
    } else if (st === 'failed') {
      var why = u && u.error ? String(u.error) : L('没有返回原因', 'no reason given');
      line = L('检查更新失败：' + why, 'Update failed: ' + why);
      action = updButton('checkUpdate', L('重试', 'Retry'), state.updBusy);
    } else {
      line = L('还没有检查过。', 'Not checked yet.');
      action = updButton('checkUpdate', t('aboutCheck'), state.updBusy);
    }
    if (st !== 'failed' && u && u.checkedAt) {
      meta = '<span class="updmeta">' +
        esc(L('上次检查 ' + RP.time(u.checkedAt), 'Checked ' + RP.time(u.checkedAt))) + '</span>';
    }
    return '<div class="upd"><div class="updline' + (st === 'failed' ? ' bad' : '') + '" role="status">' +
      esc(line) + '</div>' + bar + meta + '<div class="ctlleft updact">' + action + '</div></div>';
  }
  function updRun(name) {
    var call = RP[name];
    if (typeof call !== 'function') {
      updFail(L('更新接口还没接上（RP.' + name + ' 不存在）。', 'The update API is missing (RP.' + name + ' is not defined).'));
      return;
    }
    if (state.updBusy) return;
    state.updBusy = true;
    render();
    call.call(RP).then(function (status) {
      state.updBusy = false;
      if (status && status.state) {
        state.update = status;
        render();
        return;
      }
      /* No status and no event: say so, so the button never spins forever. */
      updFail(L('没有收到更新状态。', 'The update call returned no status.'));
    }).catch(function (err) {
      updFail(errText(err));
    });
  }
  function wireUpdate() {
    if (typeof RP.onUpdate === 'function') {
      try {
        var feed = RP.onUpdate(function (status) {
          state.updBusy = false;
          if (!status || !status.state) return;
          state.update = status;
          if (state.page === 'about') render();
        });
        if (feed && feed.catch) feed.catch(function () { /* no live feed; updateState still answers */ });
      } catch (e) { /* the button still reads the state through updateState */ }
    }
    if (typeof RP.updateState === 'function') {
      RP.updateState().then(function (status) {
        if (!status || !status.state) return;
        state.update = status;
        if (state.page === 'about') render();
      }).catch(function () { /* stay "not checked yet" instead of inventing one */ });
    }
  }

  function pageAbout() {
    var logs = RP.log.slice(0, 20);
    var h = '';
    h += card(t('navAbout'),
      '<div class="facts">' +
      '<div class="fact"><em>' + esc(t('aboutVersion')) + '</em><b>' + esc(appVersion()) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutSize')) + '</em><b>' + esc(metric(function (m) {
        return typeof m.exeMb === 'number' && m.exeMb > 0 ? m.exeMb.toFixed(1) + ' MB' : '\u2014';
      })) + '</b></div>' +
      '<div class="fact"><em>' + esc(L('内存', 'Memory')) + ' \u00b7 ' + esc(L('主进程 / 整树', 'main / tree')) + '</em><b>' + esc(metric(function (m) {
        return (m.memMb == null ? '\u2014' : m.memMb.toFixed(1)) + ' / ' +
          (m.memTreeMb == null ? '\u2014' : Math.round(m.memTreeMb)) + ' MB';
      })) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutCpu')) + '</em><b>' + esc(metric(function (m) {
        return m.cpuPct == null ? '\u2014' : m.cpuPct.toFixed(1) + '%';
      })) + '</b></div>' +
      '</div>' +
      row('metrics', t('aboutNet'), '<b class="mini" style="font:600 12px/1 var(--disp)">' +
        esc(L('只在检查 / 下载更新时', 'Only for update checks')) + '</b>', state.metricsErr || ''), '');
    h += card(t('promiseTitle'),
      '<div class="note">' + I_INFO + '<span>' + esc(t('promiseBody')) + '<br><b>' + esc(t('promiseAudit')) +
      '</b></span></div><div class="note">' + I_INFO + '<span><b>' + esc(t('privacyTitle')) + '</b> \u00b7 ' +
      esc(t('privacyBody')) + '</span></div>', t('readOnlyBadge'));
    h += card(L('更新', 'Updates'),
      row('checkUpdate', '', updMarkup(), '', true) +
      note('这是 VOV 唯一的联网功能：只在检查更新与下载安装包时访问 GitHub。',
        'This is the only network feature: GitHub is contacted only to check for or download an update.'), '');
    return h;
  }

  /* ---------- right column: live preview ----------
     Built ONCE, then only its slots are rewritten: the desktop widget lives in
     an iframe, and an iframe rebuilt on every snapshot event would reload and
     flash.

     The one order every surface uses, written down here and nowhere else:
       the Rust device table (the panel's drag order) -> RP.visible().
       - the panel list       every visible device, in that order
       - real taskbar band  = this page's band specimen: VOVBand.fit() at the
                              band's OWN width/side/form, so the same batch in
                              the same order (never a slice of its own)
       - desktop widget     = this page's widget card: the widget page itself,
                              loaded in the iframe, so form, size, filter, pet
                              and the device prefix are the same picture; the
                              multi form holds 4 on both sides.
     Nothing here sorts, slices or re-picks a device, and no widget form is
     hand-drawn: a second renderer is exactly what drifted apart. */
  var PREVIEW_W = 205;  /* .pvstage usable width, CSS px */
  var PREVIEW_H = 146;  /* .pvstage (196) - band strip (32) - inset (10) - air (8) */

  function previewSkeleton() {
    var bandTheme = 'dark';
    /* The stage is a plain white pane: the owner asked for the preview ground
       to be white, so the decorative wallpaper blocks are gone and the widget's
       own card is the only thing on it. */
    return '<div class="pvtitle">' + esc(t('wPreview')) + '</div>' +
      '<div class="pvstage">' +
      '<div class="pvframe" id="pvFrame"></div>' +
      '<div class="pvtaskbar" data-bandtheme="' + bandTheme + '">' +
      '<span class="tbwin"><i></i><i></i><i></i><i></i></span>' +
      '<span class="pvbandslot" id="pvBand"></span>' +
      '<span class="clock" data-clock>' + esc(RP.time(Date.now())) + '</span>' +
      '</div></div>' +
      '<div class="pvmeta" id="pvMeta"></div>' +
      '<div class="pvnote" id="pvNote"></div>';
  }

  /* What the widget page draws depends on these; a change reloads the frame,
     which is the only lever the host has (the widget runtime does not subscribe
     to updates in embed mode). Device readings are deliberately NOT in here:
     they arrive on every snapshot and a reload per update would flicker. */
  function widgetSig() {
    var prefs = RP.prefs || {};
    return [prefs.widgetForm, prefs.widgetSize, prefs.widgetFilter, prefs.pet,
      prefs.ringStyle, RP.petImage() ? 'image' : 'vector'].join('|');
  }

  /* The widget window is base * size factor + the page's own margin per side
     (widget-common.js layout(), mirrored in src/widget.rs). Table, factor and
     margin are read from the runtime inside the frame, so there is no second
     copy of the geometry in this file; a frame that has not booted answers
     null and the size card keeps its neutral specimen. */
  function widgetTable() {
    var frame = state.widgetFrame;
    var W = frame && frame.contentWindow && frame.contentWindow.W;
    if (!W || !W.BASE) return null;
    return {
      base: W.BASE,
      sizes: W.SIZES || { s: 0.8, m: 1, l: 1.25 },
      pad: W.pad == null ? 8 : W.pad
    };
  }
  /* The window one size really produces for the current form. Used by the size
     card, the readout and the preview, so all three print the same number.
     Two sizes are deliberately different:
       w / h        the desktop window: card + 8 px of transparent margin a side
                    (src/widget.rs MARGIN) - 236 px for the multi form at 中,
                    the number the card header prints.
       frameW/H     what the preview iframe lays out: in an embed the runtime
                    drops the margin (no shadow to reserve room for), so the
                    frame is exactly the card. */
  var WIDGET_MARGIN = 8;
  function sizeGeom(which) {
    var tbl = widgetTable();
    if (!tbl) return null;
    var frame = state.widgetFrame;
    var W = frame && frame.contentWindow && frame.contentWindow.W;
    /* Icon placement is one fixed badge: the window is 64 + 16, and the size
       preference is not applied (widget.rs content_size). The preview used to
       size the frame from the form instead, so an icon widget appeared as a
       64 px badge floating in a 220 px frame. */
    if (W && typeof W.isIcon === 'function' && W.isIcon()) {
      var ib = W.iconBox || 64;
      return {
        w: ib + WIDGET_MARGIN * 2,
        h: ib + WIDGET_MARGIN * 2,
        frameW: ib + tbl.pad * 2,
        frameH: ib + tbl.pad * 2,
        base: [ib, ib],
        k: 1,
        icon: true
      };
    }
    var prefs = RP.prefs || {};
    var form = tbl.base[prefs.widgetForm] ? prefs.widgetForm : 'multi';
    var base = tbl.base[form] || tbl.base.multi;
    var k = tbl.sizes[which == null ? prefs.widgetSize : which] || 1;
    return {
      w: Math.ceil(base[0] * k) + WIDGET_MARGIN * 2,
      h: Math.ceil(base[1] * k) + WIDGET_MARGIN * 2,
      frameW: Math.ceil(base[0] * k) + tbl.pad * 2,
      frameH: Math.ceil(base[1] * k) + tbl.pad * 2,
      base: base,
      k: k
    };
  }
  function sizeWidgetFrame() {
    var frame = state.widgetFrame;
    var g = sizeGeom();
    var ref = sizeGeom('l');
    if (!frame || !g || !ref) return false;
    var box = frame.parentNode;
    var availW = (box && box.clientWidth) || PREVIEW_W;
    var availH = (box && box.clientHeight) || PREVIEW_H;
    /* ONE scale for all three sizes, fitted to the largest. Fitting each size to
       the stage made 中 and 大 come out the same width (a bigger window was
       zoomed down by exactly as much as it had grown), which is the "no
       difference" the owner saw. At a shared scale the stage shows the widget's
       real size, and the size card prints the px next to it. */
    var zoom = Math.min(1, availW / ref.frameW, availH / ref.frameH);
    /* CSS zoom, not transform: the frame really lays out smaller, so the digits
       stay crisp instead of being stretched as a bitmap. */
    frame.style.width = g.frameW + 'px';
    frame.style.height = g.frameH + 'px';
    frame.style.zoom = zoom.toFixed(3);
    /* Hidden until this first measurement: a frame at its default 300x150 for a
       few hundred ms would flash a box the wrong shape across the stage. */
    frame.style.visibility = 'visible';
    return true;
  }
  function ensureWidgetFrame(host) {
    var frame = state.widgetFrame;
    if (!frame) {
      frame = document.createElement('iframe');
      frame.id = 'wprevFrame';
      frame.className = 'wprev';
      frame.setAttribute('scrolling', 'no');
      frame.setAttribute('frameborder', '0');
      frame.setAttribute('tabindex', '-1');
      frame.setAttribute('aria-hidden', 'true');
      frame.setAttribute('title', L('桌面小组件预览', 'Desktop widget preview'));
      /* The widget document defines its geometry table (W.BASE) during its own
         boot, which can land after this load event. Reading it once turned a
         one-frame race into a permanent "preview failed" line on the page, so
         it is re-read on a short backoff before reporting a failure. */
      frame.addEventListener('load', function () {
        var tries = 0;
        (function attempt() {
          if (sizeWidgetFrame()) {
            state.widgetErr = '';
            syncSizeBoxes();
            syncPreview();
            return;
          }
          tries += 1;
          if (tries < 14) {
            window.setTimeout(attempt, 60);
            return;
          }
          state.widgetErr = L('小组件预览载入失败：帧里没拿到形态表',
            'Widget preview failed to load: no geometry in the frame');
          syncPreview();
        })();
      });
      state.widgetFrame = frame;
    }
    if (frame.parentNode !== host) host.appendChild(frame);
    return frame;
  }
  function syncWidget() {
    var host = document.getElementById('pvFrame');
    if (!host) return;
    var frame = ensureWidgetFrame(host);
    var sig = widgetSig();
    if (!frame.getAttribute('src') || sig !== state.widgetSig) {
      state.widgetSig = sig;
      /* One reload per burst: clicking through the six form tiles would
         otherwise reload the frame six times. */
      if (state.widgetTimer) window.clearTimeout(state.widgetTimer);
      state.widgetTimer = window.setTimeout(function () {
        state.widgetTimer = 0;
        frame.setAttribute('src', 'widget-aurora.html?embed=1&v=' + (state.widgetSeq += 1));
      }, 90);
      return;
    }
    sizeWidgetFrame();
  }

  function syncPreview() {
    if (!state.pvBuilt) {
      pvEl.innerHTML = previewSkeleton();
      state.pvBuilt = true;
    }
    var frameHost = document.getElementById('pvFrame');
    var slot = document.getElementById('pvBand');
    var meta = document.getElementById('pvMeta');
    var noteEl = document.getElementById('pvNote');
    var strip = pvEl.querySelector('.pvtaskbar');
    if (!frameHost || !slot || !meta || !noteEl || !strip) {
      pvEl.innerHTML = previewSkeleton();
      frameHost = document.getElementById('pvFrame');
      slot = document.getElementById('pvBand');
      meta = document.getElementById('pvMeta');
      noteEl = document.getElementById('pvNote');
      strip = pvEl.querySelector('.pvtaskbar');
      if (!frameHost || !slot || !meta || !noteEl || !strip) return;
    }
    var prefs = RP.prefs || {};

    /* the band: the real bar's own rule at the real width */
    strip.setAttribute('data-bandtheme', 'dark');
    var fit = bandFit(prefs.trayForm);
    slot.innerHTML = fit ? fit.html : '';
    /* The miniature taskbar places the batch where the real band places it. */
    slot.style.justifyContent = state.bandAlign === 'left' ? 'flex-start'
      : (state.bandAlign === 'center' ? 'center' : 'flex-end');
    if (fit) {
      var strip_item = slot.firstElementChild;
      var content = fit.count * fit.slot + Math.max(0, fit.count - 1) * fit.gap;
      var room = slot.clientWidth;
      /* The strip is a miniature of the bar, so the same batch is drawn at the
         scale the strip can hold; the batch itself comes from fit(). */
      if (strip_item && content > 0 && room > 0 && content > room) {
        strip_item.style.zoom = (room / content).toFixed(3);
      }
    }

    /* the desktop widget: the real page, the real form and size */
    syncWidget();

    var pet = RP.petOf();
    var rows = [
      [t('taskbar'), formLabel(prefs.trayForm)],
      [t('navWidget'), wformLabel(prefs.widgetForm) + ' \u00b7 ' + sizeLabel(prefs.widgetSize)],
      [L('任务栏与托盘', 'Taskbar & tray'),
        t({ both: 'surfBoth', taskbar: 'surfTaskbar', tray: 'surfTray' }[prefs.surfaces] || 'surfBoth')],
      [t('lookDisplay'), RP.displayTargetLabel()],
      [t('displayMode'),
        t({ card: 'dispCard', taskbar: 'dispTaskbar', right: 'dispRight', icon: 'dispIcon' }[prefs.displayMode] || 'dispCard')],
      [t('widgetFilter'), prefs.widgetFilter === 'featured' ? t('filterFeatured') : t('filterAll')],
      [t('ringStyle'), prefs.ringStyle === 'segmented' ? t('ringSegmented') : t('ringContinuous')],
      [t('petWidget'), pet ? (RP.lang === 'en' ? pet.en : pet.zh) : t('petNone')]
    ];
    meta.innerHTML = rows.map(function (r) {
      return '<div class="pvrow"><span>' + esc(r[0]) + '</span><b>' + esc(r[1]) + '</b></div>';
    }).join('');

    var notes = [];
    if (state.widgetErr) notes.push(state.widgetErr);
    if (state.bandErr) {
      notes.push(L('读不到任务栏宽度，带预览先按回退宽度排版：', 'Cannot read the taskbar width; the band preview uses a fallback width: ') + state.bandErr);
    }

    noteEl.innerHTML = notes.map(function (line) { return '<span>' + esc(line) + '</span>'; }).join('');
  }

  /* The appearance card's band specimen is fitted to the row it lives in.
     The row's real room is only known after the pane is painted, which is why
     this measures first and redraws the specimen (never zooms it: at 0.25 the
     plates turned into scratches). The device set is the live one, capped at
     three; a wider bar is described in the note under the card. */
  function fitBandSpecimens() {
    var bars = paneEl.querySelectorAll('.bandbar');
    Array.prototype.forEach.call(bars, function (bar) {
      var wrap = bar.querySelector('.vovband-wrap');
      if (!wrap) return;
      /* The wrap is the flexing cell between the Windows mark and the clock, so
         its own width already is the room the batch has. Measuring it (instead
         of subtracting guessed label widths) is what keeps the strip honest at
         every window width. */
      var room = wrap.clientWidth;
      if (!(room > 60)) return;
      var form = (RP.prefs && RP.prefs.trayForm) || 'chip';
      var html = bandSpecimen(form, room, state.bandSide);
      if (html && wrap.innerHTML !== html) wrap.innerHTML = html;
    });
  }

  /* ---------- page router ---------- */
  function pageHtml() {
    switch (state.page) {
      case 'look': return pageLook();
      case 'widget': return pageWidget();
      case 'alert': return pageAlert();
      case 'read': return pageRead();
      case 'general': return pageGeneral();
      case 'stats': return pageStats();
      case 'about': return pageAbout();
      default: return pageDevices();
    }
  }
  function navHtml() {
    var h = PAGES.map(function (p) {
      var on = state.page === p[0];
      return '<button type="button" class="navpill' + (on ? ' on' : '') + '" data-act="snav" data-v="' + p[0] + '"' +
        ' data-f="nav:' + p[0] + '"' + (on ? ' aria-current="page"' : '') + '>' + (NIC[p[0]] || NIC.devices) +
        '<span>' + esc(t(p[1])) + '</span></button>';
    }).join('');
    return h;
  }

  /* ---------- render ---------- */
  function focusKey() {
    var a = document.activeElement;
    return a && a.getAttribute ? a.getAttribute('data-f') : null;
  }
  function caretOf() {
    var a = document.activeElement;
    if (!a || a.tagName !== 'INPUT' || !a.setSelectionRange) return null;
    try { return [a.selectionStart, a.selectionEnd]; } catch (e) { return null; }
  }
  function byFocus(key) {
    var list = document.querySelectorAll('[data-f]');
    for (var i = 0; i < list.length; i++) if (list[i].getAttribute('data-f') === key) return list[i];
    return null;
  }
  function render() {
    var key = focusKey();
    var caret = caretOf();
    var sPane = paneEl.scrollTop;
    var sNav = navEl.scrollTop;
    var sPv = pvEl.scrollTop;
    var prefs = RP.prefs || {};

    document.documentElement.lang = RP.lang;
    document.documentElement.classList.toggle('reduce', !!prefs.reduceMotion);

    headTitle.textContent = t('settingsTitle');
    document.title = 'VOV \u00b7 AURORA \u00b7 ' + t('settingsTitle');
    heroEl.innerHTML = heroInstrument(heroDev());
    window.requestAnimationFrame(fitHero);

    var rb = document.getElementById('resetAll');
    if (rb) {
      rb.textContent = state.resetArm ? L('确认恢复默认？', 'Confirm reset?') : t('resetDefaults');
      rb.setAttribute('title', L('全部偏好回到 prefs.default.json 的默认值', 'Every pref returns to prefs.default.json'));
      rb.setAttribute('data-act', state.resetArm ? 'resetConfirm' : 'resetAll');
    }
    var cb = document.getElementById('closeBtn');
    cb.setAttribute('aria-label', t('close'));
    cb.setAttribute('title', t('close'));
    var mb = document.getElementById('minBtn');
    if (mb) {
      mb.setAttribute('aria-label', L('最小化', 'Minimize'));
      mb.setAttribute('title', L('最小化', 'Minimize'));
    }

    navEl.innerHTML = navHtml();
    paneHost().innerHTML = pageHtml();
    ensureAlertActions();
    window.requestAnimationFrame(fitBandSpecimens);
    /* The preview is built once and only its slots are rewritten: it owns the
       widget iframe, which must not be reloaded by every snapshot event. */
    syncPreview();
    placeFormTiles();
    syncSizeBoxes();
    /* The frames relayout on their own event; give that tick one cheap re-place
       so the tiles sit on their final boxes instead of the previous ones. */
    if (state.placeTimer) window.clearTimeout(state.placeTimer);
    state.placeTimer = window.setTimeout(function () { state.placeTimer = 0; placeFormTiles(); }, 140);
    renderWizard();

    paneEl.scrollTop = sPane;
    navEl.scrollTop = sNav;
    pvEl.scrollTop = sPv;

    if (key) {
      var next = byFocus(key);
      if (next) {
        next.focus();
        if (caret && next.setSelectionRange) {
          try { next.setSelectionRange(caret[0], caret[1]); } catch (e) { /* ignore */ }
        }
      }
    }
  }

  /* ---------- writes ---------- */
  function write(key, value, act) {
    RP.setPref(key, value).then(function () {
      if (state.msg && state.msg.act === act) state.msg = null;
      render();
    }).catch(function (err) {
      failAt(act, L('保存失败：', 'Save failed: '), L('保存失败：', 'Save failed: '), err);
    });
  }
  function submitRename(id) {
    if (state.renameBusy) return;
    if (state.renameId !== id) return;
    var raw = state.renameDraft == null ? '' : String(state.renameDraft);
    var name = raw.replace(/^\s+|\s+$/g, '');
    if (!name) {
      say('rename:' + id, '名字不能为空。', 'Name cannot be empty.', 'warn');
      return;
    }
    if (name.length > 32) name = name.slice(0, 32);
    var d = RP.byId(id);
    if (d && RP.nameOf(d) === name) {
      state.renameId = null;
      state.renameDraft = null;
      render();
      return;
    }
    state.renameBusy = true;
    RP.rename(id, name).then(function () {
      state.renameBusy = false;
      state.renameId = null;
      state.renameDraft = null;
      state.msg = null;
      render();
    }).catch(function (err) {
      state.renameBusy = false;
      failAt('rename:' + id, L('改名失败：', 'Rename failed: '), L('改名失败：', 'Rename failed: '), err);
    });
  }
  function copyText(text) {
    var ok = function () {
      state.copied = true;
      toast(t('genCopied'), '', 'good');
      render();
      window.setTimeout(function () {
        state.copied = false;
        if (state.page === 'general') render();
      }, 4000);
    };
    var bad = function (why) {
      failAt('copyDiag', L('复制失败：', 'Copy failed: '), L('复制失败：', 'Copy failed: '), why);
    };
    function fallback() {
      try {
        var ta = document.createElement('textarea');
        ta.value = text;
        ta.setAttribute('readonly', '');
        ta.style.position = 'fixed';
        ta.style.left = '-9999px';
        ta.style.top = '0';
        document.body.appendChild(ta);
        ta.select();
        var done = document.execCommand('copy');
        document.body.removeChild(ta);
        if (done) ok();
        else bad('execCommand("copy") returned false');
      } catch (e) {
        bad(errText(e));
      }
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(ok).catch(function () { fallback(); });
      return;
    }
    fallback();
  }
  function loadMetrics(force) {
    if (!force && state.metricsAt && Date.now() - state.metricsAt < 4000) return;
    state.metricsAt = Date.now();
    RP.appMetrics().then(function (m) {
      state.metrics = m || null;
      state.metricsErr = '';
      if (state.page === 'about') render();
      if (!state.metricsSettled) {
        state.metricsSettled = true;
        window.setTimeout(function () { loadMetrics(true); }, 1800);
      }
    }).catch(function (err) {
      state.metrics = null;
      state.metricsErr = errText(err);
      if (state.page === 'about') render();
    });
  }

  /* ---------- actions ---------- */
  function go(page) {
    if (state.page === page) return;
    state.page = page;
    RP.settingsPage(page);
    state.msg = null;
    state.forgetArm = null;
    state.resetArm = false;
    if (page === 'about') loadMetrics(true);
    render();
  }

  function act(name, value, el) {
    var prefs = RP.prefs || {};
    var key = el && el.getAttribute ? el.getAttribute('data-k') : null;
    switch (name) {
      case 'snav':
        go(value);
        return;
      case 'close':
        RP.hideSettings().catch(function (err) {
          toast(L('关闭失败', 'Close failed'), errText(err), 'bad');
        });
        return;
      case 'minimize':
        RP.minimizeSettings().catch(function (err) {
          toast(L('最小化失败', 'Minimize failed'), errText(err), 'bad');
        });
        return;
      case 'seg':
        write(key, value, key);
        return;
      case 'segnum':
        write(key, Number(value), key);
        return;
      case 'toggle':
        write(value, !RP.getPref(value), value);
        return;
      case 'lang':
        if (value === RP.lang) return;
        RP.setLang(value).then(function () {
          state.msg = null;
          render();
        }).catch(function (err) {
          failAt('lang', L('切换语言失败：', 'Language switch failed: '), L('切换语言失败：', 'Language switch failed: '), err);
        });
        return;
      case 'skin':
        if (value === prefs.skin) return;
        write('skin', value, 'skin');
        toast(L('已写入皮肤偏好', 'Skin preference written'),
          L('Rust 会用新皮肤重开这个窗口。', 'Rust reopens this window with the new skin.'), 'good');
        return;
      case 'pet':
        write('pet', value, 'pet');
        return;
      case 'widgetForm':
        write('widgetForm', value, 'widgetForm');
        return;
      case 'widgetSize':
        write('widgetSize', value, 'widgetSize');
        return;
      case 'renameStart':
        state.renameId = value;
        state.renameDraft = null;
        state.forgetArm = null;
        state.msg = null;
        render();
        var input = byFocus('rename:' + value);
        if (input) {
          input.focus();
          try { input.select(); } catch (e) { /* ignore */ }
        }
        return;
      case 'renameInput':
        state.renameDraft = el.value;
        return;
      case 'pin':
        RP.pin(value, !(RP.byId(value) || {}).pinned).catch(function (err) {
          failAt('rename:' + value, L('固定失败：', 'Pin failed: '), L('固定失败：', 'Pin failed: '), err);
        });
        return;
      case 'hide':
        RP.hide(value, true).catch(function (err) {
          failAt('rename:' + value, L('隐藏失败：', 'Hide failed: '), L('隐藏失败：', 'Hide failed: '), err);
        });
        return;
      case 'unhide':
        RP.hide(value, false).catch(function (err) {
          failAt('rename:' + value, L('取消隐藏失败：', 'Unhide failed: '), L('取消隐藏失败：', 'Unhide failed: '), err);
        });
        return;
      case 'forget':
        if (state.forgetArm === value) {
          state.forgetArm = null;
          RP.forget(value).catch(function (err) {
            failAt('rename:' + value, L('移除失败：', 'Remove failed: '), L('移除失败：', 'Remove failed: '), err);
          });
        } else {
          state.forgetArm = value;
          state.renameId = null;
          render();
        }
        return;
      case 'rescan':
        sayKey('rescan', 'scanRunning', { n: 0 }, '');
        wizScanOnce().then(function () {
          var found = (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0;
          if (found) sayKey('rescan', 'wizScanFound', { n: found }, 'good');
          else sayKey('rescan', 'wizScanNone', null, 'warn');
        }).catch(function (error) {
          var reason = t('wizScanFail', { reason: errText(error) });
          say('rescan', reason, reason, 'warn', 'rescan');
        });
        return;
      case 'msgretry':
        /* The button owns no logic of its own: it replays the action that
           failed, through the same dispatcher a click would use. */
        if (value === 'rescan') {
          sayKey('rescan', 'scanRunning', { n: 0 }, '');
          wizScanOnce().then(function () {
            var found = (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0;
            if (found) sayKey('rescan', 'wizScanFound', { n: found }, 'good');
            else sayKey('rescan', 'wizScanNone', null, 'warn');
          }).catch(function (error) {
            var reason = t('wizScanFail', { reason: errText(error) });
            say('rescan', reason, reason, 'warn', 'rescan');
          });
        } else if (value === 'readNow') {
          RP.refresh().then(function () {
            say('readNow', '读数已更新。', 'Reading updated.');
          }).catch(function (error) {
            say('readNow',
              '读取失败（' + errText(error) + '），上次读取时间保持不变。',
              'Read failed (' + errText(error) + '); the last read time stays as it was.', 'warn', 'readNow');
          });
        }
        return;
      case 'wizard':
        openWizard();
        return;
      case 'adapt-ai':
        RP.showAdapt();
        return;
      case 'wizClose':
        closeWizard();
        return;
      case 'wizNext':
        wizMove(1);
        return;
      case 'wizBack':
        wizMove(-1);
        return;
      case 'wizDev':
        wizPickDevice(value);
        return;
      case 'wizProbe':
        wizPickProbe(value);
        return;
      case 'wizPath':
        wizPickPath(value);
        return;
      case 'wizScan':
        wizDoScan();
        return;
      case 'wizParse':
        wizParse();
        return;
      case 'wizCopy':
        wizCopy();
        return;
      case 'wizFinish':
        wizApply();
        return;
      case 'petImport':
        say('petImport', L('打开文件选择…', 'Opening the picker…'), '');
        RP.pickPetImage().then(function () {
          say('petImport', L('已换上新图片（PNG/GIF/WebP/JPEG，≤4 MB）', 'New image in place (PNG/GIF/WebP/JPEG, ≤4 MB)'), 'good');
          render();
        }).catch(function (error) {
          var text = String((error && error.message) || error);
          say('petImport', text.indexOf('cancelled') >= 0 ? L('已取消选择', 'Picker cancelled')
            : L('导入失败：', 'Import failed: ') + text, 'bad');
          render();
        });
        return;
      case 'petClear':
        RP.clearPetImage().then(function () {
          say('petImport', L('已移除自定义图片', 'Custom image removed'), 'good');
          render();
        }).catch(function (error) { say('petImport', String((error && error.message) || error), 'bad'); });
        return;
      case 'widgetReset': {
        var reset = RP.resetWidgetPosition();
        if (reset && reset.catch) {
          reset.catch(function (error) { say('widgetReset', String((error && error.message) || error), 'bad'); });
        }
        say('widgetReset', L('已回到默认位置', 'Back at the default corner'), 'ok');
        return;
      }
      case 'widgetToggle': {
        var next = !RP.widgetVisible;
        var pending = next ? RP.showWidget() : RP.hideWidget();
        if (pending && pending.catch) {
          pending.catch(function (error) { say('widget', String((error && error.message) || error), 'bad'); });
        }
        return;
      }
      case 'surface': {
        var dev = RP.byId(value);
        var surface = el && el.getAttribute ? el.getAttribute('data-surface') : '';
        if (!dev || (surface !== 'tray' && surface !== 'chip' && surface !== 'widget')) return;
        /* The new value is the opposite of what the snapshot says now, and the
           snapshot is written by Rust, so a rejected write cannot leave the
           switch showing something that did not happen. */
        var shown = surface === 'tray' ? dev.trayShow !== false
          : surface === 'chip' ? dev.chipShow !== false
          : dev.widgetShow !== false;
        setSurface(value, surface, !shown);
        return;
      }
      case 'readNow':
        RP.refresh().then(function () {
          say('readNow', '读数已更新。', 'Reading updated.');
        }).catch(function (err) {
          say('readNow',
            '读取失败（' + errText(err) + '），上次读取时间保持不变。',
            'Read failed (' + errText(err) + '); the last read time stays as it was.', 'warn', 'readNow');
        });
        return;
      case 'checkUpdate':
        updRun('updateCheck');
        return;
      case 'updateApply':
        updRun('updateApply');
        return;
      case 'resetAll':
        state.resetArm = true;
        render();
        return;
      case 'resetCancel':
        state.resetArm = false;
        state.msg = null;
        render();
        return;
      case 'resetConfirm':
        state.resetArm = false;
        RP.resetPrefs().then(function () {
          state.msg = null;
          toast(L('已恢复默认', 'Defaults restored'),
            L('全部偏好已回到 prefs.default.json。', 'Every pref is back to prefs.default.json.'), 'good');
          render();
        }).catch(function (err) {
          failAt('reset', L('恢复默认失败：', 'Reset failed: '), L('恢复默认失败：', 'Reset failed: '), err);
        });
        return;
      case 'local':
        if (key === 'statsRange') state.statsRange = Number(value);
        else {
          state.statsDev = value;
          HIST.id = null; HIST.points = null; HIST.error = ''; HIST.loading = false; HIST.seq += 1;
        }
        render();
        return;
      case 'lowSave':
        lowSave(value);
        return;
      case 'lowClear':
        lowClear(value);
        return;
      case 'alertSnooze':
        alertAction(value, 'snooze');
        return;
      case 'alertMute':
        alertAction(value, 'mute');
        return;
      case 'alertClear':
        alertAction(value, 'clear');
        return;
      case 'alertToggle':
        alertToggle(value);
        return;
      case 'historyRefresh':
        if (state.statsDev) loadHistory48(state.statsDev, true);
        render();
        return;
      default:
        return;
    }
  }

  /* ---------- adapt wizard ----------
     Real three-step flow: RP.scan / RP.wizardParseCapture / RP.wizardFinish /
     RP.wizardSet. Anything that fails reports the real reason and leaves the
     dialog where it is; no device and no percentage is invented. */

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
     skins. Stored as trust = estimated and always labelled as an estimate. */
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
    return WIZ.path === 'estimate' ? t('wizPathEstimate')
      : WIZ.path === 'capture' ? t('wizPathCapture')
        : WIZ.path === 'ai' ? t('wizPathAi') : t('wizStep2');
  }

  function wizSavedPath() {
    if (WIZ.path) return wizPathLabel();
    return t(['wizStep1', 'wizStep2', 'wizStep3'][Math.max(0, Math.min(2, WIZ.step - 1))]);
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
    /* store.rs accepts 0..=168 hours, the wizard accepts 1..=200: a bigger
       value stays in this session instead of being rejected by the write. */
    if (WIZ.hoursOk && WIZ.hours > 0 && WIZ.hours <= 168) body.hours = WIZ.hours;
    if (patch) Object.keys(patch).forEach(function (key) { body[key] = patch[key]; });
    return RP.wizardSet(body);
  }

/* While the dialog is open the page behind it is inert, so Tab walks the
     wizard controls only. Esc still closes the settings window. */
  function wizInert(on) {
    var app = document.querySelector('.app');
    if (app) app.inert = !!on;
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
    wizFocus('[data-f="wz:scan"]');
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
      wizFocus('[data-f="wz:next"]');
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
      wizFocus('[data-f="wz:scan"]');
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
      message.textContent = WIZ.hoursOk ? '' : t('wizHoursRange');
      message.className = 'snote' + (WIZ.hoursOk ? '' : ' warn');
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
      WIZ.captureMsg = t('wizCaptureEmpty');
      WIZ.captureKind = 'err';
      renderWizard();
      wizFocus('[data-act="wizReport"]');
      return;
    }
    if (typeof RP.wizardParseCapture !== 'function') {
      WIZ.capture = null;
      WIZ.captureMsg = L('rp.js 没有 RP.wizardParseCapture：解析命令还没接进来',
        'rp.js has no RP.wizardParseCapture: the parse command is not wired yet');
      WIZ.captureKind = 'err';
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
        WIZ.captureMsg = t('wizRealRead', { pct: Math.round(result.battery) });
        WIZ.captureKind = 'ok';
      } else {
        WIZ.captureMsg = t('wizCaptureFail', {
          reason: String((result && result.reason) || L('未知原因', 'unknown reason'))
        });
        WIZ.captureKind = 'err';
      }
      renderWizard();
      wizFocus('[data-act="wizParse"]');
    }).catch(function (error) {
      WIZ.parsing = false;
      WIZ.capture = null;
      WIZ.captureMsg = t('wizCaptureFail', { reason: errText(error) });
      WIZ.captureKind = 'err';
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
      toast(t('wizCopyPrompt'), t('saved'), 'good');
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
      WIZ.error = t('wizVerifyFail');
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
      toast(t('wizApplied'), wizName(), 'good');
      wizPersist({ step: 1 }).catch(function () { /* the device row is already written */ });
      wizFocus('[data-f="wz:next"]');
    }).catch(function (error) {
      WIZ.busy = false;
      WIZ.error = L('写入失败：', 'Write failed: ') + errText(error);
      renderWizard();
    });
  }

  /* ---------- wizard markup ---------- */

  function wizSteps() {
    var items = [[1, 'wizStep1'], [2, 'wizStep2'], [3, 'wizStep3']];
    return '<div class="wizsteps">' + items.map(function (item) {
      var on = WIZ.step === item[0];
      var done = WIZ.step > item[0];
      return '<div class="wstep ' + (on ? 'on' : done ? 'done' : '') + '"><b>' +
        (done ? '\u2713' : String(item[0])) + '</b>' + esc(t(item[1])) + '</div>';
    }).join('') + '</div>';
  }

  function wizDeviceRow(device) {
    var on = WIZ.deviceId === device.id && !WIZ.probeId;
    var brand = RP.brandOf(device);
    var pct = RP.fmtPct(device);
    var meta = [RP.typeLabel(device), device.provider || '', pct === '\u2014' ? L('读不到', 'no reading') : (pct === '\u221e' ? pct : pct + '%')];
    return '<button type="button" class="' + (on ? 'on' : '') + '" data-act="wizDev" data-v="' + esc(device.id) +
      '" data-f="wz:dev:' + esc(device.id) + '" aria-pressed="' + on + '">' +
      '<span class="sicon" style="--bc:' + esc(brand.color) + '">' + RP.brandMark(device.brand, 18) + '</span>' +
      '<span class="dpn"><span class="wiznm">' + esc(RP.nameOf(device)) +
      (device.hidden ? ' <em class="wizflag">' + esc(L('已隐藏', 'hidden')) + '</em>' : '') + '</span>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span></span>' +
      '<span class="wiztr">' + esc(t(wizTrustKey(device.trust))) + '</span></button>';
  }

  function wizProbeRow(probe) {
    var on = WIZ.probeId === probe.id;
    var unsupported = probe.protocol === 'unsupported';
    var known = probe.knownDeviceId ? RP.byId(probe.knownDeviceId) : null;
    var meta = [wizProtoText(probe.protocol)];
    if (probe.vidpid) meta.push(probe.vidpid);
    if (probe.battery != null) meta.push(Math.round(probe.battery) + '%');
    if (known) meta.push(L('设备表里已有', 'already in the device list'));
    return '<button type="button" class="probe ' + (on ? 'on' : '') + '" data-act="wizProbe" data-v="' + esc(probe.id) +
      '" data-f="wz:probe:' + esc(probe.id) + '" aria-pressed="' + on + '"' +
      (unsupported ? ' disabled aria-disabled="true"' : '') + '>' +
      '<span class="sicon probe">' + RP.brandMark(probe.brand || 'unknown', 18) + '</span>' +
      '<span class="dpn"><span class="wiznm">' + esc(probe.product || probe.id) + '</span>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span>' +
      (probe.note ? '<span class="wiznote">' + esc(probe.note) + '</span>' : '') + '</span>' +
      '<span class="wiztr">' + esc(unsupported ? L('不支持', 'Unsupported') : wizProtoText(probe.protocol)) + '</span></button>';
  }

  function wizScanStatus() {
    if (WIZ.scanning) {
      return '<span class="snote" role="status">' + esc(t('scanRunning', {
        n: (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0
      })) + '</span>';
    }
    if (WIZ.scanError) {
      return '<span class="snote warn" role="status">' + esc(t('wizScanFail', { reason: WIZ.scanError })) + '</span>';
    }
    if (!WIZ.scan) return '';
    var found = (WIZ.scan.devices || []).length;
    var out = '<span class="snote' + (found ? '' : ' warn') + '" role="status">' +
      esc(found ? t('wizScanFound', { n: found }) : t('wizScanNone')) + '</span>';
    if (WIZ.scan.errors && WIZ.scan.errors.length) {
      out += '<span class="snote warn">' + esc(WIZ.scan.errors.join(' \u00b7 ')) + '</span>';
    }
    return out;
  }

  function wizStepOne() {
    var probes = (WIZ.scan && WIZ.scan.devices) || [];
    var rows = RP.devices.map(wizDeviceRow).join('');
    if (!RP.devices.length) rows = '<div class="wizempty">' + esc(t('noDevicesHint')) + '</div>';
    var detected = probes.length
      ? probes.map(wizProbeRow).join('')
      : (WIZ.scan ? '<div class="wizempty">' + esc(t('wizScanNone')) + '</div>' : '');
    return '<div class="devpick">' + rows + '</div>' +
      '<div class="wizscanrow"><button type="button" class="btn" data-act="wizScan" data-f="wz:scan"' +
      (WIZ.scanning ? ' disabled' : '') + '>' +
      esc(WIZ.scanning ? t('scanRunning', { n: probes.length }) : t('rescan')) + '</button>' + wizScanStatus() + '</div>' +
      '<div class="wizgroup"><span>' + esc(t('wizDetected')) + '</span><em>' + esc(t('wizProto')) + '</em></div>' +
      '<div class="devpick">' + detected + '</div>' +
      '<p class="wizhint">' + esc(t('addDeviceHint')) + '</p>';
  }

  function wizStepTwo() {
    var paths = [
      ['estimate', t('wizPathEstimate'), t('wizPathEstimateSub'), false, '01'],
      ['capture', t('wizPathCapture'), t('wizPathCaptureSub'), true, '02'],
      ['ai', t('wizPathAi'), t('wizPathAiSub'), false, '03']
    ];
    var head = '<div class="wpaths">' + paths.map(function (item) {
      var on = WIZ.path === item[0];
      return '<button type="button" class="wpath ' + (on ? 'on' : '') + '" data-act="wizPath" data-v="' + item[0] +
        '" data-f="wz:path:' + item[0] + '" aria-pressed="' + on + '">' +
        '<span class="wnum">' + item[4] + '</span>' +
        '<span class="wtx"><b>' + esc(item[1]) + '</b><span>' + esc(item[2]) + '</span></span>' +
        (item[3] ? '<span class="wrec">' + esc(t('wizRecommended')) + '</span>' : '<span></span>') +
        '</button>';
    }).join('') + '</div>';

    var body = '';
    if (WIZ.path === 'estimate') {
      body = '<div class="wzbox"><p>' + esc(t('wizEstimateBody')) + '</p>' +
        '<label class="wizlab" for="wizHours">' + esc(t('wizHours')) + '</label>' +
        '<div class="wizline"><input id="wizHours" class="wizin" type="number" min="1" max="200" step="1" value="' +
        esc(WIZ.hoursOk ? WIZ.hours : '') + '" data-act="wizHours" data-f="wz:hours" aria-label="' + esc(t('wizHours')) +
        '" aria-describedby="wizHoursErr">' +
        '<span class="wizprev" data-wz="preview">' + (WIZ.hoursOk ? '\u2248 ' + wizEstPct(WIZ.hours) + '%' : '\u2014') +
        '</span></div><span class="snote' + (WIZ.hoursOk ? '' : ' warn') + '" id="wizHoursErr" data-wz="hourserr" role="status">' +
        (WIZ.hoursOk ? '' : esc(t('wizHoursRange'))) + '</span></div>';
    } else if (WIZ.path === 'capture') {
      body = '<div class="wzbox"><p>' + esc(t('wizCaptureBody')) + '</p>' +
        '<textarea class="wizin wizta" rows="3" data-act="wizReport" data-f="wz:report" placeholder="0x02 06 00 54 ..." aria-label="' +
        esc(L('HID 报文', 'HID report')) + '">' + esc(WIZ.captureText) + '</textarea>' +
        '<div class="wizline"><button type="button" class="btn" data-act="wizParse" data-f="wz:parse"' +
        (WIZ.parsing ? ' disabled' : '') + '>' +
        esc(WIZ.parsing ? L('解析中…', 'Parsing…') : L('解析', 'Parse')) + '</button>' +
        '<span class="snote' + (WIZ.captureKind ? ' ' + WIZ.captureKind : '') + '" role="status">' + esc(WIZ.captureMsg) +
        '</span></div>' +
        (WIZ.capture && WIZ.capture.example && WIZ.captureKind === 'err'
          ? '<pre class="wizex" aria-label="' + esc(L('示例报文', 'Example report')) + '">' + esc(WIZ.capture.example) + '</pre>'
          : '') +
        '</div>';
    } else if (WIZ.path === 'ai') {
      body = '<div class="wzbox"><p>' + esc(t('wizAiBody')) + '</p>' +
        '<textarea class="wizin wizta wizmono" rows="5" readonly data-act="wizPrompt" data-f="wz:prompt" aria-label="' +
        esc(t('wizCopyPrompt')) + '">' + esc(wizPromptText()) + '</textarea>' +
        '<div class="wizline"><button type="button" class="btn" data-act="wizCopy" data-f="wz:copy">' + esc(t('wizCopyPrompt')) +
        '</button><span class="snote" role="status">' + esc(WIZ.copied ? t('saved') : '') + '</span></div></div>';
    }
    return head + body;
  }

  function wizStepThree() {
    var reading = wizReading();
    var out = '<div class="wzresult ' + (reading ? '' : 'bad') + '">' +
      '<span class="wr-ok">' + (reading ? '\u2713' : '!') + '</span>' +
      '<div><b>' + (reading
        ? esc(reading.battery + '% \u00b7 ' + t('wizTrust', { t: t(wizTrustKey(reading.trust)) }))
        : esc(t('wizVerifyFail'))) + '</b>' +
      '<span>' + esc((wizName() || t('wizPick')) + ' \u00b7 ' + wizPathLabel()) + '</span></div></div>' +
      '<div class="wzbox" style="margin-top:12px"><p>' + esc(t('wizDoneBody')) + '</p></div>';
    return out;
  }

  function wizMarkup() {
    var body = WIZ.step === 1 ? wizStepOne() : WIZ.step === 2 ? wizStepTwo() : wizStepThree();
    var footer = '<div class="wizfoot"><span class="wf-l">' + esc(wizName() || t('wizPick')) + '</span>' +
      '<button type="button" class="btn" data-act="wizClose" data-f="wz:cancel">' + esc(t('wizCancel')) + '</button>' +
      (WIZ.step > 1
        ? '<button type="button" class="btn" data-act="wizBack" data-f="wz:back"' + (WIZ.busy ? ' disabled' : '') + '>' +
          esc(t('wizPrev')) + '</button>'
        : '') +
      (WIZ.step < 3
        ? '<button type="button" class="btn solid" data-act="wizNext" data-f="wz:next"' + (wizCanNext() ? '' : ' disabled') + '>' +
          esc(t('wizNext')) + '</button>'
        : '<button type="button" class="btn solid" data-act="wizFinish" data-f="wz:finish"' + (wizCanFinish() ? '' : ' disabled') + '>' +
          esc(WIZ.busy ? L('写入中…', 'Writing…') : t('wizFinish')) + '</button>') +
      '</div>';
    return '<div class="wizwrap on"><div class="wiz" role="dialog" aria-modal="true" aria-label="' + esc(t('wizTitle')) + '">' +
      '<div class="wizhead"><div class="wh"><h3><b>' + esc(t('wizTitle')) + '</b></h3></div>' +
      '<button type="button" class="iconbtn" data-act="wizClose" data-f="wz:x" aria-label="' + esc(t('close')) + '">' +
        '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button></div>' +
      wizSteps() +
      '<div class="wizsave"><i></i>' + esc(t('wizSaved', { n: WIZ.step, p: wizSavedPath() })) + '</div>' +
      (WIZ.applied ? '<div class="wizapplied" role="status">' + esc(t('wizApplied')) + '</div>' : '') +
      (WIZ.error ? '<div class="wizerr" role="status">' + esc(WIZ.error) + '</div>' : '') +
      '<div class="wizbody">' + body + '</div>' + footer + '</div></div>';
  }

  function renderWizard() {
    var root = wizRoot();
    if (!WIZ.open) {
      root.innerHTML = '';
      root.className = 'vovwiz';
      wizInert(false);
      return;
    }
    root.className = 'vovwiz on';
    wizInert(true);
    var scrolled = 0;
    var body = root.querySelector('.wizbody');
    if (body) scrolled = body.scrollTop;
    root.innerHTML = wizMarkup();
    body = root.querySelector('.wizbody');
    if (body) body.scrollTop = scrolled;
  }

  /* ---------- delegated events ---------- */
  document.addEventListener('click', function (event) {
    /* The pointerup that ended a drag still dispatches a click on the row. */
    if (orderSuppress) { orderSuppress = false; return; }
    var el = event.target && event.target.closest ? event.target.closest('[data-act]') : null;
    if (!el) {
      if (state.forgetArm) {
        state.forgetArm = null;
        render();
      }
      return;
    }
    var name = el.getAttribute('data-act');
    if (!name || name === 'renameInput') return;
    event.preventDefault();
    if (state.forgetArm && name !== 'forget') {
      state.forgetArm = null;
      render();
      return;
    }
    if (state.resetArm && name !== 'resetConfirm' && name !== 'resetCancel' && name !== 'resetAll') {
      state.resetArm = false;
      render();
      return;
    }
    act(name, el.getAttribute('data-v'), el);
  }, false);

  document.addEventListener('change', function (event) {
    var el = event.target;
    if (!el || !el.getAttribute) return;
    var name = el.getAttribute('data-act');
    if (el.hasAttribute('data-widget-opacity')) {
      var opacity = Math.max(20, Math.min(100, parseInt(el.value, 10) || 72));
      var out = el.parentNode && el.parentNode.querySelector('[data-wopacity-val]');
      if (out) out.textContent = opacity + '%';
      write('widgetOpacity', opacity, 'widgetOpacity');
      return;
    }
    if (name === 'wizHours') {
      wizCommitHours(el);
      return;
    }
    if (name === 'wizReport') {
      WIZ.captureText = el.value;
      return;
    }
    if (name === 'time') {
      var key = el.getAttribute('data-k');
      var text = String(el.value || '');
      if (!/^\d{2}:\d{2}$/.test(text)) {
        failAt(key, L('时间必须是 HH:MM：', 'Time must be HH:MM: '), L('时间必须是 HH:MM：', 'Time must be HH:MM: '), text);
        return;
      }
      write(key, text, key);
      return;
    }
  }, false);

  document.addEventListener('input', function (event) {
    var el = event.target;
    if (!el || !el.getAttribute) return;
    if (el.hasAttribute('data-low-input')) {
      var lowId = el.getAttribute('data-low-input');
      LOW.draft[lowId] = el.value;
      delete LOW.msg[lowId];
      return;
    }
    if (el.hasAttribute('data-widget-opacity')) {
      var live = Math.max(20, Math.min(100, parseInt(el.value, 10) || 72));
      var label = el.parentNode && el.parentNode.querySelector('[data-wopacity-val]');
      if (label) label.textContent = live + '%';
      return;
    }
    if (el.getAttribute('data-act') === 'renameInput') {
      state.renameDraft = el.value;
      return;
    }
    if (el.getAttribute('data-act') === 'wizHours') {
      wizSetHours(el);
      return;
    }
    if (el.getAttribute('data-act') === 'wizReport') WIZ.captureText = el.value;
  }, false);

  document.addEventListener('focusout', function (event) {
    var el = event.target;
    if (!el || !el.getAttribute) return;
    if (el.getAttribute('data-act') !== 'renameInput') return;
    var id = el.getAttribute('data-v');
    if (!id || state.renameId !== id) return;
    var value = el.value;
    window.setTimeout(function () {
      if (state.renameId !== id) return;
      state.renameDraft = value;
      submitRename(id);
    }, 0);
  }, false);

  document.addEventListener('keydown', function (event) {
    var el = event.target;
    if (el && el.getAttribute && el.hasAttribute('data-low-input') && event.key === 'Enter') {
      event.preventDefault();
      lowSave(el.getAttribute('data-low-input'));
      return;
    }
    if (el && el.getAttribute && el.getAttribute('data-act') === 'renameInput') {
      if (event.key === 'Enter') {
        event.preventDefault();
        submitRename(el.getAttribute('data-v'));
        return;
      }
      if (event.key === 'Escape') {
        event.preventDefault();
        state.renameId = null;
        state.renameDraft = null;
        state.renameBusy = false;
        if (state.msg && state.msg.act && String(state.msg.act).indexOf('rename:') === 0) state.msg = null;
        render();
        return;
      }
    }
    var rowEl = el && el.closest ? el.closest('.sdev') : null;
    if (rowEl && event.altKey && !event.ctrlKey && !event.metaKey &&
        (event.key === 'ArrowUp' || event.key === 'ArrowDown')) {
      event.preventDefault();
      moveRowBy(rowEl.getAttribute('data-dev'), event.key === 'ArrowUp' ? -1 : 1);
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      RP.hideSettings().catch(function () { /* the window may already be gone */ });
    }
  }, false);

  /* ---------- boot ---------- */
  RP.ready.then(function () {
    RP.on(function () { render(); });
    wireUpdate();
    /* Tiles are measured, so a window resize (or a late font) moves them. */
    window.addEventListener('resize', function () { placeFormTiles(); });
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { placeFormTiles(); });
    /* The shell answers from a rolling CPU sample without sleeping, so keep the
       About numbers warm before that page is opened. */
    loadMetrics(false);
    if (state.page === 'about') loadMetrics(true);
    render();
    RP.settingsPage(state.page);
    /* The band previews use the bar's real width once it arrives. Before that
       (or on failure) bandFit draws the same real devices at its fallback width;
       the fallback is never stored as the measured bandWidth. */
    RP.taskbarMetrics().then(function (metrics) {
      var changed = false;
      if (!metrics) {
        state.bandErr = L('任务栏度量没有返回', 'The taskbar metrics came back empty');
        render();
        return;
      }
      var width = Number(metrics.bandWidth);
      if (isFinite(width) && width > 0 && width !== state.bandWidth) { state.bandWidth = width; changed = true; }
      if (metrics.side && metrics.side !== state.bandSide) { state.bandSide = metrics.side; changed = true; }
      if (metrics.align && metrics.align !== state.bandAlign) { state.bandAlign = metrics.align; changed = true; }
      if (state.bandErr) { state.bandErr = ''; changed = true; }
      if (changed) render();
    }).catch(function (err) {
      state.bandErr = errText(err);
      render();
    });
    /* The tray menu can move the batch inside the band while this page is open;
       the strip follows through the same event the band listens to, instead of
       waiting for the next visit. */
    if (window.__TAURI__ && window.__TAURI__.event) {
      window.__TAURI__.event.listen('vov://taskbar-align', function (event) {
        var next = event && event.payload;
        if (next !== 'left' && next !== 'center' && next !== 'right') return;
        if (state.bandAlign === next) return;
        state.bandAlign = next;
        render();
      });
    }
    window.setInterval(function () {
      /* Both clocks: the miniature taskbar in the preview and the band specimen
         on the appearance page. A stale clock in a preview of a live surface is
         a small lie the owner should not have to notice. */
      var clocks = document.querySelectorAll('[data-clock]');
      Array.prototype.forEach.call(clocks, function (clock) { clock.textContent = RP.time(); });
    }, 30000);
  }).catch(function (err) {
    var message = errText(err);
    headTitle.textContent = 'VOV \u00b7 AURORA';
    headSub.textContent = message;
    paneHost().innerHTML = '<section class="scard"><div class="scardh"><h4>' + esc(L('设置', 'Settings')) + '</h4></div>' +
      '<div class="note warn">' + I_WARN + '<span>' + esc(L('读不到状态：', 'Cannot read state: ')) +
      esc(message) + '</span></div></section>';
  });
})();

/* Settings scrollbar (settings-scroll.js): the pane, the preview column and the
   nav each get AURORA's glass capsule instead of the native bar. The hosts are
   in the shell, not in a page, so one wiring at boot is enough; the indicator
   re-measures itself whenever render() rewrites them. */
(function () {
  'use strict';
  function wire() {
    if (!window.VOVScroll) return;
    VOVScroll.attach(document.getElementById('pane'), 'aurora');
    VOVScroll.attach(document.getElementById('preview'), 'aurora');
    VOVScroll.attach(document.getElementById('nav'), 'aurora');
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', wire);
  else wire();
})();
