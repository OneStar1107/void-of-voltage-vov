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
  var META = {
    void: { name: 'VOID', kind: 'WORKBENCH', zh: '深色工作台', note: '数字索引 · 徽标+数字 · 色带水位', theme: 'dark' },
    aurora: { name: 'AURORA', kind: 'GLASS WINDOW', zh: '浅色玻璃', note: '轻数字 · 单色细弧 · 无水位线', theme: 'light' },
    porcelain: { name: 'PORCELAIN', kind: 'EDITORIAL', zh: '纸白编辑', note: '衬线数字 · 双线环 · 墨线水位', theme: 'light' }
  };
  var ORDER = ['void', 'aurora', 'porcelain'];

  function sampleDevices() {
    var real = (global.RP && RP.devices || []).filter(function (d) { return !d.hidden; }).slice(0, 2);
    if (real.length >= 2) return real;
    var synth = [
      { id: 'skin-sample-a', brand: 'rog', type: 'mouse', battery: 86, state: 'ok', stateKey: 'stOk', pinned: true, nameText: '战刃 3' },
      { id: 'skin-sample-b', brand: 'logitech', type: 'keyboard', battery: 94, state: 'ok', stateKey: 'stOk', nameText: 'G PRO X' }
    ];
    return real.concat(synth).slice(0, 2);
  }

  function card(id, current) {
    var meta = META[id];
    var on = id === current;
    var band = global.VOVBand.container(sampleDevices(), {
      skin: id, theme: meta.theme, form: 'chip', max: 2, watermark: id === 'void', passive: true
    });
    return '<div class="skincard' + (on ? ' cur' : '') + '" role="button" tabindex="0" data-act="skin" data-v="' + id +
      '" aria-pressed="' + (on ? 'true' : 'false') + '" aria-label="' + meta.name + ' · ' + meta.zh + '">' +
      '<span class="sc-surface" data-skin="' + id + '" aria-hidden="true">' +
        '<span class="sc-strip">' + band + '</span>' +
        '<span class="sc-specimen">Aa 86<u>%</u></span>' +
      '</span>' +
      '<span class="sc-meta"><b>' + meta.name + '</b>' +
        '<span>' + meta.kind + '</span>' +
        '<em>' + meta.zh + ' · ' + meta.note + '</em>' +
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
