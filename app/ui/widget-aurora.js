/* VOV · desktop widget, AURORA skin (M5).
   Every form draws the same up-to-four slots; the lamp, the pale track and the
   light figures are this skin's way of saying what VOID says in mono. */
(function () {
  'use strict';

  var stage = document.getElementById('stage');
  var SMALL_R = 18;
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
  /* The lamp is the verdict at a glance: filled green while charging, a green
     check once full, red low, grey dormant, hollow when we cannot tell. The
     four-slot forms keep the lamp and add the state word underneath, so the
     colour is never the only carrier. */
  /* Form name only. The right-hand type word ("鼠标") was the text the owner
     boxed in 图一 and asked to delete; the rows already name each device. */
  function header(device, label) {
    var cls = state(device);
    var lamp = '<span class="dot">' + (W.wired(device) ? W.plug(7) : (W.full(device) ? W.check(7) : '')) + '</span>';
    return '<div class="hdr ' + cls + '">' + lamp + '<span>' + esc(label) + '</span></div>';
  }
  function lamp(device) {
    var glyph = W.wired(device) ? W.plug(6) : (W.full(device) ? W.check(6) : (W.waiting(device) ? W.waitMark(6) : ''));
    return '<span class="udot ' + state(device) + '">' + glyph + '</span>';
  }
  function meta(device) {
    return '<div class="umeta">' + lamp(device) + '<span class="uab">' + esc(W.abbr(device)) + '</span>' +
      '<span class="ust">' + esc(W.stateWord(device)) + '</span></div>';
  }

  /* A dial at four-up scale: the same accent arc on its pale track, the same
     green/red verdict, the same segmented preference. Four of them share the
     card instead of one hero ring. */
  function smallRing(device) {
    var fill = W.fill(device);
    /* The ring is a graphic: each colour must clear 3 : 1 against the #eef0f4
       track (4.44 / 4.77 / 4.24 : 1), which the old #ff3b30 / #34c759 /
       #6e8bff did not. */
    var color = W.low(device) ? '#d22f27' : (W.charging(device) ? '#1d7a35' : (W.wired(device) ? '#0b7a70' : '#4e6ad8'));
    var segmented = W.prefs().ringStyle === 'segmented';
    var dash = (fill / 100) * SMALL_C;
    var body = segmented
      ? W.ringSegments(fill, { r: SMALL_R, cx: 22, cy: 22, width: 3.5, color: color, track: '#eef0f4' })
      : '<circle cx="22" cy="22" r="' + SMALL_R + '" fill="none" stroke="#eef0f4" stroke-width="3.5"/>' +
        '<circle cx="22" cy="22" r="' + SMALL_R + '" fill="none" stroke="' + color + '" stroke-width="3.5" stroke-linecap="round" ' +
        'stroke-dasharray="' + dash.toFixed(1) + ' ' + (SMALL_C - dash).toFixed(1) + '" transform="rotate(-90 22 22)"/>';
    return '<div class="uring"><svg viewBox="0 0 44 44" aria-hidden="true" focusable="false">' + body + '</svg>' +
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
    return list.map(function (device) {
      return '<div class="r ' + state(device) + '">' + lamp(device) +
        '<span class="uab">' + esc(W.abbr(device)) + '</span>' +
        '<span class="rn">' + esc(W.name(device)) + '</span>' +
        '<span class="rs">' + esc(W.stateWord(device)) + '</span>' +
        '<b>' + pct(device) + '</b></div>';
    }).join('');
  }

  /* The brand's real mark on the ink plate, at the 15px the band's capsule
     uses for this skin; the plate grew to 18px so the mark is never clipped. */
  function capsules(list) {
    return list.map(function (device) {
      return '<div class="pill ' + state(device) + '">' +
        '<span class="bi">' + RP.brandMark(device.brand, 15) + '</span>' +
        '<b>' + pct(device) + '</b>' +
        '<span class="nm">' + esc(W.name(device)) + '</span>' +
        '<span class="pstate">' + lamp(device) + '<span>' + esc(W.stateWord(device)) + '</span></span></div>';
    }).join('');
  }

  function cells(list) {
    return list.map(function (device) {
      var fill = W.fill(device);
      /* Name on the left, the battery and its level on the right: the owner
         asked for the device's own name (the abbreviation said only the brand),
         and for the reading to sit at the right edge. The state word stays at
         the far end so a sleeping or charging row still says so in words. */
      return '<div class="brow ' + state(device) + '">' +
        '<span class="bname">' + esc(W.name(device)) + '</span>' +
        '<div class="cell"><i class="' + state(device) + '" style="width:' + fill + '%"></i></div>' +
        '<b>' + pct(device) + '</b>' +
        '<span class="bst"><span>' + esc(W.stateWord(device)) + '</span></span></div>';
    }).join('');
  }

  function markup(list, device) {
    var form = W.form();
    var count = Math.min(4, list.length);

    if (form === 'ring') return '<div class="card center">' + units(list, 'ring') + '</div>';
    if (form === 'squircle') return '<div class="card center">' + units(list, 'squircle') + '</div>';
    if (form === 'digits') return '<div class="card">' + units(list, 'digits') + '</div>';
    if (form === 'capsule') return '<div class="caps ' + countClass(list) + '">' + capsules(list) + '</div>';
    if (form === 'battery') {
      return '<div class="card">' + header(device, t('wBattery') + ' \u00b7 ' + count) +
        '<div class="brows ' + countClass(list) + '">' + cells(list) + '</div></div>';
    }
    /* Four tiles at most: the card is the same whether one device is on the
       desktop or all four are. */
    return '<div class="card">' + header(device, t('wMulti') + ' \u00b7 ' + count) +
      '<div class="rows ' + countClass(list) + '">' + rows(list) + '</div></div>';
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
    /* Kept at the sizes the card reserves room for. The ribbon gained weight
       inside the drawing itself (see vov-pets.js), so it reads at the same px
       as before without stealing space from a slot. */
    var size = W.form() === 'capsule' ? 20 : 24;
    return '<span class="pet" aria-hidden="true">' + W.petSvg(id, size, 'aurora') + '</span>';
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
