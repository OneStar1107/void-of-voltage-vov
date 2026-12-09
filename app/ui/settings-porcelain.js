/* ==========================================================================
   VOV · SETTINGS · 09 PORCELAIN (M4) — eight pages, one printed document.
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
  var NUMKEYS = { threshold: 1, refreshMin: 1, panelOpacity: 1 };

  /* milestone notice, always spelled out on the row that carries the badge */
  var MDESC = {
    M3: ['双屏未实机验证', 'dual display never verified on hardware'],
    M5: ['保存后于 M5 生效', 'saved now, takes effect in M5'],
    M6: ['保存后于 M6 生效', 'saved now, takes effect in M6'],
    M7: ['保存后于 M7 生效', 'saved now, takes effect in M7']
  };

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
    metrics: null, metricsState: 0, resetArmed: false, focusKey: null, cur: 'devices',
    bandTheme: 'dark', bandWidth: 543, bandSide: 'left'
  };
  var MSG = {};
  var ruleSeen = {};

  /* ---------------- helpers ---------------- */
  function L(zh, en) { return RP.lang === 'en' ? en : zh; }
  function T(k, v) { return RP.t(k, v); }
  function esc(s) { return RP.escape(s); }
  function get(k) { return (RP.prefs || {})[k]; }
  function on(k) { return !!get(k); }
  function firstDev() { return RP.pinned()[0] || RP.visible()[0] || null; }
  function devById(id) { return RP.byId(id); }
  function errText(e) {
    var m = e && e.message ? e.message : String(e == null ? '' : e);
    m = m.replace(/^Error:\s*/, '').replace(/\s+/g, ' ').trim();
    return m || L('未知原因', 'unknown reason');
  }
  function mdesc(m) {
    var pair = MDESC[m] || MDESC.M5;
    return pair[0] + ' · ' + pair[1];
  }
  function msgSlot(key) {
    var item = MSG[key];
    return '<span class="msg' + (item && item.kind ? ' ' + item.kind : '') + '" data-msg="' + key + '" role="status">' +
      (item ? esc(item.text) : '') + '</span>';
  }
  function setMsg(key, text, kind) {
    MSG[key] = text ? { text: text, kind: kind || '' } : null;
    var nodes = document.querySelectorAll('[data-msg="' + key + '"]');
    for (var i = 0; i < nodes.length; i++) {
      nodes[i].textContent = text || '';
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
  function ms(m) {
    return '<span class="ms" data-m="' + m + '" aria-hidden="true">' + m + '</span>';
  }
  function lab(key, opts) {
    opts = opts || {};
    var vars = opts.vars || null;
    if (opts.count !== undefined && opts.count !== null) vars = { n: opts.count };
    var h = '<span>' + esc(vars ? T(key, vars) : T(key)) + '</span>';
    if (opts.m) h += ms(opts.m);
    if (opts.hint) h += '<i>' + esc(T(opts.hint)) + '</i>';
    else if (opts.hintText) h += '<i>' + esc(opts.hintText) + '</i>';
    return h;
  }
  function cl(labelHtml, controlHtml, opts) {
    opts = opts || {};
    var d = '';
    if (opts.m) d = ' title="' + esc(mdesc(opts.m)) + '" aria-description="' + esc(mdesc(opts.m)) + '"';
    else if (opts.desc) d = ' title="' + esc(opts.desc) + '" aria-description="' + esc(opts.desc) + '"';
    return '<div class="cl"' + d + '><div class="cl-l">' + labelHtml + '</div>' +
      '<div class="cl-r' + (opts.wide ? ' wide' : '') + '">' + controlHtml + (opts.msg ? msgSlot(opts.msg) : '') + '</div></div>';
  }
  function sw(key, label, m) {
    var state = on(key);
    return '<span class="ckwrap"><button type="button" class="ck' + (state ? ' on' : '') + '" role="switch" aria-checked="' +
      (state ? 'true' : 'false') + '" aria-label="' + esc(label) + '" data-act="toggle" data-v="' + key +
      '" data-k="t:' + key + '"' + (m ? ' title="' + esc(mdesc(m)) + '"' : '') + '>' + (state ? '✓' : '') + '</button>' +
      '<span aria-hidden="true">' + esc(state ? T('on') : T('off')) + '</span></span>';
  }
  function lockSw(label, m) {
    return '<span class="ckwrap"><button type="button" class="ck on" role="switch" aria-checked="true" aria-disabled="true" aria-label="' +
      esc(label) + '"' + (m ? ' title="' + esc(mdesc(m)) + '"' : '') + '>✓</button>' +
      '<span aria-hidden="true">' + esc(T('on')) + '</span></span>';
  }
  function seg(key, value, options, label, m) {
    var body = options.map(function (o) {
      var hit = String(value) === String(o[0]);
      return '<button type="button" data-act="seg" data-k="s:' + key + '" data-v="' + esc(o[0]) + '" aria-pressed="' +
        (hit ? 'true' : 'false') + '" class="' + (hit ? 'on' : '') + '">' + esc(o[1]) + '</button>';
    }).join('');
    return '<div class="nums" role="group" aria-label="' + esc(label) + '"' + (m ? ' title="' + esc(mdesc(m)) + '"' : '') + '>' + body + '</div>';
  }
  function button(act, value, text, cls, m) {
    return '<button type="button" class="btn ' + (cls || '') + '" data-act="' + act + '"' +
      (value === null || value === undefined ? '' : ' data-v="' + esc(value) + '"') +
      (m ? ' title="' + esc(mdesc(m)) + '"' : '') + '>' + esc(text) + '</button>';
  }
  function mini(text) { return '<span class="mini">' + esc(text) + '</span>'; }
  function brandMark(dev, size) {
    return '<span class="bmark-w">' + RP.brandMark((dev && dev.brand) || 'unknown', size || 13) + '</span>';
  }
  function pctCell(dev) {
    var p = RP.fmtPct(dev);
    return p === '\u2014' ? '\u2014' : p + '<u>%</u>';
  }
  function boltMark(dev) {
    if (RP.stateOf(dev) !== 'charging') return '';
    return '<span class="mk-bolt" aria-hidden="true"><svg viewBox="5.2 2 13 20" fill="currentColor" aria-hidden="true"><path d="M13.6 2 5.2 13.4h5.1L8.9 22l8.6-11.4h-5.2L13.6 2Z"/></svg></span>';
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
      s += '<line x1="' + p1[0].toFixed(2) + '" y1="' + p1[1].toFixed(2) + '" x2="' + p2[0].toFixed(2) + '" y2="' + p2[1].toFixed(2) +
        '" stroke="' + (maj ? '#3A3A37' : '#ADADA6') + '" stroke-width="' + (maj ? 1.7 : 1.15) + '" stroke-linecap="butt"/>';
    }
    s += '<circle cx="15" cy="15" r="0.85" fill="currentColor"/>';
    return s + '</svg>';
  }
  function bandItem(dev, form) {
    var s = RP.stateOf(dev), low = s === 'low', p = dev.battery == null ? 0 : dev.battery;
    form = form || get('trayForm') || 'chip';
    var mk = s === 'full' ? '<span class="mk">✓</span>' : s === 'asleep' ? '<span class="mk">·</span>' : s === 'unknown' ? '<span class="mk">–</span>' : '';
    var cls = (low ? ' low' : '') + (s === 'asleep' ? ' asleep' : '');
    if (form === 'capsule') {
      return '<span class="b-caps' + cls + '">' + brandMark(dev, 12) + '<b>' + RP.fmtPct(dev) + boltMark(dev) + '</b>' +
        '<span class="cb"><i style="width:' + p + '%"></i></span>' + mk + '</span>';
    }
    if (form === 'ring') {
      return '<span class="b-ring' + cls + '">' + ringSVG(p, get('ringStyle') === 'segmented') +
        '<span class="brc"><b>' + RP.fmtPct(dev) + '</b>' + (dev.battery == null ? '' : '<u>%</u>') + '</span></span>';
    }
    if (form === 'dial') {
      var nd = (-120 + 240 * p / 100).toFixed(1);
      return '<span class="b-dial' + cls + '">' + dialSVG() +
        '<span class="nd" style="--deg:' + nd + 'deg;transform:rotate(' + nd + 'deg)"></span>' +
        '<span class="bdc"><b>' + RP.fmtPct(dev) + '</b>' + (dev.battery == null ? '' : '<u>%</u>') + '</span></span>';
    }
    return '<span class="b-chip' + cls + '">' + brandMark(dev, 13) +
      '<span class="bnw"><b class="bn">' + RP.fmtPct(dev) + (dev.battery == null ? '' : '<u>%</u>') + boltMark(dev) + mk + '</b>' +
      '<span class="bu" style="width:' + (12 + p * 0.14).toFixed(0) + 'px"></span></span></span>';
  }
  function scopeDevs() {
    var list = RP.visible();
    if (get('widgetFilter') === 'featured') list = list.filter(function (d) { return d.pinned; });
    return list;
  }
  function widgetCard(form, dev) {
    dev = dev || scopeDevs()[0] || null;
    if (!dev) {
      return '<div class="wcard"><span class="tape"></span><div class="wk"><span>' + esc(T('appName')) + '</span></div>' +
        '<div class="wn">' + esc(T('noDevices')) + '</div></div>';
    }
    var b = RP.brandOf(dev), p = dev.battery == null ? 0 : dev.battery, s = RP.stateOf(dev), low = s === 'low';
    var tape = '--tape:' + b.color + '33';
    var head = '<span class="tape"></span><div class="wk"><span>' + esc(T(WFORM[form] || 'wMulti')) + '</span><span>' + esc(b.abbr) + '</span></div>';
    var name = esc(RP.nameOf(dev));
    var host = get('pairedName') ? RP.hostOf(dev) : '';
    var hostLine = host ? '<div class="whost">' + esc(host) + '</div>' : '';
    if (form === 'ring') {
      var ring = get('ringStyle') === 'segmented'
        ? '<div class="wring seg"><svg class="wrsvg" viewBox="0 0 100 100" aria-hidden="true">' + segArcSet(50, 43.75, 9.7, p, low ? '#E4442F' : '#141414') + '</svg><span class="wi">' + RP.fmtPct(dev) + '<u>%</u></span></div>'
        : '<div class="wring" style="background:conic-gradient(' + (low ? '#E4442F' : '#141414') + ' 0 ' + (p * 3.6) + 'deg,#E6E6E2 ' + (p * 3.6) + 'deg 360deg)"><span class="wi">' + RP.fmtPct(dev) + '<u>%</u></span></div>';
      return '<div class="wcard' + (low ? ' low' : '') + '" style="' + tape + '">' + head + ring + '<div class="wn">' + name + '</div>' + hostLine + '</div>';
    }
    if (form === 'squircle') {
      return '<div class="wcard' + (low ? ' low' : '') + '" style="' + tape + '">' + head + '<div class="wsqu">' + RP.fmtPct(dev) + '</div>' +
        '<div class="wn">' + name + '</div>' + hostLine + '</div>';
    }
    if (form === 'capsule') {
      return '<div class="wcard' + (low ? ' low' : '') + '" style="' + tape + '">' + head +
        '<div class="wcap"><span class="bc">' + esc(b.abbr) + '</span><b>' + RP.fmtPct(dev) + boltMark(dev) + '</b>' +
        '<span class="cb"><i style="width:' + p + '%"></i></span></div><div class="wn">' + name + '</div>' + hostLine + '</div>';
    }
    if (form === 'battery') {
      return '<div class="wcard' + (low ? ' low' : '') + '" style="' + tape + '">' + head +
        '<div class="wbatt"><span class="shell' + (low ? ' low' : '') + '"><i style="width:' + p + '%"></i></span><b>' + RP.fmtPct(dev) + '</b></div>' +
        '<div class="wn">' + name + '</div>' + hostLine + '</div>';
    }
    if (form === 'digits') {
      return '<div class="wcard' + (low ? ' low' : '') + '" style="' + tape + '">' + head +
        '<div class="wdig">' + RP.fmtPct(dev) + '<u>%</u></div><div class="wn">' + name + ' · ' + esc(RP.typeLabel(dev)) + '</div>' + hostLine + '</div>';
    }
    var list = scopeDevs().slice(0, 4);
    return '<div class="wcard" style="' + tape + '">' + head +
      (list.length ? list.map(function (d) {
        return '<div class="wl' + (RP.stateOf(d) === 'low' ? ' low' : '') + '"><span>' + esc(RP.nameOf(d)) + '</span><i></i><b>' +
          RP.fmtPct(d) + boltMark(d) + '</b></div>';
      }).join('') : '<div class="wn">' + esc(T('noDevices')) + '</div>') +
      '<div class="wn">' + (list[0] ? esc(RP.remainText(list[0]) || '') : '') + '</div>' + hostLine + '</div>';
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

  /* ---------------- 01 devices ---------------- */
  function ledgerRow(dev, isHidden) {
    var s = RP.stateOf(dev), low = s === 'low', ren = ui.renaming === dev.id;
    var cls = 'l-row' + (low ? ' low' : '') + (s === 'asleep' ? ' asleep' : '') + (s === 'unknown' ? ' unk' : '');
    var nameHtml = ren
      ? '<input class="nmin" id="renameInput" type="text" value="' + esc(ui.renameDraft) + '" maxlength="32" data-k="r:' + dev.id +
        '" data-rename="' + dev.id + '" aria-label="' + esc(T('devRename')) + '" autocomplete="off" spellcheck="false">'
      : '<button type="button" class="nm" data-act="rename" data-v="' + dev.id + '" data-k="n:' + dev.id + '" title="' + esc(T('devRename')) + '">' +
        esc(RP.nameOf(dev)) + '</button>';
    var sub = (isHidden ? T('stDisconnected') : RP.typeLabel(dev)) + ' · ' + T(trustKey(dev.trust || 'unknown'));
    var stateText = isHidden ? T('stDisconnected') : (RP.remainText(dev) || T(RP.stateKey(dev)));
    var hideSw = '<button type="button" class="ck' + (isHidden ? ' on' : '') + '" role="switch" aria-checked="' + (isHidden ? 'true' : 'false') +
      '" aria-label="' + esc(T('devHide')) + '" title="' + esc(T('devHide')) + '" data-act="hide" data-v="' + dev.id + '" data-k="h:' + dev.id + '">' +
      (isHidden ? '✓' : '') + '</button>';
    var forget = isHidden
      ? '<button type="button" class="xbtn" data-act="forget" data-v="' + dev.id + '" data-k="f:' + dev.id + '" aria-label="' + esc(T('devForget')) +
        '" title="' + esc(T('devForget')) + '">✕</button>'
      : '';
    return '<div class="' + cls + '">' +
      '<div><button type="button" class="ck' + (dev.pinned ? ' on' : '') + '" role="switch" aria-checked="' + (dev.pinned ? 'true' : 'false') +
      '" aria-label="' + esc(T('devPinned')) + '" title="' + esc(T('devPinned')) + '" data-act="pin" data-v="' + dev.id + '" data-k="p:' + dev.id + '">' +
      (dev.pinned ? '✓' : '') + '</button></div>' +
      '<div class="l-mid"><div class="l-name">' + nameHtml + '<i class="ld"></i></div>' +
      '<div class="l-sub">' + brandMark(dev, 10) + '<span>' + esc(sub) + '</span></div></div>' +
      '<div class="l-num">' + pctCell(dev) + boltMark(dev) + '</div>' +
      '<div class="l-st">' + esc(stateText) + '</div>' +
      '<div class="l-tools">' + hideSw + forget + '</div></div>';
  }
  function secDevices() {
    var online = [], asleep = [], hidden = [];
    RP.visible().forEach(function (d) { if (RP.stateOf(d) === 'asleep') asleep.push(d); else online.push(d); });
    RP.devices.forEach(function (d) { if (d.hidden) hidden.push(d); });
    var h = chapter('01', 'navDevices', 'DEVICES');
    h += '<p class="lead">' + esc(T('devOnline', { n: online.length })) + ' · ' + esc(T('nameLimit')) + '</p><div class="cx">';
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
    h += '<span class="msg" data-msg="rename" role="status"></span>';
    h += '<div class="cta" title="' + esc(mdesc('M6')) + '" aria-description="' + esc(mdesc('M6')) + '"><div class="ct"><b>' + esc(T('noBatteryCta')) + '</b><span>' + esc(T('noBatterySub')) + '</span></div>' +
      button('wizard', null, T('ctxWizard'), 'solid', 'M6') + ms('M6') + '</div>';
    h += cl(lab('devDetected', { m: 'M6', hint: 'addDeviceHint' }),
      button('rescan', null, T('rescan')) + mini(T('devicesN', { n: RP.visible().length })),
      { m: 'M6', msg: 'rescan' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 02 look ---------------- */
  function taskbarPlate() {
    // The plate is the real taskbar band, drawn by the shared renderer at 1:1:
    // what the settings show is what the band draws, in the same skin language.
    var form = get('trayForm');
    var visible = RP.visible();
    var plateMax = Math.max(1, VOVBand.maxSlots(visible.length, form, 'porcelain', ui.bandWidth, ui.bandSide));
    var all = RP.pinned(), shownN = Math.min(all.length, plateMax);
    var items = VOVBand.itemsHtml(visible, {
      form: form, skin: 'porcelain', max: plateMax, open: false
    });
    var theme = ui.bandTheme || 'dark';
    var when = new Date();
    var clock = RP.time() + ' \u00b7 ' + when.getFullYear() + '.' + ('0' + (when.getMonth() + 1)).slice(-2) + '.' + ('0' + when.getDate()).slice(-2);
    return '<figure class="fig"><figcaption class="figcap"><span><b>PLATE 01</b> \u2014 ' + esc(T('lookTray')) + '</span><span>' +
      esc(T(surfKey(get('surfaces')))) + ' \u00b7 ' + esc(formLabel(get('trayForm'))) + '</span></figcaption>' +
      '<div class="plate"><div class="tb" data-bandtheme="' + theme + '">' +
      '<span class="tb-start" aria-hidden="true"><i></i><i></i><i></i><i></i></span>' +
      '<span class="tb-ic" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4"/></svg></span>' +
      '<span class="tb-ic" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"><path d="M3 7h6l2 2h10v10H3z"/></svg></span>' +
      '<div class="tb-band vovband" data-skin="porcelain" data-theme="' + theme + '" data-form="' + esc(get('trayForm')) + '">' + items + '</div>' +
      '<span class="tb-clock" aria-label="' + esc(clock) + '"><span data-clock>' + esc(RP.time()) + '</span><b>' + esc(clock.split(' \u00b7 ')[1] || '') + '</b></span>' +
      '</div></div><div class="figfoot"><span>' + esc(L('实时预览：与真实任务栏同一份渲染，底色跟随 Windows 明暗。',
        'Live preview: the same renderer as the real band; the surface follows the Windows mode.')) +
      '</span><em>' + esc(T('devicesN', { n: RP.visible().length })) + '</em></div></figure>';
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
    h += cl(lab('ringStyle', { hintText: L('作用于环形小组件与面板的电量环。', 'Drives the ring widget and the panel ring.') }), seg('ringStyle', get('ringStyle'), [['continuous', T('ringContinuous')], ['segmented', T('ringSegmented')]], T('ringStyle')));
    var op = parseInt(get('panelOpacity'), 10);
    if (isNaN(op)) op = 92;
    h += cl(lab('lookOpacity'),
      '<input class="slider" type="range" min="60" max="100" step="1" value="' + op + '" data-change="panelOpacity" data-k="o:opacity" aria-label="' +
      esc(T('lookOpacity')) + '"><span class="sliderval" data-opval="1">' + op + '</span><span class="mini" aria-hidden="true">%</span>',
      { msg: 'opacity' });
    h += cl(lab('lookDensity'), seg('density', get('density'), [['normal', T('densityNormal')], ['dense', T('densityDense')]], T('lookDensity')));
    h += cl(lab('pairedName'), sw('pairedName', T('pairedName')));
    h += cl(lab('lookSkin'), skins, { wide: true, msg: 'skin' });
    h += cl(lab('lookDual', { m: 'M3' }), sw('dualScreen', T('lookDual'), 'M3') +
      mini(L('本机只有一块显示器，双屏未实机验证。', 'One display on this machine; dual display is untested on hardware.')), { m: 'M3' });
    h += cl(lab('lookFollow', { hintText: L('未接入：面板按皮肤显示，只有任务栏带与托盘跟随系统明暗。', 'Not wired yet: panels keep their skin; only the band and the tray follow the Windows mode.') }), sw('followSystem', T('lookFollow'), '\u5f85\u63a5\u5165'));
    h += '</div></section>';
    return h;
  }

  /* ---------------- 03 widget ---------------- */
  function secWidget() {
    var cur = get('widgetForm'), dev = scopeDevs()[0] || null;
    var samples = '<div class="wsamples">' + ['multi', 'ring', 'squircle', 'capsule', 'battery', 'digits'].map(function (f) {
      var hit = cur === f;
      return '<button type="button" class="wsample' + (hit ? ' on' : '') + '" data-act="seg" data-k="s:widgetForm" data-v="' + f +
        '" aria-pressed="' + (hit ? 'true' : 'false') + '">' + widgetCard(f, dev) + '<em>' + esc(T(WFORM[f])) + '</em></button>';
    }).join('') + '</div>';
    var inert = get('widgetLocked') && get('widgetClickThrough');
    var h = chapter('03', 'navWidget', 'WIDGETS');
    h += '<p class="lead">' + esc(T('wDesktopOnly')) + ' · ' + esc(L('位置由拖拽记住，重启后仍在原处。', 'The drag remembers the position; a restart keeps it.')) + '</p>';
    h += '<div class="cx">';
    h += cl(lab('wShow', { hintText: T('wShowHint') }),
      '<span class="ckwrap"><button type="button" class="ck' + (RP.widgetVisible ? ' on' : '') + '" role="switch" aria-checked="' +
      (RP.widgetVisible ? 'true' : 'false') + '" aria-label="' + esc(T('wShow')) + '" data-act="widgetToggle" data-k="t:widget">' +
      (RP.widgetVisible ? '✓' : '') + '</button><span aria-hidden="true">' + esc(RP.widgetVisible ? T('on') : T('off')) +
      '</span></span>', { msg: 'widget' });
    h += cl(lab('wForm'), samples, { wide: true });
    h += cl(lab('wSize'), seg('widgetSize', get('widgetSize'), [['s', T('sizeS')], ['m', T('sizeM')], ['l', T('sizeL')]], T('wSize')));
    h += cl(lab('displayMode', { hintText: L('卡片窗可拖动并记住位置；任务栏、屏幕右侧、悬浮图标是固定落点，不能拖。', 'The card is draggable and remembers its place; taskbar, right edge and badge are fixed spots.') }),
      seg('displayMode', get('displayMode'), [['card', T('dispCard')], ['taskbar', T('dispTaskbar')], ['right', T('dispRight')], ['icon', T('dispIcon')]], T('displayMode')));
    h += cl(lab('widgetFilter', { hintText: L('只看已固定；为空时组件给出去固定的提示。', 'Featured shows pinned devices only; an empty set says how to add one.') }),
      seg('widgetFilter', get('widgetFilter') || 'all', [['all', T('filterAll')], ['featured', T('filterFeatured')]], T('widgetFilter')));
    h += cl(lab('wLock', { hintText: get('widgetLocked')
      ? L('已固定：保持当前位置，不可拖动，点一下仍开面板。', 'Fixed: stays where it is, cannot be dragged, a click still opens the panel.')
      : L('可移动：拖到哪就记到哪。', 'Movable: wherever you drop it is remembered.') }), sw('widgetLocked', T('wLock')));
    h += cl('<span>' + esc(L('位置', 'Position')) + '</span><i>' + esc(L('固定不动时也可以先关掉锁定、拖好再锁上。', 'To place it while fixed: unlock, drag, lock again.')) + '</i>',
      button('widgetReset', null, L('回到默认位置', 'Reset position')) + msgSlot('widgetReset'));
    h += cl(lab('wClick', { hintText: T('wGrip') + (inert ? ' \u00b7 ' + L('锁定与点穿同时开着时，组件只显示、点不动——要交互先关掉其中一个。', 'Lock and click-through together make the widget display-only; turn one off to interact.') : '') }), sw('widgetClickThrough', T('wClick')));
    h += cl(lab('wAnim'), sw('widgetAnim', T('wAnim')));
    h += cl(lab('petWidget', { hint: 'petHint' }), petPicker(get('pet') || 'none'));
    h += cl(lab('petImport', { hintText: L('PNG/GIF/WebP/JPEG，≤4 MB；图片会等比放进角落，不裁切。', 'PNG/GIF/WebP/JPEG up to 4 MB; fitted into the corner, never cropped.') }),
      button('petImport', null, T('petImport')) +
      (RP.petImage() ? button('petClear', null, T('petClear')) + mini(RP.petImage().split(/[\\/]/).pop()) : '') +
      msgSlot('petImport'));
    h += '</div></section>';
    return h;
  }

  /* ---------------- 04 alert ---------------- */
  function secAlert() {
    var th = get('threshold');
    var below = RP.visible().filter(function (d) { return d.battery != null && d.battery <= th; }).length;
    var from = get('dndFrom') || '23:00', to = get('dndTo') || '08:00';
    var h = chapter('04', 'navAlert', 'ALERTS');
    h += '<p class="lead">' + esc(T('alertOnce')) + '</p><div class="cx">';
    h += cl(lab('alertEnable', { m: 'M6' }), sw('notifyEnabled', T('alertEnable'), 'M6'), { m: 'M6' });
    h += cl(lab('alertThreshold', { hintText: L('低于该值的设备进入「电量偏低」并触发提醒。', 'Below this value a device turns "low" and alerts fire.') }),
      seg('threshold', th, [[15, '15%'], [20, '20%'], [30, '30%']], T('alertThreshold')) +
      mini(L('当前 ' + below + ' 台低于阈值', below + ' device(s) at or below now')));
    h += cl(lab('alertFull', { m: 'M6' }), sw('fullAlert', T('alertFull'), 'M6'), { m: 'M6' });
    h += cl(lab('alertDnd'),
      sw('dndEnabled', T('alertDnd')) + '<span class="mini">' + esc(T('from')) + '</span>' +
      '<input class="tin" type="time" value="' + esc(from) + '" data-change="dndFrom" data-k="i:from" aria-label="' + esc(T('from')) + '">' +
      '<span class="mini">' + esc(T('to')) + '</span>' +
      '<input class="tin" type="time" value="' + esc(to) + '" data-change="dndTo" data-k="i:to" aria-label="' + esc(T('to')) + '">',
      { msg: 'dnd', hint: 'alertDndHint' });
    h += cl(lab('alertGame', { m: 'M6', hint: 'alertGameHint' }), sw('gameDefer', T('alertGame'), 'M6'), { m: 'M6' });
    h += cl(lab('alertTest'), button('testNotify', null, T('alertTest')), { msg: 'notify' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 05 read ---------------- */
  function secRead() {
    var last = RP.lastRead ? T('readLast', { t: RP.time(RP.lastRead), ms: RP.lastReadMs }) : '\u2014';
    var unread = RP.visible().filter(function (d) { return d.battery == null; });
    var groups = {};
    RP.visible().forEach(function (d) {
      var name = String(d.provider || '\u2014').split(' · ')[0];
      groups[name] = (groups[name] || 0) + 1;
    });
    var provRows = Object.keys(groups).map(function (k) {
      return '<div><span>' + esc(k) + '</span><b>' + groups[k] + '</b></div>';
    }).join('') || '<div><span>' + esc(T('noDevices')) + '</span><b>0</b></div>';
    var h = chapter('05', 'navRead', 'READING');
    h += '<p class="lead">' + esc(T('readReadOnlyHint')) + '</p><div class="cx">';
    h += cl(lab('readInterval', { m: 'M6' }),
      seg('refreshMin', get('refreshMin'), [[1, '1'], [5, '5'], [15, '15'], [30, '30']], T('readInterval'), 'M6') + mini('MIN'), { m: 'M6' });
    h += cl(lab('readBoost', { m: 'M6' }), sw('chargeBoost', T('readBoost'), 'M6'), { m: 'M6' });
    h += cl(lab('readSleep', { m: 'M6' }), sw('sleepBackoff', T('readSleep'), 'M6'), { m: 'M6' });
    h += cl(lab('readReadOnly'), lockSw(T('readReadOnly')) +
      '<span class="badge ink">' + esc(T('readOnlyBadge')) + '</span>');
    h += cl(lab('readNow'), button('readNow', null, T('readNow')) + mini(last), { msg: 'readNow' });
    h += cl(lab('readProviders'), '<div class="prov">' + provRows + '</div>', { wide: true });
    h += cl(lab('readFail', { count: unread.length }),
      mini(unread.length ? unread.map(function (d) { return RP.nameOf(d); }).join(' · ') : '\u2014') +
      button('troubleshoot', null, T('readFailCta'), '', 'M6') + ms('M6'), { msg: 'readFail', m: 'M6' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 06 general ---------------- */
  function secGeneral() {
    var lang = RP.lang;
    var h = chapter('06', 'navGeneral', 'GENERAL');
    h += '<div class="cx">';
    h += cl(lab('genLang'), seg('langSet', lang, [['zh', T('langZh')], ['en', T('langEn')]], T('genLang')), { msg: 'lang' });
    h += cl(lab('genAutostart', { m: 'M7' }), sw('autostart', T('genAutostart'), 'M7'), { m: 'M7' });
    h += cl(lab('genStartMin', { m: 'M7' }), sw('startMin', T('genStartMin'), 'M7'), { m: 'M7' });
    h += cl(lab('genSingle', { m: 'M7', hint: 'genSingleHint' }), lockSw(T('genSingle'), 'M7'), { m: 'M7' });
    h += cl(lab('genCtrlK'), sw('ctrlK', T('genCtrlK')));
    h += cl(lab('genReduce'), sw('reduceMotion', T('genReduce')));
    h += cl(lab('genExport', { hint: 'genExportHint' }),
      button('copyDiag', null, T('genCopy')) + button('exportDiag', null, T('genExport')), { msg: 'diag' });
    h += cl(lab('resetDefaults'),
      ui.resetArmed
        ? button('resetConfirm', null, L('再点一次确认', 'Click again to reset'), 'solid') + button('resetCancel', null, T('close'))
        : button('resetAsk', null, T('resetDefaults')),
      { msg: 'reset' });
    h += '</div></section>';
    return h;
  }

  /* ---------------- 07 stats ---------------- */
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
    var hist = dev ? RP.history(dev, days) : [];
    var usable = !!(dev && dev.battery != null && hist.length);
    var avg = 0;
    if (usable) {
      var sum = 0;
      hist.forEach(function (o) { sum += (o && typeof o.value === 'number') ? o.value : 0; });
      avg = Math.round(sum / hist.length);
    }
    var h = chapter('07', 'navStats', 'HISTORY');
    h += '<p class="lead">' + esc(L('M6 真实读数接入前，曲线来自本机种子快照，不是实测历史。',
      'Until real polling lands in M6 the curve comes from the local seed snapshot, not measured history.')) + '</p>';
    h += '<div class="cx">';
    h += cl(lab('statsRange', { m: 'M6' }), seg('statsDays', days, [[7, T('days7')], [14, T('days14')]], T('statsRange'), 'M6'), { m: 'M6' });
    h += cl(lab('statsCurve'),
      '<div class="nums" role="group" aria-label="' + esc(T('statsCurve')) + '">' + RP.visible().slice(0, 6).map(function (d) {
        var hit = dev && d.id === dev.id;
        var nm = RP.nameOf(d);
        return '<button type="button" data-act="statsDev" data-v="' + d.id + '" data-k="d:' + d.id + '" aria-pressed="' + (hit ? 'true' : 'false') +
          '" class="' + (hit ? 'on' : '') + '" aria-label="' + esc(nm) + '" title="' + esc(nm + ' · ' + RP.fmtPct(d) + '%') + '">' +
          '<span class="nmx">' + esc(nm) + '</span></button>';
      }).join('') + '</div>');
    h += '</div>';
    if (usable) {
      h += '<div class="chart" role="img" aria-label="' + esc(T('statsCurve') + ' · ' + RP.nameOf(dev) + ' · ' + T(days === 14 ? 'days14' : 'days7')) + '">' +
        hist.map(function (o) {
          var v = Math.max(0, Math.min(100, o && o.value || 0));
          return '<i class="' + (o && o.value <= get('threshold') ? 'low' : '') + '" style="height:' + Math.max(2, v) + '%" title="' + v + '%"></i>';
        }).join('') + '</div>';
      h += '<div class="chartx" aria-hidden="true">' + hist.map(function (o, i) {
        return '<span>' + (i === hist.length - 1 ? esc(L('今天', 'TODAY')) : 'D-' + (hist.length - 1 - i)) + '</span>';
      }).join('') + '</div>';
    } else {
      h += '<div class="chart" aria-hidden="true"></div>' +
        '<p class="mini" style="margin-top:10px">' + esc(T('statsEmpty')) + ' · ' + esc(T('statsEmptyHint')) + '</p>';
    }
    h += '<div class="facts">' +
      '<div><em>' + esc(T('avg')) + '</em><b>' + (usable && avg > 0 ? avg + '<small>%</small>' : '\u2014') + '</b></div>' +
      '<div><em>' + esc(T('statsDrain')) + '</em><b>' + (dev && dev.drain ? (dev.drain * 24).toFixed(1) + '<small>%</small>' : '\u2014') + '</b></div>' +
      '<div><em>' + esc(T('statsLeft')) + '</em><b>' + (dev ? esc(RP.remainText(dev) || '\u2014') : '\u2014') + '</b></div>' +
      '<div><em>' + esc(L('当前查看', 'Viewing now')) + '</em><b>' + (dev ? esc(RP.nameOf(dev)) : '\u2014') + '</b></div></div>';
    h += '</section>';
    return h;
  }

  /* ---------------- 08 about ---------------- */
  function metricText(kind) {
    var m = ui.metrics;
    if (!m) return '\u2014';
    if (kind === 'exe') return m.exeMb > 0 ? m.exeMb.toFixed(1) + ' MB' : '\u2014';
    if (kind === 'mem') return m.memMb == null ? '\u2014' : Math.round(m.memMb) + ' MB';
    if (kind === 'cpu') return m.cpuPct == null ? '\u2014' : m.cpuPct.toFixed(1) + '%';
    return '\u2014';
  }
  function secAbout() {
    var log = (RP.log || []).slice(0, 20);
    var app = RP.app || {};
    var h = chapter('08', 'navAbout', 'ABOUT');
    h += '<p class="lead">' + esc(T('promiseBody')) + '</p>';
    h += '<div class="facts" style="margin-top:18px">' +
      '<div><em>' + esc(T('aboutVersion')) + '</em><b>' + esc(app.version || '\u2014') + '</b></div>' +
      '<div><em>' + esc(T('aboutSize')) + '</em><b data-metric="exe">' + esc(metricText('exe')) + '</b></div>' +
      '<div><em>' + esc(T('aboutMem')) + '</em><b data-metric="mem">' + esc(metricText('mem')) + '</b></div>' +
      '<div><em>' + esc(T('aboutCpu')) + '</em><b data-metric="cpu">' + esc(metricText('cpu')) + '</b></div></div>';
    h += '<div class="cx" style="margin-top:18px">';
    h += cl(lab('promiseTitle'), '<span class="badge ink">' + esc(T('promiseAudit')) + '</span>');
    h += cl(lab('privacyTitle', { hint: 'privacyBody' }),
      '<span class="badge ink">' + esc(T('aboutNetVal')) + '</span>' +
      mini(L('无更新检查、无遥测。', 'No update check, no telemetry.')));
    h += cl(lab('aboutCheck'),
      button('checkUpdate', null, T('aboutCheck')) + mini(L('本版本没有更新源，点击后如实说明。',
        'This build has no update source; the button says so plainly.')), { msg: 'update' });
    h += cl(lab('thanks'), mini(T('aboutRefs')));
    h += cl(lab('logTitle'), button('exportLog', null, T('logExport')), { msg: 'log' });
    h += '</div>';
    h += '<div class="log">' + (log.length ? log.map(function (l) {
      return '<div><b>' + RP.time(l.t) + '</b><span>' + esc(RP.lang === 'en' ? l.en : l.zh) + '</span></div>';
    }).join('') : '<div><b>\u2014</b><span>' + esc(T('logEmpty')) + '</span></div>') + '</div>';
    h += '</section>';
    return h;
  }

  /* ---------------- document ---------------- */
  function renderDoc() {
    var pinnedCount = RP.pinned().length;
    var now = new Date();
    var stamp = now.getFullYear() + '.' + ('0' + (now.getMonth() + 1)).slice(-2) + '.' + ('0' + now.getDate()).slice(-2);
    var h = '<div class="kick"><i></i>09 / PORCELAIN<i></i>' + esc(T('appName')) + '<i></i>WHITE PAPER, BLACK TYPE</div>' +
      '<h1 class="title">' + esc(T('settingsTitle')) + '</h1>' +
      '<div class="fmeta"><span>Void Of Voltage · ' + esc(T('readOnlyBadge')) + '</span><span>' + esc(T('devicesN', { n: RP.visible().length })) + '</span>' +
      '<span>' + esc(T('pinnedN', { n: pinnedCount })) + '</span><span>' + esc(stamp + ' ' + RP.time()) + '</span></div>';
    h += secDevices() + secLook() + secWidget() + secAlert() + secRead() + secGeneral() + secStats() + secAbout();
    h += '<div class="foot"><div class="kb"><span><kbd>Esc</kbd> ' + esc(T('close')) + '</span>' +
      '<span><kbd>Tab</kbd> ' + esc(L('按顺序走完每一行', 'walks every row in order')) + '</span></div>' +
      '<div>Void Of Voltage · 09 PORCELAIN · ' + esc(T('readOnlyBadge')) + ' · v' + esc((RP.app || {}).version || '\u2014') + '</div></div>';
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
    var foot = document.getElementById('marginFoot');
    if (foot) {
      foot.innerHTML = 'Void Of Voltage · ' + esc(T('readOnlyBadge')) + '<br>09 PORCELAIN · v' + esc((RP.app || {}).version || '\u2014');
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
    document.body.setAttribute('data-density', get('density') || 'normal');
    var scroller = document.getElementById('docScroll');
    var keepTop = scroller ? scroller.scrollTop : 0;
    var ae = document.activeElement;
    ui.focusKey = ae && ae.getAttribute ? ae.getAttribute('data-k') : null;
    var doc = document.getElementById('doc');
    if (doc) doc.innerHTML = renderDoc();
    renderMargin();
    if (scroller) scroller.scrollTop = keepTop;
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
    ui.cur = best;
    var links = document.querySelectorAll('.margin a');
    for (var k = 0; k < links.length; k++) links[k].classList.toggle('on', links[k].getAttribute('data-sec') === best);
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
    if (ui.metricsState !== 0) return;
    ui.metricsState = 1;
    var p;
    try { p = RP.appMetrics(); } catch (e) { ui.metricsState = 3; return; }
    if (!p || !p.then) { ui.metricsState = 3; return; }
    p.then(function (m) { ui.metrics = m || null; ui.metricsState = 2; applyMetrics(); },
      function () { ui.metrics = null; ui.metricsState = 3; applyMetrics(); });
  }

  /* ---------------- clipboard ---------------- */
  function copyText(text, msgKey, okText) {
    function done() { setMsg(msgKey, okText, 'ok'); }
    function fallback() {
      var ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', 'readonly');
      ta.style.position = 'fixed';
      ta.style.left = '-9999px';
      document.body.appendChild(ta);
      ta.select();
      var ok = false;
      try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
      document.body.removeChild(ta);
      if (ok) done();
      else setMsg(msgKey, L('复制失败：剪贴板不可用。', 'Copy failed: clipboard unavailable.'), 'bad');
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done, fallback);
    } else fallback();
  }

  /* ---------------- actions ---------------- */
  function toggleKey(key) { commit(key, !on(key), key); }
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
  function doRescan() {
    setMsg('rescan', L('真实 HID 扫描在 M6 接入；当前列表来自本地状态文件，共 ' + RP.visible().length + ' 台。',
      'Real HID scanning lands in M6; the list comes from the local state file (' + RP.visible().length + ' devices).'), '');
  }
  function doWizard() {
    setMsg('rescan', L('适配向导在 M6 接入：届时可以选设备、选方式、验证读数。现在没有可运行的适配流程。',
      'The adaptation wizard lands in M6: pick a device, pick a route, verify the reading. There is no runnable flow yet.'), '');
  }
  function doTestNotify() {
    var p;
    try { p = RP.notify('test', null); } catch (e) {
      setMsg('notify', L('通知失败：', 'Notification failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function (res) {
      var title = res && res.title ? res.title : T('notifTest');
      var body = res && res.body ? res.body : T('notifTestBody');
      setMsg('notify', L('应用内提示：', 'In-app toast: ') + title + ' · ' + body, 'ok');
      toast(L('测试通知', 'TEST NOTIFICATION'), title, body);
    }, function (e) {
      setMsg('notify', L('通知失败：', 'Notification failed: ') + errText(e), 'bad');
      toast(L('通知失败', 'NOTIFY FAILED'), T('alertTest'), errText(e));
    });
  }
  function doRefresh() {
    var p;
    try { p = RP.refresh(); } catch (e) {
      setMsg('readNow', L('真实 HID 读数在 M6 接入，这次没有读到任何设备。', 'Real HID polling lands in M6; nothing was read this time.') + ' (' + errText(e) + ')', 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function () {
      setMsg('readNow', L('已刷新。', 'Refreshed.'), 'ok');
    }, function (e) {
      var last = RP.lastRead ? T('readLast', { t: RP.time(RP.lastRead), ms: RP.lastReadMs }) : '\u2014';
      setMsg('readNow', L('真实 HID 读数在 M6 接入；本次未读取（保留上次结果：' + last + '）。原因：',
        'Real HID polling lands in M6; nothing read this time (last kept: ' + last + '). Reason: ') + errText(e), 'bad');
    });
  }
  function doExportLog() {
    var p;
    try { p = RP.exportLog(); } catch (e) {
      setMsg('log', L('导出失败：', 'Export failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function (path) {
      setMsg('log', L('已导出：', 'Exported: ') + (path || '\u2014'), 'ok');
    }, function (e) {
      setMsg('log', L('导出失败：', 'Export failed: ') + errText(e), 'bad');
    });
  }
  function doCopyDiag() { copyText(RP.diagText() || '', 'diag', T('genCopied')); }
  function doExportDiag() {
    var p;
    try { p = RP.exportLog(); } catch (e) {
      setMsg('diag', L('导出失败：', 'Export failed: ') + errText(e), 'bad');
      return;
    }
    if (!p || !p.then) return;
    p.then(function (path) { setMsg('diag', L('已导出：', 'Exported: ') + (path || '\u2014'), 'ok'); },
      function (e) { setMsg('diag', L('导出失败：', 'Export failed: ') + errText(e), 'bad'); });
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
  function doCheckUpdate() {
    setMsg('update', L('没有更新源：本版本不联网检查更新，也就不存在「已是最新」的结论。',
      'No update source: this build never checks online, so there is no "up to date" verdict to give.'), '');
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
    setMsg('widget', L(next ? '已打开桌面小组件' : '已关闭桌面小组件',
      next ? 'Desktop widget on' : 'Desktop widget off'), 'ok');
  }
  function doTroubleshoot() {
    var unread = RP.visible().filter(function (d) { return d.battery == null; });
    setMsg('readFail', unread.length
      ? L('排障流程在 M6 接入。现在能确认的是：' + unread.length + ' 台读不到，多由厂商软件独占 HID 句柄。',
        'Troubleshooting lands in M6. What is known now: ' + unread.length + ' device(s) unreadable, usually a vendor app holding the HID handle.')
      : L('当前没有读不到的设备。', 'No unreadable device right now.'), '');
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
      case 'toggle': toggleKey(value); break;
      case 'pin': var pd = devById(value); if (pd) RP.pin(pd.id, !pd.pinned); break;
      case 'hide': var hd = devById(value); if (hd) RP.hide(hd.id, !hd.hidden); break;
      case 'forget': if (value) RP.forget(value); break;
      case 'rename': doRenameStart(value); break;
      case 'rescan': doRescan(); break;
      case 'wizard': doWizard(); break;
      case 'skin': doSkin(value); break;
      case 'testNotify': doTestNotify(); break;
      case 'readNow': doRefresh(); break;
      case 'troubleshoot': doTroubleshoot(); break;
      case 'exportLog': doExportLog(); break;
      case 'copyDiag': doCopyDiag(); break;
      case 'exportDiag': doExportDiag(); break;
      case 'resetAsk': ui.resetArmed = true; render(); break;
      case 'resetCancel': ui.resetArmed = false; setMsg('reset', ''); render(); break;
      case 'resetConfirm': doReset(); break;
      case 'checkUpdate': doCheckUpdate(); break;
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
      case 'statsDev': ui.statsDev = value; render(); break;
      default: break;
    }
  }

  /* ---------------- events ---------------- */
  document.addEventListener('click', function (e) {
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
    act(name, value);
  });

  document.addEventListener('change', function (e) {
    var t = e.target;
    if (!t || !t.getAttribute) return;
    var key = t.getAttribute('data-change');
    if (!key) return;
    if (key === 'panelOpacity') {
      var n = parseInt(t.value, 10);
      if (isNaN(n)) return;
      n = Math.max(60, Math.min(100, n));
      var out = document.querySelector('[data-opval]');
      if (out) out.textContent = String(n);
      commit('panelOpacity', n, 'opacity');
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
    if (t.getAttribute('data-change') === 'panelOpacity') {
      var out = document.querySelector('[data-opval]');
      if (out) out.textContent = String(t.value);
      return;
    }
    if (t.id === 'renameInput') {
      ui.renameDraft = t.value;
    }
  });

  document.addEventListener('keydown', function (e) {
    var t = e.target;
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
    doc.innerHTML = '<div class="kick"><i></i>09 / PORCELAIN<i></i>ERROR</div>' +
      '<h1 class="title">' + esc(L('打不开设置', 'Settings cannot load')) + '</h1>' +
      '<p class="lead">' + esc(L('这一页要从应用外壳里打开：前端只通过 window.RP 读数据，没有外壳就拿不到任何读数。',
        'This page must be opened by the app shell: the front end reads through window.RP only, so without the shell there is no data.')) + '</p>' +
      '<p class="msg bad" style="border-left-color:#E4442F">' + esc(errText(error)) + '</p>';
  }

  function boot() {
    ui.boot = true;
    render();
    window.setTimeout(loadMetrics, 300);
    updateCurrent();
    var deep = /[?&]page=([a-z]+)/.exec(window.location.search || '');
    if (deep) window.setTimeout(function () {
      var target = document.getElementById(deep[1]);
      if (target) target.scrollIntoView({ block: 'start' });
      ui.cur = deep[1];
      updateCurrent();
    }, 100);
    // The plate draws on the real taskbar theme, so it cannot claim a surface
    // the band will not actually get.
    RP.taskbarMetrics().then(function (metrics) {
      if (!metrics) return;
      var changed = false;
      if (metrics.theme && metrics.theme !== ui.bandTheme) { ui.bandTheme = metrics.theme; changed = true; }
      if (metrics.bandWidth && metrics.bandWidth !== ui.bandWidth) { ui.bandWidth = metrics.bandWidth; changed = true; }
      if (metrics.side && metrics.side !== ui.bandSide) { ui.bandSide = metrics.side; changed = true; }
      if (changed) render();
    }).catch(function () {});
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
