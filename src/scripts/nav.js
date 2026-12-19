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
