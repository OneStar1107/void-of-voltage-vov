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
  var displays = [];
  var displayMapSeq = 0;
  var subscribers = [];
  var unlisten = null;

  function emit(reason) {
    subscribers.slice().forEach(function (fn) {
      try { fn(reason || 'update'); } catch (error) { console.warn('RP subscriber failed', error); }
    });
  }

  /* Static chrome cannot call t(): the markup is written before any state
     exists. Those nodes carry a data-i18n-* name instead and are filled here in
     the active language, so an English window has no Chinese aria-label left
     over — a screen reader speaks attributes too, and they were the part the
     eye could not catch. */
  var CHROME = {
    settings: ['设置', 'Settings'],
    refresh: ['立即刷新', 'Refresh now'],
    close: ['关闭', 'Close'],
    search: ['搜索设备', 'Search devices'],
    settingsTitle: ['设置', 'Settings'],
    settingsIndex: ['设置页索引', 'Section index'],
    settingsContent: ['设置内容', 'Settings'],
    livePreview: ['实时预览', 'Live preview'],
    minimize: ['最小化', 'Minimize'],
    minimizeSettings: ['最小化设置', 'Minimize settings'],
    closeSettings: ['关闭设置', 'Close settings'],
    panel: ['电量面板', 'Battery panel'],
    receipt: ['电量收据', 'Battery receipt'],
    contents: ['目录', 'Contents'],
    menu: ['菜单', 'Menu'],
    all: ['全部', 'All'],
    desktop: ['桌面', 'Desktop'],
    total: ['合计 / 平均', 'Total / avg'],
    refreshSnapshot: ['刷新快照', 'Refresh snapshot'],
    closePanel: ['关闭面板', 'Close panel'],
    kbMove: ['切换控件', 'Move focus'],
    kbCommit: ['提交改名', 'Commit rename']
  };

  function chromeText(key) {
    var pair = CHROME[key];
    if (!pair) return key;
    return (snapshot && snapshot.lang === 'en') ? pair[1] : pair[0];
  }

  function hydrateChrome() {
    var lang = snapshot && snapshot.lang === 'en' ? 'en' : 'zh';
    if (document.documentElement.getAttribute('lang') !== lang) {
      document.documentElement.setAttribute('lang', lang);
    }
    function each(selector, setter) {
      var nodes = document.querySelectorAll(selector);
      for (var i = 0; i < nodes.length; i++) setter(nodes[i]);
    }
    each('[data-i18n-aria]', function (el) {
      el.setAttribute('aria-label', chromeText(el.getAttribute('data-i18n-aria')));
    });
    each('[data-i18n-title]', function (el) {
      el.setAttribute('title', chromeText(el.getAttribute('data-i18n-title')));
    });
    each('[data-i18n-text]', function (el) {
      el.textContent = chromeText(el.getAttribute('data-i18n-text'));
    });
    each('[data-i18n-placeholder]', function (el) {
      el.setAttribute('placeholder', chromeText(el.getAttribute('data-i18n-placeholder')));
    });
  }

  function apply(next) {
    if (next) snapshot = next;
    try { hydrateChrome(); } catch (error) { console.warn('RP chrome failed', error); }
    writeCache(false);
    emit('state');
  }

  /* ---------- last-known snapshot ----------
     WebView2 is the slow half of a cold start (the first window can take
     hundreds of milliseconds to exist). The document itself is cheap, so the
     band and the widget paint the last read the moment their page runs and the
     real bootstrap replaces it a moment later. Only fields those surfaces draw
     are stored; logs, diagnostic text and history stay out, and the cache never
     leaves the local WebView profile. */
  var CACHE_KEY = 'vov.snapshot.v1';
  var CACHE_EVERY_MS = 4000;
  var cacheWrittenAt = 0;

  function cachePayload(source) {
    if (!source || !source.devices) return null;
    return {
      devices: source.devices,
      prefs: source.prefs,
      lang: source.lang,
      i18n: source.i18n,
      brands: source.brands,
      deviceTypes: source.deviceTypes,
      skins: source.skins,
      pets: source.pets,
      app: source.app,
      widget: source.widget,
      pet: source.pet,
      lastRead: source.lastRead,
      lastReadMs: source.lastReadMs,
      inDnd: source.inDnd
    };
  }

  function writeCache(force) {
    if (!snapshot) return;
    var now = Date.now();
    if (!force && now - cacheWrittenAt < CACHE_EVERY_MS) return;
    try {
      var payload = cachePayload(snapshot);
      if (!payload) return;
      global.localStorage.setItem(CACHE_KEY, JSON.stringify(payload));
      cacheWrittenAt = now;
    } catch (error) { /* quota/private mode: a miss only costs the old wait */ }
  }

  function readCache() {
    try {
      var raw = global.localStorage.getItem(CACHE_KEY);
      if (!raw) return null;
      var next = JSON.parse(raw);
      if (!next || !next.devices || !next.i18n) return null;
      return next;
    } catch (error) { return null; }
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

  /* Tab must not walk out of a VOV window.
     The panel is a dialog and the settings window is the whole app; the only
     thing past the last control would be the WebView's own chrome, which is
     invisible and unreachable, so focus would vanish and the next Tab would
     start from the document again. Wrapping at both ends keeps the keyboard
     inside the window and makes Shift+Tab deterministic. */
  var FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])';
  function focusables() {
    var all = document.querySelectorAll(FOCUSABLE);
    var out = [];
    for (var i = 0; i < all.length; i++) {
      var el = all[i];
      if (el.getClientRects().length === 0) continue;
      var box = el.getBoundingClientRect();
      if (box.width < 1 || box.height < 1) continue;
      if (el.closest('[aria-hidden="true"]')) continue;
      out.push(el);
    }
    return out;
  }
  try {
    document.addEventListener('keydown', function (event) {
      if (event.key !== 'Tab' || event.altKey || event.ctrlKey || event.metaKey) return;
      var list = focusables();
      if (!list.length) return;
      var first = list[0];
      var last = list[list.length - 1];
      var active = document.activeElement;
      var inside = active && document.documentElement.contains(active);
      if (!event.shiftKey && (!inside || active === last)) {
        event.preventDefault();
        first.focus();
      } else if (event.shiftKey && (!inside || active === first)) {
        event.preventDefault();
        last.focus();
      }
    }, true);
  } catch (error) { /* no document (widget/band frames share RP) */ }


  function map() { return snapshot && snapshot.i18n ? snapshot.i18n : {}; }

  /* ---------- physical-device grouping ----------
     Apple Continuity advertisements, Sony INZONE Buds and Bluetooth SIG
     multi-characteristic rows describe one physical device with several
     battery rows (…-left / …-right / …-case / …-part-XXXX). The panel and the
     settings ledger still read RP.visible() / RP.devices and keep every row.
     Surfaces with one small slot per device (taskbar band, desktop widget and
     their previews/counts) go through primaryParts() so a physical device only
     ever consumes one slot.

     Rule: rows whose id ends in a part suffix group by vidpid + kind (type).
     A Bluetooth multi-characteristic row without a suffix (bt-<key>) joins the
     same group when it is the literal base of a suffixed bt-<key>-part-XXXX
     row — that is the primary characteristic row of that same device, not a
     reason to merge two unrelated keyboards. Within a group the row with the
     lowest numeric battery wins; ties keep table order. With no readable
     battery, the first wired row wins, then the first member. Output keeps the
     group's first appearance in the input table, so device order does not move
     when left/right swaps which one has the lower reading. */
  var PART_SUFFIX = /-(left|right|case|part(?:-[0-9a-f]+|[0-9a-f]+))$/i;
  function partKind(device) {
    if (!device) return '';
    var kind = device.type != null ? device.type : (device.kind != null ? device.kind : device.deviceType);
    return kind == null ? '' : String(kind).trim().toLowerCase();
  }
  function partRowKey(device) {
    if (!device) return '';
    var vidpid = device.vidpid == null ? '' : String(device.vidpid).trim().toUpperCase();
    var kind = partKind(device);
    return vidpid && kind ? vidpid + '|' + kind : '';
  }
  function partInfo(device) {
    if (!device || device.id == null) return null;
    var id = String(device.id);
    var match = PART_SUFFIX.exec(id);
    var rowKey = partRowKey(device);
    if (!match || !rowKey) return null;
    return { rowKey: rowKey, base: id.slice(0, match.index), suffix: match[1].toLowerCase() };
  }
  function numericBattery(device) {
    if (!device) return null;
    var raw = device.battery;
    if (raw == null || raw === '') return null;
    var value = Number(raw);
    return isFinite(value) ? value : null;
  }
  function pickPrimaryPart(members) {
    var best = null;
    var bestLevel = Infinity;
    for (var i = 0; i < members.length; i += 1) {
      var level = numericBattery(members[i]);
      if (level != null && level < bestLevel) { best = members[i]; bestLevel = level; }
    }
    if (best) return best;
    for (var j = 0; j < members.length; j += 1) {
      var row = members[j];
      if (row && (row.state === 'wired' || row.wiredOnly)) return row;
    }
    return members[0] || null;
  }
  function groupParts(list) {
    var rows = Array.isArray(list) ? list : [];
    var partBases = {};
    rows.forEach(function (device) {
      var info = partInfo(device);
      if (info) partBases[info.rowKey + '\u0000' + info.base] = true;
    });
    var order = [];
    var groups = {};
    rows.forEach(function (device, index) {
      if (!device) return;
      var info = partInfo(device);
      var rowKey = info ? info.rowKey : partRowKey(device);
      var key = '';
      if (info) key = rowKey;
      else if (rowKey && device.id != null && partBases[rowKey + '\u0000' + String(device.id)]) key = rowKey;
      if (!key) key = 'single:' + rowKey + '\u0000' + (device.id != null ? String(device.id) : '#' + index);
      var group = groups[key];
      if (!group) {
        group = { key: key, members: [], primary: null };
        groups[key] = group;
        order.push(group);
      }
      group.members.push(device);
    });
    order.forEach(function (group) { group.primary = pickPrimaryPart(group.members); });
    return order;
  }
  function primaryParts(list) {
    return groupParts(list).map(function (group) { return group.primary; }).filter(Boolean);
  }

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
    /* One physical device = one slot for taskbar/widget surfaces. */
    partGroup: function (device) {
      if (Array.isArray(device)) return groupParts(device);
      var info = partInfo(device);
      return info ? info.rowKey : null;
    },
    partGroups: groupParts,
    primaryParts: primaryParts,
    selfTestPartGrouping: function () {
      var checks = 0;
      var failures = [];
      function same(name, actual, expected) {
        checks += 1;
        if (JSON.stringify(actual) !== JSON.stringify(expected)) {
          failures.push(name + ': expected ' + JSON.stringify(expected) + ', got ' + JSON.stringify(actual));
        }
      }
      function ids(list) { return (list || []).map(function (d) { return d && d.id; }); }

      var apple = [
        { id: 'apple-ble-2014-left', vidpid: '004C:2014', type: 'headset', battery: 90, state: 'ok' },
        { id: 'apple-ble-2014-right', vidpid: '004C:2014', type: 'headset', battery: 60, state: 'ok' },
        { id: 'apple-ble-2014-case', vidpid: '004C:2014', type: 'headset', battery: 80, state: 'ok' }
      ];
      same('apple key', RP.partGroup(apple[0]), '004C:2014|headset');
      same('apple lowest battery', ids(RP.primaryParts(apple)), ['apple-ble-2014-right']);
      same('apple groups', RP.partGroups(apple).length, 1);

      var sonyNoBattery = [
        { id: 'hid-054c-0ec2-ff04-1-left', vidpid: '054C:0EC2', type: 'headset', battery: null, state: 'unknown' },
        { id: 'hid-054c-0ec2-ff04-1-right', vidpid: '054C:0EC2', type: 'headset', battery: null, state: 'unknown' },
        { id: 'hid-054c-0ec2-ff04-1-case', vidpid: '054C:0EC2', type: 'headset', battery: null, state: 'unknown' }
      ];
      same('sony first part fallback', ids(RP.primaryParts(sonyNoBattery)), ['hid-054c-0ec2-ff04-1-left']);

      var bleMulti = [
        { id: 'bt-KEY-A', vidpid: '1234:5678', type: 'keyboard', battery: 90, state: 'ok' },
        { id: 'bt-KEY-A-part-0001', vidpid: '1234:5678', type: 'keyboard', battery: 70, state: 'ok' },
        { id: 'bt-KEY-A-part-0002', vidpid: '1234:5678', type: 'keyboard', battery: null, state: 'unknown' }
      ];
      same('bt base joins its part rows', ids(RP.primaryParts(bleMulti)), ['bt-KEY-A-part-0001']);
      same('bt partN suffix', RP.partGroup({ id: 'bt-other-part02', vidpid: '1234:5678', type: 'keyboard' }), '1234:5678|keyboard');

      var mixed = [
        { id: 'a-left', vidpid: '1111:2222', type: 'headset', battery: 70 },
        { id: 'b-left', vidpid: '3333:4444', type: 'headset', battery: 60 },
        { id: 'c-left', vidpid: '1111:2222', type: 'gamepad', battery: 50 },
        { id: 'plain', vidpid: '1111:2222', type: 'headset', battery: 40 }
      ];
      same('vidpid+kind separates groups', ids(RP.primaryParts(mixed)), ['a-left', 'b-left', 'c-left', 'plain']);

      var ordered = [
        { id: 'mouse', vidpid: '2222:3333', type: 'mouse', battery: 50 },
        { id: 'apple-ble-2015-left', vidpid: '004C:2015', type: 'headset', battery: 80 },
        { id: 'apple-ble-2015-right', vidpid: '004C:2015', type: 'headset', battery: 70 },
        { id: 'apple-ble-2015-case', vidpid: '004C:2015', type: 'headset', battery: 60 }
      ];
      same('group keeps table position', ids(RP.primaryParts(ordered)), ['mouse', 'apple-ble-2015-case']);
      ordered[1].battery = 10;
      same('group position stable when primary flips', ids(RP.primaryParts(ordered)), ['mouse', 'apple-ble-2015-left']);
      same('idempotent', ids(RP.primaryParts(RP.primaryParts(ordered))), ids(RP.primaryParts(ordered)));

      var bandRows = [
        { id: 'ble-key', vidpid: '1234:5678', type: 'keyboard', battery: 90, chipShow: true },
        { id: 'ble-key-left', vidpid: '1234:5678', type: 'keyboard', battery: 60, chipShow: false },
        { id: 'ble-key-right', vidpid: '1234:5678', type: 'keyboard', battery: 80, hidden: true },
        { id: 'ble-key-case', vidpid: '1234:5678', type: 'keyboard', battery: 70, chipShow: true }
      ];
      same('band honours chipShow/hidden before grouping', ids(RP.bandScope(bandRows)), ['ble-key-case']);
      same('band all off is empty', ids(RP.bandScope(bandRows.map(function (d) { d.chipShow = false; return d; }))), []);

      var widgetRows = [
        { id: 'sony-left', vidpid: '054C:0EC2', type: 'headset', battery: 80, widgetShow: true },
        { id: 'sony-right', vidpid: '054C:0EC2', type: 'headset', battery: 60, widgetShow: false },
        { id: 'sony-case', vidpid: '054C:0EC2', type: 'headset', battery: 90, widgetShow: true }
      ];
      same('widget honours widgetShow before grouping', ids(RP.widgetScope(widgetRows)), ['sony-left']);
      same('widget slots count groups', RP.widgetSlots(apple, 4).length, 1);
      same('widget all off is empty', ids(RP.widgetScope(widgetRows.map(function (d) { d.widgetShow = false; return d; }))), []);

      return { ok: failures.length === 0, checks: checks, failures: failures };
    },
    /* The panel's list order, one rule for all three skins: devices locked to the
       top come first, the newest lock above the previous one, then every other
       device in the table order the rest of the app uses. "Unlimited" is the
       point: no count is capped here (0.9.4.0.1.3). */
    panelOrder: function (list) {
      var source = (list || RP.visible()).slice();
      var top = source.filter(function (d) { return d.pinned; })
        .sort(function (a, b) { return (b.pinSeq || 0) - (a.pinSeq || 0); });
      var rest = source.filter(function (d) { return !d.pinned; });
      return top.concat(rest);
    },
    /* ---------- surface scopes ----------
       One definition per surface list, because every surface has to draw the
       same devices in the same order: the taskbar band, the desktop widget, the
       settings previews and the panel itself. They used to filter on their own,
       and the widget's per-device switch was honoured by one settings skin and
       not the other two - a count could promise a device the widget would not
       draw. Anything that lists devices asks here. */
    bandScope: function (list) {
      /* 两层开关都要看，和 widgetScope 一致：
         · hidden —— 整台设备被用户从任务栏撤掉（设置页「未在任务栏显示」那一组）；
         · chipShow —— 单台设备在任务栏那一列上的开关。
         以前这里只查 chipShow，于是用户点了「隐藏」，设备仍占着一个芯片位，
         设置页却已经把它归到「未在任务栏显示」，两边对不上。 */
      /* Filter rows by the existing per-device switches first, then one primary
         row per physical-device group. This keeps a switched-off/hidden part off
         the slab while another allowed part of the same device can still fill
         the single slot. */
      var eligible = (list || RP.devices).filter(function (d) {
        return d && !d.hidden && d.chipShow !== false;
      });
      return primaryParts(eligible);
    },
    /* The widget's own whitelist plus the featured filter; the four-slot cap is
       the form's shape, so callers slice with slots() below. The level test is
       here because a device with no level has nothing honest to draw. */
    widgetScope: function (list) {
      var out = (list || RP.devices).filter(function (d) {
        return d && !d.hidden && d.widgetShow !== false && (d.battery != null || d.state === 'wired');
      });
      if (RP.prefs.widgetFilter === 'featured') out = out.filter(function (d) { return d.pinned; });
      return primaryParts(out);
    },
    /* The list the widget actually paints: every form draws up to four slots. */
    widgetSlots: function (list, cap) {
      return RP.widgetScope(list).slice(0, cap == null ? 4 : cap);
    },
    remaining: function (device) { return device && device.remaining ? device.remaining : null; },
    remainText: function (device) { return device && device.remainText ? device.remainText : ''; },
    /* The compact form for a stats cell whose label already says "left":
       the full sentence ("还可用 1 天 6 小时") repeats itself there and gets
       truncated. Same numbers, same rounding, no sentence. */
    remainShort: function (device) {
      var rest = device && device.remaining;
      if (!rest || typeof rest.minutes !== 'number') return '\u2014';
      if (rest.charging) return RP.lang === 'en' ? '~' + rest.minutes + ' min' : '约 ' + rest.minutes + ' 分钟';
      var days = Math.floor(rest.minutes / 1440);
      var hours = Math.floor((rest.minutes % 1440) / 60);
      if (days >= 1) return RP.lang === 'en' ? days + 'd ' + hours + 'h' : days + ' 天 ' + hours + ' 小时';
      return RP.lang === 'en' ? Math.max(1, hours) + 'h' : Math.max(1, hours) + ' 小时';
    },
    /* Human duration for standby: days + hours, or hours + minutes, whichever
       is meaningful. Never prints a made-up value for a missing one. */
    spanText: function (ms) {
      var totalMin = Math.max(1, Math.round((Number(ms) || 0) / 60000));
      var days = Math.floor(totalMin / 1440);
      var hours = Math.floor((totalMin % 1440) / 60);
      var mins = totalMin % 60;
      if (RP.lang === 'en') {
        if (days >= 1) return days + 'd' + (hours > 0 ? ' ' + hours + 'h' : '');
        if (hours > 0) return hours + 'h' + (mins > 0 ? ' ' + mins + 'm' : '');
        return mins + 'm';
      }
      if (days >= 1) return days + ' 天' + (hours > 0 ? ' ' + hours + ' 小时' : '');
      if (hours > 0) return hours + ' 小时' + (mins > 0 ? ' ' + mins + ' 分' : '');
      return mins + ' 分钟';
    },
    /* Standby cell under Active drain: total time the device spent asleep
       during today's local calendar day, including a sleep still in progress.
       The shell banks completed sleep windows per day and adds the ongoing
       window at snapshot time; this only formats that number. */
    standby: function (device) {
      var tr = function (zh, en) { return RP.lang === 'en' ? en : zh; };
      if (!device) return { text: tr('今日待机 ', 'Standby today ') + '\u2014', title: tr('今天还没有待机记录', 'No standby recorded today yet') };
      var total = Math.max(0, Number(device.todayStandbyMs) || 0);
      var asleep = !!device.asleep;
      var since = Number(device.sleepSince) || 0;
      var lastMs = Number(device.sleepLastMs) || 0;
      var lastDrop = Number(device.sleepLastDrop) || 0;
      var rate = Number(device.sleepDrain) || 0;
      var samples = Number(device.sleepSamples) || 0;
      var known = total > 0 || asleep || since > 0 || lastMs > 0;
      if (!known) {
        return { text: tr('今日待机 ', 'Standby today ') + '\u2014', title: tr('今天还没有待机记录', 'No standby recorded today yet') };
      }
      var duration = total < 60000 ? tr('不到 1 分钟', '<1 min') : RP.spanText(total);
      var title = [tr('今天累计待机时间', 'Total standby time today')];
      if (samples > 0 && rate > 0) {
        title.push(tr('实测待机耗电 ' + (rate * 24).toFixed(1) + '% / 天', 'measured standby drain ' + (rate * 24).toFixed(1) + '%/day'));
      }
      if (lastMs > 0) {
        title.push(lastDrop > 0
          ? tr('上次待机 ' + RP.spanText(lastMs) + '，掉电 ' + lastDrop + '%', 'Last asleep ' + RP.spanText(lastMs) + ', lost ' + lastDrop + '%')
          : tr('上次待机 ' + RP.spanText(lastMs) + '，电量未变', 'Last asleep ' + RP.spanText(lastMs) + ', level unchanged'));
      }
      return { text: tr('今日待机 ', 'Standby today ') + duration, title: title.join(tr('；', '; ')) };
    },
    fmtPct: function (device) {
      if (!device) return '\u2014';
      var text = typeof device.pct === 'string' ? device.pct : (device.battery == null ? '\u2014' : String(device.battery));
      /* A projected level (a docked headset that stopped answering) is not a
         measurement, so every surface prints the approximation sign with it. */
      return device.est && text !== '\u2014' ? '\u2248' + text : text;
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
    onPanelFocus: function (fn) {
      if (!listen) return Promise.resolve(function () {});
      return listen('vov://panel-focus', fn);
    },

    /* ---------- preferences ---------- */
    displays: [],
    displayTargetId: function () {
      var list = Array.isArray(displays) ? displays : [];
      if (!list.length) return '';
      var target = (snapshot && snapshot.prefs && snapshot.prefs.displayTarget) || 'primary';
      if (target === 'primary' || target === 'all') {
        var main = list.filter(function (m) { return m.primary; })[0] || list[0];
        return main ? main.id : '';
      }
      if (target === 'secondary') {
        var other = list.filter(function (m) { return !m.primary; })[0];
        return other ? other.id : (list[0] ? list[0].id : '');
      }
      var hit = list.filter(function (m) { return m.id === target; })[0];
      if (hit) return hit.id;
      var fallback = list.filter(function (m) { return m.primary; })[0] || list[0];
      return fallback ? fallback.id : '';
    },
    displayTargetLabel: function () {
      var list = Array.isArray(displays) ? displays : [];
      var target = (snapshot && snapshot.prefs && snapshot.prefs.displayTarget) || 'primary';
      if (target === 'all' && list.length > 1) return RP.t('dispAll');
      var id = RP.displayTargetId();
      var hit = list.filter(function (m) { return m.id === id; })[0];
      if (hit) return (RP.lang === 'en' ? 'Display ' : '显示器 ') + hit.number;
      return RP.t('dispPrimary');
    },
    displayChooserHtml: function (skin) {
      skin = skin === 'aurora' || skin === 'porcelain' ? skin : 'void';
      return '<div class="dmap dmap--' + skin + '" data-display-chooser="' + skin + '" data-pending="' + (Array.isArray(displays) && displays.length ? '0' : '1') + '">' + RP.displayChooserBody(skin) + '</div>';
    },
    displayChooserBody: function (skin) {
      var list = Array.isArray(displays) ? displays : [];
      if (!list.length) return '<div class="dmap-wait" aria-hidden="true"></div>';
      var target = (snapshot && snapshot.prefs && snapshot.prefs.displayTarget) || 'primary';
      var allOn = target === 'all' && list.length > 1;
      var selectedId = RP.displayTargetId();
      var selected = list.filter(function (m) { return m.id === selectedId; })[0] || list[0];
      var minX = list[0].x, minY = list[0].y, maxX = list[0].x + list[0].width, maxY = list[0].y + list[0].height;
      var scaleSum = 0;
      list.forEach(function (m) {
        minX = Math.min(minX, m.x); minY = Math.min(minY, m.y);
        maxX = Math.max(maxX, m.x + m.width); maxY = Math.max(maxY, m.y + m.height);
        scaleSum += (m.scale && m.scale > 0 ? m.scale : 1);
      });
      var avg = scaleSum / list.length;
      var spanX = Math.max(1, (maxX - minX) / avg), spanY = Math.max(1, (maxY - minY) / avg);
      var s = Math.min(900 / spanX, 190 / spanY);
      var totalW = spanX * s, totalH = spanY * s;
      var offX = 50 + (900 - totalW) / 2, offY = 45 + (190 - totalH) / 2;
      var gid = 'dmap-grad-' + (++displayMapSeq);
      var tiles = list.map(function (m) {
        var on = allOn || m.id === selectedId;
        var x = offX + ((m.x - minX) / avg) * s;
        var y = offY + ((m.y - minY) / avg) * s;
        var w = Math.max(20, m.logical_width * s);
        var h = Math.max(16, m.logical_height * s);
        var roomy = w >= 155 && h >= 76;
        var name = m.name || m.label || ('Display ' + m.number);
        if (name.length > 18) name = name.slice(0, 17) + '\u2026';
        var label = (RP.lang === 'en' ? 'Display ' : '显示器 ') + m.number + ' \u00b7 ' + name + ' \u00b7 ' + m.width + '\u00d7' + m.height + (m.primary ? (RP.lang === 'en' ? ' \u00b7 primary' : ' \u00b7 主显示器') : '');
        var body = '';
        body += '<rect class="dmap-tile" x="' + (x + 2).toFixed(1) + '" y="' + (y + 2).toFixed(1) + '" width="' + Math.max(8, w - 4).toFixed(1) + '" height="' + Math.max(8, h - 4).toFixed(1) + '" rx="' + (skin === 'porcelain' ? 2 : 10) + '" fill="url(#' + gid + ')"/>';
        if (roomy) {
          body += '<text class="dmap-name" x="' + (x + 13).toFixed(1) + '" y="' + (y + 23).toFixed(1) + '">' + RP.escape(name) + '</text>';
          if (m.primary) {
            var badge = RP.lang === 'en' ? 'PRIMARY' : '主屏';
            var bw = m.primary && RP.lang === 'en' ? 58 : 40;
            body += '<rect class="dmap-badge-bg" x="' + (x + w - bw - 11).toFixed(1) + '" y="' + (y + 10).toFixed(1) + '" width="' + bw + '" height="18" rx="9"/>' +
              '<text class="dmap-badge" x="' + (x + w - bw / 2 - 11).toFixed(1) + '" y="' + (y + 22.5).toFixed(1) + '" text-anchor="middle">' + badge + '</text>';
          }
          body += '<text class="dmap-res" x="' + (x + 13).toFixed(1) + '" y="' + (y + h - 12).toFixed(1) + '">' + m.width + '\u00d7' + m.height + '</text>';
        }
        var num = Math.max(24, Math.min(50, Math.min(w, h) * 0.38));
        body += '<text class="dmap-num" x="' + (x + w / 2).toFixed(1) + '" y="' + (y + h / 2 + num * 0.34).toFixed(1) + '" text-anchor="middle" font-size="' + num.toFixed(0) + '">' + m.number + '</text>';
        if (on && roomy) body += '<circle class="dmap-check-bg" cx="' + (x + w - 20).toFixed(1) + '" cy="' + (y + h - 21).toFixed(1) + '" r="9"/><path class="dmap-check" d="M' + (x + w - 24.5).toFixed(1) + ' ' + (y + h - 21).toFixed(1) + ' l3 3 l6 -6"/>';
        return '<g class="dmap-mon' + (on ? ' on' : '') + '" data-display-choose="' + RP.escape(m.id) + '" tabindex="0" role="button" aria-label="' + RP.escape(label) + '" aria-pressed="' + (on ? 'true' : 'false') + '">' + body + '</g>';
      }).join('');
      var picked = allOn
        ? (RP.lang === 'en' ? 'All displays \u00b7 ' + list.length : '全部显示器 \u00b7 ' + list.length + ' 台')
        : (selected.name || selected.label || '') + ' \u00b7 ' + selected.width + '\u00d7' + selected.height + (selected.primary ? (RP.lang === 'en' ? ' \u00b7 Primary' : ' \u00b7 主显示器') : '');
      var all = list.length > 1
        ? '<button type="button" class="dmap-all' + (allOn ? ' on' : '') + '" data-display-choose="all" aria-pressed="' + (allOn ? 'true' : 'false') + '">' + RP.escape(RP.t('dispAll')) + '</button>'
        : '';
      return '<div class="dmap-frame"><svg class="dmap-svg" viewBox="0 0 1000 280" preserveAspectRatio="xMidYMid meet" role="group" aria-label="' + RP.escape(RP.lang === 'en' ? 'Display arrangement. Choose a display.' : '显示器排列，点击选择显示器') + '">' +
        '<defs><linearGradient id="' + gid + '" x1="0" y1="0" x2="1" y2="1"><stop offset="0" class="dmap-stop-a"/><stop offset="1" class="dmap-stop-b"/></linearGradient></defs>' + tiles + '</svg></div>' +
        '<div class="dmap-foot"><span class="dmap-current"><i aria-hidden="true"></i>' + RP.escape(picked) + '</span>' + all + '</div>';
    },
    refreshDisplayChoosers: function () {
      if (typeof document === 'undefined') return;
      var hosts = document.querySelectorAll('[data-display-chooser]');
      for (var i = 0; i < hosts.length; i++) {
        var skin = hosts[i].getAttribute('data-display-chooser') || 'void';
        var next = RP.displayChooserBody(skin);
        if (hosts[i].innerHTML !== next) hosts[i].innerHTML = next;
        hosts[i].setAttribute('data-pending', Array.isArray(displays) && displays.length ? '0' : '1');
      }
    },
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
    /* The day chart as one SVG: coordinates in a 0..100 box, so a bar's height
       is arithmetic instead of a percentage that a flex container has to
       resolve. Each recorded day draws its min..max band first and its last
       reading on top; a day without a reading stays a faint empty slot. */
    statsSvg: function (slots, threshold) {
      var list = slots || [];
      var n = Math.max(list.length, 1);
      var step = 100 / n;
      var gap = Math.min(step * 0.28, 2.4);
      var low = typeof threshold === 'number' ? threshold : 20;
      var parts = ['<svg class="statsvg" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">'];
      list.forEach(function (slot, index) {
        var x = index * step + gap / 2;
        var w = Math.max(step - gap, step * 0.34);
        if (!slot.recorded) {
          // A day without a reading is a tick on the baseline, not a bar: a
          // full-height ghost would read as a level nobody measured.
          parts.push('<rect class="sgap" x="' + x.toFixed(2) + '" y="98" width="' + w.toFixed(2) + '" height="2"/>');
          return;
        }
        var value = Math.max(2, Math.min(100, slot.value));
        var lo = slot.min == null ? value : Math.max(0, Math.min(100, slot.min));
        var hi = slot.max == null ? value : Math.max(lo, Math.min(100, slot.max));
        if (hi > lo) {
          parts.push('<rect class="srange" x="' + x.toFixed(2) + '" y="' + (100 - hi).toFixed(2) +
            '" width="' + w.toFixed(2) + '" height="' + Math.max(1, hi - lo).toFixed(2) + '"/>');
        }
        var cls = 'sbar' + (slot.value <= low ? ' slow' : '') + (slot.today ? ' stoday' : '');
        parts.push('<rect class="' + cls + '" x="' + x.toFixed(2) + '" y="' + (100 - value).toFixed(2) +
          '" width="' + w.toFixed(2) + '" height="' + value.toFixed(2) + '"><title>' +
          RP.escape(slot.label + ' · ' + slot.value + '%' + (hi > lo ? ' (' + lo + '–' + hi + ')' : '') +
            (slot.samples > 0 ? ' · ' + slot.samples + (RP.lang === 'en' ? ' readings' : ' 次读数') : '')) +
          '</title></rect>');
      });
      parts.push('</svg>');
      return parts.join('');
    },
    /* One slot per calendar day, oldest first: {age, recorded, value, min, max,
       label, today}. The shell sends only the days that were really measured
       (age counted back from today), so a day with no reading becomes an empty
       slot instead of silently shifting the axis. */
    historySlots: function (device, days) {
      var need = days === 7 ? 7 : 14;
      var series = RP.history(device, need);
      var byAge = {};
      series.forEach(function (point) {
        if (point && typeof point.day === 'number') byAge[point.day] = point;
      });
      var now = new Date();
      var out = [];
      for (var age = need - 1; age >= 0; age -= 1) {
        var point = byAge[age];
        var date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - age);
        out.push({
          age: age,
          recorded: !!point,
          value: point ? Math.max(0, Math.min(100, point.value || 0)) : null,
          min: point && typeof point.min === 'number' ? Math.max(0, Math.min(100, point.min)) : null,
          max: point && typeof point.max === 'number' ? Math.max(0, Math.min(100, point.max)) : null,
          samples: point && typeof point.samples === 'number' ? point.samples : 0,
          label: (date.getMonth() + 1) + '/' + date.getDate(),
          today: age === 0
        });
      }
      return out;
    },

    /* ---------- lifecycle ---------- */
    init: function () { return RP.ready; },
    chrome: function (key) { return chromeText(key); },

    /* Reduced motion has two sources: the system setting and VOV's own switch.
       CSS reads both, but a requestAnimationFrame loop and a smooth scroll are
       decided in JavaScript, so they need this one answer too. */
    reduceMotion: function () {
      var system = !!(global.matchMedia && global.matchMedia('(prefers-reduced-motion: reduce)').matches);
      var pref = !!(snapshot && snapshot.prefs && snapshot.prefs.reduceMotion);
      return system || pref;
    },
    reset: function () { return RP.resetPrefs(); },
    hidePanel: function () { return call('vov_panel_hide'); },
    /* ---------- settings window (M4) ---------- */
    showSettings: function () { return call('vov_settings_show'); },
    hideSettings: function () { return call('vov_settings_hide'); },
    showAdapt: function () { return call('vov_adapt_show'); },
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
    panelFocusTarget: function () { return call('vov_panel_focus_target'); },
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
  /* Hydrate before the first IPC resolves: every surface can render its cached
     row synchronously, then RP.ready swaps in the authoritative snapshot. */
  var cachedSnapshot = readCache();
  if (cachedSnapshot) {
    snapshot = cachedSnapshot;
    try { hydrateChrome(); } catch (error) { /* chrome is static markup */ }
  }
  RP.cached = !!cachedSnapshot;
  try {
    global.addEventListener('pagehide', function () { writeCache(true); });
    global.addEventListener('beforeunload', function () { writeCache(true); });
  } catch (error) { /* no window (embedded widget frame) */ }

  var EMBED = /(^|[?&])embed=1(&|$)/.test(location.search);
  RP.ready = (function () {
    if (!invoke) {
      if (EMBED) return Promise.resolve(RP);
      return Promise.reject(new Error('E_TAURI: open this page through the Tauri shell'));
    }
    return Promise.all([
      invoke('vov_bootstrap'),
      invoke('vov_display_layout').catch(function () { return []; })
    ]).then(function (pair) {
      displays = Array.isArray(pair[1]) ? pair[1] : [];
      RP.displays = displays;
      apply(pair[0]);
      try {
        RP.refreshDisplayChoosers();
        global.setTimeout(function () { RP.refreshDisplayChoosers(); }, 30);
      } catch (error) { /* pages redraw after ready and pick it up then */ }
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
      var sent = false;
      function announce() { if (sent) { return; } sent = true; RP.settingsReady(); }
      window.requestAnimationFrame(function () {
        window.requestAnimationFrame(announce);
      });
      // A hidden preload (settings window built with visible(false)) can suspend
      // requestAnimationFrame; after load the DOM is painted, so report it anyway.
      window.setTimeout(announce, 150);
    });
  }

  /* Tauri's data-tauri-drag-region only starts a window drag when the exact
     element under the pointer carries the attribute. Headers have it, but their
     title/logo child spans did not, so dragging the window by its header text or
     logo did nothing. Mark every non-interactive descendant (now and later). */
  function markDragDescendants(root) {
    var headers = (root || document).querySelectorAll('[data-tauri-drag-region]');
    for (var h = 0; h < headers.length; h++) {
      var nodes = headers[h].querySelectorAll('*');
      for (var i = 0; i < nodes.length; i++) {
        var el = nodes[i];
        if (el.hasAttribute('data-tauri-drag-region')) continue;
        if (el.closest('button, a, input, select, textarea, label, [role="button"], [data-no-drag]')) continue;
        el.setAttribute('data-tauri-drag-region', '');
      }
    }
  }
  if (typeof document !== 'undefined') {
    document.addEventListener('click', function (event) {
      var el = event.target && event.target.closest ? event.target.closest('[data-display-choose]') : null;
      if (!el) return;
      var pick = el.getAttribute('data-display-choose') || '';
      if (!pick) return;
      event.preventDefault();
      RP.setPref('displayTarget', pick).then(function () { RP.refreshDisplayChoosers(); }).catch(function () { /* existing state event re-renders */ });
    });
    document.addEventListener('keydown', function (event) {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      var el = event.target && event.target.closest ? event.target.closest('[data-display-choose]') : null;
      if (!el) return;
      event.preventDefault();
      el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    });
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', function () { markDragDescendants(); });
    else markDragDescendants();
    if (global.MutationObserver) {
      new MutationObserver(function () { markDragDescendants(); }).observe(document.documentElement, { childList: true, subtree: true });
      new MutationObserver(function () {
        if (typeof RP.refreshDisplayChoosers !== 'function') return;
        if (document.querySelector('[data-display-chooser][data-pending="1"]')) RP.refreshDisplayChoosers();
      }).observe(document.documentElement, { childList: true, subtree: true });
    }
  }

  global.RP = RP;
})(window);
