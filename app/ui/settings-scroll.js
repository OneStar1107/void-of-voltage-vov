/* VOV · settings scrollbar
 *
 * A skinnable scroll indicator for the two settings skins and the AI adapter
 * assistant: AURORA paints a glass capsule, PORCELAIN a block of ink on a
 * hairline rule. The native bar is hidden
 * because its arrow buttons have no place in either skin and its lane cost a
 * column of width; this replaces it without changing how scrolling feels.
 *
 * The thumb is PROPORTIONAL — its length is the visible fraction of the content,
 * exactly like a native bar. An earlier version capped it to look shorter, but a
 * short thumb on a barely-overflowing page makes every wheel notch move it a huge
 * distance, which reads as the thumb teleporting while the content creeps: the
 * owner called that out, so the ratio is honest again.
 *
 * Geometry is measured only when the box changes (resize, re-render, fonts), and
 * the scroll path writes nothing but a transform, so the scroll handler never
 * forces a layout on the page it is tracking.
 *
 * The rail is a fixed overlay, not a child of the scroller: an absolutely
 * positioned child of a scroll container travels with the content (the porcelain
 * document is already scrolled when the window opens), while this one stays over
 * the visible box and only the thumb moves.
 *
 * Keyboard, wheel, touch and the accessibility tree are untouched: this only
 * paints a thumb and lets it be dragged. Nothing here is a second scrollbar.
 */
(function () {
  'use strict';
  var SPEC = {
    aurora: { inset: 12, right: 4, width: 9, min: 20 },
    porcelain: { inset: 10, right: 2, width: 8, min: 16 }
  };

  /* A settings page is often only a little taller than the window, so one wheel
     notch covers most of the range and the page (and the bar with it) snaps -
     the owner read that as the thumb teleporting. Ease the wheel into the target
     instead: one notch becomes a short glide, and the thumb follows it frame by
     frame. Scroll positions written here are exact, so every frame lands on a
     real value and nothing accumulates. */
  /* Reduced motion: a wheel notch lands where it was asked to land. The glide
     is decoration, and decoration is exactly what the preference opts out of. */
  function still() {
    if (window.RP && RP.reduceMotion) return !!RP.reduceMotion();
    /* The AI adapter pages do not load rp.js: follow the system preference. */
    try { return !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches); } catch (err) { return false; }
  }

  /* A wheel over a scrollable child (a long prompt textarea, the rule list)
     belongs to that child until it reaches its end; only then does the page
     take over. Without this the adapter page's prompt boxes would refuse to
     scroll while the outer page moved. */
  function nestedScroll(host, target, dy) {
    for (var el = target; el && el !== host; el = el.parentElement) {
      if (el.nodeType !== 1) continue;
      if (el.scrollHeight <= el.clientHeight + 1) continue;
      var oy = '';
      try { oy = getComputedStyle(el).overflowY; } catch (err) { oy = ''; }
      if (oy !== 'auto' && oy !== 'scroll' && oy !== 'overlay') continue;
      if (dy > 0 ? el.scrollTop + el.clientHeight < el.scrollHeight - 1 : el.scrollTop > 0) return true;
    }
    return false;
  }

  function smoothWheel(host) {
    if (host.__vovwheel) return;
    host.__vovwheel = true;
    var target = null;
    var raf = 0;
    function max() { return host.scrollHeight - host.clientHeight; }
    function cancel() {
      target = null;
      if (raf) { cancelAnimationFrame(raf); raf = 0; }
    }
    function step() {
      raf = 0;
      if (target === null) return;
      var cur = host.scrollTop;
      var d = target - cur;
      if (Math.abs(d) < 0.5) { host.scrollTop = target; target = null; host.style.scrollBehavior = ''; return; }
      host.scrollTop = cur + d * 0.28;
      raf = requestAnimationFrame(step);
    }
    host.addEventListener('wheel', function (e) {
      if (!e.deltaY || e.ctrlKey) return;
      var span = max();
      if (span <= 1) return;
      if (nestedScroll(host, e.target, e.deltaY)) return;
      var unit = e.deltaMode === 1 ? 16 : (e.deltaMode === 2 ? host.clientHeight : 1);
      /* Touchpads send many small deltas: easing those would feel laggy, so let
         the browser scroll them natively and only ease real wheel notches. */
      if (Math.abs(e.deltaY * unit) < 60) { if (target !== null) cancel(); return; }
      var from = target === null ? host.scrollTop : target;
      var next = Math.max(0, Math.min(span, from + e.deltaY * unit));
      /* At either end there is nothing to smooth: let the event bubble. */
      if (next === from && ((e.deltaY < 0 && from <= 0) || (e.deltaY > 0 && from >= span))) return;
      e.preventDefault();
      if (still()) {
        cancel();
        host.scrollTop = next;
        return;
      }
      target = next;
      host.style.scrollBehavior = 'auto';
      if (!raf) raf = requestAnimationFrame(step);
    }, { passive: false });
    host.addEventListener('pointerdown', cancel, { passive: true });
    host.addEventListener('keydown', cancel);
  }

  function attach(host, skin) {
    if (!host || !SPEC[skin] || host.__vovsb) return null;
    var spec = SPEC[skin];
    host.classList.add('sbx');
    host.__vovsb = true;

    var rail = document.createElement('div');
    rail.className = 'sb-rail';
    rail.setAttribute('aria-hidden', 'true');
    var thumb = document.createElement('div');
    thumb.className = 'sb-thumb';
    thumb.setAttribute('aria-hidden', 'true');
    rail.appendChild(thumb);
    document.body.appendChild(rail);

    var geo = null;
    var frame = 0;
    var dragging = false;
    var dragY = 0;
    var dragTop = 0;

    /* Position only: no layout reads, so a wheel notch never thrashes the page. */
    function paint() {
      frame = 0;
      if (!geo || geo.over <= 1 || !geo.lane) { rail.classList.remove('on'); return; }
      var ratio = geo.over > 0 ? host.scrollTop / geo.over : 0;
      if (ratio < 0) ratio = 0; else if (ratio > 1) ratio = 1;
      thumb.style.transform = 'translate3d(0,' + (ratio * geo.travel).toFixed(1) + 'px,0)';
      rail.classList.add('on');
    }
    function queue() { if (!frame) frame = requestAnimationFrame(paint); }

    function measure() {
      frame = 0;
      var r = host.getBoundingClientRect();
      var H = host.clientHeight;
      var total = host.scrollHeight;
      if (r.width < 40 || !H || !total) {
        geo = null;
        rail.style.display = 'none';
        return;
      }
      rail.style.display = '';
      var lane = Math.max(0, Math.round(H - spec.inset * 2));
      var over = total - H;
      /* Proportional length with a small floor; identical to a native thumb. */
      var len = over > 0 ? Math.max(spec.min, Math.round(lane * (H / total))) : 0;
      len = Math.min(len, lane);
      geo = {
        left: Math.round(r.right - spec.right - spec.width),
        top: Math.round(r.top + spec.inset),
        lane: lane,
        len: len,
        travel: Math.max(0, lane - len),
        over: over
      };
      rail.style.left = geo.left + 'px';
      rail.style.top = geo.top + 'px';
      rail.style.height = lane + 'px';
      thumb.style.height = len + 'px';
      paint();
    }

    /* Drag: the cursor holds the thumb, the page follows. */
    thumb.addEventListener('pointerdown', function (e) {
      if (e.button !== undefined && e.button !== 0) return;
      if (!geo || geo.over <= 0) return;
      dragging = true;
      dragY = e.clientY;
      dragTop = host.scrollTop;
      host.style.scrollBehavior = 'auto';
      try { thumb.setPointerCapture(e.pointerId); } catch (err) { /* older engine */ }
      thumb.classList.add('drag');
      e.preventDefault();
    });
    thumb.addEventListener('pointermove', function (e) {
      if (!dragging || !geo || geo.travel <= 0) return;
      host.scrollTop = dragTop + (e.clientY - dragY) * (geo.over / geo.travel);
    });
    function endDrag() {
      if (!dragging) return;
      dragging = false;
      host.style.scrollBehavior = '';
      thumb.classList.remove('drag');
    }
    thumb.addEventListener('pointerup', endDrag);
    thumb.addEventListener('pointercancel', endDrag);

    /* The overlay sits above the scroller, so a wheel over the bar would hit
       the bar instead of the page. Forward it, or the right edge becomes a dead
       strip that refuses to scroll. */
    rail.addEventListener('wheel', function (e) {
      if (!e.deltaY) return;
      host.scrollTop += e.deltaY;
      e.preventDefault();
    }, { passive: false });

    /* Click the lane to travel; the thumb keeps its own gesture. */
    rail.addEventListener('pointerdown', function (e) {
      if (e.target === thumb || !geo || geo.travel <= 0) return;
      var y = e.clientY - rail.getBoundingClientRect().top - geo.len / 2;
      host.scrollTop = (Math.max(0, Math.min(geo.travel, y)) / geo.travel) * geo.over;
      e.preventDefault();
    });

    smoothWheel(host);
    host.addEventListener('scroll', queue, { passive: true });
    window.addEventListener('resize', measure);

    try { new ResizeObserver(measure).observe(host); } catch (err) { /* no RO */ }
    try {
      new MutationObserver(measure).observe(host, { childList: true, subtree: true, characterData: true });
    } catch (err) { /* not fatal */ }
    /* Fonts land after the first paint and can change the scrollable height. */
    if (document.fonts && document.fonts.ready) document.fonts.ready.then(measure);

    measure();
    setTimeout(measure, 120);
    setTimeout(measure, 600);
    return rail;
  }

  window.VOVScroll = { attach: attach };
})();
