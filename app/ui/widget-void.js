/* VOV · desktop widget, VOID skin (M5).
   Marks and metrics only: every value here comes from the snapshot. */
(function () {
  'use strict';

  var stage = document.getElementById('stage');

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value == null ? '' : value); }
  function head(left, right) {
    return '<div class="hdr"><span>' + esc(left) + '</span><b>' + esc(right) + '</b></div>';
  }
  function value(device, size) {
    var suffix = W.unknown(device) ? '' : '<i>%</i>';
    return esc(W.pct(device)) + suffix;
  }
  function ring(device) {
    var cls = W.stateClass(device).trim();
    var deg = W.unknown(device) ? 0 : (W.fill(device) * 3.6);
    var segmented = W.prefs().ringStyle === 'segmented';
    var color = W.low(device) ? '#FF002C' : '#F2F2F5';
    var body = segmented
      ? '<div class="wring seg"><svg viewBox="0 0 70 70" aria-hidden="true" focusable="false">' +
        W.ringSegments(W.unknown(device) ? 0 : W.fill(device),
          { r: 30, cx: 35, cy: 35, width: 5, color: color, track: 'rgba(255,255,255,.10)' }) +
        '</svg></div>'
      : '<div class="wring ' + cls + '" style="--deg:' + deg + 'deg"><i></i></div>';
    return '<div class="ringwrap">' + body +
      '<div class="wval ' + cls + '">' + value(device) + '</div></div>';
  }

  function markup(list, device) {
    var form = W.form();
    var low = W.stateClass(device).trim();

    if (form === 'ring') {
      return '<div class="card center">' + head(t('wRing'), W.abbr(device)) + ring(device) +
        '<div class="wname">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'squircle') {
      return '<div class="card center" style="justify-content:center;gap:7px;padding:8px">' +
        '<div class="wsq ' + low + '">' + esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>') + '</div>' +
        '<div class="wname" style="margin-top:0">' + esc(W.name(device)) + '</div></div>';
    }
    if (form === 'capsule') {
      return '<div class="pill"><span class="bi">' + esc(W.abbr(device)) + '</span>' +
        '<b class="' + low + '">' + esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>') + '</b>' +
        '<span class="nm">' + esc(W.name(device)) + '</span></div>';
    }
    if (form === 'battery') {
      var fill = W.unknown(device) ? 0 : W.fill(device);
      return '<div class="card">' + head(t('wBattery'), W.name(device)) +
        '<div class="wbatt"><div class="cell"><i class="' + low + '" style="width:' + fill + '%"></i></div>' +
        '<b class="' + low + '">' + esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>') + '</b></div>' +
        '</div>';
    }
    if (form === 'digits') {
      return '<div class="card">' + head(t('wDigits'), W.typeText(device)) +
        '<div class="wdigits ' + low + '">' + esc(W.pct(device)) + (W.unknown(device) ? '' : '<i>%</i>') + '</div>' +
        '<div class="wdname">' + esc(W.name(device)) + '</div></div>';
    }
    var rows = list.slice(0, 3).map(function (item) {
      return '<div class="r ' + W.stateClass(item).trim() + '"><span>' + esc(W.name(item)) + '</span>' +
        '<b>' + W.mark(item, 9) + esc(W.pct(item)) + (W.unknown(item) ? '' : '<i>%</i>') + '</b></div>';
    }).join('');
    var shown = Math.min(3, list.length);
    return '<div class="card">' + head(t('wMulti'), (list.length > 3 ? shown + '/' + list.length : list.length) + ' DEV') +
      '<div class="rows">' + rows + '</div>' +
      '<div class="foot"><span>' + esc(W.remain(device) || RP.t('updatedAt', { t: RP.time(RP.lastRead) })) + '</span></div></div>';
  }

  function iconMarkup(device) {
    if (!device) return '<div class="iconbadge unk"><b>\u2014</b><span>' + esc(t('noDevices')) + '</span></div>';
    return '<div class="iconbadge' + W.stateClass(device) + '"><b>' + esc(W.pct(device)) +
      (W.unknown(device) ? '' : '<i>%</i>') + '</b><span>' + esc(W.typeText(device)) + '</span></div>';
  }

  function emptyMarkup() {
    var text = W.featured() ? t('wNoPin') : t('noDevices');
    return '<div class="card"><div class="empty">' + esc(text) + '</div></div>';
  }

  function petMarkup() {
    var custom = W.petImage();
    if (custom) return '<span class="pet custom" aria-hidden="true"><img class="petimg" src="' + custom + '" alt=""></span>';
    var id = W.prefs().pet;
    if (!id || id === 'none') return '';
    var size = W.form() === 'capsule' ? 20 : (W.form() === 'ring' ? 22 : 24);
    return '<span class="pet" aria-hidden="true">' + W.petSvg(id, size, 'void') + '</span>';
  }

  function render() {
    W.layout();
    var data = W.chrome();
    var device = data.device;
    stage.innerHTML = W.isIcon()
      ? iconMarkup(device)
      : (device ? markup(data.list, device) : emptyMarkup() + '');
    stage.innerHTML += petMarkup();
    stage.style.setProperty('--pct', (device && device.battery != null ? device.battery : 0) + '');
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