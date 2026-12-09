/* ==========================================================================
   VOV · M4 settings · skin 01 VOID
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
  var footBrand = document.getElementById('footBrand');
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
    metricsAsked: false,
    bootError: null,
    bandTheme: 'dark',
    bandWidth: 543,
    bandSide: 'left'
  };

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

  function badge(milestone) {
    return '<span class="ms" data-m="' + milestone + '">' + milestone + '</span>';
  }

  function msNote(milestone) {
    return L('保存后于 ' + milestone + ' 生效', 'Takes effect in ' + milestone + ' after saving');
  }

  function setMsg(slot, text, kind) {
    if (!text) { delete ui.msgs[slot]; return; }
    ui.msgs[slot] = { text: text, kind: kind || '' };
  }

  function msgHtml(slot) {
    var entry = ui.msgs[slot];
    if (!entry) return '';
    return '<span class="mini msg ' + esc(entry.kind) + '">' + esc(entry.text) + '</span>';
  }

  function row(label, control, hint, milestone) {
    var note = milestone ? ' title="' + esc(msNote(milestone)) + '" aria-description="' + esc(msNote(milestone)) + '"' : '';
    return '<div class="row"' + note + '>' +
      '<div class="rl"><b>' + esc(label) + '</b>' +
      (hint ? '<span>' + esc(hint) + '</span>' : '') +
      '</div>' +
      '<div class="rc">' + control + (milestone ? badge(milestone) : '') + '</div>' +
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

  function previewDevices(limit) {
    var list = RP.pinned().concat(RP.loose());
    return limit ? list.slice(0, limit) : list;
  }

  function lowestDevice() {
    var best = null;
    RP.visible().forEach(function (device) {
      if (isUnknown(device)) return;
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
    var label = item.kind === 'err' ? 'ERR' : item.kind === 'low' ? 'LOW' : item.kind === 'full' ? 'FULL' : 'INFO';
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

  function bandItem(device, form) {
    var abbr = brandOf(device).abbr;
    var pct = pctOf(device);
    var unknown = isUnknown(device);
    var low = lowOf(device);
    var title = RP.nameOf(device) + ' \u00b7 ' + pct + (unknown ? '' : '%');
    var value = device.battery == null ? 0 : Math.max(0, Math.min(100, device.battery));

    if (form === 'capsule') {
      return '<span class="bcaps" title="' + esc(title) + '">' +
        '<span class="lg">' + esc(abbr) + '</span><b>' + esc(pct) + '</b>' +
        '<span class="pb"><i style="width:' + (unknown ? 0 : value) + '%"></i></span></span>';
    }
    if (form === 'ring') {
      return '<span class="bring' + (low ? ' low' : '') + '" title="' + esc(title) + '">' +
        ringSvg(device, 20) + '<b>' + esc(pct) + '</b></span>';
    }
    if (form === 'dial') {
      return '<span class="bdial' + (low ? ' low' : '') + '" title="' + esc(title) + '">' +
        dialSvg(device) + '<b>' + esc(pct) + '</b></span>';
    }
    return '<span class="bchip' + (low ? ' low' : '') + '" title="' + esc(title) + '">' +
      '<span class="lg">' + esc(abbr) + '</span>' +
      '<b>' + esc(pct) + (unknown ? '' : '<i>%</i>') + '</b></span>';
  }

  function widgetCard(form, device) {
    var list = previewDevices(4);
    var head = '<div class="wt"><span>' + esc(t('wMulti')) + '</span><span>' + list.length + ' DEV</span></div>';
    if (!device) {
      return '<div class="wcard">' + head + '<div class="wempty" style="margin-top:7px">' + esc(t('noDevices')) + '</div></div>';
    }
    var pct = pctOf(device);
    var unknown = isUnknown(device);
    var low = lowOf(device);
    var value = device.battery == null ? 0 : Math.max(0, Math.min(100, device.battery));
    var name = esc(RP.nameOf(device));
    var abbr = esc(brandOf(device).abbr);

    if (form === 'ring') {
      var segmented = RP.getPref('ringStyle') === 'segmented';
      var ring = segmented
        ? '<div class="wring">' + ringSvg(device, 64) + '</div>'
        : '<div class="wring" style="background:conic-gradient(#F2F2F5 0 ' + (unknown ? 0 : value * 3.6) +
          'deg,rgba(255,255,255,.1) ' + (unknown ? 0 : value * 3.6) + 'deg 360deg)"><i></i></div>';
      return '<div class="wcard" style="text-align:center">' +
        '<div class="wt"><span>' + esc(t('wRing')) + '</span><span>' + abbr + '</span></div>' + ring +
        '<div class="wnum" style="justify-content:center">' + esc(pct) + (unknown ? '' : '<i>%</i>') + '</div>' +
        '<div class="wsub">' + name + '</div></div>';
    }
    if (form === 'squircle') {
      return '<div class="wcard" style="display:flex;align-items:center;gap:10px">' +
        '<div class="wsq' + (low ? ' low' : '') + '">' + esc(pct) + '</div>' +
        '<div style="min-width:0"><div class="wt" style="margin-bottom:4px">' + esc(t('wSquircle')) + '</div>' +
        '<div style="font:600 11px/1.3 var(--sans);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">' + name + '</div>' +
        '<div class="wsub">' + esc(RP.typeLabel(device)) + '</div></div></div>';
    }
    if (form === 'capsule') {
      return '<div class="wcard" style="display:flex;align-items:center;gap:9px">' +
        '<div class="wcap"><span>' + abbr + '</span>' + esc(pct) + (unknown ? '' : '%') + '</div>' +
        '<div style="min-width:0"><div style="font:600 11px/1.3 var(--sans);overflow:hidden;text-overflow:ellipsis;white-space:nowrap">' + name + '</div>' +
        '<div class="wsub">' + esc(RP.remainText(device)) + '</div></div></div>';
    }
    if (form === 'battery') {
      return '<div class="wcard"><div class="wt"><span>' + esc(t('wBattery')) + '</span><span>' + abbr + '</span></div>' +
        '<div style="display:flex;align-items:center;gap:9px;margin-top:8px">' +
        '<div class="wbatt"><i class="' + (low ? 'low' : '') + '" style="width:' + (unknown ? 0 : value) + '%"></i></div>' +
        '<b style="font:600 20px/1 var(--disp)">' + esc(pct) + (unknown ? '' : '<span style="font-size:9px;color:var(--mut2)">%</span>') + '</b></div>' +
        '<div class="wsub">' + name + ' \u00b7 ' + esc(RP.remainText(device)) + '</div></div>';
    }
    if (form === 'digits') {
      return '<div class="wcard"><div class="wt"><span>' + esc(t('wDigits')) + '</span><span>' + esc(RP.typeLabel(device)) + '</span></div>' +
        '<div class="wdigits' + (low ? ' low' : '') + '">' + esc(pct) + (unknown ? '' : '<span>%</span>') + '</div>' +
        '<div class="wsub">' + name + '</div></div>';
    }
    var rows = list.map(function (item) {
      var itemPct = pctOf(item);
      return '<div><span>' + esc(RP.nameOf(item)) + '</span><b class="' + (lowOf(item) ? 'low' : '') + '">' +
        (stateOf(item) === 'charging' ? bolt() : '') + esc(itemPct) + '</b></div>';
    }).join('');
    return '<div class="wcard">' + head + '<div class="wmulti">' + rows + '</div>' +
      '<div class="wsub">' + esc(RP.remainText(device)) + '</div></div>';
  }

  function renderLive() {
    var form = RP.getPref('trayForm') || 'chip';
    var surfaces = RP.getPref('surfaces') || 'both';
    var showBand = surfaces !== 'tray';
    var showTray = surfaces !== 'taskbar';
    var device = previewDevices(1)[0] || null;
    var narrow = window.innerWidth < 1020;
    // The same list the real band sees, so the +N count matches the taskbar.
    var bandList = RP.visible().filter(function (item) { return item.chipShow !== false; });
    var bandLimit = window.VOVBand
      ? VOVBand.maxSlots(bandList.length, form, 'void', ui.bandWidth || 543, ui.bandSide || 'left')
      : (narrow ? 2 : 4);
    var list = bandList.slice(0, bandLimit);
    var lowest = lowestDevice();
    var lowValue = lowest && lowest.battery != null ? lowest.battery : 0;
    var lowDeg = Math.round(lowValue * 3.6);
    // Same renderer as the real band: the preview cannot drift from what the
    // taskbar shows, including the skin's own drawing language.
    var band = window.VOVBand ? VOVBand.itemsHtml(bandList, {
      form: form, skin: 'void', max: bandLimit, open: false, watermark: true
    }) : '';
    var bandTheme = ui.bandTheme || 'dark';


    var pet = '';
    var petId = RP.getPref('pet') || 'none';
    if (petId !== 'none') {
      pet = '<div class="pet" role="img" aria-label="' + esc(t('pet') + ' \u00b7 ' + petName(petId)) + '">' +
        VOVPets.svg(petId, 'void', 30) + '</div>';
    }

    var minibar = '';
    if (RP.getPref('miniBar') && RP.visible().length) {
      minibar = '<div class="minibar" role="img" aria-label="' + esc(t('miniBar')) + '">' +
        RP.visible().map(function (item) {
          var value = item.battery == null ? 0 : Math.max(2, Math.min(100, item.battery));
          return '<i class="' + (lowOf(item) ? 'low' : '') + '" style="--h:' + value + '%" title="' +
            esc(RP.nameOf(item) + ' \u00b7 ' + pctOf(item) + (isUnknown(item) ? '' : '%')) + '"></i>';
        }).join('') + '</div>';
    }

    var footLeft = narrow
      ? ('TRAY ' + form.toUpperCase() + ' \u00b7 ' + (RP.getPref('widgetForm') || 'multi').toUpperCase())
      : ('TRAY \u00b7 ' + form.toUpperCase() + '  WIDGET \u00b7 ' + (RP.getPref('widgetForm') || 'multi').toUpperCase() +
        ' \u00b7 ' + (RP.getPref('widgetSize') || 'm').toUpperCase());
    var footRight = narrow
      ? ((RP.getPref('panelOpacity') || 92) + '% \u00b7 ' + RP.visible().length + ' DEV')
      : ((RP.getPref('panelOpacity') || 92) + '% \u00b7 ' + (RP.getPref('density') || 'normal').toUpperCase() +
        ' \u00b7 ' + RP.visible().length + ' DEV' + (RP.getPref('miniBar') ? ' + MINI' : ''));

    return '<div class="liveinner">' +
      '<div class="livehd"><span>DESKTOP \u00b7 LIVE PREVIEW</span><span>1440 \u00d7 900</span></div>' +
      '<div class="desk">' +
        '<div class="grat" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></div>' +
        '<div class="wallabel">WALLPAPER \u00b7 ' + esc(t('wallLabel')) + '</div>' +
        '<div class="widgets"><div class="widget">' + widgetCard(RP.getPref('widgetForm'), device) + '</div></div>' +
        minibar + pet +
        '<div class="taskbar" data-bandtheme="' + bandTheme + '">' +
          '<span class="tbstart" aria-hidden="true"><span class="tbwin"><i></i><i></i><i></i><i></i></span></span>' +
          '<span class="tbsearch" aria-hidden="true">\u2315</span>' +
          (showBand ? '<div class="band vovband" data-skin="void" data-theme="' + bandTheme + '" data-form="' + form + '">' + band + '</div>' : '') +
          '<span class="clock" data-clock>' + esc(RP.time()) + '</span>' +
        '</div>' +
      '</div>' +
      '<div class="livefoot"><span>' + esc(footLeft) + '</span><span>' + esc(footRight) + '</span></div>' +
      '</div>';
  }

  /* ---------------- page 01 · devices ---------------- */

  function sparkHtml(device) {
    var series = RP.history(device, 14) || [];
    if (series.length < 2) return '<span class="dspark" aria-hidden="true"></span>';
    var width = 48;
    var height = 17;
    var points = series.map(function (point, index) {
      var x = index * (width - 0.4) / (series.length - 1);
      var value = Math.max(0, Math.min(100, point.value));
      var y = height - (value / 100) * (height - 2) - 1;
      return x.toFixed(1) + ',' + y.toFixed(1);
    }).join(' ');
    var lastPoint = series[series.length - 1];
    var lastValue = Math.max(0, Math.min(100, lastPoint.value));
    var lastY = (height - (lastValue / 100) * (height - 2) - 1).toFixed(1);
    return '<span class="dspark" aria-hidden="true"><svg width="' + width + '" height="' + height +
      '" viewBox="0 0 ' + width + ' ' + height + '"><path d="M' + points + '"/>' +
      '<circle class="dot" cx="' + (width - 0.4) + '" cy="' + lastY + '" r="1.4"/></svg></span>';
  }

  function deviceRow(device, hiddenMode) {
    var state = stateOf(device);
    var unknown = isUnknown(device);
    var meta = [
      t(RP.stateKey(device)),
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
        esc(t('devPinned')) + '">' + (device.pinned ? '\u229e' : '\u229f') + '</button>' +
        '<button type="button" data-act="unhide" data-v="' + esc(device.id) + '" title="' + esc(t('devHide')) +
        '" aria-label="' + esc(t('devHide')) + '">\u25ce</button>' +
        '<button type="button" data-act="forget" data-v="' + esc(device.id) + '" title="' + esc(t('devForget')) +
        '" aria-label="' + esc(t('devForget')) + '">\u2715</button></div>'
      : '<div class="dacts">' +
        '<button type="button" data-act="pin" data-v="' + esc(device.id) + '" aria-pressed="' +
        (device.pinned ? 'true' : 'false') + '" title="' + esc(t('devPinned')) + '" aria-label="' +
        esc(t('devPinned')) + '" class="' + (device.pinned ? 'on' : '') + '">' +
        (device.pinned ? '\u229e' : '\u229f') + '</button>' +
        '<button type="button" data-act="hide" data-v="' + esc(device.id) + '" title="' + esc(t('devHide')) +
        '" aria-label="' + esc(t('devHide')) + '">\u25cc</button></div>';

    var num = unknown
      ? '<div class="dnum unk"><span class="dash" aria-hidden="true">\u2014</span>' +
        '<button type="button" class="adapt" data-act="wizard" data-v="' + esc(device.id) + '">' +
        esc(t('adaptNow')) + '</button></div>'
      : '<div class="dnum">' + (state === 'charging' ? bolt() : '') + esc(pctOf(device)) + '<i>%</i></div>';

    return '<div class="drow' + (lowOf(device) ? ' low' : '') + (state === 'asleep' ? ' asleep' : '') +
      (unknown ? ' unk' : '') + '">' +
      '<span class="dic">' + RP.brandMark(device.brand, 19) + '</span>' +
      '<div class="dn"><div class="dnt">' + nameCell +
        '<em class="bdg" style="--bc:' + esc(brandOf(device).color) + '">' + esc(brandOf(device).abbr) + '</em></div>' +
        '<span class="dmeta">' + esc(meta) + '</span>' +
        msgHtml('rename:' + device.id) + '</div>' +
      sparkHtml(device) + num + actions +
      '</div>';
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
      '<div class="cta" title="' + esc(msNote('M6')) + '"><div class="ct"><b>' + esc(t('noBatteryCta')) + '</b><span>' + esc(t('noBatterySub')) + '</span></div>' +
      '<button type="button" class="btn solid" data-act="wizard">' + esc(t('ctxWizard')) + '</button>' + badge('M6') +
      '</div></div>';

    var hiddenBlock = '';
    if (hidden.length) {
      hiddenBlock = '<div class="dlist" style="margin-top:10px"><div class="dgrp">' + esc(t('hiddenSection')) + '</div>' +
        hidden.map(function (device) { return deviceRow(device, true); }).join('') + '</div>';
    }

    return '<section class="sec" id="sec-devices">' +
      secHead('01', 'navDevices', 'DEVICES / F17') +
      '<p class="sub">' + esc(t('devicesN', { n: RP.devices.length })) + ' \u00b7 ' + esc(t('nameLimit')) + '</p>' +
      list + hiddenBlock +
      grp(L('检测', 'Discovery'),
        row(t('devDetected'),
          '<button type="button" class="btn" data-act="rescan">' + esc(t('rescan')) + '</button>' +
          msgHtml('rescan') + msgHtml('wizard'),
          t('addDeviceHint'), 'M6')) +
      '</section>';
  }

  /* ---------------- page 02 · look ---------------- */

  function trayPreview() {
    var form = RP.getPref('trayForm') || 'chip';
    var list = previewDevices(3);
    var band = list.length
      ? list.map(function (device) { return bandItem(device, form); }).join('')
      : '<span class="mini">' + esc(t('noDevices')) + '</span>';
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
      '<p class="sub">' + esc(t('lookSkin')) + ' \u00b7 ' + esc(t('lookTransition')) + ' \u00b7 ' + esc(t('msTransition')) + '</p>' +
      grp(L('任务栏', 'Taskbar'),
        row(t('lookTray'), seg('trayForm', prefs.trayForm, forms),
          forms.map(function (form) { return form[1]; }).join(' / ')) +
        row(t('shownIn'), seg('surfaces', prefs.surfaces,
          [['both', t('surfBoth')], ['taskbar', t('surfTaskbar')], ['tray', t('surfTray')]]),
          L('决定任务栏与托盘各显示什么。', 'Chooses what the taskbar and the tray show.')) +
        row(t('trayGlyphLabel'), sw('toggle', 'trayGlyph', !!prefs.trayGlyph, t('trayGlyphLabel'))) +
        '<div class="row"><div class="rl"><b>' + esc(t('wPreview')) + '</b></div><div class="rc" style="width:100%">' +
        trayPreview() + '</div></div>') +
      grp(L('面板', 'Panel'),
        row(t('lookSkin'), skinsHtml()) +
        '<div class="note">' + esc(L('切换会立即写入偏好，Rust 会用新皮肤重开本窗口——这是预期行为。',
          'Switching writes the preference at once; Rust reopens this window in the new skin — expected.')) + '</div>' +
        row(t('lookOpacity'),
          '<input class="slider" type="range" min="60" max="100" step="1" value="' + esc(prefs.panelOpacity || 92) +
          '" data-act="opacity" aria-label="' + esc(t('lookOpacity')) + '">' +
          '<span class="mini" data-val="opacity">' + esc(prefs.panelOpacity || 92) + '%</span>' + msgHtml('opacity')) +
        row(t('lookDensity'), seg('density', prefs.density,
          [['normal', t('densityNormal')], ['dense', t('densityDense')]]))) +
      grp(L('细节', 'Details'),
        row(t('ringStyle'), seg('ringStyle', prefs.ringStyle,
          [['continuous', t('ringContinuous')], ['segmented', t('ringSegmented')]]),
          L('作用于环形小组件与面板的电量环。', 'Drives the ring widget and the panel ring.')) +
        row(t('pairedName'), sw('toggle', 'pairedName', !!prefs.pairedName, t('pairedName'))) +
        row(t('lookDual'), sw('toggle', 'dualScreen', !!prefs.dualScreen, t('lookDual')),
          L('本机只有一块屏；双屏显示未实机验证。', 'One display on this machine; dual-screen is unverified.'), 'M3')) +
      '</section>';
  }

  /* ---------------- page 03 · widget ---------------- */

  function widgetFormsHtml() {
    var current = RP.getPref('widgetForm') || 'multi';
    var device = previewDevices(1)[0] || null;
    var forms = [['multi', 'wMulti'], ['ring', 'wRing'], ['squircle', 'wSquircle'], ['capsule', 'wCapsule'], ['battery', 'wBattery'], ['digits', 'wDigits']];
    return '<div class="wforms">' + forms.map(function (form) {
      var on = form[0] === current;
      return '<button type="button" class="wform' + (on ? ' on' : '') + '" data-act="widgetForm" data-v="' + form[0] +
        '" aria-pressed="' + (on ? 'true' : 'false') + '">' +
        '<span class="wthumb">' + widgetCard(form[0], device) + '</span>' +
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
    return '<section class="sec" id="sec-widget">' +
      secHead('03', 'navWidget', 'WIDGETS / F14') +
      '<p class="sub">' + esc(L('这里改的每一项立刻作用到桌面小组件；位置由拖拽记住。',
        'Every control here lands on the desktop widget immediately; the position is remembered from the drag.')) + '</p>' +
      grp(L('桌面', 'Desktop'),
        row(t('wShow'),
          '<button type="button" class="sw' + (RP.widgetVisible ? ' on' : '') + '" data-act="widgetToggle" role="switch" aria-checked="' +
          (RP.widgetVisible ? 'true' : 'false') + '" aria-label="' + esc(t('wShow')) + '"><i aria-hidden="true"></i></button>' +
          msgHtml('widget'), t('wShowHint'))) +
      grp(L('形态', 'Form'),
        row(t('wForm'), '<div style="width:100%">' + widgetFormsHtml() + '</div>', t('wDesktopOnly')) +
        row(t('wSize'), seg('widgetSize', prefs.widgetSize,
          [['s', t('sizeS')], ['m', t('sizeM')], ['l', t('sizeL')]]), t('wDragHint'))) +
      grp(L('行为', 'Behaviour'),
        row(t('wLock'), sw('toggle', 'widgetLocked', !!prefs.widgetLocked, t('wLock')),
          prefs.widgetLocked
            ? L('已固定：保持当前位置，不可拖动，点一下仍开面板。', 'Fixed: stays where it is, cannot be dragged, a click still opens the panel.')
            : L('可移动：拖到哪就记到哪。', 'Movable: wherever you drop it is remembered.')) +
        row(L('位置', 'Position'),
          '<button type="button" class="btn" data-act="widgetReset">' + esc(L('回到默认位置', 'Reset position')) + '</button>' +
          msgHtml('widgetPos'),
          L('固定不动时也可以先关掉锁定、拖好再锁上。', 'To place it while fixed: unlock, drag, lock again.')) +
        row(t('wClick'), sw('toggle', 'widgetClickThrough', !!prefs.widgetClickThrough, t('wClick')),
          t('wGrip') + (inert ? ' \u00b7 ' + L('锁定与点穿同时开着时，组件只显示、点不动——要交互先关掉其中一个。',
            'Lock and click-through together make the widget display-only; turn one off to interact.') : '')) +
        row(t('wAnim'), sw('toggle', 'widgetAnim', !!prefs.widgetAnim, t('wAnim')), '') +
        row(t('widgetFilter'), seg('widgetFilter', prefs.widgetFilter,
          [['all', t('filterAll')], ['featured', t('filterFeatured')]]),
          L('只看已固定；为空时组件给出去固定的提示。', 'Featured shows pinned devices only; an empty set says how to add one.')) +
        row(t('displayMode'), seg('displayMode', prefs.displayMode,
          [['card', t('dispCard')], ['taskbar', t('dispTaskbar')], ['right', t('dispRight')], ['icon', t('dispIcon')]]),
          L('卡片窗可拖动并记住位置；任务栏、屏幕右侧、悬浮图标是固定落点，不能拖。',
            'The card is draggable and remembers its place; taskbar, right edge and badge are fixed spots.'))) +
      grp(L('角色', 'Pet'),
        row(t('pet'), petPicker(), t('petHint')) +
        row(t('petImport'),
          '<button type="button" class="btn" data-act="petImport">' + esc(t('petImport')) + '</button>' +
          (RP.petImage() ? '<button type="button" class="btn" data-act="petClear">' + esc(t('petClear')) + '</button>' : '') +
          (RP.petImage() ? '<span class="mini">' + esc(RP.petImage().split(/[\\/]/).pop()) + '</span>' : '') +
          msgHtml('petImport'),
          L('导入 PNG/GIF/WebP/JPEG（≤4 MB）会替换上面的角色；移除后回到像素角色。',
            'PNG/GIF/WebP/JPEG up to 4 MB replaces the character above; removing it restores the pixel pets.')) +
        '<div class="note">' + esc(t('wPreview')) + ' \u2192</div>') +
      '</section>';
  }

  /* ---------------- page 04 · alert ---------------- */

  function renderAlert() {
    var prefs = RP.prefs || {};
    var dndNow = RP.inDnd();
    return '<section class="sec" id="sec-alert">' +
      secHead('04', 'navAlert', 'ALERTS / F20') +
      '<p class="sub">' + esc(t('alertOnce')) + ' \u00b7 ' + esc(t('alertDndHint')) + '</p>' +
      grp(L('低电量', 'Low battery'),
        row(t('alertEnable'), sw('toggle', 'notifyEnabled', !!prefs.notifyEnabled, t('alertEnable')), '', 'M6') +
        row(t('alertThreshold'), seg('threshold', prefs.threshold,
          [[15, '15%'], [20, '20%'], [30, '30%']], 'mono'),
          L('阈值直接决定低电态与曲线高亮。', 'Drives the low state and the chart highlight.')) +
        row(t('alertFull'), sw('toggle', 'fullAlert', !!prefs.fullAlert, t('alertFull')), '', 'M6')) +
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
          '<span class="mini msg">' + esc(dndNow ? t('notifDnd') : L('当前不在免打扰时段', 'Not in quiet hours now')) +
          '</span>' + msgHtml('dnd'),
          t('alertDndHint'))) +
      grp(L('场景', 'Context'),
        row(t('alertGame'), sw('toggle', 'gameDefer', !!prefs.gameDefer, t('alertGame')), t('alertGameHint'), 'M6')) +
      grp(L('测试', 'Test'),
        row(t('alertTest'),
          '<button type="button" class="btn" data-act="testNotify">' + esc(t('alertTest')) + '</button>' +
          msgHtml('test'),
          L('会用当前语言的标题与正文发一条真实通知，并显示成应用内提示。',
            'Sends a real notification using the current language and shows it as an in-app toast.'))) +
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
      '<p class="sub">' + esc(t('readReadOnlyHint')) + '</p>' +
      grp(L('节奏', 'Cadence'),
        row(t('readInterval'), seg('refreshMin', prefs.refreshMin,
          [[1, '1 min'], [5, '5 min'], [15, '15 min'], [30, '30 min']], 'mono'), '', 'M6') +
        row(t('readBoost'), sw('toggle', 'chargeBoost', !!prefs.chargeBoost, t('readBoost')), '', 'M6') +
        row(t('readSleep'), sw('toggle', 'sleepBackoff', !!prefs.sleepBackoff, t('readSleep')), '', 'M6')) +
      grp(L('权限与手动', 'Permission'),
        row(t('readReadOnly'),
          '<div class="ctl-line">' + lockSw(t('readReadOnly'), t('readReadOnlyHint')) +
          '<span class="badge ver">' + esc(t('readOnlyBadge')) + '</span></div>', t('readReadOnlyHint')) +
        row(t('readNow'),
          '<div class="ctl-line"><button type="button" class="btn" data-act="refresh">' + esc(t('refresh')) +
          '</button><span class="mini" data-slot="lastread">' + esc(lastReadText()) + '</span></div>' +
          msgHtml('refresh'),
          L('真实 HID 读数在 M6 接入；现在点只会拿到失败原因，不会给出假数字。',
            'Real HID reads land in M6; right now this only returns the failure reason, never a fake number.'), 'M6')) +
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
      '<p class="sub">' + esc(t('genSingleHint')) + '</p>' +
      grp(L('语言', 'Language'),
        row(t('genLang'), seg('lang', RP.lang, [['zh', t('langZh')], ['en', t('langEn')]]))) +
      grp(L('启动', 'Startup'),
        row(t('genAutostart'), sw('toggle', 'autostart', !!prefs.autostart, t('genAutostart')), '', 'M7') +
        row(t('genStartMin'), sw('toggle', 'startMin', !!prefs.startMin, t('genStartMin')), '', 'M7') +
        row(t('genSingle'), '<div class="ctl-line">' + lockSw(t('genSingle'), t('genSingleHint')) + '</div>',
          '', 'M7')) +
      grp(L('交互', 'Interaction'),
        row(t('genCtrlK'), sw('toggle', 'ctrlK', !!prefs.ctrlK, t('genCtrlK'))) +
        row(t('genReduce'), sw('toggle', 'reduceMotion', !!prefs.reduceMotion, t('genReduce')))) +
      grp(L('诊断', 'Diagnostics'),
        row(t('genExport'),
          '<div class="ctl-line"><button type="button" class="btn" data-act="exportLog">' + esc(t('genExport')) +
          '</button><button type="button" class="btn" data-act="copyDiag">' + esc(t('genCopy')) + '</button>' +
          msgHtml('diag') + '</div>' + msgHtml('exportLog'),
          t('genExportHint'))) +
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
    var series = device ? (RP.history(device, ui.statsRange) || []) : [];
    var empty = !device || isUnknown(device) || !series.length;

    var body;
    if (empty) {
      body = '<div class="statsempty"><b>' + esc(t('statsEmpty')) + '</b><span>' + esc(t('statsEmptyHint')) + '</span></div>';
    } else {
      var sum = 0;
      series.forEach(function (point) { sum += point.value; });
      var avg = Math.round(sum / series.length);
      var peak = peakDevice();
      var perDay = device.drain ? (device.drain * 24) : null;
      body = '<div class="chart" role="img" aria-label="' + esc(t('statsCurve') + ' ' + ui.statsRange + ' \u00d7 ' + avg + '%') + '">' +
        series.map(function (point) {
          return '<i class="' + (point.value <= (RP.getPref('threshold') || 20) ? 'low' : '') + '" style="height:' +
            Math.max(2, Math.min(100, point.value)) + '%" title="' + point.value + '%"></i>';
        }).join('') + '</div>' +
        '<div class="chart-x" aria-hidden="true">' + series.map(function (point, index) {
          return '<span>' + (index === series.length - 1 ? 'TODAY' : 'D-' + (series.length - 1 - index)) + '</span>';
        }).join('') + '</div>' +
        '<div class="stat-grid four">' +
        '<div class="fact"><em>' + esc(t('statsCurve')) + '</em><b>' + avg + '%</b></div>' +
        '<div class="fact"><em>' + esc(t('statsDrain')) + '</em><b>' +
          esc(perDay ? t('statsPerDay', { n: perDay.toFixed(1) }) : '\u2014') + '</b></div>' +
        '<div class="fact"><em>' + esc(t('statsLeft')) + '</em><b class="sm">' +
          esc(RP.remainText(device) || '\u2014') + '</b></div>' +
        '<div class="fact" title="' + esc(L('按耗电速率排序', 'Ranked by drain rate')) + '"><em>' +
          esc(t('statsPeak')) + '</em><b class="sm">' + esc(peak ? RP.nameOf(peak) : '\u2014') + '</b></div>' +
        '</div>';
    }

    var deviceOptions = list.slice(0, 5).map(function (item) {
      return [item.id, brandOf(item).abbr, RP.nameOf(item)];
    });

    return '<section class="sec" id="sec-stats">' +
      secHead('07', 'navStats', 'HISTORY / F23') +
      '<p class="sub">' + esc(t('drained')) + '</p>' +
      '<div class="note warn">' + esc(L('M6 真实读数接入前，曲线来自本机种子快照。',
        'Before real reads land in M6, the curve comes from the local seed snapshot.')) + '</div>' +
      grp(L('范围', 'Range'),
        row(t('statsRange'), seg('statsRange', ui.statsRange, [[7, t('days7')], [14, t('days14')]])) +
        row(t('devices'), deviceOptions.length
          ? seg('statsDev', ui.statsDev, deviceOptions, 'mono', t('devices'))
          : '<span class="mini">' + esc(t('noDevices')) + '</span>',
          device ? RP.nameOf(device) : '')) +
      '<div class="grp">' + body + '</div>' +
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
      '<p class="sub">' + esc(L('本页数字来自本机进程实测；取不到的显示 —。',
        'Every number here is measured on this machine; unreadable ones show —.')) + '</p>' +
      '<div class="stat-grid four" style="margin-top:14px">' +
      '<div class="fact"><em>' + esc(t('aboutVersion')) + '</em><b>' + esc(version) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutSize')) + '</em><b>' + esc(metricText(metrics.exeMb > 0 ? metrics.exeMb : null, ' MB', 1)) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutMem')) + '</em><b>' + esc(metricText(metrics.memMb, ' MB', 1)) + '</b></div>' +
      '<div class="fact"><em>' + esc(t('aboutCpu')) + '</em><b>' + esc(metricText(metrics.cpuPct, '%', 2)) + '</b></div>' +
      '</div>' +
      (ui.metricsError
        ? '<div class="note warn">' + esc(L('进程指标读取失败：', 'Process metrics failed: ')) + esc(ui.metricsError) +
          ' <button type="button" class="link" data-act="metrics" style="background:none">' + esc(L('重试', 'Retry')) + '</button></div>'
        : '') +
      grp(L('承诺', 'Promise'),
        row(t('aboutNet'),
          '<div class="ctl-line"><b style="font:600 12px/1 var(--mono);color:var(--green)">' + esc(t('aboutNetVal')) +
          '</b><span class="mini">' + esc(L('无更新检查、无遥测', 'no update checks, no telemetry')) + '</span></div>',
          t('privacyBody')) +
        row(t('promiseTitle'), '<span class="badge ver">' + esc(t('promiseAudit')) + '</span>', t('promiseBody')) +
        row(t('privacyTitle'), '<span class="mini">' + esc(t('privacyNoNet')) + ' \u00b7 0</span>', t('privacyBody'))) +
      grp(L('版本与参考', 'Version and references'),
        row(t('thanks'),
          '<div class="ctl-line"><button type="button" class="btn" data-act="checkUpdate">' + esc(t('aboutCheck')) +
          '</button>' + msgHtml('update') + '</div>',
          t('aboutRefs'))) +
      grp(L('日志', 'Log'),
        '<div class="row"><div class="rl"><b>' + esc(t('logTitle')) + '</b><span>' + esc(L('最近 20 条',
          'Latest 20 entries')) + '</span></div><div class="rc" style="width:100%">' +
        '<div class="logbox">' + logHtml + '</div>' +
        '<div class="ctl-line" style="margin-top:8px"><button type="button" class="btn" data-act="exportLog">' +
        esc(t('logExport')) + '</button>' + msgHtml('exportLog') + '</div></div></div>') +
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
    var act = active.getAttribute('data-act');
    if (act === 'opacity') return '[data-act="opacity"]';
    if (!act) return null;
    var value = active.getAttribute('data-v');
    if (value == null) return '[data-act="' + act + '"]';
    return '[data-act="' + act + '"][data-v="' + value.replace(/"/g, '\\"') + '"]';
  }

  function render() {
    var lang = RP.lang || 'zh';
    document.documentElement.lang = lang;
    document.body.setAttribute('data-density', RP.getPref('density') || 'normal');
    document.body.classList.toggle('reduce', !!RP.getPref('reduceMotion'));

    brandName.textContent = t('appName');
    closeLabel.textContent = L('关闭', 'Close');
    if (minLabel) minLabel.textContent = L('最小化', 'Minimize');
    kbMove.textContent = L('切换控件', 'Move between controls');
    kbClose.textContent = L('关闭设置', 'Close settings');
    kbCommit.textContent = L('提交改名', 'Commit rename');
    var brandShort = (RP.app && RP.app.short) ? RP.app.short : 'VOV';
    footBrand.innerHTML = '<b>' + esc(brandShort) + '</b> \u00b7 01 VOID \u00b7 ' +
      esc(L('只读 \u00b7 零遥测 \u00b7 不联网', 'read-only \u00b7 zero telemetry \u00b7 offline'));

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
    doc.scrollTop = scroll;
    live.innerHTML = renderLive();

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
    markRail();
    var instant = !!RP.getPref('reduceMotion');
    try {
      doc.scrollTo({ top: Math.max(0, section.offsetTop - 2), behavior: instant ? 'auto' : 'smooth' });
    } catch (error) {
      doc.scrollTop = Math.max(0, section.offsetTop - 2);
    }
  }

  function doRescan() {
    setMsg('rescan', L('正在重新读取本地状态…', 'Re-reading the local state…'), '');
    render();
    RP.reload().then(function () {
      setMsg('rescan', L('已重新读取本地状态：' + RP.visible().length + ' 台。真实 HID 扫描在 M6 接入，当前列表来自本地状态文件。',
        'Re-read local state: ' + RP.visible().length + ' devices. Real HID discovery lands in M6; this list comes from the local state file.'), 'warn');
      render();
    }).catch(function (error) {
      setMsg('rescan', L('重新读取失败：', 'Re-read failed: ') + errText(error), 'err');
      render();
    });
  }

  function doRefresh() {
    setMsg('refresh', L('正在读取…', 'Reading…'), '');
    render();
    RP.refresh().then(function () {
      setMsg('refresh', L('已读取。', 'Read complete.'), '');
      render();
    }).catch(function (error) {
      setMsg('refresh', L('真实 HID 读数在 M6 接入；', 'Real HID reads land in M6; ') + errText(error), 'err');
      render();
    });
  }

  function doTest() {
    setMsg('test', '', '');
    RP.notify('test', null).then(function (notification) {
      pushToast({ kind: 'info', title: notification.title, body: notification.body, muted: notification.muted });
    }).catch(function (error) {
      setMsg('test', L('通知失败：', 'Notification failed: ') + errText(error), 'err');
      render();
    });
  }

  function doExportLog() {
    RP.exportLog().then(function (path) {
      setMsg('exportLog', L('已导出：', 'Exported: ') + String(path), '');
      render();
    }).catch(function (error) {
      setMsg('exportLog', L('导出失败：', 'Export failed: ') + errText(error), 'err');
      render();
    });
  }

  function doCopyDiag() {
    var text = RP.diagText() || '';
    if (!text) {
      setMsg('diag', L('诊断文本为空。', 'Diagnostics are empty.'), 'warn');
      render();
      return;
    }
    copyText(text).then(function () {
      setMsg('diag', t('genCopied'), 'ok');
      render();
    }).catch(function (error) {
      setMsg('diag', L('复制失败：', 'Copy failed: ') + errText(error), 'err');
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

  function doCheckUpdate() {
    setMsg('update', L('本版本没有更新源：不联网检查，也不会自动下载。',
      'No update source in this build: no network check and no automatic download.'), 'warn');
    render();
  }

  function loadMetrics() {
    if (ui.metricsAsked) return;
    ui.metricsAsked = true;
    RP.appMetrics().then(function (metrics) {
      ui.metrics = metrics || null;
      ui.metricsError = null;
      render();
    }).catch(function (error) {
      ui.metricsAsked = false;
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
      case 'density':
        written('density', value);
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
        setMsg('widget', L(next ? '已打开桌面小组件' : '已关闭桌面小组件',
          next ? 'Desktop widget on' : 'Desktop widget off'), 'ok');
        break;
      }
      case 'threshold':
        written('threshold', parseInt(value, 10));
        break;
      case 'refreshMin':
        written('refreshMin', parseInt(value, 10));
        break;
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
        setMsg('wizard', L('适配向导在 M6 接入：真实 HID 抓包与读取器生成还没有后端命令。本页不会写任何设备设置。',
          'The adapt wizard lands in M6: real HID capture and reader generation have no backend command yet. Nothing here writes device settings.'), 'warn');
        render();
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
      case 'rescan':
        doRescan();
        break;
      case 'refresh':
        doRefresh();
        break;
      case 'testNotify':
        doTest();
        break;
      case 'exportLog':
        doExportLog();
        break;
      case 'copyDiag':
        doCopyDiag();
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
      case 'metrics':
        loadMetrics();
        break;
      case 'statsRange':
        ui.statsRange = parseInt(value, 10) === 14 ? 14 : 7;
        render();
        break;
      case 'statsDev':
        ui.statsDev = value;
        render();
        break;
      default:
        break;
    }
  }

  /* ---------------- events ---------------- */

  document.addEventListener('click', function (event) {
    var target = event.target && event.target.closest ? event.target.closest('[data-act]') : null;
    if (!target) return;
    if (target.disabled) return;
    onAction(target.getAttribute('data-act'), target.getAttribute('data-v'));
  });

  document.addEventListener('change', function (event) {
    var target = event.target;
    if (!target || !target.getAttribute) return;
    var act = target.getAttribute('data-act');
    if (act === 'opacity') {
      var opacity = parseInt(target.value, 10);
      if (!(opacity >= 60 && opacity <= 100)) return;
      written('panelOpacity', opacity);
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
    if (target.getAttribute('data-act') === 'opacity') {
      var out = doc.querySelector('[data-val="opacity"]');
      if (out) out.textContent = target.value + '%';
    }
  });

  document.addEventListener('keydown', function (event) {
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
      live.innerHTML = renderLive();
    });
  });

  var ticking = false;
  doc.addEventListener('scroll', function () {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(function () {
      ticking = false;
      var top = doc.scrollTop + 90;
      var current = PAGES[0].id;
      PAGES.forEach(function (page) {
        var section = document.getElementById('sec-' + page.id);
        if (section && section.offsetTop <= top) current = page.id;
      });
      if (current === ui.section) return;
      ui.section = current;
      markRail();
    });
  }, { passive: true });

  /* ---------------- boot ---------------- */

  function boot() {
    render();
    RP.on(function () { render(); });
    loadMetrics();
    // Verification deep link: ?page=widget opens the document at that section.
    var deep = /[?&]page=([a-z]+)/.exec(window.location.search || '');
    if (deep) window.setTimeout(function () { scrollToSection(deep[1]); }, 80);
    // The preview draws its band with the real taskbar theme, not a guess.
    RP.taskbarMetrics().then(function (metrics) {
      if (!metrics) return;
      var changed = false;
      if (metrics.theme && metrics.theme !== ui.bandTheme) { ui.bandTheme = metrics.theme; changed = true; }
      if (metrics.bandWidth && metrics.bandWidth !== ui.bandWidth) { ui.bandWidth = metrics.bandWidth; changed = true; }
      if (metrics.side && metrics.side !== ui.bandSide) { ui.bandSide = metrics.side; changed = true; }
      if (changed) render();
    }).catch(function () {});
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
