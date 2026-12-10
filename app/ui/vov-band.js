/* ==========================================================================
   VOV · taskbar band renderer, one source for the real band and every preview.

   The band is the one surface where the three skins must not look alike:
   VOID is a dark instrument chip, AURORA is a light glass reading with a
   hairline arc, PORCELAIN is a printed ledger line with serif figures. The
   structure (brand mark + number, four forms) stays the same so the forms and
   the click map keep working; the drawing language changes with data-skin.

   Markup contract: every item is a <button class="vb vb-<form>">, the wrapper is
   .vovband[data-skin][data-theme]. Styles live in vov-band.css.

   Fitting contract: VOVBand.fit(devices, { form, skin, width, side }) is the one
   rule that decides how many items fit a band of "width" CSS px. The real
   taskbar and every settings preview call it with their own width, so neither
   can promise a slot the other will not draw, and neither reads a window global.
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

  /* The ghost of the device outline behind the figure: the brand mark says who
     the device is, the ghost says what kind of device it is. It is skipped
     entirely when type-marks.js was not loaded (the AURORA/PORCELAIN settings
     pages, any preview without the glyph sheet), so a missing glyph leaves no
     empty box and no console error. Size belongs to the skin: VOID draws the
     widest ghost, AURORA a finer one, PORCELAIN a smaller print; position and
     opacity are the --vb-wm-top / --vb-wm-left / --vb-wm-opacity custom
     properties in vov-band.css. */
  function watermark(device, skin) {
    if (!global.typeMark) return '';
    var size = skin === 'void' ? 22 : (skin === 'aurora' ? 18 : 20);
    return '<span class="vb-wm" aria-hidden="true">' + global.typeMark(device.type, size) + '</span>';
  }

  function chip(device, skin, opts) {
    var p = rawPct(device);
    var underline = 12 + (p == null ? 0 : p * 0.14);
    var mark = RP.brandMark(device.brand, skin === 'void' ? 14 : 16);
    var ghost = opts && opts.watermark ? watermark(device, skin) : '';
    var rule = skin === 'aurora' ? '' :
      '<span class="vb-ul" style="width:' + underline.toFixed(0) + 'px"></span>';
    /* PORCELAIN prints the figure on its own ink rule (the design's .b-chip
       .bnw column): number and 1px line share one vertical stack, so the rule
       sits under the digits instead of stranded on the chip's bottom edge.
       VOID keeps the rule pinned to the edge as the dark chip's waterline. */
    if (skin === 'porcelain') {
      return '<button' + attrs(device, 'chip') + '>' + ghost +
        '<span class="vb-mark">' + mark + '</span>' +
        '<span class="vb-stack">' + numHtml(device) + rule + '</span>' +
        stateMark(device) +
        '</button>';
    }
    return '<button' + attrs(device, 'chip') + '>' + ghost +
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

  /* ---------------- width model ----------------
     One table decides who fits where, for the real band and every preview.
     slot = the width an item of that form/skin occupies in a row, measured
     against vov-band.css in the app's own WebView (1:1, no zoom):

       skin        chip  capsule  ring  dial
       void         46     56      24    30   (all four fixed in CSS)
       aurora       62     64      26    30   (chip content sized: 48 - 61.5)
       porcelain    68     58      26    30   (chip fixed: --vb-chip-w = 68px)

     PORCELAIN's chip is a fixed plate now (width: var(--vb-chip-w) in
     vov-band.css), so 68 is its exact width, not a worst case: three of them
     plus two 4px gaps are 212px, exactly what the 220px right-hand strip has
     after its own padding, and a row of them never changes width as the
     readings do. The chip's inner spacing was tuned so the widest reading
     (100% + charging bolt) still sits inside 68px with the state mark 3px clear
     of the figure - see the comment on .vb-chip in vov-band.css.

     AURORA is the one chip left that grows with its digits, so its slot carries
     the widest case ("100%" plus a state mark): a fitted row can never clip its
     last chip, and a row of short readings just leaves a few unused px at the
     end of the strip. The old table under-counted aurora (58) and porcelain
     (54), which is how a 100% chip ended up cut off.

     GAP is the column gap from vov-band.css, except that taskbar.css packs the
     left-aligned band at 3px whatever the skin. Previews receive the same
     number through fit(), so the two cannot drift apart.
     BAND_PAD is the .band padding (4px + 4px, border-box) in taskbar.css. */
  var SLOT = {
    void: { chip: 46, capsule: 56, ring: 24, dial: 30 },
    aurora: { chip: 62, capsule: 64, ring: 26, dial: 30 },
    porcelain: { chip: 68, capsule: 58, ring: 26, dial: 30 }
  };
  /* PORCELAIN packs at 3px on both sides: with 68px chips that is 210px for
     three in the 220px right strip, leaving 2px of real margin instead of the
     0px an exactly-full row has (the caller's width comes from a DPI division
     and can land a fraction under 220, which would drop the whole strip to two
     chips even though nothing would be clipped). */
  var GAP = { void: 3, aurora: 6, porcelain: 3 };
  var BAND_PAD = 8;
  /* Half a pixel of slack, the same tolerance taskbar.js uses when it re-measures
     the drawn row. A porcelain row is exactly the band's content box (3 x 68 +
     2 x 4 = 212px), and the host reports the band as outer size / scale factor,
     which can land a fraction under the 220px it was asked for: without the slack
     such a machine would drop to two chips for a tenth of a pixel. Every chip
     carries at least 3px of padding, so borrowing this much can only shave
     padding, never ink. */
  var FIT_EPSILON = 0.5;

  function slot(form, skin) {
    var row = SLOT[skin] || SLOT.void;
    return row[form] || SLOT.void[form] || 46;
  }
  function gapFor(skin, side) {
    return side === 'left' ? 3 : (GAP[skin] || 3);
  }

  /* How many items fit a band of "width" CSS px. Pure: the same arguments give
     the same answer everywhere, and it reads no window state — the caller owns
     the width. side "right" keeps the short right-hand strip capped at 3. */
  function slotLimit(count, form, skin, width, side) {
    if (!count) return 0;
    var item = slot(form, skin);
    var gap = gapFor(skin, side === 'right' ? 'right' : 'left');
    var px = Number(width);
    var room = Math.max(0, (isFinite(px) && px > 0 ? px : 544) - BAND_PAD);
    var limit = side === 'right' ? Math.min(3, count) : count;
    for (var n = limit; n >= 1; n -= 1) {
      if (n * item + (n - 1) * gap <= room + FIT_EPSILON) return n;
    }
    // A band narrower than one slot still draws one item (the band clips to its
    // own window); drawing nothing would read as "no devices connected".
    return 1;
  }

  function visibleList(devices) {
    return (devices || []).filter(function (device) {
      return device && device.chipShow !== false;
    });
  }

  /* Items only, no width fitting: draws the first opts.max devices. Kept for a
     caller that owns its container and its own frame (the skin chooser cards).
     Anything that depends on the band width must go through fit(). */
  function itemsHtml(devices, opts) {
    opts = opts || {};
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    // Snapshot order, which is the panel's drag order. Pinning still decides the
    // slot cap and the panel's "desktop" tab, but it no longer moves a device in
    // the band: the user asked for the order they arranged in the panel.
    var list = visibleList(devices);
    var max = opts.max == null ? list.length : Math.max(0, opts.max);
    var shown = list.slice(0, max);
    // A caller that asked for zero items gets nothing, not the "no devices"
    // line: there are devices, they were just not requested.
    if (!shown.length && list.length) return '';
    return renderItems(shown, form, skin, opts);
  }

  /* Body markup for a concrete list. No "+N" overflow control: it had no
     destination, so a full band would show a button that ignored every click.
     A capped band draws the items that fit and the panel is the way to the rest. */
  function renderItems(list, form, skin, opts) {
    var html = list.map(function (device) { return item(device, form, skin, opts); }).join('');
    if (!list.length) {
      html = '<button type="button" class="vb vb-empty"' + (opts.open ? ' data-open="1"' : '') + '>' +
        esc(RP.t('noDevices')) + '</button>';
    }
    if (opts.passive) {
      // A preview sits inside a card that is itself the control; strip the
      // per-item buttons so no interactive element is nested in another.
      html = html.replace(/<button/g, '<span').replace(/<\/button>/g, '</span>').replace(/ type="button"/g, '');
    }
    return html;
  }

  /* A decorative miniature drawn 1:1 inside a host's own frame (the skin chooser
     cards). It keeps the host stylesheet's gap and takes no width decision:
     use fit() for anything that has to match the real band. */
  function container(devices, opts) {
    opts = opts || {};
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    var theme = opts.theme === 'light' ? 'light' : 'dark';
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var body = itemsHtml(devices, {
      form: form, skin: skin, max: opts.max, open: opts.open, watermark: opts.watermark, passive: opts.passive
    });
    return '<div class="vovband" data-skin="' + skin + '" data-theme="' + theme + '" data-form="' + form + '">' +
      body + '</div>';
  }

  /* THE fitting rule. Everything that draws into a band of a known width calls
     this and inserts the result, so the real taskbar and every settings preview
     cannot disagree about how many devices are shown:
       html   the whole .vovband root, ready to insert (inline gap = gap)
       items  inner markup, for a caller that keeps its own wrapper
       count  how many devices are drawn
       max    the slot limit the width allows (>= count when devices run out)
       gap    column gap in CSS px the markup actually uses
       slot   px reserved per item, room  px available after the band padding
     width is CSS px, side is 'left' | 'right'. Nothing here reads the window:
     the caller passes its own width (the taskbar: Rust band metrics; a preview:
     RP.taskbarMetrics().bandWidth), which is why the two finally agree. */
  function fit(devices, opts) {
    opts = opts || {};
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    var side = opts.side === 'right' ? 'right' : 'left';
    var theme = opts.theme === 'light' ? 'light' : 'dark';
    var px = Number(opts.width);
    var width = isFinite(px) && px > 0 ? px : 544;
    var gap = gapFor(skin, side);
    var room = Math.max(0, width - BAND_PAD);
    var list = visibleList(devices);
    var limit = slotLimit(list.length, form, skin, width, side);
    // A caller may ask for a lower cap (the band's measured safety pass, the
    // two-device skin cards); it can only lower the count, never raise it.
    if (opts.max != null) limit = Math.min(limit, Math.max(0, opts.max));
    var count = Math.min(limit, list.length);
    var items = renderItems(list.slice(0, count), form, skin, opts);
    return {
      html: '<div class="vovband" data-skin="' + skin + '" data-theme="' + theme + '" data-form="' + form +
        '" style="gap:' + gap + 'px">' + items + '</div>',
      items: items,
      count: count,
      max: limit,
      gap: gap,
      slot: slot(form, skin),
      room: room,
      form: form,
      skin: skin,
      side: side
    };
  }

  /* How many items fit in a band of `width` CSS px. The real taskbar and every
     preview call this, so the preview cannot promise slots the band will not
     actually draw. Now a thin alias of slotLimit, so an un-migrated caller
     and fit() cannot disagree; new code calls fit(). */
  function maxSlots(count, form, skin, width, side) {
    return slotLimit(count, FORMS.indexOf(form) >= 0 ? form : 'chip',
      SKINS.indexOf(skin) >= 0 ? skin : currentSkin(), width, side);
  }

  global.VOVBand = {
    forms: FORMS,
    skins: SKINS,
    item: item,
    itemsHtml: itemsHtml,
    container: container,
    fit: fit,
    slot: slot,
    gap: gapFor,
    maxSlots: maxSlots,
    currentSkin: currentSkin,
    pctText: pctText
  };
})(window);
