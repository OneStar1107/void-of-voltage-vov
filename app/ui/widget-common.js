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
     at base px and magnified with CSS zoom, so text stays crisp at every size. */
  var BASE = {
    multi: [220, 96],
    ring: [120, 128],
    squircle: [96, 104],
    capsule: [200, 52],
    battery: [120, 56],
    digits: [140, 64]
  };
  var FACTOR = { s: 0.8, m: 1, l: 1.25 };
  var ICON_BOX = 64;
  var PAD = 8;
  var EMBED = /(^|[?&])embed=1(&|$)/.test(location.search);

  var PET_PIX = {
    slime: ['........', '..####..', '.######.', '##.##.##', '########', '.######.', '..####..', '........'],
    ghost: ['..####..', '.######.', '##.##.##', '########', '########', '##.##.##', '##....##', '........'],
    cat:   ['##....##', '###..###', '########', '##.##.##', '########', '.######.', '..####..', '........'],
    robot: ['##....##', '########', '#.####.#', '#.#..#.#', '#.####.#', '########', '.######.', '........']
  };

  var RP = global.RP;
  var invoke = global.__TAURI__ && global.__TAURI__.core && global.__TAURI__.core.invoke;

  function prefs() { return (RP && RP.prefs) || {}; }
  function form() { return prefs().widgetForm || 'multi'; }
  function mode() { return prefs().displayMode || 'card'; }
  function isIcon() { return mode() === 'icon'; }
  function factor() { return FACTOR[prefs().widgetSize] || 1; }
  function featured() { return prefs().widgetFilter === 'featured'; }
  function locked() { return !!prefs().widgetLocked; }
  function clickThrough() { return !!prefs().widgetClickThrough; }
  function anim() { return !!prefs().widgetAnim && !prefs().reduceMotion; }

  function scoped() {
    if (!RP) return [];
    var list = RP.devices.filter(function (d) { return !d.hidden; });
    if (featured()) list = list.filter(function (d) { return d.pinned; });
    return list;
  }
  function primary() {
    var list = scoped();
    for (var i = 0; i < list.length; i += 1) if (list[i].pinned) return list[i];
    return list[0] || null;
  }
  function pct(d) { return d ? RP.fmtPct(d) : '\u2014'; }
  function num(d) { return d && d.battery != null ? d.battery : null; }
  function low(d) { return !!d && d.state === 'low'; }
  function unknown(d) { return !d || d.battery == null || d.state === 'unknown'; }
  function charging(d) { return !!d && d.state === 'charging'; }
  function asleep(d) { return !!d && d.state === 'asleep'; }
  function stateText(d) { return d && d.stateLabel ? d.stateLabel : ''; }
  function name(d) { return d ? RP.nameOf(d) : ''; }
  function abbr(d) { return d && d.brandAbbr ? d.brandAbbr : ''; }
  function typeText(d) { return d && d.typeLabel ? d.typeLabel : ''; }
  function remain(d) { return d && d.remainText ? d.remainText : ''; }
  function fill(d) {
    var v = num(d);
    return v == null ? 0 : Math.max(0, Math.min(100, v));
  }

  /* State classes the CSS hooks onto. Never infer a value: the domain layer
     already decided low/unknown/asleep/charging. */
  function stateClass(d) {
    if (!d) return ' unk';
    if (unknown(d)) return ' unk';
    if (low(d)) return ' low';
    if (charging(d)) return ' charging';
    if (asleep(d)) return ' asleep';
    return '';
  }

  function bolt(size) {
    var px = size || 11;
    return '<svg class="wbolt" width="' + px + '" height="' + px + '" viewBox="0 0 12 12" aria-hidden="true" focusable="false">' +
      '<path d="M6.6.8 2.1 6.6h2.5L4.9 11.2 9.6 5.2H7.1z" fill="currentColor"/></svg>';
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
    var gap = (opts.gap == null ? circ * 0.025 : opts.gap);
    var out = '';
    for (var i = 0; i < 3; i += 1) {
      var start = i * 33.3333;
      var frac = Math.max(0, Math.min(1, (value - start) / 33.3333));
      if (frac <= 0) continue;
      var len = Math.max(0, (third - gap) * frac);
      out += '<circle cx="' + cx + '" cy="' + cy + '" r="' + r + '" fill="none" stroke="' + opts.color +
        '" stroke-width="' + width + '" stroke-linecap="' + (opts.round ? 'round' : 'butt') + '"' +
        ' stroke-dasharray="' + len.toFixed(1) + ' ' + (circ - len).toFixed(1) + '"' +
        ' stroke-dashoffset="' + (-(i * third)).toFixed(1) + '" transform="rotate(-90 ' + cx + ' ' + cy + ')"/>';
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
     AURORA a ribbon of light, PORCELAIN a printed ink line. One switch, so the
     settings picker and the widget cannot show two different characters. */
  function petSvg(id, size) {
    var skin = prefs().skin;
    var style = skin === 'aurora' || skin === 'porcelain' ? skin : 'void';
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

  /* Mood drives the pet: it follows the primary device, the same value the card
     shows. There are no image imports in this milestone. */
  function mood() {
    var d = primary();
    if (!d) return 'none';
    if (asleep(d)) return 'asleep';
    if (charging(d)) return 'charging';
    if (unknown(d)) return 'unknown';
    if (low(d)) return 'low';
    return 'ok';
  }

  function chrome() {
    var p = prefs();
    var list = scoped();
    var d = primary();
    var body = document.body;
    body.className = [
      'w-' + form(),
      'mode-' + mode(),
      'k-' + (p.widgetSize || 'm'),
      locked() ? 'is-locked' : '',
      clickThrough() ? 'is-click' : '',
      p.reduceMotion ? 'motion-off' : '',
      anim() && list.some(charging) ? 'has-charge' : '',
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
    var base = isIcon() ? [ICON_BOX, ICON_BOX] : (BASE[form()] || BASE.multi);
    var k = isIcon() ? 1 : factor();
    stage.style.width = base[0] + 'px';
    stage.style.height = base[1] + 'px';
    stage.style.zoom = k;
    document.body.style.padding = PAD + 'px';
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

  /* Pointer contract: a press that does not move opens the panel, a press that
     moves drags the window (the poll lives in Rust). Locked means no drag at
     all, but a click still opens the panel. */
  function bind(render) {
    if (EMBED) {
      document.body.classList.add('is-embed');
      return;
    }
    document.addEventListener('pointerdown', function (event) {
      if (event.button !== 0) return;
      var target = event.target;
      if (target && target.closest && target.closest('button, a, input')) return;
      var startX = event.clientX;
      var startY = event.clientY;
      if (!locked()) startDrag();
      function up(moveEvent) {
        document.removeEventListener('pointerup', up);
        var dx = Math.abs(moveEvent.clientX - startX);
        var dy = Math.abs(moveEvent.clientY - startY);
        if (dx < 4 && dy < 4) openPanel();
      }
      document.addEventListener('pointerup', up);
    });
    if (RP && RP.subscribe) RP.subscribe(render);
  }

  function boot(render) {
    if (!RP) return;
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
    });
  }

  global.W = {
    EMBED: EMBED,
    BASE: BASE,
    factor: factor,
    form: form,
    mode: mode,
    isIcon: isIcon,
    prefs: prefs,
    scoped: scoped,
    primary: primary,
    pct: pct,
    num: num,
    fill: fill,
    low: low,
    unknown: unknown,
    charging: charging,
    asleep: asleep,
    stateText: stateText,
    stateClass: stateClass,
    name: name,
    abbr: abbr,
    typeText: typeText,
    remain: remain,
    bolt: bolt,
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