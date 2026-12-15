/* ==========================================================================
   VOV · taskbar band renderer, one source for the real band and every preview.

   Three skins, three instruments, one contract. What changes with data-skin is
   the object, not the paint:
     VOID      an ink plate: mono figure, a straight level gauge cut into the
               plate, no light anywhere.
     AURORA    a glass pill: light figure, the level as one continuous arc under
               it, a soft (never neon) halo.
     PORCELAIN a paper label: serif figure, a printed rule under the digits, no
               glow, square corners.

   Markup contract: every item is a <span class="vb vb-<form>"> carrying
     data-id        the device the Rust hit map must resolve a click to
     data-level     low | mid | high, the three-tone scale each skin colours
     --vb-frac      0..1 reading, the one number every gauge is drawn from
   the wrapper is .vovband[data-skin][data-theme][data-form]; styles live in
   vov-band.css. The six-state power mark (charging / full / plugged / draining
   / low / unknown) is drawn for every skin and every form; the words come from
   stateLabel, the band only shows the mark.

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
  /* null / "" / undefined are "no reading", not zero: Number(null) is 0, and a
     gauge drawn at 0% for an unknown device is exactly the 0% lie the product
     bans. Every gauge below reads this, so they can never show a reading that
     isn't there. */
  function rawPct(device) {
    var raw = device ? device.battery : null;
    if (raw == null || raw === '') return null;
    var value = Number(raw);
    if (!isFinite(value)) return null;
    return Math.max(0, Math.min(100, value));
  }
  function fracOf(device) {
    if (wired(device)) return 1;
    var value = rawPct(device);
    return value == null ? 0 : value / 100;
  }
  function wired(device) {
    try { return RP.stateOf(device) === 'wired'; } catch (error) { return false; }
  }

  /* The three-tone scale. One definition for every skin and every form: a chip,
     a ring and a dial cannot disagree about what "low" is. Unknown ("—") has no
     level at all, so it never borrows the low colour and never reads as 0%. */
  function levelOf(device) {
    var value = rawPct(device);
    if (value == null) return '';
    if (value <= 20) return 'low';
    if (value < 50) return 'mid';
    return 'high';
  }
  function pctText(device) {
    if (wired(device)) return '\u221e';
    var value = RP.fmtPct(device);
    return value === '\u2014' ? '\u2014' : value + '%';
  }
  function stateText(device) {
    /* stateLabel 是 Rust 给的完整文案：普通状态就是状态词，长时间无应答时
       带「N 分钟前读数」。悬停标签要的就是这一份，不要自己拿 stateKey 再
       翻译一遍——那样会把分钟数丢掉（设置页刚踩过同一个坑）。 */
    if (device && device.stateLabel) return device.stateLabel;
    try { return RP.t(RP.stateKey(device)); } catch (error) { return ''; }
  }
  /* The waiting state: VOV has seen this device answer and then fall silent, so
     the last percentage is a memory, not a reading. Every surface replaces the
     digits with the same three-dot signal rather than painting a stale number. */
  function connecting(device) {
    try { return RP.stateOf(device) === 'connecting'; } catch (error) { return false; }
  }
  function waitDots() {
    return '<span class="vb-num vb-wait" aria-hidden="true"><i></i><i></i><i></i></span>';
  }
  function lastText(device) {
    var value = RP.fmtPct(device);
    if (value === '\u2014') return '';
    try { return RP.t('lastPct', { n: value }); } catch (error) { return ''; }
  }
  /* compact = the gauge forms (ring, dial). A 24px ring already draws the scale
     around the figure, so the unit glyph would only crowd the ticks; the number
     stays the panel's number and the unit is in the tooltip and the aria label. */
  function numHtml(device, compact) {
    if (connecting(device)) return waitDots();
    if (wired(device)) return '<span class="vb-num vb-inf" aria-hidden="true">\u221e</span>';
    var value = RP.fmtPct(device);
    if (value === '\u2014') return '<span class="vb-num">\u2014</span>';
    return '<span class="vb-num">' + value + (compact ? '' : '<u>%</u>') + '</span>';
  }
  function boltSvg() {
    return '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false"><path d="M13.4 2 5 13.2h4.9L8.6 22 19 10.4h-5.2L13.4 2Z"/></svg>';
  }
  function stateMark(device) {
    var state = RP.stateOf(device);
    if (state === 'charging') return '<span class="vb-bolt" aria-hidden="true">' + boltSvg() + '</span>';
    if (state === 'full') return '<span class="vb-ok" aria-hidden="true">\u2713</span>';
    // "asleep" is carried by the muted figure, the dimmed trim and one dark lamp
    // in the plate's own corner (vov-band.css, .vb.asleep::before) - not by a
    // mark after the number: the old trailing middle dot read as punctuation.
    if (state === 'unknown') return '<span class="vb-q" aria-hidden="true">?</span>';
    return '';
  }
  function titleFor(device) {
    if (wired(device)) return [RP.nameOf(device), stateText(device)].filter(Boolean).join(' \u00b7 ');
    if (connecting(device)) {
      // No current percentage: say what is happening and, if there is one, what
      // the last real reading was. An em dash would read as "no reading ever".
      var wait = [RP.nameOf(device), stateText(device), lastText(device)];
      return wait.filter(Boolean).join(' \u00b7 ');
    }
    var parts = [RP.nameOf(device), pctText(device), stateText(device)];
    var remaining = RP.remainText(device);
    if (remaining) parts.push(remaining);
    return parts.filter(Boolean).join(' \u00b7 ');
  }
  function attrs(device, form, extra) {
    var state = RP.stateOf(device);
    var level = levelOf(device);
    var cls = 'vb vb-' + form + (state === 'low' ? ' low' : '') + (state === 'asleep' ? ' asleep' : '') +
      (state === 'connecting' ? ' connecting' : '') +
      (state === 'unknown' ? ' unk' : '') +
      (state === 'unlinked' ? ' unlinked' : '') + (state === 'wired' ? ' wired' : '') + (extra ? ' ' + extra : '');
    return ' class="' + cls + '"' + (level ? ' data-level="' + level + '"' : '') +
      ' data-id="' + esc(device.id) + '" style="--vb-frac:' + fracOf(device).toFixed(4) + '"' +
      // No native title: a title= attribute makes WebView2 open its own tooltip
      // window, and inside the hosted band that window can outlive the hover
      // (Explorer owns hit-testing, so the page may never see the mouse leave).
      // The aria-label keeps the text for screen readers and the click map; the
      // hover label is the Rust tooltip window, one source for all three skins.
      ' aria-label="' + esc(titleFor(device)) + '"';
  }

  /* The ghost of the device outline: the brand mark says who the device is, the
     ghost says what kind of device it is. Skipped entirely when type-marks.js
     was not loaded (any preview without the glyph sheet), so a missing glyph
     leaves no empty box and no console error. Chip form only, always 17% ink —
     the concentration is the user's. At 22px the plate has no empty field, so
     the ghost sits at the right end (--vb-wm-right / --vb-wm-top in
     vov-band.css): a solid figure over a faint outline still reads, while a
     logo and an outline at the same size cross each other into a smudge. */
  function watermark(device, skin) {
    if (!global.typeMark) return '';
    var size = skin === 'aurora' ? 20 : 21;
    return '<span class="vb-wm" aria-hidden="true">' + global.typeMark(device.type, size) + '</span>';
  }

  /* ---------------- the reading, drawn four ways ----------------
     One fill language per skin: a straight gauge cut into the plate (VOID), one
     continuous arc under the figure (AURORA), a printed rule under the digits
     (PORCELAIN). All of them read --vb-frac and the level colour, so the three
     skins show the same reading with the same scale. */

  function gauge(device) {
    if (connecting(device)) {
      // No fill to draw: the plate cuts a travelling dashed rule instead, which
      // reads as "a signal being acquired" rather than as a level.
      return '<span class="vb-gauge vb-wait" aria-hidden="true"><i></i></span>';
    }
    var dash = (fracOf(device) * 100).toFixed(1);
    return '<span class="vb-gauge" aria-hidden="true"><i style="width:' + dash + '%"></i></span>';
  }
  function arcRule() {
    /* No width here: the printed rule sizes itself from --vb-frac as a share of
       the figure's own column (vov-band.css), so it can never outgrow the
       digits it underlines. */
    return '<span class="vb-rule"></span>';
  }

  /* AURORA: one path, pathLength="100", so the dash is percent and no
     circumference constant can drift from the drawn radius. non-scaling-stroke
     keeps the hairline 1px while the box stretches. */
  var ARC_PATH = 'M2 5.7C24 1.2 76 1.2 98 5.7';
  function arcSvg(device) {
    if (connecting(device)) {
      return '<svg class="vb-arcs vb-wait" viewBox="0 0 100 7" preserveAspectRatio="none" aria-hidden="true" focusable="false">' +
        '<path class="vb-arc-track" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1"' +
        ' vector-effect="non-scaling-stroke"/>' +
        '<path class="vb-arc-wait" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1"' +
        ' vector-effect="non-scaling-stroke"/></svg>';
    }
    var dash = (fracOf(device) * 100).toFixed(1);
    return '<svg class="vb-arcs" viewBox="0 0 100 7" preserveAspectRatio="none" aria-hidden="true" focusable="false">' +
      '<path class="vb-arc-track" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1"' +
      ' vector-effect="non-scaling-stroke"/>' +
      '<path class="vb-arc-fill" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1"' +
      ' vector-effect="non-scaling-stroke" stroke-dasharray="' + dash + ' 100"/></svg>';
  }

  function plugSvg() {
    return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M9 3v5M15 3v5M7 8h10v4a5 5 0 0 1-5 5 5 5 0 0 1-5-5V8ZM12 17v4"/></svg>';
  }
  function plugBadge(corner) {
    return '<span class="vb-plug' + (corner ? ' vb-plug-corner' : '') + '" aria-hidden="true">' + plugSvg() + '</span>';
  }
  /* Wired-only chip (approved 0.11.7): the same plate, with ∞ in the figure
     slot, a 9px plug badge on the mark and a full power rail. The same tokens
     follow dark/light taskbars. */
  function wiredChip(device, skin, opts) {
    var ghost = opts && opts.watermark ? watermark(device, skin) : '';
    var mark = '<span class="vb-mark">' + RP.brandMark(device.brand, skin === 'aurora' ? 16 : 15) +
      plugBadge(false) + '</span>';
    var num = '<span class="vb-num vb-inf" aria-hidden="true">\u221e</span>';
    var head = '<span' + attrs(device, 'chip') + '>';
    if (skin === 'porcelain') {
      return head + ghost + mark + '<span class="vb-stack">' + num + '<span class="vb-rule"></span></span></span>';
    }
    if (skin === 'aurora') {
      return head + ghost + mark + num +
        '<svg class="vb-arcs" viewBox="0 0 100 7" preserveAspectRatio="none" aria-hidden="true" focusable="false">' +
        '<path class="vb-arc-track" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1" vector-effect="non-scaling-stroke"/>' +
        '<path class="vb-arc-fill" d="' + ARC_PATH + '" pathLength="100" fill="none" stroke-width="1" vector-effect="non-scaling-stroke" stroke-dasharray="100 100"/></svg></span>';
    }
    return head + ghost + mark + num + '<span class="vb-gauge vb-power" aria-hidden="true"><i></i></span></span>';
  }

  function chip(device, skin, opts) {
    if (wired(device)) return wiredChip(device, skin, opts);
    var ghost = opts && opts.watermark ? watermark(device, skin) : '';
    var mark = '<span class="vb-mark">' + RP.brandMark(device.brand, skin === 'aurora' ? 16 : 15) + '</span>';
    if (skin === 'porcelain') {
      /* The figure and its rule are one vertical stack (a printed column), so
         the ink line sits 1-2px under the digits instead of on the plate edge. */
      return '<span' + attrs(device, 'chip') + '>' + ghost + mark +
        '<span class="vb-stack">' + numHtml(device) + arcRule() + '</span>' +
        stateMark(device) + '</span>';
    }
    if (skin === 'aurora') {
      return '<span' + attrs(device, 'chip') + '>' + ghost + mark +
        numHtml(device) + stateMark(device) + arcSvg(device) + '</span>';
    }
    return '<span' + attrs(device, 'chip') + '>' + ghost + mark +
      numHtml(device) + stateMark(device) + gauge(device) + '</span>';
  }

  /* Capsule: the pill the design draws (design/rebuilt 01 .bcaps, 02 .bcap,
     09 .b-caps), not a plate with a rule under it. Brand mark, figure, state
     mark, then a short level track at the end of the pill — a capsule has no
     floor to cut, so its level is a bar in the line instead of a gauge under
     it. The pill's ground is its own outline only in VOID and PORCELAIN;
     AURORA keeps the glass ground its reference draws. */
  function capsule(device, skin) {
    var waiting = connecting(device);
    var isWired = wired(device);
    var width = waiting ? '100' : (fracOf(device) * 100).toFixed(1);
    var bar = '<span class="vb-capbar' + (waiting ? ' vb-wait' : '') + '" aria-hidden="true">' +
      '<i style="width:' + width + '%"></i></span>';
    /* The three references disagree about the figure, and that is the point:
       .bcap (AURORA) keeps the tiny % superscript, .bcaps (VOID) and .b-caps
       (PORCELAIN) print the bare number. The mark is 13 / 15 / 14 in the same
       three files, so the pill keeps the skin's own scale instead of one size
       for all. PORCELAIN also carries its own level language into the pill: the
       printed rule under the digits (the chip's .vb-rule, which grows with the
       reading) instead of a bar after the number — a printed label has an
       underline, not a gauge. */
    var mark = skin === 'aurora' ? 17 : (skin === 'porcelain' ? 16 : 15);
    var markHtml = '<span class="vb-mark">' + RP.brandMark(device.brand, mark) + (isWired ? plugBadge(false) : '') + '</span>';
    var st = isWired ? '' : stateMark(device);
    var figure = skin === 'aurora' ? numHtml(device) : numHtml(device, true);
    if (skin === 'porcelain') {
      return '<span' + attrs(device, 'cap') + '>' +
        markHtml + '<span class="vb-stack">' + figure + arcRule() + '</span>' + st + '</span>';
    }
    return '<span' + attrs(device, 'cap') + '>' +
      markHtml + figure + st + bar + '</span>';
  }

  /* ---------------- ring geometry ----------------
     VOID draws a scale of twelve ticks, AURORA one continuous arc plus its own
     halo, PORCELAIN a hairline register circle around a fine arc. Colours live
     in CSS (the track/fill/halo classes); only geometry is here. ringStyle
     ("segmented") groups the scale into three arcs in all three skins, so the
     preference is never a dead control. */
  function tickRing(frac, segmented) {
    var out = '';
    for (var i = 0; i < 12; i += 1) {
      /* "Segmented" is the same three-arc grouping the other two skins draw:
         four ticks 24 degrees apart, then a visible gap before the next group.
         The lit rule stays sequential, so a group fills before the next starts
         exactly like the arcs do. */
      var group = segmented ? Math.floor(i / 4) : 0;
      var index = segmented ? i % 4 : i;
      var deg = segmented ? (-90 + group * 120 + 6 + index * 24) : (-90 + i * 30);
      var angle = deg * Math.PI / 180;
      var lit = (i + 1) / 12 <= frac + 0.02;
      out += '<line class="vb-tick' + (lit ? ' on' : '') + '" x1="' + (14 + 10.85 * Math.cos(angle)).toFixed(2) +
        '" y1="' + (14 + 10.85 * Math.sin(angle)).toFixed(2) + '" x2="' + (14 + 12.72 * Math.cos(angle)).toFixed(2) +
        '" y2="' + (14 + 12.72 * Math.sin(angle)).toFixed(2) + '"/>';
    }
    return out;
  }
  function segArcs(frac, r, width, center) {
    var circ = 2 * Math.PI * r;
    var span = circ / 3 - circ * 8 / 360;
    var out = '';
    for (var i = 0; i < 3; i += 1) {
      var part = Math.max(0, Math.min(1, (frac * 100 - i * 100 / 3) / (100 / 3)));
      /* Rotate each arc to its own start (12 o'clock + i*120 + half the gap)
         instead of shifting the dash pattern with dashoffset, so the fill always
         begins where its track begins. */
      var rot = 'rotate(' + (-90 + i * 120 + 4).toFixed(2) + ' ' + center + ' ' + center + ')';
      out += '<circle class="vb-arc-track" cx="' + center + '" cy="' + center + '" r="' + r + '" fill="none" stroke-width="' + width +
        '" stroke-dasharray="' + span.toFixed(1) + ' ' + (circ - span).toFixed(1) + '" transform="' + rot + '"/>';
      if (part > 0.004) {
        out += '<circle class="vb-arc-fill" cx="' + center + '" cy="' + center + '" r="' + r + '" fill="none" stroke-width="' + width +
          '" stroke-dasharray="' + (span * part).toFixed(1) + ' ' + (circ - span * part).toFixed(1) +
          '" transform="' + rot + '"/>';
      }
    }
    return out;
  }
  function radialArc(frac, r, width, cls, cap, center) {
    var circ = 2 * Math.PI * r;
    var len = circ * frac;
    if (len < 0.2) return '';
    return '<circle class="' + cls + '" cx="' + center + '" cy="' + center + '" r="' + r + '" fill="none" stroke-width="' + width +
      '" stroke-linecap="' + (cap || 'round') + '" stroke-dasharray="' + len.toFixed(2) + ' ' + circ.toFixed(2) +
      '" transform="rotate(-90 ' + center + ' ' + center + ')"/>';
  }
  /* The waiting ring: a short arc orbits a muted scale. It is the same signal as
     the chip's three dots (a link being acquired) in each skin's own line weight:
     VOID square-cut, AURORA round with its halo habit, PORCELAIN hairline. */
  function waitRingSvg(skin) {
    var radius = skin === 'aurora' ? 10.62 : skin === 'porcelain' ? 9.8 : 11.2;
    var width = skin === 'aurora' ? 1.73 : skin === 'porcelain' ? 1.19 : 1.4;
    var out = '<svg class="vb-rings vb-wait" viewBox="0 0 28 28" aria-hidden="true" focusable="false">';
    if (skin === 'porcelain') {
      out += '<circle class="vb-arc-outline" cx="14" cy="14" r="12.95" fill="none" stroke-width=".59"/>';
    }
    out += '<circle class="vb-arc-track" cx="14" cy="14" r="' + radius + '" fill="none" stroke-width="' + width + '"/>';
    out += '<g class="vb-wait-spin"><circle class="vb-arc-wait" cx="14" cy="14" r="' + radius +
      '" fill="none" stroke-width="' + (width + 0.76).toFixed(2) + '" stroke-linecap="' +
      (skin === 'void' ? 'butt' : 'round') + '" stroke-dasharray="7 14"/></g>';
    return out + '</svg>';
  }
  function ringSvg(device, skin) {
    if (connecting(device)) return waitRingSvg(skin);
    var frac = fracOf(device);
    var segmented = pref('ringStyle') === 'segmented';
    var out = '<svg class="vb-rings" viewBox="0 0 28 28" aria-hidden="true" focusable="false">';
    if (skin === 'void') {
      return out + tickRing(frac, segmented) + '</svg>';
    }
    if (skin === 'aurora') {
      if (segmented) {
        out += segArcs(frac, 10.38, 1.73, 14);
      } else {
        out += '<circle class="vb-arc-track" cx="14" cy="14" r="10.62" fill="none" stroke-width="1.73"/>';
        out += radialArc(frac, 10.62, 4.1, 'vb-arc-halo', 'round', 14);
        out += radialArc(frac, 10.62, 1.73, 'vb-arc-fill', 'round', 14);
      }
      return out + '</svg>';
    }
    out += '<circle class="vb-arc-outline" cx="14" cy="14" r="12.95" fill="none" stroke-width=".59"/>';
    if (segmented) {
      out += segArcs(frac, 9.8, 1.51, 14);
    } else {
      out += '<circle class="vb-arc-track" cx="14" cy="14" r="9.8" fill="none" stroke-width="1.19"/>';
      out += radialArc(frac, 9.8, 1.62, 'vb-arc-fill', 'round', 14);
    }
    return out + '</svg>';
  }
  function ring(device, skin) {
    return '<span' + attrs(device, 'ring') + '>' + ringSvg(device, skin) + numHtml(device, true) +
      (wired(device) ? plugBadge(true) : '') + '</span>';
  }

  /* ---------------- dial geometry ----------------
     A 240-degree scale with a pointer. VOID keeps a bare scale and a square
     pointer, AURORA adds the continuous trail a glass instrument would hold,
     PORCELAIN a hairline register circle outside the ticks. */
  function waitDialSvg(skin) {
    var count = 12;
    var start = 150;
    var sweep = 240;
    var center = 15;
    var out = '<svg class="vb-dials vb-wait" viewBox="0 0 30 30" aria-hidden="true" focusable="false">';
    if (skin === 'porcelain') {
      out += '<circle class="vb-arc-outline" cx="15" cy="15" r="13.95" fill="none" stroke-width=".54"/>';
    }
    for (var i = 0; i < count; i += 1) {
      var angle = (start + sweep * i / count) * Math.PI / 180;
      var major = (i % 3 === 0) || (i === count - 1);
      var inner = major ? 9.7 : 11.1;
      var outer = skin === 'porcelain' ? 13.15 : 12.9;
      out += '<line class="vb-tick" x1="' + (center + inner * Math.cos(angle)).toFixed(2) +
        '" y1="' + (center + inner * Math.sin(angle)).toFixed(2) + '" x2="' +
        (center + outer * Math.cos(angle)).toFixed(2) + '" y2="' +
        (center + outer * Math.sin(angle)).toFixed(2) + '"/>';
    }
    out += '<g class="vb-wait-spin"><circle class="vb-arc-wait" cx="15" cy="15" r="8.3" fill="none" ' +
      'stroke-width="1.6" stroke-linecap="' + (skin === 'void' ? 'butt' : 'round') +
      '" stroke-dasharray="8 14"/></g>';
    return out + '</svg>';
  }
  function dialSvg(device, skin) {
    if (connecting(device)) return waitDialSvg(skin);
    /* Start at 150 degrees and sweep clockwise to 390 (= 30): the scale opens
       at the bottom, which is where the figure sits, instead of opening on the
       left the way the old -120..120 sweep did. */
    var count = 12;
    var start = 150;
    var sweep = 240;
    var center = 15;
    var frac = fracOf(device);
    var out = '<svg class="vb-dials" viewBox="0 0 30 30" aria-hidden="true" focusable="false">';
    if (skin === 'aurora') {
      /* The trail is the same continuous-arc language as the chip, drawn on the
         tick radius so it sits just inside the scale. */
      var circ = 2 * Math.PI * 10.85;
      var len = circ * frac * (240 / 360);
      if (len > 0.2) {
        out += '<circle class="vb-dial-trail" cx="15" cy="15" r="10.85" fill="none" stroke-width="2.4"' +
          ' stroke-linecap="round" stroke-dasharray="' + len.toFixed(2) + ' ' + circ.toFixed(2) +
          '" transform="rotate(150 15 15)"/>';
      }
    }
    if (skin === 'porcelain') {
      out += '<circle class="vb-arc-outline" cx="15" cy="15" r="13.95" fill="none" stroke-width=".54"/>';
    }
    for (var i = 0; i < count; i += 1) {
      var angle = (start + sweep * i / count) * Math.PI / 180;
      /* The last tick closes the 100% end of the sweep, so it is a major tick
         too: without it the scale stops one step short of full. */
      var major = (i % 3 === 0) || (i === count - 1);
      var inner = major ? 9.7 : 11.1;
      var outer = skin === 'porcelain' ? 13.15 : 12.9;
      out += '<line class="vb-tick' + (major ? ' major' : '') + '" x1="' +
        (center + inner * Math.cos(angle)).toFixed(2) + '" y1="' + (center + inner * Math.sin(angle)).toFixed(2) +
        '" x2="' + (center + outer * Math.cos(angle)).toFixed(2) + '" y2="' +
        (center + outer * Math.sin(angle)).toFixed(2) + '"/>';
    }
    out += '</svg>';
    return out;
  }
  function dial(device, skin) {
    var frac = fracOf(device);
    /* CSS rotate(0) points up; the scale starts at 150 degrees from 3 o'clock,
       which is rotate(240) for a pointer. */
    var angle = 240 + 240 * frac;
    var needle = ((rawPct(device) == null && !wired(device)) || connecting(device)) ? '' :
      '<span class="vb-needle" style="transform:rotate(' + angle.toFixed(1) + 'deg)"></span>';
    return '<span' + attrs(device, 'dial') + '>' + dialSvg(device, skin) + needle + numHtml(device, true) +
      (wired(device) ? plugBadge(true) : '') + '</span>';
  }

  function item(device, form, skin, opts) {
    if (form === 'capsule') return capsule(device, skin, opts);
    if (form === 'ring') return ring(device, skin, opts);
    if (form === 'dial') return dial(device, skin, opts);
    return chip(device, skin, opts);
  }

  /* ---------------- width model ----------------
     One table decides who fits where, for the real band and every preview.
     slot = the width one item of that form/skin occupies in a row, taken from
     the fixed box each form declares in vov-band.css (1:1, no zoom):

       skin        chip  capsule  ring  dial
       void         74     92      28    30
       aurora       78    112      28    30
       porcelain    78     88      28    30

     Chip and capsule are fixed plates, not content-sized: a row of them never
     changes width as the readings do, so the hit rectangles reported to Rust
     never move under a hover either. Each plate is a computed budget: padding
     + the brand mark + a gap + the widest figure ("100%" plus a 6-state mark,
     measured in the app's own WebView at 2x) + the state mark + the skin's own
     padding. The numbers are the plates' own min-widths in vov-band.css; if a
     future font shifts the widest figure, taskbar.js re-measures the drawn row
     and drops a device rather than clipping one.

     GAP is the column gap per skin (vov-band.css): VOID packs at 3px like a
     rack of instruments, AURORA breathes at 6px, PORCELAIN sets 4px like a line
     of printed labels. BAND_PAD is the .band padding (6px + 6px) in
     taskbar.css, border-box. */
  var SLOT = {
    // The capsule carries a 1px border on each side now, so its slot includes
    // the two pixels (box-sizing: border-box in vov-band.css).
    // The capsule is a content-sized plate now (mark + figure + state + bar),
     // so its slot is the measured worst case per skin: 15/12.5 mono + 19 bar
     // (VOID), 17/13.5+s% + 23.5 bar (AURORA), 16/13 serif + 18 bar (PORCELAIN),
    // plus each one's padding and the 2px border.
    void: { chip: 74, capsule: 92, ring: 28, dial: 30 },
    aurora: { chip: 78, capsule: 112, ring: 28, dial: 30 },
    porcelain: { chip: 78, capsule: 88, ring: 28, dial: 30 }
  };
  var GAP = { void: 3, aurora: 6, porcelain: 4 };
  var BAND_PAD = 12;
  /* Half a pixel of slack, the same tolerance taskbar.js uses when it re-measures
     the drawn row: the host reports the band as outer size / scale factor, which
     can land a fraction under the width it was asked for, and without the slack
     such a machine would drop a whole device for a tenth of a pixel. Every plate
     carries at least 5px of padding, so borrowing this much can only shave
     padding, never ink. */
  var FIT_EPSILON = 0.5;

  function slot(form, skin) {
    var row = SLOT[skin] || SLOT.void;
    return row[form] || SLOT.void[form] || 56;
  }
  function gapFor(skin) {
    return GAP[skin] || 3;
  }

  /* How many items fit a band of "width" CSS px. Pure: the same arguments give
     the same answer everywhere, and it reads no window state — the caller owns
     the width.
     The taskbar shows at most four devices, in every skin and on both sides —
     the same ceiling the desktop widget draws, so the two surfaces never
     disagree about how many devices a desk has. That is a product decision, not
     a width one, so it is enforced here as a hard ceiling before the width loop
     gets a say. Four AURORA capsules are 4 * 112 + 3 * 6 + 12 = 478 CSS px; the
     right strip still reserves 420 (WIDTH_RIGHT_DIP in band_host.rs), so that
     side draws three until the host widens it. The loop below still drops a
     plate that does not fit at the
     measured width, so the cap is a ceiling, never a promise to draw four
     overlapping chips. */
  var DEVICE_CAP = 4;
  function slotLimit(count, form, skin, width, side) {
    if (!count) return 0;
    var item = slot(form, skin);
    var gap = gapFor(skin);
    var px = Number(width);
    var room = Math.max(0, (isFinite(px) && px > 0 ? px : 544) - BAND_PAD);
    var limit = Math.min(DEVICE_CAP, count);
    for (var n = limit; n >= 1; n -= 1) {
      if (n * item + (n - 1) * gap <= room + FIT_EPSILON) return n;
    }
    // A band narrower than one slot still draws one item (the band clips to its
    // own window); drawing nothing would read as "no devices connected".
    return 1;
  }

  /* Every device with a last known level is in the band, sleeping or not: a
     device its vendor app put to sleep still holds the last level it reported,
     and dropping it made the row (and the click map reported to Rust) shrink
     while the panel still listed the device. A device that has never been read
     has no level to draw, so it stays out instead of borrowing the "0%" the
     product bans. Sleeping devices count against the same slot budget as live
     ones: the row is measured once, from the list this returns. */
  function visibleList(devices, form) {
    /* The taskbar switch is defined once, in RP.bandScope(); this module only
       requires something honest to print. A battery row prints its level; a
       wired-only row has none and prints ∞ on every form (chip, capsule, ring
       and dial all have a wired variant). */
    return RP.bandScope(devices).filter(function (device) {
      return rawPct(device) != null || wired(device);
    });
  }

  /* Items only, no width fitting: draws the first opts.max devices. Kept for a
     caller that owns its container and its own frame (the skin chooser cards).
     Anything that depends on the band width must go through fit(). */
  function itemsHtml(devices, opts) {
    opts = opts || {};
    var form = FORMS.indexOf(opts.form) >= 0 ? opts.form : 'chip';
    var skin = SKINS.indexOf(opts.skin) >= 0 ? opts.skin : currentSkin();
    // Snapshot order, which is the panel's drag order. Pinning is the panel's
    // "lock on top" and never moves a device in the band: the user asked for the
    // order they arranged in the panel.
    var list = visibleList(devices, form);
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
      html = '<span class="vb vb-empty">' + esc(RP.t('noDevices')) + '</span>';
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
    var gap = gapFor(skin);
    var room = Math.max(0, width - BAND_PAD);
    var list = visibleList(devices, form);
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

  /* How many items fit in a band of "width" CSS px. The real taskbar and every
     preview call this, so the preview cannot promise slots the band will not
     actually draw. A thin alias of slotLimit, so an un-migrated caller and
     fit() cannot disagree; new code calls fit(). */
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
    pctText: pctText,
    levelOf: levelOf
  };
})(window);
