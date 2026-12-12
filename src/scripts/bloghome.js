/* The blog index loads only the scripts for browsing posts and drawing the feature. */
(function () {
  'use strict';
  var home = document.querySelector('[data-blog-home]');
  if (!home) return;
  /* Keep old /blog/?tag=… and /blog/?q=… bookmarks working. */
  if (/[?&](tag|q)=/.test(location.search)) {
    location.replace(home.getAttribute('data-archive-href') + location.search);
    return;
  }

  var feature = home.querySelector('.feature');
  var canvas = feature && feature.querySelector('canvas');
  var scene = canvas && Site.scene.create(canvas);
  if (scene) {
    /* Keep the moon in the right-hand margin of the text, even as the title wraps. */
    var lastWidth, lastHeight, lastRatio;
    var draw = function () {
      var w = canvas.clientWidth, h = canvas.clientHeight;
      var dpr = Site.scene.pixelRatio(w, h);
      if (!w || !h || (w === lastWidth && h === lastHeight && dpr === lastRatio)) return;
      lastWidth = w; lastHeight = h; lastRatio = dpr;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      var radius = w * 1.18;
      scene.draw({
        w: w, h: h, dpr: dpr, day: false,
        R: radius, cx: w * 1.06, cy: radius + h * 0.59,
        lx: w * 0.81, ly: h * 0.53, lr: Math.min(20, w * 0.027),
        leak: 0.08, px: -1e4, py: -1e4, pon: 0, mx: 0, my: 0, ma: 0, mi: 0,
      });
    };
    draw();
    if ('ResizeObserver' in window) new ResizeObserver(draw).observe(canvas);
    else window.addEventListener('resize', draw);
  }

  var reduce = matchMedia('(prefers-reduced-motion: reduce)');
  if (feature && matchMedia('(hover: hover) and (pointer: fine)').matches) {
    var media = feature.querySelector('.feature-media');
    feature.addEventListener('pointermove', function (e) {
      if (reduce.matches || e.pointerType !== 'mouse') return;
      var bounds = feature.getBoundingClientRect();
      var x = (e.clientX - bounds.left) / bounds.width - 0.5;
      var y = (e.clientY - bounds.top) / bounds.height - 0.5;
      media.style.transform = 'translate(' + x * 14 + 'px,' + y * 10 + 'px)';
    });
    feature.addEventListener('pointerleave', function () { media.style.transform = ''; });
  }
})();
