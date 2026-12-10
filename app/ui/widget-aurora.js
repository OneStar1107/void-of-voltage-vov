/* VOV · desktop widget, AURORA skin (M5). */
(function () {
  'use strict';

  var stage = document.getElementById('stage');
  var RING_R = 35;
  var RING_C = 2 * Math.PI * RING_R;

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value == null ? '' : value); }
  function pct(device) {
    return esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>');
  }
  /* The lamp is the verdict at a glance: filled green while charging, a green
     check once full, red low, grey dormant, hollow when we cannot tell. Full
     gets the check rather than a second green because the two are different
     claims and a 5px dot has no room to say so. */
  function header(device, label) {
    var cls = W.stateClass(device).trim();
    var lamp = '<span class="dot">' + (W.full(device) ? W.check(7) : '') + '</span>';
    return '<div class="hdr ' + cls + '">' + lamp + '<span>' + esc(label) + '</span>' +
      '<b>' + esc(W.typeText(device) || W.abbr(device)) + '</b></div>';
  }
  function ringSvg(device) {
    var value = W.unknown(device) ? 0 : W.fill(device);
    var dash = (value / 100) * RING_C;
    var color = W.low(device) ? '#ff3b30' : (W.charging(device) ? '#34c759' : '#6e8bff');
    var segmented = W.prefs().ringStyle === 'segmented';
    var track = segmented ? '' : '<circle cx="41" cy="41" r="' + RING_R + '" fill="none" stroke="#eef0f4" stroke-width="6"/>';
    var body = segmented
      /* Three arcs, each on its own pale track and 8 degrees apart, so the
         preference is visible on the white card too. */
      ? W.ringSegments(value, { r: RING_R, cx: 41, cy: 41, width: 6, color: color, track: '#eef0f4' })
      : '<circle cx="41" cy="41" r="' + RING_R + '" fill="none" stroke="' + color + '" stroke-width="6" stroke-linecap="round" ' +
        'stroke-dasharray="' + dash.toFixed(1) + ' ' + (RING_C - dash).toFixed(1) + '" transform="rotate(-90 41 41)"/>';
    return '<svg viewBox="0 0 82 82" aria-hidden="true" focusable="false">' + track + body + '</svg>';
  }

  function markup(list, device) {
    var form = W.form();
    var cls = W.stateClass(device).trim();

    if (form === 'ring') {
      return '<div class="card center"><div class="ringwrap"><div class="wring">' + ringSvg(device) + '</div>' +
        '<div class="wval ' + cls + '">' + pct(device) + '</div></div>' +
        '<div class="wname">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'squircle') {
      return '<div class="card center-sq"><div class="wsq ' + cls + '">' + pct(device) + '</div>' +
        '<div class="wname tight">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'capsule') {
      return '<div class="pill"><span class="bi">' + esc(W.abbr(device)) + '</span>' +
        '<b class="' + cls + '">' + pct(device) + '</b>' +
        '<span class="nm">' + esc(W.name(device)) + '</span></div>';
    }
    if (form === 'battery') {
      var fill = W.unknown(device) ? 0 : W.fill(device);
      return '<div class="card" style="padding:6px 10px 7px">' +
        '<div class="hdr"><span class="dot ' + cls + '"></span><span>' + esc(t('wBattery')) + '</span>' +
        '<b>' + esc(W.name(device)) + '</b></div>' +
        '<div class="battrow"><div class="cell"><i class="' + cls + '" style="width:' + fill + '%"></i></div>' +
        '<b class="' + cls + '">' + pct(device) + '</b></div></div>';
    }
    if (form === 'digits') {
      return '<div class="card" style="padding:5px 11px 6px"><div class="hdr"><span class="dot ' + cls + '"></span><span>' + esc(t('wDigits')) + '</span>' +
        '<b>' + esc(W.typeText(device)) + '</b></div>' +
        '<div class="wdigits ' + cls + '">' + pct(device) + '</div>' +
        '<div class="wdsub">' + esc(W.name(device)) + '</div></div>';
    }
    /* Three at most: the card's second row is one column wider than a reading
       needs, and a fourth tile squeezed the figures. */
    var tiles = list.slice(0, 3).map(function (item) {
      return '<div class="tile ' + W.stateClass(item).trim() + '"><b>' + W.mark(item, 9) +
        esc(W.pct(item)) + (W.unknown(item) ? '' : '<i>%</i>') + '</b>' +
        '<span>' + esc(W.name(item)) + '</span></div>';
    }).join('');
    var shown = Math.min(3, list.length);
    return '<div class="card">' + header(device, t('wMulti') + ' \u00b7 ' + shown + (list.length > 3 ? '/' + list.length : '')) +
      '<div class="mgrid">' + tiles + '</div>' +
      '</div>';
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
       as before without stealing space from a fourth tile. */
    var size = W.form() === 'capsule' ? 20 : (W.form() === 'ring' ? 22 : 24);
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