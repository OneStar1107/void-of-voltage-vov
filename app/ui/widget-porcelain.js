/* VOV · desktop widget, PORCELAIN skin (M5).
   A paper receipt: leader dots, serif figures, a torn bottom edge. Every form
   prints the same up-to-four entries, one line or one stamp each. */
(function () {
  'use strict';

  var stage = document.getElementById('stage');
  var SMALL_R = 17.5;
  var SMALL_C = 2 * Math.PI * SMALL_R;

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value == null ? '' : value); }
  function pct(device) {
    return esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>');
  }
  function state(device) { return W.stateClass(device).trim(); }
  function countClass(list) { return 'n' + Math.max(1, Math.min(4, list.length)); }
  /* Form name only: the "3 DEV" hint at the right end was the text the owner
     boxed in all three skins and asked to delete. */
  function header(left) {
    return '<div class="hdr"><span>' + esc(left) + '</span></div>';
  }
  /* The receipt's own micro line: brand initials in tracked caps, the state
     glyph, then the printed state word. */
  function meta(device) {
    return '<div class="umeta"><span class="uab">' + esc(W.abbr(device)) + '</span>' +
      W.mark(device, 7) + '<span class="ust">' + esc(W.stateWord(device)) + '</span></div>';
  }

  function smallRing(device) {
    var fill = W.unknown(device) ? 0 : W.fill(device);
    /* Low ink is the text red (#e4442f was 3.25 : 1 on the #e6e6e2 track). */
    var color = W.low(device) ? '#c03a26' : '#141414';
    var segmented = W.prefs().ringStyle === 'segmented';
    var dash = (fill / 100) * SMALL_C;
    var body = segmented
      ? W.ringSegments(fill, { r: SMALL_R, cx: 20, cy: 20, width: 1.6, color: color, track: '#e6e6e2' })
      : '<circle cx="20" cy="20" r="' + SMALL_R + '" fill="none" stroke="#e6e6e2" stroke-width="1"/>' +
        '<circle cx="20" cy="20" r="' + SMALL_R + '" fill="none" stroke="' + color + '" stroke-width="1.6" ' +
        'stroke-dasharray="' + dash.toFixed(1) + ' ' + (SMALL_C - dash).toFixed(1) + '" transform="rotate(-90 20 20)"/>';
    return '<div class="uring"><svg viewBox="0 0 40 40" aria-hidden="true" focusable="false">' + body + '</svg>' +
      '<span class="upct ' + state(device) + '">' + pct(device) + '</span></div>';
  }

  function units(list, shape) {
    var body = list.map(function (device) {
      var figure = shape === 'ring' ? smallRing(device)
        : '<div class="' + (shape === 'squircle' ? 'usq' : 'udig') + ' ' + state(device) + '">' +
          pct(device) + '</div>';
      return '<div class="u ' + state(device) + '">' + figure + meta(device) + '</div>';
    }).join('');
    return '<div class="units ' + countClass(list) + '">' + body + '</div>';
  }

  function rows(list) {
    return list.map(function (device, index) {
      return '<div class="r ' + state(device) + '">' +
        '<span class="ri">' + esc(String(index + 1).padStart(2, '0')) + '</span>' +
        '<span class="rn">' + esc(W.name(device)) + '</span>' +
        '<span class="rs">' + W.mark(device, 7) + '<span>' + esc(W.stateWord(device)) + '</span></span>' +
        '<i class="ld" aria-hidden="true"></i>' +
        '<b>' + pct(device) + '</b></div>';
    }).join('');
  }

  /* The printed tick: a paper-white square ruled in ink, with the brand's real
     mark inside at the 14px the band's .b-caps uses. The initials are gone;
     type still stays hand-set everywhere around it. */
  function strips(list) {
    return list.map(function (device) {
      return '<div class="strip ' + state(device) + '">' +
        '<span class="si">' + RP.brandMark(device.brand, 14) + '</span>' +
        '<b>' + pct(device) + '</b>' +
        '<span class="sn">' + esc(W.name(device)) + '</span>' +
        '<span class="ss">' + W.mark(device, 7) + '<span>' + esc(W.stateWord(device)) + '</span></span></div>';
    }).join('');
  }

  function cells(list) {
    return list.map(function (device) {
      var fill = W.unknown(device) ? 0 : W.fill(device);
      /* Device name on the left, battery and level on the right (the owner
         asked for the name, not the brand initials). */
      return '<div class="brow ' + state(device) + '">' +
        '<span class="bname">' + esc(W.name(device)) + '</span>' +
        '<div class="cell"><i class="' + state(device) + '" style="width:' + fill + '%"></i></div>' +
        '<b>' + pct(device) + '</b>' +
        '<span class="bst"><span>' + esc(W.stateWord(device)) + '</span></span></div>';
    }).join('');
  }

  function markup(list, device) {
    var form = W.form();

    if (form === 'ring') return '<div class="card center">' + units(list, 'ring') + '</div>';
    if (form === 'squircle') return '<div class="card center">' + units(list, 'squircle') + '</div>';
    if (form === 'digits') return '<div class="card">' + units(list, 'digits') + '</div>';
    if (form === 'capsule') return '<div class="strips ' + countClass(list) + '">' + strips(list) + '</div>';
    if (form === 'battery') {
      return '<div class="card">' + header(t('wBattery')) +
        '<div class="brows ' + countClass(list) + '">' + cells(list) + '</div></div>';
    }
    return '<div class="card">' + header(t('wMulti')) +
      '<div class="rows ' + countClass(list) + '">' + rows(list) + '</div>' +
      '<div class="wdsub">' + esc(W.remain(device) || RP.t('updatedAt', { t: RP.time(RP.lastRead) })) + '</div></div>';
  }

  function iconMarkup(device) {
    if (!device) return '<div class="iconbadge unk"><b>\u2014</b><span>' + esc(t('noDevices')) + '</span></div>';
    return '<div class="iconbadge' + W.stateClass(device) + '"><b>' + esc(W.pct(device)) +
      (W.unknown(device) ? '' : '<i>%</i>') + '</b><span>' + esc(W.typeText(device)) + '</span></div>';
  }

  function emptyMarkup() {
    return '<div class="card"><div class="empty">' + esc(W.featured() ? t('wNoPin') : t('noDevices')) + '</div></div>';
  }

  function petMarkup() {
    var custom = W.petImage();
    if (custom) return '<span class="pet custom" aria-hidden="true"><img class="petimg" src="' + custom + '" alt=""></span>';
    var id = W.prefs().pet;
    if (!id || id === 'none') return '';
    var size = W.form() === 'capsule' ? 18 : 22;
    return '<span class="pet" aria-hidden="true">' + W.petSvg(id, size, 'porcelain') + '</span>';
  }

  function render() {
    W.layout();
    var data = W.chrome();
    var device = data.device;
    stage.innerHTML = W.isIcon()
      ? iconMarkup(device)
      : (device ? markup(data.list, device) : emptyMarkup()) + petMarkup();
    if (device) {
      var label = W.name(device) + ' \u00b7 ' + W.pct(device) + (W.unknown(device) ? '' : '%') + ' \u00b7 ' + W.stateText(device);
      // aria-label only. A title= attribute would hand this text to WebView2's own
      // tooltip window - the native label that can outlive a hover in the band -
      // and the widget already prints every field on its face.
      stage.setAttribute('aria-label', label);
    } else {
      stage.setAttribute('aria-label', W.featured() ? t('wNoPin') : t('noDevices'));
    }
  }

  W.boot(render);
})();
