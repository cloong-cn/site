/* Blog archive — search and tag filter with a lazy index for paged archives.
   The tags are a segmented control whose thumb slides to the one chosen. What is typed into the search filters the
   list and, at the same time, drops the best matches into a glass panel under the search pill: arrow keys move
   through them, Enter opens one, Escape closes the panel. */
(function () {
  'use strict';
  var root = document.querySelector('[data-archive]');
  if (!root) return;

  var input = root.querySelector('input[type="search"]');
  var seg = root.querySelector('[data-seg]');
  var thumb = seg && seg.querySelector('.seg-thumb');
  var chips = Array.prototype.slice.call(root.querySelectorAll('[data-tag]'));
  var rows = Array.prototype.slice.call(root.querySelectorAll('[data-post]'));
  var years = Array.prototype.slice.call(root.querySelectorAll('[data-year]'));
  var empty = root.querySelector('[data-empty]');
  var count = root.querySelector('[data-count]');
  var params = new URLSearchParams(location.search);
  var state = { tag: params.get('tag') || '', q: params.get('q') || '' };

  if (state.tag && !chips.some(function (c) { return c.getAttribute('data-tag') === state.tag; })) state.tag = '';
  input.value = state.q;

  /* ---------- the thumb under the chosen tag ---------- */
  function slide(instant) {
    if (!thumb) return;
    var on = chips.filter(function (c) { return c.getAttribute('aria-pressed') === 'true'; })[0];
    if (!on) return;
    Site.slide(thumb, on.offsetLeft, on.offsetWidth, instant);
    /* a long row of tags scrolls: keep the chosen one in view */
    var l = on.offsetLeft, r = l + on.offsetWidth;
    if (l < seg.scrollLeft || r > seg.scrollLeft + seg.clientWidth) seg.scrollTo({ left: l - 24, behavior: instant ? 'auto' : 'smooth' });
  }

  var index = root.getAttribute('data-index'), loading = false, loaded = false;
  var size = Number(root.getAttribute('data-size')) || 50;
  var list = root.querySelector('[data-list]'), matches = root.querySelector('[data-matches]');
  var status = root.querySelector('[data-search-status]');
  var total = Number(count.textContent);

  function loadIndex() {
    if (loading) return;
    loading = true;
    status.hidden = false;
    status.textContent = '正在搜索全部文章…';
    fetch(index).then(function (r) {
      if (!r.ok) throw new Error();
      return r.json();
    }).then(function (data) {
      items = data.map(function (p) {
        return { href: '/blog/' + encodeURIComponent(p[0]) + '/', title: p[1], date: p[2], tags: p[3],
          search: [p[1], p[4], p[3].join(' ')].join(' ').toLowerCase() };
      });
      loaded = true;
      loading = false;
      render(true);
      search.suggest();
    }).catch(function () {
      loading = false;
      status.textContent = '搜索索引加载失败，请重新输入或刷新页面。';
    });
  }

  function showMatches(found, offset) {
    var year, html = '';
    found.slice(offset, offset + size).forEach(function (it) {
      if (year !== it.date.slice(0, 4)) {
        if (year) html += '</ol></section>';
        year = it.date.slice(0, 4);
        html += '<section class="year"><div class="year-head"><h2 class="num">' + esc(year) + '</h2></div><ol>';
      }
      html += '<li class="post-row"><a href="' + esc(it.href) + '"><span class="date">' + esc(it.date.slice(5)) +
        '</span><span class="title">' + esc(it.title) + '</span><span class="tags">' + esc(it.tags.join('、')) + '</span></a></li>';
    });
    matches.innerHTML = html + (year ? '</ol></section>' : '');
    if (found.length <= size) return;
    var nav = document.createElement('nav');
    nav.className = 'blog-pager';
    nav.setAttribute('aria-label', '搜索结果分页');
    function move(label, target) {
      var button = document.createElement('button');
      button.type = 'button';
      button.textContent = label;
      button.disabled = target < 0 || target >= found.length;
      button.onclick = function () {
        search.close();
        showMatches(found, target);
        var first = matches.querySelector('.post-row a');
        if (first) {
          first.focus({ preventScroll: true });
          first.scrollIntoView({ block: 'center' });
        }
      };
      nav.appendChild(button);
    }
    move('上一页', offset - size);
    nav.appendChild(document.createTextNode((offset / size + 1) + ' / ' + Math.ceil(found.length / size)));
    move('下一页', offset + size);
    matches.appendChild(nav);
  }

  function render(instant) {
    var q = state.q.trim().toLowerCase(), shown = 0;
    if (index) {
      var filtered = Boolean(state.tag || q);
      status.hidden = true;
      list.hidden = filtered;
      matches.hidden = !filtered;
      shown = total;
      if (filtered && !loaded) {
        status.hidden = false;
        loadIndex();
      } else if (filtered) {
        var found = items.filter(function (it) {
          return (!state.tag || it.tags.indexOf(state.tag) >= 0) && (!q || it.search.indexOf(q) >= 0);
        });
        shown = found.length;
        showMatches(found, 0);
      }
    } else {
      rows.forEach(function (row) {
        var tags = row.getAttribute('data-tags').split('|');
        var ok = (!state.tag || tags.indexOf(state.tag) >= 0) && (!q || row.getAttribute('data-search').indexOf(q) >= 0);
        row.hidden = !ok;
        if (ok) shown++;
      });
      years.forEach(function (y) {
        var n = y.querySelectorAll('[data-post]:not([hidden])').length;
        y.hidden = n === 0;
        var label = y.querySelector('[data-year-count]');
        if (label) label.textContent = n + ' 篇';
      });
    }
    chips.forEach(function (c) { c.setAttribute('aria-pressed', String(c.getAttribute('data-tag') === state.tag)); });
    root.querySelector('[data-filtering]').hidden = !q && !state.tag;
    empty.hidden = shown > 0;
    Site.roll(count, shown, instant);
    slide(instant);

    var url = new URL(location.href);
    if (state.tag) url.searchParams.set('tag', state.tag); else url.searchParams.delete('tag');
    if (state.q.trim()) url.searchParams.set('q', state.q.trim()); else url.searchParams.delete('q');
    try { history.replaceState(null, '', url.pathname + url.search + url.hash); } catch (e) { /* ignore */ }
  }

  /* ---------- the panel of matches ---------- */
  var items = rows.map(function (row) {
    var a = row.querySelector('a');
    return { href: a.getAttribute('href'), title: row.querySelector('.title').textContent, date: row.getAttribute('data-date') || '', tags: row.getAttribute('data-tags').split('|').filter(Boolean), search: row.getAttribute('data-search') };
  });
  var esc = Site.searchEscape;
  var search = Site.archiveSearch(function () {
    if (index && !loaded) return [];
    return items.filter(function (item) { return !state.tag || item.tags.includes(state.tag); });
  }, function (value) {
    state.q = value;
    render();
  });
  root.querySelector('[data-reset]').addEventListener('click', function () {
    state.tag = '';
    input.value = '';
    input.dispatchEvent(new Event('input'));
    input.focus();
  });

  chips.forEach(function (c) {
    c.addEventListener('click', function () {
      state.tag = c.getAttribute('data-tag');
      render();
      Site.stagger(root.querySelectorAll('.year:not([hidden]) .year-head, [data-post]:not([hidden])'));
    });
  });
  window.addEventListener('resize', function () { slide(true); });
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { slide(true); });
  render(true);
})();
