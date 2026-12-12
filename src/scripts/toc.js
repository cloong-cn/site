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
  var ctl = nav && Site.ruler(nav, { go: scrollToItem, wheel: false, list: true });
  var N = links.length, raf = 0, pinned = -1, unpinTimer;
  var main = 0, group = links.map(function (link, i) {
    if (link.dataset.level === '2') main = i;
    return main;
  });

  function release() {
    if (pinned < 0) return;
    pinned = -1;
    clearTimeout(unpinTimer);
    schedule();
  }
  function setAnchor(i) {
    try { history.replaceState(null, '', i ? links[i].hash : location.pathname + location.search); } catch (e) { /* local file */ }
  }
  function scrollToItem(i, scrubbing) {
    var target = heads[i];
    if (!target) return;
    /* Long native scrolls can take well over a second on a code-heavy post. */
    var distance = scrubbing ? 0 : (i ? target.getBoundingClientRect().top - 88 : -window.scrollY);
    var behavior = scrubbing || reduce.matches || Math.abs(distance) > window.innerHeight ? 'instant' : 'smooth';
    pinned = i;
    if (ctl) ctl.set(i);
    clearTimeout(unpinTimer);
    unpinTimer = setTimeout(release, behavior === 'instant' ? 120 : 650);
    if (i === 0) window.scrollTo({ top: 0, behavior: behavior });
    else target.scrollIntoView({ block: 'start', behavior: behavior });
    if (!scrubbing) setAnchor(i);
    schedule();
  }
  function jump(e, i) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button) return;
    e.preventDefault();
    if (panel && panel.open) panel.close();
    if (ctl) ctl.setOpen(false);
    scrollToItem(i);
  }
  links.forEach(function (a, i) { a.addEventListener('click', function (e) { jump(e, i); }); });
  window.addEventListener('scrollend', release);
  window.addEventListener('wheel', release, { passive: true });
  window.addEventListener('touchstart', release, { passive: true });

  var last = -1, lastPct = -1, panel, toggle, wheel, reading = 0;
  var rows, track, view, pct, left, minutes, step, height, positions;
  var mode, curve, expanded = false, compact = false, motionTimer, outlineHeight;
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
    curve = track.querySelector('.orbit-ahead').getAttribute('d');
    /* Keep the switch stationary even when the two views have different heights. */
    var primary = rows.filter(function (_, k) { return !group[k + 1] || group[k + 1] === k + 1; }).length;
    outlineHeight = Math.max(primary * 54, rows.length * 33) + 16;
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
      current: function () { return reading; },
      preview: function (i) { scrollToItem(i, true); },
      commit: setAnchor,
      restore: function () { last = -1; schedule(); }
    });
    toggle.addEventListener('click', function () {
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

  function isList() { return compact || expanded; }
  function setMode() {
    rail.classList.toggle('is-list', isList());
    track.querySelectorAll('.orbit-ahead, .orbit-done').forEach(function (path) {
      path.setAttribute('d', isList() ? 'M16 0 Q16 320 16 640' : curve);
    });
    mode.setAttribute('aria-expanded', String(expanded));
    mode.querySelector('span').textContent = expanded ? '弧形目录' : '全部章节';
  }
  function fades() {
    var max = view.scrollHeight - view.clientHeight;
    view.classList.toggle('has-before', view.scrollTop > 1);
    view.classList.toggle('has-after', view.scrollTop < max - 1);
  }

  /* Measure before and after reflow. The visible headings slide from their old
     screen coordinates even if expanding the list changed its scroll offset. */
  function changeMode() {
    wheel.reset();
    var dot = track.querySelector('.orbit-dot');
    var oldY = dot.getBoundingClientRect().top;
    var animate = !reduce.matches && !!track.animate;
    var before = animate && rows.map(function (row) {
      if (row.hidden) return null;
      return { y: row.getBoundingClientRect().top + row.offsetHeight / 2, x: parseFloat(row.style.getPropertyValue('--x')) };
    });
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
      var centers = rows.map(function (row) {
        return row.hidden ? 0 : row.getBoundingClientRect().top + row.offsetHeight / 2;
      });
      rows.forEach(function (row, k) {
        if (row.hidden) return;
        var from = before[k], link = row.firstElementChild;
        if (!from) {
          link.animate([{ opacity: 0, transform: 'translateY(-8px)' }, { opacity: 1, transform: 'none' }],
            { duration: 190, delay: 50 + Math.min(k, 12) * 5, easing: easing, fill: 'backwards' });
          return;
        }
        var dx = from.x - parseFloat(row.style.getPropertyValue('--x'));
        var dy = from.y - centers[k];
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

  function xAt(y) { return isList() ? 16 : 16 + 55 * Math.pow(2 * y / height - 1, 2); }
  function layoutRail(active) {
    var visible = [];
    rows.forEach(function (row, k) {
      var i = k + 1, sub = group[i] !== i && group[i] !== 0;
      row.hidden = !isList() && sub && group[i] !== group[active];
      row.classList.toggle('orbit-sub', sub);
      if (!row.hidden) visible.push(i);
    });
    /* Avoid a large empty space around short outlines. */
    var limit = visible.length * (isList() ? 43 : 76) + 16;
    view.style.setProperty('--outline-height', Math.min(outlineHeight, limit) + 'px');
    step = Math.max(34, Math.min(70, Math.floor((view.clientHeight - 16) / visible.length)));
    height = visible.length * step + 16;
    track.style.setProperty('--step', step + 'px');
    positions = [8];
    visible.forEach(function (i, slot) {
      var y = 8 + (slot + 0.5) * step;
      rows[i - 1].style.setProperty('--x', xAt(y) + 'px');
      positions[i] = y;
    });
    /* Straight lists can wrap long titles. Measure only after all writes. */
    if (isList()) measureList();
  }
  function measureList() {
    rows.forEach(function (row, k) {
      var a = row.firstElementChild;
      positions[k + 1] = a.offsetTop + a.offsetHeight / 2;
    });
  }
  function showSection(active, oldY) {
    if (!rail || active === last || wheel.active() || (compact && !panel.open)) return;
    var prev = rail.querySelector('[aria-current]');
    if (prev) prev.removeAttribute('aria-current');
    if (active) links[active].setAttribute('aria-current', 'location');
    if (last < 0 || (!isList() && group[active] !== group[last])) layoutRail(active);
    var y = positions[active];
    track.style.setProperty('--pos-x', xAt(y) + 'px');
    track.style.setProperty('--pos-y', y + 'px');
    rail.setAttribute('data-ready', '');
    var rect = view.getBoundingClientRect();
    var marker = track.getBoundingClientRect().top + y;
    var margin = isList() ? 32 : step / 2;
    if (oldY != null || marker < rect.top + margin || marker > rect.bottom - margin) {
      var anchor = oldY == null ? rect.top + rect.height / 2 : oldY + 3.5;
      view.scrollTop += marker - Math.max(rect.top + margin, Math.min(rect.bottom - margin, anchor));
    }
    fades();
    last = active;
  }

  function fit() {
    if (rail) {
      /* The CSS breakpoint controls the button. Move the same links between
         the page and a native dialog so there is only one focusable outline. */
      wheel.reset();
      compact = !!toggle.offsetWidth;
      setMode();
      if (compact) {
        if (!panel.contains(rail)) panel.appendChild(rail);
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
    var line = 110, active = 0, pos = 0;
    for (var i = 1; pinned < 0 && i < N; i++) {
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
    if (pinned >= 0) { active = pinned; pos = 0; }
    if (ctl) ctl.set(active + pos);
    reading = active;
    showSection(active);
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
      track.style.setProperty('--pos-y', positions[last] + 'px');
      fades();
    }).observe(track);
  }
  fit();
})();
