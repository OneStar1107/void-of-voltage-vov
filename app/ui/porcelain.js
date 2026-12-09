/* VOV · PORCELAIN panel · structure follows design/rebuilt/09-porcelain.html */
(function () {
  'use strict';

  var panel = document.getElementById('panel');
  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var rhLogo = document.getElementById('rhLogo');
  var rhDate = document.getElementById('rhDate');
  var rhTime = document.getElementById('rhTime');
  var rhCount = document.getElementById('rhCount');
  var rhStatus = document.getElementById('rhStatus');
  var avgEl = document.getElementById('avg');
  var pinnedShort = document.getElementById('pinnedShort');
  var totalShort = document.getElementById('totalShort');
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');
  var menuBtn = document.getElementById('menuBtn');
  var menu = document.getElementById('menu');
  var menuRefresh = document.getElementById('menuRefresh');
  var menuClose = document.getElementById('menuClose');

  var query = '';
  var focusId = null;
  var filterPinned = false;

  function t(key, vars) { return RP.t(key, vars); }
  function hide() { RP.hidePanel().catch(function () {}); }
  function dateStr() {
    var d = new Date();
    return d.getFullYear() + '.' + ('0' + (d.getMonth() + 1)).slice(-2) + '.' + ('0' + d.getDate()).slice(-2);
  }
  function pctCell(device) {
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '<u>%</u>';
  }
  function boltMark(device) {
    if (device.state !== 'charging') return '';
    return '<span class="mk-bolt" aria-hidden="true"><svg viewBox="5.2 2 13 20" fill="currentColor" aria-hidden="true"><path d="M13.6 2 5.2 13.4h5.1L8.9 22l8.6-11.4h-5.2L13.6 2Z"/></svg></span>';
  }
  function average() {
    var known = RP.visible().filter(function (device) { return device.battery != null && device.state !== 'asleep'; });
    if (!known.length) return null;
    var sum = known.reduce(function (total, device) { return total + device.battery; }, 0);
    return Math.round(sum / known.length);
  }
  function filtered() {
    var source = filterPinned ? RP.pinned() : RP.visible();
    var text = query.trim().toLowerCase();
    if (!text) return source;
    return source.filter(function (device) {
      var brand = RP.brandOf(device);
      return [RP.nameOf(device), brand.abbr, brand.en, RP.typeLabel(device)]
        .join(' ').toLowerCase().indexOf(text) !== -1;
    });
  }
  function row(device) {
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'r-row' +
      (device.state === 'low' ? ' low' : '') +
      (device.state === 'asleep' ? ' asleep' : '') +
      (device.pinned ? ' pin' : '');
    button.dataset.id = device.id;
    button.tabIndex = 0;
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.setAttribute('aria-label', RP.nameOf(device) + ' · ' + RP.fmtPct(device) + (RP.fmtPct(device) === '\u2014' ? '' : '%') + ' · ' + t(device.stateKey));
    button.innerHTML =
      '<span class="rk"><i></i></span>' +
      '<span class="rm"><span class="rn"><b>' + RP.escape(RP.nameOf(device)) + '</b><i class="ld"></i>' +
      '<span class="rv">' + pctCell(device) + boltMark(device) + '</span></span></span>';
    button.addEventListener('focus', function () { focusId = device.id; });
    button.addEventListener('click', function (event) {
      event.stopPropagation();
      menu.hidden = true;
      focusId = device.id;
      RP.pin(device.id, !device.pinned).catch(function (error) {
        rhStatus.textContent = String(error && error.message ? error.message : error);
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
    // Three accent cuts, same palette as the PORCELAIN prototype (PRD §6.5 外观).
    var accents = ['#141414', '#e4442f', '#3b5ba5'];
    var accent = accents[parseInt(prefs.panelAccent, 10)];
    document.documentElement.style.setProperty('--accent', accent || accents[0]);
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
    document.body.classList.toggle('dense', prefs.density === 'dense');
  }

  function render() {
    applyLook();
    document.documentElement.lang = RP.lang;
    rhStatus.textContent = '';
    panel.setAttribute('aria-label', t('panel'));
    var all = RP.visible();
    var shown = filtered();
    var avg = average();
    var isEn = RP.lang === 'en';

    rhLogo.textContent = isEn ? 'BATTERY RECEIPT' : '电量收据';
    rhDate.textContent = dateStr();
    rhTime.textContent = RP.time();
    rhCount.innerHTML = '<b>' + all.length + '</b><em>' + (isEn ? (all.length === 1 ? 'device' : 'devices') : '台') + '</em>';
    rhCount.setAttribute('aria-label', t('devicesN', { n: all.length }));
    search.setAttribute('aria-label', t('search'));
    search.placeholder = isEn ? 'Search devices' : '搜索设备';
    avgEl.innerHTML = avg == null ? '\u2014' : avg + '<u>%</u>';
    pinnedShort.textContent = isEn ? (RP.pinned().length + ' pinned') : ('已固定 ' + RP.pinned().length + ' 台');
    totalShort.textContent = t('devicesN', { n: all.length });

    list.textContent = '';
    if (!shown.length) {
      var empty = document.createElement('div');
      empty.className = 'pempty';
      empty.textContent = query ? t('searchEmpty') : t('noDevices');
      list.appendChild(empty);
    } else {
      shown.forEach(function (device) { list.appendChild(row(device)); });
    }

    if (focusId) {
      var next = list.querySelector('[data-id="' + focusId + '"]');
      if (next) next.focus();
    } else {
      list.scrollTop = 0;
    }
  }

  function toggleMenu() {
    menu.hidden = !menu.hidden;
    menuBtn.setAttribute('aria-expanded', menu.hidden ? 'false' : 'true');
  }
  function doRefresh() {
    refresh.classList.add('busy');
    RP.reload().then(function () {
      menu.hidden = true;
      render();
    }).catch(function (error) {
      rhStatus.textContent = String(error && error.message ? error.message : error);
    }).then(function () {
      refresh.classList.remove('busy');
    });
  }

  close.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
  document.getElementById('settings').addEventListener('click', function (event) {
    event.stopPropagation();
    RP.showSettings().catch(function (error) {
      rhStatus.textContent = String(error && error.message ? error.message : error);
    });
  });
  menuBtn.addEventListener('click', function (event) { event.stopPropagation(); toggleMenu(); });
  menuRefresh.addEventListener('click', function (event) { event.stopPropagation(); doRefresh(); });
  menuClose.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
  refresh.addEventListener('click', function (event) { event.stopPropagation(); doRefresh(); });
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

  document.addEventListener('keydown', function (event) {
    var key = event.key;
    if (key === 'Escape') {
      event.preventDefault();
      if (!menu.hidden) { menu.hidden = true; menuBtn.setAttribute('aria-expanded', 'false'); }
      else hide();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && key.toLowerCase() === 'k' && RP.getPref('ctrlK') !== false) {
      event.preventDefault(); search.focus(); search.select(); return;
    }
    if (key === 'ArrowDown' || key === 'ArrowUp') {
      var rows = Array.prototype.slice.call(list.querySelectorAll('.r-row'));
      if (!rows.length) return;
      event.preventDefault();
      var current = rows.indexOf(document.activeElement);
      var next = current === -1 ? (key === 'ArrowDown' ? 0 : rows.length - 1) : Math.max(0, Math.min(rows.length - 1, current + (key === 'ArrowDown' ? 1 : -1)));
      rows[next].focus();
    }
  });

  RP.ready.then(function () {
    RP.on(render);
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      menu.hidden = true;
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
    rhStatus.textContent = String(error && error.message ? error.message : error);
  });
})();
