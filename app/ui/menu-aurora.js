/* VOV · tray menu · AURORA ------------------------------------------------
   AURORA keeps the air: the check for "start with Windows" is a lit switch, side
   and alignment are segmented controls, and the last row group sits on a hairline
   at the bottom of the card. */
(function () {
  'use strict';

  var TEXT = {
    side: ['侧边', 'Side'],
    sideLeft: ['左', 'Left'],
    sideRight: ['右', 'Right'],
    align: ['对齐', 'Align'],
    menu: ['VOV 菜单', 'VOV menu']
  };

  function all(selector) { return Array.prototype.slice.call(document.querySelectorAll(selector)); }
  function one(selector) { return document.querySelector(selector); }

  var root = one('.card');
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
      var on = !!state[el.getAttribute('data-check')];
      el.textContent = on ? '✓' : '';
      el.classList.toggle('on', on);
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
    });

    all('[role="group"]').forEach(function (el) {
      var dep = el.querySelector('[data-dep]');
      var pair = dep ? TEXT[dep.getAttribute('data-dep')] : null;
      if (pair) el.setAttribute('aria-label', L(pair[0], pair[1]));
    });
  }

  VOVMenu.start({ render: render, status: setStatus });
})();
