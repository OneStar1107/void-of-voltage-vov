/* ==========================================================================
   VOV · skin chooser cards
   A swatch could not tell VOID from AURORA from PORCELAIN, so each card carries
   a miniature of that skin's own taskbar strip: the same renderer the real band
   uses, at the same 1:1 size. Choosing a skin is therefore a look at the band
   you are about to get, not a colour chip.
   ========================================================================== */
(function (global) {
  'use strict';

  /* No ordinal in front of a skin name: the number was short for the check-in
     order of a printed document, not for the skin, so it read as "no. 09" and
     meant nothing in a chooser. Order is carried by ORDER alone. */
  /* Every word on a card is bilingual: the chooser is the first thing an
     English window shows, and a Chinese line under an English heading reads as
     a half-translated build. Both strings live here so the card cannot drift
     away from the aria-label a screen reader speaks. */
  var META = {
    void: {
      name: 'VOID', kind: 'WORKBENCH', theme: 'dark',
      zh: { zh: '深色工作台', en: 'Dark workbench' },
      note: { zh: '数字索引 · 徽标+数字 · 色带水位', en: 'Numeric index · badge and number · banded level' }
    },
    aurora: {
      name: 'AURORA', kind: 'GLASS WINDOW', theme: 'light',
      zh: { zh: '浅色玻璃', en: 'Light glass' },
      note: { zh: '轻数字 · 单色细弧 · 无水位线', en: 'Light numerals · single thin arc · no level rule' }
    },
    porcelain: {
      name: 'PORCELAIN', kind: 'EDITORIAL', theme: 'light',
      zh: { zh: '纸白编辑', en: 'Paper editorial' },
      note: { zh: '衬线数字 · 双线环 · 墨线水位', en: 'Serif numerals · double ring · ink level rule' }
    }
  };
  function en() { return !!(global.RP && RP.lang === 'en'); }
  function pick(pair) { return en() ? pair.en : pair.zh; }
  var ORDER = ['void', 'aurora', 'porcelain'];

  /* One device only: two pills made the second one run under the card's right
     edge, and a thumbnail that is cut in half is not a faithful miniature of
     the band. A single pill is the whole 1:1 sample. */
  function sampleDevices() {
    var real = (global.RP && RP.devices || []).filter(function (d) { return !d.hidden; }).slice(0, 1);
    if (real.length >= 1) return real;
    var synth = [
      { id: 'skin-sample-a', brand: 'rog', type: 'mouse', battery: 86, state: 'ok', stateKey: 'stOk', pinned: true, nameText: '战刃 3' },
      { id: 'skin-sample-b', brand: 'logitech', type: 'keyboard', battery: 94, state: 'ok', stateKey: 'stOk', nameText: 'G PRO X' }
    ];
    return real.concat(synth).slice(0, 1);
  }

  function card(id, current) {
    var meta = META[id];
    var on = id === current;
    var band = global.VOVBand.container(sampleDevices(), {
      skin: id, theme: meta.theme, form: 'chip', max: 1, watermark: true, passive: true
    });
    return '<div class="skincard' + (on ? ' cur' : '') + '" role="button" tabindex="0" data-act="skin" data-v="' + id +
      '" aria-pressed="' + (on ? 'true' : 'false') + '" aria-label="' + meta.name + ' · ' + pick(meta.zh) + '">' +
      '<span class="sc-surface" data-skin="' + id + '" aria-hidden="true">' +
        '<span class="sc-strip">' + band + '</span>' +
        '<span class="sc-specimen">Aa 69<u>%</u></span>' +
      '</span>' +
      '<span class="sc-meta"><b>' + meta.name + '</b>' +
        '<span>' + meta.kind + '</span>' +
        '<em>' + pick(meta.zh) + ' · ' + pick(meta.note) + '</em>' +
        '<i>' + (on ? (RP.lang === 'en' ? 'CURRENT' : '当前') : (RP.lang === 'en' ? 'SWITCH' : '切换')) + '</i>' +
      '</span></div>';
  }

  // A card is a div with role=button so its miniature band can still be
  // markup; Enter/Space must work like a real button.
  if (typeof document !== 'undefined' && !document.documentElement.dataset.vovSkinKeys) {
    document.documentElement.dataset.vovSkinKeys = '1';
    document.addEventListener('keydown', function (event) {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      var node = event.target;
      if (!node || !node.classList || !node.classList.contains('skincard')) return;
      event.preventDefault();
      node.click();
    });
  }

  global.VOVSkinCards = {
    html: function (current) {
      var skin = ORDER.indexOf(current) >= 0 ? current : 'void';
      return '<div class="skincards">' + ORDER.map(function (id) { return card(id, skin); }).join('') + '</div>';
    }
  };
})(window);
