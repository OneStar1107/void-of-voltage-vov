/* VOV · AURORA panel · structure follows design/rebuilt/02-aurora.html */
(function () {
  'use strict';

  var panel = document.getElementById('panel');
  var list = document.getElementById('list');
  var search = document.getElementById('search');
  var title = document.getElementById('title');
  var count = document.getElementById('count');
  var refresh = document.getElementById('refresh');
  var close = document.getElementById('close');

  /* ?filter=pinned is the shell's verification hook (--panel-filter=pinned). */
  var filterPinned = /[?&]filter=pinned(&|$)/.test(location.search);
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
  dropLine.className = 'au-drop';
  dropLine.setAttribute('aria-hidden', 'true');

  /* Auto-scroll while dragging: inside a 40px band at the list's top or bottom
     edge the grid keeps scrolling, faster the closer the pointer is. The loop
     is one rAF that exists only while a drag sits in a band; stopDrag() cancels
     it, so the resting panel keeps animation frames at zero. */
  var SCROLL_EDGE = 40;
  var SCROLL_SLOW = 4;
  var SCROLL_FAST = 18;
  var scrollRaf = 0;
  var scrollSpeed = 0;
  /* Pixels to keep across the re-render a drop triggers; see commitOrder(). */
  var keepScroll = null;
  var pointerX = 0;
  var pointerY = 0;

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
  /* The verdict is Rust device.power, not the legacy boolean or the older
     state word: only "charging" earns the bolt, "fullOnPower" earns the solid
     check (full is observable, "finished charging" is not), and everything else
     draws nothing so an on-power idle card stays quiet. A missing field makes
     no claim at all rather than a negative one. */
  function powerOf(device) { return (device && device.power) || 'unknown'; }

  function mark(device) {
    if (device.state === 'connecting') return '';
    var power = powerOf(device);
    if (power === 'charging') return '<span class="au-mk bolt" aria-hidden="true">' + boltSvg() + '</span>';
    if (power === 'fullOnPower') return '<span class="au-mk chk" aria-hidden="true">' + checkSvg() + '</span>';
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
    // Display order is the device table order (a user pitch persisted by
    // vov_reorder), never a pinned-first sort, or a drag would look ignored.
    return ordered(result);
  }

  function card(device) {
    var s = device.state;
    var power = powerOf(device);
    var cls = [];
    if (device.pinned) cls.push('on');
    if (power === 'charging' || power === 'fullOnPower') cls.push('chg');
    if (s === 'asleep') cls.push('sleep');
    if (s === 'connecting') cls.push('link');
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
    button.dataset.power = power;
    button.setAttribute('aria-label', s === 'connecting'
      ? RP.nameOf(device) + ' · ' + t(device.stateKey) + (value === '\u2014' ? '' : ' · ' + t('lastPct', { n: value }))
      : RP.nameOf(device) + ' · ' + value + (value === '\u2014' ? '' : '%') + ' · ' + (device.powerLabel || t(device.stateKey)));
    button.innerHTML =
      (device.pinned ? starSvg(false) : '<span class="pinplus" aria-hidden="true">' + plusSvg() + '</span>') +
      '<span class="dcicon">' + typeIcon(device) + '</span>' +
      '<span class="dcpct">' + (s === 'connecting'
        ? '<span class="au-wait" aria-hidden="true"><i></i><i></i><i></i></span>'
        : value + (value === '\u2014' ? '' : '<i>%</i>')) + '</span>' +
      '<span class="au-line"><span class="dcname">' + RP.escape(RP.nameOf(device)) + '</span>' + mark(device) + '</span>';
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
      dropIndexAt(event.clientX, event.clientY);
      updateAutoScroll(event.clientX, event.clientY);
    });
    button.addEventListener('pointerup', function (event) {
      if (!drag || drag.row !== button || event.pointerId !== drag.pointerId) return;
      if (!drag.active) { drag = null; return; }
      var index = dropIndexAt(event.clientX, event.clientY);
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

  function cardNodes() {
    return Array.prototype.slice.call(list.querySelectorAll('.devcard'));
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
    dropIndexAt(pointerX, pointerY);    // the marker follows the scrolled content
    scrollRaf = requestAnimationFrame(autoScrollTick);
  }

  /* 0 away from the edges, 4px/frame at the inner edge, 18px at the very edge;
     never starts when there is nothing to scroll. */
  function updateAutoScroll(x, y) {
    pointerX = x;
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

  /* Reads the two-column grid in reading order and returns the slot with the
     dragged card taken out -- the same slot RP.reorder() receives. The marker
     is a vertical line at the seam between the neighbouring cards. */
  function dropIndexAt(x, y) {
    var others = cardNodes().filter(function (card) { return !drag || card !== drag.row; });
    if (!others.length) { dropLine.style.display = 'none'; return 0; }
    var index = others.length;
    for (var i = 0; i < others.length; i++) {
      var rect = others[i].getBoundingClientRect();
      var inRow = y >= rect.top && y <= rect.bottom;
      if (y < rect.top || (inRow && x < rect.left + rect.width / 2)) { index = i; break; }
    }
    var edge = others[Math.min(index, others.length - 1)].getBoundingClientRect();
    var seam = index < others.length ? edge.left - 4.5 : edge.right + 4.5;
    var box = list.getBoundingClientRect();
    dropLine.style.left = (seam - box.left + list.scrollLeft) + 'px';
    dropLine.style.top = (edge.top - box.top + list.scrollTop) + 'px';
    dropLine.style.height = edge.height + 'px';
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
    // AURORA has one accent only: the ice blue fixed in aurora.css (--accent).
    // The panelAccent cuts are gone, so nothing overrides it here any more.
    document.documentElement.classList.toggle('rm', !!prefs.reduceMotion);
  }

  function render() {
    if (drag) stopDrag();
    applyLook();
    document.documentElement.lang = RP.lang;
    panel.setAttribute('aria-label', t('panel'));
    title.textContent = t('panel');
    count.textContent = t('devicesN', { n: RP.visible().length });
    // The footer node is display:none in this skin; writing the pinned count
    // into it only duplicated what the header count and the pin marks say.
    search.setAttribute('aria-label', t('search'));
    search.placeholder = t('search');
    refresh.setAttribute('aria-label', t('refresh'));
    refresh.title = t('refresh');
    close.setAttribute('aria-label', t('close'));
    close.title = t('close');

    var devices = filtered();
    // Keep the reader where they were: a scan every few minutes must not yank
    // the grid back to the top (emptying the node resets scrollTop on its own).
    var prevTop = list.scrollTop;
    list.textContent = '';
    if (!devices.length) {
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
      devices.forEach(function (device) { list.appendChild(card(device)); });
    }
    list.appendChild(dropLine);
    list.classList.toggle('can-drag', canReorder());

    if (focusId) {
      var next = list.querySelector('[data-id="' + focusId + '"]');
      if (next) next.focus();
    }
    list.scrollTop = keepScroll !== null ? keepScroll : prevTop;   // a drop, or a refresh, must not jump to the top
  }

  close.addEventListener('click', function (event) { event.stopPropagation(); hide(); });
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
      var stack = cardNodes();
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

  function onState() {
    pendingOrder = null;   // a fresh snapshot is the authority on order
    render();
  }

  /* A click on a taskbar chip names one device: open on that card, in the "all"
     list, with the keyboard on it. VOID's panel already did this; this skin
     opened at the top instead, so the same click answered differently depending
     on the skin. */
  function focusDevice(id) {
    if (!id) return;
    focusId = id;
    filterPinned = false;
    query = '';
    search.value = '';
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
    count.textContent = String(error && error.message ? error.message : error);
  });
})();
