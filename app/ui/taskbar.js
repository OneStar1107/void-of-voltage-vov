/* VOV · taskbar band · native transparent overlay, system theme, 1..6 + +N */
(function () {
  'use strict';

  var band = document.getElementById('band');
  var items = document.getElementById('items');
  var tauri = window.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;
  var metrics = null;
  var queryForm = new URLSearchParams(window.location.search).get('form');
  var querySide = new URLSearchParams(window.location.search).get('side') || 'left';
  var queryAlign = new URLSearchParams(window.location.search).get('align') || 'left';

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value); }
  function rawPct(device) {
    var value = Number(device && device.battery);
    if (!isFinite(value)) return null;
    return Math.max(0, Math.min(100, value));
  }
  function pctText(device) {
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '%';
  }
  function numHtml(device) {
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '<u>%</u>';
  }
  function stateLabel(device) { return t(RP.stateKey(device)); }
  function mark(device) {
    var state = RP.stateOf(device);
    if (state === 'charging') {
      return '<span class="tb-mk chg" aria-hidden="true"><svg viewBox="0 0 24 24" fill="currentColor"><path d="M13.4 2 5 13.2h4.9L8.6 22 19 10.4h-5.2L13.4 2Z"/></svg></span>';
    }
    if (state === 'full') return '<span class="tb-mk full" aria-hidden="true">✓</span>';
    if (state === 'asleep') return '<span class="tb-mk" aria-hidden="true">·</span>';
    if (state === 'unknown') return '<span class="tb-mk q" aria-hidden="true">?</span>';
    return '<span class="tb-mk" aria-hidden="true"></span>';
  }
  function titleFor(device) {
    var parts = [RP.nameOf(device), pctText(device), stateLabel(device)];
    var remaining = RP.remaining(device);
    if (remaining) parts.push(remaining);
    return parts.join(' · ');
  }
  function attrs(device, kind, extra) {
    var state = RP.stateOf(device);
    return ' type="button" class="tb-item ' + kind +
      (state === 'low' ? ' low' : '') +
      (state === 'asleep' ? ' asleep' : '') +
      (extra ? ' ' + extra : '') +
      '" data-open="1" data-id="' + esc(device.id) + '" title="' + esc(titleFor(device)) + '"';
  }

  function chip(device) {
    var p = rawPct(device);
    var underline = 12 + (p == null ? 0 : p * 0.14);
    var typeMark = window.typeMark ? window.typeMark(device.type, 22) : '';
    return '<button' + attrs(device, 'tb-chip') + '>' +
      (typeMark ? '<span class="tb-wm" aria-hidden="true">' + typeMark + '</span>' : '') +
      '<span class="tb-brand"><span class="tb-mark">' + RP.brandMark(device.brand, 14) + '</span><span class="tb-state">' + mark(device) + '</span></span>' +
      '<span class="tb-num">' + numHtml(device) + '</span>' +
      '<span class="tb-ul" style="width:' + underline.toFixed(0) + 'px"></span>' +
      '</button>';
  }
  function capsule(device) {
    var p = rawPct(device);
    return '<button' + attrs(device, 'tb-capsule') + '>' +
      '<span class="tb-fill" style="width:' + (p == null ? 0 : p) + '%"></span>' +
      '<span class="tb-mark">' + RP.brandMark(device.brand, 12) + '</span>' +
      '<span class="tb-num">' + numHtml(device) + '</span>' + mark(device) +
      '</button>';
  }
  function ringSvg(device) {
    var p = rawPct(device);
    var unknown = p == null;
    var radius = 9.2;
    var circumference = 2 * Math.PI * radius;
    var length = unknown ? 0 : circumference * p / 100;
    return '<svg viewBox="0 0 24 24" aria-hidden="true">' +
      '<circle cx="12" cy="12" r="' + radius + '" fill="none" stroke="currentColor" stroke-opacity=".16" stroke-width="2.6"/>' +
      (unknown ? '' : '<circle cx="12" cy="12" r="' + radius + '" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-dasharray="' + length.toFixed(1) + ' ' + circumference.toFixed(1) + '" transform="rotate(-90 12 12)"/>') +
      '</svg>';
  }
  function ring(device) {
    return '<button' + attrs(device, 'tb-ring') + '>' + ringSvg(device) +
      '<span class="tb-num">' + numHtml(device) + '</span></button>';
  }
  function dialSvg(device) {
    var p = rawPct(device);
    var unknown = p == null;
    var count = 12;
    var start = -120;
    var sweep = 240;
    var center = 13;
    var out = '<svg viewBox="0 0 26 26" aria-hidden="true">';
    for (var i = 0; i < count; i++) {
      var angle = (start + sweep * i / count) * Math.PI / 180;
      var major = count === 12 ? (i % 3 === 0) : (i % 5 === 0);
      var inner = major ? 8.4 : 9.6;
      var outer = 11.1;
      var x1 = (center + inner * Math.cos(angle)).toFixed(2);
      var y1 = (center + inner * Math.sin(angle)).toFixed(2);
      var x2 = (center + outer * Math.cos(angle)).toFixed(2);
      var y2 = (center + outer * Math.sin(angle)).toFixed(2);
      out += '<line x1="' + x1 + '" y1="' + y1 + '" x2="' + x2 + '" y2="' + y2 +
        '" stroke="currentColor" stroke-opacity="' + (major ? '.6' : '.25') +
        '" stroke-width="' + (major ? '1.1' : '.65') + '"/>';
    }
    out += '</svg>';
    return out;
  }
  function dial(device) {
    var p = rawPct(device);
    var unknown = p == null;
    var angle = -120 + 240 * p / 100;
    return '<button' + attrs(device, 'tb-dial') + '>' + dialSvg(device) +
      (unknown ? '' : '<span class="tb-needle" style="transform:rotate(' + angle.toFixed(1) + 'deg)"></span>') +
      '<span class="tb-num">' + numHtml(device) + '</span></button>';
  }
  function item(device, form) {
    if (form === 'capsule') return capsule(device);
    if (form === 'ring') return ring(device);
    if (form === 'dial') return dial(device);
    return chip(device);
  }

  function maxSlots(form, count) {
    if (!count) return 0;
    var slot = { chip: 46, capsule: 56, ring: 24, dial: 26 }[form] || 46;
    if (querySide === 'left' && form === 'chip') slot = 45;
    var available = window.__vovTaskbarWidth || (metrics && metrics.available ? metrics.available : 544);
    available = Math.max(80, available - 8);
    var limit = querySide === 'right' ? Math.min(3, count) : count;
    for (var n = limit; n >= 1; n--) {
      var extra = count - n;
      var gap = querySide === 'left' ? 3 : 8;
      var total = 8 + n * slot + Math.max(0, n - 1) * gap + (extra > 0 ? 8 + 28 : 0);
      if (total <= available) return n;
    }
    return 1;
  }

  function loadMetrics() {
    if (!invoke) return Promise.resolve();
    return invoke('vov_taskbar_metrics').then(function (next) {
      metrics = next || null;
      document.body.dataset.theme = metrics && metrics.theme === 'dark' ? 'dark' : 'light';
    }).catch(function () {
      document.body.dataset.theme = 'light';
    });
  }

  function render() {
    if (!RP || !RP.prefs) return;
    var form = queryForm || RP.getPref('trayForm');
    if (['chip', 'capsule', 'ring', 'dial'].indexOf(form) === -1) form = 'chip';
    document.body.dataset.form = form;
    document.body.dataset.side = querySide;
    document.body.dataset.align = queryAlign;

    // Per-device membership: a device the user switched off for the taskbar is
    // not in the band even though it is still visible everywhere else.
    var list = RP.visible().filter(function (device) {
      return device.chipShow !== false;
    }).sort(function (a, b) {
      if (!!a.pinned !== !!b.pinned) return a.pinned ? -1 : 1;
      return 0;
    });
    var max = maxSlots(form, list.length);
    var shown = list.slice(0, max);
    var extra = list.length - shown.length;
    var html = shown.map(function (device) { return item(device, form); }).join('');
    if (extra > 0) {
      html += '<button type="button" class="tb-item tb-more" data-open="1" title="' + esc(t('all')) + '">+' + Math.min(99, extra) + '</button>';
    }
    if (!list.length) {
      html = '<button type="button" class="tb-item tb-empty" data-open="1">' + esc(t('noDevices')) + '<i>+</i></button>';
    }
    items.innerHTML = html;
    band.setAttribute('aria-label', t('taskbar') + ' · ' + t('devicesN').replace('{n}', String(list.length)));
    reportHits();
  }

  function reportHits() {
    if (!invoke) return;
    var rects = [];
    Array.prototype.forEach.call(items.querySelectorAll('.tb-item[data-id]'), function (el) {
      if (!el.dataset.id) return;
      var rect = el.getBoundingClientRect();
      rects.push({ id: el.dataset.id, x: rect.left, y: rect.top, w: rect.width, h: rect.height });
    });
    invoke('vov_taskbar_hits', { hits: rects }).catch(function () {});
  }

  function openPanel(deviceId) {
    if (RP && RP.showPanel) RP.showPanel(deviceId || null).catch(function () {});
  }

  items.addEventListener('click', function (event) {
    var target = event.target && event.target.closest ? event.target.closest('[data-open]') : null;
    if (!target) return;
    event.preventDefault();
    event.stopPropagation();
    openPanel(target.getAttribute('data-id'));
  });

  window.addEventListener('vov-taskbar-bounds', function () { render(); });
  if (tauri && tauri.event && tauri.event.listen) {
    // The Windows mode can flip while the app runs; re-ink without a restart.
    tauri.event.listen('vov://theme', function (event) {
      document.body.dataset.theme = event.payload === 'dark' ? 'dark' : 'light';
      loadMetrics().then(render);
    });
    tauri.event.listen('vov://taskbar-align', function (event) {
      queryAlign = event.payload === 'center' || event.payload === 'right' ? event.payload : 'left';
      document.body.dataset.align = queryAlign;
      render();
    });
  }

  RP.ready.then(function () {
    return loadMetrics().then(function () {
      render();
      RP.on(render);
    });
  }).catch(function (error) {
    console.warn('taskbar init failed', error);
  });
})();
