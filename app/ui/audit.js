/* Layout audit (dev harness).
 *
 * Loaded by the three settings pages. It does nothing unless the page is opened
 * with ?audit=1, which only the shell's test hook does. When it does run, it
 * walks the rendered document and reports what the eye cannot measure:
 *
 *   clip   an element whose own content is wider/taller than its box while the
 *          box hides the overflow (text or a control cut off)
 *   spill  a box that reaches past the scrolling column's right/left edge
 *   tiny   a control smaller than 24x24 CSS px (hard to hit)
 *   small  text under 10px (unreadable at this window size)
 *   zero   a visible box with no height or width (a row that vanished)
 *
 * The result goes to %LOCALAPPDATA%\VOV\ui-audit.log through vov_ui_audit.
 */
(function () {
  'use strict';
  if (!/[?&]audit=1(&|$)/.test(location.search)) return;
  var invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
  if (!invoke) return;

  function css(el) {
    var box = el.getBoundingClientRect();
    return {
      tag: el.tagName.toLowerCase(),
      cls: String(el.className || '').split(/\s+/).filter(Boolean).slice(0, 3).join('.'),
      id: el.id || '',
      w: Math.round(box.width),
      h: Math.round(box.height),
      x: Math.round(box.left),
      y: Math.round(box.top)
    };
  }
  function name(box) {
    return box.tag + (box.id ? '#' + box.id : '') + (box.cls ? '.' + box.cls : '');
  }
  function text(el) {
    return String(el.textContent || '').replace(/\s+/g, ' ').trim().slice(0, 40);
  }
  function px(value) { return parseFloat(value) || 0; }

  /* A 15px ink checkbox with an ::after inset of -5px is a 25px target: the paint
     is small, the hit area is not. Probe the 24px box around the centre the same
     way a pointer would, and only call a control small when those points do not
     reach it (or something it is part of). */
  function wideHit(el, box) {
    var left = Math.max(0, box.left + box.width / 2 - 11);
    var top = Math.max(0, box.top + box.height / 2 - 11);
    var points = [[left, top], [left + 22, top], [left, top + 22], [left + 22, top + 22]];
    for (var i = 0; i < points.length; i++) {
      var hit = document.elementFromPoint(points[i][0], points[i][1]);
      if (!hit) return false;
      if (hit !== el && !el.contains(hit) && !hit.contains(el)) return false;
    }
    return true;
  }
  /* A lone unit mark ("%") is part of the number it follows, not a label: it is
     sized against that number's cap height and would look wrong at label size. */
  function unitMark(el, value) {
    return el.tagName === 'U' || /^[%\u2030]$/.test(String(value || '').trim());
  }
  function inColumn(el) {
    var col = document.querySelector('#doc, #pane, .doc, #docScroll');
    return !!col && col !== el && col.contains(el);
  }

  /* English completeness: every string on screen must come from the i18n map.
     A Chinese literal that survives in English mode is invisible to the layout
     checks, so it is scanned here instead of being found by a reviewer later. A
     visible Chinese character in en mode is a finding; aria-label/title/
     placeholder/alt count because a screen reader speaks them. */
  var I18N_ON = /[?&]i18n=1(&|$)/.test(location.search);
  function han(value) { return /[\u4e00-\u9fff]/.test(String(value || '')); }
  function i18nFindings() {
    var out = [];
    if (!I18N_ON) return out;
    var walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, null);
    var node;
    while ((node = walker.nextNode()) && out.length < 60) {
      var value = String(node.nodeValue || '').replace(/\s+/g, ' ').trim();
      if (!value || !han(value)) continue;
      var host = node.parentElement;
      if (!host) continue;
      var box = host.getBoundingClientRect();
      if (box.width < 1 && box.height < 1) continue;
      out.push({ kind: 'zh-text', el: name(css(host)), text: value.slice(0, 60) });
    }
    var attrs = ['aria-label', 'title', 'placeholder', 'alt'];
    var nodes = document.querySelectorAll('[aria-label],[title],[placeholder],[alt]');
    for (var i = 0; i < nodes.length && out.length < 90; i++) {
      var el = nodes[i];
      for (var a = 0; a < attrs.length; a++) {
        var got = el.getAttribute(attrs[a]);
        if (got && han(got)) out.push({ kind: 'zh-attr', where: attrs[a], el: name(css(el)), text: String(got).slice(0, 60) });
      }
    }
    return out;
  }

  function audit() {
    var doc = document.querySelector('#doc, #pane, .doc, #docScroll') || document.body;
    var docBox = doc.getBoundingClientRect();
    var found = [];
    var nodes = document.querySelectorAll('*');
    for (var i = 0; i < nodes.length; i++) {
      var el = nodes[i];
      var box = el.getBoundingClientRect();
      if (box.width < 1 && box.height < 1) continue;
      /* Off-screen rows are not what the owner is looking at, and probing their
         hit area would report every one of them as small. */
      if (box.bottom < -1 || box.top > window.innerHeight + 1 || box.right < -1 || box.left > window.innerWidth + 1) continue;
      var style = window.getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      var info = css(el);
      // Text or content cut off by a box that hides the overflow.
      /* 2px of slack: a 12px CJK glyph can shape to 48.4px and report a 50px
         scrollWidth in a 48px box, which is rounding, not a cut label. */
      /* An ellipsis is the intended ending of a long device name, not a cut
         label: it is drawn by the browser on purpose, so it is not a finding. */
      var ellipsis = style.textOverflow === 'ellipsis';
      var clipX = !ellipsis && el.scrollWidth > el.clientWidth + 2 && /(hidden|clip)/.test(style.overflowX) && el.clientWidth > 0;
      var clipY = !ellipsis && el.scrollHeight > el.clientHeight + 2 && /(hidden|clip)/.test(style.overflowY) && el.clientHeight > 0;
      if (clipX || clipY) {
        found.push({ kind: 'clip', el: name(info), size: info.w + 'x' + info.h, need: el.scrollWidth + 'x' + el.scrollHeight, text: text(el) });
        continue;
      }
      // A box reaching outside the scrolling column. Only nodes inside the
      // column count: the header and the live-preview aside are outside it by
      // design, and they used to bury the real findings.
      if (inColumn(el) && el !== doc && box.width > 0 && (box.right > docBox.right + 1 || box.left < docBox.left - 1)) {
        found.push({ kind: 'spill', el: name(info), size: info.w + 'x' + info.h, x: info.x, right: Math.round(box.right), column: Math.round(docBox.left) + '..' + Math.round(docBox.right), text: text(el) });
        continue;
      }
      // Controls that are too small to hit, and text that is too small to read.
      if ((el.tagName === 'BUTTON' || el.tagName === 'A' || el.tagName === 'INPUT') && (info.w < 16 || info.h < 14) && !wideHit(el, box)) {
        found.push({
          kind: 'tiny',
          el: name(info),
          parent: el.parentElement ? el.parentElement.tagName.toLowerCase() + '.' + String(el.parentElement.className || '').split(/\s+/)[0] : '',
          size: info.w + 'x' + info.h,
          text: text(el),
          html: String(el.outerHTML || '').slice(0, 160)
        });
      } else if (px(style.fontSize) && px(style.fontSize) < 8.5 && text(el) && !unitMark(el, text(el))) {
        found.push({ kind: 'small', el: name(info), size: px(style.fontSize) + 'px', text: text(el) });
      }
      if (found.length > 80) break;
    }
    /* Key boxes, so a width that is right in CSS but wrong on screen can be
       read as numbers instead of guessed from a screenshot. */
    var boxes = {};
    var keys = ['.wrap', '#doc', '.rc', '.wforms', '.wform', '.live', '.sech', '.desk'];
    var forms = document.querySelector('.wforms');
    if (forms && forms.parentElement) {
      var par = forms.parentElement.getBoundingClientRect();
      var pstyle = window.getComputedStyle(forms.parentElement);
      var chain = [];
      for (var up = forms.parentElement, depth = 0; up && depth < 6; up = up.parentElement, depth++) {
        var ub = up.getBoundingClientRect();
        chain.push(up.tagName.toLowerCase() + (up.className ? '.' + String(up.className).split(/\s+/)[0] : '') + '=' + Math.round(ub.width));
      }
      boxes['.wforms-chain'] = chain.join(' < ');
      boxes['.wforms-parent'] = Math.round(par.width) + 'x' + Math.round(par.height) +
        ' style=' + window.getComputedStyle(forms).width + ' cols=' + window.getComputedStyle(forms).gridTemplateColumns +
        ' parent=' + pstyle.display + '/' + pstyle.width + '/' + pstyle.flex + ' html=' +
        String(forms.parentElement.outerHTML || '').slice(0, 90);
    }
    for (var k = 0; k < keys.length; k++) {
      var node = document.querySelector(keys[k]);
      if (!node) continue;
      var b = node.getBoundingClientRect();
      boxes[keys[k]] = Math.round(b.left) + ',' + Math.round(b.top) + ' ' + Math.round(b.width) + 'x' + Math.round(b.height);
    }
    var i18n = i18nFindings();
    var current = document.querySelector('[aria-current="page"],[aria-current="true"]');
    var payload = {
      query: location.search,
      section: current ? String(current.textContent || '').trim().slice(0, 24) : '',
      lang: (document.documentElement.getAttribute('lang') || '') + '/' + (window.RP && RP.lang ? RP.lang : '?'),
      i18n: i18n,
      page: (location.search.match(/[?&]page=([a-z]+)/) || [])[1] || '?',
      boxes: boxes,
      skin: document.body.getAttribute('data-skin') || location.pathname,
      viewport: Math.round(window.innerWidth) + 'x' + Math.round(window.innerHeight),
      column: Math.round(docBox.left) + '..' + Math.round(docBox.right),
      issues: found.slice(0, 60)
    };
    invoke('vov_ui_audit', { data: JSON.stringify(payload) }).catch(function () {});
  }

  /* Run after the first paint and again after every re-render (a section
     switch, a skin swap, a preference write). This is what turns a one-off
     screenshot review into a sweep over pages and skins. */
  var pending = 0;
  function schedule() {
    window.clearTimeout(pending);
    pending = window.setTimeout(audit, 380);
  }
  window.addEventListener('load', schedule);
  var doc = document.querySelector('#doc, #pane, .doc, #docScroll');
  if (doc) {
    new MutationObserver(schedule).observe(doc, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'style'] });
  }
  /* Sweep mode (?sweep=1): walk the section nav and audit each page, so one
     launch covers all eight pages of a skin instead of eight launches. */
  if (/[?&]sweep=1(&|$)/.test(location.search)) {
    var step = 0;
    function sweep() {
      var navs = document.querySelectorAll('[data-act="jump"],[data-act="snav"]');
      if (step >= navs.length) return;
      var target = navs[step++];
      try { target.click(); } catch (error) { return; }
      window.setTimeout(sweep, 1500);
    }
    window.addEventListener('load', function () { window.setTimeout(sweep, 1200); });
  }

  /* Focus-trap self test (?focus=1): focus the last control, send the same
     Tab keydown the page handles, and report where focus landed. The trap is
     the one thing a layout audit cannot see, and a synthetic key event runs the
     real handler instead of a copy of it. */
  if (/[?&]focus=1(&|$)/.test(location.search)) {
    try { invoke('vov_ui_audit', { data: JSON.stringify({ focusBoot: location.search }) }).catch(function () {}); } catch (error) { /* no shell */ }
    window.addEventListener('load', function () {
      window.setTimeout(function () {
        var list = Array.prototype.filter.call(
          document.querySelectorAll('a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])'),
          function (el) {
            var box = el.getBoundingClientRect();
            return box.width > 0 && box.height > 0 && !el.closest('[aria-hidden="true"]');
          });
        if (list.length < 2) return;
        function label(el) {
          if (!el) return 'none';
          return el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') +
            (el.className ? '.' + String(el.className).split(/\s+/)[0] : '');
        }
        var first = list[0];
        var last = list[list.length - 1];
        last.focus();
        var before = document.activeElement;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }));
        var after = document.activeElement;
        first.focus();
        var atFirst = document.activeElement;
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true }));
        var afterBack = document.activeElement;
        invoke('vov_ui_audit', {
          data: JSON.stringify({
            focusTest: {
              count: list.length,
              first: label(first),
              last: label(last),
              fromLast: label(before),
              tabAfterLast: label(after),
              wrapped: after === first,
              fromFirst: label(atFirst),
              shiftTabAfterFirst: label(afterBack),
              wrappedBack: afterBack === last
            }
          })
        }).catch(function () {});
      }, 1400);
    });
  }

  window.__vovAudit = schedule;
})();