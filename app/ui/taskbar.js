/* VOV · taskbar band · native transparent overlay
   The band itself is drawn by vov-band.js (one renderer, and one fitting rule,
   shared with the settings preview), so what the settings claim is what the
   taskbar shows. This file only owns placement: which width the hosted window
   gives us, the theme, and the hover hit map (the chips are display only: a
   press on the band never opens a window, see 0.9.4.0.1.3). */
(function () {
  'use strict';

  var band = document.getElementById('band');
  var tauri = window.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;
  var metrics = null;
  var queryForm = new URLSearchParams(window.location.search).get('form');
  var querySide = new URLSearchParams(window.location.search).get('side') || 'left';
  var queryAlign = new URLSearchParams(window.location.search).get('align') || 'left';
  /* The last painted taskbar ink is cached beside the snapshot: on a dark bar a
     cached light first frame would flash before vov_taskbar_metrics lands. */
  try {
    var cachedInk = window.localStorage.getItem('vov.bandtheme.v1');
    if (cachedInk) {
      var ink = cachedInk.split('|');
      if (ink[0] === 'dark' || ink[0] === 'light') document.body.dataset.theme = ink[0];
      if (ink[1] === '1' || ink[1] === '0') document.body.dataset.fixed = ink[1];
    }
  } catch (error) { /* no storage: keep the light default */ }

  /* Developer hook: one line into the hover log. It only does anything when the
     build was started with --hover-debug, so a normal run costs one rejected
     invoke per render at most (Rust answers without writing). */
  function trace(message) {
    if (!invoke) return;
    try { invoke('vov_hover_trace', { message: String(message) }).catch(function () {}); } catch (error) {}
  }

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }

  function loadMetrics() {
    if (!invoke) return Promise.resolve();
    return invoke('vov_taskbar_metrics').then(function (next) {
      metrics = next || null;
      document.body.dataset.theme = metrics && metrics.theme === 'dark' ? 'dark' : 'light';
      try {
        window.localStorage.setItem('vov.bandtheme.v1',
          (document.body.dataset.theme || 'light') + '|' + (document.body.dataset.fixed === '1' ? '1' : '0'));
      } catch (error) {}
      // "Follow system" off: the band paints each skin's own material, so the
      // ink has a surface of its own instead of sitting on a bar it does not
      // follow. Rust decides, because it also owns the tray palette.
      document.body.dataset.fixed = metrics && metrics.fixed ? '1' : '0';
    }).catch(function () {
      document.body.dataset.theme = 'light';
      document.body.dataset.fixed = '0';
    });
  }

  /* The width the band lays out in, in CSS px. Rust measures the real hosted
     window (outer size / scale factor), i.e. the same box these flex items live
     in, and already returns it in CSS px. The value the host pushes on
     ContentBoundsChanged is only a fallback: it is raw window geometry, and the
     metrics call is the normalised one. */
  function bandWidth() {
    var measured = metrics && Number(metrics.bandWidth);
    if (isFinite(measured) && measured > 0) return measured;
    var pushed = Number(window.__vovTaskbarWidth);
    if (isFinite(pushed) && pushed > 0) return pushed;
    // Before the first metrics round trip, the hosted window's own CSS width is
    // the honest answer; 544 was a guess that clipped a right-side (420px) band.
    if (window.innerWidth > 0) return window.innerWidth;
    return 544;
  }

  /* How wide the drawn row really is, measured from the buttons themselves.
     Deliberately not scrollWidth: the dial's absolutely positioned number and its
     rotated needle reach a few px past the chip box, so scrollWidth reported "the
     row does not fit" for a row that fit perfectly, and the old loop kept
     dropping slots on every pass until one device was left. */
  function drawnWidth() {
    var root = band.querySelector('.vovband') || band;
    var nodes = root.querySelectorAll('.vb');
    var gap = parseFloat(getComputedStyle(root).columnGap) || 0;
    var total = 0;
    for (var i = 0; i < nodes.length; i += 1) total += nodes[i].getBoundingClientRect().width;
    return total + Math.max(0, nodes.length - 1) * gap;
  }
  /* The row may use the band's content box, not its border box. Read the
     padding instead of hard-coding it: taskbar.css owns that number and
     vov-band.js reserves the same 12px as BAND_PAD, so the fit rule and this
     re-measure cannot drift apart. */
  function roomInBand() {
    var style = getComputedStyle(band);
    var pad = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
    return Math.max(0, band.clientWidth - pad);
  }

  /* skinOverride: a vov://skin payload that already names the skin. Validated
     against the roster, so render() can also be handed straight to RP.on as a
     subscriber (whose first argument is a reason string, not a skin). */
  function render(skinOverride) {
    if (!RP || !RP.prefs || !window.VOVBand) return;
    var skin = skinOverride;
    if (VOVBand.skins.indexOf(skin) < 0) skin = RP.getPref('skin');
    if (VOVBand.skins.indexOf(skin) < 0) skin = 'void';
    var form = queryForm || RP.getPref('trayForm');
    if (VOVBand.forms.indexOf(form) === -1) form = 'chip';
    var theme = document.body.dataset.theme === 'dark' ? 'dark' : 'light';
    document.body.classList.toggle('reduce', !!RP.getPref('reduceMotion'));
    document.body.dataset.form = form;
    document.body.dataset.skin = skin;
    document.body.dataset.side = querySide;
    document.body.dataset.align = queryAlign;

    // Per-device membership: a device the user switched off for the taskbar is
    // not in the band even though it is still visible everywhere else. The order
    // is the snapshot order, i.e. the order the user dragged in the panel —
    // pinning decides the slot cap and the panel's tab, not the band order.
    var list = RP.bandScope();
    var width = bandWidth();
    var fitOpts = {
      form: form, skin: skin, width: width, side: querySide, theme: theme, open: true, watermark: true
    };
    var shown = VOVBand.fit(list, fitOpts);
    band.innerHTML = shown.html;
    // Safety net only: the shared slot table carries the widest reading, so this
    // normally passes on the first look. When the font on this machine renders a
    // row wider than the table promises, drop a device until the drawn buttons
    // really fit, instead of clipping the last chip.
    for (var attempt = 0; attempt < 8; attempt += 1) {
      var room = roomInBand();
      if (!room || shown.count <= 1 || drawnWidth() <= room + 0.5) break;
      fitOpts.max = shown.count - 1;
      shown = VOVBand.fit(list, fitOpts);
      band.innerHTML = shown.html;
    }
    band.setAttribute('aria-label', t('taskbar') + ' \u00b7 ' + t('devicesN').replace('{n}', String(list.length)));
    reportHits();
    // Trace-only: proves whether a slow T7 row is the backend or this paint.
    var t7 = list.filter(function (device) {
      return (device.id || '').indexOf('36f9') >= 0;
    })[0];
    if (t7) trace('ui t7 state=' + RP.stateOf(t7) + ' pct=' + RP.fmtPct(t7));
  }

  function tipText(device) {
    if (!device) return '';
    if (RP.stateOf(device) === 'connecting') {
      // No current percentage: the label says what is happening, then what the
      // last real reading was, so the number cannot be mistaken for a live one.
      var last = RP.fmtPct(device);
      var parts = [RP.nameOf(device), t(RP.stateKey(device))];
      if (last !== '\u2014') parts.push(RP.t('lastPct', { n: last }));
      return parts.join(' \u00b7 ');
    }
    var pct = RP.fmtPct(device);
    return RP.nameOf(device) + ' \u00b7 ' + pct + (pct === '\u2014' ? '' : '%') +
      ' \u00b7 ' + t(RP.stateKey(device));
  }
  function reportHits() {
    if (!invoke) {
      trace('no invoke in this page');
      return;
    }
    var rects = [];
    Array.prototype.forEach.call(band.querySelectorAll('.vb[data-id]'), function (el) {
      if (!el.dataset.id) return;
      var rect = el.getBoundingClientRect();
      var device = RP.byId(el.dataset.id);
      rects.push({
        id: el.dataset.id,
        x: rect.left,
        y: rect.top,
        w: rect.width,
        h: rect.height,
        tip: tipText(device),
        state: device ? RP.stateOf(device) : ''
      });
    });
    trace('sending ' + rects.length + ' hits');
    invoke('vov_taskbar_hits', { hits: rects }).catch(function (error) {
      trace('hits rejected: ' + error);
    });
  }

  // Hover is driven by Rust's low-level mouse hook, not by DOM mouse events:
  // the hosted band is transparent to the pointer, so a page mouseleave used to
  // hide the label the moment it appeared. A press on the band no longer opens
  // the panel (0.9.4.0.1.3): the chips report their rectangles for the hover
  // label only, and the pointer keeps hovering the taskbar.

  // A bounds change means the host resized (or moved) the band: re-read the
  // metrics, because the width the fit rule needs comes from Rust, not from the
  // pushed value.
  window.addEventListener('vov-taskbar-bounds', function () { loadMetrics().then(render); });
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
    // A skin write reopens the panel and the settings window, and the band has to
    // become the new skin in place — no host rebuild, no reload. The event's
    // payload is used directly when it names a skin, so the band redraws even if
    // the snapshot has not landed yet; the click map is re-reported either way,
    // because the three skins draw different-sized items.
    tauri.event.listen('vov://skin', function (event) {
      render(typeof event.payload === 'string' ? event.payload : null);
    });
  }

  /* First paint from the cached snapshot, before the bootstrap IPC answers.
     The real snapshot re-renders on RP.ready below; this only removes the empty
     transparent band between window.show() and the first state event. */
  if (RP.cached) {
    try {
      render();
      if (invoke) invoke('vov_boot_mark', { name: 'band-cache-hit' }).catch(function () {});
    } catch (error) { console.warn('cached band render failed', error); }
  }

  RP.ready.then(function () {
    return loadMetrics().then(function () {
      render();
      // Startup evidence: one IPC after the first real frame, so a cold start can
      // be measured from process start to chips on the taskbar. The Rust side
      // only writes it to disk when the boot trace is on.
      requestAnimationFrame(function () {
        requestAnimationFrame(function () {
          if (invoke) invoke('vov_boot_mark', { name: 'band-paint' }).catch(function () {});
        });
      });
      // Every snapshot carries prefs.skin, so a skin switch reaches the band
      // through the same event as a reading; the row is redrawn, not reloaded.
      RP.on(render);
    });
  }).catch(function (error) {
    console.warn('taskbar init failed', error);
  });
})();
