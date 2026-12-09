/* VOV · AURORA panel · structure follows design/rebuilt/02-aurora.html */
(function () {
  'use strict';

  var panel = document.getElementById('panel');
  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var title = document.getElementById('title');
  var count = document.getElementById('count');
  var foot = document.getElementById('foot');
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');

  var filterPinned = false;
  var query = '';
  var focusId = null;

  var IC = {
    mouse: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><rect x="7" y="2.5" width="10" height="19" rx="5"/><path d="M12 2.5v6"/></svg>',
    keyboard: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><rect x="2" y="6.5" width="20" height="11" rx="2.6"/><path d="M6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M7 14h10"/></svg>',
    headset: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M4 14v-1.5a8 8 0 0 1 16 0V14"/><rect x="2.5" y="12.5" width="4" height="7.5" rx="2"/><rect x="17.5" y="12.5" width="4" height="7.5" rx="2"/></svg>',
    gamepad: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M7 8h10a4.5 4.5 0 0 1 4.4 5.4l-.6 3.4A2.8 2.8 0 0 1 16 18.4l-1.7-1.9h-4.6L8 18.4a2.8 2.8 0 0 1-4.8-1.6l-.6-3.4A4.5 4.5 0 0 1 7 8Z"/><path d="M8 11.5v3M6.5 13h3M16 12h.01M18 14h.01"/></svg>',
    receiver: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><rect x="2.5" y="9" width="19" height="8" rx="2.5"/><path d="M8 6.2c1.1-1.2 2.5-1.8 4-1.8s2.9.6 4 1.8"/><path d="M10 8.4c.6-.5 1.2-.8 2-.8s1.4.3 2 .8"/></svg>'
  };

  function t(key, vars) { return RP.t(key, vars); }
  function hide() { RP.hidePanel().catch(function () {}); }
  function pct(device) { return RP.fmtPct(device); }

  function starSvg(pop) {
    return '<svg class="star' + (pop ? ' flash' : '') + '" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2.6l2.8 5.8 6.4.9-4.6 4.5 1.1 6.3L12 17.2 6.3 20.1l1.1-6.3L2.8 9.3l6.4-.9z"/></svg>';
  }
  function plusSvg() {
    return '<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
  }
  function boltSvg() {
    return '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M13.6 2 5 13.4h4.9L8.7 22 19 10.6h-5.2L13.6 2Z" fill="url(#auBoltG)"/></svg>';
  }
  function checkSvg() {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5l4 4L19 6.5"/></svg>';
  }
  function mark(device) {
    if (device.state === 'charging') return '<span class="au-mk bolt" aria-hidden="true">' + boltSvg() + '</span>';
    if (device.state === 'full') return '<span class="au-mk chk" aria-hidden="true">' + checkSvg() + '</span>';
    if (device.state === 'asleep') return '<span class="au-mk glyph" aria-hidden="true">·</span>';
    return '';
  }

  function typeIcon(device) {
    var brand = RP.brandOf(device);
    return '<span style="color:' + brand.color + '">' + (IC[device.type] || IC.receiver) + '</span>';
  }

  function filtered() {
    var text = query.trim().toLowerCase();
    var source = filterPinned ? RP.pinned() : RP.visible();
    var result = source.filter(function (device) {
      if (!text) return true;
      var brand = RP.brandOf(device);
      return [RP.nameOf(device), brand.abbr, brand.en, RP.typeLabel(device)]
        .join(' ').toLowerCase().indexOf(text) !== -1;
    });
    result.sort(function (a, b) { return (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0); });
    return result;
  }

  function card(device) {
    var s = device.state;
    var cls = [];
    if (device.pinned) cls.push('on');
    if (s === 'charging' || s === 'full') cls.push('chg');
    if (s === 'asleep') cls.push('sleep');
    if (s === 'unknown') cls.push('unk');
    if (s === 'low') cls.push('low');
    var value = pct(device);
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'devcard ' + cls.join(' ');
    button.style.setProperty('--bc', RP.brandOf(device).color);
    button.dataset.id = device.id;
    button.tabIndex = 0;
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.setAttribute('aria-label', RP.nameOf(device) + ' · ' + value + (value === '\u2014' ? '' : '%') + ' · ' + t(device.stateKey));
    button.innerHTML =
      (device.pinned ? starSvg(false) : '<span class="pinplus" aria-hidden="true">' + plusSvg() + '</span>') +
      '<span class="dcicon">' + typeIcon(device) + '</span>' +
      '<span class="dcpct">' + value + (value === '\u2014' ? '' : '<i>%</i>') + '</span>' +
      '<span class="au-line"><span class="dcname">' + RP.escape(RP.nameOf(device)) + '</span>' + mark(device) + '</span>';
    button.addEventListener('focus', function () { focusId = device.id; });
    button.addEventListener('click', function (event) {
      event.stopPropagation();
      focusId = device.id;
      RP.pin(device.id, !device.pinned).catch(function (error) {
        count.textContent = String(error && error.message ? error.message : error);
      });
    });
    return button;
  }

  // M4: appearance prefs are read on every snapshot, not baked into CSS.
  function applyLook() {
    var prefs = RP.prefs || {};
    var opacity = parseInt(prefs.panelOpacity, 10);
    if (isNaN(opacity)) opacity = 92;
    opacity = Math.max(60, Math.min(100, opacity)) / 100;
    document.documentElement.style.setProperty('--panel-op', String(opacity));
    // Three accent cuts, same palette as the AURORA prototype (PRD §6.5 外观).
    var accents = ['#6e8bff', '#9b7bff', '#ff7ba9'];
    var accent = accents[parseInt(prefs.panelAccent, 10)];
    document.documentElement.style.setProperty('--accent', accent || accents[0]);
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
    document.body.classList.toggle('dense', prefs.density === 'dense');
  }

  function render() {
    applyLook();
    document.documentElement.lang = RP.lang;
    panel.setAttribute('aria-label', t('panel'));
    title.textContent = t('panel');
    count.textContent = t('devicesN', { n: RP.visible().length });
    foot.textContent = t('pinnedN', { n: RP.pinned().length });
    search.setAttribute('aria-label', t('search'));
    search.placeholder = t('search');
    refresh.setAttribute('aria-label', t('refresh'));
    refresh.title = t('refresh');
    close.setAttribute('aria-label', t('close'));
    close.title = t('close');

    var devices = filtered();
    list.textContent = '';
    if (!devices.length) {
      var empty = document.createElement('div');
      empty.className = 'pempty';
      var b = document.createElement('b');
      b.textContent = query ? t('searchEmpty') : t('noDevices');
      var span = document.createElement('span');
      span.textContent = query ? '' : t('noDevicesHint');
      empty.appendChild(b);
      empty.appendChild(span);
      list.appendChild(empty);
    } else {
      devices.forEach(function (device) { list.appendChild(card(device)); });
    }

    if (focusId) {
      var next = list.querySelector('[data-id="' + focusId + '"]');
      if (next) next.focus();
    } else {
      list.scrollTop = 0;
    }
  }

  close.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
  panel.addEventListener('click', function (event) {
    if (event.target === panel || event.target === list) hide();
  });
  document.body.addEventListener('click', function (event) {
    if (event.target === document.body) hide();
  });
  search.addEventListener('input', function () {
    query = search.value;
    focusId = null;
    render();
  });
  document.getElementById('settings').addEventListener('click', function (event) {
    event.stopPropagation();
    RP.showSettings().catch(function (error) {
      count.textContent = String(error && error.message ? error.message : error);
    });
  });
  refresh.addEventListener('click', function () {
    refresh.classList.add('busy');
    RP.reload().then(render).catch(function (error) {
      count.textContent = String(error && error.message ? error.message : error);
    }).then(function () {
      refresh.classList.remove('busy');
    });
  });

  document.addEventListener('keydown', function (event) {
    var key = event.key;
    if (key === 'Escape') { event.preventDefault(); hide(); return; }
    if ((event.ctrlKey || event.metaKey) && key.toLowerCase() === 'k' && RP.getPref('ctrlK') !== false) {
      event.preventDefault(); search.focus(); search.select(); return;
    }
    if (key === 'ArrowDown' || key === 'ArrowUp' || key === 'ArrowLeft' || key === 'ArrowRight') {
      var cards = Array.prototype.slice.call(list.querySelectorAll('.devcard'));
      if (!cards.length) return;
      event.preventDefault();
      var current = cards.indexOf(document.activeElement);
      var step = (key === 'ArrowDown' || key === 'ArrowRight') ? 1 : -1;
      var next = current === -1 ? (step > 0 ? 0 : cards.length - 1) : Math.max(0, Math.min(cards.length - 1, current + step));
      cards[next].focus();
    }
  });

  RP.ready.then(function () {
    RP.on(render);
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      render();
    });
    RP.onPanelFilter(function (value) {
      filterPinned = !!value;
      focusId = null;
      render();
    });
    RP.panelFilter().then(function (value) {
      filterPinned = !!value;
      render();
    }).catch(function () { render(); });
  }).catch(function (error) {
    count.textContent = String(error && error.message ? error.message : error);
  });
})();
