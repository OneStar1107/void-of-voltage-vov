/* ==========================================================================
   VOV · tray menu plumbing, shared by the three menu skins.

   The menu is a real window, so the page Windows used to draw for us is now
   three pages that differ in structure (a list, a floating card, a paper slip).
   Everything that is not structure lives here: reading the one state the three
   pages share, running a row, the honest status line, and the keyboard.

   Rule of the house: a row is never a decoration. It either runs the command
   behind it or prints why it could not - the menu never closes on a silent error.
   ========================================================================== */
(function (global) {
  'use strict';

  var tauri = global.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;

  var state = null;
  var hooks = null;
  var busy = false;

  function L(zh, en) { return state && state.lang === 'en' ? en : zh; }

  function textOf(error) {
    if (!error) return 'unknown error';
    if (typeof error === 'string') return error;
    return String(error.message || error);
  }

  /* The last read is the only number in the header. An unknown one is a dash,
     never a made-up 00:00. */
  function time(ms) {
    if (!ms || ms <= 0) return '—';
    var date = new Date(ms);
    function pad(value) { return (value < 10 ? '0' : '') + value; }
    return pad(date.getHours()) + ':' + pad(date.getMinutes());
  }

  function status(text, kind) {
    if (hooks && hooks.status) hooks.status(text || '', kind || '');
  }

  /* The alignment chips say 左对 / 右对: the menu is a command list, and the
     longer "左对齐" makes the three-up control taller than it needs to be. The
     full word stays in the dialogue and in the accessible name. */
  function shortAlign(text) {
    if (!state || state.lang === 'en') return text;
    return String(text).replace(/对齐$/, '对');
  }

  function paint() {
    if (!state || !hooks || !hooks.render) return;
    hooks.render(state, { L: L, time: time, shortAlign: shortAlign });
  }

  /* ---------------- rows ---------------- */

  function items() {
    return Array.prototype.slice.call(document.querySelectorAll('[data-item]'))
      .filter(function (el) { return !el.disabled && el.offsetParent !== null; });
  }

  function focusAt(index) {
    var list = items();
    if (!list.length) return;
    var at = ((index % list.length) + list.length) % list.length;
    list[at].focus();
  }

  function move(delta) {
    var list = items();
    if (!list.length) return;
    var at = list.indexOf(document.activeElement);
    if (at < 0) { focusAt(delta > 0 ? 0 : list.length - 1); return; }
    focusAt(at + delta);
  }

  function load() {
    if (!invoke) { status('E_TAURI: invoke is unavailable', 'bad'); return; }
    invoke('vov_menu_state').then(function (next) {
      state = next;
      paint();
      focusAt(0);
    }).catch(function (error) {
      status(textOf(error), 'bad');
    });
  }

  function close() {
    if (!invoke) return;
    invoke('vov_menu_close').catch(function (error) {
      // Losing focus hides the window anyway, so this only fails in a shell that
      // is already gone - and then the user deserves to read that.
      status(textOf(error), 'bad');
    });
  }

  function setBusy(on) {
    busy = on;
    document.documentElement.classList.toggle('busy', on);
    if (hooks && hooks.busy) hooks.busy(on);
  }

  /* ---------------- actions ---------------- */

  function act(action) {
    if (!invoke || !action || busy) return;
    setBusy(true);
    if (action === 'refresh') {
      status(L('正在读取设备…', 'Reading devices…'), 'wait');
    }
    invoke('vov_menu_pick', { action: action }).then(function (reply) {
      setBusy(false);
      if (reply && reply.state) { state = reply.state; paint(); }
      if (reply && reply.refreshed !== null && reply.refreshed !== undefined) {
        status(
          L('已刷新', 'Refreshed') + ' · ' + reply.refreshed + ' ' + L('台设备', 'devices'),
          'ok'
        );
        global.setTimeout(close, 640);
        return;
      }
      // Every row is done once it has run; the check marks exist so the next
      // open shows where the setting landed, not to hold the menu up.
      if (reply && reply.close) { close(); return; }
      status('', '');
    }).catch(function (error) {
      setBusy(false);
      status(L('没成功', 'Failed') + ' · ' + textOf(error), 'bad');
    });
  }

  /* ---------------- keyboard ---------------- */

  document.addEventListener('keydown', function (event) {
    if (event.key === 'ArrowDown') { event.preventDefault(); move(1); return; }
    if (event.key === 'ArrowUp') { event.preventDefault(); move(-1); return; }
    if (event.key === 'Home') { event.preventDefault(); focusAt(0); return; }
    if (event.key === 'End') { event.preventDefault(); focusAt(items().length - 1); return; }
    if (event.key === 'Escape') { event.preventDefault(); close(); return; }
    // A menu traps Tab instead of walking out of itself.
    if (event.key === 'Tab') { event.preventDefault(); move(event.shiftKey ? -1 : 1); }
  });

  document.addEventListener('focusin', function (event) {
    var target = event.target;
    items().forEach(function (el) { el.classList.toggle('cur', el === target); });
  }, true);

  document.addEventListener('focusout', function (event) {
    var target = event.target;
    if (target && target.classList) target.classList.remove('cur');
  }, true);

  document.addEventListener('click', function (event) {
    var el = event.target && event.target.closest ? event.target.closest('[data-act]') : null;
    // A menu is dismissed by a click on anything that is not one of its rows.
    // The old handler returned here, so the header, the status line and every
    // blank margin swallowed the click and the menu stayed up.
    if (!el) { close(); return; }
    event.preventDefault();
    act(el.getAttribute('data-act'));
  });

  // The menu is the context menu; a second one inside it is noise.
  document.addEventListener('contextmenu', function (event) { event.preventDefault(); });

  /* ---------------- boot ---------------- */

  function start(options) {
    hooks = options || {};
    load();
  }

  /* Called by Rust after the window is shown: the page re-reads the state, so a
     menu that was left open before a preference moved cannot lie. */
  global.__vovMenuOpen = function () {
    if (!hooks) return;
    status('', '');
    load();
  };

  global.VOVMenu = {
    start: start,
    L: L,
    act: act,
    close: close,
    time: time
  };
})(window);
