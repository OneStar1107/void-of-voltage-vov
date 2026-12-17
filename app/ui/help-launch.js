/* ==========================================================================
   VOV · Help & support header entry (T3)
   Injected into the three settings pages once the RP snapshot has settled.
   The entry lives in each skin's native header action group (VOID .topr,
   AURORA .tools, PORCELAIN .mast-r) and opens two rows: Device diagnostics
   (VOVHelp.diag.open({ mode: 'snapshot' })) and Ticket (VOVHelp.ticket.open({})).
   When any overlay is open the entry is hidden so the wizard/dialogs own the screen.
   ========================================================================== */
(function (global) {
  'use strict';

  var VOVHelp = global.VOVHelp = global.VOVHelp || {};
  try { global.addEventListener('error', function (ev) { try { var iv = global.__TAURI__ && global.__TAURI__.core && global.__TAURI__.core.invoke; if (iv) iv('vov_ui_audit', { data: JSON.stringify({ dbg: 'window-error', message: String(ev.message || ''), file: String(ev.filename || ''), line: ev.lineno || 0, col: ev.colno || 0 }) }); } catch (e) {} }); } catch (e) {}
  var ROOT_ID = 'vovHelpLaunch';
  var TOASTS_ID = 'vovHelpLaunchToasts';

  var SVG_HELP = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><circle cx="12" cy="12" r="9"/><path d="M9.6 9.3a2.5 2.5 0 1 1 3.6 2.2c-.8.4-1.2.9-1.2 1.8"/><circle cx="12" cy="16.8" r=".9" fill="currentColor" stroke="none"/></svg>';
  var SVG_WAVE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M2.5 12h4l2.3-6 3.2 12 2.4-9 1.4 3h5.7"/></svg>';
  var SVG_BUBBLE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M4 5.5h16v10.5H10l-4.5 3.5V16H4z"/><circle cx="9" cy="10.5" r=".95" fill="currentColor" stroke="none"/><circle cx="12.5" cy="10.5" r=".95" fill="currentColor" stroke="none"/><circle cx="16" cy="10.5" r=".95" fill="currentColor" stroke="none"/></svg>';
  var SVG_CHEV = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M9 6l6 6-6 6"/></svg>';

  var root = null;
  var btn = null;
  var pop = null;
  var diagRow = null;
  var ticketRow = null;
  var toastHost = null;
  var toastTimer = null;
  var observer = null;
  var lastBlocked = null;
  var isOpen = false;

  function isEn() {
    var lang = (global.RP && typeof global.RP.lang === 'string' && global.RP.lang) || (document.documentElement && document.documentElement.lang) || 'zh';
    return /^en/i.test(lang);
  }

  function L(zh, en) { return isEn() ? en : zh; }

  function errText(err) {
    if (err == null) return '';
    if (typeof err === 'string') return err;
    return err.message ? String(err.message) : String(err);
  }

  function detectSkin() {
    var s = (document.body && document.body.getAttribute('data-skin')) || '';
    if (s === 'void' || s === 'aurora' || s === 'porcelain') return s;
    if (global.RP && global.RP.prefs && global.RP.prefs.skin) {
      var k = String(global.RP.prefs.skin).toLowerCase();
      if (k === 'void' || k === 'aurora' || k === 'porcelain') return k;
    }
    var m = /settings-(void|aurora|porcelain)\.html/i.exec(global.location && global.location.pathname || '');
    if (m) return m[1].toLowerCase();
    return 'aurora';
  }

  function reducedMotion() {
    try {
      if (global.matchMedia && global.matchMedia('(prefers-reduced-motion: reduce)').matches) return true;
    } catch (e) { /* optional */ }
    if (global.RP && typeof global.RP.reduceMotion === 'function') {
      try { if (global.RP.reduceMotion()) return true; } catch (e) { /* optional */ }
    }
    return false;
  }

  function makeRow(kind, iconSvg) {
    var row = document.createElement('button');
    row.type = 'button';
    row.className = 'vhl-row';
    row.setAttribute('role', 'menuitem');
    row.setAttribute('data-help', kind);
    var icon = document.createElement('span');
    icon.className = 'vhl-row-ico';
    icon.setAttribute('aria-hidden', 'true');
    icon.innerHTML = iconSvg;
    var label = document.createElement('span');
    label.className = 'vhl-row-label';
    var tag = document.createElement('span');
    tag.className = 'vhl-row-tag';
    tag.setAttribute('aria-hidden', 'true');
    tag.textContent = kind === 'diag' ? '01' : '02';
    var chev = document.createElement('span');
    chev.className = 'vhl-row-chev';
    chev.setAttribute('aria-hidden', 'true');
    chev.innerHTML = SVG_CHEV;
    row.appendChild(icon);
    row.appendChild(label);
    row.appendChild(tag);
    row.appendChild(chev);
    return row;
  }

  function applyButtonSkin(skin) {
    if (!btn) return;
    if (btn.getAttribute('data-vhl-skin') === skin) return;
    btn.setAttribute('data-vhl-skin', skin);
    var nativeClass = skin === 'void' ? 'btn' : skin === 'aurora' ? 'iconbtn' : 'prclose';
    btn.className = 'vhl-btn ' + nativeClass;
    var ico = btn.querySelector('.vhl-btn-ico');
    if (!ico) return;
    if (skin === 'porcelain') {
      ico.innerHTML = '';
      var q = document.createElement('span');
      q.className = 'vhl-btn-q';
      q.setAttribute('aria-hidden', 'true');
      q.textContent = '?';
      ico.appendChild(q);
    } else {
      ico.innerHTML = SVG_HELP;
    }
  }

  function applyLang() {
    if (!root) return;
    var helpText = L('\u5e2e\u52a9\u4e0e\u652f\u6301', 'Help & support');
    var label = btn.querySelector('.vhl-btn-label');
    if (label) label.textContent = helpText;
    btn.setAttribute('aria-label', helpText);
    btn.setAttribute('title', helpText);
    pop.setAttribute('aria-label', helpText);
    var dl = diagRow.querySelector('.vhl-row-label');
    if (dl) dl.textContent = L('\u8bbe\u5907\u8bca\u65ad', 'Device diagnostics');
    diagRow.setAttribute('aria-label', L('\u8bbe\u5907\u8bca\u65ad', 'Device diagnostics'));
    var tl = ticketRow.querySelector('.vhl-row-label');
    if (tl) tl.textContent = L('\u5de5\u5355', 'Ticket');
    ticketRow.setAttribute('aria-label', L('\u5de5\u5355', 'Ticket'));
  }

  function applySkin() {
    if (!root) return;
    var skin = detectSkin();
    if (root.getAttribute('data-skin') !== skin) {
      root.setAttribute('data-skin', skin);
      pop.setAttribute('data-skin', skin);
    }
    applyButtonSkin(skin);
    root.classList.toggle('is-reduced', reducedMotion());
  }

  function showToast(text, isErr) {
    if (!toastHost) return;
    if (toastTimer) { clearTimeout(toastTimer); toastTimer = null; }
    toastHost.innerHTML = '';
    var node = document.createElement('div');
    node.className = 'vhl-toast' + (isErr ? ' err' : '');
    node.setAttribute('role', isErr ? 'alert' : 'status');
    node.textContent = text;
    toastHost.appendChild(node);
    toastTimer = setTimeout(function () {
      toastTimer = null;
      if (node.parentNode) node.parentNode.removeChild(node);
    }, 5000);
  }

  function isVisible(el) {
    if (!el || el.hidden) return false;
    try {
      var cs = global.getComputedStyle ? global.getComputedStyle(el) : null;
      if (cs && (cs.display === 'none' || cs.visibility === 'hidden' || cs.opacity === '0')) return false;
    } catch (e) { /* optional */ }
    if (typeof el.getClientRects === 'function') {
      try { if (el.getClientRects().length === 0) return false; } catch (e) { /* optional */ }
    }
    return true;
  }

  function modalVisible() {
    var nodes = document.querySelectorAll('#vovwiz, .vovwiz, [role="dialog"][aria-modal="true"], [role="alertdialog"][aria-modal="true"], dialog[open]');
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      if (!node || root === node || (root && root.contains(node))) continue;
      if (isVisible(node)) return true;
    }
    return false;
  }

  function guardBlocked() {
    var d = VOVHelp.diag;
    if (d && typeof d.isOpen === 'function' && d.isOpen()) return true;
    var t = VOVHelp.ticket;
    if (t && typeof t.isOpen === 'function' && t.isOpen()) return true;
    var overlay = document.querySelector('.vht-root, #vov-diag-overlay');
    if (overlay && isVisible(overlay)) return true;
    return modalVisible();
  }

  function updateGuard() {
    if (!root || !document.body) return;
    var blocked = guardBlocked();
    if (blocked === lastBlocked) {
      if (blocked && !root.hidden) root.hidden = true;
      return;
    }
    lastBlocked = blocked;
    if (blocked) {
      if (isOpen) closePop(false);
      var active = document.activeElement;
      if (active && root.contains(active) && typeof active.blur === 'function') {
        try { active.blur(); } catch (e) { /* optional */ }
      }
      root.hidden = true;
    } else {
      root.hidden = false;
    }
    document.body.classList.toggle('vhl-overlay-open', blocked);
  }

  function observeOverlays() {
    if (!global.MutationObserver || !document.body) return;
    if (observer) { try { observer.disconnect(); } catch (e) { /* optional */ } }
    observer = new global.MutationObserver(function () { updateGuard(); });
    try {
      observer.observe(document.body, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ['class', 'style', 'hidden', 'aria-hidden', 'aria-modal', 'role', 'open']
      });
    } catch (e) { observer = null; }
  }

  function openPop(returnFocusRow) {
    if (!root || !pop || root.hidden || guardBlocked()) return;
    pop.hidden = false;
    isOpen = true;
    btn.setAttribute('aria-expanded', 'true');
    root.classList.add('is-open');
    applyLang();
    if (returnFocusRow) {
      try { diagRow.focus(); } catch (e) { /* ignore */ }
    }
  }

  function closePop(returnFocus) {
    if (!root || !pop || !isOpen) return;
    pop.hidden = true;
    isOpen = false;
    btn.setAttribute('aria-expanded', 'false');
    root.classList.remove('is-open');
    if (returnFocus) {
      try { btn.focus(); } catch (e) { /* ignore */ }
    }
  }

  function togglePop(keyboard) {
    if (guardBlocked()) { updateGuard(); return; }
    if (isOpen) closePop(false);
    else openPop(!!keyboard);
  }

  function runAction(kind) {
    if (kind === 'diag') {
      var d = VOVHelp.diag;
      if (!d || typeof d.open !== 'function') {
        showToast(L('\u8bbe\u5907\u8bca\u65ad\u6a21\u5757\u672a\u52a0\u8f7d\uff0c\u8bf7\u91cd\u542f\u5e94\u7528\u540e\u91cd\u8bd5\u3002', 'The diagnostics module is unavailable. Restart the app and try again.'), true);
        return;
      }
      try {
        var r = d.open({ mode: 'snapshot' });
        if (r && typeof r.catch === 'function') r.catch(function (err) {
          showToast(L('\u65e0\u6cd5\u6253\u5f00\u8bbe\u5907\u8bca\u65ad\uff1a', 'Could not open device diagnostics: ') + errText(err), true);
        });
      } catch (err) {
        showToast(L('\u65e0\u6cd5\u6253\u5f00\u8bbe\u5907\u8bca\u65ad\uff1a', 'Could not open device diagnostics: ') + errText(err), true);
      }
      updateGuard();
      return;
    }
    var t = VOVHelp.ticket;
    if (!t || typeof t.open !== 'function') {
      showToast(L('\u5de5\u5355\u6a21\u5757\u672a\u52a0\u8f7d\uff0c\u8bf7\u91cd\u542f\u5e94\u7528\u540e\u91cd\u8bd5\u3002', 'The ticket module is unavailable. Restart the app and try again.'), true);
      return;
    }
    try {
      t.open({});
    } catch (err) {
      showToast(L('\u65e0\u6cd5\u6253\u5f00\u5de5\u5355\uff1a', 'Could not open ticket: ') + errText(err), true);
    }
    updateGuard();
  }

  function wire() {
    document.addEventListener('click', function (event) {
      var hubBtn = event.target && event.target.closest ? event.target.closest('[data-act="adapt-hub"]') : null;
      if (!hubBtn) return;
      event.preventDefault();
      event.stopPropagation();
      openAdaptHub();
    }, true);
    btn.addEventListener('click', function (event) {
      event.stopPropagation();
      var keyboard = typeof event.detail === 'number' && event.detail === 0;
      togglePop(keyboard);
    });
    diagRow.addEventListener('click', function () {
      closePop(false);
      runAction('diag');
    });
    ticketRow.addEventListener('click', function () {
      closePop(false);
      runAction('ticket');
    });
    document.addEventListener('click', function (event) {
      if (!isOpen || !root) return;
      if (root.contains(event.target)) return;
      closePop(false);
    });
    document.addEventListener('keydown', function (event) {
      if (!isOpen || !root) return;
      if (guardBlocked()) return;
      var key = event.key;
      if (key === 'Escape' || key === 'Esc') {
        event.preventDefault();
        event.stopPropagation();
        if (typeof event.stopImmediatePropagation === 'function') event.stopImmediatePropagation();
        closePop(true);
        return;
      }
      if (key === 'ArrowDown' || key === 'ArrowUp' || key === 'Home' || key === 'End') {
        var rows = [diagRow, ticketRow];
        var active = document.activeElement;
        var idx = rows.indexOf(active);
        var next = 0;
        if (key === 'ArrowDown') next = idx < 0 ? 0 : (idx + 1) % rows.length;
        else if (key === 'ArrowUp') next = idx <= 0 ? rows.length - 1 : idx - 1;
        else if (key === 'Home') next = 0;
        else next = rows.length - 1;
        event.preventDefault();
        event.stopPropagation();
        try { rows[next].focus(); } catch (e) { /* ignore */ }
        return;
      }
      if (key === 'Tab') {
        var list = [diagRow, ticketRow];
        event.preventDefault();
        event.stopPropagation();
        var i = list.indexOf(document.activeElement);
        var n = event.shiftKey ? (i <= 0 ? list.length - 1 : i - 1) : (i < 0 || i === list.length - 1 ? 0 : i + 1);
        try { list[n].focus(); } catch (e) { /* ignore */ }
      }
    }, true);
  }

  function findHost(skin) {
    var selector = skin === 'void' ? 'header.top .topr' : skin === 'aurora' ? 'header.apphead .tools' : 'header .mast-r';
    var host = document.querySelector(selector);
    if (host && host.closest && host.closest('header')) {
      var header = host.closest('header');
      return {
        el: host,
        before: host.querySelector('#minBtn') || host.querySelector('[data-act="minimize"]'),
        header: header,
        fallback: false
      };
    }
    var navSelector = skin === 'void' ? '#idxrail' : skin === 'aurora' ? '#nav' : '#marginNav';
    var nav = document.querySelector(navSelector) || document.querySelector('nav');
    if (nav) return { el: nav, before: nav.firstChild, header: null, fallback: true };
    var main = document.querySelector('main') || document.querySelector('.doc');
    if (main && main.parentNode) return { el: main.parentNode, before: main, header: null, fallback: true };
    return { el: document.body, before: document.body.firstChild, header: null, fallback: true };
  }

  function build() {
    if (document.getElementById(ROOT_ID)) return;

    var skin = detectSkin();
    root = document.createElement('div');
    root.id = ROOT_ID;
    root.className = 'vhl-root';
    root.setAttribute('data-skin', skin);
    root.classList.toggle('is-reduced', reducedMotion());

    pop = document.createElement('div');
    pop.id = 'vhlPop';
    pop.className = 'vhl-pop';
    pop.setAttribute('data-skin', skin);
    pop.setAttribute('role', 'menu');
    pop.hidden = true;
    diagRow = makeRow('diag', SVG_WAVE);
    ticketRow = makeRow('ticket', SVG_BUBBLE);
    pop.appendChild(diagRow);
    pop.appendChild(ticketRow);

    btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'vhl-btn';
    btn.setAttribute('aria-haspopup', 'true');
    btn.setAttribute('aria-expanded', 'false');
    btn.setAttribute('aria-controls', 'vhlPop');
    var ico = document.createElement('span');
    ico.className = 'vhl-btn-ico';
    ico.setAttribute('aria-hidden', 'true');
    ico.innerHTML = SVG_HELP;
    var label = document.createElement('span');
    label.className = 'vhl-btn-label';
    btn.appendChild(ico);
    btn.appendChild(label);
    applyButtonSkin(skin);

    root.appendChild(pop);
    root.appendChild(btn);

    var host = findHost(skin);
    if (host.header) host.header.classList.add('vhl-host');
    if (host.fallback) root.classList.add('vhl-fallback');
    if (host.el && host.before && host.before.parentNode === host.el) {
      host.el.insertBefore(root, host.before);
    } else if (host.el) {
      if (host.fallback) host.el.insertBefore(root, host.el.firstChild);
      else host.el.appendChild(root);
    } else {
      document.body.appendChild(root);
    }

    toastHost = document.createElement('div');
    toastHost.id = TOASTS_ID;
    toastHost.className = 'vhl-toasts';
    toastHost.setAttribute('aria-live', 'polite');
    toastHost.setAttribute('aria-atomic', 'false');
    document.body.appendChild(toastHost);

    wire();
    applyLang();

    lastBlocked = guardBlocked();
    root.hidden = lastBlocked;
    if (document.body) document.body.classList.toggle('vhl-overlay-open', lastBlocked);
    observeOverlays();

    if (global.RP && typeof global.RP.on === 'function') {
      try {
        global.RP.on(function () {
          applyLang();
          applySkin();
          updateGuard();
        });
      } catch (e) { /* RP subscription is optional */ }
    }
  }

  function whenReady() {
    return new Promise(function (resolve) {
      var done = false;
      function finish() {
        if (done) return;
        done = true;
        resolve();
      }
      function afterDom() {
        var rp = global.RP;
        if (rp && rp.ready && typeof rp.ready.then === 'function') {
          rp.ready.then(function () { setTimeout(finish, 30); }, function () { finish(); });
          /* Never leave the entry missing if the backend never settles. */
          setTimeout(finish, 4000);
        } else {
          setTimeout(finish, 0);
        }
      }
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', afterDom, { once: true });
      } else {
        afterDom();
      }
    });
  }

  function start() {
    whenReady().then(function () {
      if (document.body) build();
    });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, { once: true });
  } else {
    start();
  }
  function closeAdaptOverlay() {
    var n = document.getElementById('vhlAdapt');
    if (n && n.parentNode) n.parentNode.removeChild(n);
  }
  function onAdaptMessage(ev) {
    if (ev && ev.data && ev.data.type === 'vov-adapt-close') closeAdaptOverlay();
  }
  function adaptBridgeInvoke(cmd, args) {
    try { return global.__TAURI__.core.invoke(cmd, args || {}); } catch (e) { return Promise.reject(e); }
  }
  function openAdaptOverlay() {
    global.__vovAdaptInvoke = adaptBridgeInvoke;
    closeAdaptOverlay();
    var skin = detectSkin();
    var wrap = document.createElement('div');
    wrap.id = 'vhlAdapt';
    wrap.className = 'vhl-adapt';
    wrap.setAttribute('data-skin', skin);
    wrap.innerHTML = '<iframe class="vhl-adapt-frame" src="adapt-' + skin + '.html" title="AI 适配助手"></iframe>';
    // Blank backdrop clicks must not close the AI adapter overlay; only its own X/close.
    document.body.appendChild(wrap);
    global.addEventListener('message', onAdaptMessage);
    var first = wrap.querySelector('iframe');
    if (first) { try { first.focus(); } catch (e) {} }
  }
  function openAdaptHub() {
    if (guardBlocked()) return;
    closePop(false);
    var old = document.getElementById('vhlHub');
    if (old && old.parentNode) old.parentNode.removeChild(old);
    var skin = detectSkin();
    var hub = document.createElement('div');
    hub.id = 'vhlHub';
    hub.className = 'vhl-hub';
    hub.setAttribute('data-skin', skin);
    hub.innerHTML =
      '<div class="vhl-hub-card" role="dialog" aria-modal="true" aria-label="' + L('新设备适配', 'New device setup') + '">' +
      '<div class="vhl-hub-head"><span>' + L('新设备适配', 'New device setup') + '</span>' +
      '<button type="button" class="vhl-hub-x" data-hub="back" aria-label="' + L('关闭', 'Close') + '">\u00d7</button></div>' +
      '<button type="button" class="vhl-hub-row" data-hub="diag"><b>' + L('先做设备诊断', 'Run diagnostics first') + '</b><small>' + L('查看只读快照，或按步骤引导采集证据', 'View the read-only snapshot or run the guided capture') + '</small></button>' +
      '<button type="button" class="vhl-hub-row" data-hub="self"><b>' + L('AI 适配', 'AI adapt') + '</b><small>' + L('AI 适配助手：生成诊断与提示词，交给 Agent 写规则', 'AI adapter: generate diagnostics and a prompt for an Agent to write a rule') + '</small></button>' +
      '<button type="button" class="vhl-hub-row" data-hub="author"><b>' + L('申请作者适配', 'Ask the author to adapt') + '</b><small>' + L('打开工单 · 新设备适配，自动附上诊断报告', 'Open Ticket · New device support with the diagnostics attached') + '</small></button>' +
      '</div>';
    document.body.appendChild(hub);
    function close() {
      if (hub.parentNode) hub.parentNode.removeChild(hub);
      document.removeEventListener('keydown', onKey, true);
    }
    function onKey(e) {
      if (e.key === 'Escape' || e.key === 'Esc') {
        e.preventDefault(); e.stopPropagation();
        if (e.stopImmediatePropagation) e.stopImmediatePropagation();
        close();
      }
    }
    hub.addEventListener('click', function (e) {
      e.stopPropagation();
      var t = e.target && e.target.closest ? e.target.closest('[data-hub]') : null;
      if (!t) return;
      var act = t.getAttribute('data-hub');
      if (act === 'back') { close(); return; }
      close();
      if (act === 'diag') {
        if (VOVHelp.diag) VOVHelp.diag.open({ mode: 'snapshot' });
      } else if (act === 'self') {
        openAdaptOverlay();
      } else if (act === 'author') {
        if (VOVHelp.ticket) VOVHelp.ticket.open({ kind: 'adapt' });
      }
    });
    document.addEventListener('keydown', onKey, true);
    var first = hub.querySelector('[data-hub="diag"]');
    if (first) { try { first.focus(); } catch (e) {} }
  }
  VOVHelp.adaptHub = { open: openAdaptHub };
})(window);
