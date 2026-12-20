/* Code controls must work immediately, even when a post has no images or video. */
(function () {
  'use strict';
  var prose = document.querySelector('.prose');
  if (!prose || !prose.querySelector('.codeblock')) return;
  var reduce = window.matchMedia('(prefers-reduced-motion: reduce)');
  var html = document.documentElement;
  var check = '<svg class="cc-check" viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><path d="M3 8.5l3.2 3.2L13 4.8" pathLength="1" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>';

  /* ------------------------------------------------------------ code: copy button */
  [].forEach.call(prose.querySelectorAll('.code-copy'), function (b) {
    b.hidden = false;
    b.setAttribute('aria-label', '复制');
    b.setAttribute('aria-live', 'polite');
    /* both words share one cell, so the button keeps its width: one leaves upward as the other comes in */
    b.innerHTML = '<span class="cc-in" aria-hidden="true"><span class="cc-idle">复制</span><span class="cc-done">' + check + '<span>已复制</span></span></span>';
    var word = b.querySelector('.cc-done > span');
    var t = 0;
    b.addEventListener('click', function () {
      var text = b.closest('.codeblock').querySelector('code').textContent.replace(/\n$/, '');
      function done(ok) {
        word.textContent = ok ? '已复制' : '复制失败';
        b.classList.toggle('is-ok', ok);
        b.classList.add('is-done');
        b.setAttribute('aria-label', word.textContent);
        clearTimeout(t);
        t = setTimeout(function () { b.classList.remove('is-done', 'is-ok'); b.setAttribute('aria-label', '复制'); }, 1600);
      }
      function fallback() {
        var ta = document.createElement('textarea');
        ta.value = text;
        ta.setAttribute('readonly', '');
        ta.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
        document.body.appendChild(ta);
        ta.select();
        var ok = false;
        try { ok = document.execCommand('copy'); } catch (e) { /* ignore */ }
        document.body.removeChild(ta);
        done(ok);
      }
      if (navigator.clipboard && window.isSecureContext) navigator.clipboard.writeText(text).then(function () { done(true); }, fallback);
      else fallback();
    });
  });

  /* ------------------------------------------------------------ code: wrapping long lines
     The button shows only on blocks whose longest line does not fit. That is worked out from the column count the
     build wrote down, so no block has to be laid out to find out. Wrapping is remembered for the next articles. */
  var CH = 8.43; /* the width of one column at the code's font size */
  var wrapBlocks = [].slice.call(prose.querySelectorAll('.codeblock:not(.is-tree)'));
  var wrapPref = false;
  try { wrapPref = localStorage.getItem('code-wrap') === '1'; } catch (e) { /* no storage */ }
  function fitWrap() {
    var room = prose.clientWidth - 40;
    wrapBlocks.forEach(function (block) {
      var cols = parseFloat(block.style.getPropertyValue('--cols')) || 0;
      var lines = parseFloat(block.style.getPropertyValue('--ln')) || 0;
      var gutter = block.classList.contains('has-lines') ? lines * CH + 40 : 0;
      var btn = block.querySelector('.code-wrap');
      if (!btn) return;
      var over = cols * CH + gutter > room;
      btn.hidden = !over;
      if (!over && block.classList.contains('is-wrap')) { block.classList.remove('is-wrap'); btn.setAttribute('aria-pressed', 'false'); }
      else if (over && wrapPref && !block.classList.contains('is-wrap')) { block.classList.add('is-wrap'); btn.setAttribute('aria-pressed', 'true'); }
    });
  }
  wrapBlocks.forEach(function (block) {
    var btn = block.querySelector('.code-wrap');
    if (!btn) return;
    btn.addEventListener('click', function () {
      var on = block.classList.toggle('is-wrap');
      btn.setAttribute('aria-pressed', String(on));
      wrapPref = on;
      try { if (on) localStorage.setItem('code-wrap', '1'); else localStorage.removeItem('code-wrap'); } catch (e) { /* no storage */ }
    });
  });
  fitWrap();
  window.addEventListener('resize', fitWrap);

  /* ------------------------------------------------------------ code: folding long blocks */
  [].forEach.call(prose.querySelectorAll('.codeblock.is-long'), function (block) {
    var btn = block.querySelector('.code-fold');
    var pre = block.querySelector('pre');
    var label = btn.querySelector('.code-fold-label');
    btn.hidden = false;
    var t = 0, keepRaf = 0;
    function folded() { /* the height of the first lines, as the stylesheet folds them */
      var cs = getComputedStyle(pre);
      return parseFloat(getComputedStyle(block).getPropertyValue('--fold')) * parseFloat(cs.lineHeight) + parseFloat(cs.paddingTop);
    }
    /* Folding takes the page's height away above the button, so left alone everything would jump under the reader.
       So for as long as the block changes height the page is scrolled to keep the button exactly where it is on screen:
       the reader's hand and eye stay put, and the code closes up towards them. Opening needs nothing: the button goes
       down with the code, and what is on screen stays. The browser's own scroll anchoring is off meanwhile, not to
       make the same correction twice. */
    function hold(on) { html.style.overflowAnchor = on ? 'none' : ''; }
    function glide(from, to, keep, done) {
      clearTimeout(t);
      cancelAnimationFrame(keepRaf);
      var y = btn.getBoundingClientRect().top;
      function steady() {
        var drift = btn.getBoundingClientRect().top - y;
        if (Math.abs(drift) >= 0.5) window.scrollBy({ top: drift, behavior: 'instant' });
      }
      hold(true);
      if (reduce.matches) { done(); if (keep) steady(); hold(false); return; }
      pre.style.maxHeight = from + 'px';
      void pre.offsetHeight;
      pre.style.transition = 'max-height .45s cubic-bezier(.22,1,.36,1)';
      pre.style.maxHeight = to + 'px';
      if (keep) (function follow() { steady(); keepRaf = requestAnimationFrame(follow); })();
      t = setTimeout(function () {
        cancelAnimationFrame(keepRaf);
        pre.style.transition = '';
        pre.style.maxHeight = '';
        done();
        if (keep) steady();
        hold(false);
      }, 470);
    }
    btn.addEventListener('click', function () {
      var open = !block.classList.contains('is-open');
      btn.setAttribute('aria-expanded', String(open));
      label.textContent = open ? '收起' : '展开全部代码';
      if (open) {
        var from = pre.offsetHeight;
        block.classList.add('is-open');
        glide(from, pre.scrollHeight, false, function () {});
      } else {
        glide(pre.offsetHeight, folded(), true, function () { block.classList.remove('is-open'); });
      }
    });
  });
})();
