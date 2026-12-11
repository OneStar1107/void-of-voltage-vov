/* VOV · desktop widget, VOID skin (M5).
   Every form draws the same up-to-four slots; the form only changes the shape
   the reading is drawn in. Marks and metrics only: every value here comes from
   the snapshot, never from a reading of the widget's own. */
(function () {
  'use strict';

  var stage = document.getElementById('stage');

  function t(key) {
    try { return RP.t(key); } catch (error) { return key; }
  }
  function esc(value) { return RP.escape(value == null ? '' : value); }
  /* The header names the form and nothing else. The right-hand hint (the device
     count, "3 DEV") was the text the owner boxed in all three skins and asked to
     delete; the count is still readable as the rows themselves. */
  function head(left) {
    return '<div class="hdr"><span>' + esc(left) + '</span></div>';
  }
  function value(device) {
    var suffix = W.unknown(device) ? '' : '<i>%</i>';
    return esc(W.pct(device)) + suffix;
  }
  function state(device) { return W.stateClass(device).trim(); }
  function countClass(list) { return 'n' + Math.max(1, Math.min(4, list.length)); }
  /* Brand abbreviation, the state glyph and the state word: the three things
     every slot owes the reader, in the same order on every form. A slot with no
     abbreviation in the data prints nothing rather than a made-up letter. */
  function meta(device) {
    return '<div class="umeta"><span class="uab">' + esc(W.abbr(device)) + '</span>' +
      W.mark(device, 7) + '<span class="ust">' + esc(W.stateWord(device)) + '</span></div>';
  }

  /* The ring form is four small dials. Segmented keeps the preference's three
     arcs at this size too; the solid variant is the same conic gradient the
     single ring used before, only smaller. The hole is the card's own black, so
     the dial reads as ink on the card, not as a disc pasted on top. */
  function miniRing(device) {
    var cls = state(device);
    var fill = W.unknown(device) ? 0 : W.fill(device);
    var segmented = W.prefs().ringStyle === 'segmented';
    var color = W.low(device) ? '#FF002C' : '#F2F2F5';
    var inner = segmented
      ? '<svg class="usvg" viewBox="0 0 44 44" aria-hidden="true" focusable="false">' +
        W.ringSegments(fill, { r: 18, cx: 22, cy: 22, width: 3.2, color: color, track: 'rgba(255,255,255,.10)' }) +
        '</svg>'
      : '<i class="uhole"></i>';
    return '<div class="uring' + (segmented ? ' seg' : '') + ' ' + cls + '"' +
      (segmented ? '' : ' style="--deg:' + (fill * 3.6) + 'deg"') + '>' + inner +
      '<span class="upct ' + cls + '">' + value(device) + '</span></div>';
  }

  function units(list, shape) {
    var body = list.map(function (device) {
      var figure = shape === 'ring' ? miniRing(device)
        : '<div class="' + (shape === 'squircle' ? 'usq' : 'udig') + ' ' + state(device) + '">' +
          value(device) + '</div>';
      return '<div class="u ' + state(device) + '">' + figure + meta(device) + '</div>';
    }).join('');
    return '<div class="units ' + countClass(list) + '">' + body + '</div>';
  }

  function rows(list) {
    return list.map(function (device) {
      return '<div class="r ' + state(device) + '">' +
        '<span class="rb">' + esc(W.abbr(device)) + '</span>' +
        '<span class="rn">' + esc(W.name(device)) + '</span>' +
        '<span class="rs">' + W.mark(device, 8) + '<span>' + esc(W.stateWord(device)) + '</span></span>' +
        '<b>' + value(device) + '</b></div>';
    }).join('');
  }

  /* The capsule carries the brand's real mark, not its initials: the band's
     VOID capsule draws the mark at 13px, so the widget uses the same size on
     the 18px plate inside its own 22px pill. */
  function capsules(list) {
    return list.map(function (device) {
      return '<div class="pill ' + state(device) + '">' +
        '<span class="bi">' + RP.brandMark(device.brand, 13) + '</span>' +
        '<b>' + value(device) + '</b>' +
        '<span class="nm">' + esc(W.name(device)) + '</span>' +
        '<span class="pstate">' + W.mark(device, 7) + '<span>' + esc(W.stateWord(device)) + '</span></span></div>';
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
        '<b>' + value(device) + '</b>' +
        '<span class="bst">' + W.mark(device, 7) + '<span>' + esc(W.stateWord(device)) + '</span></span></div>';
    }).join('');
  }

  function markup(list, device) {
    var form = W.form();

    if (form === 'ring') return '<div class="card">' + units(list, 'ring') + '</div>';
    if (form === 'squircle') return '<div class="card">' + units(list, 'squircle') + '</div>';
    if (form === 'digits') return '<div class="card">' + units(list, 'digits') + '</div>';
    if (form === 'capsule') return '<div class="caps ' + countClass(list) + '">' + capsules(list) + '</div>';
    if (form === 'battery') {
      return '<div class="card">' + head(t('wBattery')) +
        '<div class="brows ' + countClass(list) + '">' + cells(list) + '</div></div>';
    }
    return '<div class="card">' + head(t('wMulti')) +
      '<div class="rows ' + countClass(list) + '">' + rows(list) + '</div>' +
      '<div class="foot"><span>' +
      esc(W.remain(device) || RP.t('updatedAt', { t: RP.time(RP.lastRead) })) + '</span></div></div>';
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
    var size = W.form() === 'capsule' ? 20 : 24;
    return '<span class="pet" aria-hidden="true">' + W.petSvg(id, size, 'void') + '</span>';
  }

  function render() {
    W.layout();
    var data = W.chrome();
    var device = data.device;
    stage.innerHTML = W.isIcon()
      ? iconMarkup(device)
      : (device ? markup(data.list, device) : emptyMarkup()) + petMarkup();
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
