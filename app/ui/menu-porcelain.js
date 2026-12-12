/* VOV · tray menu · PORCELAIN ---------------------------------------------
   PORCELAIN prints instead of drawing: side and alignment are indented rows with
   dotted leaders, each ticked in the right margin like a tally on a receipt. */
(function () {
  'use strict';

  var TEXT = {
    sideLeft: ['任务栏左侧', 'Left of taskbar'],
    sideRight: ['任务栏右侧', 'Right of taskbar'],
    align: ['对齐', 'Align'],
    menu: ['菜单', 'Menu']
  };

  function all(selector) { return Array.prototype.slice.call(document.querySelectorAll(selector)); }
  function one(selector) { return document.querySelector(selector); }

  var root = one('.slip');
  var statusEl = one('[data-status]');

  function setStatus(text, kind) {
    statusEl.textContent = text || '';
    statusEl.className = 'status' + (kind ? ' ' + kind : '');
    statusEl.title = text || '';
  }

  function render(state, helpers) {
    var L = helpers.L;
    root.setAttribute('aria-label', L(TEXT.menu[0], TEXT.menu[1]));
    one('[data-time]').textContent = helpers.time(state.lastReadMs);

    all('[data-label]').forEach(function (el) {
      var key = el.getAttribute('data-label');
      var text = state.labels[key];
      if (key === 'alignLeft' || key === 'alignRight') text = helpers.shortAlign(text);
      if (text !== undefined) el.textContent = text;
    });

    all('[data-text]').forEach(function (el) {
      var pair = TEXT[el.getAttribute('data-text')];
      if (pair) el.textContent = L(pair[0], pair[1]);
    });

    all('[data-check]').forEach(function (el) {
      el.textContent = state[el.getAttribute('data-check')] ? '✓' : '';
    });

    all('[role="menuitemcheckbox"]').forEach(function (el) {
      el.setAttribute('aria-checked', state[el.getAttribute('data-act')] ? 'true' : 'false');
    });

    // The right strip can only be right-aligned: centre and left would start the
    // row next to the app buttons. Hide those two choices instead of offering a
    // command the band will refuse (0.9.4.1.0.3).
    var rightOnly = state.side === 'right';
    all('[data-act="align:left"], [data-act="align:center"]').forEach(function (el) {
      el.hidden = rightOnly;
    });

    all('[data-dep]').forEach(function (el) {
      var on = state[el.getAttribute('data-dep')] === el.getAttribute('data-val');
      el.classList.toggle('on', on);
      el.setAttribute('aria-pressed', on ? 'true' : 'false');
      var tick = el.querySelector('.ck');
      if (tick) tick.textContent = on ? '✓' : '';
    });
  }

  VOVMenu.start({ render: render, status: setStatus });
})();
