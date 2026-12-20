(function () {
  'use strict';
  var Site = window.Site, html = document.documentElement;
  var finePointer = window.matchMedia('(hover: hover) and (pointer: fine) and (prefers-reduced-motion: no-preference)');
  /* ======================================================================
     The planet project's tile: the same scene, live, at the size of the tile. It follows the theme and catches
     the pointer like the big one, and is only drawn once the tile comes near the screen
     ====================================================================== */
  var liveCanvas = document.querySelector('[data-live="planet"]');
  var live = null;
  var LS = { w: 0, h: 0, dpr: 1, day: false, cx: 0, cy: 0, R: 0, lx: 0, ly: 0, lr: 12, leak: 0, px: -1e4, py: -1e4, pon: 0, mx: 0, my: 0, ma: 0, mi: 0, ml: 1 };
  function liveLayout() {
    if (!live) return;
    var w = liveCanvas.clientWidth, h = liveCanvas.clientHeight;
    if (!w || !h) return;
    LS.w = w; LS.h = h;
    LS.dpr = Site.scene.pixelRatio(w, h);
    LS.R = 1.7 * w;
    LS.cx = 0.66 * w;
    LS.cy = 0.6 * h + LS.R;
    LS.lx = (liveCanvas.closest('.profile-head') ? 0.84 : 0.76) * w;
    LS.lr = Math.max(8, Math.min(15, 0.025 * w));
    LS.ly = LS.cy - Math.sqrt(LS.R * LS.R - Math.pow(LS.lx - LS.cx, 2)) - 0.2 * h;
    liveCanvas.width = Math.round(w * LS.dpr);
    liveCanvas.height = Math.round(h * LS.dpr);
    liveDraw();
  }
  function liveDraw() {
    if (!live) return;
    LS.day = html.getAttribute('data-theme') === 'light';
    var lh = Math.sqrt(Math.pow(LS.lx - LS.cx, 2) + Math.pow(LS.ly - LS.cy, 2)) - LS.R;
    LS.leak = Math.exp(-Math.pow((lh - 0.3 * LS.lr) / (1.8 * LS.lr), 2));
    live.draw(LS);
  }
  function liveStart() {
    if (live || !liveCanvas || !Site.scene) return;
    live = Site.scene.create(liveCanvas);
    liveLayout();
  }
  if (liveCanvas) {
    if ('IntersectionObserver' in window) {
      var lio = new IntersectionObserver(function (es) { if (es[0].isIntersecting) { lio.disconnect(); liveStart(); } }, { rootMargin: '300px' });
      lio.observe(liveCanvas);
    } else liveStart();
    document.addEventListener('site:theme', liveDraw);
    if (finePointer.matches) {
      var lRaf = 0, lx = -999, ly = -999;
      var liveFrame = function () {
        lRaf = 0;
        if (!live) return;
        var r = liveCanvas.getBoundingClientRect(), on = lx > -999;
        LS.px = on ? lx - r.left : -1e4;
        LS.py = on ? ly - r.top : -1e4;
        var pd = Math.abs(Math.sqrt(Math.pow(LS.px - LS.cx, 2) + Math.pow(LS.py - LS.cy, 2)) - LS.R);
        LS.pon = on ? Math.exp(-pd / 160) : 0;
        liveDraw();
      };
      var tileEl = liveCanvas.closest('.tile') || liveCanvas;
      tileEl.addEventListener('pointermove', function (e) {
        if (!finePointer.matches || e.pointerType !== 'mouse') return;
        lx = e.clientX; ly = e.clientY;
        if (!lRaf) lRaf = requestAnimationFrame(liveFrame);
      });
      tileEl.addEventListener('pointerleave', function () { lx = ly = -999; if (!lRaf) lRaf = requestAnimationFrame(liveFrame); });
    }
  }

  /* the blurred stand-ins under the screenshots go once the pictures are there */
  [].forEach.call(document.querySelectorAll('.tile-media .media-ph'), function (ph) {
    var img = ph.parentNode.querySelector('img');
    function gone() { ph.remove(); }
    /* downloaded is not yet drawn: wait for the decoding too, so nothing blank shows in between */
    function loaded() { if (img.decode) img.decode().then(gone, gone); else gone(); }
    if (!img) gone();
    else if (img.complete && img.naturalWidth) loaded();
    else img.addEventListener('load', loaded, { once: true });
  });

  if (liveCanvas) {
    if ('ResizeObserver' in window) new ResizeObserver(liveLayout).observe(liveCanvas);
    else window.addEventListener('resize', liveLayout);
  }
})();

(function () {
  var preview = document.querySelector('.project-preview');
  if (!preview) return;
  var image = preview.querySelector('img');
  document.querySelectorAll('.tile-zoom').forEach(function (button) {
    button.hidden = false;
    button.addEventListener('click', function () {
      var source = button.parentNode.querySelector('img');
      image.alt = source.alt;
      image.src = source.src;
      preview.showModal();
    });
  });
  preview.addEventListener('click', function (event) {
    if (event.target === image) image.classList.toggle('zoomed');
    else preview.close();
  });
  preview.addEventListener('close', function () { image.classList.remove('zoomed'); });
})();
