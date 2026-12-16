/* ==========================================================================
   VOV · widget runtime (M5)
   Shared data plumbing for the three desktop widget skins. Each skin owns its
   own markup and CSS; this file owns the geometry contract, the device
   selection, the mood of the pixel pet and the pointer behaviour.
   ========================================================================== */
(function (global) {
  'use strict';

  /* Geometry contract: the same table exists in src/widget.rs. The window is
     sized to base * factor + 16px of transparent padding; the stage is laid out
     at base px and magnified with CSS zoom, so text stays crisp at every size.
     Every form now draws up to four slots at once, so each box is sized for the
     fullest case and a quieter one simply centres inside it. */
  var BASE = {
    multi: [220, 120],
    ring: [152, 158],
    squircle: [136, 148],
    capsule: [208, 112],
    battery: [224, 118],
    digits: [190, 110]
  };
 var FACTOR = { s: 0.8, m: 1, l: 1.25 };
 var PAD = 8;
  var EMBED = /(^|[?&])embed=1(&|$)/.test(location.search);
  /* The 8 px around the card exists so the desktop card's shadow has room. A
     preview frame is clipped to its own viewport and carries no shadow (see the
     .is-embed rules in each widget-*.css), so the margin is dropped there: the
     frame then IS the card, and no shadow gets cut into a hard band. */
  var INSET = EMBED ? 0 : PAD;

  var PET_PIX = {
    slime: ['........', '..####..', '.######.', '##.##.##', '########', '.######.', '..####..', '........'],
    ghost: ['..####..', '.######.', '##.##.##', '########', '########', '##.##.##', '##....##', '........'],
    cat:   ['##....##', '###..###', '########', '##.##.##', '########', '.######.', '..####..', '........'],
    robot: ['##....##', '########', '#.####.#', '#.#..#.#', '#.####.#', '########', '.######.', '........']
  };

  /* Embedded preview (?embed=1, used by the settings window's live preview):
     the frame may not get Tauri's global bootstrap, so its own rp.js cannot
     invoke. Same origin, so borrow the host page's already-ready RP: the
     preview then renders from the real snapshot and cannot drift from the
     desktop widget. The swap happens before `var RP` is captured below. */
  if (EMBED && global.parent && global.parent !== global) {
    try {
      /* Always prefer the host page's RP. In a hosted WebView2 frame Tauri may
         still expose __TAURI__ while the IPC channel itself belongs to the top
         document, so "invoke exists" is not proof that this frame can use it;
         borrowing the host's already-ready RP is the one path that cannot
         dead-end in a rejected bootstrap. */
      var hostRP = global.parent.RP;
      if (hostRP && hostRP.ready) global.RP = hostRP;
    } catch (ignored) { /* cross-origin: keep the local one */ }
  }
  var RP = global.RP;
  var invoke = global.__TAURI__ && global.__TAURI__.core && global.__TAURI__.core.invoke;

  /// A widget that cannot boot used to be a transparent window with no clue.
  /// Surface the error in the window itself (and in the OS title, which a
  /// screenshot of the window also shows) instead of failing silently.
  function bootError(error) {
    var message = String(error && (error.stack || error.message) || error || 'E_WIDGET_BOOT');
    try { document.title = 'VOV widget error: ' + message; } catch (ignored) {}
    var stage = document.getElementById('stage');
    if (stage) {
      stage.style.cssText = 'display:block;width:auto;height:auto;padding:8px;background:#111;color:#fff;' +
        'font:10px/1.4 Consolas,monospace;white-space:pre-wrap;overflow:hidden;';
      stage.textContent = 'WIDGET ERROR\n' + message;
    }
  }
  global.addEventListener('error', function (event) {
    if (event && event.message) bootError(event.message);
  });
  global.addEventListener('unhandledrejection', function (event) {
    bootError(event && event.reason);
  });

  function prefs() { return (RP && RP.prefs) || {}; }
  /* ?form=<form> pins one form for a single frame. The settings window uses it
     to show the six choices as the real page instead of a hand-drawn thumbnail,
     which is the only way the chooser cannot drift from the widget it chooses.
     Without the query string it is empty and the preference decides, so the
     desktop widget is unaffected. */
  var FORM_OVERRIDE = (function () {
    var m = /[?&]form=(multi|ring|squircle|capsule|battery|digits)(&|$)/.exec(location.search);
    return m ? m[1] : '';
  })();
 function form() { return FORM_OVERRIDE || prefs().widgetForm || 'multi'; }
 function formPinned() { return !!FORM_OVERRIDE; }
  function mode() { return prefs().displayMode || 'card'; }
 function factor() { return FACTOR[prefs().widgetSize] || 1; }
  function featured() { return prefs().widgetFilter === 'featured'; }
  function locked() { return !!prefs().widgetLocked; }
  function clickThrough() { return !!prefs().widgetClickThrough; }
  function anim() { return !!prefs().widgetAnim && !prefs().reduceMotion; }

  function scoped() {
    if (!RP) return [];
    /* A sleeping device keeps its slot: the vendor app put it to sleep, not the
       user, and the last level it reported is still the last thing anyone knew.
       Only a device with no level at all stays out — there is nothing honest to
       draw for it. widgetShow is the widget's own whitelist, set per device in
       the settings; it is a separate switch from the taskbar's pinned, so a
       device can sit on the desktop without being pinned for the band. The four
       slots are the shape every form draws, so the slice lives here once. */
    /* The scope lives in RP.widgetSlots so the settings preview and its device
       count cannot filter differently from the window they preview. rp.js is
       loaded before this file on every widget page, so the helper is always
       there. */
    return RP.widgetSlots(null, 4);
  }
  function primary() {
    var list = scoped();
    for (var i = 0; i < list.length; i += 1) if (list[i].pinned) return list[i];
    return list[0] || null;
  }
  /* The waiting state: the last level is a memory, so the widget prints three
     dots (a fixed glyph, because this surface is a still instrument) and every
     consumer below suppresses the stale number, the ring fill and the mark. */
  function waiting(d) { return !!d && d.state === 'connecting'; }
  function pct(d) {
    if (waiting(d)) return '\u00b7\u00b7\u00b7';
    return d ? RP.fmtPct(d) : '\u2014';
  }
  function num(d) { return d && d.battery != null ? d.battery : null; }
  function low(d) { return !!d && d.state === 'low'; }
  function unknown(d) { return !d || d.battery == null || d.state === 'unknown' || waiting(d); }
  /* Every charge claim below reads the Rust verdict on device.power, never the
     legacy boolean and never a reading of its own. Only "charging" is charging;
     "fullOnPower" is full (a device at 100% on power may be float-charging,
     which is a different claim); a missing field makes no claim. */
  function power(d) { return (d && d.power) || 'unknown'; }
  function charging(d) { return power(d) === 'charging'; }
  function full(d) { return power(d) === 'fullOnPower'; }
  function asleep(d) { return !!d && d.state === 'asleep'; }
  function stateText(d) {
    if (!d) return '';
    /* Wired-only is a state, not a power verdict: the power layer may still
       say unknown/off-power, so never let its label overwrite 有线供电. */
    if (wired(d)) return d.stateLabel || '';
    return d.powerLabel || d.stateLabel || '';
  }
  /* Wired-only: USB-powered, no battery to measure. ∞ is the figure; the plug
     glyph and the cold accent carry the meaning, and there is never a % unit. */
  function wired(d) { return !!d && d.state === 'wired'; }
  /* The short status word a four-slot unit prints under its figure. It reads the
     same state key the panel reads, never a verdict of the widget's own, and the
     waiting state keeps its verb instead of falling back to a dash. A page
     without i18n answers the dash, not invented text. */
  function stateWord(d) {
    if (!d) return '\u2014';
    var key = waiting(d) ? 'stConnecting' : (d.stateKey || 'stUnknown');
    try { return RP.t(key); } catch (error) { return '\u2014'; }
  }
  function name(d) { return d ? RP.nameOf(d) : ''; }
  function abbr(d) { return d && d.brandAbbr ? d.brandAbbr : ''; }
  function typeText(d) { return d && d.typeLabel ? d.typeLabel : ''; }
  function remain(d) { return d && d.remainText ? d.remainText : ''; }
  function fill(d) {
    if (waiting(d)) return 0;
    if (wired(d)) return 100;
    var v = num(d);
    return v == null ? 0 : Math.max(0, Math.min(100, v));
  }

  /* State classes the CSS hooks onto. Never infer a value: the domain layer
     already decided low/unknown/asleep/charging. */
  function stateClass(d) {
    if (!d) return ' unk';
    if (waiting(d)) return ' connecting';
    if (d.state === 'wired') return ' wired';
    if (unknown(d)) return ' unk';
    if (low(d)) return ' low';
    if (charging(d)) return ' charging';
    if (full(d)) return ' full';
    if (asleep(d)) return ' asleep';
    return '';
  }

  function bolt(size) {
    var px = size || 11;
    return '<svg class="wbolt" width="' + px + '" height="' + px + '" viewBox="0 0 12 12" aria-hidden="true" focusable="false">' +
      '<path d="M6.6.8 2.1 6.6h2.5L4.9 11.2 9.6 5.2H7.1z" fill="currentColor"/></svg>';
  }

  /* Full is a different shape, not a different colour of bolt: a solid check,
     so the row says "at the top" without a word and without implying a process
     nobody can observe. */
  function check(size) {
    var px = size || 10;
    return '<svg class="wcheck" width="' + px + '" height="' + px + '" viewBox="0 0 12 12" aria-hidden="true" focusable="false">' +
      '<path d="M2.2 6.4 4.9 9.1 9.8 2.9" fill="none" stroke="currentColor" stroke-width="1.9" ' +
      'stroke-linecap="round" stroke-linejoin="round"/></svg>';
  }
  function plug(size) {
    var px = size || 10;
    return '<svg class="wplug" width="' + px + '" height="' + px + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" ' +
      'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">' +
      '<path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v4"/></svg>';
  }

  /* A dark lamp: the same shape as a lit state mark, drawn hollow, for a device
     whose level is a memory rather than a measurement. */
  function lamp(size) {
    var px = size || 10;
    return '<svg class="wsleep" width="' + px + '" height="' + px + '" viewBox="0 0 12 12" aria-hidden="true" focusable="false">' +
      '<circle cx="6" cy="6" r="3.1" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>';
  }

  /* Three ink dots: the still form of the taskbar's waiting signal. */
  function waitMark(px) {
    var size = px || 10;
    var step = size * 0.28;
    var out = '<svg class="wwait" width="' + size + '" height="' + size + '" viewBox="0 0 12 12" aria-hidden="true" focusable="false">';
    for (var i = 0; i < 3; i += 1) {
      out += '<circle cx="' + (6 - step + i * step).toFixed(2) + '" cy="6" r="1.15" fill="currentColor"/>';
    }
    return out + '</svg>';
  }

  /* One mark per row: bolt while charging, check while full, a dark lamp while
     asleep, a dot trio while waiting, nothing else. The order follows stateClass, so a row and its mark
     cannot disagree about which claim wins. */
  function mark(d, px) {
    if (waiting(d)) return waitMark(px);
    if (wired(d)) return plug(px);
    if (charging(d)) return bolt(px);
    if (full(d)) return check(px);
    if (asleep(d)) return lamp(px);
    return '';
  }

  /* Three-arc ring: the ringStyle preference's "segmented" variant. Each third
     fills in turn, so 40% lights the first third plus a sliver of the second. */
  function ringSegments(value, opts) {
    var r = opts.r;
    var cx = opts.cx;
    var cy = opts.cy;
    var width = opts.width;
    var circ = 2 * Math.PI * r;
    var third = circ / 3;
    /* 8 degrees of daylight between arcs: any tighter and the three pieces read
       as one ring on the light skins. */
    var gap = (opts.gap == null ? circ * 8 / 360 : opts.gap);
    var span = Math.max(0, third - gap);
    /* Each third gets its own pale track first. Without it the arcs sit on the
       card's own paper (white on white for AURORA) and the ring looks absent. */
    var track = opts.track || 'rgba(255,255,255,.18)';
    var out = '';
    for (var i = 0; i < 3; i += 1) {
      var start = i * 33.3333;
      var frac = Math.max(0, Math.min(1, (value - start) / 33.3333));
      /* Each arc is rotated to its own start (12 o'clock + i*120 + half the gap)
         rather than shifted with dashoffset, so a fill always begins exactly
         where its own track begins. */
      var rot = 'rotate(' + (-90 + i * 120 + 4).toFixed(2) + ' ' + cx + ' ' + cy + ')';
      out += '<circle cx="' + cx + '" cy="' + cy + '" r="' + r + '" fill="none" stroke="' + track +
        '" stroke-width="' + width + '" stroke-linecap="butt"' +
        ' stroke-dasharray="' + span.toFixed(1) + ' ' + (circ - span).toFixed(1) + '"' +
        ' transform="' + rot + '"/>';
      var len = span * frac;
      if (len <= 0.2) continue;
      out += '<circle cx="' + cx + '" cy="' + cy + '" r="' + r + '" fill="none" stroke="' + opts.color +
        '" stroke-width="' + width + '" stroke-linecap="' + (opts.round ? 'round' : 'butt') + '"' +
        ' stroke-dasharray="' + len.toFixed(1) + ' ' + (circ - len).toFixed(1) + '"' +
        ' transform="' + rot + '"/>';
    }
    return out;
  }

  /// A custom pet is one picture shown in a small corner: it is fetched once as
  /// a data URL and cached for this widget session, so a state broadcast does not
  /// carry the bytes again.
  var customPetSrc = '';
  var customPetPath = '';

  function petImage() {
    if (!RP || !RP.petImage || !RP.petImage()) return '';
    return customPetSrc;
  }

  function syncPetImage(done) {
    var path = (RP && RP.petImage) ? RP.petImage() : '';
    if (path === customPetPath) return;
    customPetPath = path;
    customPetSrc = '';
    if (!path || !invoke) return;
    invoke('vov_pet_data').then(function (src) {
      if (src) {
        customPetSrc = src;
        if (done) done();
      }
    }).catch(function () {});
  }

  /* The pet is drawn by the skin's own language (see vov-pets.js): VOID pixels,
     AURORA a ribbon of light, PORCELAIN a printed ink line. The page passes its
     own skin id, so a skin switch that lands mid-broadcast can never draw the
     character with the previous skin's brush; the preference is only a fallback
     for a page that did not say who it is. */
  function petSvg(id, size, skin) {
    var own = skin === 'aurora' || skin === 'porcelain' || skin === 'void' ? skin : '';
    var pref = prefs().skin;
    var style = own || (pref === 'aurora' || pref === 'porcelain' ? pref : 'void');
    var px = size || 24;
    if (global.VOVPets) return global.VOVPets.svg(id || 'slime', style, px);
    var grid = PET_PIX[id] || PET_PIX.slime;
    var cell = 2;
    var cells = '';
    for (var y = 0; y < grid.length; y += 1) {
      for (var x = 0; x < 8; x += 1) {
        if (grid[y][x] === '#') {
          cells += '<rect x="' + (x * cell) + '" y="' + (y * cell) + '" width="' + cell + '" height="' + cell + '"/>';
        }
      }
    }
    return '<svg viewBox="0 0 16 16" width="' + px + '" height="' + px +
      '" shape-rendering="crispEdges" aria-hidden="true" focusable="false" fill="currentColor">' + cells + '</svg>';
  }

  /* Mood drives the pet: it reads the same verdict the card does, from
     device.power. A device that stopped answering sits in the dormant pose;
     "we cannot tell" gets its own face so it is never mistaken for "not
     charging". There are no image imports in this milestone. */
  function mood() {
    var d = primary();
    if (!d) return 'none';
    if (wired(d)) return 'ok';
    var p = power(d);
    if (asleep(d) || p === 'offline') return 'asleep';
    if (p === 'charging') return 'charging';
    if (p === 'fullOnPower') return 'full';
    if (p === 'unknown' || unknown(d)) return 'unknown';
    if (low(d)) return 'low';
    return 'ok';
  }

  function chrome() {
    var p = prefs();
    var list = scoped();
    var d = primary();
    var body = document.body;
    /* One percent number drives how much of the card ground is painted over
       the wallpaper. The window itself is already transparent; 100% keeps the
       familiar solid card, lower values let the desktop show through. */
    var opacity = typeof p.widgetOpacity === 'number' ? p.widgetOpacity : 72;
    opacity = Math.max(20, Math.min(100, opacity));
    document.documentElement.style.setProperty('--w-alpha', String(opacity / 100));
    /* has-pet gates the room reserved for the character: without it every form
       paid 22px for a pet that was never drawn and clipped its own name. */
    var petOn = !!((RP && RP.petImage && RP.petImage()) || (p.pet && p.pet !== 'none'));
    body.className = [
      'w-' + form(),
      'mode-' + mode(),
      'k-' + (p.widgetSize || 'm'),
      /* Every paint rewrites body.className. is-embed was added once in bind()
         and was wiped by the very next state broadcast, so the embed rules
         (no shadow, no glass blur, flush frame) stopped applying after the
         first update - which is why the cut shadow was still visible in the
         preview. It belongs in this list, not in a one-off add. */
      EMBED ? 'is-embed' : '',
      locked() ? 'is-locked' : '',
      clickThrough() ? 'is-click' : '',
      p.reduceMotion ? 'motion-off' : '',
      anim() && list.some(charging) ? 'has-charge' : '',
      petOn ? 'has-pet' : '',
      list.length ? '' : 'is-empty',
      d ? 'mood-' + mood() : 'mood-none'
    ].join(' ').replace(/\s+/g, ' ').trim();
    return { list: list, device: d };
  }

  /* Size the stage to the form's base geometry and magnify it. Called on every
     state change because form and size can both move while the page is open. */
  function layout() {
    var stage = document.getElementById('stage');
    if (!stage) return;
    var base = BASE[form()] || BASE.multi;
    var k = factor();
    stage.style.width = base[0] + 'px';
    stage.style.height = base[1] + 'px';
    stage.style.zoom = k;
    document.body.style.padding = INSET + 'px';
    document.documentElement.style.setProperty('--k', String(k));
  }

  function openPanel() {
    if (!invoke) return;
    invoke('vov_widget_open_panel').catch(function () {});
  }

  function startDrag() {
    if (!invoke) return;
    invoke('vov_widget_drag').catch(function () {});
  }

  /* Pointer contract: a press that stays inside a 4 px slop is a click and
     opens the panel on release. Moving past the slop turns it into a drag (the
     poll lives in Rust); a drag never opens the panel, wherever it ends. Locked
     means no drag at all, but a click still opens the panel. */
  var DRAG_SLOP = 4;
 function bind(render) {
   if (EMBED) {
     // The embedded preview still subscribes: it borrows the host page's RP
     // (see the shim above), so a reading change repaints the preview without
     // the settings page having to reload the frame.
     document.body.classList.add('is-embed');
     if (RP && RP.subscribe) RP.subscribe(render);
     return;
   }
    var endGesture = null;
   document.addEventListener('pointerdown', function (event) {
     if (event.button !== 0) return;
     var target = event.target;
     if (target && target.closest && target.closest('button, a, input')) return;
      if (endGesture) endGesture();
     var startX = event.clientX;
     var startY = event.clientY;
      var dragged = false;
      function cleanup() {
        document.removeEventListener('pointermove', move);
        document.removeEventListener('pointerup', up);
        document.removeEventListener('pointercancel', cancel);
        global.removeEventListener('blur', cancel);
        if (endGesture === cleanup) endGesture = null;
      }
      function move(moveEvent) {
        if (dragged) return;
        if (Math.abs(moveEvent.clientX - startX) < DRAG_SLOP &&
            Math.abs(moveEvent.clientY - startY) < DRAG_SLOP) return;
        dragged = true;
        if (!locked()) startDrag();
      }
      function up() {
        cleanup();
        if (!dragged) openPanel();
      }
      function cancel() {
        cleanup();
      }
      endGesture = cleanup;
      document.addEventListener('pointermove', move);
     document.addEventListener('pointerup', up);
      document.addEventListener('pointercancel', cancel);
      global.addEventListener('blur', cancel);
   });
   if (RP && RP.subscribe) RP.subscribe(render);
 }

  function boot(render) {
    if (!RP) return;
    /* The widget window is created after the taskbar band, so its document can
       still be waiting for the bootstrap IPC when the desktop appears. Paint the
       cached read first; RP.ready repaints with the authoritative snapshot. */
    if (RP.cached) {
      try {
        layout();
        chrome();
        render();
        window.requestAnimationFrame(function () {
          window.requestAnimationFrame(function () {
            if (RP.bootMark) RP.bootMark('widget-paint-cached');
          });
        });
      } catch (error) { console.warn('cached widget render failed', error); }
    }
    RP.ready.then(function () {
      function paint() {
        syncPetImage(paint);
        layout();
        chrome();
        render();
      }
      layout();
      chrome();
      render();
      window.requestAnimationFrame(function () {
        window.requestAnimationFrame(function () {
          if (RP.bootMark) RP.bootMark('widget-paint');
        });
      });
      syncPetImage(function () { render(); });
      if (global.__TAURI__ && global.__TAURI__.event) {
        global.__TAURI__.event.listen('vov://widget-shown', function () {
          layout();
          render();
        });
      }
      bind(function () { layout(); chrome(); render(); });
    }).catch(function (error) {
      console.error(error);
      bootError(error);
    });
  }

  global.W = {
    EMBED: EMBED,
    BASE: BASE,
   SIZES: FACTOR,
   pad: INSET,
   factor: factor,
   form: form,
   formPinned: formPinned,
   mode: mode,
   prefs: prefs,
    scoped: scoped,
    primary: primary,
    pct: pct,
    num: num,
    fill: fill,
    low: low,
    unknown: unknown,
    power: power,
    charging: charging,
    full: full,
    asleep: asleep,
    waiting: waiting,
    stateText: stateText,
    stateWord: stateWord,
    stateClass: stateClass,
    name: name,
    abbr: abbr,
    typeText: typeText,
    remain: remain,
    bolt: bolt,
    check: check,
    plug: plug,
    lamp: lamp,
    waitMark: waitMark,
    mark: mark,
    wired: wired,
    ringSegments: ringSegments,
    petSvg: petSvg,
    petImage: petImage,
    syncPetImage: syncPetImage,
    mood: mood,
    chrome: chrome,
    layout: layout,
    openPanel: openPanel,
    startDrag: startDrag,
    bind: bind,
    boot: boot,
    featured: featured,
    locked: locked,
    clickThrough: clickThrough
  };
})(window);
