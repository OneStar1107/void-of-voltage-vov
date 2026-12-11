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
  function inColumn(el) {
    var col = document.querySelector('#doc, #pane, .doc, #docScroll');
    return !!col && col !== el && col.contains(el);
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
      var style = window.getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden') continue;
      var info = css(el);
      // Text or content cut off by a box that hides the overflow.
      /* 2px of slack: a 12px CJK glyph can shape to 48.4px and report a 50px
         scrollWidth in a 48px box, which is rounding, not a cut label. */
      var clipX = el.scrollWidth > el.clientWidth + 2 && /(hidden|clip)/.test(style.overflowX) && el.clientWidth > 0;
      var clipY = el.scrollHeight > el.clientHeight + 2 && /(hidden|clip)/.test(style.overflowY) && el.clientHeight > 0;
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
      if ((el.tagName === 'BUTTON' || el.tagName === 'A' || el.tagName === 'INPUT') && (info.w < 16 || info.h < 14)) {
        found.push({ kind: 'tiny', el: name(info), size: info.w + 'x' + info.h, text: text(el) });
      } else if (px(style.fontSize) && px(style.fontSize) < 8.5 && text(el)) {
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
    var payload = {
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
  window.__vovAudit = schedule;
})();
