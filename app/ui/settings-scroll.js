/* VOV · settings scrollbar
 *
 * A short, skinnable scroll indicator for the two settings skins. The native bar
 * is hidden because its thumb length is dictated by the content ratio: on a page
 * that is only a little taller than the window it becomes a line down the whole
 * edge, which is exactly what the owner rejected. Here the thumb has a cap (and
 * a floor), so it always reads as a control, and each skin styles it: AURORA is
 * a glass capsule, PORCELAIN is a block of ink on a hairline rule.
 *
 * The rail is a fixed overlay, not a child of the scroller: an absolutely
 * positioned child of a scroll container travels with the content (the doc is
 * already scrolled a few hundred pixels when the window opens), while this one
 * stays over the visible box and only the thumb moves.
 *
 * Keyboard, wheel, touch and the accessibility tree are untouched: this only
 * paints a thumb and lets it be dragged. Nothing here is a second scrollbar.
 */
(function () {
  'use strict';
  var SPEC = {
    aurora: { inset: 12, right: 4, width: 9, max: 84, min: 40 },
    porcelain: { inset: 10, right: 2, width: 8, max: 96, min: 30 }
  };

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

    var frame = 0;
    var dragging = false;
    var dragY = 0;
    var dragTop = 0;

    function visible() {
      var r = host.getBoundingClientRect();
      if (r.width < 40 || r.height < 60) return null;
      if (!host.getClientRects().length) return null;
      return r;
    }
    function metrics() {
      var H = host.clientHeight;
      var total = host.scrollHeight;
      var over = total - H;
      var L = Math.round(rail.clientHeight);
      var len = L ? Math.round(Math.min(spec.max, Math.max(spec.min, (H / total) * L))) : 0;
      return { H: H, total: total, over: over, L: L, len: len, travel: Math.max(0, L - len) };
    }
    function update() {
      frame = 0;
      var r = visible();
      if (!r) { rail.style.display = 'none'; return; }
      rail.style.display = '';
      rail.style.left = Math.round(r.right - spec.right - spec.width) + 'px';
      rail.style.top = Math.round(r.top + spec.inset) + 'px';
      rail.style.height = Math.max(0, Math.round(r.height - spec.inset * 2)) + 'px';
      var m = metrics();
      if (m.over <= 1 || !m.L) { rail.classList.remove('on'); return; }
      var ratio = m.over > 0 ? host.scrollTop / m.over : 0;
      thumb.style.height = m.len + 'px';
      thumb.style.transform = 'translate3d(0,' + Math.round(ratio * m.travel) + 'px,0)';
      rail.classList.add('on');
    }
    function queue() { if (!frame) frame = requestAnimationFrame(update); }

    /* Drag: the cursor holds the thumb, the page follows. scroll-behavior is off
       for the gesture, or a smooth page would lag behind it. */
    thumb.addEventListener('pointerdown', function (e) {
      if (e.button !== undefined && e.button !== 0) return;
      if (metrics().over <= 0) return;
      dragging = true;
      dragY = e.clientY;
      dragTop = host.scrollTop;
      host.style.scrollBehavior = 'auto';
      try { thumb.setPointerCapture(e.pointerId); } catch (err) { /* older engine */ }
      thumb.classList.add('drag');
      e.preventDefault();
    });
    thumb.addEventListener('pointermove', function (e) {
      if (!dragging) return;
      var m = metrics();
      if (m.travel <= 0) return;
      host.scrollTop = dragTop + (e.clientY - dragY) * (m.over / m.travel);
    });
    function endDrag() {
      if (!dragging) return;
      dragging = false;
      host.style.scrollBehavior = '';
      thumb.classList.remove('drag');
    }
    thumb.addEventListener('pointerup', endDrag);
    thumb.addEventListener('pointercancel', endDrag);

    /* Click the lane to travel; the thumb keeps its own gesture. */
    rail.addEventListener('pointerdown', function (e) {
      if (e.target === thumb) return;
      var m = metrics();
      if (m.travel <= 0) return;
      var y = e.clientY - rail.getBoundingClientRect().top - m.len / 2;
      host.scrollTop = (Math.max(0, Math.min(m.travel, y)) / m.travel) * m.over;
      e.preventDefault();
    });

    host.addEventListener('scroll', queue, { passive: true });
    window.addEventListener('resize', queue);

    try { new ResizeObserver(queue).observe(host); } catch (err) { /* no RO */ }
    try {
      new MutationObserver(queue).observe(host, { childList: true, subtree: true, characterData: true });
    } catch (err) { /* not fatal */ }
    /* Re-anchor if the shell itself moves (page switch, font swap, window drag). */
    setInterval(queue, 700);

    queue();
    update();
    setTimeout(update, 120);
    setTimeout(update, 600);
    return rail;
  }

  window.VOVScroll = { attach: attach };
})();
