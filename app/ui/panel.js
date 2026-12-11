/* VOV · M2 panel · structure follows design/rebuilt/01-void.html */
(function () {
  'use strict';

  var panel = document.getElementById('panel');
  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var title = document.getElementById('title');
  var count = document.getElementById('count');
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');
  var backdrop = document.getElementById('backdrop');
  var tabs = Array.prototype.slice.call(document.querySelectorAll('[data-filter]'));

  /* ?filter=pinned is the shell's verification hook (--panel-filter=pinned);
     without it the panel opens on the full list. */
  var filter = /[?&]filter=pinned(&|$)/.test(location.search) ? 'pinned' : 'all';
  var query = '';
  var focusId = null;

  /* Drag reorder. Pointer events only: native HTML5 drag would try to take the
     window over and the panel hides itself on Focused(false). The moved order
     is written through RP.reorder(); a rejected call drops the optimistic order
     and writes the error into the count area instead of swallowing it. */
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

  function hide() {
    RP.hidePanel().catch(function () { /* shell already closed */ });
  }

  function boltSvg() {
    return '<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M9.4 1 3 9h4.1L7 15l6.3-8H9.2L9.4 1Z" fill="currentColor"/></svg>';
  }

  function checkSvg() {
    return '<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false"><path d="M2.6 8.4 6.2 12l7.2-8" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>';
  }

  /* The charge verdict is the Rust power field, never the legacy boolean:
     only "charging" may draw the bolt; "fullOnPower" gets the solid check
     instead (a device sitting at 100% on power may be float-charging, which is
     not the same claim as charging); every other verdict draws nothing, so a
     row that is on power but idle stays quiet. A missing field reads as
     "no claim", never as a negative. */
  function powerOf(device) { return (device && device.power) || 'unknown'; }

  function waitDots() {
    return '<span class="pwait" aria-hidden="true"><i></i><i></i><i></i></span>';
  }
  function chargeMark(device) {
    var power = powerOf(device);
    if (power === 'charging') return '<span class="pch on" aria-hidden="true">' + boltSvg() + '</span>';
    if (power === 'fullOnPower') return '<span class="pch full" aria-hidden="true">' + checkSvg() + '</span>';
    return '';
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
    return ordered(RP.visible()).filter(function (device) {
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
      (device.state === 'connecting' ? ' connecting' : '') +
      (device.state === 'unknown' ? ' unk' : '');
    button.dataset.id = device.id;
    button.setAttribute('role', 'listitem');
    button.setAttribute('aria-pressed', device.pinned ? 'true' : 'false');
    button.dataset.power = powerOf(device);
    button.setAttribute('aria-label', device.state === 'connecting'
      ? RP.nameOf(device) + ' · ' + t(device.stateKey) + (pct === '\u2014' ? '' : ' · ' + t('lastPct', { n: pct }))
      : RP.nameOf(device) + ' · ' + pct + (pct === '\u2014' ? '' : '%') + ' · ' + (device.powerLabel || t(device.stateKey)));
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
    if (device.state === 'connecting') {
      // The row keeps its identity and says what is happening; the standard code
      // rides along so the taxonomy is visible where the details live.
      var note = document.createElement('small');
      note.className = 'pwait-note';
      note.appendChild(document.createTextNode(t(device.stateKey)));
      if (device.standard && device.standard.code) {
        var code = document.createElement('span');
        code.className = 'pcode';
        code.textContent = device.standard.code;
        note.appendChild(code);
      }
      pn.appendChild(note);
    }
    button.appendChild(pn);

    var pv = document.createElement('span');
    pv.className = 'pv';
    if (device.state === 'connecting') {
      // No current number to draw: the last reading lives in the label and the
      // tooltip, never in the figure a glance would trust.
      pv.insertAdjacentHTML('beforeend', waitDots());
    } else {
      pv.insertAdjacentHTML('beforeend', chargeMark(device));
      pv.appendChild(document.createTextNode(pct));
      if (pct !== '\u2014') {
        var unit = document.createElement('i');
        unit.textContent = '%';
        pv.appendChild(unit);
      }
    }
    button.appendChild(pv);

    button.addEventListener('focus', function () { focusId = device.id; });
    button.addEventListener('click', function (event) {
      event.stopPropagation();
      if (suppressClick) { suppressClick = false; return; }
      focusId = device.id;
      RP.pin(device.id, !device.pinned).catch(function (error) {
        count.textContent = String(error && error.message ? error.message : error);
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
    return filter === 'all' && query.trim() === '';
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
    return Array.prototype.slice.call(list.querySelectorAll('.prow'));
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
      count.textContent = (RP.lang === 'en' ? 'Order not saved: ' : '排序未保存：') +
        String(error && error.message ? error.message : error);
    });
  }

  // M4: reduced motion is a setting, read on every snapshot, not baked into CSS.
  function applyLook() {
    var prefs = RP.prefs || {};
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
  }

  function render() {
    if (drag) stopDrag();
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
    count.title = t('devicesN', { n: RP.visible().length });
    count.setAttribute('aria-label', count.textContent);

    tabs.forEach(function (tab) {
      var on = tab.dataset.filter === filter;
      tab.classList.toggle('on', on);
      tab.setAttribute('aria-selected', on ? 'true' : 'false');
    });

    // No footer sentence. Closing is the ✕ button and the 桌面 tab is the pin
    // filter, so a line under the list only restated what the layout already
    // says; AURORA and PORCELAIN dropped theirs for the same reason.

    var devices = filtered();
    // Keep the reader where they were: a scan every few minutes must not yank
    // the list back to the top (emptying the node resets scrollTop on its own).
    var prevTop = list.scrollTop;
    list.textContent = '';
    if (!devices.length) {
      /* Three different empties, three different sentences. The pinned tab is a
         filter over the same table, so with nothing pinned it used to print the
         "no hardware found" copy - which read as "VOV sees no devices" while the
         header said 3. Say what is missing and give the way back. */
      var pinnedOnly = !query && filter === 'pinned';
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
          setFilter('all');
        });
        empty.appendChild(all);
      }
      list.appendChild(empty);
    } else {
      devices.forEach(function (device) { list.appendChild(rowFor(device)); });
    }
    list.appendChild(dropLine);
    list.classList.toggle('can-drag', canReorder());

    if (focusId) {
      var next = list.querySelector('.prow[data-id="' + focusId + '"]');
      if (next) next.focus();
    }
    list.scrollTop = keepScroll !== null ? keepScroll : prevTop;   // a drop, or a refresh, must not jump to the top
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
    if (suppressClick) { suppressClick = false; return; }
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

  function onState() {
    pendingOrder = null;   // a fresh snapshot is the authority on order
    render();
  }

  RP.ready.then(function () {
    RP.on(onState);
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
          if (row) { row.focus(); row.scrollIntoView({ block: 'center', behavior: RP.reduceMotion() ? 'auto' : 'smooth' }); }
        });
      }).catch(function () {});
    }
    RP.onPanelShown(function () {
      query = '';
      search.value = '';
      /* Never open into an empty filtered list when there is something to show:
         the pinned tab only has content once a device is pinned, and a panel that
         opens blank on a desk with three devices reads as "it found nothing". */
      if (filter === 'pinned' && !RP.pinned().length && RP.visible().length) filter = 'all';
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
        row.scrollIntoView({ block: 'center', behavior: RP.reduceMotion() ? 'auto' : 'smooth' });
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
