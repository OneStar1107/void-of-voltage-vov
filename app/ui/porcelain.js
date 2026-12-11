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
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');
  var menuBtn = document.getElementById('menuBtn');
  var menu = document.getElementById('menu');
  var menuRefresh = document.getElementById('menuRefresh');
  var menuClose = document.getElementById('menuClose');

  var query = '';
  var focusId = null;
  /* ?filter=pinned is the shell's verification hook (--panel-filter=pinned). */
  var filterPinned = /[?&]filter=pinned(&|$)/.test(location.search);

  /* Drag reorder. Pointer events only: native HTML5 drag would try to take the
     window over and the panel hides itself on Focused(false). The moved order
     is written through RP.reorder(); a rejected call drops the optimistic order
     and writes the error into the status line instead of swallowing it. */
  var DRAG_SLOP = 4;
  var drag = null;
  var suppressClick = false;
  var pendingOrder = null;
  var dropLine = document.createElement('div');
  dropLine.className = 'pdrop';
  dropLine.setAttribute('aria-hidden', 'true');

  /* Auto-scroll while dragging: inside a 40px band at the list's top or bottom
     edge the list keeps scrolling, faster the closer the pointer is. The loop
     is one rAF that exists only while a drag sits in a band; stopDrag() cancels
     it, so the resting panel keeps animation frames at zero. */
  var SCROLL_EDGE = 40;
  var SCROLL_SLOW = 4;
  var SCROLL_FAST = 18;
  var scrollRaf = 0;
  var scrollSpeed = 0;
  /* Pixels to keep across the re-render a drop triggers; see commitOrder(). */
  var keepScroll = null;
  var pointerY = 0;

  function t(key, vars) { return RP.t(key, vars); }
  function hide() { RP.hidePanel().catch(function () {}); }
  function dateStr() {
    var d = new Date();
    return d.getFullYear() + '.' + ('0' + (d.getMonth() + 1)).slice(-2) + '.' + ('0' + d.getDate()).slice(-2);
  }
  function pctCell(device) {
    if (device.state === 'connecting') {
      return '<span class="pw" aria-hidden="true"><i></i><i></i><i></i></span>';
    }
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '<u>%</u>';
  }
  /* One source for the verdict, the same as the other two skins: Rust device.power.
     Only "charging" draws the bolt; "fullOnPower" draws a solid ink check, because
     full is observable and "finished charging" is not. Everything else draws
     nothing, so a device that is on power but idle stays quiet. */
  function powerOf(device) { return (device && device.power) || 'unknown'; }

  function chargeMark(device) {
    if (device.state === 'connecting') return '';
    var power = powerOf(device);
    if (power === 'charging') {
      return '<span class="mk-bolt on" aria-hidden="true"><svg viewBox="5.2 2 13 20" fill="currentColor" aria-hidden="true"><path d="M13.6 2 5.2 13.4h5.1L8.9 22l8.6-11.4h-5.2L13.6 2Z"/></svg></span>';
    }
    if (power === 'fullOnPower') {
      return '<span class="mk-full" aria-hidden="true"><svg viewBox="2 3 20 18" fill="none" aria-hidden="true"><path d="M4 12.6 9.4 18 19 6.8" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg></span>';
    }
    return '';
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
    if (!text) return ordered(source);
    return ordered(source.filter(function (device) {
      var brand = RP.brandOf(device);
      return [RP.nameOf(device), brand.abbr, brand.en, RP.typeLabel(device)]
        .join(' ').toLowerCase().indexOf(text) !== -1;
    }));
  }
  function row(device) {
    var button = document.createElement('button');
    button.type = 'button';
    button.className = 'r-row' +
      (device.state === 'low' ? ' low' : '') +
      (device.state === 'asleep' ? ' asleep' : '') +
      (device.state === 'connecting' ? ' link' : '') +
      (device.pinned ? ' pin' : '');
    button.dataset.id = device.id;
    button.tabIndex = 0;
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.dataset.power = powerOf(device);
    button.setAttribute('aria-label', device.state === 'connecting'
      ? RP.nameOf(device) + ' · ' + t(device.stateKey) + (RP.fmtPct(device) === '\u2014' ? '' : ' · ' + t('lastPct', { n: RP.fmtPct(device) }))
      : RP.nameOf(device) + ' · ' + RP.fmtPct(device) + (RP.fmtPct(device) === '\u2014' ? '' : '%') + ' · ' + (device.powerLabel || t(device.stateKey)));
    button.innerHTML =
      '<span class="rk"><i></i></span>' +
      '<span class="rm"><span class="rn"><b>' + RP.escape(RP.nameOf(device)) + '</b><i class="ld"></i>' +
      '<span class="rv">' + pctCell(device) + chargeMark(device) + '</span></span></span>';
    button.addEventListener('focus', function () { focusId = device.id; });
    button.addEventListener('click', function (event) {
      event.stopPropagation();
      if (suppressClick) { suppressClick = false; return; }
      menu.hidden = true;
      focusId = device.id;
      RP.pin(device.id, !device.pinned).catch(function (error) {
        rhStatus.textContent = String(error && error.message ? error.message : error);
      });
    });
    button.addEventListener('pointerdown', function (event) {
      if (!canReorder() || event.button !== 0) return;
      suppressClick = false;
      drag = {
        id: device.id,
        row: button,
        x: event.clientX,
        y: event.clientY,
        pointerId: event.pointerId,
        active: false
      };
    });
    button.addEventListener('pointermove', function (event) {
      if (!drag || drag.row !== button || event.pointerId !== drag.pointerId) return;
      if (!drag.active) {
        if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) <= DRAG_SLOP) return;
        if (!canReorder()) { drag = null; return; }
        drag.active = true;
        button.classList.add('dragging');
        list.classList.add('is-dragging');
        try { button.setPointerCapture(event.pointerId); } catch (error) { /* capture is only a nicety */ }
      }
      event.preventDefault();
      dropIndexAt(event.clientY);
      updateAutoScroll(event.clientY);
    });
    button.addEventListener('pointerup', function (event) {
      if (!drag || drag.row !== button || event.pointerId !== drag.pointerId) return;
      if (!drag.active) { drag = null; return; }
      var index = dropIndexAt(event.clientY);
      var id = drag.id;
      stopDrag();
      suppressClick = true;
      commitOrder(id, index);
    });
    button.addEventListener('pointercancel', function (event) {
      if (!drag || drag.row !== button || event.pointerId !== drag.pointerId) return;
      stopDrag();
    });
    return button;
  }

  function canReorder() {
    return !filterPinned && query.trim() === '';
  }

  function ordered(devices) {
    if (!pendingOrder) return devices;
    var rank = {};
    pendingOrder.forEach(function (id, index) { rank[id] = index; });
    return devices.slice().sort(function (a, b) {
      var ra = rank[a.id] === undefined ? 1e6 : rank[a.id];
      var rb = rank[b.id] === undefined ? 1e6 : rank[b.id];
      return ra - rb;
    });
  }

  function rowNodes() {
    return Array.prototype.slice.call(list.querySelectorAll('.r-row'));
  }

  function maxScroll() {
    return list.scrollHeight - list.clientHeight;
  }

  function stopAutoScroll() {
    if (scrollRaf) { cancelAnimationFrame(scrollRaf); scrollRaf = 0; }
    scrollSpeed = 0;
  }

  function autoScrollTick() {
    scrollRaf = 0;
    if (!drag || !drag.active || !scrollSpeed) return;
    var before = list.scrollTop;
    var next = Math.max(0, Math.min(maxScroll(), before + scrollSpeed));
    if (next === before) return;        // already at the end: let the loop die
    list.scrollTop = next;
    dropIndexAt(pointerY);              // the marker follows the scrolled content
    scrollRaf = requestAnimationFrame(autoScrollTick);
  }

  /* 0 away from the edges, 4px/frame at the inner edge, 18px at the very edge;
     never starts when there is nothing to scroll. */
  function updateAutoScroll(y) {
    pointerY = y;
    if (!drag || !drag.active) { stopAutoScroll(); return; }
    var speed = 0;
    if (maxScroll() > 0) {
      var box = list.getBoundingClientRect();
      var fromTop = y - box.top;
      var fromBottom = box.bottom - y;
      var t;
      if (fromTop < SCROLL_EDGE) {
        t = Math.min(1, (SCROLL_EDGE - fromTop) / SCROLL_EDGE);
        speed = -Math.round(SCROLL_SLOW + (SCROLL_FAST - SCROLL_SLOW) * t);
      } else if (fromBottom < SCROLL_EDGE) {
        t = Math.min(1, (SCROLL_EDGE - fromBottom) / SCROLL_EDGE);
        speed = Math.round(SCROLL_SLOW + (SCROLL_FAST - SCROLL_SLOW) * t);
      }
    }
    scrollSpeed = speed;
    if (!speed) { stopAutoScroll(); return; }
    if (!scrollRaf) scrollRaf = requestAnimationFrame(autoScrollTick);
  }

  function stopDrag() {
    stopAutoScroll();
    var current = drag;
    drag = null;
    if (current && current.row) current.row.classList.remove('dragging');
    list.classList.remove('is-dragging');
    dropLine.style.display = 'none';
  }

  /* The panel hides when it loses focus and the pointerup that would end the
     drag never arrives; drop the drag so no scroll loop outlives the window. */
  window.addEventListener('blur', function () {
    if (drag) stopDrag();
  });

  /* The slot a dragged row would land in, counted with that row taken out of
     the list -- the same slot RP.reorder() receives. */
  function dropIndexAt(y) {
    var others = rowNodes().filter(function (row) { return !drag || row !== drag.row; });
    if (!others.length) { dropLine.style.display = 'none'; return 0; }
    var index = others.length;
    for (var i = 0; i < others.length; i++) {
      var rect = others[i].getBoundingClientRect();
      if (y < rect.top + rect.height / 2) { index = i; break; }
    }
    var anchor = others[Math.min(index, others.length - 1)].getBoundingClientRect();
    var boundary = index < others.length ? anchor.top : anchor.bottom;
    var box = list.getBoundingClientRect();
    dropLine.style.top = (boundary - box.top + list.scrollTop) + 'px';
    dropLine.style.display = 'block';
    return index;
  }

  /* The complete device order (hidden rows included) with the moved id put at
     slot 'index' of the visible order; this is what vov_reorder persists. */
  function reorderedIds(id, index) {
    var visible = RP.visible().map(function (device) { return device.id; }).filter(function (other) {
      return other !== id;
    });
    index = Math.max(0, Math.min(visible.length, index));
    visible.splice(index, 0, id);
    var rest = RP.devices.map(function (device) { return device.id; }).filter(function (other) {
      return other !== id;
    });
    var after = visible[visible.indexOf(id) + 1];
    var at = after === undefined ? rest.length : rest.indexOf(after);
    if (at < 0) at = rest.length;
    rest.splice(at, 0, id);
    return rest;
  }

  function commitOrder(id, index) {
    var before = RP.devices.map(function (device) { return device.id; });
    var ids = reorderedIds(id, index);
    if (ids.length === before.length && ids.every(function (value, at) { return value === before[at]; })) return;
    keepScroll = list.scrollTop;   // hold the view across the commit's re-renders
    pendingOrder = ids;
    render();
    RP.reorder(ids).then(function () {
      // Keep the optimistic order until the table actually matches it, so a
      // bare ack cannot flash the old order back for one frame.
      if (RP.devices.length === ids.length && RP.devices.every(function (device, at) {
        return device.id === ids[at];
      })) pendingOrder = null;
      render();
      keepScroll = null;
    }).catch(function (error) {
      pendingOrder = null;   // fall back to the order Rust really has
      render();
      keepScroll = null;
      rhStatus.textContent = (RP.lang === 'en' ? 'Order not saved: ' : '排序未保存：') +
        String(error && error.message ? error.message : error);
    });
  }

  // M4: accent and reduced motion are settings, read on every snapshot, not CSS.
  function applyLook() {
    var prefs = RP.prefs || {};
    // Three accent cuts, same palette as the PORCELAIN prototype (PRD §6.5 外观).
    var accents = ['#141414', '#e4442f', '#3b5ba5'];
    var accent = accents[parseInt(prefs.panelAccent, 10)];
    document.documentElement.style.setProperty('--accent', accent || accents[0]);
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
  }

  function render() {
    if (drag) stopDrag();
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
    // .r-line is display:none in this skin and restated the pinned count and
    // the device count the receipt header already prints, so it stays empty.

    // Keep the reader where they were: a scan every few minutes must not yank
    // the receipts back to the top (emptying the node resets scrollTop).
    var prevTop = list.scrollTop;
    list.textContent = '';
    if (!shown.length) {
      var pinnedOnly = !query && filterPinned;
      var empty = document.createElement('div');
      empty.className = 'pempty';
      var b = document.createElement('b');
      b.textContent = query ? t('searchEmpty') : (pinnedOnly ? t('noPinned') : t('noDevices'));
      var span = document.createElement('span');
      span.textContent = query ? '' : (pinnedOnly ? t('noPinnedHint') : t('noDevicesHint'));
      empty.appendChild(b);
      empty.appendChild(span);
      if (pinnedOnly) {
        var all = document.createElement('button');
        all.type = 'button';
        all.className = 'pempty-act';
        all.textContent = t('showAll');
        all.addEventListener('click', function (event) {
          event.stopPropagation();
          filterPinned = false;
          focusId = null;
          render();
        });
        empty.appendChild(all);
      }
      list.appendChild(empty);
    } else {
      shown.forEach(function (device) { list.appendChild(row(device)); });
    }
    list.appendChild(dropLine);
    list.classList.toggle('can-drag', canReorder());

    if (focusId) {
      var next = list.querySelector('[data-id="' + focusId + '"]');
      if (next) next.focus();
    }
    list.scrollTop = keepScroll !== null ? keepScroll : prevTop;   // a drop, or a refresh, must not jump to the top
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
    if (suppressClick) { suppressClick = false; return; }
    if (event.target === panel || event.target === list) hide();
  });
  document.body.addEventListener('click', function (event) {
    if (suppressClick) { suppressClick = false; return; }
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
    if (event.altKey && (key === 'ArrowUp' || key === 'ArrowDown')) {
      if (!canReorder()) return;
      var stack = rowNodes();
      var at = stack.indexOf(document.activeElement);
      if (at === -1) return;
      var to = at + (key === 'ArrowDown' ? 1 : -1);
      if (to < 0 || to >= stack.length) return;
      event.preventDefault();
      var movedId = stack[at].dataset.id;
      focusId = movedId;
      commitOrder(movedId, to);
      return;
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

  function onState() {
    pendingOrder = null;   // a fresh snapshot is the authority on order
    render();
  }

  /* A click on a taskbar chip names one device: open on that row, in the "all"
     ledger, with the keyboard on it. VOID's panel already did this; this skin
     opened at the top instead, so the same click answered differently depending
     on the skin. */
  function focusDevice(id) {
    if (!id) return;
    focusId = id;
    filterPinned = false;
    query = '';
    search.value = '';
    menu.hidden = true;
    render();
    requestAnimationFrame(function () {
      var node = list.querySelector('[data-id="' + id + '"]');
      if (!node) return;
      node.focus();
      node.scrollIntoView({ block: 'center', behavior: RP.reduceMotion() ? 'auto' : 'smooth' });
    });
  }

  RP.ready.then(function () {
    RP.on(onState);
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      menu.hidden = true;
      if (filterPinned && !RP.pinned().length && RP.visible().length) filterPinned = false;
      render();
    });
    RP.onPanelFilter(function (value) {
      filterPinned = !!value;
      focusId = null;
      render();
    });
    RP.onPanelFocus(focusDevice);
    RP.panelFilter().then(function (value) {
      filterPinned = !!value;
      render();
      /* The panel may have been built by this very click, in which case the
         broadcast that names the device was sent before this page could hear
         it. Ask Rust for the target instead of relying on the event. */
      return RP.panelFocusTarget();
    }).then(focusDevice).catch(function () { render(); });
  }).catch(function (error) {
    rhStatus.textContent = String(error && error.message ? error.message : error);
  });
})();
