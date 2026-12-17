/* ==========================================================================
   VOV · Ticket overlay (T3)
   window.VOVHelp.ticket = { open(opts), close() }
   Shared by all three skins. Calls the unified diagnostics overlay through
   VOVHelp.diag.open({ hints, onDone, onCancel }); never uploads anything —
   every network-facing step is a user click (clipboard + open GitHub, or
   clipboard / mailto to the maintainer address).
   ========================================================================== */
(function (global) {
  'use strict';

  var VOVHelp = global.VOVHelp = global.VOVHelp || {};

  var DRAFT_KEY = 'rp.ticketDraft.v1';
  var ARCHIVE_KEY = 'rp.ticketArchive.v1';
  var ISSUE_BASE = 'https://github.com/Ysto1oarX/VOV/issues/new';
  var MAIL_TO = 'hyx110702@163.com';
  var MAX_URL_BYTES = 6000;
  var MAIL_BODY_LIMIT = 1800;
  var LARGE_REPORT_BYTES = 64 * 1024;
  var REF_PLACEHOLDER = 'VOV-00000000-0000';
  var KINDS = ['adapt', 'bug', 'idea'];
  var CONNS = ['rf', 'bt', 'usb'];
  var FOCUSABLE = 'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])';

  var SVG_BUBBLE = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M4 5.5h16v10.5H10l-4.5 3.5V16H4z"/><circle cx="9" cy="10.5" r=".95" fill="currentColor" stroke="none"/><circle cx="12.5" cy="10.5" r=".95" fill="currentColor" stroke="none"/><circle cx="16" cy="10.5" r=".95" fill="currentColor" stroke="none"/></svg>';
  var SVG_X = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" focusable="false"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  var root = null;
  var els = {};
  var state = null;
  var lastFocus = null;
  var toastTimer = null;

  /* ---------- small helpers ---------- */

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }

  function escHtml(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }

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

  function num(value, fallback) {
    var n = typeof value === 'number' ? value : parseFloat(value);
    return isFinite(n) ? n : fallback;
  }

  function cpLen(str) {
    return Array.from(str == null ? '' : String(str)).length;
  }

  function cpSlice(str, max) {
    return Array.from(str == null ? '' : String(str)).slice(0, max).join('');
  }

  function byteLen(str) {
    try {
      if (typeof TextEncoder !== 'undefined') return new TextEncoder().encode(str).length;
    } catch (e) { /* fall through to the URI encoding estimate */ }
    try { return unescape(encodeURIComponent(str)).length; } catch (e) { return str.length; }
  }

  function hashText(str) {
    var h = 5381;
    for (var i = 0; i < str.length; i++) h = ((h * 33) ^ str.charCodeAt(i)) >>> 0;
    return h.toString(36);
  }

  function kbText(bytes) {
    return (Math.max(0, num(bytes, 0)) / 1024).toFixed(1) + ' KB';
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
    return 'void';
  }

  function isReduced() {
    try {
      if (global.matchMedia && global.matchMedia('(prefers-reduced-motion: reduce)').matches) return true;
    } catch (e) { /* matchMedia is optional */ }
    if (global.RP && typeof global.RP.reduceMotion === 'function') {
      try { if (global.RP.reduceMotion()) return true; } catch (e) { /* preference unavailable */ }
    }
    return false;
  }

  function kindLabel(kind) {
    if (kind === 'bug') return 'Bug';
    if (kind === 'idea') return L('建议', 'Suggestion');
    return L('新设备适配', 'New device support');
  }

  function connLabel(conn) {
    if (conn === 'rf') return '2.4G';
    if (conn === 'bt') return L('蓝牙', 'Bluetooth');
    if (conn === 'usb') return L('有线', 'Wired');
    return '';
  }

  function channelLabel(channel) {
    return channel === 'email' ? L('邮件', 'Email') : 'GitHub';
  }

  function normKind(kind) {
    return KINDS.indexOf(kind) >= 0 ? kind : 'adapt';
  }

  function normConn(conn) {
    var s = String(conn == null ? '' : conn).trim().toLowerCase();
    if (!s) return '';
    if (s === 'rf' || s === '2.4g' || s === '2.4g / 无线' || s === '2.4g/无线' || s === 'wireless') return 'rf';
    if (s === 'bt' || s === 'bluetooth' || s === '\u84dd\u7259') return 'bt';
    if (s === 'usb' || s === 'wired' || s === '\u6709\u7ebf' || s === 'usb\u6709\u7ebf' || s === 'usb \u6709\u7ebf') return 'usb';
    return '';
  }

  function invoke(cmd, args) {
    var t = global.__TAURI__;
    var fn = t && t.core && t.core.invoke;
    if (typeof fn !== 'function') {
      return Promise.reject(new Error(L('\u5f53\u524d\u9875\u9762\u4e0d\u5728 Tauri \u5916\u58f3\u91cc\uff0c\u65e0\u6cd5\u8c03\u7528\u540e\u7aef\u3002', 'This page is not running inside the Tauri shell.')));
    }
    return Promise.resolve(fn(cmd, args));
  }

  function copyText(text) {
    text = String(text == null ? '' : text);
    return new Promise(function (resolve) {
      var settled = false;
      function done(ok) { if (settled) return; settled = true; resolve(!!ok); }
      function fallback() {
        var box = document.createElement('textarea');
        box.value = text;
        box.setAttribute('readonly', '');
        box.setAttribute('aria-hidden', 'true');
        box.style.cssText = 'position:fixed;left:-9999px;top:0;width:1px;height:1px;opacity:0;';
        var host = root || document.body;
        var before = document.activeElement;
        host.appendChild(box);
        var ok = false;
        try {
          box.focus();
          box.select();
          box.setSelectionRange(0, text.length);
          ok = document.execCommand('copy');
        } catch (e) { ok = false; }
        if (box.parentNode) box.parentNode.removeChild(box);
        if (before && before.isConnected && typeof before.focus === 'function') {
          try { before.focus(); } catch (e) { /* focus return is best-effort */ }
        }
        done(ok);
      }
      try {
        if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
          navigator.clipboard.writeText(text).then(function () { done(true); }, fallback);
          return;
        }
      } catch (e) { /* use the textarea fallback below */ }
      fallback();
    });
  }

  /* ---------- draft + local archive ---------- */

  function makeDefaultState() {
    return {
      kind: 'adapt',
      brand: '',
      model: '',
      conn: '',
      official: false,
      desc: '',
      ideaTitle: '',
      ideaContent: '',
      ruleText: '',
      channel: 'github',
      report: null,
      reportKey: '',
      diagStatus: 'idle',
      diagRunning: false,
      diagToken: 0,
      retestTimer: null,
      retestNotice: false,
      diagError: '',
      records: [],
      recordsError: '',
      busy: false,
      sheetOpen: false,
      confirm: null,
      emailRecord: null,
      layerReturnFocus: null,
      draftCleared: false
    };
  }

  function boundKey(st) {
    return [st.kind, String(st.brand || '').trim(), String(st.model || '').trim(), st.conn || ''].join('\u001f');
  }

  function reportHash(rep) {
    if (!rep || typeof rep.text !== 'string') return '';
    return hashText(rep.text) + ':' + rep.text.length + ':' + rep.bytes;
  }

  function submissionKey() {
    var st = state;
    return [
      st.kind,
      String(st.brand || '').trim(),
      String(st.model || '').trim(),
      st.conn || '',
      st.official ? '1' : '0',
      st.desc || '',
      st.ideaTitle || '',
      st.ideaContent || '',
      st.ruleText || '',
      st.report ? boundKey(st) + '|' + reportHash(st.report) : ''
    ].join('\u001f');
  }

  function loadDraft() {
    try {
      var raw = global.localStorage.getItem(DRAFT_KEY);
      if (!raw) return null;
      var d = JSON.parse(raw);
      return d && typeof d === 'object' ? d : null;
    } catch (e) { return null; }
  }

  function applyDraft(st) {
    var d = loadDraft();
    if (!d) return;
    if (KINDS.indexOf(d.kind) >= 0) st.kind = d.kind;
    if (typeof d.brand === 'string') st.brand = d.brand.slice(0, 80);
    if (typeof d.model === 'string') st.model = d.model.slice(0, 80);
    if (CONNS.indexOf(d.conn) >= 0) st.conn = d.conn;
    if (d.official === true) st.official = true;
    if (typeof d.desc === 'string') st.desc = d.desc.slice(0, 1000);
    if (typeof d.ideaTitle === 'string') st.ideaTitle = d.ideaTitle.slice(0, 80);
    if (typeof d.ideaContent === 'string') st.ideaContent = d.ideaContent.slice(0, 1000);
    if (typeof d.ruleText === 'string') st.ruleText = d.ruleText;
    if (d.channel === 'email' || d.channel === 'github') st.channel = d.channel;
    if (d.emailRecord && typeof d.emailRecord.refId === 'string' && typeof d.emailRecord.key === 'string') {
      st.emailRecord = { refId: d.emailRecord.refId, key: d.emailRecord.key };
    }
    if (st.kind !== 'idea' && d.report && typeof d.report.text === 'string' && d.report.text &&
        typeof d.reportKey === 'string' && d.reportKey === boundKey(st)) {
      var text = d.report.text;
      var bytes = num(d.report.bytes, 0);
      if (!(bytes > 0)) bytes = byteLen(text);
      st.report = {
        text: text,
        bytes: bytes,
        interfaces: Math.max(0, Math.floor(num(d.report.interfaces, 0))),
        devices: Math.max(0, Math.floor(num(d.report.devices, 0))),
        truncated: !!d.report.truncated
      };
      st.reportKey = d.reportKey;
      st.diagStatus = 'success';
    }
  }

  function applyOpts(st, opts) {
    if (!opts || typeof opts !== 'object') return;
    var before = boundKey(st);
    if (typeof opts.kind === 'string' && KINDS.indexOf(opts.kind) >= 0) st.kind = opts.kind;
    if (typeof opts.brand === 'string') st.brand = opts.brand.slice(0, 80);
    if (typeof opts.model === 'string') st.model = opts.model.slice(0, 80);
    if (typeof opts.conn === 'string') st.conn = normConn(opts.conn);
    if (typeof opts.ruleText === 'string') st.ruleText = opts.ruleText;
    if (typeof opts.title === 'string') {
      if (st.kind === 'idea') st.ideaTitle = opts.title.slice(0, 80);
    }
    if (typeof opts.description === 'string') {
      if (st.kind === 'idea') st.ideaContent = opts.description.slice(0, 1000);
      else st.desc = opts.description.slice(0, 1000);
    }
    if (boundKey(st) !== before) clearReportState(st);
  }

  function markUserEdited() {
    if (state) state.draftCleared = false;
  }

  function saveDraft() {
    if (!state || state.draftCleared) return;
    var payload = {
      v: 1,
      kind: state.kind,
      brand: state.brand,
      model: state.model,
      conn: state.conn,
      official: !!state.official,
      desc: state.desc,
      ideaTitle: state.ideaTitle,
      ideaContent: state.ideaContent,
      ruleText: state.ruleText,
      channel: state.channel,
      emailRecord: state.emailRecord || null,
      report: null,
      reportKey: ''
    };
    if (state.kind !== 'idea' && state.report && state.reportKey === boundKey(state)) {
      payload.report = state.report;
      payload.reportKey = state.reportKey;
    }
    try {
      global.localStorage.setItem(DRAFT_KEY, JSON.stringify(payload));
    } catch (err) {
      /* Quota or private mode: keep the text draft and drop the bulky report copy. */
      try {
        payload.report = null;
        payload.reportKey = '';
        global.localStorage.setItem(DRAFT_KEY, JSON.stringify(payload));
      } catch (err2) { console.warn('VOV ticket draft unavailable', err2); }
    }
  }

  function clearDraft() {
    try { global.localStorage.removeItem(DRAFT_KEY); } catch (err) { console.warn('VOV ticket draft clear failed', err); }
    if (state) state.draftCleared = true;
  }

  function readArchive() {
    try {
      var raw = global.localStorage.getItem(ARCHIVE_KEY);
      var obj = raw ? JSON.parse(raw) : {};
      return obj && typeof obj === 'object' ? obj : {};
    } catch (e) { return {}; }
  }

  function archiveTicket(refId, text) {
    if (!refId || !text) return;
    try {
      var obj = readArchive();
      obj[refId] = String(text);
      var keys = Object.keys(obj);
      while (keys.length > 30) delete obj[keys.shift()];
      global.localStorage.setItem(ARCHIVE_KEY, JSON.stringify(obj));
    } catch (e) { console.warn('VOV ticket archive unavailable', e); }
  }

  function archivedText(refId) {
    var obj = readArchive();
    return typeof obj[refId] === 'string' ? obj[refId] : '';
  }

  /* ---------- DOM ---------- */

  function buildDom() {
    var node = document.createElement('div');
    node.className = 'vht-root';
    node.setAttribute('data-skin', detectSkin());
    if (isReduced()) node.classList.add('is-reduced');

    var conns = [
      '<button type="button" class="vht-conn" role="radio" data-conn="rf" aria-checked="false">2.4G</button>',
      '<button type="button" class="vht-conn" role="radio" data-conn="bt" aria-checked="false">' + escHtml(L('\u84dd\u7259', 'Bluetooth')) + '</button>',
      '<button type="button" class="vht-conn" role="radio" data-conn="usb" aria-checked="false">' + escHtml(L('\u6709\u7ebf', 'Wired')) + '</button>'
    ].join('');

    node.innerHTML = [
      '<div class="vht-card" role="dialog" aria-modal="true" aria-labelledby="vhtTitle" tabindex="-1">',
        '<div class="vht-head">',
          '<span class="vht-bubble" aria-hidden="true">' + SVG_BUBBLE + '</span>',
          '<h2 class="vht-title" id="vhtTitle">' + escHtml(L('\u5de5\u5355', 'Ticket')) + '</h2>',
          '<button type="button" class="vht-x" data-act="close" aria-label="' + escHtml(L('\u5173\u95ed', 'Close')) + '" title="' + escHtml(L('\u5173\u95ed', 'Close')) + '"><span class="vht-x-ico">' + SVG_X + '</span><span class="vht-x-tx">' + escHtml(L('\u5173\u95ed', 'Close')) + '</span></button>',
        '</div>',
        '<div class="vht-body" data-scrollable="1">',
          '<div class="vht-chips" role="group" aria-label="' + escHtml(L('\u5de5\u5355\u7c7b\u578b', 'Ticket type')) + '">',
            '<button type="button" class="vht-chip" data-kind="adapt" aria-pressed="false">' + escHtml(kindLabel('adapt')) + '</button>',
            '<button type="button" class="vht-chip" data-kind="bug" aria-pressed="false">' + escHtml(kindLabel('bug')) + '</button>',
            '<button type="button" class="vht-chip" data-kind="idea" aria-pressed="false">' + escHtml(kindLabel('idea')) + '</button>',
          '</div>',
          '<div data-section="device">',
            '<div class="vht-field">',
              '<label class="vht-label" for="vhtBrand">' + escHtml(L('\u54c1\u724c / \u5382\u5546', 'Brand')) + '</label>',
              '<input class="vht-input" id="vhtBrand" type="text" maxlength="80" autocomplete="off" spellcheck="false">',
            '</div>',
            '<div class="vht-field">',
              '<label class="vht-label" for="vhtModel">' + escHtml(L('\u578b\u53f7', 'Model')) + '</label>',
              '<input class="vht-input" id="vhtModel" type="text" maxlength="80" autocomplete="off" spellcheck="false">',
            '</div>',
            '<div class="vht-field">',
              '<span class="vht-label" id="vhtConnLabel">' + escHtml(L('\u8fde\u63a5\u65b9\u5f0f', 'Connection')) + '</span>',
              '<div class="vht-conns" id="vhtConns" role="radiogroup" aria-labelledby="vhtConnLabel">' + conns + '</div>',
            '</div>',
            '<label class="vht-check" id="vhtOfficialWrap" for="vhtOfficial">',
              '<input type="checkbox" id="vhtOfficial">',
              '<span>' + escHtml(L('\u5b98\u65b9\u9a71\u52a8 / \u7cfb\u7edf\u84dd\u7259\u53ef\u89c1\u7535\u91cf', 'Battery is visible in the official driver / system Bluetooth')) + '</span>',
            '</label>',
            '<div class="vht-field">',
              '<label class="vht-label" for="vhtDesc" id="vhtDescLabel">' + escHtml(L('\u95ee\u9898\u63cf\u8ff0', 'Problem description')) + '</label>',
              '<textarea class="vht-area" id="vhtDesc" rows="3" maxlength="1000"></textarea>',
            '</div>',
          '</div>',
          '<div class="vht-diag" id="vhtDiag" data-section="diag" tabindex="-1">',
            '<div class="vht-diag-head"><span class="vht-diag-title">' + escHtml(L('\u8bbe\u5907\u8bca\u65ad', 'Device diagnostics')) + '</span></div>',
            '<div class="vht-diag-body">',
              '<div class="vht-diag-status" id="vhtDiagStatus"></div>',
              '<div class="vht-diag-actions" id="vhtDiagActions"></div>',
            '</div>',
            '<div class="vht-notice" id="vhtDiagNotice" hidden></div>',
          '</div>',
          '<div data-section="idea" hidden>',
            '<div class="vht-field">',
              '<label class="vht-label" for="vhtIdeaTitle">' + escHtml(L('\u6807\u9898', 'Title')) + '</label>',
              '<input class="vht-input" id="vhtIdeaTitle" type="text" maxlength="80" autocomplete="off" spellcheck="false">',
              '<p class="vht-hint">' + escHtml(L('\u6700\u591a 80 \u5b57\u3002', 'Up to 80 characters.')) + '</p>',
            '</div>',
            '<div class="vht-field">',
              '<label class="vht-label" for="vhtIdeaContent">' + escHtml(L('\u5efa\u8bae\u5185\u5bb9', 'Suggestion')) + '</label>',
              '<textarea class="vht-area" id="vhtIdeaContent" rows="5" maxlength="1000"></textarea>',
              '<p class="vht-hint">' + escHtml(L('\u81f3\u5c11 4 \u4e2a\u975e\u7a7a\u767d\u5b57\u7b26\uff0c\u6700\u591a 1000 \u5b57\u3002', 'At least 4 non-whitespace characters, up to 1000 characters.')) + '</p>',
            '</div>',
          '</div>',
          '<div class="vht-rule-note" data-section="rule" hidden><p class="vht-hint" id="vhtRuleText"></p></div>',
          '<div class="vht-recent">',
            '<div class="vht-recent-head">',
              '<span class="vht-recent-title">' + escHtml(L('\u6700\u8fd1\u5de5\u5355', 'Recent tickets')) + '</span>',
              '<span class="vht-recent-note">' + escHtml(L('\u672c\u5730\u53c2\u8003\u53f7\uff0c\u4e0d\u662f\u53d7\u7406\u51ed\u8bc1', 'Local references only, not confirmations')) + '</span>',
            '</div>',
            '<ul class="vht-recent-list" id="vhtRecentList"></ul>',
          '</div>',
        '</div>',
        '<div class="vht-foot">',
          '<div class="vht-seg" role="radiogroup" aria-label="' + escHtml(L('\u63d0\u4ea4\u65b9\u5f0f', 'Submit route')) + '">',
            '<button type="button" class="vht-seg-btn" role="radio" data-channel="github" aria-checked="true">' + escHtml(L('\u6709 GitHub \u8d26\u53f7', 'I have a GitHub account')) + '</button>',
            '<button type="button" class="vht-seg-btn" role="radio" data-channel="email" aria-checked="false">' + escHtml(L('\u65e0 GitHub \u8d26\u53f7', 'No GitHub account')) + '</button>',
          '</div>',
          '<p class="vht-footnote" id="vhtFootNote"></p>',
          '<p class="vht-error" id="vhtError" role="alert" hidden></p>',
          '<div class="vht-actions">',
            '<button type="button" class="vht-btn" data-act="open-mail"' + ' hidden>' + escHtml(L('\u6253\u5f00\u90ae\u4ef6', 'Open email')) + '</button>',
            '<span class="vht-spacer"></span>',
            '<button type="button" class="vht-btn primary" data-act="submit">' + escHtml(L('\u524d\u5f80 GitHub \u63d0\u4ea4', 'Continue to GitHub')) + '</button>',
          '</div>',
        '</div>',
      '</div>',
      '<div class="vht-layer vht-sheet" id="vhtSheet" role="dialog" aria-modal="true" aria-labelledby="vhtSheetTitle" hidden>',
        '<div class="vht-sheet-panel">',
          '<div class="vht-sheet-head">',
            '<span class="vht-sheet-title" id="vhtSheetTitle">' + escHtml(L('\u8bca\u65ad\u62a5\u544a\u9884\u89c8', 'Diagnostic report preview')) + '</span>',
            '<button type="button" class="vht-x" data-act="sheet-close" aria-label="' + escHtml(L('\u5173\u95ed\u9884\u89c8', 'Close preview')) + '">' + SVG_X + '</button>',
          '</div>',
          '<textarea class="vht-sheet-pre" id="vhtSheetText" readonly wrap="off" spellcheck="false" aria-label="' + escHtml(L('\u8bca\u65ad\u62a5\u544a\uff08\u53ea\u8bfb\uff09', 'Diagnostic report (read-only)')) + '"></textarea>',
          '<div class="vht-sheet-foot">',
            '<button type="button" class="vht-btn" data-act="sheet-close">' + escHtml(L('\u5173\u95ed', 'Close')) + '</button>',
            '<button type="button" class="vht-btn primary" data-act="sheet-copy">' + escHtml(L('\u590d\u5236\u5168\u90e8', 'Copy all')) + '</button>',
          '</div>',
        '</div>',
      '</div>',
      '<div class="vht-confirm" id="vhtConfirm" role="alertdialog" aria-modal="true" aria-labelledby="vhtConfirmTitle" aria-describedby="vhtConfirmText" hidden>',
        '<div class="vht-confirm-card" id="vhtConfirmCard">',
          '<h3 class="vht-confirm-title" id="vhtConfirmTitle"></h3>',
          '<p class="vht-confirm-text" id="vhtConfirmText"></p>',
          '<div class="vht-confirm-actions">',
            '<button type="button" class="vht-btn" data-act="confirm-cancel">' + escHtml(L('\u53d6\u6d88', 'Cancel')) + '</button>',
            '<button type="button" class="vht-btn primary" data-act="confirm-ok">' + escHtml(L('\u597d\u7684', 'OK')) + '</button>',
          '</div>',
        '</div>',
      '</div>',
      '<div class="vht-toasts" aria-live="polite" aria-atomic="false"></div>'
    ].join('');

    return node;
  }

  function cacheEls() {
    function id(x) { return root.querySelector('#' + x); }
    els = {
      card: root.querySelector('.vht-card'),
      closeBtn: root.querySelector('.vht-head .vht-x'),
      body: root.querySelector('.vht-body'),
      chips: Array.prototype.slice.call(root.querySelectorAll('.vht-chip')),
      deviceSection: root.querySelector('[data-section="device"]'),
      diagSection: root.querySelector('[data-section="diag"]'),
      ideaSection: root.querySelector('[data-section="idea"]'),
      ruleSection: root.querySelector('[data-section="rule"]'),
      brand: id('vhtBrand'),
      model: id('vhtModel'),
      conns: id('vhtConns'),
      connBtns: Array.prototype.slice.call(root.querySelectorAll('.vht-conn')),
      official: id('vhtOfficial'),
      officialWrap: id('vhtOfficialWrap'),
      desc: id('vhtDesc'),
      descLabel: id('vhtDescLabel'),
      ideaTitle: id('vhtIdeaTitle'),
      ideaContent: id('vhtIdeaContent'),
      ruleNote: id('vhtRuleText'),
      diag: id('vhtDiag'),
      diagStatus: id('vhtDiagStatus'),
      diagActions: id('vhtDiagActions'),
      diagNotice: id('vhtDiagNotice'),
      recentList: id('vhtRecentList'),
      segBtns: Array.prototype.slice.call(root.querySelectorAll('.vht-seg-btn')),
      footNote: id('vhtFootNote'),
      error: id('vhtError'),
      openMail: root.querySelector('[data-act="open-mail"]'),
      submit: root.querySelector('[data-act="submit"]'),
      sheet: id('vhtSheet'),
      sheetText: id('vhtSheetText'),
      confirm: id('vhtConfirm'),
      confirmCard: id('vhtConfirmCard'),
      confirmTitle: id('vhtConfirmTitle'),
      confirmText: id('vhtConfirmText'),
      confirmOk: root.querySelector('[data-act="confirm-ok"]'),
      confirmCancel: root.querySelector('[data-act="confirm-cancel"]'),
      toasts: root.querySelector('.vht-toasts')
    };
  }

  /* ---------- diagnosis linkage ---------- */

  function clearRetestTimer() {
    if (state && state.retestTimer) {
      clearTimeout(state.retestTimer);
      state.retestTimer = null;
    }
  }

  function clearReportState(st) {
    if (!st) return;
    st.diagToken = (st.diagToken || 0) + 1;
    st.diagRunning = false;
    st.report = null;
    st.reportKey = '';
    st.diagStatus = 'idle';
    st.retestNotice = false;
    st.diagError = '';
    if (st.retestTimer) {
      clearTimeout(st.retestTimer);
      st.retestTimer = null;
    }
  }

  function buildHints() {
    var h = { kind: state.kind };
    var brand = String(state.brand || '').trim();
    var model = String(state.model || '').trim();
    if (brand) h.brand = brand;
    if (model) h.model = model;
    if (state.conn) h.conn = state.conn;
    return h;
  }

  function diagSummary(rep) {
    if (rep.interfaces > 0) {
      return (isEn()
        ? rep.interfaces + (rep.interfaces === 1 ? ' interface' : ' interfaces') + ' \u00b7 '
        : rep.interfaces + ' \u4e2a\u63a5\u53e3 \u00b7 ') + kbText(rep.bytes);
    }
    return L('\u5168\u9762\u8bca\u65ad \u00b7 ', 'Full diagnostics \u00b7 ') + kbText(rep.bytes);
  }

  function startDiagnosis() {
    if (!state || state.busy || state.diagRunning) return;
    var diag = VOVHelp.diag;
    if (!diag || typeof diag.open !== 'function') {
      state.diagStatus = 'failed';
      state.diagError = L('\u8bca\u65ad\u6a21\u5757\u672a\u52a0\u8f7d\uff0c\u8bf7\u91cd\u542f\u5e94\u7528\u540e\u91cd\u8bd5\u3002', 'The diagnostics module is unavailable. Restart the app and try again.');
      renderDiag();
      updateIncomplete();
      return;
    }
    clearError();
    clearRetestTimer();
    var token = ++state.diagToken;
    var keyAtStart = boundKey(state);
    var hints = buildHints();
    state.diagRunning = true;
    state.diagStatus = 'running';
    state.retestNotice = false;
    state.diagError = '';
    renderDiag();

    var settled = false;

    function diagFailed(message) {
      if (!state) return;
      if (state.report) {
        /* Retest failure keeps the previous report and returns to success after 2.5s. */
        state.diagStatus = 'success';
        state.retestNotice = true;
        state.diagError = message || '';
        renderDiag();
        clearRetestTimer();
        state.retestTimer = setTimeout(function () {
          if (!state) return;
          state.retestTimer = null;
          state.retestNotice = false;
          if (state.report && state.diagStatus === 'success') renderDiag();
        }, 2500);
      } else {
        state.diagStatus = 'failed';
        state.diagError = message || '';
        state.retestNotice = false;
        renderDiag();
        updateIncomplete();
      }
    }

    function onDone(info) {
      if (!state || token !== state.diagToken || settled) return;
      settled = true;
      state.diagRunning = false;
      if (boundKey(state) !== keyAtStart) {
        state.diagStatus = state.report ? 'success' : 'idle';
        renderDiag();
        updateIncomplete();
        return;
      }
      if (!info || typeof info.text !== 'string' || !info.text.trim()) {
        diagFailed(L('\u672a\u6536\u5230\u6709\u6548\u7684\u8bca\u65ad\u62a5\u544a\u3002', 'No usable diagnostic report was returned.'));
        return;
      }
      var text = info.text;
      var bytes = num(info.bytes, 0);
      if (!(bytes > 0)) bytes = byteLen(text);
      state.report = {
        text: text,
        bytes: bytes,
        interfaces: Math.max(0, Math.floor(num(info.interfaces, 0))),
        devices: Math.max(0, Math.floor(num(info.devices, 0))),
        truncated: !!info.truncated
      };
      state.reportKey = keyAtStart;
      state.diagStatus = 'success';
      state.retestNotice = false;
      state.diagError = '';
      state.emailRecord = null;
      clearRetestTimer();
      renderDiag();
      updateIncomplete();
      saveDraft();
    }

    function onCancel(why) {
      if (!state || token !== state.diagToken || settled) return;
      settled = true;
      state.diagRunning = false;
      if (why && why.reason === 'failed') {
        diagFailed(why.error || '');
        return;
      }
      state.diagStatus = state.report ? 'success' : 'idle';
      renderDiag();
      updateIncomplete();
    }

    function onFail(err) {
      if (!state || token !== state.diagToken || settled) return;
      settled = true;
      state.diagRunning = false;
      diagFailed(errText(err));
    }

    try {
      var ret = diag.open({ hints: hints, onDone: onDone, onCancel: onCancel });
      if (ret && typeof ret.then === 'function') ret.then(null, onFail);
    } catch (err) {
      onFail(err);
    }
  }

  /* ---------- rendering ---------- */

  function btn(label, act, cls) {
    var b = el('button', cls || 'vht-btn small', label);
    b.type = 'button';
    b.setAttribute('data-act', act);
    if (state && state.busy) b.disabled = true;
    return b;
  }

  function renderKind() {
    for (var i = 0; i < els.chips.length; i++) {
      var chip = els.chips[i];
      chip.setAttribute('aria-pressed', chip.getAttribute('data-kind') === state.kind ? 'true' : 'false');
    }
  }

  function renderConn() {
    for (var i = 0; i < els.connBtns.length; i++) {
      var b = els.connBtns[i];
      b.setAttribute('aria-checked', b.getAttribute('data-conn') === state.conn ? 'true' : 'false');
    }
  }

  function renderSections() {
    var idea = state.kind === 'idea';
    els.deviceSection.hidden = idea;
    els.diagSection.hidden = idea;
    els.ideaSection.hidden = !idea;
    els.ruleSection.hidden = idea || !state.ruleText;
    if (els.descLabel) {
      els.descLabel.textContent = state.kind === 'adapt'
        ? L('\u63cf\u8ff0\uff08\u9009\u586b\uff09', 'Description (optional)')
        : L('\u95ee\u9898\u63cf\u8ff0', 'Problem description');
    }
  }

  function renderRule() {
    if (!state.ruleText) {
      els.ruleSection.hidden = true;
      els.ruleNote.textContent = '';
      return;
    }
    els.ruleSection.hidden = state.kind === 'idea';
    var n = cpLen(state.ruleText);
    els.ruleNote.textContent = L(
      '\u5df2\u9644\u5e26\u9002\u914d\u89c4\u5219\uff08' + n + ' \u5b57\u7b26\uff09\uff0c\u5c06\u968f\u5de5\u5355\u6587\u672c\u4e00\u5e76\u63d0\u4ea4\u3002',
      'Attached adaptation rule (' + n + ' characters) will be included in the ticket text.'
    );
  }

  function renderChannel() {
    var chan = state.channel === 'email' ? 'email' : 'github';
    for (var i = 0; i < els.segBtns.length; i++) {
      var b = els.segBtns[i];
      b.setAttribute('aria-checked', b.getAttribute('data-channel') === chan ? 'true' : 'false');
      b.disabled = !!state.busy;
    }
    els.openMail.hidden = chan !== 'email';
    els.openMail.disabled = !!state.busy;
    els.footNote.textContent = chan === 'email'
      ? L('\u5b8c\u6574\u5de5\u5355\u4f1a\u590d\u5236\u5230\u526a\u8d34\u677f\uff0c\u8bf7\u53d1\u9001\u5230 hyx110702@163.com\u3002', 'The full ticket is copied so you can send it to hyx110702@163.com.')
      : L('\u4e0d\u4f1a\u81ea\u52a8\u4e0a\u4f20\uff1b\u6253\u5f00 GitHub \u524d\u4f1a\u5148\u8bf7\u4f60\u786e\u8ba4\u3002', 'Nothing uploads automatically; you will confirm before GitHub opens.');
    els.submit.textContent = state.busy
      ? L('\u6b63\u5728\u51c6\u5907\u2026', 'Preparing\u2026')
      : (chan === 'email' ? L('\u590d\u5236\u5b8c\u6574\u5de5\u5355', 'Copy full ticket') : L('\u524d\u5f80 GitHub \u63d0\u4ea4', 'Continue to GitHub'));
    els.submit.disabled = !!state.busy;
  }

  function renderDiag() {
    if (!els.diagStatus) return;
    var busy = !!state.busy;
    els.diagActions.innerHTML = '';
    els.diagNotice.hidden = true;
    els.diagNotice.textContent = '';
    els.diagNotice.className = 'vht-notice';
    els.diagStatus.className = 'vht-diag-status';

    if (state.diagRunning) {
      var sp = el('span', 'vht-spin');
      sp.setAttribute('aria-hidden', 'true');
      els.diagStatus.appendChild(sp);
      els.diagStatus.appendChild(document.createTextNode(L('\u8bca\u65ad\u4e2d\u2026', 'Diagnosing\u2026')));
      var runningBtn = btn(L('\u8bca\u65ad\u4e2d\u2026', 'Diagnosing\u2026'), 'diag-start');
      runningBtn.disabled = true;
      els.diagActions.appendChild(runningBtn);
      return;
    }

    if (state.report && state.diagStatus === 'success') {
      var rep = state.report;
      var parts = [];
      if (rep.truncated) {
        els.diagStatus.classList.add('err');
        els.diagStatus.textContent = L('\u91c7\u96c6\u63d0\u524d\u505c\u6b62\uff0c\u8bb0\u5f55\u4e0d\u5b8c\u6574', 'Collection stopped early; the record is incomplete');
        parts.push(diagSummary(rep));
      } else {
        els.diagStatus.classList.add('ok');
        els.diagStatus.textContent = diagSummary(rep);
      }
      var view = el('button', 'vht-link', L('\u67e5\u770b', 'View'));
      view.type = 'button';
      view.setAttribute('data-act', 'diag-view');
      if (busy) view.disabled = true;
      els.diagActions.appendChild(view);
      els.diagActions.appendChild(btn(L('\u91cd\u65b0\u8bca\u65ad', 'Run again'), 'diag-start'));
      var noticeErr = false;
      if (state.retestNotice) {
        parts.push(L('\u91cd\u6d4b\u5931\u8d25\uff0c\u5df2\u4fdd\u7559\u4e0a\u6b21\u62a5\u544a', 'Retest failed; the previous report was kept'));
        noticeErr = true;
      }
      if (rep.bytes > LARGE_REPORT_BYTES) {
        parts.push(L('\u62a5\u544a\u8f83\u5927\uff0c\u8bf7\u53e6\u5b58 .txt \u5e76\u5728 Issue \u4e2d\u9644\u4e0a', 'Large report: save it as .txt and attach it to the issue'));
      }
      if (parts.length) {
        els.diagNotice.hidden = false;
        els.diagNotice.className = 'vht-notice' + (noticeErr ? ' err' : '');
        els.diagNotice.textContent = parts.join(' \u00b7 ');
      }
      return;
    }

    if (state.diagStatus === 'failed') {
      els.diagStatus.classList.add('err');
      els.diagStatus.textContent = L('\u8bca\u65ad\u5931\u8d25\uff0c\u8bf7\u68c0\u67e5\u8fde\u63a5\u540e\u91cd\u8bd5', 'Diagnostics failed. Check the connection and try again.');
      els.diagActions.appendChild(btn(L('\u91cd\u65b0\u8bca\u65ad', 'Run again'), 'diag-start', 'vht-btn small primary'));
      if (state.diagError) {
        els.diagNotice.hidden = false;
        els.diagNotice.className = 'vht-notice err';
        els.diagNotice.textContent = state.diagError;
      }
      return;
    }

    els.diagStatus.textContent = L('\u5c1a\u672a\u8bca\u65ad\uff0c\u8bf7\u5148\u5b8c\u6210\u4e00\u6b21\u8bbe\u5907\u8bca\u65ad\u3002', 'Not run yet. Run device diagnostics first.');
    els.diagActions.appendChild(btn(L('\u5f00\u59cb\u8bca\u65ad', 'Start diagnostics'), 'diag-start', 'vht-btn small primary'));
  }

  function renderRecent() {
    if (!els.recentList) return;
    els.recentList.innerHTML = '';
    if (state.recordsError) {
      var errItem = el('li', 'vht-recent-empty', L('\u6682\u65f6\u65e0\u6cd5\u8bfb\u53d6\u6700\u8fd1\u5de5\u5355\u3002', 'Recent tickets are unavailable right now.') + (state.recordsError && state.recordsError !== '1' ? ' ' + state.recordsError : ''));
      els.recentList.appendChild(errItem);
      return;
    }
    if (!state.records || !state.records.length) {
      els.recentList.appendChild(el('li', 'vht-recent-empty', L('\u6682\u65e0\u5de5\u5355\u3002', 'No tickets yet.')));
      return;
    }
    for (var i = 0; i < state.records.length; i++) {
      var r = state.records[i] || {};
      var refId = r.refId || r.ref_id || '';
      var title = r.title || '';
      var kind = normKind(r.kind);
      var chan = r.channel === 'email' ? 'email' : 'github';
      var li = el('li', 'vht-recent-item');
      li.appendChild(el('span', 'vht-ref', refId));
      var titleEl = el('span', 'vht-rec-title', title);
      titleEl.title = title;
      li.appendChild(titleEl);
      li.appendChild(el('span', 'vht-rec-meta', kindLabel(kind) + ' \u00b7 ' + channelLabel(chan)));
      var copyBtn = btn(L('\u590d\u5236', 'Copy'), 'record-copy');
      copyBtn.setAttribute('data-ref', refId);
      copyBtn.setAttribute('aria-label', L('\u590d\u5236\u5de5\u5355 ', 'Copy ticket ') + refId);
      li.appendChild(copyBtn);
      els.recentList.appendChild(li);
    }
  }

  function renderBusy() {
    if (!root || !state) return;
    var busy = !!state.busy;
    els.card.classList.toggle('is-busy', busy);
    els.card.setAttribute('aria-busy', busy ? 'true' : 'false');
    var controls = root.querySelectorAll('.vht-card button, .vht-card input, .vht-card textarea');
    for (var i = 0; i < controls.length; i++) controls[i].disabled = busy;
    if (busy) {
      els.submit.textContent = L('\u6b63\u5728\u51c6\u5907\u2026', 'Preparing\u2026');
      els.openMail.disabled = true;
      els.closeBtn.disabled = true;
    } else {
      renderChannel();
      renderDiag();
      updateIncomplete();
    }
  }

  function syncForm() {
    if (!state) return;
    els.brand.value = state.brand;
    els.model.value = state.model;
    els.official.checked = !!state.official;
    els.desc.value = state.desc;
    els.ideaTitle.value = state.ideaTitle;
    els.ideaContent.value = state.ideaContent;
    renderKind();
    renderConn();
    renderSections();
    renderChannel();
    renderDiag();
    renderRecent();
    renderRule();
    updateIncomplete();
  }

  /* ---------- validation ---------- */

  function fieldEl(name) {
    if (name === 'brand') return els.brand;
    if (name === 'model') return els.model;
    if (name === 'desc') return els.desc;
    if (name === 'ideaTitle') return els.ideaTitle;
    if (name === 'ideaContent') return els.ideaContent;
    return null;
  }

  function failResult(fields, msg, focusEl) {
    return { ok: false, fields: fields, msg: msg, focus: focusEl || null };
  }

  function validateState() {
    var st = state;
    if (st.kind === 'idea') {
      var title = st.ideaTitle.trim();
      var contentRaw = st.ideaContent;
      var content = contentRaw.trim();
      var nonWs = cpLen(content.replace(/\s+/g, ''));
      if (!title) return failResult(['ideaTitle'], L('\u8bf7\u586b\u5199\u6807\u9898\u3002', 'Enter a title.'), els.ideaTitle);
      if (cpLen(title) > 80) return failResult(['ideaTitle'], L('\u6807\u9898\u4e0d\u80fd\u8d85\u8fc7 80 \u5b57\u3002', 'The title must be at most 80 characters.'), els.ideaTitle);
      if (nonWs < 4) return failResult(['ideaContent'], L('\u5efa\u8bae\u5185\u5bb9\u81f3\u5c11\u9700\u8981 4 \u4e2a\u975e\u7a7a\u767d\u5b57\u7b26\u3002', 'The suggestion needs at least 4 non-whitespace characters.'), els.ideaContent);
      if (cpLen(content) > 1000) return failResult(['ideaContent'], L('\u5efa\u8bae\u5185\u5bb9\u4e0d\u80fd\u8d85\u8fc7 1000 \u5b57\u3002', 'The suggestion must be at most 1000 characters.'), els.ideaContent);
      return { ok: true };
    }
    var brand = st.brand.trim();
    var model = st.model.trim();
    if (!brand) return failResult(['brand'], L('\u8bf7\u586b\u5199\u54c1\u724c / \u5382\u5546\u3002', 'Enter the brand.'), els.brand);
    if (!model) return failResult(['model'], L('\u8bf7\u586b\u5199\u578b\u53f7\u3002', 'Enter the model.'), els.model);
    if (st.kind === 'bug' && !st.conn) return failResult(['conn'], L('\u8bf7\u9009\u62e9\u8fde\u63a5\u65b9\u5f0f\u3002', 'Choose a connection type.'), els.connBtns[0]);
    if (st.kind === 'adapt' && !st.official) return failResult(['official'], L('\u8bf7\u5148\u52fe\u9009\u300c\u5b98\u65b9\u9a71\u52a8 / \u7cfb\u7edf\u84dd\u7259\u53ef\u89c1\u7535\u91cf\u300d\u3002', 'Confirm that battery is visible in the official driver / system Bluetooth.'), els.official);
    if (st.kind === 'bug' && !st.desc.trim()) return failResult(['desc'], L('\u8bf7\u586b\u5199\u95ee\u9898\u63cf\u8ff0\u3002', 'Describe the problem.'), els.desc);
    if (st.diagRunning) return failResult(['diag'], L('\u8bf7\u7b49\u5f85\u8bbe\u5907\u8bca\u65ad\u5b8c\u6210\u3002', 'Wait for device diagnostics to finish.'), els.diag);
    if (!st.report || !st.reportKey || st.reportKey !== boundKey(st)) {
      return failResult(['diag'], L('\u8bf7\u5148\u5b8c\u6210\u4e00\u6b21\u8bbe\u5907\u8bca\u65ad\u3002', 'Run device diagnostics first.'), els.diagActions.querySelector('button') || els.diag);
    }
    return { ok: true };
  }

  function clearInvalidMarks() {
    var nodes = [els.brand, els.model, els.desc, els.official, els.ideaTitle, els.ideaContent];
    for (var i = 0; i < nodes.length; i++) {
      if (!nodes[i]) continue;
      nodes[i].classList.remove('is-invalid');
      nodes[i].removeAttribute('aria-invalid');
    }
    els.conns.classList.remove('is-invalid');
    els.officialWrap.classList.remove('is-invalid');
    els.diag.classList.remove('is-invalid');
  }

  function clearError() {
    if (!root || !els.error) return;
    els.error.textContent = '';
    els.error.hidden = true;
    clearInvalidMarks();
  }

  function markInvalid(res) {
    clearInvalidMarks();
    if (!res || res.ok) return;
    els.error.textContent = res.msg || '';
    els.error.hidden = false;
    var fields = res.fields || [];
    for (var i = 0; i < fields.length; i++) {
      var f = fields[i];
      if (f === 'conn') els.conns.classList.add('is-invalid');
      else if (f === 'official') els.officialWrap.classList.add('is-invalid');
      else if (f === 'diag') els.diag.classList.add('is-invalid');
      else {
        var node = fieldEl(f);
        if (node) {
          node.classList.add('is-invalid');
          node.setAttribute('aria-invalid', 'true');
        }
      }
    }
  }

  function updateIncomplete() {
    if (!els.submit || !state) return;
    var ok = false;
    try { ok = validateState().ok; } catch (e) { ok = false; }
    els.submit.classList.toggle('is-incomplete', !ok);
  }

  /* ---------- ticket text ---------- */

  function buildTitle() {
    var st = state;
    if (st.kind === 'idea') {
      return cpSlice(st.ideaTitle.trim().replace(/\s+/g, ' '), 120);
    }
    var brand = st.brand.trim().replace(/\s+/g, ' ');
    var model = st.model.trim().replace(/\s+/g, ' ');
    var base;
    if (st.kind === 'adapt') {
      base = L('[\u8bbe\u5907\u9002\u914d]', '[Device support]') + ' ' + brand + ' ' + model;
    } else {
      base = '[Bug] ' + brand + ' ' + model;
      var d = st.desc.trim().replace(/\s+/g, ' ');
      if (d) base += ' \u2014 ' + cpSlice(d, 40);
    }
    return cpSlice(base.replace(/\s+/g, ' ').trim(), 120);
  }

  function buildGithubBody(title, version, refId) {
    var st = state;
    var en = isEn();
    var lines = [];
    if (st.kind === 'idea') {
      lines.push(en ? '### Suggestion' : '### \u5efa\u8bae');
      lines.push('');
      lines.push((en ? '- Type: ' : '- \u7c7b\u578b\uff1a') + kindLabel('idea'));
      lines.push((en ? '- Title: ' : '- \u6807\u9898\uff1a') + st.ideaTitle.trim());
      lines.push((en ? '- VOV version: ' : '- VOV \u7248\u672c\uff1a') + version);
      lines.push((en ? '- Local reference: ' : '- \u672c\u5730\u53c2\u8003\u53f7\uff1a') + refId);
      lines.push('');
      lines.push(en ? '### Details' : '### \u5efa\u8bae\u5185\u5bb9');
      lines.push('');
      lines.push(st.ideaContent.trim());
      return lines.join('\n');
    }

    var desc = st.desc.trim();
    var rep = st.report;
    lines.push(en ? '### Ticket' : '### \u5de5\u5355\u4fe1\u606f');
    lines.push('');
    lines.push((en ? '- Type: ' : '- \u7c7b\u578b\uff1a') + kindLabel(st.kind));
    lines.push((en ? '- Brand: ' : '- \u54c1\u724c\uff1a') + st.brand.trim());
    lines.push((en ? '- Model: ' : '- \u578b\u53f7\uff1a') + st.model.trim());
    lines.push((en ? '- Connection: ' : '- \u8fde\u63a5\u65b9\u5f0f\uff1a') + (st.conn ? connLabel(st.conn) : (en ? 'Not specified' : '\u672a\u586b\u5199')));
    lines.push((en ? '- Battery visible in official driver / system Bluetooth: ' : '- \u5b98\u65b9\u9a71\u52a8 / \u7cfb\u7edf\u84dd\u7259\u53ef\u89c1\u7535\u91cf\uff1a') + (st.official ? (en ? 'Yes' : '\u662f') : (en ? 'No' : '\u5426')));
    lines.push((en ? '- VOV version: ' : '- VOV \u7248\u672c\uff1a') + version);
    lines.push((en ? '- Local reference: ' : '- \u672c\u5730\u53c2\u8003\u53f7\uff1a') + refId);
    lines.push('');
    lines.push(en ? '### Description' : '### \u63cf\u8ff0');
    lines.push('');
    lines.push(desc || (en ? '(not provided)' : '\uff08\u672a\u586b\u5199\uff09'));
    if (st.ruleText && st.ruleText.trim()) {
      lines.push('');
      lines.push(en ? '### Adaptation rule' : '### \u9002\u914d\u89c4\u5219');
      lines.push('');
      lines.push('~~~json');
      lines.push(st.ruleText.trim());
      lines.push('~~~');
    }
    lines.push('');
    lines.push(en ? '### Device diagnostics' : '### \u8bbe\u5907\u8bca\u65ad');
    lines.push('');
    if (en) {
      var sizeNote = rep
        ? kbText(rep.bytes) + (rep.truncated ? ', marked as truncated because collection stopped early' : '')
        : '';
      lines.push('The diagnostic report' + (sizeNote ? ' (' + sizeNote + ')' : '') + ' has been copied to the clipboard. Paste it into the code block below:');
      lines.push('');
      lines.push('~~~text');
      lines.push('<paste the VOV diagnostic report here>');
      lines.push('~~~');
      lines.push('');
      lines.push('If it is not on the clipboard, go back to VOV \u2192 Ticket \u2192 diagnostic card \u2192 View \u2192 Copy all. For reports over 64 KB, save the report as .txt and attach it to the issue.');
    } else {
      var sizeNoteZh = rep
        ? kbText(rep.bytes) + (rep.truncated ? '\uff0c\u91c7\u96c6\u63d0\u524d\u505c\u6b62\u3001\u8bb0\u5f55\u4e0d\u5b8c\u6574' : '')
        : '';
      lines.push('\u8bca\u65ad\u62a5\u544a' + (sizeNoteZh ? '\uff08' + sizeNoteZh + '\uff09' : '') + '\u5df2\u590d\u5236\u5230\u526a\u8d34\u677f\uff0c\u8bf7\u7c98\u8d34\u5230\u4e0b\u9762\u7684\u4ee3\u7801\u5757\u4e2d\uff1a');
      lines.push('');
      lines.push('~~~text');
      lines.push('<\u5728\u8fd9\u91cc\u7c98\u8d34 VOV \u8bca\u65ad\u62a5\u544a>');
      lines.push('~~~');
      lines.push('');
      lines.push('\u5982\u679c\u526a\u8d34\u677f\u91cc\u6ca1\u6709\uff0c\u8bf7\u56de\u5230 VOV \u2192 \u5de5\u5355 \u2192 \u8bca\u65ad\u5361\u7247 \u2192 \u67e5\u770b \u2192 \u590d\u5236\u5168\u90e8\u3002\u62a5\u544a\u8d85\u8fc7 64 KB \u65f6\uff0c\u8bf7\u53e6\u5b58 .txt \u5e76\u5728 Issue \u4e2d\u9644\u4e0a\u3002');
    }
    return lines.join('\n');
  }

  function issueUrl(title, body) {
    return ISSUE_BASE + '?title=' + encodeURIComponent(title) + '&body=' + encodeURIComponent(body);
  }

  function buildFullTicketText(refId, version, channel) {
    var st = state;
    var en = isEn();
    var lines = [];
    if (en) {
      lines.push('[VOV ticket] ' + kindLabel(st.kind));
      lines.push('Local reference: ' + refId + ' (local record only, not a receipt)');
      lines.push('');
      if (st.kind === 'idea') {
        lines.push('Type: ' + kindLabel('idea'));
        lines.push('Title: ' + st.ideaTitle.trim());
        lines.push('VOV version: ' + version);
        lines.push('');
        lines.push('=== Suggestion ===');
        lines.push(st.ideaContent.trim());
      } else {
        lines.push('Type: ' + kindLabel(st.kind));
        lines.push('Brand: ' + st.brand.trim());
        lines.push('Model: ' + st.model.trim());
        lines.push('Connection: ' + (st.conn ? connLabel(st.conn) : 'Not specified'));
        lines.push('Battery visible in official driver / system Bluetooth: ' + (st.official ? 'Yes' : 'No'));
        lines.push('VOV version: ' + version);
        lines.push('');
        lines.push('=== Description ===');
        lines.push(st.desc.trim() || '(not provided)');
        if (st.ruleText && st.ruleText.trim()) {
          lines.push('');
          lines.push('=== Adaptation rule ===');
          lines.push(st.ruleText.trim());
        }
        lines.push('');
        lines.push('=== Device diagnostics (full) ===');
        lines.push(st.report ? st.report.text : '(no diagnostic report)');
        lines.push('=== End of diagnostics ===');
      }
      lines.push('');
      if (channel === 'email') lines.push('Please send this ticket to hyx110702@163.com.');
      else lines.push('Reference numbers are local records only.');
      return lines.join('\n');
    }
    lines.push('VOV \u5de5\u5355 \u00b7 ' + kindLabel(st.kind));
    lines.push('\u53c2\u8003\u53f7\uff1a' + refId + '\uff08\u672c\u5730\u8bb0\u5f55\uff0c\u4e0d\u662f\u53d7\u7406\u51ed\u8bc1\uff09');
    lines.push('');
    if (st.kind === 'idea') {
      lines.push('\u7c7b\u578b\uff1a' + kindLabel('idea'));
      lines.push('\u6807\u9898\uff1a' + st.ideaTitle.trim());
      lines.push('VOV \u7248\u672c\uff1a' + version);
      lines.push('');
      lines.push('================ \u5efa\u8bae\u5185\u5bb9 ================');
      lines.push(st.ideaContent.trim());
    } else {
      lines.push('\u7c7b\u578b\uff1a' + kindLabel(st.kind));
      lines.push('\u54c1\u724c\uff1a' + st.brand.trim());
      lines.push('\u578b\u53f7\uff1a' + st.model.trim());
      lines.push('\u8fde\u63a5\u65b9\u5f0f\uff1a' + (st.conn ? connLabel(st.conn) : '\u672a\u586b\u5199'));
      lines.push('\u5b98\u65b9\u9a71\u52a8 / \u7cfb\u7edf\u84dd\u7259\u53ef\u89c1\u7535\u91cf\uff1a' + (st.official ? '\u662f' : '\u5426'));
      lines.push('VOV \u7248\u672c\uff1a' + version);
      lines.push('');
      lines.push('\u63cf\u8ff0\uff1a');
      lines.push(st.desc.trim() || '\uff08\u672a\u586b\u5199\uff09');
      if (st.ruleText && st.ruleText.trim()) {
        lines.push('');
        lines.push('================ \u9002\u914d\u89c4\u5219 ================');
        lines.push(st.ruleText.trim());
      }
      lines.push('');
      lines.push('================ \u8bbe\u5907\u8bca\u65ad\u62a5\u544a\uff08\u5b8c\u6574\uff09 ================');
      lines.push(st.report ? st.report.text : '\uff08\u65e0\u8bca\u65ad\u62a5\u544a\uff09');
      lines.push('================ \u8bca\u65ad\u62a5\u544a\u7ed3\u675f ================');
    }
    lines.push('');
    if (channel === 'email') lines.push('\u8bf7\u5c06\u672c\u5de5\u5355\u53d1\u9001\u5230 hyx110702@163.com\u3002');
    else lines.push('\u672c\u5730\u53c2\u8003\u53f7\u4ec5\u4f9b\u672c\u5730\u8bb0\u5f55\uff0c\u4e0d\u662f\u53d7\u7406\u51ed\u8bc1\u3002');
    return lines.join('\n');
  }

  /* ---------- version / records / toast ---------- */

  var versionCache = '';

  function versionFromReport() {
    if (!state || !state.report || typeof state.report.text !== 'string') return '';
    var m = /^VOV=([^\s]+)/m.exec(state.report.text);
    return m && m[1] && m[1] !== 'unknown' ? m[1] : '';
  }

  function ensureVersion() {
    var fromReport = versionFromReport();
    if (fromReport) { versionCache = fromReport; return Promise.resolve(fromReport); }
    if (versionCache) return Promise.resolve(versionCache);
    try {
      if (global.RP && global.RP.app && global.RP.app.version) {
        versionCache = String(global.RP.app.version);
        return Promise.resolve(versionCache);
      }
    } catch (e) { /* RP is not available on every page */ }
    var t = global.__TAURI__;
    var app = t && t.app;
    if (app && typeof app.getVersion === 'function') {
      var timeout = new Promise(function (resolve) { setTimeout(function () { resolve(''); }, 1200); });
      var ask;
      try { ask = Promise.resolve(app.getVersion()).catch(function () { return ''; }); }
      catch (e) { ask = Promise.resolve(''); }
      return Promise.race([ask, timeout]).then(function (v) {
        if (v) { versionCache = String(v); return versionCache; }
        return 'unknown';
      });
    }
    return Promise.resolve('unknown');
  }

  function setRecords(list) {
    if (!state) return;
    state.recordsError = '';
    state.records = Array.isArray(list) ? list : [];
    renderRecent();
  }

  function loadRecords() {
    if (!root || !state) return Promise.resolve();
    return invoke('vov_ticket_records').then(function (list) {
      if (!state) return;
      setRecords(list);
    }).catch(function (err) {
      if (!state) return;
      state.recordsError = errText(err) || '1';
      state.records = [];
      renderRecent();
    });
  }

  function toast(text, kind, duration, action) {
    if (!root || !els.toasts) return;
    if (toastTimer) { clearTimeout(toastTimer); toastTimer = null; }
    els.toasts.innerHTML = '';
    var node = el('div', 'vht-toast' + (kind === 'err' ? ' err' : ''));
    node.setAttribute('role', kind === 'err' ? 'alert' : 'status');
    var dot = el('span', 'vht-toast-dot');
    dot.setAttribute('aria-hidden', 'true');
    node.appendChild(dot);
    node.appendChild(el('span', 'vht-toast-text', text));
    if (action && action.label && typeof action.run === 'function') {
      var act = el('button', 'vht-toast-act', action.label);
      act.type = 'button';
      act.addEventListener('click', function () {
        try {
          var r = action.run();
          if (r && typeof r.then === 'function') r.catch(function (e) { console.warn('VOV ticket toast action failed', e); });
        } catch (e) { console.warn('VOV ticket toast action failed', e); }
      });
      node.appendChild(act);
    }
    els.toasts.appendChild(node);
    var ms = typeof duration === 'number' ? duration : (kind === 'err' ? 6500 : 4500);
    toastTimer = setTimeout(function () {
      toastTimer = null;
      if (node.parentNode) node.parentNode.removeChild(node);
    }, ms);
  }

  /* ---------- layers: sheet + confirm ---------- */

  function activeLayer() {
    if (!state) return null;
    if (state.sheetOpen) return root.querySelector('.vht-sheet-panel');
    if (state.confirm) return els.confirmCard;
    return els.card;
  }

  function getFocusable(layer) {
    if (!layer) return [];
    var all = layer.querySelectorAll(FOCUSABLE);
    var out = [];
    for (var i = 0; i < all.length; i++) {
      var node = all[i];
      if (node.closest('[hidden]')) continue;
      if (node.closest('[aria-hidden="true"]')) continue;
      if (node.disabled) continue;
      if (node.tabIndex < 0) continue;
      var rects = node.getClientRects();
      if (!rects.length) continue;
      var box = node.getBoundingClientRect();
      if (box.width < 1 || box.height < 1) continue;
      out.push(node);
    }
    return out;
  }

  function restoreLayerFocus() {
    var target = state && state.layerReturnFocus;
    if (target && target.isConnected && typeof target.focus === 'function' && !target.disabled) {
      try { target.focus(); return; } catch (e) { /* fall through */ }
    }
    if (els.submit) { try { els.submit.focus(); } catch (e) { /* ignore */ } }
  }

  function openPreview() {
    if (!state || !state.report) return;
    state.layerReturnFocus = document.activeElement;
    state.sheetOpen = true;
    els.sheetText.value = state.report.text;
    els.sheet.hidden = false;
    try { els.sheetText.scrollTop = 0; els.sheetText.scrollLeft = 0; } catch (e) { /* ignore */ }
    try { els.sheetText.focus(); } catch (e) { /* ignore */ }
  }

  function closeSheet() {
    if (!state || !state.sheetOpen) return;
    state.sheetOpen = false;
    els.sheet.hidden = true;
    restoreLayerFocus();
  }

  function openConfirm(type) {
    if (!state) return;
    state.confirm = type;
    state.layerReturnFocus = document.activeElement;
    els.confirmCard.classList.toggle('is-tall', type === 'github' && state.kind === 'adapt');
    if (type === 'close') {
      els.confirmTitle.textContent = L('\u8bca\u65ad\u4ecd\u5728\u8fdb\u884c', 'Diagnosis in progress');
      els.confirmText.textContent = L('\u5173\u95ed\u5de5\u5355\u7a97\u53e3\u4f1a\u53d6\u6d88\u672c\u6b21\u8bca\u65ad\uff0c\u786e\u5b9a\u5173\u95ed\u5417\uff1f', 'Closing the ticket will cancel the running diagnosis. Close anyway?');
      els.confirmOk.textContent = L('\u5173\u95ed', 'Close');
    } else {
      els.confirmTitle.textContent = L('\u524d\u5f80 GitHub \u63d0\u4ea4', 'Continue to GitHub');
      if (state.kind === 'idea') {
        els.confirmText.textContent = L(
          '\u5c06\u6253\u5f00 GitHub \u65b0\u5efa Issue \u9875\u9762\uff0c\u5e76\u9884\u586b\u6807\u9898\u4e0e\u5efa\u8bae\u5185\u5bb9\u3002\n\u8bf7\u68c0\u67e5\u5185\u5bb9\u540e\u81ea\u884c\u70b9\u51fb\u63d0\u4ea4\uff1bVOV \u4e0d\u4f1a\u81ea\u52a8\u4e0a\u4f20\u3002',
          'GitHub opens with the title and suggestion pre-filled.\nReview it and submit on GitHub yourself; VOV never uploads anything automatically.'
        );
      } else {
        els.confirmText.textContent = L(
          '\u5c06\u5148\u590d\u5236\u5b8c\u6574\u7684\u8bbe\u5907\u8bca\u65ad\u62a5\u544a\u5230\u526a\u8d34\u677f\uff0c\u518d\u6253\u5f00 GitHub \u65b0\u5efa Issue \u9875\u9762\u5e76\u9884\u586b\u6807\u9898\u4e0e\u6b63\u6587\u3002\n\u8bf7\u68c0\u67e5\u5185\u5bb9\u540e\u81ea\u884c\u70b9\u51fb\u63d0\u4ea4\uff1bVOV \u4e0d\u4f1a\u81ea\u52a8\u4e0a\u4f20\u3002',
          'The full diagnostic report will be copied to the clipboard first, then GitHub opens with the title and body pre-filled.\nReview it and submit on GitHub yourself; VOV never uploads anything automatically.'
        );
      }
      els.confirmOk.textContent = L('\u597d\u7684', 'OK');
    }
    els.confirmCancel.textContent = L('\u53d6\u6d88', 'Cancel');
    els.confirm.hidden = false;
    try { els.confirmOk.focus(); } catch (e) { /* ignore */ }
  }

  function cancelConfirm() {
    if (!state || !state.confirm) return;
    state.confirm = null;
    els.confirm.hidden = true;
    restoreLayerFocus();
  }

  /* ---------- submit flows ---------- */

  function shakeSubmit(focusTarget) {
    var b = els.submit;
    b.classList.remove('is-shake');
    void b.offsetWidth;
    b.classList.add('is-shake');
    setTimeout(function () { if (b) b.classList.remove('is-shake'); }, 380);
    if (focusTarget && typeof focusTarget.focus === 'function') {
      try { focusTarget.focus(); } catch (e) { /* ignore */ }
    }
  }

  function checkBeforeSubmit() {
    if (!state || state.busy) return false;
    var res = validateState();
    if (!res.ok) {
      markInvalid(res);
      shakeSubmit(res.focus);
      return false;
    }
    clearError();
    return true;
  }

  function onPrimaryClick() {
    if (!checkBeforeSubmit()) return;
    if (state.channel === 'email') runEmailCopy();
    else openConfirm('github');
  }

  function runGithubSubmit() {
    if (!state || state.busy) return;
    if (!checkBeforeSubmit()) return;
    var st = state;
    var kind = st.kind;
    var reportText = st.report ? st.report.text : '';
    var reqKey = boundKey(st);
    var title = buildTitle();
    st.busy = true;
    renderBusy();

    ensureVersion().then(function (version) {
      if (!state || boundKey(state) !== reqKey) throw new Error(L('\u8868\u5355\u5df2\u4fee\u6539\uff0c\u8bf7\u91cd\u65b0\u68c0\u67e5\u540e\u518d\u63d0\u4ea4\u3002', 'The form changed. Review it and submit again.'));
      var preBody = buildGithubBody(title, version, REF_PLACEHOLDER);
      var preUrl = issueUrl(title, preBody);
      if (byteLen(preUrl) > MAX_URL_BYTES) {
        throw new Error(L(
          '\u5de5\u5355\u5185\u5bb9\u8fc7\u957f\uff0c\u65e0\u6cd5\u653e\u5165 GitHub \u94fe\u63a5\uff08\u4e0a\u9650 6000 \u5b57\u8282\uff09\u3002\u8bf7\u7cbe\u7b80\u63cf\u8ff0\uff0c\u6216\u6539\u7528\u300c\u65e0 GitHub \u8d26\u53f7 \u2192 \u590d\u5236\u5b8c\u6574\u5de5\u5355\u300d\u53d1\u9001\u90ae\u4ef6\u3002',
          'The ticket is too long for a GitHub link (6000-byte limit). Shorten the description or use \u201cNo GitHub account \u2192 Copy full ticket\u201d and email it.'
        ));
      }
      if (kind === 'idea') return null;
      return copyText(reportText).then(function (ok) {
        if (!ok) throw new Error(L('\u590d\u5236\u8bca\u65ad\u62a5\u544a\u5230\u526a\u8d34\u677f\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Could not copy the diagnostic report to the clipboard. Please try again.'));
      });
    }).then(function () {
      return invoke('vov_ticket_record', { kind: kind, title: title, channel: 'github' });
    }).then(function (rec) {
      var refId = rec && (rec.refId || rec.ref_id);
      if (!refId) throw new Error(L('\u751f\u6210\u5de5\u5355\u53c2\u8003\u53f7\u5931\u8d25\u3002', 'Could not create a ticket reference.'));
      if (rec.records) setRecords(rec.records); else loadRecords();
      return ensureVersion().then(function (version) {
        var body = buildGithubBody(title, version, refId);
        var url = issueUrl(title, body);
        if (byteLen(url) > MAX_URL_BYTES) throw new Error(L('\u5de5\u5355\u5185\u5bb9\u8fc7\u957f\uff0c\u65e0\u6cd5\u653e\u5165 GitHub \u94fe\u63a5\u3002', 'The ticket is too long for a GitHub link.'));
        archiveTicket(refId, buildFullTicketText(refId, version, 'github'));
        return invoke('vov_ticket_open', { url: url }).then(function () {
          return { refId: refId, version: version };
        });
      });
    }).then(function (done) {
      if (!state) return;
      state.emailRecord = null;
      clearDraft();
      var copied = kind !== 'idea';
      toast(
        copied
          ? L('\u5df2\u6253\u5f00 GitHub \u65b0\u5efa Issue\uff1b\u8bca\u65ad\u62a5\u544a\u5df2\u590d\u5236\u5230\u526a\u8d34\u677f\uff08\u53c2\u8003\u53f7 ' + done.refId + '\uff09', 'GitHub new-issue page opened; diagnostics copied to the clipboard (ref ' + done.refId + ')')
          : L('\u5df2\u6253\u5f00 GitHub \u65b0\u5efa Issue \u9875\u9762\uff08\u53c2\u8003\u53f7 ' + done.refId + '\uff09', 'GitHub new-issue page opened (ref ' + done.refId + ')'),
        'ok',
        12000,
        copied ? {
          label: L('\u518d\u6b21\u590d\u5236\u8bca\u65ad', 'Copy diagnostics again'),
          run: function () {
            return copyText(reportText).then(function (ok) {
              toast(ok ? L('\u8bca\u65ad\u62a5\u544a\u5df2\u518d\u6b21\u590d\u5236\u3002', 'Diagnostics copied again.') : L('\u590d\u5236\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Copy failed. Please try again.'), ok ? 'ok' : 'err', 5000);
            });
          }
        } : null
      );
    }).catch(function (err) {
      toast(L('\u63d0\u4ea4\u5931\u8d25\uff1a', 'Submit failed: ') + errText(err), 'err', 7000);
    }).then(function () {
      if (state && root) {
        state.busy = false;
        renderBusy();
      }
    });
  }

  function ensureEmailRef() {
    var key = submissionKey();
    if (state.emailRecord && state.emailRecord.key === key && state.emailRecord.refId) {
      var refId = state.emailRecord.refId;
      return ensureVersion().then(function (version) {
        archiveTicket(refId, buildFullTicketText(refId, version, 'email'));
        return { refId: refId, version: version };
      });
    }
    var title = buildTitle();
    return ensureVersion().then(function (version) {
      return invoke('vov_ticket_record', { kind: state.kind, title: title, channel: 'email' }).then(function (rec) {
        var refId = rec && (rec.refId || rec.ref_id);
        if (!refId) throw new Error(L('\u751f\u6210\u5de5\u5355\u53c2\u8003\u53f7\u5931\u8d25\u3002', 'Could not create a ticket reference.'));
        state.emailRecord = { key: key, refId: refId };
        saveDraft();
        if (rec.records) setRecords(rec.records); else loadRecords();
        archiveTicket(refId, buildFullTicketText(refId, version, 'email'));
        return { refId: refId, version: version };
      });
    });
  }

  function runEmailCopy() {
    if (!state || state.busy) return;
    if (!checkBeforeSubmit()) return;
    var st = state;
    var reqKey = boundKey(st);
    st.busy = true;
    renderBusy();
    ensureEmailRef().then(function (info) {
      if (!state || boundKey(state) !== reqKey) throw new Error(L('\u8868\u5355\u5df2\u4fee\u6539\uff0c\u8bf7\u91cd\u65b0\u68c0\u67e5\u540e\u518d\u63d0\u4ea4\u3002', 'The form changed. Review it and submit again.'));
      var text = buildFullTicketText(info.refId, info.version, 'email');
      archiveTicket(info.refId, text);
      return copyText(text).then(function (ok) {
        if (!ok) throw new Error(L('\u590d\u5236\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Copy failed. Please try again.'));
        clearDraft();
        toast(
          L('\u5df2\u590d\u5236\uff0c\u8bf7\u53d1\u9001\u5230 hyx110702@163.com\uff08\u53c2\u8003\u53f7 ' + info.refId + '\uff09', 'Copied. Please send it to hyx110702@163.com (ref ' + info.refId + ')'),
          'ok',
          12000,
          {
            label: L('\u518d\u6b21\u590d\u5236', 'Copy again'),
            run: function () {
              return copyText(text).then(function (again) {
                toast(again ? L('\u5df2\u518d\u6b21\u590d\u5236\u5b8c\u6574\u5de5\u5355\u3002', 'Full ticket copied again.') : L('\u590d\u5236\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Copy failed. Please try again.'), again ? 'ok' : 'err', 5000);
              });
            }
          }
        );
      });
    }).catch(function (err) {
      toast(L('\u64cd\u4f5c\u5931\u8d25\uff1a', 'Action failed: ') + errText(err), 'err', 7000);
    }).then(function () {
      if (state && root) {
        state.busy = false;
        renderBusy();
      }
    });
  }

  function runOpenMail() {
    if (!state || state.busy) return;
    if (!checkBeforeSubmit()) return;
    var st = state;
    var reqKey = boundKey(st);
    st.busy = true;
    renderBusy();
    ensureEmailRef().then(function (info) {
      if (!state || boundKey(state) !== reqKey) throw new Error(L('\u8868\u5355\u5df2\u4fee\u6539\uff0c\u8bf7\u91cd\u65b0\u68c0\u67e5\u540e\u518d\u63d0\u4ea4\u3002', 'The form changed. Review it and submit again.'));
      var title = buildTitle();
      var text = buildFullTicketText(info.refId, info.version, 'email');
      archiveTicket(info.refId, text);
      var subject = cpSlice('[VOV][' + kindLabel(st.kind) + '] ' + title, 120);
      var base = 'mailto:' + MAIL_TO + '?subject=' + encodeURIComponent(subject);
      var withBody = base + '&body=' + encodeURIComponent(text);
      var fits = byteLen(withBody) <= MAIL_BODY_LIMIT;
      var url = fits ? withBody : base;
      return invoke('vov_ticket_open', { url: url }).then(function () {
        saveDraft();
        toast(
          fits
            ? L('\u5df2\u6253\u5f00\u90ae\u4ef6\u5ba2\u6237\u7aef\u3002', 'Email client opened.')
            : L('\u5df2\u6253\u5f00\u90ae\u4ef6\uff08\u4ec5\u9884\u586b\u4e3b\u9898\uff09\u3002\u8bf7\u5148\u70b9\u300c\u590d\u5236\u5b8c\u6574\u5de5\u5355\u300d\u518d\u7c98\u8d34\u5230\u90ae\u4ef6\u4e2d\u3002', 'Email opened with the subject only. Click \u201cCopy full ticket\u201d and paste it into the email.'),
          'ok',
          9000
        );
      });
    }).catch(function (err) {
      toast(L('\u6253\u5f00\u90ae\u4ef6\u5931\u8d25\uff1a', 'Could not open email: ') + errText(err), 'err', 7000);
    }).then(function () {
      if (state && root) {
        state.busy = false;
        renderBusy();
      }
    });
  }

  function copyFromRecord(refId) {
    if (!state) return;
    var rec = null;
    for (var i = 0; i < (state.records || []).length; i++) {
      var r = state.records[i] || {};
      if ((r.refId || r.ref_id) === refId) { rec = r; break; }
    }
    var text = archivedText(refId);
    if (!text && rec) {
      var kind = normKind(rec.kind);
      var chan = rec.channel === 'email' ? 'email' : 'github';
      text = '[' + kindLabel(kind) + '] ' + (rec.title || '') + ' \u00b7 ' + refId + ' \u00b7 ' + channelLabel(chan);
    }
    if (!text) text = refId;
    copyText(text).then(function (ok) {
      toast(ok ? L('\u5df2\u590d\u5236\u5de5\u5355\u3002', 'Ticket copied.') : L('\u590d\u5236\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Copy failed. Please try again.'), ok ? 'ok' : 'err', 4000);
    });
  }

  /* ---------- input + click + keyboard ---------- */

  function onBindingEdit(field, value) {
    if (!state) return;
    var hadReport = !!state.report || state.diagRunning;
    state[field] = value;
    clearReportState(state);
    markUserEdited();
    clearError();
    if (hadReport) renderDiag();
    updateIncomplete();
    saveDraft();
  }

  function onNonBindingEdit() {
    if (!state) return;
    markUserEdited();
    clearError();
    updateIncomplete();
    saveDraft();
  }

  function bindFields() {
    els.brand.addEventListener('input', function () { onBindingEdit('brand', els.brand.value); });
    els.model.addEventListener('input', function () { onBindingEdit('model', els.model.value); });
    els.desc.addEventListener('input', function () { state.desc = els.desc.value; onNonBindingEdit(); });
    els.ideaTitle.addEventListener('input', function () { state.ideaTitle = els.ideaTitle.value; onNonBindingEdit(); });
    els.ideaContent.addEventListener('input', function () { state.ideaContent = els.ideaContent.value; onNonBindingEdit(); });
    els.official.addEventListener('change', function () { state.official = !!els.official.checked; onNonBindingEdit(); });
  }

  function setKind(kind) {
    if (!state || state.busy || KINDS.indexOf(kind) < 0 || state.kind === kind) return;
    state.kind = kind;
    state.emailRecord = null;
    clearReportState(state);
    if (state.sheetOpen) { state.sheetOpen = false; els.sheet.hidden = true; }
    markUserEdited();
    clearError();
    syncForm();
    saveDraft();
  }

  function toggleConn(conn) {
    if (!state || state.busy || CONNS.indexOf(conn) < 0) return;
    var hadReport = !!state.report || state.diagRunning;
    state.conn = state.conn === conn ? '' : conn;
    clearReportState(state);
    markUserEdited();
    clearError();
    renderConn();
    if (hadReport) renderDiag();
    updateIncomplete();
    saveDraft();
  }

  function setChannel(channel) {
    if (!state || state.busy || (channel !== 'github' && channel !== 'email') || state.channel === channel) return;
    state.channel = channel;
    markUserEdited();
    clearError();
    renderChannel();
    updateIncomplete();
    saveDraft();
  }

  function onClick(event) {
    if (!root || !state) return;
    // Do not let a button's data-act bubble to the settings page delegate:
    // its "close" action closes the whole settings window, not this dialog.
    event.stopPropagation();
    var target = event.target;
    if (target === els.sheet) { closeSheet(); return; }
    if (target === els.confirm) { cancelConfirm(); return; }
    if (!(target instanceof Element)) return;
    var kindBtn = target.closest('[data-kind]');
    if (kindBtn && root.contains(kindBtn)) { setKind(kindBtn.getAttribute('data-kind')); return; }
    var connBtn = target.closest('[data-conn]');
    if (connBtn && root.contains(connBtn)) { toggleConn(connBtn.getAttribute('data-conn')); return; }
    var chanBtn = target.closest('[data-channel]');
    if (chanBtn && root.contains(chanBtn)) { setChannel(chanBtn.getAttribute('data-channel')); return; }
    var actBtn = target.closest('[data-act]');
    if (!actBtn || !root.contains(actBtn) || actBtn.disabled) return;
    var act = actBtn.getAttribute('data-act');
    if (act === 'close') requestClose();
    else if (act === 'submit') onPrimaryClick();
    else if (act === 'open-mail') runOpenMail();
    else if (act === 'diag-start') startDiagnosis();
    else if (act === 'diag-view') openPreview();
    else if (act === 'sheet-close') closeSheet();
    else if (act === 'sheet-copy') {
      if (!state || !state.report) return;
      copyText(state.report.text).then(function (ok) {
        toast(ok ? L('\u5df2\u590d\u5236\u5b8c\u6574\u62a5\u544a\u3002', 'Full report copied.') : L('\u590d\u5236\u5931\u8d25\uff0c\u8bf7\u91cd\u8bd5\u3002', 'Copy failed. Please try again.'), ok ? 'ok' : 'err', 4000);
      });
    }
    else if (act === 'confirm-cancel') cancelConfirm();
    else if (act === 'confirm-ok') {
      var type = state.confirm;
      if (!type) return;
      if (type === 'close') {
        state.confirm = null;
        els.confirm.hidden = true;
        closeTicket();
      } else {
        state.confirm = null;
        els.confirm.hidden = true;
        if (els.submit) { try { els.submit.focus(); } catch (e) { /* ignore */ } }
        runGithubSubmit();
      }
    }
    else if (act === 'record-copy') copyFromRecord(actBtn.getAttribute('data-ref') || '');
  }

  function requestClose() {
    if (!state || state.busy) return;
    if (state.sheetOpen) { closeSheet(); return; }
    if (state.confirm) { cancelConfirm(); return; }
    if (state.diagRunning) { openConfirm('close'); return; }
    closeTicket();
  }

  function overlayBlockedByDiag() {
    var d = VOVHelp.diag;
    return !!(d && typeof d.isOpen === 'function' && d.isOpen());
  }

  function onDocKeydown(event) {
    if (!root || !state) return;
    if (overlayBlockedByDiag()) return;
    var key = event.key;
    if (key === 'Escape' || key === 'Esc') {
      event.preventDefault();
      event.stopPropagation();
      if (typeof event.stopImmediatePropagation === 'function') event.stopImmediatePropagation();
      if (state.busy) return;
      if (state.sheetOpen) { closeSheet(); return; }
      if (state.confirm) { cancelConfirm(); return; }
      requestClose();
      return;
    }
    if (key === 'Tab') {
      var layer = activeLayer();
      if (!layer) return;
      var list = getFocusable(layer);
      event.preventDefault();
      event.stopPropagation();
      if (typeof event.stopImmediatePropagation === 'function') event.stopImmediatePropagation();
      if (!list.length) return;
      var active = document.activeElement;
      var idx = list.indexOf(active);
      var next;
      if (event.shiftKey) {
        if (idx <= 0) next = list[list.length - 1];
        else next = list[idx - 1];
      } else {
        if (idx < 0 || idx === list.length - 1) next = list[0];
        else next = list[idx + 1];
      }
      try { next.focus(); } catch (e) { /* ignore */ }
    }
  }

  function onWheel(event) {
    var target = event.target;
    var scrollable = target && target.closest ? target.closest('[data-scrollable], .vht-sheet-pre') : null;
    if (!scrollable) event.preventDefault();
  }

  function onResize() {
    if (!root) return;
    root.classList.toggle('is-compact', (global.innerHeight || 0) < 680);
    root.classList.toggle('is-reduced', isReduced());
    root.setAttribute('data-skin', detectSkin());
  }

  /* ---------- public API ---------- */

  function open(opts) {
    if (root) {
      if (opts && typeof opts === 'object') {
        applyOpts(state, opts);
        clearError();
        syncForm();
        saveDraft();
      }
      try { els.card.focus(); } catch (e) { /* ignore */ }
      return;
    }
    lastFocus = document.activeElement;
    state = makeDefaultState();
    applyDraft(state);
    applyOpts(state, opts || {});
    root = buildDom();
    document.body.appendChild(root);
    cacheEls();
    bindFields();
    root.addEventListener('click', onClick);
    root.addEventListener('wheel', onWheel, { passive: false });
    document.addEventListener('keydown', onDocKeydown, true);
    global.addEventListener('resize', onResize);
    onResize();
    clearError();
    syncForm();
    saveDraft();
    try { els.card.focus(); } catch (e) { /* ignore */ }
    loadRecords();
  }

  function closeTicket() {
    if (!root) return;
    try {
      if (state) {
        state.diagToken++;
        if (state.diagRunning && VOVHelp.diag && typeof VOVHelp.diag.close === 'function') {
          try { VOVHelp.diag.close(); } catch (e) { /* diagnostics owns its teardown */ }
        }
        if (state.retestTimer) clearTimeout(state.retestTimer);
      }
      if (toastTimer) { clearTimeout(toastTimer); toastTimer = null; }
      document.removeEventListener('keydown', onDocKeydown, true);
      global.removeEventListener('resize', onResize);
      if (root.parentNode) root.parentNode.removeChild(root);
    } finally {
      root = null;
      els = {};
      state = null;
      if (lastFocus && lastFocus.isConnected && typeof lastFocus.focus === 'function') {
        try { lastFocus.focus(); } catch (e) { /* ignore */ }
      }
      lastFocus = null;
    }
  }

  VOVHelp.ticket = {
    open: open,
    close: closeTicket,
    isOpen: function () { return !!root; }
  };
})(window);
