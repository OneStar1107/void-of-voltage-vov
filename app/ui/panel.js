/* VOV · M2 panel. All data and derived values come from RP (Rust snapshot). */
(function () {
  'use strict';

  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var title = document.getElementById('title');
  var count = document.getElementById('count');
  var stale = document.getElementById('stale');
  var pinnedLine = document.getElementById('pinned');
  var hint = document.getElementById('hint');
  var close = document.getElementById('close');
  var backdrop = document.getElementById('backdrop');
  var sheet = document.getElementById('sheet');

  var filterPinned = false;
  var query = '';
  var focusId = null;

  function t(key, vars) { return RP.t(key, vars); }

  function hide() {
    RP.hidePanel().catch(function () { /* the shell is already gone */ });
  }

  function typeIcon(type) {
    var paths = {
      mouse: '<rect x="5" y="1.5" width="6" height="13" rx="3"></rect><path d="M8 2v4"></path>',
      keyboard: '<rect x="1.5" y="4" width="13" height="8" rx="1.5"></rect><path d="M3.5 6h1M6.5 6h1M9.5 6h1M12 6h.5M4 8.5h.5M7 8.5h2M10.5 8.5h1.5"></path>',
      headset: '<path d="M2.5 9V8a5.5 5.5 0 0 1 11 0v1"></path><rect x="1" y="8.5" width="3" height="5" rx="1"></rect><rect x="12" y="8.5" width="3" height="5" rx="1"></rect>',
      gamepad: '<path d="M4.5 4.5h7A3.5 3.5 0 0 1 15 8v2a3 3 0 0 1-3 3H12l-1.5-2h-3L6 13H4a3 3 0 0 1-3-3V8a3.5 3.5 0 0 1 3.5-3.5Z"></path><path d="M5 7v3M3.5 8.5h3M11 7.5h.01M13 9.5h.01"></path>',
      receiver: '<rect x="5" y="1.5" width="6" height="4" rx="1"></rect><path d="M6.5 5.5v1h3v-1M6 7.5h4v6H6z"></path>'
    };
    var body = paths[type] || '<circle cx="8" cy="8" r="5"></circle><path d="M8 6v2.5M8 11h.01"></path>';
    return '<svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">' + body + '</svg>';
  }

  function rowFor(device, index) {
    var pct = RP.fmtPct(device);
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'prow' + (device.state === 'low' ? ' low' : '') +
      (device.state === 'charging' ? ' charging' : '') +
      (device.state === 'asleep' ? ' asleep' : '') +
      (device.state === 'unknown' ? ' unk' : '');
    button.dataset.id = device.id;
    button.tabIndex = index === 0 ? 0 : -1;
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.setAttribute('aria-label', RP.nameOf(device) + ' · ' + pct + ' · ' + t(device.stateKey) + ' · ' + t('devPinned'));

    if (device.pinned) {
      var mark = document.createElement('span');
      mark.className = 'pinmark';
      button.appendChild(mark);
    }

    var logo = document.createElement('span');
    logo.className = 'lg';
    logo.style.color = device.brandColor || 'var(--mut)';
    logo.innerHTML = typeIcon(device.type);
    button.appendChild(logo);

    var name = document.createElement('span');
    name.className = 'pn';
    var strong = document.createElement('b');
    strong.textContent = RP.nameOf(device);
    name.appendChild(strong);

    var sub = document.createElement('span');
    var bits = [device.typeLabel, t(device.stateKey)];
    if (device.hostText) bits.push(device.hostText);
    if (device.remainText) bits.push(device.remainText);
    bits.forEach(function (bit, i) {
      if (i) {
        var sep = document.createElement('i');
        sep.textContent = '·';
        sub.appendChild(sep);
      }
      var part = document.createElement('em');
      part.style.fontStyle = 'normal';
      part.textContent = bit;
      sub.appendChild(part);
    });
    name.appendChild(sub);
    button.appendChild(name);

    var value = document.createElement('span');
    value.className = 'pv';
    value.textContent = pct;
    if (pct !== '\u2014') {
      var unit = document.createElement('i');
      unit.textContent = '%';
      value.appendChild(unit);
    }
    button.appendChild(value);

    button.addEventListener('focus', function () { focusId = device.id; });
    button.addEventListener('click', function (event) {
      event.stopPropagation();
      focusId = device.id;
      RP.pin(device.id, !device.pinned).catch(function (error) { sayError(error); });
    });
    return button;
  }

  function sayError(error) {
    stale.hidden = false;
    stale.textContent = error && error.message ? error.message : String(error);
  }

  function filtered() {
    var text = query.trim().toLowerCase();
    return RP.visible().filter(function (device) {
      if (filterPinned && !device.pinned) return false;
      if (!text) return true;
      var haystack = [RP.nameOf(device), device.brandLabel, device.typeLabel, device.hostText]
        .join(' ').toLowerCase();
      return haystack.indexOf(text) !== -1;
    });
  }

  function render() {
    document.documentElement.lang = RP.lang;
    title.textContent = t('panel');
    close.setAttribute('aria-label', t('close'));
    search.setAttribute('aria-label', t('search'));
    search.placeholder = t('search');
    hint.textContent = t('pinnedHint');
    pinnedLine.textContent = t('pinnedN', { n: RP.pinned().length });

    if (RP.lastReadMs > 0) {
      stale.hidden = true;
    } else {
      stale.hidden = false;
      stale.textContent = t('stale', { t: '\u2014' });
    }

    var devices = filtered();
    count.textContent = t('devicesN', { n: devices.length });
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
      devices.forEach(function (device, index) { list.appendChild(rowFor(device, index)); });
    }

    if (focusId) {
      var next = list.querySelector('.prow[data-id="' + focusId.replace(/"/g, '\"') + '"]');
      if (next) next.focus();
    }
  }

  function focusFirst() {
    var first = list.querySelector('.prow');
    if (first) first.focus();
    else search.focus();
  }

  close.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
  backdrop.addEventListener('click', hide);
  sheet.addEventListener('click', function (event) {
    if (event.target === sheet || event.target === list) hide();
  });
  search.addEventListener('input', function () {
    query = search.value;
    focusId = null;
    render();
  });

  document.addEventListener('keydown', function (event) {
    var key = event.key;
    if (key === 'Escape') {
      event.preventDefault();
      hide();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && key.toLowerCase() === 'k') {
      event.preventDefault();
      search.focus();
      search.select();
      return;
    }
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      var rows = Array.prototype.slice.call(list.querySelectorAll('.prow'));
      if (!rows.length) return;
      event.preventDefault();
      var current = rows.indexOf(document.activeElement);
      var next;
      if (current === -1) next = key === 'ArrowDown' ? 0 : rows.length - 1;
      else next = Math.max(0, Math.min(rows.length - 1, current + (key === 'ArrowDown' ? 1 : -1)));
      rows[next].focus();
    }
  });

  RP.ready.then(function () {
    RP.on(render);
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      render();
      window.setTimeout(focusFirst, 0);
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
    sayError(error);
  });
})();
