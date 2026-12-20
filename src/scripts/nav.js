/* Keep cached pages current even when there has been no new publication this year. */
(function () {
  var year = String(new Date().getFullYear());
  document.querySelectorAll('[data-current-year]').forEach(function (el) { el.textContent = year; });
  document.querySelectorAll('.row-meta time[datetime]').forEach(function (el) {
    var date = el.dateTime;
    el.textContent = date.slice(0, 4) === year ? date.slice(5) : date;
  });
})();

/* Position the navigation highlight under the current page. */
(function () {
  'use strict';
  var pill = document.querySelector('[data-nav-pill]');
  if (!pill) return;
  var box = pill.querySelector('.nav-links');
  var thumb = pill.querySelector('.nav-thumb');

  function place(instant) {
    var cur = box.querySelector('a[aria-current]');
    if (!cur) { thumb.classList.remove('is-on'); return; }
    Site.slide(thumb, cur.offsetLeft, cur.offsetWidth, instant);
    thumb.classList.add('is-on');
  }
  place(true); /* the first placement does not slide in from the left edge */

  /* the web font arriving changes the links' widths */
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { place(true); });
  window.addEventListener('resize', function () { place(true); });
})();

/* Fade only edges that have more content to reveal. */
(function () {
  document.querySelectorAll('.topics, [data-seg], .prose .table-wrap, .prose pre').forEach(function (el) {
    function update() {
      var remaining = el.scrollWidth - el.clientWidth - el.scrollLeft;
      el.classList.toggle('more-left', el.scrollLeft > 1 && !el.matches('pre'));
      el.classList.toggle('more-right', remaining > 1);
    }
    el.addEventListener('scroll', update, { passive: true });
    if (window.ResizeObserver) {
      var observer = new ResizeObserver(update);
      observer.observe(el);
      if (el.firstElementChild) observer.observe(el.firstElementChild);
    }
    if (document.fonts) document.fonts.ready.then(update);
    update();
  });
})();
