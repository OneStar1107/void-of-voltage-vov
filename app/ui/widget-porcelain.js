/* VOV · desktop widget, PORCELAIN skin (M5).
   A paper receipt: leader dots, serif figures, a torn bottom edge. */
(function () {
  'use strict';

  var stage = document.getElementById('stage');
  var RING_R = 33;
  var RING_C = 2 * Math.PI * RING_R;

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value == null ? '' : value); }
  function pct(device) {
    return esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>');
  }
  function header(device, label, index) {
    return '<div class="hdr"><span>' + esc(label) + '</span><b>' + esc(index) + '</b></div>';
  }
  function ringSvg(device) {
    var value = W.unknown(device) ? 0 : W.fill(device);
    var dash = (value / 100) * RING_C;
    var color = W.low(device) ? '#e4442f' : '#141414';
    var segmented = W.prefs().ringStyle === 'segmented';
    var track = segmented ? '' : '<circle cx="39" cy="39" r="' + RING_R + '" fill="none" stroke="#e6e6e2" stroke-width="1"/>';
    var body = segmented
      /* Three ink arcs on their own light rule, 8 degrees apart. */
      ? W.ringSegments(value, { r: RING_R, cx: 39, cy: 39, width: 2.5, color: color, track: '#e6e6e2' })
      : '<circle cx="39" cy="39" r="' + RING_R + '" fill="none" stroke="' + color + '" stroke-width="2.5" ' +
        'stroke-dasharray="' + dash.toFixed(1) + ' ' + (RING_C - dash).toFixed(1) + '" transform="rotate(-90 39 39)"/>';
    return '<svg viewBox="0 0 78 78" aria-hidden="true" focusable="false">' + track + body + '</svg>';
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
      return '<div class="card center" style="justify-content:center;gap:8px">' +
        '<div class="wsq ' + cls + '">' + pct(device) + '</div>' +
        '<div class="wname" style="margin-top:0">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'capsule') {
      return '<div class="caprow"><b class="' + cls + '">' + pct(device) + '</b>' +
        '<span>' + esc(W.name(device)) + '</span></div>';
    }
    if (form === 'battery') {
      var fill = W.unknown(device) ? 0 : W.fill(device);
      return '<div class="card" style="padding:6px 10px 8px">' +
        '<div class="battrow"><div class="cell"><i class="' + cls + '" style="width:' + fill + '%"></i></div>' +
        '<b class="' + cls + '">' + pct(device) + '</b></div>' +
        '<div class="bsub">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'digits') {
      return '<div class="card" style="padding:8px 10px 9px">' +
        '<div class="wdigits ' + cls + '">' + pct(device) + '</div>' +
        '<div class="wdsub">' + esc(W.name(device)) + '</div></div>';
    }
    var limit = 3;
    var rows = list.slice(0, limit).map(function (item, index) {
      return '<div class="r ' + W.stateClass(item).trim() + '"><span>' + esc(String(index + 1).padStart(2, '0') + ' ' + W.name(item)) + '</span>' +
        '<i class="ld" aria-hidden="true"></i>' +
        '<b>' + W.mark(item, 8) + esc(W.pct(item)) + (W.unknown(item) ? '' : '<i>%</i>') + '</b></div>';
    }).join('');
    return '<div class="card">' + header(device, t('wMulti'), list.length + ' DEV') +
      '<div class="rows">' + rows + '</div>' +
      '<div class="wdsub" style="margin-top:auto">' + esc(W.remain(device) || RP.t('updatedAt', { t: RP.time(RP.lastRead) })) + '</div></div>';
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
    var size = W.form() === 'capsule' ? 18 : (W.form() === 'ring' ? 20 : 22);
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