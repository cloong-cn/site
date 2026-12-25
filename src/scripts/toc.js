/* The article outline and album timeline both track the current section. */
(function () {
  'use strict';
  var nav = document.querySelector('.sidenav[data-kind="toc"]');
  var rail = document.querySelector('.orbit-toc');
  if (!rail && !nav) return;

  var reduce = matchMedia('(prefers-reduced-motion: reduce)');
  var links = rail
    ? [rail.querySelector('.orbit-top')].concat(Array.from(rail.querySelectorAll('li a')))
    : Array.from(nav.querySelectorAll('.dial-item'));
  var heads = links.map(function (a) { return document.getElementById(decodeURIComponent(a.hash.slice(1))); });
  var prose = document.querySelector('.prose');
  var ctl = nav && Site.ruler(nav, scrollToItem);
  var N = links.length, raf = 0, pinned = -1, unpinTimer, clickFrame;

  function release() {
    if (pinned < 0) return;
    pinned = -1;
    cancelAnimationFrame(clickFrame);
    clickFrame = 0;
    clearTimeout(unpinTimer);
    schedule();
  }
  function setAnchor(i) {
    try { history.replaceState(null, '', i ? links[i].hash : location.pathname + location.search); } catch (e) { /* local file */ }
  }
  /* Bound the duration of long jumps. Recheck the destination
     as deferred images and code blocks acquire their final heights. */
  function scrollArticle(i) {
    wheel.reset();
    release();
    var from = window.scrollY, started = performance.now();
    var inset = parseFloat(getComputedStyle(heads[i]).scrollMarginTop) || 0;
    function destination() {
      if (!i) return 0;
      var top = window.scrollY + heads[i].getBoundingClientRect().top - inset;
      return Math.max(0, Math.min(top, document.documentElement.scrollHeight - window.innerHeight));
    }
    var distance = Math.abs(destination() - from);
    var duration = Math.min(620, 230 + Math.sqrt(distance) * 4);
    pinned = i;
    schedule();
    function move(now) {
      var t = reduce.matches || distance < 1 ? 1 : Math.max(0, Math.min(1, (now - started) / duration));
      var progress = t * t * (3 - 2 * t);
      window.scrollTo({ top: from + (destination() - from) * progress, behavior: 'instant' });
      if (t < 1) clickFrame = requestAnimationFrame(move);
      else {
        setAnchor(i);
        release();
      }
    }
    move(started);
  }
  function scrollToItem(i) {
    var target = heads[i];
    if (!target) return;
    if (rail) return scrollArticle(i);
    /* The album timeline retains its native scrolling behaviour. */
    var distance = i ? target.getBoundingClientRect().top - 88 : -window.scrollY;
    var behavior = reduce.matches || Math.abs(distance) > window.innerHeight ? 'instant' : 'smooth';
    pinned = i;
    if (ctl) ctl.set(i);
    clearTimeout(unpinTimer);
    unpinTimer = setTimeout(release, behavior === 'instant' ? 120 : 650);
    if (i === 0) window.scrollTo({ top: 0, behavior: behavior });
    else target.scrollIntoView({ block: 'start', behavior: behavior });
    setAnchor(i);
    schedule();
  }
  /* The first stop is the actual reading position, even halfway through a
     chapter. A small turn and release should take the reader right back. */
  var origin, originY, margin;
  function startTurn() {
    release();
    cancelAnimationFrame(slide);
    origin = reading;
    originY = window.scrollY;
    margin = parseFloat(getComputedStyle(heads[1]).scrollMarginTop) || 0;
    return position;
  }
  function stopY(i, y, limit) {
    if (i === origin) return originY;
    if (!i) return 0;
    return Math.min(limit, y + heads[i].getBoundingClientRect().top - margin);
  }
  function scrub(index, selected) {
    /* Read only the two neighbouring headings. Lazy media and code blocks
       can change their offsets while moving through a long article. */
    var y = window.scrollY, limit = document.documentElement.scrollHeight - window.innerHeight;
    var lo = Math.floor(index), hi = Math.ceil(index);
    var start = stopY(lo, y, limit);
    var next = lo === hi ? start : start + (stopY(hi, y, limit) - start) * (index - lo);
    reading = selected;
    if (Math.abs(next - y) >= .5) window.scrollTo({ top: next, behavior: 'instant' });
  }
  function jump(e, i) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button) return;
    e.preventDefault();
    if (panel && panel.open) panel.close();
    if (ctl) ctl.setOpen(false);
    scrollToItem(i);
  }
  links.forEach(function (a, i) { a.addEventListener('click', function (e) { jump(e, i); }); });
  if (ctl) window.addEventListener('scrollend', release);
  if (rail) {
    window.addEventListener('pointerdown', function (e) {
      /* Keep a second link steady until its click retargets the scroll. */
      if (!rail.contains(e.target)) release();
    }, { passive: true });
    window.addEventListener('keydown', function (e) {
      if (/^(ArrowUp|ArrowDown|PageUp|PageDown|Home|End|Escape| )$/.test(e.key)) release();
    });
  }
  window.addEventListener('wheel', release, { passive: true });
  if (ctl) window.addEventListener('touchstart', release, { passive: true });

  var last = -1, lastPct = -1, panel, toggle, wheel, reading = 0;
  var rows, track, list, view, pct, left, minutes, height, positions = [8];
  var step = 46, position = 0, slide, shift, maxShift, bulge = 55;
  var mode, expanded = false, compact = false, motionTimer;
  function arcPath(end, ctrl) { return 'M' + end + ' 0 Q' + ctrl + ' 320 ' + end + ' 640'; }
  function arcForHeight(h) {
    if (!h || h >= 460) return 55;
    return Math.round(55 * Math.pow(h / 460, 1.6) * 10) / 10;
  }
  function paintCurve() {
    var listMode = isList();
    var b = listMode ? 0 : bulge;
    var end = +(16 + b).toFixed(1), ctrl = +(16 - b).toFixed(1);
    var d = arcPath(end, ctrl);
    track.querySelectorAll('.orbit-ahead, .orbit-done').forEach(function (path) { path.setAttribute('d', d); });
    var echo = track.querySelector('.orbit-echo');
    if (echo && !listMode) {
      var k = 0.45 + 0.55 * (b / 55);
      var e1 = +(14 * k).toFixed(1), e2 = +(7 * k).toFixed(1);
      echo.setAttribute('d', arcPath(+(end - e1).toFixed(1), +(ctrl - e1).toFixed(1)) + ' ' +
        arcPath(+(end - e2).toFixed(1), +(ctrl - e2).toFixed(1)));
    }
    rail.style.setProperty('--arc-end', end + 'px');
  }
  if (rail) {
    rows = Array.from(rail.querySelectorAll('li'));
    view = rail.querySelector('.orbit-window');
    track = rail.querySelector('.orbit-track');
    pct = rail.querySelector('[data-orbit-pct]');
    left = rail.querySelector('[data-orbit-left]');
    minutes = Number(rail.dataset.minutes);
    panel = document.querySelector('.orbit-panel');
    toggle = document.querySelector('.orbit-toggle');
    mode = rail.querySelector('.orbit-mode');
    list = track.querySelector('ol');
    rows.forEach(function (row, k) {
      row.classList.toggle('orbit-sub', links[k + 1].dataset.level === '3');
    });
    view.style.setProperty('--outline-height', Math.min(800, rows.length * step + 16) + 'px');
    track.style.setProperty('--step', step + 'px');
    view.addEventListener('focusin', function (e) {
      if (isList() || !e.target.matches('a:focus-visible')) return;
      var i = Number(e.target.dataset.outline);
      var y = center(i) - shift;
      if (y < step / 2 || y > height - step / 2) {
        cancelAnimationFrame(slide);
        drawArc(position, i);
      }
    });
    view.addEventListener('focusout', function (e) {
      if (!isList() && !view.contains(e.relatedTarget) && !wheel.active()) follow(reading);
    });
    mode.addEventListener('click', changeMode);
    view.addEventListener('scroll', fades, { passive: true });
    rail.addEventListener('wheel', function (e) {
      if (!isList() || e.ctrlKey || e.metaKey) return;
      /* Use native scrolling in the list. Its controls and short lists without
         a scroll range should also keep the article at the reading position. */
      if (view.contains(e.target) && view.scrollHeight > view.clientHeight) return;
      e.preventDefault();
      var unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? view.clientHeight : 1;
      view.scrollTop += e.deltaY * unit;
    }, { passive: false });
    wheel = Site.orbitWheel(rail, toggle, links, {
      step: step,
      current: function () { return reading; },
      start: startTurn,
      paint: function (index, selected) {
        mark(selected);
        drawArc(index);
      },
      preview: scrub,
      commit: setAnchor,
      restore: function () {
        if (!isList()) follow(last);
        schedule();
      }
    });
    toggle.addEventListener('pointerdown', dismissTip);
    toggle.addEventListener('click', function () {
      dismissTip();
      wheel.reset();
      panel.showModal();
      /* Refresh before the first paint, even when the previous chapter was
         still selected when the dialog closed. */
      last = -1;
      if (raf) cancelAnimationFrame(raf);
      update();
    });
    panel.querySelector('.orbit-close').addEventListener('click', function () { panel.close(); });
    panel.addEventListener('click', function (e) {
      if (e.target !== panel) return;
      var r = panel.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) panel.close();
    });
  }

  var tipTimer, introduced = false, chapter = -1;
  function dismissTip() {
    clearTimeout(tipTimer);
    toggle.classList.remove('is-teaching');
  }
  function introduce() {
    if (introduced) return;
    introduced = true;
    try {
      if (localStorage.getItem('orbit-tip-seen')) return;
      localStorage.setItem('orbit-tip-seen', '1');
    } catch (e) { /* Private browsing may disable storage. */ }
    toggle.classList.add('is-teaching');
    tipTimer = setTimeout(dismissTip, 3600);
  }
  function updateHandle(active) {
    if (chapter === active) return;
    chapter = active;
    toggle.querySelector('.orbit-index b').textContent = String(active).padStart(2, '0');
    toggle.setAttribute('aria-label', '打开文章目录' + (active ? '，当前第 ' + active + ' 节，共 ' + rows.length + ' 节' : ''));
    toggle.classList.toggle('has-chapter', active > 0);
  }
  if (rail) window.addEventListener('scroll', function () {
    if (!compact) return;
    dismissTip();
  }, { passive: true });

  function isList() { return compact || expanded; }
  function setMode() {
    rail.classList.toggle('is-list', isList());
    paintCurve();
    mode.setAttribute('aria-expanded', String(expanded));
    mode.querySelector('span').textContent = expanded ? '弧形目录' : '全部章节';
  }
  function fades() {
    if (!isList()) return;
    var max = view.scrollHeight - view.clientHeight;
    view.classList.toggle('has-before', view.scrollTop > 1);
    view.classList.toggle('has-after', view.scrollTop < max - 1);
  }

  function labelPosition(row) {
    var rect = row.getBoundingClientRect();
    return { y: rect.top + rect.height / 2, x: parseFloat(getComputedStyle(row.firstElementChild).paddingLeft) };
  }

  /* Measure before and after reflow. The visible headings slide from their old
     screen coordinates even if expanding the list changed its scroll offset. */
  function changeMode() {
    wheel.reset();
    cancelAnimationFrame(slide);
    var dot = track.querySelector('.orbit-dot');
    var oldY = dot.getBoundingClientRect().top;
    var animate = !reduce.matches && !!track.animate;
    var before = animate && rows.map(labelPosition);
    clearTimeout(motionTimer);
    rail.classList.add('is-morphing');
    expanded = !expanded;
    setMode();
    last = -1;
    showSection(reading, oldY);
    if (animate) {
      var easing = 'cubic-bezier(.22,.85,.28,1.04)';
      /* Finish all geometry reads before starting any animations. */
      var offset = oldY - dot.getBoundingClientRect().top;
      var after = rows.map(labelPosition);
      rows.forEach(function (row, k) {
        var link = row.firstElementChild;
        var dx = before[k].x - after[k].x;
        var dy = before[k].y - after[k].y;
        link.animate([{ transform: 'translate(' + dx + 'px,' + dy + 'px)' }, { transform: 'none' }],
          { duration: 300, easing: easing });
      });
      dot.animate([{ translate: '0 ' + offset + 'px' }, { translate: '0 0' }],
        { duration: 300, easing: easing });
    }
    motionTimer = setTimeout(function () {
      rail.classList.remove('is-morphing');
      fades();
    }, animate ? 310 : 0);
  }

  /* Move a single set of headings along a fixed curve. Only the visible
     ticks need new horizontal coordinates when the window moves. */
  function center(index) { return 8 + (index < 1 ? index / 2 : index - .5) * step; }
  function xAt(y) { return 16 + bulge * Math.pow(2 * y / height - 1, 2); }
  function setPos(x, y, total) {
    if (x != null) track.style.setProperty('--pos-x', x);
    track.style.setProperty('--pos-y', y + 'px');
    track.style.setProperty('--pos-pct', (total > 0 ? Math.max(0, Math.min(100, y / total * 100)) : 0) + '%');
  }
  function drawArc(index, focus) {
    position = Math.max(0, Math.min(N - 1, index));
    var offset = Math.max(0, Math.min(maxShift, center(focus || position) - height / 2));
    if (offset !== shift) {
      shift = offset;
      list.style.transform = 'translateY(' + -shift + 'px)';
      var start = Math.max(0, Math.floor((shift - 8) / step));
      var end = Math.min(rows.length, Math.ceil((shift + height) / step));
      for (var k = start; k < end; k++) {
        rows[k].style.setProperty('--x', xAt(center(k + 1) - shift) + 'px');
      }
      view.classList.toggle('has-before', shift > 1);
      view.classList.toggle('has-after', shift < maxShift - 1);
    }
    var y = center(position) - shift;
    setPos(xAt(y) + 'px', y, height);
  }
  function follow(active) {
    cancelAnimationFrame(slide);
    var from = position, start = performance.now();
    if (reduce.matches || from === active) return drawArc(active);
    function move(now) {
      var t = Math.max(0, Math.min(1, (now - start) / 240));
      drawArc(from + (active - from) * (1 - Math.pow(1 - t, 3)));
      if (t < 1) slide = requestAnimationFrame(move);
    }
    slide = requestAnimationFrame(move);
  }
  function measureList() {
    rows.forEach(function (row, k) {
      var a = row.firstElementChild;
      positions[k + 1] = a.offsetTop + a.offsetHeight / 2;
    });
  }
  function mark(active) {
    if (last === active) return;
    var prev = rail.querySelector('[aria-current]');
    if (prev) prev.removeAttribute('aria-current');
    if (active) links[active].setAttribute('aria-current', 'location');
    last = active;
  }
  function showSection(active, oldY) {
    if (!rail || active === last || wheel.active() || (compact && !panel.open)) return;
    var layout = last < 0;
    mark(active);
    rail.setAttribute('data-ready', '');
    if (!isList()) {
      if (!layout) return follow(active);
      height = view.clientHeight;
      bulge = arcForHeight(height);
      paintCurve();
      maxShift = Math.max(0, rows.length * step + 16 - height);
      shift = null;
      drawArc(active);
      return;
    }
    if (layout) {
      list.style.transform = '';
      measureList();
    }
    var y = positions[active];
    setPos('16px', y, track.offsetHeight);
    var rect = view.getBoundingClientRect();
    var marker = track.getBoundingClientRect().top + y;
    if (oldY != null || marker < rect.top + 32 || marker > rect.bottom - 32) {
      var anchor = oldY == null ? rect.top + rect.height / 2 : oldY + 3.5;
      view.scrollTop += marker - Math.max(rect.top + 32, Math.min(rect.bottom - 32, anchor));
    }
    fades();
  }

  function fit() {
    if (rail) {
      /* The CSS breakpoint controls the button. Move the same links between
         the page and a native dialog so there is only one focusable outline. */
      wheel.reset();
      cancelAnimationFrame(slide);
      compact = !!toggle.offsetWidth;
      setMode();
      if (compact) {
        if (!panel.contains(rail)) panel.appendChild(rail);
        introduce();
      } else {
        if (panel.open) panel.close();
        if (panel.contains(rail)) panel.after(rail);
      }
    } else {
      nav.style.setProperty('--step', Math.max(12, Math.min(30, window.innerHeight * 0.6 / (N - 1))) + 'px');
    }
    last = -1;
    schedule();
  }
  function update() {
    raf = 0;
    var turning = wheel && wheel.active();
    var line = rail ? Math.max(100, window.innerHeight / 3) : 110, active = 0, pos = 0;
    /* While a click highlights its destination, keep the actual reading
       position ready for a wheel gesture that interrupts the animation. */
    for (var i = 1; !turning && (!ctl || pinned < 0) && i < N; i++) {
      if (!heads[i]) continue;
      var top = heads[i].getBoundingClientRect().top;
      if (top > line) {
        if (ctl) {
          var prev = heads[active].getBoundingClientRect().top;
          pos = Math.max(0, Math.min(.999, (line - prev) / Math.max(1, top - prev)));
        }
        break;
      }
      active = i;
    }
    var atEnd = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2;
    if (atEnd) { active = N - 1; pos = 0; }
    if (ctl && pinned >= 0) { active = pinned; pos = 0; }
    if (ctl) ctl.set(active + pos);
    if (!turning) {
      reading = active;
      showSection(pinned >= 0 ? pinned : active);
    }
    if (compact) updateHandle(reading);
    if (!prose || !rail) return;
    var r = prose.getBoundingClientRect();
    var start = Math.max(0, window.scrollY + r.top - window.innerHeight * .5);
    var end = window.scrollY + r.bottom - window.innerHeight * .85;
    var p = atEnd ? 1 : Math.max(0, Math.min(1, (window.scrollY - start) / Math.max(1, end - start)));
    var percent = Math.round(100 * p);
    if (percent === lastPct) return;
    lastPct = percent;
    pct.textContent = percent + '%';
    left.textContent = percent === 100 ? '已读完' : '还需约 ' + Math.max(1, Math.round(minutes * (1 - p))) + ' 分钟';
  }
  function schedule() { if (!raf) raf = requestAnimationFrame(update); }
  window.addEventListener('scroll', schedule, { passive: true });
  window.addEventListener('resize', fit);
  if (prose && window.ResizeObserver) {
    new ResizeObserver(schedule).observe(prose);
    /* Fonts and line wrapping may change a row height without a window resize. */
    new ResizeObserver(function () {
      if (!isList() || !track.offsetHeight || last < 0) return;
      measureList();
      setPos(null, positions[last], track.offsetHeight);
      fades();
    }).observe(track);
  }
  fit();
})();
