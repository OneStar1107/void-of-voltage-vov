/* VOV · M2 panel · structure follows design/rebuilt/01-void.html */
(function () {
  'use strict';

  var panel = document.getElementById('panel');
  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var title = document.getElementById('title');
  var count = document.getElementById('count');
  var foot = document.getElementById('foot');
  var hint = document.getElementById('hint');
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');
  var backdrop = document.getElementById('backdrop');
  var tabs = Array.prototype.slice.call(document.querySelectorAll('[data-filter]'));

  var filter = 'all';
  var query = '';
  var focusId = null;

  function t(key, vars) { return RP.t(key, vars); }

  function hide() {
    RP.hidePanel().catch(function () { /* shell already closed */ });
  }

  function boltSvg() {
    return '<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M9.4 1 3 9h4.1L7 15l6.3-8H9.2L9.4 1Z" fill="currentColor"/></svg>';
  }

  function minPct() {
    var found = [];
    RP.visible().forEach(function (device) {
      if (device.pct === '\u2014') return;
      var n = parseInt(device.pct, 10);
      if (!isNaN(n)) found.push(n);
    });
    return found.length ? Math.min.apply(null, found) : null;
  }

  function filtered() {
    var text = query.trim().toLowerCase();
    return RP.visible().filter(function (device) {
      if (filter === 'pinned' && !device.pinned) return false;
      if (!text) return true;
      var brand = RP.brandOf(device);
      var haystack = [RP.nameOf(device), brand.abbr, brand.zh, device.typeLabel]
        .join(' ').toLowerCase();
      return haystack.indexOf(text) !== -1;
    });
  }

  function rowFor(device) {
    var pct = device.pct || '\u2014';
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'prow' +
      (device.state === 'low' ? ' low' : '') +
      (device.state === 'asleep' ? ' asleep' : '') +
      (device.state === 'unknown' ? ' unk' : '');
    button.dataset.id = device.id;
    button.setAttribute('role', 'listitem');
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.setAttribute('aria-label', RP.nameOf(device) + ' · ' + pct + (pct === '\u2014' ? '' : '%') + ' · ' + t(device.stateKey));
    button.tabIndex = 0;

    if (device.pinned) {
      var mark = document.createElement('span');
      mark.className = 'pinmark';
      button.appendChild(mark);
    }

    var dic = document.createElement('span');
    dic.className = 'dic';
    dic.style.width = '28px';
    dic.style.height = '28px';
    dic.style.borderRadius = '5px';
    dic.innerHTML = RP.brandMark(device.brand, 15);
    button.appendChild(dic);

    var pn = document.createElement('span');
    pn.className = 'pn';
    var name = document.createElement('b');
    name.textContent = RP.nameOf(device);
    pn.appendChild(name);
    button.appendChild(pn);

    var pv = document.createElement('span');
    pv.className = 'pv';
    if (device.state === 'charging') pv.insertAdjacentHTML('beforeend', boltSvg());
    pv.appendChild(document.createTextNode(pct));
    if (pct !== '\u2014') {
      var unit = document.createElement('i');
      unit.textContent = '%';
      pv.appendChild(unit);
    }
    button.appendChild(pv);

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
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
    document.body.classList.toggle('dense', prefs.density === 'dense');
  }

  function render() {
    applyLook();
    document.documentElement.lang = RP.lang;
    title.textContent = t('panel');
    panel.setAttribute('aria-label', t('panel'));
    document.getElementById('tab-all').textContent = t('all');
    document.getElementById('tab-pinned').textContent = t('desktop');
    close.setAttribute('aria-label', t('close'));
    refresh.setAttribute('aria-label', t('refresh'));
    search.setAttribute('aria-label', t('search'));
    search.placeholder = t('search');

    var min = minPct();
    count.textContent = (min === null ? '\u2014' : min + '%') + ' · ' + t('devicesN', { n: RP.visible().length });
    count.title = 'M2 种子快照 · M6 接入真实 HID 读数';
    count.setAttribute('aria-label', count.textContent + ' · M2 种子快照');

    tabs.forEach(function (tab) {
      var on = tab.dataset.filter === filter;
      tab.classList.toggle('on', on);
      tab.setAttribute('aria-selected', on ? 'true' : 'false');
    });

    foot.textContent = t('pinnedN', { n: RP.pinned().length });
    hint.textContent = t('pinnedHint');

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
      devices.forEach(function (device) { list.appendChild(rowFor(device)); });
    }

    if (focusId) {
      var next = list.querySelector('.prow[data-id="' + focusId + '"]');
      if (next) next.focus();
    }
  }

  function setFilter(next) {
    filter = next === 'pinned' ? 'pinned' : 'all';
    query = '';
    search.value = '';
    focusId = null;
    render();
  }

  close.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
  backdrop.addEventListener('click', hide);
  panel.addEventListener('click', function (event) {
    if (event.target === panel || event.target === list) hide();
  });
  search.addEventListener('input', function () {
    query = search.value;
    focusId = null;
    render();
  });
  tabs.forEach(function (tab) {
    tab.addEventListener('click', function () { setFilter(tab.dataset.filter); });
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
    function applyFocusTarget() {
      RP.panelFocusTarget().then(function (id) {
        if (!id) return;
        focusId = id;
        filter = 'all';
        query = '';
        search.value = '';
        render();
        requestAnimationFrame(function () {
          var row = Array.prototype.slice.call(list.querySelectorAll('.prow')).filter(function (item) {
            return item.dataset.id === id;
          })[0];
          if (row) { row.focus(); row.scrollIntoView({ block: 'center', behavior: 'smooth' }); }
        });
      }).catch(function () {});
    }
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      render();
      applyFocusTarget();
    });
    RP.onPanelFilter(function (value) {
      filter = value ? 'pinned' : 'all';
      focusId = null;
      render();
    });
    RP.onPanelFocus(function (id) {
      if (!id) return;
      focusId = id;
      filter = 'all';
      query = '';
      search.value = '';
      render();
      requestAnimationFrame(function () {
        var row = Array.prototype.slice.call(list.querySelectorAll('.prow')).filter(function (item) {
          return item.dataset.id === id;
        })[0];
        if (!row) return;
        row.focus();
        row.scrollIntoView({ block: 'center', behavior: 'smooth' });
      });
    });
    RP.panelFilter().then(function (value) {
      filter = value ? 'pinned' : 'all';
      render();
    }).catch(function () { render(); });
  }).catch(function (error) {
    count.textContent = String(error && error.message ? error.message : error);
  });
})();
