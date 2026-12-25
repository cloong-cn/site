/* Shared keyboard navigation and suggestions for the blog and archive. */
(function () {
  'use strict';
  var wrap = document.querySelector('[data-search-wrap]');
  if (!wrap) return;
  var input = wrap.querySelector('input'), clear = wrap.querySelector('.search-clear');
  var pop = wrap.querySelector('[data-search-pop]');
  var toggle = document.querySelector('.bh-search-toggle');
  var isInlineIndex = !!(wrap.dataset.searchEntries || wrap.dataset.searchUrl);
  var filter, items;
  if (isInlineIndex) {
    var index, loading = false;
    function load(entries) {
      index = entries.map(function (p) {
        var tags = p[3] || [];
        return { href: p[5] || '/blog/' + encodeURIComponent(p[0]) + '/', title: p[1], date: p[2], tags: tags,
          search: [p[1], p[4], tags.join(' ')].join(' ').toLowerCase() };
      });
    }
    if (wrap.dataset.searchEntries) load(JSON.parse(wrap.dataset.searchEntries));
    items = function () { return index; };
    if (toggle) toggle.addEventListener('click', function () { showSearch(toggle.getAttribute('aria-expanded') !== 'true'); });
  } else {
    Site.searchEscape = esc;
    Site.archiveSearch = function (getItems, onFilter) {
      items = getItems;
      filter = onFilter;
      clear.hidden = !input.value;
      return { suggest: suggest, close: function () { open(false); } };
    };
  }
  function showSearch(visible) {
    if (!toggle) return;
    toggle.setAttribute('aria-expanded', String(visible));
    (visible ? input : toggle).focus();
  }
  clear.addEventListener('click', function () {
    input.value = '';
    input.dispatchEvent(new Event('input'));
    input.focus();
  });
  var sel = -1, links = [];
  function esc(s) { return s.replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); }
  function mark(title, q) {
    var i = title.toLowerCase().indexOf(q);
    return i < 0 ? esc(title) : esc(title.slice(0, i)) + '<mark>' + esc(title.slice(i, i + q.length)) + '</mark>' + esc(title.slice(i + q.length));
  }
  function open(v) {
    pop.hidden = !v;
    input.setAttribute('aria-expanded', String(v));
    if (!v) { sel = -1; input.removeAttribute('aria-activedescendant'); }
  }
  function suggest() {
    var q = input.value.trim().toLowerCase();
    if (!q || document.activeElement !== input) { open(false); return; }
    if (isInlineIndex && !index) {
      if (loading) return;
      loading = true;
      pop.innerHTML = '<p class="none">正在搜索全部文章…</p>';
      open(true);
      fetch(wrap.dataset.searchUrl).then(function (response) {
        if (!response.ok) throw new Error();
        return response.json();
      }).then(function (entries) {
        load(entries);
        loading = false;
        if (!pop.hidden) suggest();
      }).catch(function () {
        loading = false;
        pop.innerHTML = '<p class="none">搜索索引加载失败，请按回车进入归档。</p>';
      });
      return;
    }
    /* titles that match come first, then the rest that match anywhere */
    var matches = items().filter(function (it) { return it.search.indexOf(q) >= 0; })
      .sort(function (a, b) { return (b.title.toLowerCase().indexOf(q) >= 0) - (a.title.toLowerCase().indexOf(q) >= 0); });
    if (!matches.length && !isInlineIndex) { open(false); return; }
    var hits = matches.slice(0, 6);
    var summary = '共 ' + matches.length + ' 篇';
    if (isInlineIndex) wrap.querySelector('[data-result-count]').textContent = summary;
    pop.innerHTML = hits.length
      ? (isInlineIndex ? '<p class="none" role="presentation">' + summary + '</p>' : '') + hits.map(function (it, i) { return '<a id="sr-' + i + '" role="option" aria-selected="false" href="' + esc(it.href) + '"><span class="t">' + mark(it.title, q) + '</span><span class="m">' + esc(it.date) + (it.tags.length ? '　' + esc(it.tags.join('、')) : '') + '</span></a>'; }).join('')
      : '<p class="none">没有找到相关文章</p>';
    links = Array.prototype.slice.call(pop.querySelectorAll('a'));
    input.removeAttribute('aria-activedescendant');
    sel = -1;
    var opening = pop.hidden;
    open(true);
    if (opening) Site.stagger(links); /* only as the panel opens: not again at every letter typed */
  }
  function choose(i) {
    if (!links.length) return;
    sel = (i + links.length) % links.length;
    links.forEach(function (a, k) { a.setAttribute('aria-selected', String(k === sel)); });
    input.setAttribute('aria-activedescendant', links[sel].id);
    links[sel].scrollIntoView({ block: 'nearest' });
  }

  var t = 0;
  input.addEventListener('input', function () {
    clear.hidden = !input.value;
    if (!loading || !input.value.trim()) open(false);
    clearTimeout(t);
    if (filter) filter(input.value);
    else wrap.querySelector('[data-result-count]').textContent = '';
    t = setTimeout(suggest, 150);
  });
  input.addEventListener('focus', suggest);
  input.addEventListener('keydown', function (e) {
    if (e.isComposing) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      clearTimeout(t);
      open(false);
      if (toggle && toggle.offsetWidth) showSearch(false);
      return;
    }
    if (pop.hidden) return;
    if (e.key === 'ArrowDown') { e.preventDefault(); choose(sel + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); choose(sel < 0 ? -1 : sel - 1); }
    else if (e.key === 'Enter' && sel >= 0) { e.preventDefault(); location.href = links[sel].href; }

  });
  document.addEventListener('pointerdown', function (e) {
    if (wrap.contains(e.target) || (toggle && toggle.contains(e.target))) return;
    clearTimeout(t);
    open(false);
    if (toggle) toggle.setAttribute('aria-expanded', 'false');
  });
  wrap.addEventListener('focusout', function (e) { if (!wrap.contains(e.relatedTarget)) open(false); });

})();
