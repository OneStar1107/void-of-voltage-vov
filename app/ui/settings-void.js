/* ==========================================================================
   VOV · settings · skin VOID
   Reads and writes only through window.RP (app/ui/rp.js). Classic script, no
   modules, no globals: everything lives inside this IIFE.
   Layout baseline: design/prototypes/01-void.html (index rail / long document /
   desktop preview). Every number on screen comes from RP; unreadable values
   print an em dash, never 0%.
   ========================================================================== */
(function () {
  'use strict';

  var doc = document.getElementById('doc');
  var rail = document.getElementById('idxrail');
  var live = document.getElementById('live');
  var toasts = document.getElementById('toasts');
  var brandName = document.getElementById('brandName');
  var closeLabel = document.getElementById('closeLabel');
  var minLabel = document.getElementById('minLabel');
  var kbMove = document.getElementById('kbMove');
  var kbClose = document.getElementById('kbClose');
  var kbCommit = document.getElementById('kbCommit');

  var PAGES = [
    { id: 'devices', key: 'navDevices', no: '01', en: 'DEVICES / F17' },
    { id: 'look', key: 'navLook', no: '02', en: 'APPEARANCE / F19' },
    { id: 'widget', key: 'navWidget', no: '03', en: 'WIDGETS / F14' },
    { id: 'alert', key: 'navAlert', no: '04', en: 'ALERTS / F20' },
    { id: 'read', key: 'navRead', no: '05', en: 'READING / F18' },
    { id: 'general', key: 'navGeneral', no: '06', en: 'GENERAL / F22' },
    { id: 'stats', key: 'navStats', no: '07', en: 'HISTORY / F23' },
    { id: 'about', key: 'navAbout', no: '08', en: 'ABOUT / F24' }
  ];

  var SKIN_SWATCH = {
    void: ['#0A0A0C', '#FF002C'],
    aurora: ['#F5F5F7', '#1D1D1F'],
    phosphor: ['#050A05', '#33FF77'],
    monolith: ['#111113', '#C8874E'],
    porcelain: ['#FAFAF8', '#141414'],
    nebula: ['#0B0F12', '#6E8BFF']
  };

  var PET_PIX = {
    slime: ['........', '..####..', '.######.', '##.##.##', '########', '.######.', '..####..', '........'],
    ghost: ['..####..', '.######.', '##.##.##', '########', '########', '##.##.##', '##....##', '........'],
    cat:   ['##....##', '###..###', '########', '##.##.##', '########', '.######.', '..####..', '........'],
    robot: ['##....##', '########', '#.####.#', '#.#..#.#', '#.####.#', '########', '.######.', '........']
  };

  var TYPE_LETTER = { mouse: 'M', keyboard: 'K', headset: 'H', gamepad: 'G', receiver: 'R' };

  var ui = {
    section: 'devices',
    renaming: null,
    confirmReset: false,
    msgs: {},
    statsRange: 7,
    statsDev: null,
    metrics: null,
    metricsError: null,
    metricsBusy: false,
    metricsSettled: false,
    navLock: '',
    navLockUntil: 0,
    bootError: null,
    // vov_taskbar_metrics is the one width/side/theme the real band lays its
    // slots out in. null until it answers: the preview keeps the band empty
    // (an em dash, never a made-up row) instead of guessing a width.
    bandMetrics: null,
    bandMetricsError: false,
    // The persistent live-widget iframe and the config it last drew, and the
    // same for the six form frames (the pinned form is not part of the key).
    wframeKey: '',
    wcardKey: ''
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

  function lowOverride(device) {
    var map = (RP.prefs && RP.prefs.lowThresholds) || {};
    return device && Object.prototype.hasOwnProperty.call(map, device.id) ? Number(map[device.id]) : null;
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
    RP.devices.forEach(function (device) {
      var id = device.id;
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
    }).catch(function (error) {
      ALERTS.busy[id] = false;
      ALERTS.err[id] = L('提醒操作失败：', 'Alert action failed: ') + errText(error);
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
    }).then(function () { render(); }).catch(function (error) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('保存失败：', 'Save failed: ') + errText(error), kind: 'err' };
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
    }).then(function () { render(); }).catch(function (error) {
      LOW.busy[id] = false;
      LOW.msg[id] = { text: L('恢复失败：', 'Restore failed: ') + errText(error), kind: 'err' };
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
    HIST.id = id;
    HIST.points = keep;
    HIST.loading = true;
    HIST.error = '';
    HIST.seq += 1;
    var seq = HIST.seq;
    invokeRaw('vov_history48', { deviceId: id }).then(function (rows) {
      if (seq !== HIST.seq) return;
      HIST.loading = false;
      HIST.points = Array.isArray(rows) ? rows : [];
      render();
    }).catch(function (error) {
      if (seq !== HIST.seq) return;
      HIST.loading = false;
      HIST.error = errText(error);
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
    return '<svg class="v48-svg" viewBox="0 0 ' + W + ' ' + H + '" preserveAspectRatio="none" role="img" aria-label="' + esc(L('最近 48 小时电量', 'Battery level, last 48 hours')) + '">' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(100).toFixed(1) + '" x2="' + R + '" y2="' + yOf(100).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(50).toFixed(1) + '" x2="' + R + '" y2="' + yOf(50).toFixed(1) + '"/>' +
      '<line class="g" x1="' + LEFT + '" y1="' + yOf(0).toFixed(1) + '" x2="' + R + '" y2="' + yOf(0).toFixed(1) + '"/>' +
      '<line class="thr" x1="' + LEFT + '" y1="' + yy + '" x2="' + R + '" y2="' + yy + '"/>' +
      bars.join('') + segs.map(function (s) { return '<path class="ln" d="' + s + '"/>'; }).join('') + '</svg>';
  }

  function history48Block(device) {
    var id = device ? device.id : null;
    loadHistory48(id, false);
    var head = '<div class="v48-head"><div class="gh">' + esc(L('最近 48 小时', 'Last 48 hours')) + '</div>';
    if (id) {
      head += '<button type="button" data-act="historyRefresh"' + (HIST.loading ? ' disabled' : '') + '>' + esc(L('刷新', 'Refresh')) + '</button>';
    }
    head += '</div>';
    if (!device) return head + '<div class="v48-empty">' + esc(L('没有可显示的设备', 'No device to show')) + '</div>';
    if (HIST.loading && HIST.points === null) return head + '<div class="v48-empty">' + esc(L('加载中…', 'Loading…')) + '</div>';
    if (HIST.error && HIST.points === null) return head + '<div class="v48-empty">' + esc(L('读取失败：', 'Load failed: ') + HIST.error) + '</div>';
    var valid = (HIST.points || []).filter(function (p) { return p && isFinite(Number(p.t)) && isFinite(Number(p.last)); });
    if (!valid.length) return head + '<div class="v48-empty">' + esc(L('还没有 48 小时历史数据', 'No 48-hour history yet')) + '</div>';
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
    return head + (meta ? '<div class="v48-meta">' + esc(meta) + '</div>' : '') +
      '<div class="v48-box">' + history48Svg(valid, threshold) +
      '<div class="v48-axis"><span>' + esc(history48Stamp(start)) + '</span><span>' + esc(history48Stamp((start + anchor) / 2)) + '</span><span>' + esc(history48Stamp(anchor)) + '</span></div></div>' +
      (HIST.error ? '<div class="dt-msg err">' + esc(L('刷新失败：', 'Refresh failed: ') + HIST.error) + '</div>' : '');
  }

  /* ---------------- helpers ---------------- */

  function t(key, vars) {
    try {
      return RP.t(key, vars);
    } catch (error) {
      console.error('E_I18N: ' + key, error);
      return '';
    }
  }

  function L(zh, en) { return RP.lang === 'en' ? en : zh; }

  function esc(value) { return RP.escape(value); }

  function errText(error) {
    if (!error) return L('未知错误', 'Unknown error');
    if (typeof error === 'string') return error;
    return String(error.message || error);
  }

  function pctOf(device) { return RP.fmtPct(device); }

  function isUnknown(device) { return !device || pctOf(device) === '\u2014'; }

  function brandOf(device) { return RP.brandOf(device); }

  function stateOf(device) { return RP.stateOf(device); }

  function lowOf(device) { return stateOf(device) === 'low'; }

  /* `retry` names the action a failed message can be retried with. A failure
     that only states the reason leaves the owner to work out what to press; the
     button is the next step itself, not a second way to say "try again". */
  function setMsg(slot, text, kind, retry) {
    if (!text) { delete ui.msgs[slot]; return; }
    ui.msgs[slot] = { text: text, kind: kind || '', retry: retry || '' };
  }

  function msgHtml(slot) {
    var entry = ui.msgs[slot];
    if (!entry) return '';
    var button = entry.retry
      ? '<button type="button" class="msgretry" data-act="msgretry" data-slot="' + esc(slot) +
        '">' + esc(L('重试', 'Retry')) + '</button>'
      : '';
    return '<span class="mini msg ' + esc(entry.kind) + '">' + esc(entry.text) + button + '</span>';
  }

  function row(label, control, hint) {
    return '<div class="row">' +
      '<div class="rl"><b>' + esc(label) + '</b>' +
      (hint ? '<span>' + esc(hint) + '</span>' : '') +
      '</div>' +
      '<div class="rc">' + control + '</div>' +
      '</div>';
  }

  /* A row whose control needs the whole column (the widget-form picker). */
  function rowSpan(label, control) {
    return '<div class="row span">' +
      '<div class="rl"><b>' + esc(label) + '</b></div>' +
      '<div class="rc"><div class="fill">' + control + '</div></div>' +
      '</div>';
  }

  function grp(title, rows) {
    return '<div class="grp">' + (title ? '<div class="gh">' + esc(title) + '</div>' : '') + rows + '</div>';
  }

  function secHead(no, key, en) {
    return '<div class="sech"><span class="no">' + no + '</span><h2>' + esc(t(key)) + '</h2>' +
      '<span class="en">' + esc(en) + '</span></div>';
  }

  function seg(act, value, options, cls, label) {
    return '<div class="seg' + (cls ? ' ' + cls : '') + '" role="group"' +
      (label ? ' aria-label="' + esc(label) + '"' : '') + '>' + options.map(function (option) {
      var on = String(value) === String(option[0]);
      var extra = option[2] ? ' title="' + esc(option[2]) + '" aria-label="' + esc(option[2]) + '"' : '';
      return '<button type="button" data-act="' + act + '" data-v="' + esc(option[0]) + '" class="' +
        (on ? 'on' : '') + '" aria-pressed="' + (on ? 'true' : 'false') + '"' + extra + '>' + esc(option[1]) + '</button>';
    }).join('') + '</div>';
  }

  function sw(act, key, on, label) {
    return '<button type="button" class="sw ' + (on ? 'on' : '') + '" data-act="' + act + '"' +
      (key ? ' data-v="' + esc(key) + '"' : '') +
      ' role="switch" aria-checked="' + (on ? 'true' : 'false') + '" aria-label="' + esc(label) + '">' +
      '<i aria-hidden="true"></i></button>';
  }

  function lockSw(label, hint) {
    return '<button type="button" class="sw on" role="switch" aria-checked="true" disabled aria-label="' +
      esc(label) + '"' + (hint ? ' title="' + esc(hint) + '"' : '') + '><i aria-hidden="true"></i></button>';
  }

  function bolt() {
    return '<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M9.4 1 3 9h4.1L7 15l6.3-8H9.2L9.4 1Z" fill="currentColor"/></svg>';
  }
  function plugSvg() {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v4"/></svg>';
  }

  function petSvg(id, cell, width) {
    var grid = PET_PIX[id];
    if (!grid) return '';
    var cells = '';
    for (var y = 0; y < grid.length; y++) {
      for (var x = 0; x < 8; x++) {
        if (grid[y].charAt(x) === '#') {
          cells += '<rect x="' + (x * cell) + '" y="' + (y * cell) + '" width="' + cell + '" height="' + cell + '"/>';
        }
      }
    }
    var size = width || (8 * cell);
    return '<svg viewBox="0 0 ' + (8 * cell) + ' ' + (8 * cell) + '" width="' + size + '" height="' + size +
      '" shape-rendering="crispEdges" aria-hidden="true" focusable="false" fill="currentColor">' + cells + '</svg>';
  }

  function petName(id) {
    var list = RP.PETS || [];
    for (var i = 0; i < list.length; i++) {
      if (list[i].id === id) return RP.lang === 'en' ? list[i].en : list[i].zh;
    }
    return id;
  }

  /* ---------------- one device order for every preview ----------------

     The single order source is RP.visible(): the Rust device table order, which
     is the order the user arranged by dragging in the panel. Nothing here sorts
     by pinning — pinning only decides the band's slot cap and the panel's
     "pinned" tab, so a preview that sorted by it would show a different first
     device than the taskbar band and the desktop widget. The four surfaces the
     settings page compares are therefore:

       panel device list  RP.visible(), every device
       real taskbar band  bandDevices() + VOVBand.fit(width from Rust)
       band preview       bandDevices() + VOVBand.fit(same width) -> same row
       desktop widget     widget-common.js W.scoped() (this file's widgetDevices)
                          drawn by the real widget page inside #wpreview

     and the multi widget draws the first four of that scope on both sides. */

  /* Exactly the list the band hands to VOVBand.fit: snapshot order, minus the
     devices the user switched off for the taskbar. */
  function bandDevices() {
    return RP.bandScope();
  }

  /* The widget's own scope: RP.widgetSlots is the list the desktop widget paints
     (level, per-device widget switch, featured), so this page cannot count a
     device the window would not draw. */
  function widgetDevices() {
    return RP.widgetSlots();
  }


  /* Every settings preview strip is pinned to the dark bar, whatever Windows is
     doing. This strip sits inside the skin's own dark surface, and the earlier
     build let the system mode flip it to light ink on that dark plate: in light
     Windows the reading went black-on-black and disappeared (0.9.4.0.1.3). Only
     the real hosted band follows the taskbar; see band_host.rs. */
  function bandThemeOf() {
    return 'dark';
  }

  /* The taskbar band, fitted by the one pure rule the real band calls. Until
     vov_taskbar_metrics answers (or when it fails), draw the same real devices
     at a readable fallback width; once real metrics arrive, the real width takes
     over and the fallback is never stored in ui.bandMetrics. */
  var BAND_FALLBACK_WIDTH = 360;
  function bandHtml(form) {
    var metrics = ui.bandMetrics;
    var real = metrics ? Number(metrics.bandWidth) : NaN;
    var width = isFinite(real) && real > 0 ? real : BAND_FALLBACK_WIDTH;
    if (!window.VOVBand) return '';
    return VOVBand.fit(bandDevices(), {
      form: form,
      skin: 'void',
      width: width,
      side: metrics && metrics.side === 'right' ? 'right' : 'left',
      theme: bandThemeOf(),
      open: false,
      watermark: true
    }).html;
  }

  /* One honest placeholder for both band previews. A missing metrics answer is
     shown as an em dash, never as a plausible row of slots. */
  function bandEmptyHtml() {
    return '<span class="mini" aria-hidden="true">' + (ui.bandMetricsError ? '\u2014' : '') + '</span>';
  }

  function lowestDevice() {
    var best = null;
    RP.visible().forEach(function (device) {
      if (isUnknown(device) || device.battery == null) return;
      if (!best || device.battery < best.battery) best = device;
    });
    return best;
  }

  function written(key, value) {
    var promise = RP.setPref(key, value);
    return promise && promise.catch ? promise.catch(function (error) {
      toastFail(error);
    }) : promise;
  }

  function toastFail(error) {
    pushToast({ kind: 'err', title: L('操作失败', 'Action failed'), body: errText(error) });
  }

  function pushToast(item) {
    var el = document.createElement('div');
    el.className = 'toast' + (item.kind === 'err' ? ' err' : '') + (item.muted ? ' muted' : '');
    el.setAttribute('role', 'status');
    var label = item.kind === 'err' ? 'ERR' : item.kind === 'low' ? 'LOW' : item.kind === 'full' ? 'FULL' : item.kind === 'charge' ? 'CHG' : 'INFO';
    el.innerHTML = '<b><em>' + label + '</em>' + esc(item.title) + '</b>' +
      '<span>' + esc(item.body) + '</span>' +
      (item.muted ? '<span class="muted">' + esc(t('notifDnd')) + '</span>' : '') +
      '<div class="bar"></div>';
    toasts.appendChild(el);
    window.setTimeout(function () { if (el.parentNode) el.parentNode.removeChild(el); }, 6000);
  }

  function lastReadText() {
    var stamp = RP.lastRead || 0;
    if (!stamp) return L('还没有读取过', 'No read yet');
    return t('readLast', { t: RP.time(stamp), ms: String(RP.lastReadMs || 0) });
  }

  function copyText(text) {
    return new Promise(function (resolve, reject) {
      function fallback() {
        var area = document.createElement('textarea');
        area.value = text;
        area.setAttribute('readonly', '');
        area.style.position = 'fixed';
        area.style.left = '-9999px';
        area.style.top = '0';
        document.body.appendChild(area);
        area.select();
        var ok = false;
        try { ok = document.execCommand('copy'); } catch (error) { ok = false; }
        document.body.removeChild(area);
        if (ok) resolve();
        else reject(new Error(L('剪贴板不可用：execCommand 也被拒绝', 'Clipboard unavailable: execCommand was refused')));
      }
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(resolve, fallback);
      } else {
        fallback();
      }
    });
  }

  /* ---------------- live preview ---------------- */

  function ringSvg(device, size) {
    var value = isUnknown(device) ? 0 : (device.battery || 0);
    var color = lowOf(device) ? 'var(--red)' : '#F2F2F5';
    var circumference = 47.1;
    var dash = Math.round(circumference * value / 100 * 10) / 10;
    return '<svg viewBox="0 0 20 20" width="' + size + '" height="' + size + '" aria-hidden="true" focusable="false">' +
      '<circle cx="10" cy="10" r="7.5" fill="none" stroke="rgba(255,255,255,.16)" stroke-width="2"/>' +
      '<circle cx="10" cy="10" r="7.5" fill="none" stroke="' + color + '" stroke-width="2" stroke-linecap="butt" ' +
      'stroke-dasharray="' + (isUnknown(device) ? 0 : dash) + ' ' + circumference + '" transform="rotate(-90 10 10)"/>' +
      '</svg>';
  }

  function dialSvg(device) {
    var value = isUnknown(device) ? 0 : (device.battery || 0);
    var color = lowOf(device) ? 'var(--red)' : 'currentColor';
    var ticks = '';
    for (var i = 0; i < 12; i++) {
      var angle = (i / 12) * Math.PI * 2;
      var x1 = 11 + Math.cos(angle) * 7.4;
      var y1 = 11 + Math.sin(angle) * 7.4;
      var x2 = 11 + Math.cos(angle) * 9;
      var y2 = 11 + Math.sin(angle) * 9;
      ticks += '<line x1="' + x1.toFixed(1) + '" y1="' + y1.toFixed(1) + '" x2="' + x2.toFixed(1) + '" y2="' + y2.toFixed(1) +
        '" stroke="rgba(255,255,255,.24)" stroke-width="1"/>';
    }
    var needle = (value / 100) * 240 - 120;
    return '<svg viewBox="0 0 22 22" width="22" height="22" aria-hidden="true" focusable="false">' +
      ticks +
      '<line x1="11" y1="11" x2="11" y2="4.6" stroke="' + color + '" stroke-width="1.4" ' +
      'transform="rotate(' + needle.toFixed(1) + ' 11 11)"/>' +
      '<circle cx="11" cy="11" r="1.1" fill="' + color + '"/>' +
      '</svg>';
  }

  /* The look page's tray strip used to redraw the four band forms by hand here
     (a second band renderer, with its own gaps and its own pinned-first device
     slice). It now draws the shared VOVBand.fit() row, so this page has exactly
     one band drawing and one device order. */


  function renderLive() {
    var form = RP.getPref('trayForm') || 'chip';
    var surfaces = RP.getPref('surfaces') || 'both';
    var showBand = surfaces !== 'tray';
    var showTray = surfaces !== 'taskbar';
    var narrow = window.innerWidth < 1020;
    var lowest = lowestDevice();
    var lowValue = lowest && lowest.battery != null ? lowest.battery : 0;
    var lowDeg = Math.round(lowValue * 3.6);
    // Same renderer and the same width the real band gets from Rust, so the two
    // draw the same number of devices in the same order (see bandHtml()).
    var band = bandHtml(form);
    var bandTheme = bandThemeOf();


    var pet = '';
    var petId = RP.getPref('pet') || 'none';
    if (petId !== 'none') {
      pet = '<div class="pet" role="img" aria-label="' + esc(t('pet') + ' \u00b7 ' + petName(petId)) + '">' +
        VOVPets.svg(petId, 'void', 30) + '</div>';
    }

    var footLeft = narrow
      ? ('TRAY ' + form.toUpperCase() + ' \u00b7 ' + (RP.getPref('widgetForm') || 'multi').toUpperCase())
      : ('TRAY \u00b7 ' + form.toUpperCase() + '  WIDGET \u00b7 ' + (RP.getPref('widgetForm') || 'multi').toUpperCase() +
        ' \u00b7 ' + (RP.getPref('widgetSize') || 'm').toUpperCase());
    var footRight = RP.visible().length + ' DEV';

    return '<div class="liveinner">' +
      '<div class="livehd"><span>DESKTOP \u00b7 LIVE PREVIEW</span><span>1440 \u00d7 900</span></div>' +
      '<div class="desk">' +
        '<div class="grat" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></div>' +
        '<div class="wallabel">WALLPAPER</div>' +
        // The widget slot is an anchor, not a drawing: the real widget page is
        // embedded over it by syncWidgetPreview(), so the card is the desktop
        // widget itself (same form, size, filter, pet) and not a second copy.
        '<div class="widgets"><div class="widget" data-wslot aria-hidden="true"></div></div>' +
        pet +
        '<div class="taskbar" data-bandtheme="' + bandTheme + '">' +
          '<span class="tbstart" aria-hidden="true"><span class="tbwin"><i></i><i></i><i></i><i></i></span></span>' +
          '<span class="tbsearch" aria-hidden="true"><svg viewBox="4 4 17 17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="10.5" cy="10.5" r="6.5"/><path d="M15.5 15.5 21 21"/></svg></span>' +
          (showBand ? '<div class="band">' + (band || bandEmptyHtml()) + '</div>' : '') +
          '<span class="clock" data-clock>' + esc(RP.time()) + '</span>' +
        '</div>' +
      '</div>' +
      '<div class="livefoot"><span>' + esc(footLeft) + '</span><span>' + esc(footRight) + '</span></div>' +
      '</div>';
  }

  /* ---------------- the live widget preview is the real widget page ----------------

     The settings preview and the desktop widget must never be two drawings of
     one thing, so the preview IS the desktop widget: widget-void.html in a
     same-origin iframe, reading the same RP snapshot and the same prefs. It is
     one persistent node parked over the mock desktop's widget slot. #live is
     rebuilt on every state event, so the frame lives outside it (see
     settings-void.html) and is only moved or resized when the slot moves or the
     widget form/size changes.

     The four regions compared on this page therefore share one order source —
     the Rust device table order, i.e. RP.visible() → bandDevices() — and each
     draws with the real renderer instead of a copy:

       panel device list   RP.visible(), every device, that order
       real taskbar band   bandDevices() + VOVBand.fit(w, side from Rust)
       band preview here   bandDevices() + VOVBand.fit(same w, side, form, skin)
       desktop widget      widget-common.js W.scoped(): the same order, narrowed
                           by the featured filter, and the multi form draws that
                           scope's first four — here and on the desktop alike
                           (both are this one page). */

  var WIDGET_PAGE = 'widget-void.html?embed=1';   // this skin's own widget page
  var WIDGET_SCRIPT = 'widget-void.js';           // its boot script, re-run to redraw
  var wprev = document.getElementById('wpreview');
  var wframe = null;
  var wframeRetry = 0;

  /* Everything the widget page reads from prefs: when this changes the frame has
     to redraw, and when it does not the frame is left completely alone so a
     state event never reloads it (no flash). */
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

  /* The frame's own inset: widget-common.js pads its body by 8px on each side,
     so the window is the stage plus 16. Measured from the frame rather than
     copying the BASE/FACTOR table, so the preview size can never drift from
     widget-common.js. */
  function boxOf(frame) {
    var win = frame && frame.contentWindow;
    var doc = null;
    try { doc = win && win.document; } catch (error) { return null; }
    if (!doc || doc.readyState !== 'complete') return null;
    var stage = doc.getElementById('stage');
    if (!stage) return null;
    // Read what widget-common.js layout() wrote instead of the rendered box: the
    // host stays display:none until it knows its size, and a hidden iframe has no
    // layout to measure, so getBoundingClientRect() would answer 0 forever.
    var w = parseFloat(stage.style.width);
    var h = parseFloat(stage.style.height);
    var k = parseFloat(stage.style.zoom) || 1;
    var pad = parseFloat(doc.body.style.padding) || 0;
    if (!(w > 1) || !(h > 1)) return null;
    // A label or font fallback can make a form wider/taller than its base box.
    // Measure the document's real scroll extent too, otherwise an overflowing
    // right-hand tile is clipped by the iframe viewport (the squircle form did
    // exactly that). The extra width is transparent padding, never a layout change.
    var scrollW = Math.max(
      doc.documentElement ? doc.documentElement.scrollWidth : 0,
      doc.body ? doc.body.scrollWidth : 0
    );
    var scrollH = Math.max(
      doc.documentElement ? doc.documentElement.scrollHeight : 0,
      doc.body ? doc.body.scrollHeight : 0
    );
    return {
      w: Math.max(Math.ceil(w * k), scrollW) + pad * 2,
      h: Math.max(Math.ceil(h * k), scrollH) + pad * 2
    };
  }

  /* The embedded copy is a picture, not a window, so it drops the drag grip.
     Done from here so the widget stylesheets stay untouched; body.is-embed
     would be the cleaner home for the rule. */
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
     embed mode, so the frame does not subscribe to snapshot events itself and a
     changed form would otherwise stay stale. */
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
      syncWidgetPreview();
      if (attempt < 8) window.setTimeout(again, 60);
    })();
  }

  /* Park the frame over the slot, scaled with CSS zoom (a real reflow, never
     transform: scale) so a large form still fits the mock desktop. */
  function syncWidgetPreview() {
    if (!wprev) return;
    var slot = live && live.querySelector('[data-wslot]');
    var desk = live && live.querySelector('.widgets');
    if (!slot || !desk || desk.clientWidth < 40) { wprev.classList.remove('on'); return; }
    if (!wframe) {
      wframe = document.createElement('iframe');
      wframe.className = 'wprev';
      wframe.title = L('小组件实时预览', 'Live widget preview');
      wframe.setAttribute('tabindex', '-1');
      wframe.setAttribute('scrolling', 'no');
      wframe.setAttribute('frameborder', '0');
      wframe.addEventListener('load', function () { dressFrameOf(wframe); syncWidgetPreview(); });
      wframe.src = WIDGET_PAGE;
      wprev.appendChild(wframe);
    }
    var key = widgetKey();
    if (key !== ui.wframeKey) {
      ui.wframeKey = key;
      redrawFrameOf(wframe);
      remeasureSoon();
    }
    var box = boxOf(wframe);
    if (!box) {
      // The frame has not painted its stage yet (or the page under it failed):
      // hide rather than show a half-sized empty card, and look again next frame.
      wprev.classList.remove('on');
      if (wframeRetry < 40) {
        wframeRetry += 1;
        window.requestAnimationFrame(syncWidgetPreview);
      }
      return;
    }
    wframeRetry = 0;
    var roomW = Math.max(80, desk.clientWidth - 20);
    var roomH = Math.max(60, desk.clientHeight - 20);
    var scale = Math.min(1, roomW / box.w, roomH / box.h);
    var anchor = slot.getBoundingClientRect();
    wframe.style.width = box.w + 'px';
    wframe.style.height = box.h + 'px';
    wframe.style.zoom = String(Math.round(scale * 1000) / 1000);
    wprev.style.left = Math.round(anchor.left) + 'px';
    wprev.style.top = Math.round(anchor.top) + 'px';
    wprev.style.width = Math.round(box.w * scale) + 'px';
    wprev.style.height = Math.round(box.h * scale) + 'px';
    wprev.classList.add('on');
  }

  /* #live is a rebuilt subtree; the frame it anchors lives outside it, so every
     paint of the live column re-anchors the frame instead of recreating it. */
  function paintLive() {
    if (!live) return;
    live.innerHTML = renderLive();
    syncWidgetPreview();
  }

  /* ---------------- the six form cards are the real widget page too ----------------

     Each card embeds widget-void.html?embed=1&form=<form>, so the picker shows
     the six forms exactly as the desktop draws them — one drawing source instead
     of a hand-drawn thumbnail per form. Six persistent nodes live outside the
     rebuilt document (see #wcards in settings-void.html); a frame is created the
     first time its card scrolls into view and reused from then on. The card's
     button keeps the click: the frames take no pointer events. */

  var WFORMS = ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'];
  var wcards = document.getElementById('wcards');
  var wcardNodes = {};   // form -> { host, frame, box, retry }

  function cardSlot(form) {
    return doc.querySelector('.wforms [data-wcard="' + form + '"]');
  }

  function makeCard(form) {
    var node = { host: document.createElement('div'), frame: null, box: null, retry: 0 };
    node.host.className = 'wcardprev';
    node.host.setAttribute('aria-hidden', 'true');
    var frame = document.createElement('iframe');
    frame.className = 'wcardframe';
    frame.title = t('wForm');
    frame.setAttribute('tabindex', '-1');
    frame.setAttribute('scrolling', 'no');
    frame.setAttribute('frameborder', '0');
    frame.addEventListener('load', function () {
      dressFrameOf(frame);
      node.box = null;
      syncWidgetCards();
    });
    // ?form= pins one form for this frame; widget-common.js W.form() prefers it.
    frame.src = WIDGET_PAGE + '&form=' + form;
    node.host.appendChild(frame);
    node.frame = frame;
    wcards.appendChild(node.host);
    wcardNodes[form] = node;
    return node;
  }

  /* One geometry pass over the six cards. Runs on every render, scroll and
     resize: the hosts are position:fixed, so they have to be re-parked on the
     slot as the document scrolls — synchronously, or they trail the page by a
     frame while scrolling. */
  function syncWidgetCards() {
    if (!wcards) return;
    /* Only the widget page has card slots. Leaving it must release the six
       preview documents too: they are live widget pages, and a skin switch
       navigates this window while they would otherwise still be running —
       six extra WebView2 renderers between the UI thread and a navigation. */
    if (!doc.querySelector('.wforms [data-wcard]')) {
      Object.keys(wcardNodes).forEach(function (form) {
        var node = wcardNodes[form];
        if (node && node.host && node.host.parentNode) node.host.parentNode.removeChild(node.host);
      });
      wcardNodes = {};
      return;
    }
    var bounds = doc.getBoundingClientRect();
    WFORMS.forEach(function (form) {
      var node = wcardNodes[form];
      var slot = cardSlot(form);
      if (!slot) { if (node) node.host.classList.remove('on'); return; }
      var rect = slot.getBoundingClientRect();
      var inside = rect.width > 8 && rect.height > 8 &&
        rect.bottom > bounds.top && rect.top < bounds.bottom &&
        rect.right > bounds.left && rect.left < bounds.right;
      if (!inside) { if (node) node.host.classList.remove('on'); return; }
      if (!node) node = makeCard(form);
      if (!node.box) node.box = boxOf(node.frame);
      if (!node.box) {
        // Not painted its stage yet: hide rather than show an empty card.
        node.host.classList.remove('on');
        if (node.retry < 40) {
          node.retry += 1;
          window.requestAnimationFrame(syncWidgetCards);
        }
        return;
      }
      node.retry = 0;
      var box = node.box;
      // 2px of slack for the slot border. Scale with a transform rather than
      // CSS zoom on the iframe: WebView2 can lay the inner viewport out at a
      // different width than zoom assumes, which clipped the right column.
      var scale = Math.min(1, (rect.width - 2) / box.w, (rect.height - 2) / box.h);
      node.frame.style.width = box.w + 'px';
      node.frame.style.height = box.h + 'px';
      node.frame.style.zoom = '1';
      node.frame.style.transformOrigin = '0 0';
      node.frame.style.transform = 'scale(' + scale + ')';
      var shownW = Math.ceil(box.w * scale);
      var shownH = Math.ceil(box.h * scale);
      node.host.style.left = Math.round(rect.left + (rect.width - shownW) / 2) + 'px';
      node.host.style.top = Math.round(rect.top + (rect.height - shownH) / 2) + 'px';
      node.host.style.width = shownW + 'px';
      node.host.style.height = shownH + 'px';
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

  /* #doc is rebuilt on every state event, so the slots under the frames are new
     nodes each time; only the frames themselves persist. */
  function paintCards() {
    redrawCards();
    syncWidgetCards();
  }

  /* ---------------- page 01 · devices ---------------- */

  function sparkHtml(device) {
    var series = RP.history(device, 14) || [];
    if (series.length < 2) return '<span class="dspark" aria-hidden="true"></span>';
    var width = 48;
    var height = 17;
    function yOf(level) {
      var value = Math.max(0, Math.min(100, level));
      return height - (value / 100) * (height - 2) - 1;
    }
    var points = series.map(function (point, index) {
      var x = index * (width - 0.4) / (series.length - 1);
      return x.toFixed(1) + ',' + yOf(point.value).toFixed(1);
    }).join(' ');
    /* The band is the day's real range. Rust keeps the lowest and highest level
       measured inside each bucket, so a charge cycle reads as a peak instead of
       one flat number; a bucket with no spread contributes a zero-height edge. */
    var bandTop = series.map(function (point, index) {
      var x = index * (width - 0.4) / (series.length - 1);
      return x.toFixed(1) + ',' + yOf(point.max == null ? point.value : point.max).toFixed(1);
    });
    var bandBottom = series.map(function (point, index) {
      var x = index * (width - 0.4) / (series.length - 1);
      return x.toFixed(1) + ',' + yOf(point.min == null ? point.value : point.min).toFixed(1);
    }).reverse();
    var hasBand = series.some(function (point) {
      var low = point.min == null ? point.value : point.min;
      var high = point.max == null ? point.value : point.max;
      return high > low;
    });
    var lastPoint = series[series.length - 1];
    var lastY = yOf(lastPoint.value).toFixed(1);
    return '<span class="dspark" aria-hidden="true"><svg width="' + width + '" height="' + height +
      '" viewBox="0 0 ' + width + ' ' + height + '">' +
      (hasBand ? '<path class="band" d="M' + bandTop.concat(bandBottom).join(' L') + 'Z"/>' : '') +
      '<path d="M' + points + '"/>' +
      '<circle class="dot" cx="' + (width - 0.4) + '" cy="' + lastY + '" r="1.4"/></svg></span>';
  }

  /* Which readout surface a device is allowed on. All three default to on; the write
     goes through Rust (`vov_set_device_surface`) and the snapshot that comes
     back is the only truth, so a rejected write simply repaints the old value. */
  function surfaceBtn(device, surface, label, aria) {
    var on = surface === 'tray' ? device.trayShow !== false
      : surface === 'chip' ? device.chipShow !== false
      : device.widgetShow !== false;
    var name = aria || label;
    return '<button type="button" class="surf' + (on ? ' on' : '') + '" data-act="devSurf" data-v="' +
      esc(device.id + ':' + surface) + '" aria-pressed="' + (on ? 'true' : 'false') +
      '" title="' + esc(label) + '" aria-label="' + esc(name) + '">' + esc(label) + '</button>';
  }

  function deviceSurfaces(device) {
    return '<div class="dsurf">' + surfaceBtn(device, 'tray', L('托盘', 'Tray')) +
      surfaceBtn(device, 'chip', L('任务栏', 'Taskbar')) +
      surfaceBtn(device, 'widget', t('surfWidget'), t('devWidget')) + '</div>';
  }

  /* Row actions are drawn as 12x12 vectors, not text glyphs: a font's ink box
     is not its em box, so a \u229f / \u25cc sat high and left inside the 24px
     button no matter how the button was centred. A 12x12 SVG in a 24x24 grid
     cell has a geometric centre exactly on the button's centre at every DPI. */
  function pinGlyph() {
    return '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round">' +
      '<path d="M6 8.6V3"/><path d="M3.4 5.6 6 3l2.6 2.6"/><path d="M2.7 9h6.6"/></svg>';
  }
  function hideGlyph() {
    return '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round">' +
      '<circle cx="6" cy="6" r="4.5"/><path d="M3.9 6h4.2"/></svg>';
  }

  function deviceTools(device) {
    var id = device.id;
    var ov = lowOverride(device);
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
    var panelId = 'dt-panel-' + id;
    var panel = open
      ? '<div class="dt-panel" id="' + esc(panelId) + '">' +
      '<div class="dt-low"><span class="dt-lab">' + esc(L('低电阈值', 'Low threshold')) + '</span>' +
      '<input type="number" min="5" max="50" step="1" inputmode="numeric" data-low-input="' + esc(id) + '" value="' + esc(draft) +
      '" placeholder="' + esc(L('全局' + globalT, 'Global ' + globalT)) + '" title="' + esc(L('全局默认 ' + globalT + '%', 'Global default ' + globalT + '%')) +
      '" aria-label="' + esc(L('低电阈值（留空继承全局 ' + globalT + '%）', 'Low threshold (blank inherits global ' + globalT + '%)') + ' · ' + RP.nameOf(device)) + '"><span>%</span>' +
      '<button type="button" data-act="lowSave" data-v="' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('保存', 'Save')) + '</button>' +
      '<button type="button" data-act="lowClear" data-v="' + esc(id) + '"' + (lowBusy ? ' disabled' : '') + '>' + esc(L('恢复全局', 'Restore global')) + '</button></div>' +
      '<div class="dt-alerts">' +
      '<button type="button" data-act="alertSnooze" data-v="' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('稍后 30 分钟', 'Snooze 30 min')) + '</button>' +
      '<button type="button" data-act="alertMute" data-v="' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('静音到充电', 'Mute until charging')) + '</button>' +
      '<button type="button" data-act="alertClear" data-v="' + esc(id) + '"' + (actBusy ? ' disabled' : '') + '>' + esc(L('清除提醒状态', 'Clear alert state')) + '</button></div>' +
      (lowMsg || alertErr ? '<div class="dt-msg ' + (alertErr ? 'err' : esc(lowMsg.kind)) + '">' + esc(alertErr || lowMsg.text) + '</div>' : '') +
      '</div>'
      : '';
    return '<div class="dtools" data-devtools="' + esc(id) + '" data-open="' + (open ? 'true' : 'false') + '">' +
      '<div class="dt-sum"><span class="dt-summary">' + esc(summary) + '</span>' +
      '<button type="button" class="dt-sumbtn" data-act="alertToggle" data-v="' + esc(id) + '" aria-expanded="' + (open ? 'true' : 'false') + '"' +
      (open ? ' aria-controls="' + esc(panelId) + '"' : '') + (busy ? ' disabled' : '') + '>' + esc(open ? L('收起', 'Collapse') : L('设置', 'Settings')) + '</button></div>' +
      panel +
      '</div>';
  }

  function deviceRow(device, hiddenMode) {
    var state = stateOf(device);
    var unknown = isUnknown(device);
    // stateLabel 是 Rust 给的完整文案：普通状态就是状态词，
    // 长时间无应答时会带上「N 分钟前读数」，比裸 stateKey 信息多。
    var meta = [
      device.stateLabel || t(RP.stateKey(device)),
      RP.remainText(device) || ''
    ].filter(Boolean).join(' \u00b7 ');
    var nameCell = ui.renaming === device.id
      ? '<input type="text" data-rename="' + esc(device.id) + '" value="' + esc(RP.nameOf(device)) +
        '" maxlength="32" autocomplete="off" spellcheck="false" aria-label="' + esc(t('devRename')) + '">'
      : '<button type="button" class="rn" data-act="rename" data-v="' + esc(device.id) + '" title="' +
        esc(t('devRename')) + '" aria-label="' + esc(t('devRename') + ': ' + RP.nameOf(device)) + '">' +
        esc(RP.nameOf(device)) + '</button>';

    var actions = hiddenMode
      ? '<div class="dacts">' +
        '<button type="button" data-act="pin" data-v="' + esc(device.id) + '" aria-pressed="' +
        (device.pinned ? 'true' : 'false') + '" title="' + esc(t('devPinned')) + '" aria-label="' +
        esc(t('devPinned')) + '">' + pinGlyph() + '</button>' +
        '<button type="button" class="unhide" data-act="unhide" data-v="' + esc(device.id) + '" title="' +
        esc(L('恢复显示', 'Show again')) + '" aria-label="' + esc(L('恢复显示', 'Show again')) + '">' +
        esc(L('显示', 'Show')) + '</button>' +
        '<button type="button" data-act="forget" data-v="' + esc(device.id) + '" title="' + esc(t('devForget')) +
        '" aria-label="' + esc(t('devForget')) + '">\u2715</button></div>'
      : '<div class="dacts">' +
        '<button type="button" data-act="pin" data-v="' + esc(device.id) + '" aria-pressed="' +
        (device.pinned ? 'true' : 'false') + '" title="' + esc(t('devPinned')) + '" aria-label="' +
        esc(t('devPinned')) + '" class="' + (device.pinned ? 'on' : '') + '">' + pinGlyph() + '</button>' +
        '<button type="button" data-act="hide" data-v="' + esc(device.id) + '" title="' + esc(t('devHide')) +
        '" aria-label="' + esc(t('devHide')) + '">' + hideGlyph() + '</button></div>';

    var num = unknown
      ? '<div class="dnum unk"><span class="dash" aria-hidden="true">\u2014</span>' +
        '<button type="button" class="adapt" data-act="adapt-hub" data-v="' + esc(device.id) + '" onclick="event.stopPropagation();if(window.VOVHelp&&window.VOVHelp.adaptHub){window.VOVHelp.adaptHub.open();}else if(window.RP){window.RP.showAdapt();}">' +
        esc(t('adaptNow')) + '</button></div>'
      : '<div class="dnum">' + (state === 'charging' ? bolt() : '') + esc(pctOf(device)) + (state === 'wired' ? '' : '<i>%</i>') + '</div>';

    return '<div class="drow' + (lowOf(device) ? ' low' : '') + (state === 'asleep' ? ' asleep' : '') +
      (state === 'wired' ? ' wired' : '') +
      (unknown ? ' unk' : '') + '" data-devrow="' + esc(device.id) + '" tabindex="0"' +
      ' aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown">' +
      '<span class="dic">' + RP.brandMark(device.brand, 19) +
        (state === 'wired' ? '<i class="swire" aria-hidden="true">' + plugSvg() + '</i>' : '') + '</span>' +
      '<div class="dn"><div class="dnt">' + nameCell +
        '<em class="bdg" style="--bc:' + esc(brandOf(device).color) + '">' + esc(brandOf(device).abbr) + '</em></div>' +
        '<span class="dmeta">' + esc(meta) + '</span>' +
      msgHtml('rename:' + device.id) +
      (hiddenMode ? '' : deviceSurfaces(device)) + '</div>' +
      sparkHtml(device) + num + actions +
      '</div>' + deviceTools(device);
  }

  function renderDevices() {
    var online = RP.visible().filter(function (device) { return stateOf(device) !== 'asleep'; });
    var asleep = RP.visible().filter(function (device) { return stateOf(device) === 'asleep'; });
    var hidden = RP.devices.filter(function (device) { return device.hidden; });

    var list = '<div class="dlist">' +
      '<div class="dgrp">' + esc(t('devOnline', { n: online.length })) + '</div>' +
      (online.length ? online.map(function (device) { return deviceRow(device, false); }).join('')
        : '<div class="dempty">' + esc(t('noDevicesHint')) + '</div>') +
      (asleep.length
        ? '<div class="dgrp">' + esc(t('devAsleep', { n: asleep.length })) + '</div>' +
          asleep.map(function (device) { return deviceRow(device, false); }).join('')
        : '') +
      '<div class="cta"><div class="ct"><b>' + esc(t('noBatteryCta')) + '</b>' + msgHtml('rescan') + '</div>' +
      '<button type="button" class="btn" data-act="rescan">' + esc(L('重新扫描', 'Rescan')) + '</button>' +
      '<button type="button" class="btn solid" data-act="adapt-hub" onclick="event.stopPropagation();if(window.VOVHelp&&window.VOVHelp.adaptHub){window.VOVHelp.adaptHub.open();}else if(window.RP){window.RP.showAdapt();}">' + esc(L('新设备适配…', 'New device setup…')) + '</button>' +
      '<button type="button" class="btn" data-act="wizard">' + esc(L('手动抓包 / 估算', 'Manual capture / estimate')) + '</button>' +
      '</div></div>';

    var hiddenBlock = '';
    if (hidden.length) {
      hiddenBlock = '<div class="dlist" style="margin-top:10px"><div class="dgrp">' + esc(t('hiddenSection')) + '</div>' +
        hidden.map(function (device) { return deviceRow(device, true); }).join('') + '</div>';
    }

    return '<section class="sec" id="sec-devices">' +
      secHead('01', 'navDevices', 'DEVICES / F17') +
      '<p class="sub">' + esc(t('devicesN', { n: RP.devices.length })) + '</p>' +
      list + hiddenBlock +
      '</section>';
  }


  /* ---------------- device order: drag + Alt+↑/↓ ----------------
     The order is Rust's: RP.devices is the table order and RP.reorder() wants the
     COMPLETE id list, hidden devices included. The document groups rows by state
     (online / asleep / hidden), so a drop is spliced against the full table —
     take the row out, put it back before or after the row it was dropped on —
     never against what is on screen: re-serialising the rendered groups would
     move every sleeping device to the end of the taskbar band. */

  // until: the moment after which the click that closes a drag is no longer
  // owed one swallow. A timestamp, not a flag — nothing has to be reset.
  var DRAG = { id: '', target: '', after: false, x: 0, y: 0, on: false, pointer: null, until: 0 };

  function fullOrder() {
    return RP.devices.map(function (device) { return device.id; });
  }

  function orderWith(order, id, targetId, after) {
    var rest = order.filter(function (item) { return item !== id; });
    var at = rest.indexOf(targetId);
    if (at < 0) return order.slice();
    return rest.slice(0, at + (after ? 1 : 0)).concat([id], rest.slice(at + (after ? 1 : 0)));
  }

  /* One write path for both the pointer and the keyboard. Nothing is moved on
     screen before the shell answers, so a rejected write cannot leave an order
     behind that Rust never accepted: the failure branch re-renders the table and
     says why. */
  function writeOrder(ids) {
    // Nothing moved (a drop back into the same gap): no round trip, no repaint.
    if (ids.join() === fullOrder().join()) { render(); return Promise.resolve(); }
    var call = RP.reorder(ids);
    return call.then(function () {
      render();
    }, function (error) {
      render();
      toastFail(error);
    });
  }

  function devRowOf(node) {
    return node && node.closest ? node.closest('[data-devrow]') : null;
  }

  function devRows() {
    return Array.prototype.slice.call(doc.querySelectorAll('[data-devrow]'));
  }

  /* The row the pointer is closest to, and which side of it the line goes. */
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
    Array.prototype.forEach.call(doc.querySelectorAll('.drop-above, .drop-below'), function (row) {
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

  /* No rAF loop: the document column only budges while the pointer sits in the
     top or bottom band, and only on the pointer's own movement. */
  function dragScroll(clientY) {
    if (!doc) return;
    if (clientY < 76) doc.scrollTop -= 16;
    else if (clientY > window.innerHeight - 76) doc.scrollTop += 16;
  }

  function endDrag() {
    if (DRAG.row) {
      DRAG.row.classList.remove('dragging');
      DRAG.row = null;
    }
    clearDropLine();
    doc.classList.remove('reorder');
    DRAG.id = '';
    DRAG.pointer = null;
    DRAG.on = false;
  }

  function bindReorder() {
    document.addEventListener('pointerdown', function (event) {
      // A press is a new interaction: whatever swallow was still owed is void.
      DRAG.until = 0;
      DRAG.id = '';
      if (event.button !== 0) return;
      var row = devRowOf(event.target);
      if (!row || ui.renaming) return;
      // Text fields keep the pointer (selection inside the rename box).
      if (event.target.closest('input, textarea, select')) return;
      DRAG.id = row.getAttribute('data-devrow');
      DRAG.row = row;
      DRAG.pointer = event.pointerId;
      DRAG.x = event.clientX;
      DRAG.y = event.clientY;
      DRAG.on = false;
    });

    document.addEventListener('pointermove', function (event) {
      if (!DRAG.id) return;
      if (DRAG.pointer !== null && event.pointerId !== DRAG.pointer) return;
      if (!DRAG.on) {
        // A short press stays a press: only 4px of travel turns it into a drag,
        // so the row's own buttons keep their click.
        if (Math.abs(event.clientX - DRAG.x) < 4 && Math.abs(event.clientY - DRAG.y) < 4) return;
        DRAG.on = true;
        DRAG.row.classList.add('dragging');
        doc.classList.add('reorder');
        try { DRAG.row.setPointerCapture(event.pointerId); } catch (error) { /* synthetic pointer */ }
      }
      event.preventDefault();
      dragScroll(event.clientY);
      markDropLine(dropSpot(devRows(), event.clientY, DRAG.row));
    });

    function finish(commit) {
      if (!DRAG.id) return;
      var moved = DRAG.on;
      var id = DRAG.id;
      var target = DRAG.target;
      var after = DRAG.after;
      endDrag();
      if (!moved) return;
      // The click that follows this pointerup belongs to the drag, not to a row
      // control: one click inside a row, within half a second of the drop, is
      // the drag's own click.
      DRAG.until = Date.now() + 500;
      if (!commit || !target || target === id) { render(); return; }
      writeOrder(orderWith(fullOrder(), id, target, after));
    }

    document.addEventListener('pointerup', function () { finish(true); });
    document.addEventListener('pointercancel', function () { finish(false); });

    document.addEventListener('keydown', function (event) {
      if (!event.altKey || (event.key !== 'ArrowUp' && event.key !== 'ArrowDown')) return;
      var row = devRowOf(event.target);
      if (!row) return;
      event.preventDefault();
      var id = row.getAttribute('data-devrow');
      var rows = devRows();
      var at = rows.indexOf(row);
      var neighbour = at < 0 ? null : rows[at + (event.key === 'ArrowDown' ? 1 : -1)];
      if (!neighbour) return;
      writeOrder(orderWith(fullOrder(), id, neighbour.getAttribute('data-devrow'), event.key === 'ArrowDown'));
    });
  }

  bindReorder();

  /* ---------------- page 02 · look ---------------- */

  function trayPreview() {
    var form = RP.getPref('trayForm') || 'chip';
    // The same fitted row the live preview and the taskbar draw: one renderer,
    // one width, one device order. (This card used to hand-draw three items from
    // a pinned-first slice, which is how it drifted from the real band.)
    var band = bandHtml(form) || bandEmptyHtml();
    var label = t('lookTray') + ': ' + t(formKey(form));
    var lowest = lowestDevice();
    var lowValue = lowest && lowest.battery != null ? lowest.battery : 0;
    return '<div class="trayprev" role="img" aria-label="' + esc(label) + '">' +
      '<span class="tbstart" aria-hidden="true"><span class="tbwin"><i></i><i></i><i></i><i></i></span></span>' +
      '<span class="pvband">' + band + '</span>' +
      '<span class="tbtray" aria-hidden="true"><span class="trayring" style="background:conic-gradient(' +
      (lowOf(lowest || {}) ? 'var(--red)' : '#F2F2F5') + ' 0 ' + Math.round(lowValue * 3.6) +
      'deg,rgba(255,255,255,.16) ' + Math.round(lowValue * 3.6) + 'deg 360deg)"></span></span>' +
      '<span class="clock">' + esc(RP.time()) + '</span></div>';
  }

  function formKey(form) {
    return form === 'capsule' ? 'formCapsule' : form === 'ring' ? 'formRing' : form === 'dial' ? 'formDial' : 'formChip';
  }

  function skinsHtml() {
    var current = RP.getPref('skin');
    return VOVSkinCards.html(current);
  }

  function renderLook() {
    var prefs = RP.prefs || {};
    var forms = [['chip', t('formChip')], ['capsule', t('formCapsule')], ['ring', t('formRing')], ['dial', t('formDial')]];

    return '<section class="sec" id="sec-look">' +
      secHead('02', 'navLook', 'APPEARANCE / F19') +
      grp(L('任务栏', 'Taskbar'),
        row(t('lookTray'), seg('trayForm', prefs.trayForm, forms)) +
        row(t('shownIn'), seg('surfaces', prefs.surfaces,
          [['both', t('surfBoth')], ['taskbar', t('surfTaskbar')], ['tray', t('surfTray')]])) +
        row(t('trayGlyphLabel'), sw('toggle', 'trayGlyph', !!prefs.trayGlyph, t('trayGlyphLabel'))) +
        '<div class="row"><div class="rl"><b>' + esc(t('wPreview')) + '</b></div><div class="rc" style="width:100%">' +
        trayPreview() + '</div></div>') +
      grp(L('面板', 'Panel'),
        row(t('lookSkin'), skinsHtml())) +
      grp(L('细节', 'Details'),
        row(t('ringStyle'), seg('ringStyle', prefs.ringStyle,
          [['continuous', t('ringContinuous')], ['segmented', t('ringSegmented')]])) +
        row(t('pairedName'), sw('toggle', 'pairedName', !!prefs.pairedName, t('pairedName'))) +
        rowSpan(t('lookDisplay'), RP.displayChooserHtml('void'))) +
      '</section>';
  }

  /* ---------------- page 03 · widget ---------------- */

  function widgetFormsHtml() {
    var current = RP.getPref('widgetForm') || 'multi';
    var forms = [['multi', 'wMulti'], ['ring', 'wRing'], ['squircle', 'wSquircle'], ['capsule', 'wCapsule'], ['battery', 'wBattery'], ['digits', 'wDigits']];
    return '<div class="wforms">' + forms.map(function (form) {
      var on = form[0] === current;
      // The thumb is a marked anchor: the real widget page is parked over it by
      // syncWidgetCards(), so what the picker shows is the desktop card itself.
      return '<button type="button" class="wform' + (on ? ' on' : '') + '" data-act="widgetForm" data-v="' + form[0] +
        '" aria-pressed="' + (on ? 'true' : 'false') + '">' +
        '<span class="wthumb" data-wcard="' + form[0] + '"></span>' +
        '<b>' + esc(t(form[1])) + '</b></button>';
    }).join('') + '</div>';
  }

  function petPicker() {
    var current = RP.getPref('pet') || 'none';
    var options = [{ id: 'none', label: t('petNone') }];
    (RP.PETS || []).forEach(function (pet) {
      options.push({ id: pet.id, label: petName(pet.id) });
    });
    // The picker shows the drawing itself, not a character from the system font:
    // the five-switch row used to render as unrelated glyphs, which is what made
    // the chosen pet look like it had disappeared.
    var preview = current !== 'none'
      ? '<span class="petbig" aria-hidden="true">' + VOVPets.svg(current, 'void', 40) + '</span>'
      : '';
    return '<div class="petprev"><div class="petseg" role="group" aria-label="' + esc(t('pet')) + '">' +
      options.map(function (option) {
        var on = current === option.id;
        var body = option.id === 'none'
          ? esc(option.label)
          : '<span class="pgl" aria-hidden="true">' + VOVPets.svg(option.id, 'void', 18) + '</span>';
        return '<button type="button" data-act="pet" data-v="' + esc(option.id) + '" class="' + (on ? 'on' : '') +
          '" aria-pressed="' + (on ? 'true' : 'false') + '" aria-label="' + esc(option.label) + '" title="' +
          esc(option.label) + '">' + body + '</button>';
      }).join('') + '</div>' + preview +
      '<span class="mini">' + esc(current === 'none' ? t('petNone') : petName(current)) + '</span>' +
      msgHtml('pet') + '</div>';
  }

  function renderWidget() {
    var prefs = RP.prefs || {};
    var inert = prefs.widgetLocked && prefs.widgetClickThrough;
    var opacity = Math.max(20, Math.min(100, typeof prefs.widgetOpacity === 'number' ? prefs.widgetOpacity : 72));
    return '<section class="sec" id="sec-widget">' +
      secHead('03', 'navWidget', 'WIDGETS / F14') +
      grp(L('桌面', 'Desktop'),
        row(t('wShow'),
          '<button type="button" class="sw' + (RP.widgetVisible ? ' on' : '') + '" data-act="widgetToggle" role="switch" aria-checked="' +
          (RP.widgetVisible ? 'true' : 'false') + '" aria-label="' + esc(t('wShow')) + '"><i aria-hidden="true"></i></button>' +
          msgHtml('widget'))) +
      grp(L('形态', 'Form'),
        rowSpan(t('wForm'), widgetFormsHtml()) +
        row(t('wSize'), seg('widgetSize', prefs.widgetSize,
          [['s', t('sizeS')], ['m', t('sizeM')], ['l', t('sizeL')]]))) +
        row(t('wOpacity'),
          '<div class="wop"><input type="range" class="wop-range" data-widget-opacity min="20" max="100" step="5" value="' + opacity +
          '" aria-label="' + esc(t('wOpacity')) + '"><span class="wop-val" data-wopacity-val>' + opacity + '%</span></div>') +
      grp(L('行为', 'Behaviour'),
        row(t('wLock'), sw('toggle', 'widgetLocked', !!prefs.widgetLocked, t('wLock'))) +
        row(t('wTopmost'), sw('toggle', 'widgetTopmost', !!prefs.widgetTopmost, t('wTopmost'))) +
        row(L('位置', 'Position'),
          '<button type="button" class="btn" data-act="widgetReset">' + esc(L('回到默认位置', 'Reset position')) + '</button>' +
          msgHtml('widgetPos')) +
        row(t('wClick'), sw('toggle', 'widgetClickThrough', !!prefs.widgetClickThrough, t('wClick')),
          inert ? L('锁定与点穿同时开着：组件只显示，点不动。', 'Lock + click-through: the widget is display-only.') : '') +
        row(t('wAnim'), sw('toggle', 'widgetAnim', !!prefs.widgetAnim, t('wAnim')), '') +
        row(t('widgetFilter'), seg('widgetFilter', prefs.widgetFilter,
          [['all', t('filterAll')], ['featured', t('filterFeatured')]])) +
        row(t('displayMode'), seg('displayMode', prefs.displayMode,
          [['card', t('dispCard')], ['taskbar', t('dispTaskbar')], ['right', t('dispRight')]]))) +
      grp(L('角色', 'Pet'),
        row(t('pet'), petPicker()) +
        row(t('petImport'),
          '<button type="button" class="btn" data-act="petImport">' + esc(t('petImport')) + '</button>' +
          (RP.petImage() ? '<button type="button" class="btn" data-act="petClear">' + esc(t('petClear')) + '</button>' : '') +
          (RP.petImage() ? '<span class="mini">' + esc(RP.petImage().split(/[\\/]/).pop()) + '</span>' : '') +
          msgHtml('petImport'))) +
      '</section>';
  }

  /* ---------------- page 04 · alert ---------------- */

  function renderAlert() {
    var prefs = RP.prefs || {};
    var dndNow = RP.inDnd();
    var alertThresholdLabel = L('默认低电阈值', 'Default low threshold');
    return '<section class="sec" id="sec-alert">' +
      secHead('04', 'navAlert', 'ALERTS / F20') +
      grp(L('低电量', 'Low battery'),
        row(t('alertEnable'), sw('toggle', 'notifyEnabled', !!prefs.notifyEnabled, t('alertEnable'))) +
        row(alertThresholdLabel, seg('threshold', prefs.threshold,
          [[15, '15%'], [20, '20%'], [30, '30%']], 'mono', alertThresholdLabel)) +
        row(t('alertFull'), sw('toggle', 'fullAlert', !!prefs.fullAlert, t('alertFull'))) +
        row(L('开始充电时提醒', 'Notify when charging starts'),
          sw('toggle', 'chargeAlert', !!prefs.chargeAlert,
            L('开始充电时提醒', 'Notify when charging starts')))) +
      grp(L('免打扰', 'Quiet hours'),
        row(t('alertDnd'),
          '<div class="ctl-line">' +
          sw('toggle', 'dndEnabled', !!prefs.dndEnabled, t('alertDnd')) +
          '<input class="tinput" type="time" data-act="dndFrom" value="' + esc(prefs.dndFrom || '23:00') +
          '" aria-label="' + esc(t('alertDnd') + ' \u00b7 ' + t('from')) + '">' +
          '<span class="mini">' + esc(t('to')) + '</span>' +
          '<input class="tinput" type="time" data-act="dndTo" value="' + esc(prefs.dndTo || '08:00') +
          '" aria-label="' + esc(t('alertDnd') + ' \u00b7 ' + t('to')) + '">' +
          '</div>' +
          (dndNow ? '<span class="mini msg">' + esc(t('notifDnd')) + '</span>' : '') + msgHtml('dnd'))) +
      grp(L('场景', 'Context'),
        row(t('alertGame'), sw('toggle', 'gameDefer', !!prefs.gameDefer, t('alertGame')))) +
      '</section>';
  }

  /* ---------------- page 05 · read ---------------- */

  function providersHtml() {
    var map = {};
    var order = [];
    RP.visible().forEach(function (device) {
      var name = String(device.provider || '').split(' \u00b7 ')[0] || L('未识别', 'Unknown');
      if (map[name] == null) { map[name] = 0; order.push(name); }
      map[name] += 1;
    });
    if (!order.length) return '<span class="mini">' + esc(t('noDevices')) + '</span>';
    return order.map(function (name) {
      return '<div class="provrow"><span>' + esc(name) + '</span><b>' + map[name] + '</b></div>';
    }).join('');
  }

  function renderRead() {
    var prefs = RP.prefs || {};
    var unreadable = RP.visible().filter(function (device) { return isUnknown(device); });
    var failBlock = unreadable.length
      ? '<div class="note warn">' + esc(t('readFail', { n: unreadable.length })) +
        '<button type="button" class="link" data-act="wizard" style="margin-left:8px;background:none">' +
        esc(t('readFailCta')) + '</button></div>'
      : '';
    return '<section class="sec" id="sec-read">' +
      secHead('05', 'navRead', 'READING / F18') +
      grp(L('节奏', 'Cadence'),
        row(t('readInterval'), seg('refreshMin', prefs.refreshMin,
          [[1, '1 min'], [5, '5 min'], [15, '15 min'], [30, '30 min']], 'mono')) +
        row(t('readBoost'), sw('toggle', 'chargeBoost', !!prefs.chargeBoost, t('readBoost'))) +
        row(t('readSleep'), sw('toggle', 'sleepBackoff', !!prefs.sleepBackoff, t('readSleep')))) +
      grp(L('权限与手动', 'Permission'),
        row(t('readReadOnly'),
          '<div class="ctl-line">' + lockSw(t('readReadOnly'), t('readReadOnlyHint')) +
          '<span class="badge ver">' + esc(t('readOnlyBadge')) + '</span></div>') +
        row(t('readNow'),
          '<div class="ctl-line"><button type="button" class="btn" data-act="refresh">' + esc(t('refresh')) +
          '</button><span class="mini" data-slot="lastread">' + esc(lastReadText()) + '</span></div>' +
          msgHtml('refresh'))) +
      grp(L('读取器', 'Providers'),
        row(t('readProviders'), '<div style="width:100%;max-width:420px">' + providersHtml() + '</div>')) +
      failBlock +
      '</section>';
  }

  /* ---------------- page 06 · general ---------------- */

  function resetControl() {
    if (!ui.confirmReset) {
      return '<button type="button" class="btn red" data-act="resetAsk">' + esc(t('resetDefaults')) + '</button>' +
        msgHtml('reset');
    }
    return '<div class="ctl-line" style="width:100%"><span class="mini warn">' +
      esc(L('恢复默认会覆盖全部偏好（设备名、隐藏与固定状态不受影响）。确定？',
        'Reset replaces every preference (device names, hidden and pinned state are kept). Continue?')) + '</span></div>' +
      '<div class="ctl-line" style="margin-top:6px"><button type="button" class="btn red" data-act="resetConfirm">' +
      esc(t('resetDefaults')) + '</button><button type="button" class="btn" data-act="resetCancel">' +
      esc(L('取消', 'Cancel')) + '</button></div>';
  }

  function renderGeneral() {
    var prefs = RP.prefs || {};
    return '<section class="sec" id="sec-general">' +
      secHead('06', 'navGeneral', 'GENERAL / F22') +
      grp(L('语言', 'Language'),
        row(t('genLang'), seg('lang', RP.lang, [['zh', t('langZh')], ['en', t('langEn')]]))) +
      grp(L('启动', 'Startup'),
        row(t('genAutostart'), sw('toggle', 'autostart', !!prefs.autostart, t('genAutostart'))) +
        row(t('genStartMin'), sw('toggle', 'startMin', !!prefs.startMin, t('genStartMin'))) +
        row(t('genSingle'), '<div class="ctl-line">' + lockSw(t('genSingle'), t('genSingleHint')) + '</div>')) +
      grp(L('更新', 'Updates'),
        row(L('启动时检查更新', 'Check for updates on launch'),
          sw('toggle', 'updateCheckOnLaunch', !!prefs.updateCheckOnLaunch, L('启动时检查更新', 'Check for updates on launch')),
          L('每次打开 VOV 在后台查一次 GitHub 发行版；只有检查与下载会联网，不发送任何设备数据。',
            'One quiet GitHub request per launch; only the check and the download use the network, and no device data is sent.'))) +
      grp(L('交互', 'Interaction'),
        row(t('genCtrlK'), sw('toggle', 'ctrlK', !!prefs.ctrlK, t('genCtrlK'))) +
        row(t('genReduce'), sw('toggle', 'reduceMotion', !!prefs.reduceMotion, t('genReduce')))) +
      grp(L('危险区', 'Destructive'),
        row(t('resetDefaults'), resetControl())) +
      '</section>';
  }

  /* ---------------- page 07 · stats ---------------- */

  function peakDevice() {
    var best = null;
    RP.visible().forEach(function (device) {
      if (!device.drain || isUnknown(device)) return;
      if (!best || device.drain > best.drain) best = device;
    });
    return best;
  }

  /* The empty state is a progress report. The curve starts when the second
     daily record exists, so saying "1 of 2 days" is the honest distance left
     instead of a bare "not enough data" that never changes. */
  function statsProgress(device) {
    var days = device ? Math.max(0, Math.min(2, device.historyDays || 0)) : 0;
    var pct = Math.round(days / 2 * 100);
    var label = L('已记录 ' + days + ' / 2 天 · 曲线从第二天开始',
      days + ' / 2 days recorded · the curve starts on the second day');
    return '<b>' + esc(t('statsEmpty')) + '</b>' +
      '<span>' + esc(t('statsEmptyHint')) + '</span>' +
      '<div class="statprog" role="img" aria-label="' + esc(label) + '"><i style="width:' + pct + '%"></i></div>' +
      '<span class="statprog-t">' + esc(label) + '</span>';
  }
  /* Wired-only devices have no battery, so the daily-level curve has nothing
     to measure. Say that once instead of showing a 0/2-days collection bar that
     would never advance. */
  function statsWired() {
    return '<div class="statwired"><b><span aria-hidden="true">\u221e</span> ' + esc(L('有线供电', 'Wired power')) + '</b>' +
      '<span>' + esc(L('这台设备由线缆持续供电，没有电池可测，因此没有电量曲线。',
        'This device is powered by its cable and has no battery to measure, so there is no level curve.')) + '</span></div>';
  }

  function renderStats() {
    var list = RP.visible();
    if (!ui.statsDev || !RP.byId(ui.statsDev)) {
      var first = RP.pinned()[0] || list[0] || null;
      ui.statsDev = first ? first.id : null;
    }
    var device = RP.byId(ui.statsDev);
    if (device && device.hidden) {
      device = RP.visible()[0] || null;
      ui.statsDev = device ? device.id : null;
    }
    var need = ui.statsRange === 7 ? 7 : 14;
    var slots = device ? RP.historySlots(device, need) : [];
    var recorded = slots.filter(function (slot) { return slot.recorded; });
    var empty = !device || !recorded.length;

    var body;
    if (device && RP.stateOf(device) === 'wired') {
      body = '<div class="statsempty">' + statsWired() + '</div>';
    } else if (empty) {
      body = '<div class="statsempty">' + statsProgress(device) + '</div>';
    } else {
      var sum = 0;
      var low = 100;
      var high = 0;
      recorded.forEach(function (slot) {
        sum += slot.value;
        if (slot.min != null) low = Math.min(low, slot.min);
        if (slot.max != null) high = Math.max(high, slot.max);
      });
      var avg = Math.round(sum / recorded.length);
      var perDay = device.drain ? (device.drain * 24) : null;
      var standby = RP.standby(device);
      var totalSamples = recorded.reduce(function (n, slot) { return n + (slot.samples || 0); }, 0);
      var sampleText = totalSamples > 0 ? L(' · 共 ' + totalSamples + ' 次读数', ' · ' + totalSamples + ' readings') : '';
      var threshold = RP.getPref('threshold') || 20;
      body = '<div class="chartbox" role="img" aria-label="' + esc(t('statsCurve') + ' ' + need + ' \u00d7 ' + avg + '%') + '">' +
        RP.statsSvg(slots, threshold) + '</div>' +
        '<div class="chart-x" aria-hidden="true">' + slots.map(function (slot) {
          var label = slot.today ? L('今天', 'TODAY') : ((need === 7 || slot.age % 2 === 0) ? slot.label : '');
          return '<span>' + esc(label) + '</span>';
        }).join('') + '</div>' +
        (recorded.length < need || (totalSamples > 0 && totalSamples < recorded.length * 3)
          ? '<p class="note">' + esc(L('已记录 ' + recorded.length + ' / ' + need + ' 天' + sampleText +
            '；空白表示那天没有读数，休眠或关机期间不补点',
            recorded.length + ' / ' + need + ' days' + sampleText +
            '; a gap means no reading (sleep or power-off adds no point)')) + '</p>'
          : '') +
        '<div class="stat-grid four">' +
        '<div class="fact"><em>' + esc(t('statsCurve')) + '</em><b>' + avg + '%' +
          (high > low ? ' <span class="mini">' + low + '\u2013' + high + '%</span>' : '') + '</b></div>' +
        '<div class="fact"><em>' + esc(L('使用耗电', 'Active drain')) + '</em><b>' +
          esc(perDay ? t('statsPerDay', { n: perDay.toFixed(1) }) : '\u2014') +
          '<br><span class="mini standby" data-standby title="' + esc(standby.title) + '">' +
          esc(standby.text) + '</span>' +
          '</b></div>' +
        '<div class="fact"><em>' + esc(t('statsLeft')) + '</em><b class="sm">' +
          esc(RP.remainShort(device) || '\u2014') + '</b></div>' +
        '<div class="fact" title="' + esc(L('范围内真正记录了读数的天数', 'Days with real readings inside the range')) + '"><em>' +
          esc(L('已记录', 'Recorded')) + '</em><b>' + recorded.length + ' / ' + need + '</b></div>' +
        '</div>';
    }

    var deviceOptions = list.slice(0, 5).map(function (item) {
      return [item.id, RP.nameOf(item)];
    });

    return '<section class="sec" id="sec-stats">' +
      secHead('07', 'navStats', 'HISTORY / F23') +

      grp(L('范围', 'Range'),
        row(t('statsRange'), seg('statsRange', ui.statsRange, [[7, t('days7')], [14, t('days14')]])) +
        row(t('devices'), deviceOptions.length
          ? seg('statsDev', ui.statsDev, deviceOptions, 'names', t('devices'))
          : '<span class="mini">' + esc(t('noDevices')) + '</span>')) +
      '<div class="grp">' + body + '</div>' +
      '<div class="grp">' + history48Block(device) + '</div>' +
      '</section>';
  }

  /* ---------------- page 08 · about ---------------- */

  function metricText(value, unit, digits) {
    if (value == null || !isFinite(value)) return '\u2014';
    return value.toFixed(digits) + unit;
  }

  function renderAbout() {
    var metrics = ui.metrics || {};
    var version = (RP.app && RP.app.version) ? RP.app.version : (metrics.version || '\u2014');
    var log = RP.log || [];
    var recent = log.slice(0, 20);
    var logHtml = recent.length
      ? recent.map(function (entry) {
        return '<div><b>' + esc(RP.time(entry.t)) + '</b><span>' +
          esc(RP.lang === 'en' ? (entry.en || entry.zh) : entry.zh) + '</span></div>';
      }).join('')
      : '<div><b>\u2014</b><span>' + esc(t('logEmpty')) + '</span></div>';

    return '<section class="sec" id="sec-about">' +
      secHead('08', 'navAbout', 'ABOUT / F24') +

      '<div class="stat-grid four" style="margin-top:14px">' +
      '<div class="fact"><em>' + esc(t('aboutVersion')) + '</em><b>' + esc(version) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutSize')) + '</em><b>' + esc(metricText(metrics.exeMb > 0 ? metrics.exeMb : null, ' MB', 1)) + '</b></div>' +
      '<div class="fact"><em>' + esc(L('内存', 'Memory')) + ' \u00b7 ' + esc(L('主进程 / 整树', 'main / tree')) + '</em><b>' +
        esc(metricText(metrics.memMb, ' MB', 1) + ' / ' + metricText(metrics.memTreeMb, ' MB', 0)) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutCpu')) + '</em><b>' + esc(metricText(metrics.cpuPct, '%', 2)) + '</b></div>' +
      '</div>' +
      (ui.metricsError
        ? '<div class="note warn">' + esc(L('进程指标读取失败：', 'Process metrics failed: ')) + esc(ui.metricsError) +
          ' <button type="button" class="link" data-act="metrics" style="background:none">' + esc(L('重试', 'Retry')) + '</button></div>'
        : '') +
      grp(L('承诺', 'Promise'),
        row(t('aboutNet'),
          '<div class="ctl-line"><b style="font:600 12px/1 var(--mono);color:var(--green)">' + esc(t('aboutNetVal')) +
          '</b></div>') +
        row(t('promiseTitle'), '<span class="badge ver">' + esc(t('promiseAudit')) + '</span>') +
        row(t('privacyTitle'), '<span class="mini">' + esc(t('privacyNoNet')) + ' \u00b7 0</span>')) +
      grp(L('版本', 'Version'),
        row(L('检查更新', 'Check for updates'),
          '<div class="ctl-line"><button type="button" class="btn" data-act="checkUpdate">' + esc(t('aboutCheck')) +
          '</button>' +
          (ui.update && ui.update.state === 'available'
            ? '<button type="button" class="btn solid" data-act="updateApply">' + esc(L('下载并安装', 'Download and install')) +
              '</button>' : '') +
          updateSlot() + '</div>')) +
      '</section>';
  }

  /* ---------------- render ---------------- */

  function markRail() {
    Array.prototype.forEach.call(rail.querySelectorAll('button'), function (button) {
      var on = button.getAttribute('data-v') === ui.section;
      button.classList.toggle('on', on);
      button.setAttribute('aria-current', on ? 'true' : 'false');
    });
  }

  function renderRail() {
    rail.innerHTML = PAGES.map(function (page) {
      var on = page.id === ui.section;
      return '<button type="button" data-act="goto" data-v="' + page.id + '" class="' + (on ? 'on' : '') +
        '" aria-current="' + (on ? 'true' : 'false') + '" aria-label="' + esc(page.no + ' ' + t(page.key)) +
        '"><b>' + page.no + '</b><span>' + esc(t(page.key)) + '</span></button>';
    }).join('');
  }

  function focusKey() {
    var active = document.activeElement;
    if (!active || !active.getAttribute) return null;
    var lowId = active.getAttribute('data-low-input');
    if (lowId != null) return '[data-low-input="' + lowId.replace(/"/g, '\\"') + '"]';
    // A reordered row keeps the keyboard on itself, so Alt+↓ can be pressed twice.
    var row = active.getAttribute('data-devrow');
    if (row) return '[data-devrow="' + row.replace(/"/g, '\\"') + '"]';
    var act = active.getAttribute('data-act');
    if (!act) return null;
    var value = active.getAttribute('data-v');
    if (value == null) return '[data-act="' + act + '"]';
    return '[data-act="' + act + '"][data-v="' + value.replace(/"/g, '\\"') + '"]';
  }

  function render() {
    var lang = RP.lang || 'zh';
    document.documentElement.lang = lang;
    document.body.classList.toggle('reduce', !!RP.getPref('reduceMotion'));

    brandName.textContent = t('appName');
    closeLabel.textContent = L('关闭', 'Close');
    if (minLabel) minLabel.textContent = L('最小化', 'Minimize');
    kbMove.textContent = L('切换控件', 'Move between controls');
    kbClose.textContent = L('关闭设置', 'Close settings');
    kbCommit.textContent = L('提交改名', 'Commit rename');

    Array.prototype.forEach.call(document.querySelectorAll('.lang button'), function (button) {
      var on = button.getAttribute('data-v') === lang;
      button.classList.toggle('on', on);
      button.setAttribute('aria-pressed', on ? 'true' : 'false');
    });

    var scroll = doc.scrollTop;
    var focus = focusKey();
    renderRail();
    doc.innerHTML =
      renderDevices() +
      renderLook() +
      renderWidget() +
      renderAlert() +
      renderRead() +
      renderGeneral() +
      renderStats() +
      renderAbout();
    ensureAlertActions();
    doc.scrollTop = scroll;
    paintLive();
    paintCards();
    renderWizard();

    if (focus) {
      var next = doc.querySelector(focus) || document.querySelector(focus);
      if (next && next.focus) {
        try { next.focus({ preventScroll: true }); } catch (error) { next.focus(); }
      }
    }
    if (ui.renaming) {
      var input = doc.querySelector('[data-rename="' + ui.renaming + '"]');
      if (input) {
        input.focus();
        var end = input.value.length;
        try { input.setSelectionRange(end, end); } catch (error) { /* ignore */ }
      }
    }
  }

  function renderBootError(error) {
    ui.bootError = errText(error);
    if (!doc) return;
    doc.innerHTML = '<section class="sec">' +
      '<div class="sech"><span class="no">!</span><h2>' + esc(L('设置', 'Settings')) + '</h2>' +
      '<span class="en">BOOT / ERROR</span></div>' +
      '<div class="note warn">' + esc(L('设置页拿不到数据：', 'Settings could not load its data: ')) +
      esc(ui.bootError) + '</div>' +
      '<div class="note">' + esc(L('请通过 VOV 外壳打开（window.RP 不可用时本页只显示这条原因）。',
        'Open this page through the VOV shell (without window.RP the page only shows this reason).')) + '</div>' +
      '</section>';
  }

  /* ---------------- actions ---------------- */

  function scrollToSection(id) {
    var section = document.getElementById('sec-' + id);
    if (!section) return;
    ui.section = id;
    ui.navLock = id;
    ui.navLockUntil = Date.now() + 900;
    markRail();
    RP.settingsPage(id);
    if (id === 'about') loadMetrics();
    var instant = !!RP.getPref('reduceMotion');
    try {
      doc.scrollTo({ top: Math.max(0, section.offsetTop - 2), behavior: instant ? 'auto' : 'smooth' });
    } catch (error) {
      doc.scrollTop = Math.max(0, section.offsetTop - 2);
    }
  }

  var rescanClearTimer = 0;
  function scheduleRescanClear() {
    if (rescanClearTimer) clearTimeout(rescanClearTimer);
    rescanClearTimer = setTimeout(function () {
      rescanClearTimer = 0;
      setMsg('rescan', '', '');
      render();
    }, 3000);
  }
  function doRescan() {
    setMsg('rescan', t('scanRunning', { n: 0 }), '');
    render();
    wizScanOnce().then(function () {
      var found = (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0;
      setMsg('rescan', found ? t('wizScanFound', { n: found }) : t('wizScanNone'), found ? 'ok' : 'warn');
      render();
      scheduleRescanClear();
    }).catch(function (error) {
      setMsg('rescan', t('wizScanFail', { reason: errText(error) }), 'err', 'rescan');
      render();
      scheduleRescanClear();
    });
  }

  function doRefresh() {
    setMsg('refresh', L('正在读取…', 'Reading…'), '');
    render();
    RP.refresh().then(function () {
      setMsg('refresh', L('已读取。', 'Read complete.'), '');
      render();
    }).catch(function (error) {
      setMsg('refresh', errText(error), 'err', 'refresh');
      render();
    });
  }

  function doReset() {
    RP.resetPrefs().then(function () {
      ui.confirmReset = false;
      setMsg('reset', '', '');
      pushToast({ kind: 'info', title: t('saved'), body: t('resetDefaults') });
      render();
    }).catch(function (error) {
      ui.confirmReset = false;
      setMsg('reset', L('恢复默认失败：', 'Reset failed: ') + errText(error), 'err');
      render();
    });
  }

  /* ---------------- update ----------------
     One state machine, driven by Rust: idle / checking / latest / available /
     downloading / installing / failed. The page never invents a verdict — it
     renders the status the shell reports and shows the real byte count while a
     download runs. */

  function mbText(bytes) {
    var value = Number(bytes) || 0;
    if (value < 1024 * 1024) return Math.round(value / 1024) + ' KB';
    return (value / (1024 * 1024)).toFixed(1) + ' MB';
  }

  function updateText() {
    var s = ui.update;
    if (!s) return null;
    var current = s.current || '';
    var latest = s.latest || '';
    if (s.state === 'checking') {
      return { text: L('正在检查 GitHub 上的最新发行版…', 'Checking the latest release on GitHub…'), kind: '' };
    }
    if (s.state === 'latest') {
      return { text: L('已是最新（当前 ' + current + '）', 'Up to date (current ' + current + ')'), kind: 'ok' };
    }
    if (s.state === 'available') {
      return { text: L('发现新版本 ' + latest + '（当前 ' + current + '）',
        'Version ' + latest + ' is out (current ' + current + ')'), kind: 'ok' };
    }
    if (s.state === 'downloading') {
      var size = Number(s.sizeBytes) || 0;
      var done = Number(s.downloadedBytes) || 0;
      var pct = size > 0 ? Math.min(100, Math.floor(done / size * 100)) : null;
      return {
        text: L('正在下载 ' + mbText(done) + (size ? ' / ' + mbText(size) : '') + (pct == null ? '' : '（' + pct + '%）'),
          'Downloading ' + mbText(done) + (size ? ' / ' + mbText(size) : '') + (pct == null ? '' : ' (' + pct + '%)')),
        kind: ''
      };
    }
    if (s.state === 'installing') {
      return { text: L('正在安装，VOV 会自动重新打开。', 'Installing; VOV restarts itself.'), kind: '' };
    }
    if (s.state === 'failed') {
      return { text: L('失败：' + (s.error || ''), 'Failed: ' + (s.error || '')), kind: 'err' };
    }
    if (s.checkedAt) {
      return { text: L('上次检查 ' + RP.time(s.checkedAt), 'Last checked ' + RP.time(s.checkedAt)), kind: '' };
    }
    return null;
  }

  function updateSlot() {
    var state = updateText();
    if (!state) return '<span class="mini msg" data-slot="update"></span>';
    return '<span class="mini msg ' + esc(state.kind) + '" data-slot="update">' + esc(state.text) + '</span>';
  }

  function applyUpdate(status) {
    var previous = ui.update ? ui.update.state : '';
    ui.update = status || null;
    // While bytes are moving, patch the one line instead of rebuilding the page
    // four times a second (a rebuild would also drop the focus ring).
    if (previous === 'downloading' && ui.update && ui.update.state === 'downloading' && ui.section === 'about') {
      var node = doc.querySelector('[data-slot="update"]');
      var next = updateText();
      if (node && next) {
        node.className = 'mini msg ' + next.kind;
        node.textContent = next.text;
        return;
      }
    }
    render();
  }

  function doCheckUpdate() {
    var busy = ui.update && (ui.update.state === 'checking' || ui.update.state === 'downloading' || ui.update.state === 'installing');
    if (busy) return;
    RP.updateCheck(false).then(applyUpdate).catch(function (error) {
      applyUpdate({ state: 'failed', current: (RP.app && RP.app.version) || '', error: errText(error), checkedAt: Date.now() });
    });
  }

  function doUpdateApply() {
    var busy = ui.update && (ui.update.state === 'checking' || ui.update.state === 'downloading' || ui.update.state === 'installing');
    if (busy) return;
    RP.updateApply().then(applyUpdate).catch(function (error) {
      applyUpdate({ state: 'failed', current: (RP.app && RP.app.version) || '', error: errText(error), checkedAt: Date.now() });
    });
  }

  function loadMetrics() {
    if (ui.metricsBusy) return;
    ui.metricsBusy = true;
    RP.appMetrics().then(function (metrics) {
      ui.metricsBusy = false;
      ui.metrics = metrics || null;
      ui.metricsError = null;
      render();
      /* The first answer can still include the burst that opened this settings
         window. One refresh after that burst leaves the rolling window turns
         the displayed idle CPU into the real idle value. */
      if (!ui.metricsSettled) {
        ui.metricsSettled = true;
        window.setTimeout(loadMetrics, 1800);
      }
    }).catch(function (error) {
      ui.metricsBusy = false;
      ui.metricsError = errText(error);
      render();
    });
  }

  function commitRename(input) {
    var id = input.getAttribute('data-rename');
    if (!id || ui.renaming !== id) return;
    var name = String(input.value || '').trim();
    if (!id) return;
    if (!name) {
      setMsg('rename:' + id, L('名字不能为空', 'Name cannot be empty'), 'err');
      render();
      return;
    }
    var device = RP.byId(id);
    if (device && RP.nameOf(device) === name) {
      ui.renaming = null;
      render();
      return;
    }
    RP.rename(id, name).then(function () {
      ui.renaming = null;
      setMsg('rename:' + id, '', '');
      render();
    }).catch(function (error) {
      setMsg('rename:' + id, L('改名失败：', 'Rename failed: ') + errText(error), 'err');
      render();
    });
  }

  function onAction(act, value) {
    var prefs = RP.prefs || {};
    switch (act) {
      case 'goto':
        scrollToSection(value);
        break;
      case 'lang':
        if (value !== 'zh' && value !== 'en') break;
        RP.setLang(value).catch(function (error) { toastFail(error); });
        break;
      case 'close':
        RP.hideSettings().catch(function (error) { toastFail(error); });
        break;
      case 'minimize':
        RP.minimizeSettings().catch(function (error) { toastFail(error); });
        break;
      case 'toggle':
        written(value, !prefs[value]);
        break;
      case 'trayForm':
        written('trayForm', value);
        break;
      case 'surfaces':
        written('surfaces', value);
        break;
      case 'ringStyle':
        written('ringStyle', value);
        break;
      case 'widgetForm':
        written('widgetForm', value);
        break;
      case 'widgetSize':
        written('widgetSize', value);
        break;
      case 'widgetFilter':
        written('widgetFilter', value);
        break;
      case 'displayMode':
        written('displayMode', value);
        break;
      case 'displayTarget':
        written('displayTarget', value);
        break;
      case 'widgetReset': {
        var reset = RP.resetWidgetPosition();
        if (reset && reset.catch) reset.catch(function (error) { toastFail(error); });
        setMsg('widgetPos', L('已回到默认位置', 'Back at the default corner'), 'ok');
        break;
      }
      case 'widgetToggle': {
        var next = !RP.widgetVisible;
        var call = next ? RP.showWidget() : RP.hideWidget();
        if (call && call.catch) call.catch(function (error) { toastFail(error); });
        break;
      }
      case 'threshold':
        written('threshold', parseInt(value, 10));
        break;
      case 'refreshMin':
        written('refreshMin', parseInt(value, 10));
        break;
      case 'devSurf': {
        var parts = String(value).split(':');
        var target = RP.byId(parts[0]);
        var surface = parts[1];
        if (!target || (surface !== 'tray' && surface !== 'chip' && surface !== 'widget')) break;
        var currently = surface === 'tray' ? target.trayShow !== false
          : surface === 'chip' ? target.chipShow !== false
          : target.widgetShow !== false;
        RP.setDeviceSurface(parts[0], surface, !currently).catch(function (error) { toastFail(error); });
        break;
      }
      case 'pet':
        written('pet', value);
        break;
      case 'skin':
        if (value === prefs.skin) break;
        RP.setPref('skin', value).catch(function (error) { toastFail(error); });
        break;
      case 'pin': {
        var pinTarget = RP.byId(value);
        RP.pin(value, !(pinTarget && pinTarget.pinned)).catch(function (error) { toastFail(error); });
        break;
      }
      case 'hide':
        RP.hide(value, true).catch(function (error) { toastFail(error); });
        break;
      case 'unhide':
        RP.hide(value, false).catch(function (error) { toastFail(error); });
        break;
      case 'forget':
        if (ui.renaming === value) ui.renaming = null;
        RP.forget(value).catch(function (error) { toastFail(error); });
        break;
      case 'rename':
        ui.renaming = value;
        render();
        break;
      case 'wizard':
        openWizard(value);
        break;
      case 'adapt-ai':
        RP.showAdapt();
        break;
      case 'adapt-hub':
        if (window.VOVHelp && VOVHelp.adaptHub) VOVHelp.adaptHub.open();
        else RP.showAdapt();
        break;
      case 'wizClose':
        closeWizard();
        break;
      case 'wizNext':
        wizMove(1);
        break;
      case 'wizBack':
        wizMove(-1);
        break;
      case 'wizDev':
        wizPickDevice(value);
        break;
      case 'wizProbe':
        wizPickProbe(value);
        break;
      case 'wizPath':
        wizPickPath(value);
        break;
      case 'wizScan':
        wizDoScan();
        break;
      case 'wizParse':
        wizParse();
        break;
      case 'wizCopy':
        wizCopy();
        break;
      case 'wizFinish':
        wizApply();
        break;
      case 'petImport':
        setMsg('petImport', L('打开文件选择…', 'Opening the picker…'), '');
        render();
        RP.pickPetImage().then(function () {
          setMsg('petImport', L('已换上新图片（PNG/GIF/WebP/JPEG，≤4 MB）', 'New image in place (PNG/GIF/WebP/JPEG, ≤4 MB)'), 'ok');
          render();
        }).catch(function (error) {
          var text = String((error && error.message) || error);
          setMsg('petImport', text.indexOf('cancelled') >= 0
            ? L('已取消选择', 'Picker cancelled')
            : L('导入失败：', 'Import failed: ') + text, 'warn');
          render();
        });
        break;
      case 'petClear':
        RP.clearPetImage().then(function () {
          setMsg('petImport', L('已移除自定义图片', 'Custom image removed'), 'ok');
          render();
        }).catch(function (error) { toastFail(error); });
        break;
      case 'msgretry':
        if (value === 'rescan') doRescan();
        else if (value === 'refresh') doRefresh();
        break;
      case 'rescan':
        doRescan();
        break;
      case 'refresh':
        doRefresh();
        break;
      case 'resetAsk':
        ui.confirmReset = true;
        render();
        break;
      case 'resetCancel':
        ui.confirmReset = false;
        render();
        break;
      case 'resetConfirm':
        doReset();
        break;
      case 'checkUpdate':
        doCheckUpdate();
        break;
      case 'updateApply':
        doUpdateApply();
        break;
      case 'metrics':
        loadMetrics();
        break;
      case 'statsRange':
        ui.statsRange = parseInt(value, 10) === 14 ? 14 : 7;
        render();
        break;
      case 'statsDev':
        ui.statsDev = value;
        HIST.id = null; HIST.points = null; HIST.error = ''; HIST.loading = false; HIST.seq += 1;
        render();
        break;
      case 'lowSave':
        lowSave(value);
        break;
      case 'lowClear':
        lowClear(value);
        break;
      case 'alertSnooze':
        alertAction(value, 'snooze');
        break;
      case 'alertMute':
        alertAction(value, 'mute');
        break;
      case 'alertClear':
        alertAction(value, 'clear');
        break;
      case 'alertToggle':
        alertToggle(value);
        break;
      case 'historyRefresh':
        if (ui.statsDev) loadHistory48(ui.statsDev, true);
        render();
        break;
      default:
        break;
    }
  }

  /* ---------------- adapt wizard ----------------
     Three real steps. Every value comes from the shell: RP.scan enumerates the
     hardware, RP.wizardParseCapture decodes a pasted report, RP.wizardFinish
     writes the device row, RP.wizardSet stores the step. A missing command or a
     failed call is reported as a failure and the wizard stays where it is --
     no invented device, no invented percentage, no fake success. */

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
      node.hidden = true;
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

  /* The estimate follows the documented rule shared by the three skins (a
     12-hour reference runtime). It is stored as trust = estimated and is
     labelled as an estimate everywhere, never as a real reading. */
  function wizEstPct(hours) {
    return Math.max(1, Math.min(96, Math.round(hours / 12 * 100)));
  }

  function wizProbe() {
    var list = (WIZ.scan && WIZ.scan.devices) || [];
    for (var i = 0; i < list.length; i++) {
      if (list[i].id === WIZ.probeId) return list[i];
    }
    return null;
  }

  function wizName() {
    if (WIZ.deviceId) {
      var device = RP.byId(WIZ.deviceId);
      if (device) return RP.nameOf(device);
    }
    var probe = wizProbe();
    if (probe) return String(probe.product || probe.id || '');
    return '';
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
    /* store.rs keeps hours inside 0..=168, the wizard accepts 1..=200: a value
       above 168 stays in this session instead of being rejected outright. */
    if (WIZ.hoursOk && WIZ.hours > 0 && WIZ.hours <= 168) body.hours = WIZ.hours;
    if (patch) Object.keys(patch).forEach(function (key) { body[key] = patch[key]; });
    return RP.wizardSet(body);
  }

/* A modal dialog must own the tab order: while it is open the page behind it
     is inert, so Tab walks the wizard controls only. Esc still closes the
     settings window through the document handler. */
  function wizInert(on) {
    ['.top', '.wrap', '.foot'].forEach(function (selector) {
      var node = document.querySelector(selector);
      if (node) node.inert = !!on;
    });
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
      var unreadable = RP.visible().filter(function (device) { return isUnknown(device); });
      var first = unreadable[0] || RP.visible()[0] || RP.devices[0] || null;
      WIZ.deviceId = first ? first.id : null;
    }
    renderWizard();
    wizFocus('[data-f="wz:scan"]');
  }

  function closeWizard() {
    WIZ.open = false;
    renderWizard();
    if (doc && doc.focus) {
      try { doc.focus({ preventScroll: true }); } catch (error) { doc.focus(); }
    }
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
      /* The device table can change under the scan (a receiver just plugged in),
         so the local state is re-read before the list is drawn. */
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
    wizPersist({ deviceId: id }).catch(function () { /* the step still works unsaved */ });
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
    wizPersist({ path: path }).catch(function () { /* the step still works unsaved */ });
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
      message.className = 'wzmsg' + (WIZ.hoursOk ? '' : ' err');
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
    copyText(wizPromptText()).then(function () {
      WIZ.copied = true;
      pushToast({ kind: 'info', title: t('wizCopyPrompt'), body: t('saved') });
      renderWizard();
      wizFocus('[data-act="wizCopy"]');
    }).catch(function (error) {
      WIZ.error = L('复制失败：', 'Copy failed: ') + errText(error);
      renderWizard();
    });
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
    var payload = {
      deviceId: WIZ.deviceId || null,
      probeId: WIZ.probeId || null,
      battery: reading.battery,
      hours: WIZ.hoursOk ? WIZ.hours : 0,
      path: WIZ.path
    };
    Promise.resolve(RP.wizardFinish(payload)).then(function () {
      WIZ.busy = false;
      WIZ.applied = true;
      WIZ.step = 1;
      WIZ.capture = null;
      WIZ.captureText = '';
      WIZ.captureMsg = '';
      WIZ.captureKind = '';
      WIZ.error = '';
      renderWizard();
      pushToast({ kind: 'info', title: t('wizApplied'), body: wizName() });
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
    return '<div class="wzsteps">' + items.map(function (item) {
      var on = WIZ.step === item[0];
      var done = WIZ.step > item[0];
      return '<div class="' + (on ? 'on' : done ? 'done' : '') + '"><b>' +
        (done ? '\u2713' : String(item[0])) + '</b>' + esc(t(item[1])) + '</div>';
    }).join('') + '</div>';
  }

  function wizDeviceRow(device) {
    var on = WIZ.deviceId === device.id && !WIZ.probeId;
    var brand = brandOf(device);
    var pct = pctOf(device);
    var meta = [RP.typeLabel(device), device.provider || '', pct === '\u2014' ? L('读不到', 'no reading') : (pct === '\u221e' ? pct : pct + '%')];
    return '<button type="button" class="wzpick' + (on ? ' on' : '') + '" data-act="wizDev" data-v="' + esc(device.id) +
      '" data-f="wz:dev:' + esc(device.id) + '" aria-pressed="' + on + '">' +
      '<span class="lg" style="--bc:' + esc(brand.color) + '">' + RP.brandMark(device.brand, 15) + '</span>' +
      '<span class="wztx"><b>' + esc(RP.nameOf(device)) +
      (device.hidden ? ' <em class="wzflag">' + esc(L('已隐藏', 'hidden')) + '</em>' : '') + '</b>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span></span>' +
      '<em class="wztrust">' + esc(t(wizTrustKey(device.trust))) + '</em></button>';
  }

  function wizProbeRow(probe) {
    var on = WIZ.probeId === probe.id;
    var unsupported = probe.protocol === 'unsupported';
    var known = probe.knownDeviceId ? RP.byId(probe.knownDeviceId) : null;
    var meta = [wizProtoText(probe.protocol)];
    if (probe.vidpid) meta.push(probe.vidpid);
    if (probe.battery != null) meta.push(Math.round(probe.battery) + '%');
    if (known) meta.push(L('设备表里已有', 'already in the device list'));
    return '<button type="button" class="wzpick probe' + (on ? ' on' : '') + '" data-act="wizProbe" data-v="' + esc(probe.id) +
      '" data-f="wz:probe:' + esc(probe.id) + '" aria-pressed="' + on + '"' +
      (unsupported ? ' disabled aria-disabled="true"' : '') + '>' +
      '<span class="lg plain">' + RP.brandMark(String(probe.brand || '').toLowerCase(), 15) + '</span>' +
      '<span class="wztx"><b>' + esc(probe.product || probe.id) + '</b>' +
      '<span>' + esc(meta.filter(function (value) { return value && value !== '\u2014'; }).join(' \u00b7 ')) + '</span>' +
      (probe.note ? '<span class="wznote">' + esc(probe.note) + '</span>' : '') + '</span>' +
      '<em class="wztrust">' + esc(unsupported ? L('不支持', 'Unsupported') : wizProtoText(probe.protocol)) + '</em></button>';
  }

  function wizScanStatus() {
    if (WIZ.scanning) {
      return '<span class="wzmsg" role="status">' + esc(t('scanRunning', {
        n: (WIZ.scan && WIZ.scan.devices) ? WIZ.scan.devices.length : 0
      })) + '</span>';
    }
    if (WIZ.scanError) {
      return '<span class="wzmsg err" role="status">' + esc(t('wizScanFail', { reason: WIZ.scanError })) + '</span>';
    }
    if (!WIZ.scan) return '';
    var found = (WIZ.scan.devices || []).length;
    var out = '<span class="wzmsg' + (found ? '' : ' warn') + '" role="status">' +
      esc(found ? t('wizScanFound', { n: found }) : t('wizScanNone')) + '</span>';
    if (WIZ.scan.errors && WIZ.scan.errors.length) {
      out += '<span class="wzmsg warn">' + esc(WIZ.scan.errors.join(' \u00b7 ')) + '</span>';
    }
    return out;
  }

  function wizStepOne() {
    var probes = (WIZ.scan && WIZ.scan.devices) || [];
    var rows = RP.devices.map(wizDeviceRow).join('');
    if (!RP.devices.length) rows = '<div class="wzempty">' + esc(t('noDevicesHint')) + '</div>';
    var detected = probes.length
      ? probes.map(wizProbeRow).join('')
      : (WIZ.scan ? '<div class="wzempty">' + esc(t('wizScanNone')) + '</div>' : '');
    return '<div class="wzlist">' + rows +
      '<div class="wzgrp"><span>' + esc(t('wizDetected')) + '</span><em>' + esc(t('wizProto')) + '</em></div>' +
      detected +
      '<div class="wzscanrow">' +
      '<button type="button" class="btn" data-act="wizScan" data-f="wz:scan"' + (WIZ.scanning ? ' disabled' : '') + '>' +
      esc(WIZ.scanning ? t('scanRunning', { n: probes.length }) : t('rescan')) + '</button>' +
      wizScanStatus() + '</div>' +
      '<p class="wzsub">' + esc(t('addDeviceHint')) + '</p>' +
      '</div>';
  }

  function wizStepTwo() {
    var paths = [
      ['estimate', t('wizPathEstimate'), t('wizPathEstimateSub'), false],
      ['capture', t('wizPathCapture'), t('wizPathCaptureSub'), true],
      ['ai', t('wizPathAi'), t('wizPathAiSub'), false]
    ];
    var head = '<div class="wzpaths">' + paths.map(function (item) {
      var on = WIZ.path === item[0];
      return '<button type="button" class="wzpath' + (on ? ' on' : '') + '" data-act="wizPath" data-v="' + item[0] +
        '" data-f="wz:path:' + item[0] + '" aria-pressed="' + on + '">' +
        '<span><b>' + esc(item[1]) + '</b><span>' + esc(item[2]) + '</span></span>' +
        (item[3] ? '<span class="rec">' + esc(t('wizRecommended')) + '</span>' : '<span></span>') +
        '</button>';
    }).join('') + '</div>';

    var body = '';
    if (WIZ.path === 'estimate') {
      body = '<div class="wzbox"><p>' + esc(t('wizEstimateBody')) + '</p>' +
        '<label class="wzlab" for="wzHours">' + esc(t('wizHours')) + '</label>' +
        '<div class="wzline"><input id="wzHours" class="wzin" type="number" min="1" max="200" step="1" value="' +
        esc(WIZ.hoursOk ? WIZ.hours : '') + '" data-act="wizHours" data-f="wz:hours" aria-label="' + esc(t('wizHours')) +
        '" aria-describedby="wzHoursErr">' +
        '<span class="wzprev" data-wz="preview">' + (WIZ.hoursOk ? '\u2248 ' + wizEstPct(WIZ.hours) + '%' : '\u2014') + '</span></div>' +
        '<span class="wzmsg' + (WIZ.hoursOk ? '' : ' err') + '" id="wzHoursErr" data-wz="hourserr" role="status">' +
        (WIZ.hoursOk ? '' : esc(t('wizHoursRange'))) + '</span></div>';
    } else if (WIZ.path === 'capture') {
      body = '<div class="wzbox"><p>' + esc(t('wizCaptureBody')) + '</p>' +
        '<textarea class="wzin wzta" rows="3" data-act="wizReport" data-f="wz:report" placeholder="0x02 06 00 54 ..." aria-label="' +
        esc(L('HID 报文', 'HID report')) + '">' + esc(WIZ.captureText) + '</textarea>' +
        '<div class="wzline"><button type="button" class="btn" data-act="wizParse" data-f="wz:parse"' +
        (WIZ.parsing ? ' disabled' : '') + '>' + esc(WIZ.parsing ? L('解析中…', 'Parsing…') : L('解析', 'Parse')) + '</button>' +
        '<span class="wzmsg' + (WIZ.captureKind ? ' ' + WIZ.captureKind : '') + '" role="status">' + esc(WIZ.captureMsg) + '</span></div>' +
        (WIZ.capture && WIZ.capture.example && WIZ.captureKind === 'err'
          ? '<pre class="wzex" aria-label="' + esc(L('示例报文', 'Example report')) + '">' + esc(WIZ.capture.example) + '</pre>'
          : '') +
        '</div>';
    } else if (WIZ.path === 'ai') {
      body = '<div class="wzbox"><p>' + esc(t('wizAiBody')) + '</p>' +
        '<textarea class="wzin wzta wzmono" rows="5" readonly data-act="wizPrompt" data-f="wz:prompt" aria-label="' +
        esc(t('wizCopyPrompt')) + '">' + esc(wizPromptText()) + '</textarea>' +
        '<div class="wzline"><button type="button" class="btn" data-act="wizCopy" data-f="wz:copy">' + esc(t('wizCopyPrompt')) + '</button>' +
        '<span class="wzmsg ok" role="status">' + esc(WIZ.copied ? t('saved') : '') + '</span></div></div>';
    } else {
      // Nothing picked yet: the cards above already say what to do, so an empty
      // box would only add a stray label (the copy lives in the header).
      body = '';
    }
    return head + body;
  }

  function wizStepThree() {
    var reading = wizReading();
    var out = '<div class="wzbox"><p class="wzh">' + esc(t('wizVerify')) + '</p>';
    if (reading) {
      out += '<div class="wzdone"><b>' + reading.battery + '<i>%</i></b>' +
        '<span>' + esc(t('wizTrust', { t: t(wizTrustKey(reading.trust)) })) + '</span></div>';
    } else {
      out += '<p class="wzmsg warn" role="status">' + esc(t('wizVerifyFail')) + '</p>';
    }
    out += '<p class="wzsub">' + esc(t('trustHint')) + ' \u00b7 ' + esc(t('wizDoneBody')) + '</p></div>';
    return out;
  }

  function wizMarkup() {
    var body = WIZ.step === 1 ? wizStepOne() : WIZ.step === 2 ? wizStepTwo() : wizStepThree();
    var sel = WIZ.deviceId ? RP.byId(WIZ.deviceId) : null;
    var who = '<span class="wzwho">' + (sel ? '<i class="wzb">' + RP.brandMark(sel.brand, 12) + '</i>' : '') +
      esc(wizName() || t('wizPick')) + '</span>';
    var footer = '<div class="wzfoot">' + who + '<span class="wzsp"></span>' +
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
    return '<div class="wz" role="dialog" aria-modal="true" aria-label="' + esc(t('wizTitle')) + '">' +
      '<div class="wzhd"><div><h3>' + esc(t('wizTitle')) + '</h3></div>' +
      '<button type="button" class="wzx" data-act="wizClose" data-f="wz:x" aria-label="' + esc(t('close')) + '">\u2715</button></div>' +
      wizSteps() +
      '<div class="wzsave"><i></i>' + esc(t('wizSaved', { n: WIZ.step, p: wizSavedPath() })) + '</div>' +
      (WIZ.applied ? '<div class="wzapplied" role="status">' + esc(t('wizApplied')) + '</div>' : '') +
      (WIZ.error ? '<div class="wzerr" role="status">' + esc(WIZ.error) + '</div>' : '') +
      '<div class="wzbody">' + body + '</div>' + footer + '</div>';
  }

  function renderWizard() {
    var root = wizRoot();
    root.hidden = !WIZ.open;
    root.className = 'vovwiz' + (WIZ.open ? ' on' : '');
    wizInert(WIZ.open);
    if (!WIZ.open) {
      root.innerHTML = '';
      return;
    }
    var scrolled = 0;
    var body = root.querySelector('.wzbody');
    if (body) scrolled = body.scrollTop;
    root.innerHTML = wizMarkup();
    body = root.querySelector('.wzbody');
    if (body) body.scrollTop = scrolled;
  }

  /* ---------------- events ---------------- */

  document.addEventListener('click', function (event) {
    // The click that closes a row drag is not a button press — and only a click
    // that lands in a row can be that click, so buttons elsewhere stay live.
    if (Date.now() < DRAG.until && event.target.closest && event.target.closest('[data-devrow]')) {
      DRAG.until = 0;
      return;
    }
    var target = event.target && event.target.closest ? event.target.closest('[data-act]') : null;
    if (!target) return;
    if (target.disabled) return;
    onAction(target.getAttribute('data-act'), target.getAttribute('data-v'));
  });

  document.addEventListener('change', function (event) {
    var target = event.target;
    if (!target || !target.getAttribute) return;
    var act = target.getAttribute('data-act');
    if (target.hasAttribute('data-widget-opacity')) {
      var opacity = Math.max(20, Math.min(100, parseInt(target.value, 10) || 72));
      var out = target.parentNode && target.parentNode.querySelector('[data-wopacity-val]');
      if (out) out.textContent = opacity + '%';
      written('widgetOpacity', opacity);
      return;
    }
    if (act === 'wizHours') {
      wizCommitHours(target);
      return;
    }
    if (act === 'wizReport') {
      WIZ.captureText = target.value;
      return;
    }
    if (act === 'dndFrom' || act === 'dndTo') {
      var value = String(target.value || '');
      if (!/^\d{2}:\d{2}$/.test(value)) {
        setMsg('dnd', L('时间格式必须是 HH:MM', 'Time must be HH:MM'), 'err');
        render();
        return;
      }
      setMsg('dnd', '', '');
      written(act === 'dndFrom' ? 'dndFrom' : 'dndTo', value);
      return;
    }
    if (target.getAttribute('data-rename')) commitRename(target);
  });

  document.addEventListener('input', function (event) {
    var target = event.target;
    if (!target || !target.getAttribute) return;
    if (target.hasAttribute('data-low-input')) {
      var lowId = target.getAttribute('data-low-input');
      LOW.draft[lowId] = target.value;
      delete LOW.msg[lowId];
      return;
    }
    if (target.hasAttribute('data-widget-opacity')) {
      var live = Math.max(20, Math.min(100, parseInt(target.value, 10) || 72));
      var label = target.parentNode && target.parentNode.querySelector('[data-wopacity-val]');
      if (label) label.textContent = live + '%';
      return;
    }
    if (target.getAttribute('data-act') === 'wizHours') {
      wizSetHours(target);
      return;
    }
    if (target.getAttribute('data-act') === 'wizReport') {
      WIZ.captureText = target.value;
    }
  });

  document.addEventListener('keydown', function (event) {
    if (event.key === 'Enter' && event.target && event.target.getAttribute && event.target.getAttribute('data-low-input') != null) {
      event.preventDefault();
      lowSave(event.target.getAttribute('data-low-input'));
      return;
    }
    if (event.key === 'Escape') {
      if (ui.renaming) {
        event.preventDefault();
        ui.renaming = null;
        render();
        return;
      }
      if (ui.confirmReset) {
        event.preventDefault();
        ui.confirmReset = false;
        render();
        return;
      }
      RP.hideSettings().catch(function () { /* shell already closing */ });
      return;
    }
    if (event.key === 'Enter' && event.target && event.target.getAttribute && event.target.getAttribute('data-rename')) {
      event.preventDefault();
      commitRename(event.target);
    }
  });

  var resizeTick = false;
  window.addEventListener('resize', function () {
    if (resizeTick) return;
    resizeTick = true;
    window.requestAnimationFrame(function () {
      resizeTick = false;
      paintLive();
      syncWidgetCards();
    });
  });

  // The parked form cards are position:fixed, so they follow the document by
  // hand — synchronously with the scroll, not on the next frame.
  doc.addEventListener('scroll', function () { syncWidgetCards(); }, { passive: true });

  var ticking = false;
  doc.addEventListener('scroll', function () {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(function () {
      ticking = false;
      /* A nav click keeps its item lit while the smooth scroll is still moving. */
      if (ui.navLock && Date.now() < ui.navLockUntil) return;
      ui.navLock = '';
      var max = doc.scrollHeight - doc.clientHeight;
      var current = PAGES[0].id;
      if (max > 0 && doc.scrollTop >= max - 2) {
        /* The last section is shorter than the pane: its top never reaches the
           scroll line, so the bottom of the scroll IS the last section. */
        current = PAGES[PAGES.length - 1].id;
      } else {
        var top = doc.scrollTop + 90;
        PAGES.forEach(function (page) {
          var section = document.getElementById('sec-' + page.id);
          if (section && section.offsetTop <= top) current = page.id;
        });
      }
      if (current === ui.section) return;
      ui.section = current;
      markRail();
      RP.settingsPage(current);
      if (current === 'about') loadMetrics();
    });
  }, { passive: true });

  /* ---------------- boot ---------------- */

  function boot() {
    RP.bootMark('void-boot');
    render();
    RP.bootMark('void-render');
    /* First paint, so a skin swap has a number for "the owner can see it". */
    window.requestAnimationFrame(function () { RP.bootMark('void-paint'); });
    RP.settingsPage(ui.section);
    RP.on(function () { render(); });
    /* The shell's rolling CPU sample makes this answer in milliseconds, so the
       About values are fetched at boot and are already real when reached. */
    loadMetrics();
    // Update status survives a page switch and a window reopen, so it is read
    // from the shell instead of being kept in this page only.
    RP.updateState().then(applyUpdate).catch(function () { /* no status yet */ });
    RP.onUpdate(function (event) { applyUpdate(event && event.payload); });
    // Verification deep link: ?page=widget opens the document at that section.
    var deep = /[?&]page=([a-z]+)/.exec(window.location.search || '');
    if (deep) window.setTimeout(function () { scrollToSection(deep[1]); }, 80);
    // The band preview uses the real band width once Rust answers; until then
    // (or on failure) bandHtml draws the same real devices at its fallback width.
    // The fallback is never stored as the measured ui.bandMetrics.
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
    // A clock that never moves is the opposite of a live preview.
    window.setInterval(function () {
      var clock = document.querySelector('[data-clock]');
      if (clock) clock.textContent = RP.time();
    }, 30000);
  }

  if (RP && RP.ready && typeof RP.ready.then === 'function') {
    RP.ready.then(boot).catch(renderBootError);
  } else {
    renderBootError(new Error('E_TAURI: window.RP is unavailable'));
  }
})();
