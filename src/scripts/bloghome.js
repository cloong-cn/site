/* The blog index: tag filtering, newest/oldest sorting, and compact Now disclosure. */
(function () {
  'use strict';
  var home = document.querySelector('[data-blog-home]');
  if (!home) return;
  /* Keep old /blog/?tag=… and /blog/?q=… bookmarks working. */
  if (/[?&](tag|q)=/.test(location.search)) {
    location.replace(home.getAttribute('data-archive-href') + location.search);
    return;
  }

  var totalPosts = Number(home.dataset.totalPosts) || 0;
  var topics = home.querySelectorAll('[data-topic]');
  var feed = home.querySelector('.bh-feed');
  var countEl = home.querySelector('[data-post-count]');
  var feature = home.querySelector('.feature');
  var rows = Array.from(home.querySelectorAll('[data-topics]'), function (row) {
    var label = row.querySelector('.row-tag');
    return {
      el: row,
      tags: JSON.parse(row.dataset.topics),
      order: Number(row.dataset.order) || 0,
      label: label,
      primary: label ? label.textContent : '',
    };
  });

  function applyTopic(link) {
    var tag = link.dataset.topic, count = 0;
    topics.forEach(function (item) { item.removeAttribute('aria-current'); });
    link.setAttribute('aria-current', 'true');
    if (feature) feature.hidden = !!tag;
    rows.forEach(function (row) {
      row.el.hidden = !row.tags.includes(tag);
      if (!row.el.hidden) {
        if (row.label) row.label.textContent = tag || row.primary;
        count++;
      }
    });
    if (countEl) countEl.textContent = tag ? (tag + ' · 共 ' + count + ' 篇') : ('共 ' + (totalPosts || count) + ' 篇');
    var allPosts = home.querySelector('[data-all-posts]');
    if (allPosts) allPosts.href = link.href;
    var status = home.querySelector('[data-filter-status]');
    if (status) status.textContent = (tag || '全部') + '，显示 ' + count + ' 篇文章';
  }

  topics.forEach(function (link) {
    link.addEventListener('click', function (e) {
      if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey || e.button) return;
      e.preventDefault();
      if (link.getAttribute('aria-current') === 'true' && link.dataset.topic) {
        var allLink = home.querySelector('[data-topic=""]');
        if (allLink) { applyTopic(allLink); return; }
      }
      applyTopic(link);
    });
  });

  /* Newest / Oldest sorting for the visible article stream */
  var sortBtns = home.querySelectorAll('[data-sort]');
  if (feed && sortBtns.length) {
    sortBtns.forEach(function (btn) {
      btn.addEventListener('click', function () {
        var mode = btn.dataset.sort;
        sortBtns.forEach(function (b) { b.setAttribute('aria-pressed', String(b === btn)); });
        var sorted = rows.slice().sort(function (a, b) {
          return mode === 'oldest' ? b.order - a.order : a.order - b.order;
        });
        sorted.forEach(function (r) { feed.appendChild(r.el); });
      });
    });
  }

  var toggle = home.querySelector('.now-toggle'), details = home.querySelector('.now-details');
  if (toggle && details) {
    var small = matchMedia('(max-width: 859px)');
    function disclosure(open) {
      toggle.setAttribute('aria-expanded', String(open));
      details.inert = small.matches && !open;
    }
    toggle.addEventListener('click', function () { disclosure(toggle.getAttribute('aria-expanded') !== 'true'); });
    function sync() { disclosure(toggle.getAttribute('aria-expanded') === 'true'); }
    small.addEventListener('change', sync);
    sync();
  }

  var backtop = home.querySelector('[data-backtop]');
  if (backtop) {
    var btRaf = 0;
    function syncTop() {
      btRaf = 0;
      backtop.hidden = (window.scrollY || 0) < 360;
    }
    window.addEventListener('scroll', function () {
      if (!btRaf) btRaf = requestAnimationFrame(syncTop);
    }, { passive: true });
    backtop.addEventListener('click', function () {
      window.scrollTo({ top: 0, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
    });
    syncTop();
  }
})();
