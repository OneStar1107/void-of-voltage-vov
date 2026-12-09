/* ==========================================================================
   VOV · taskbar band renderer, one source for the real band and every preview.

   The band is the one surface where the three skins must not look alike:
   VOID is a dark instrument chip, AURORA is a light glass reading with a
   hairline arc, PORCELAIN is a printed ledger line with serif figures. The
   structure (brand mark + number, four forms) stays the same so the forms and
   the click map keep working; the drawing language changes with data-skin.

   Markup contract: every item is a <button class="vb vb-<form>">, the wrapper is
   .vovband[data-skin][data-theme]. Styles live in vov-band.css.
   ========================================================================== */
(function (global) {
  'use strict';

  var FORMS = ['chip', 'capsule', 'ring', 'dial'];
  var SKINS = ['void', 'aurora', 'porcelain'];

  function esc(value) { return RP.escape(value); }
  function pref(key) {
    try { return RP.getPref(key); } catch (error) { return undefined; }
  }
  function currentSkin() {
    var value = pref('skin');
    return SKINS.indexOf(value) >= 0 ? value : 'void';
  }
  function rawPct(device) {
    var value = Number(device && device.battery);
    if (!isFinite(value)) return null;
    return Math.max(0, Math.min(100, value));
  }
  function pctText(device) {
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '%';
  }
  function stateText(device) {
    try { return RP.t(RP.stateKey(device)); } catch (error) { return ''; }
  }
  function numHtml(device) {
    var value = RP.fmtPct(device);
    if (value === '\u2014') return '<span class="vb-num">\u2014</span>';
    return '<span class="vb-num">' + value + '<u>%</u></span>';
  }
  function boltSvg() {
    return '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false"><path d="M13.4 2 5 13.2h4.9L8.6 22 19 10.4h-5.2L13.4 2Z"/></svg>';
  }
  function stateMark(device) {
    var state = RP.stateOf(device);
    if (state === 'charging') return '<span class="vb-bolt" aria-hidden="true">' + boltSvg() + '</span>';
    if (state === 'full') return '<span class="vb-ok" aria-hidden="true">\u2713</span>';
    // "asleep" is already carried by the dimmed row and the em dash; the old
    // trailing middle dot added a second, unexplained mark after the number.
    if (state === 'unknown') return '<span class="vb-q" aria-hidden="true">?</span>';
    return '';
  }
  function titleFor(device) {
    var parts = [RP.nameOf(device), pctText(device), stateText(device)];
    var remaining = RP.remainText(device);
    if (remaining) parts.push(remaining);
    return parts.filter(Boolean).join(' \u00b7 ');
  }
  function attrs(device, form, extra) {
    var state = RP.stateOf(device);
    var cls = 'vb vb-' + form + (state === 'low' ? ' low' : '') + (state === 'asleep' ? ' asleep' : '') +
      (state === 'unknown' ? ' unk' : '') + (extra ? ' ' + extra : '');
    return ' type="button" class="' + cls + '" data-id="' + esc(device.id) + '" aria-label="' +
      esc(titleFor(device)) + '" title="' + esc(titleFor(device)) + '"';
  }

  function chip(device, skin, opts) {
    var p = rawPct(device);
    var underline = 12 + (p == null ? 0 : p * 0.14);
    var mark = RP.brandMark(device.brand, skin === 'void' ? 14 : 16);
    var watermark = '';
    if (skin === 'void' && opts && opts.watermark && global.typeMark) {
      watermark = '<span class="vb-wm" aria-hidden="true">' + global.typeMark(device.type, 22) + '</span>';
    }
    var rule = skin === 'aurora' ? '' :
      '<span class="vb-ul" style="width:' + underline.toFixed(0) + 'px"></span>';
    /* PORCELAIN prints the figure on its own ink rule (the design's .b-chip
       .bnw column): number and 1px line share one vertical stack, so the rule
       sits under the digits instead of stranded on the chip's bottom edge.
       VOID keeps the rule pinned to the edge as the dark chip's waterline. */
    if (skin === 'porcelain') {
      return '<button' + attrs(device, 'chip') + '>' +
        '<span class="vb-mark">' + mark + '</span>' +
        '<span class="vb-stack">' + numHtml(device) + rule + '</span>' +
        stateMark(device) +
        '</button>';
    }
    return '<button' + attrs(device, 'chip') + '>' + watermark +
      '<span class="vb-mark">' + mark + '</span>' +
      numHtml(device) +
      (skin === 'aurora' ? '' : stateMark(device)) +
      rule +
      '</button>';
  }

  function capsule(device, skin, opts) {
    var p = rawPct(device);
    return '<button' + attrs(device, 'cap') + '>' +
      '<span class="vb-fill" style="width:' + (p == null ? 0 : p) + '%"></span>' +
      '<span class="vb-mark">' + RP.brandMark(device.brand, 13) + '</span>' +
      numHtml(device) + stateMark(device) +
      '</button>';
  }

  /* ringStyle = "segmented" (the preference every preview and the taskbar read):
     three arcs with a clear 8 degree gap. The track is drawn arc by arc, not as
     one full circle, so the three pieces read as three on a light sheet; each
     arc then fills with its share of the reading. */
  function ringSegs(r, value, width, trackOpacity) {
    var circ = 2 * Math.PI * r;
    var span = circ / 3 - circ * 8 / 360;
    var out = '';
    for (var i = 0; i < 3; i += 1) {
      var frac = Math.max(0, Math.min(1, (value - i * 100 / 3) / (100 / 3)));
      var len = span * frac;
      /* Rotate each arc to its own start (12 o'clock + i*120 + half the gap)
         instead of shifting the dash pattern with dashoffset, so the fill always
         begins where its track begins. */
      var rot = 'rotate(' + (-90 + i * 120 + 4).toFixed(2) + ' 12 12)';
      out += '<circle cx="12" cy="12" r="' + r + '" fill="none" stroke="currentColor" stroke-opacity="' + trackOpacity +
        '" stroke-width="' + width + '" stroke-linecap="butt" stroke-dasharray="' + span.toFixed(1) + ' ' +
        (circ - span).toFixed(1) + '" transform="' + rot + '"/>';
      if (len > 0.2) {
        out += '<circle cx="12" cy="12" r="' + r + '" fill="none" stroke="currentColor" stroke-width="' + width +
          '" stroke-linecap="butt" stroke-dasharray="' + len.toFixed(1) + ' ' + (circ - len).toFixed(1) +
          '" transform="' + rot + '"/>';
      }
    }
    return out;
  }

  function ringSvg(device, skin) {
    var p = rawPct(device);
    var unknown = p == null;
    var value = unknown ? 0 : p;
    var segmented = pref('ringStyle') === 'segmented';
    var out = '<svg class="vb-rings" viewBox="0 0 24 24" aria-hidden="true" focusable="false">';
    var r = 9.1;
    var circ = 2 * Math.PI * r;
    var len = circ * value / 100;
    if (skin === 'porcelain') {
      out += '<circle cx="12" cy="12" r="11.1" fill="none" stroke="currentColor" stroke-opacity=".5" stroke-width=".55"/>';
      if (segmented) {
        out += ringSegs(8.4, value, '1.6', '.16');
      } else {
        out += '<circle cx="12" cy="12" r="8.4" fill="none" stroke="currentColor" stroke-opacity=".16" stroke-width="1"/>';
        if (!unknown) {
          out += '<circle cx="12" cy="12" r="8.4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"' +
            ' stroke-dasharray="' + (2 * Math.PI * 8.4 * value / 100).toFixed(1) + ' ' + (2 * Math.PI * 8.4).toFixed(1) +
            '" transform="rotate(-90 12 12)"/>';
        }
      }
      out += '</svg>';
      return out;
    }
    if (segmented) {
      out += ringSegs(r, value, skin === 'aurora' ? '1.7' : '2.6', skin === 'aurora' ? '.12' : '.16');
    } else {
      out += '<circle cx="12" cy="12" r="' + r + '" fill="none" stroke="currentColor" stroke-opacity="' +
        (skin === 'aurora' ? '.12' : '.16') + '" stroke-width="' + (skin === 'aurora' ? '2' : '2.6') + '"/>';
      if (!unknown) {
        out += '<circle cx="12" cy="12" r="' + r + '" fill="none" stroke="currentColor" stroke-width="' +
          (skin === 'aurora' ? '1.7' : '2.6') + '" stroke-linecap="round" stroke-dasharray="' + len.toFixed(1) + ' ' +
          circ.toFixed(1) + '" transform="rotate(-90 12 12)"/>';
      }
    }
    out += '</svg>';
    return out;
  }
  function ring(device, skin, opts) {
    return '<button' + attrs(device, 'ring') + '>' + ringSvg(device, skin) + numHtml(device) + '</button>';
  }

  function dialSvg(device, skin) {
    var count = 12;
    var start = -120;
    var sweep = 240;
    var center = 13;
    var out = '<svg class="vb-dials" viewBox="0 0 26 26" aria-hidden="true" focusable="false">';
    for (var i = 0; i < count; i += 1) {
      var angle = (start + sweep * i / count) * Math.PI / 180;
      /* The last tick closes the 100% end of the sweep, so it is a major tick
         too: without it the scale stops one step short of full. */
      var major = (i % 3 === 0) || (i === count - 1);
      var inner = major ? 8.2 : 9.5;
      var outer = skin === 'porcelain' ? 11.3 : 11.2;
      var x1 = (center + inner * Math.cos(angle)).toFixed(2);
      var y1 = (center + inner * Math.sin(angle)).toFixed(2);
      var x2 = (center + outer * Math.cos(angle)).toFixed(2);
      var y2 = (center + outer * Math.sin(angle)).toFixed(2);
      out += '<line x1="' + x1 + '" y1="' + y1 + '" x2="' + x2 + '" y2="' + y2 +
        '" stroke="currentColor" stroke-opacity="' + (major ? '.82' : (skin === 'aurora' ? '.34' : '.42')) +
        '" stroke-width="' + (major ? '1.3' : '.85') + '"/>';
    }
    out += '</svg>';
    return out;
  }
  function dial(device, skin, opts) {
    var p = rawPct(device);
    var angle = -120 + 240 * (p || 0) / 100;
    var needle = p == null ? '' : '<span class="vb-needle" style="transform:rotate(' + angle.toFixed(1) + 'deg)"></span>';
    return '<button' + attrs(device, 'dial') + '>' + dialSvg(device, skin) + needle + numHtml(device) + '</button>';
  }

  function item(device, form, skin, opts) {
    if (form === 'capsule') return capsule(device, skin, opts);
    if (form === 'ring') return ring(device, skin, opts);
    if (form === 'dial') return dial(device, skin, opts);
    return chip(device, skin, opts);
  }

  function slot(form, skin) {
    var table = {
      void: { chip: 46, capsule: 56, ring: 24, dial: 30 },
      aurora: { chip: 58, capsule: 64, ring: 26, dial: 30 },
      porcelain: { chip: 54, capsule: 58, ring: 26, dial: 30 }
    };
    return (table[skin] || table.void)[form] || 46;
  }

  /* Items only: the caller owns the container (the taskbar's #items, a
     settings preview band, a skin card). */
  function itemsHtml(devices, opts) {
    opts = opts || {};
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    var list = (devices || []).filter(function (device) { return device.chipShow !== false; });
    list = list.slice().sort(function (a, b) {
      if (!!a.pinned !== !!b.pinned) return a.pinned ? -1 : 1;
      return 0;
    });
    var max = opts.max == null ? list.length : Math.max(0, opts.max);
    var shown = list.slice(0, max);
    /* No "+N" overflow control: it had no destination, so a full band would show
       a button that ignored every click. A capped band simply draws the items
       that fit and the panel is the way to the rest. */
    var html = shown.map(function (device) { return item(device, form, skin, opts); }).join('');
    if (!list.length) {
      html = '<button type="button" class="vb vb-empty"' + (opts.open ? ' data-open="1"' : '') + '>' +
        esc(RP.t('noDevices')) + '</button>';
    }
    return html;
  }

  function container(devices, opts) {
    opts = opts || {};
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    var theme = opts.theme === 'light' ? 'light' : 'dark';
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var body = itemsHtml(devices, { form: form, skin: skin, max: opts.max, open: opts.open, watermark: opts.watermark });
    if (opts.passive) {
      // A preview sits inside a card that is itself the control; strip the
      // per-item buttons so no interactive element is nested in another.
      body = body.replace(/<button/g, '<span').replace(/<\/button>/g, '</span>').replace(/ type="button"/g, '');
    }
    return '<div class="vovband" data-skin="' + skin + '" data-theme="' + theme + '" data-form="' + form + '">' +
      body + '</div>';
  }

  /* How many items fit in a band of `width` CSS px. The real taskbar and every
     preview call this, so the preview cannot promise slots the band will not
     actually draw. Same numbers as the old taskbar-only helper. */
  function maxSlots(count, form, skin, width, side) {
    if (!count) return 0;
    var item = slot(form, skin);
    if (side === 'left' && form === 'chip') item -= 2;
    var available = Math.max(80, (width || 544) - 8);
    var limit = side === 'right' ? Math.min(3, count) : count;
    var gap = side === 'left' ? 3 : 8;
    for (var n = limit; n >= 1; n -= 1) {
      var total = 8 + n * item + Math.max(0, n - 1) * gap;
      if (total <= available) return n;
    }
    return 1;
  }

  global.VOVBand = {
    forms: FORMS,
    skins: SKINS,
    item: item,
    itemsHtml: itemsHtml,
    container: container,
    slot: slot,
    maxSlots: maxSlots,
    currentSkin: currentSkin,
    pctText: pctText
  };
})(window);
