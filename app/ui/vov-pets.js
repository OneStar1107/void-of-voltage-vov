/* ==========================================================================
   VOV · per-skin desktop pets (shared by the three skins)
   The pet is not one sprite recoloured three times: each skin draws its own
   character language. VOID is a crisp pixel ghost, AURORA is a ribbon of light
   held inside glass, PORCELAIN is a printed ink line. One function picks the
   drawing that belongs to the skin, so the settings picker, the live preview
   and the desktop widget can never disagree about what a pet looks like.
   ========================================================================== */
(function (global) {
  'use strict';

  var PIX = {
    slime: ['........', '..####..', '.######.', '##.##.##', '########', '.######.', '..####..', '........'],
    ghost: ['..####..', '.######.', '##.##.##', '########', '########', '##.##.##', '##....##', '........'],
    cat:   ['##....##', '###..###', '########', '##.##.##', '########', '.######.', '..####..', '........'],
    robot: ['##....##', '########', '#.####.#', '#.#..#.#', '#.####.#', '########', '.######.', '........']
  };

  /* AURORA: one ribbon of light, four silhouettes. The paths and the small
     coordinate system are the ones the AURORA design uses, so the pet keeps the
     same weight in the settings specimen and in the widget. */
  var AU = {
    slime: {
      d: 'M17 47.2C17.4 35.6 24.4 27.4 33.4 27.4C40.6 27.4 45.4 31.6 45.6 37.6C45.8 42.4 42.6 45.6 38.4 46.6',
      wisp: 'M21.8 45.6C22.6 38 27.2 32.6 33.2 32.6',
      spec: 'M22.6 34.4C25 30.6 29.4 28.8 33.4 29',
      eyes: [[26.6, 39.4], [33.4, 39.4]]
    },
    ghost: {
      d: 'M24.2 49.6C22.4 40 22.6 30.6 24.1 25.1C25.6 19.7 28.3 16.6 32 16.6C35.7 16.6 38.4 19.7 39.9 25.1C41.4 30.6 41.6 40 39.8 49.6',
      wisp: 'M26 45V50.2M38 45V50.2',
      spec: 'M27.4 22.6C29.2 20.4 34.4 20.2 36.4 22.8',
      eyes: [[28.4, 32.4], [35.6, 32.4]]
    },
    cat: {
      d: 'M20.2 48C18.8 34.6 21.2 23.2 25.5 21.5C28.1 20.6 30.2 24.3 32 26.7C33.8 24.3 35.9 20.6 38.5 21.5C42.8 23.2 45.2 34.6 43.8 48',
      wisp: 'M43.6 43.6C49 42.1 49.8 35.6 46.2 33.4',
      spec: 'M23.6 26.6C24.6 25 26.4 24.8 27.6 25.6',
      eyes: [[28.4, 35.2], [35.6, 35.2]]
    },
    robot: {
      d: 'M23.6 48V31.4C23.6 26.4 26.4 23.4 32 23.4C37.6 23.4 40.4 26.4 40.4 31.4V48',
      wisp: 'M27.2 36.2H36.8',
      spec: 'M26.6 27.8C28.4 25.6 32 25 34.6 26',
      eyes: [[29.2, 41], [34.8, 41]]
    }
  };

  /* PORCELAIN: printed ink line, 48-unit box, inherited by currentColor. */
  var PRC = {
    slime: '<path d="M9 37c0-14 6.7-24 15-24s15 10 15 24"/><path d="M8 37h32"/><circle cx="19" cy="27" r="1.3" fill="currentColor" stroke="none"/><circle cx="29" cy="27" r="1.3" fill="currentColor" stroke="none"/><path d="M20.5 32c1.8 1.6 5.2 1.6 7 0"/><path d="M14.5 20.5c1.8-3 4.6-4.7 7.6-5"/>',
    ghost: '<path d="M12 38V20a12 12 0 0 1 24 0v18l-3-2-3 2-3-2-3 2-3-2-3 2-3-2-3 2Z"/><circle cx="19" cy="22" r="1.4" fill="currentColor" stroke="none"/><circle cx="29" cy="22" r="1.4" fill="currentColor" stroke="none"/><path d="M22 27c1.2 1 2.8 1 4 0"/>',
    cat: '<path d="M13 24 14.5 12l7 4.6a13.5 13.5 0 0 1 5 0l7-4.6L35 24a11 11 0 1 1-22 0Z"/><circle cx="19" cy="25" r="1.3" fill="currentColor" stroke="none"/><circle cx="29" cy="25" r="1.3" fill="currentColor" stroke="none"/><path d="M24 28.5v2.6"/><path d="M21.7 31.4c1.4 1.4 3.2 1.4 4.6 0"/><path d="M11.5 28h5M11.5 31h5M31.5 28h5M31.5 31h5"/>',
    robot: '<rect x="12" y="16" width="24" height="22" rx="3"/><path d="M24 16v-5M21 11h6"/><circle cx="19" cy="25" r="1.6" fill="currentColor" stroke="none"/><circle cx="29" cy="25" r="1.6" fill="currentColor" stroke="none"/><path d="M20 31h8"/><path d="M8 24v6M40 24v6"/>'
  };

  /* Paint servers. Two gradients only: the pale band and a deeper inner line.
     There is no mask and no <filter> here on purpose — a mask/filter reference
     that fails to resolve wipes the whole group out, and a stroke reference that
     fails paints nothing, so both used to leave the pet blank (or, when the
     companion stylesheet was not applied, a black blob from the default fill). */
  var DEFS = '<svg class="vov-au-defs" width="0" height="0" aria-hidden="true" focusable="false"><defs>' +
    '<linearGradient id="vovAuRib" x1=".3" y1="0" x2=".7" y2="1">' +
      '<stop offset="0" stop-color="#7FEBD8"/><stop offset=".42" stop-color="#A79BFF"/>' +
      '<stop offset=".78" stop-color="#F3A7CE"/><stop offset="1" stop-color="#FFC7DE"/></linearGradient>' +
    '<linearGradient id="vovAuRibDeep" x1=".3" y1="0" x2=".7" y2="1">' +
      '<stop offset="0" stop-color="#0F9B8A"/><stop offset=".44" stop-color="#4B46D8"/>' +
      '<stop offset=".78" stop-color="#C23C96"/><stop offset="1" stop-color="#DE5C9F"/></linearGradient>' +
    '<radialGradient id="vovAuGlass"><stop offset="0" stop-color="#EAF7FF" stop-opacity=".5"/>' +
      '<stop offset=".62" stop-color="#CFE6FF" stop-opacity=".15"/><stop offset="1" stop-color="#CFE6FF" stop-opacity="0"/></radialGradient>' +
    '</defs></svg>';

  /* Idempotent and self-healing: the reference is checked against the live DOM,
     so a page that replaces its body cannot leave every ribbon pointing at a
     paint server that no longer exists. */
  function ensureDefs() {
    if (document.getElementById('vovAuRib')) return;
    if (!document.body) return;
    var host = document.createElement('div');
    host.className = 'vov-defs';
    host.setAttribute('aria-hidden', 'true');
    host.innerHTML = DEFS;
    document.body.insertBefore(host, document.body.firstChild);
  }

  function pixel(id, size) {
    var grid = PIX[id] || PIX.slime;
    var cell = 2;
    var cells = '';
    for (var y = 0; y < grid.length; y += 1) {
      for (var x = 0; x < 8; x += 1) {
        if (grid[y][x] === '#') {
          cells += '<rect x="' + (x * cell) + '" y="' + (y * cell) + '" width="' + cell + '" height="' + cell + '"/>';
        }
      }
    }
    var px = size || 28;
    return '<svg class="vov-pet vov-pet-pix" viewBox="0 0 16 16" width="' + px + '" height="' + px +
      '" shape-rendering="crispEdges" aria-hidden="true" focusable="false" fill="currentColor">' + cells + '</svg>';
  }

  /* Every shape carries its own paint as attributes, so the drawing survives a
     missing stylesheet (it used to become a black blob) and a missing gradient
     (it used to vanish). CSS only adds motion on top.
     The band is drawn in three passes: a soft bloom, the pale ribbon, and a
     deeper inner line. The inner line is what makes the character readable on
     the AURORA white card, where a pastel band alone disappears. */
  function ribbon(id, size) {
    ensureDefs();
    var v = AU[id] || AU.slime;
    var e = v.eyes;
    var px = size || 56;
    /* The same 64-unit drawing at 22–24px collapses into a hairline, so the
       band, the inner line and the eyes thicken as the box shrinks. */
    var w = px >= 46 ? 1 : (px >= 30 ? 1.22 : 1.5);
    function stroke(d, cls, gradient, width, opacity, extra) {
      return '<path class="' + cls + '" d="' + d + '" fill="none" stroke="' + gradient +
        '" stroke-width="' + (width * w).toFixed(2) + '" stroke-linecap="round" stroke-linejoin="round"' +
        ' opacity="' + opacity + '"' + (extra || '') + '/>';
    }
    return '<svg class="vov-pet vov-pet-au" viewBox="0 0 64 64" width="' + px + '" height="' + px +
      '" aria-hidden="true" focusable="false">' +
      '<ellipse class="pet-glass" cx="32" cy="34" rx="25" ry="26" fill="url(#vovAuGlass)"/>' +
      stroke(v.d, 'rib-soft', 'url(#vovAuRib)', 11, '.26') +
      stroke(v.d, 'rib-body', 'url(#vovAuRib)', 5.8, '.95') +
      stroke(v.wisp, 'rib-wisp', 'url(#vovAuRib)', 2, '.55') +
      stroke(v.d, 'rib-core', 'url(#vovAuRibDeep)', 2.1, '.92') +
      stroke(v.d, 'rib-flow', '#FFFFFF', 1.3, '.85', ' stroke-dasharray="7 34"') +
      '<g class="pet-eyes">' +
        '<circle class="eye-halo" cx="' + e[0][0] + '" cy="' + e[0][1] + '" r="2.3" fill="#CFF6FF"/>' +
        '<circle class="eye-halo" cx="' + e[1][0] + '" cy="' + e[1][1] + '" r="2.3" fill="#CFF6FF"/>' +
        '<circle class="eye" cx="' + e[0][0] + '" cy="' + e[0][1] + '" r="' + (1.15 * w).toFixed(2) +
          '" fill="#FBFFFF" stroke="rgba(22,24,38,.55)" stroke-width=".5"/>' +
        '<circle class="eye" cx="' + e[1][0] + '" cy="' + e[1][1] + '" r="' + (1.15 * w).toFixed(2) +
          '" fill="#FBFFFF" stroke="rgba(22,24,38,.55)" stroke-width=".5"/>' +
      '</g>' +
      (v.spec ? '<path class="pet-spec" d="' + v.spec + '" fill="none" stroke="rgba(255,255,255,.72)" stroke-width=".9" stroke-linecap="round"/>' : '') +
      '<circle class="au-mote" cx="51" cy="19" r="1.05" fill="#CFF6FF"/>' +
      '<circle class="au-mote" cx="12.5" cy="33" r=".85" fill="#E7DBFF" style="animation-delay:-620ms"/>' +
      '</svg>';
  }

  function ink(id, size) {
    var px = size || 48;
    return '<svg class="vov-pet vov-pet-ink" viewBox="0 0 48 48" width="' + px + '" height="' + px +
      '" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false">' +
      (PRC[id] || PRC.slime) + '</svg>';
  }

  function svg(id, style, size) {
    if (style === 'aurora') return ribbon(id, size);
    if (style === 'porcelain') return ink(id, size);
    return pixel(id, size);
  }

  global.VOVPets = {
    ids: ['slime', 'ghost', 'cat', 'robot'],
    svg: svg,
    pixel: pixel,
    ribbon: ribbon,
    ink: ink,
    ensureDefs: ensureDefs
  };
})(window);
