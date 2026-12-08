/* VOV · taskbar band · four forms, current skin, pinned-first 1..6 + +N */
(function () {
  'use strict';

  var band = document.getElementById('band');
  var items = document.getElementById('items');
  var tauri = window.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;
  var listen = tauri && tauri.event && tauri.event.listen;
  var skin = 'void';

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
      return '<span class="tb-mk" aria-hidden="true"><svg viewBox="0 0 24 24" fill="currentColor"><path d="M13.4 2 5 13.2h4.9L8.6 22 19 10.4h-5.2L13.4 2Z"/></svg></span>';
    }
    if (state === 'full') return '<span class="tb-mk" aria-hidden="true">✓</span>';
    if (state === 'asleep') return '<span class="tb-mk" aria-hidden="true">·</span>';
    if (state === 'unknown') return '<span class="tb-mk" aria-hidden="true">?</span>';
    return '';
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
      '" data-open="1" title="' + esc(titleFor(device)) + '"';
  }

  function chip(device) {
    var p = rawPct(device);
    var underline = 12 + (p == null ? 0 : p * 0.14);
    return '<button' + attrs(device, 'tb-chip') + '>' +
      '<span class="tb-mark">' + RP.brandMark(device.brand, 14) + '</span>' +
      '<span class="tb-num">' + numHtml(device) + mark(device) + '</span>' +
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
    var count = skin === 'aurora' ? 60 : 12;
    var start = skin === 'aurora' ? -90 : -120;
    var sweep = skin === 'aurora' ? 360 : 240;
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
    var angle = skin === 'aurora' ? (-90 + 360 * p / 100) : (-120 + 240 * p / 100);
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

  function fit() {
    if (!invoke) return;
    window.requestAnimationFrame(function () {
      var width = Math.ceil(band.getBoundingClientRect().width) + 2;
      invoke('vov_taskbar_fit', { width: width }).catch(function () {});
    });
  }

  function render() {
    if (!RP || !RP.prefs) return;
    document.body.dataset.skin = skin;
    var form = RP.getPref('trayForm');
    if (['chip', 'capsule', 'ring', 'dial'].indexOf(form) === -1) form = 'chip';
    document.body.dataset.form = form;

    var list = RP.visible().slice().sort(function (a, b) {
      if (!!a.pinned !== !!b.pinned) return a.pinned ? -1 : 1;
      return 0;
    });
    var max = RP.MAX_TASKBAR || 6;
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
    fit();
  }

  function openPanel() {
    if (RP && RP.showPanel) RP.showPanel().catch(function () {});
  }

  items.addEventListener('click', function (event) {
    var target = event.target && event.target.closest ? event.target.closest('[data-open]') : null;
    if (!target) return;
    event.preventDefault();
    event.stopPropagation();
    openPanel();
  });

  function applySkin(next) {
    if (next !== 'void' && next !== 'aurora' && next !== 'porcelain') return;
    if (skin === next) return;
    skin = next;
    render();
  }

  RP.ready.then(function () {
    render();
    RP.on(render);
    if (invoke) {
      invoke('vov_panel_skin').then(applySkin).catch(function () {});
    }
    if (listen) {
      listen('vov://skin', function (event) { applySkin(event.payload); }).catch(function () {});
    }
  }).catch(function (error) {
    console.warn('taskbar init failed', error);
  });
})();
