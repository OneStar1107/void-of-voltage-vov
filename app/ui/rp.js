/* ==========================================================================
   VOV · RP facade (M1)
   Method surface mirrors design/prototypes/core.js, but state lives in Rust.
   Every getter is synchronous and reads the latest snapshot; every mutation
   invokes a Tauri command and refreshes the cache from the emitted event.
   Load this file as a classic script so the three skins can keep using RP.*.
   ========================================================================== */
(function (global) {
  'use strict';

  var tauri = global.__TAURI__;
  var invoke = tauri && tauri.core && tauri.core.invoke;
  /* Last section/origin sent to the shell; see settingsPage below. */
  var lastPage = '';
  var lastOrigin = '';
  var listen = tauri && tauri.event && tauri.event.listen;

  var snapshot = null;
  var subscribers = [];
  var unlisten = null;

  function emit(reason) {
    subscribers.slice().forEach(function (fn) {
      try { fn(reason || 'update'); } catch (error) { console.warn('RP subscriber failed', error); }
    });
  }

  function apply(next) {
    if (next) snapshot = next;
    emit('state');
  }

  function call(command, args) {
    if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable (open through the Tauri shell)'));
    return invoke(command, args || {}).then(function (next) {
      if (next && next.devices) apply(next);
      return next;
    });
  }

  /* VOV draws its own menus (the tray menu, the panel, the settings rows);
     none of them is a browser menu. WebView2 would otherwise open Chromium's
     own "Back / Reload / Save as / Print / More tools" sheet on any
     right-click that the page did not consume, which reads as a broken app in
     a window that has no back button, no printing and no web page to save.
     One capture-phase listener covers every page that loads RP (panel, the
     three settings windows, the widget, the band, the tooltip-less menus get
     their own copy in their page). */
  try {
    global.document.addEventListener('contextmenu', function (event) {
      event.preventDefault();
      event.stopPropagation();
    }, true);
  } catch (error) { /* no document yet: the page handles its own copy */ }

  function map() { return snapshot && snapshot.i18n ? snapshot.i18n : {}; }

  var RP = {
    ready: null,

    /* ---------- data ---------- */
    get devices() { return snapshot ? snapshot.devices : []; },
    get prefs() { return snapshot ? snapshot.prefs : {}; },
    get wizard() { return snapshot ? snapshot.wizard : {}; },
    get log() { return snapshot ? snapshot.log : []; },
    get notifs() { return snapshot ? snapshot.notifs : []; },
    get lastRead() { return snapshot ? snapshot.lastRead : 0; },
    get lastReadMs() { return snapshot ? snapshot.lastReadMs : 0; },
    get lang() { return snapshot ? snapshot.lang : 'zh'; },
    get i18n() { return map(); },
    get app() { return snapshot ? snapshot.app : null; },
    get widget() { return snapshot ? snapshot.widget : {}; },
    get widgetVisible() { return !!(snapshot && snapshot.widget && snapshot.widget.visible); },
    get BRANDS() { return snapshot ? snapshot.brands : {}; },
    get TYPE_LABEL() { return snapshot ? snapshot.deviceTypes : {}; },
    get SKINS() { return snapshot ? snapshot.skins : []; },
    get PETS() { return snapshot ? snapshot.pets : []; },
    get MAX_TASKBAR() { return snapshot && snapshot.app ? snapshot.app.maxTaskbar : 6; },

    /* ---------- queries (pure reads of Rust-derived values) ---------- */
    byId: function (id) {
      var list = RP.devices;
      for (var i = 0; i < list.length; i++) if (list[i].id === id) return list[i];
      return null;
    },
    stateOf: function (device) { return device && device.state ? device.state : 'unknown'; },
    stateKey: function (device) { return device && device.stateKey ? device.stateKey : 'stUnknown'; },
    nameOf: function (device) {
      if (!device) return '';
      if (device.nameText) return device.nameText;
      if (device.name && typeof device.name === 'object') return device.name[RP.lang] || device.name.zh || '';
      return String(device.name || '');
    },
    brandOf: function (device) {
      var brands = RP.BRANDS;
      return (device && brands[device.brand]) || brands.unknown || { zh: '', en: '', abbr: '?', color: '#8A8A93' };
    },
    brandMark: function (brand, size) {
      return global.brandMark ? global.brandMark(brand, size) : '';
    },
    typeLabel: function (device) { return device && device.typeLabel ? device.typeLabel : ''; },
    pinned: function () { return RP.devices.filter(function (d) { return d.pinned && !d.hidden; }); },
    loose: function () { return RP.devices.filter(function (d) { return !d.pinned && !d.hidden; }); },
    visible: function () { return RP.devices.filter(function (d) { return !d.hidden; }); },
    remaining: function (device) { return device && device.remaining ? device.remaining : null; },
    remainText: function (device) { return device && device.remainText ? device.remainText : ''; },
    fmtPct: function (device) {
      if (!device) return '\u2014';
      if (typeof device.pct === 'string') return device.pct;
      return device.battery == null ? '\u2014' : String(device.battery);
    },
    hostOf: function (device) { return device && device.hostText ? device.hostText : ''; },
    inDnd: function () { return !!(snapshot && snapshot.inDnd); },
    petOf: function () {
      var pet = RP.getPref('pet');
      return RP.PETS.filter(function (item) { return item.id === pet; })[0] || null;
    },
    petImage: function () { return snapshot && snapshot.pet ? snapshot.pet.image : ''; },
    petName: function () { return snapshot && snapshot.pet ? snapshot.pet.name : ''; },

    /* ---------- i18n + formatting ---------- */
    t: function (key, vars) {
      var text = map()[key];
      if (typeof text !== 'string') throw new Error('E_I18N: missing key "' + key + '"');
      if (vars) {
        Object.keys(vars).forEach(function (name) {
          text = text.split('{' + name + '}').join(String(vars[name]));
        });
      }
      return text;
    },
    time: function (ts) {
      var date = new Date(ts || Date.now());
      function pad(value) { return (value < 10 ? '0' : '') + value; }
      return pad(date.getHours()) + ':' + pad(date.getMinutes());
    },
    agoText: function (ts) {
      var minutes = Math.max(0, Math.round((Date.now() - ts) / 60000));
      if (minutes < 1) return RP.t('now');
      if (minutes < 60) return RP.t('minuteAgo', { n: minutes });
      var hours = Math.floor(minutes / 60);
      if (hours < 24) return RP.t('hourAgo', { n: hours });
      return RP.t('dayAgo', { n: Math.floor(hours / 24) });
    },
    escape: function (value) {
      return String(value == null ? '' : value).replace(/[&<>"']/g, function (char) {
        return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char];
      });
    },

    /* ---------- events ---------- */
    on: function (fn) {
      if (typeof fn === 'function') subscribers.push(fn);
      return function () {
        subscribers = subscribers.filter(function (item) { return item !== fn; });
      };
    },
    subscribe: function (fn) { return RP.on(fn); },
    emit: emit,
    onPanelShown: function (fn) {
      if (!listen) return Promise.resolve(function () {});
      return listen('vov://panel-shown', fn);
    },
    onPanelFilter: function (fn) {
      if (!listen) return Promise.resolve(function () {});
      return listen('vov://panel-filter', fn);
    },
    onPanelFocus: function (fn) {
      if (!listen) return Promise.resolve(function () {});
      return listen('vov://panel-focus', fn);
    },

    /* ---------- preferences ---------- */
    getPref: function (key) { return RP.prefs[key]; },
    setPref: function (key, value) { return call('vov_set_pref', { key: key, value: value }); },
    resetPrefs: function () { return call('vov_reset_prefs'); },
    setLang: function (lang) { return call('vov_set_lang', { lang: lang === 'en' ? 'en' : 'zh' }); },

    /* ---------- device mutations ---------- */
    pin: function (id, on) { return call('vov_pin', { id: id, on: !!on }); },
    reorder: function (ids) { return call('vov_reorder', { ids: ids.map(String) }); },
    rename: function (id, name) { return call('vov_rename', { id: id, name: String(name || '') }); },
    hide: function (id, on) { return call('vov_hide', { id: id, on: !!on }); },
    forget: function (id) { return call('vov_forget', { id: id }); },
    setBattery: function (id, value) {
      var battery = value == null || isNaN(value) ? null : Math.max(0, Math.min(100, Math.round(value)));
      return call('vov_set_battery', { id: id, battery: battery }).then(function () { return battery; });
    },
    setDev: function (id, patch) { return call('vov_set_device', { id: id, patch: patch || {} }); },
    // Which surface a single device appears on: 'tray' or 'chip'. The snapshot
    // that comes back is the only truth; the caller must not cache its own copy.
    setDeviceSurface: function (id, surface, on) {
      return call('vov_set_device_surface', { id: String(id), surface: String(surface), on: !!on });
    },

    /* ---------- update (the one networked feature) ---------- */
    updateCheck: function (auto) { return call('vov_update_check', { auto: !!auto }); },
    updateApply: function () { return call('vov_update_apply'); },
    updateState: function () { return call('vov_update_state'); },
    onUpdate: function (fn) {
      if (!listen) return Promise.resolve(function () {});
      return listen('vov://update', fn);
    },

    /* ---------- wizard ---------- */
    wizardSet: function (patch) { return call('vov_wizard_set', { patch: patch || {} }); },
    wizardReset: function () { return call('vov_wizard_reset'); },
    wizardNext: function () { return call('vov_wizard_next'); },
    wizardBack: function () { return call('vov_wizard_back'); },
    /* ---------- real reads (M6) ---------- */
    // Every call below touches a real device endpoint read-only. A scan is the
    // only way the UI learns what hardware is present; it never writes a table.
    scan: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_probe_scan');
    },
    wizardParseCapture: function (text) {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_wizard_parse_capture', { text: String(text == null ? '' : text) });
    },
    wizardFinish: function (args) {
      return call('vov_wizard_finish', {
        deviceId: args && args.deviceId ? String(args.deviceId) : null,
        probeId: args && args.probeId ? String(args.probeId) : null,
        battery: args && args.battery != null ? Math.round(Number(args.battery)) : null,
        hours: args && args.hours != null ? Number(args.hours) : null,
        path: args && args.path ? String(args.path) : null
      });
    },

    /* ---------- log / notifications ---------- */
    addLog: function (kind, zh, en) {
      return call('vov_add_log', { kind: String(kind || ''), zh: String(zh || ''), en: String(en || '') });
    },
    logText: function () {
      if (!snapshot) return '';
      return snapshot.log.map(function (entry) {
        return RP.time(entry.t) + '  ' + (RP.lang === 'en' ? entry.en : entry.zh);
      }).join('\n');
    },
    exportLog: function () { return call('vov_export_log'); },
    diagText: function () {
      if (!snapshot) return '';
      return snapshot.diagText || '';
    },
    history: function (device, days) {
      var target = typeof device === 'string' ? RP.byId(device) : device;
      if (!target) return [];
      var series = days === 7 ? target.history7 : target.history14;
      return Array.isArray(series) ? series : [];
    },

    /* ---------- lifecycle ---------- */
    init: function () { return RP.ready; },
    reset: function () { return RP.resetPrefs(); },
    hidePanel: function () { return call('vov_panel_hide'); },
    /* ---------- settings window (M4) ---------- */
    showSettings: function () { return call('vov_settings_show'); },
    hideSettings: function () { return call('vov_settings_hide'); },
    minimizeSettings: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_settings_minimize');
    },
    /* The shell swaps the skin document inside this window instead of rebuilding
       the window. Two facts make that safe and keep the owner where they were:
       the section they are on, and the origin this page was actually served
       from. Both calls are no-ops outside the settings window (the shell ignores
       other labels) and a repeat is dropped here instead of crossing the IPC. */
    settingsPage: function (page) {
      var id = String(page || '');
      if (!invoke || !id) return Promise.resolve();
      var origin = String(location.origin || '');
      if (id === lastPage && origin === lastOrigin) return Promise.resolve();
      lastPage = id;
      lastOrigin = origin;
      return invoke('vov_settings_page', { page: id, origin: origin }).catch(function () {});
    },
    bootMark: function (name) {
      if (!invoke) return Promise.resolve();
      return invoke('vov_boot_mark', {
        name: String(name),
        at: Math.round((global.performance && performance.now()) || 0)
      }).catch(function () {});
    },
    settingsReady: function () {
      if (!invoke) return Promise.resolve();
      return invoke('vov_settings_ready', {
        at: Math.round((global.performance && performance.now()) || 0),
        state: String(document.readyState || '')
      }).catch(function () {});
    },
    /* ---------- desktop widget (M5) ---------- */
    showWidget: function () { return call('vov_widget_show'); },
    hideWidget: function () { return call('vov_widget_hide'); },
    resetWidgetPosition: function () { return call('vov_widget_reset_position'); },
    widgetToggle: function (on) {
      return (on === undefined ? !RP.widgetVisible : !!on) ? call('vov_widget_show') : call('vov_widget_hide');
    },
    appMetrics: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_app_metrics');
    },
    taskbarMetrics: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_taskbar_metrics');
    },
    showPanel: function (deviceId) { return call('vov_panel_show', { deviceId: deviceId || null }); },
    panelFocusTarget: function () { return call('vov_panel_focus_target'); },
    panelFilter: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_panel_filter');
    },
    setPet: function (id) { return RP.setPref('pet', id); },
    petData: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_pet_data');
    },
    pickPetImage: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_pet_pick');
    },
    clearPetImage: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return invoke('vov_pet_clear');
    },

    /* ---------- reads ---------- */
    refresh: function () {
      if (!invoke) return Promise.reject(new Error('E_TAURI: invoke is unavailable'));
      return call('vov_refresh');
    },
    reload: function () { return call('vov_bootstrap'); }
  };

  // An embedded widget frame (?embed=1) is hosted by the settings window and
  // borrows that page's RP (widget-common.js does the swap). Its own bootstrap
  // must therefore resolve instead of rejecting: an unhandled rejection would
  // paint the widget's own error card over the preview.
  var EMBED = /(^|[?&])embed=1(&|$)/.test(location.search);
  RP.ready = (function () {
    if (!invoke) {
      if (EMBED) return Promise.resolve(RP);
      return Promise.reject(new Error('E_TAURI: open this page through the Tauri shell'));
    }
    return invoke('vov_bootstrap').then(function (next) {
      apply(next);
      if (listen) {
        return listen('vov://state', function (event) { apply(event.payload); }).then(function (stop) {
          unlisten = stop;
          return RP;
        });
      }
      return RP;
    });
  })();

  /* First paint, once. Only recorded under --boot-trace, where it is the end
     of a skin swap: navigate posted -> this line. */
  if (invoke) {
    window.addEventListener('load', function () {
      window.requestAnimationFrame(function () {
        window.requestAnimationFrame(function () { RP.settingsReady(); });
      });
    });
  }

  global.RP = RP;
})(window);
